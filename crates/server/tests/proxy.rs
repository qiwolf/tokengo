//! 阶段 2 的真机回归：**假上游真起 HTTP 服务**，网关真发请求出去。
//!
//! 这里不用 mock 框架、不 mock HTTP 客户端 —— 起一个真的 axum 假上游监听 127.0.0.1:0，
//! 让 tokengo 走真的 TCP 去打它。理由：上一轮踩过的坑（连接错端口、超时不生效、
//! 流式被缓冲、请求头没带出去）全都是**只有真发请求才暴露**的。
//!
//! 覆盖 `docs/03-路由策略.md` 第八节的全部验收点：
//!   1/2/3 首选渠道真坏（指向没人监听的端口）→ 4 次尝试 → 切到第二优先 → 客户端拿到成功
//!   4     到点后自动回切首选（后台探活）
//!   5     反证：连发错模型名（400）不许换渠道
//!   6     反证：客户端断开不计渠道的账
//!
//! 另外还钉住几条纪律：对外 key 必须校验、`/v1/models` 只列真能用的、
//! 自定义请求头 + 按渠道改名确实发出去了、流式不会被缓存。

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::post as route_post;
use axum::Router;
use serde_json::{json, Value};
use tokengo_server::{app, state::AppState, Config};
use tokengo_shared::ChannelId;
use tower::ServiceExt;

// ───────────────────────── 假上游 ─────────────────────────

#[derive(Clone, Debug)]
enum Reply {
    /// 正常的 OpenAI 形状响应（带 usage）
    Ok,
    /// 指定状态码 + 正文
    Status(u16, &'static str),
    /// SSE 流（带一段中文与 usage）
    Sse,
    TimedSse(Vec<(u64, &'static str)>),
    BrokenSse,
    /// 先睡一会儿再回 200 —— 用来测"客户端中途断开"
    Slow(u64),
    /// 先睡一会儿再回**正经内容**（量并发用它：`Slow` 回的是空 choices，会被当成空回复重试）
    ConcurrentOk(Arc<tokio::sync::Barrier>),
    SlowOk(u64),
    /// Signal request arrival and hold the response until the test releases it.
    HeldOk(Arc<tokio::sync::Notify>, Arc<tokio::sync::Notify>),
    /// Controlled error after arrival/release handshakes, for shared-budget tests.
    HeldStatus(Arc<tokio::sync::Notify>, Arc<tokio::sync::Notify>, u16),
    /// 假装"真看见了那张图"：回一个"红"字（「测视觉」判对错用的就是这个词）
    SawRed,
    ResponsesVision,
    /// 请求里 `max_tokens` 小于 N 就只说半句（`finish_reason=length`），给够了才答"红"。
    /// 用来演「额度给少了导致假红」和「多给额度就答对」。
    TruncatesBelow(u32),
    /// 非流式响应外面套一层壳（cline.bot 的真形状）：`{"data": {…}, "success": true}`。
    /// 「响应解包」勾上才该剥掉。
    Enveloped,
    /// 200 但一句话都没说（没 content、没 tool_calls）—— 现网 4 天 9 次那种。
    Empty,
    /// 429 + `Retry-After`（秒）。上游自己说「过多久再来」。
    RateLimited(u64),
}

#[derive(Clone, Debug)]
struct Seen {
    path: String,
    model: String,
    auth: Option<String>,
    custom: Vec<(String, String)>,
    /// 这次请求的正文里有没有图片内容块 —— 「带图只走能看图的渠道」全靠它证明。
    has_image: bool,
    /// 发过来的完整请求体 —— 「哪些字段被丢掉了」只能由上游侧回看证明，
    /// 看网关自己的日志不算。
    body: Value,
}

struct MockInner {
    replies: Mutex<VecDeque<Reply>>,
    default: Reply,
    seen: Mutex<Vec<Seen>>,
    /// 现在正被处理着几发 —— 上游侧「同时看到几发」，并发上限该不该拦住只看它。
    inflight: std::sync::atomic::AtomicUsize,
    /// 有史以来同时最多几发。
    peak_inflight: std::sync::atomic::AtomicUsize,
}

/// 出了作用域就把在途数减回去（不管 handler 从哪个口子返回）。
struct InflightGuard<'a>(&'a MockInner);

impl Drop for InflightGuard<'_> {
    fn drop(&mut self) {
        self.0
            .inflight
            .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

#[derive(Clone)]
struct Mock {
    inner: Arc<MockInner>,
    base: String,
}

impl Mock {
    fn seen(&self) -> Vec<Seen> {
        self.inner.seen.lock().unwrap().clone()
    }

    fn count(&self) -> usize {
        self.inner.seen.lock().unwrap().len()
    }

    /// 上游有史以来同时最多看到几发。
    fn peak_inflight(&self) -> usize {
        self.inner
            .peak_inflight
            .load(std::sync::atomic::Ordering::SeqCst)
    }
}

async fn start_mock(default: Reply) -> Mock {
    let inner = Arc::new(MockInner {
        replies: Mutex::new(VecDeque::new()),
        default,
        seen: Mutex::new(Vec::new()),
        inflight: std::sync::atomic::AtomicUsize::new(0),
        peak_inflight: std::sync::atomic::AtomicUsize::new(0),
    });
    let app = Router::new()
        .route("/v1/chat/completions", route_post(mock_handler))
        .route("/v1/responses", route_post(mock_handler))
        .route("/v1/embeddings", route_post(mock_handler))
        .route("/v1/rerank", route_post(mock_handler))
        .route("/v1/models", axum::routing::get(mock_models))
        .with_state(inner.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    Mock {
        inner,
        base: format!("http://127.0.0.1:{port}/v1"),
    }
}

async fn mock_handler(
    State(inner): State<Arc<MockInner>>,
    headers: HeaderMap,
    uri: Uri,
    body: Bytes,
) -> Response {
    let v: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let model = v.get("model").and_then(|m| m.as_str()).unwrap_or("");
    {
        use std::sync::atomic::Ordering::SeqCst;
        let now = inner.inflight.fetch_add(1, SeqCst) + 1;
        inner.peak_inflight.fetch_max(now, SeqCst);
    }
    let _inflight = InflightGuard(&inner);
    record(&inner, &headers, &uri, model, body_has_image(&v), &v);

    let reply = next_reply(&inner);

    match reply {
        Reply::Ok if uri.path() == "/v1/embeddings" => axum::Json(json!({
            "data":[{"index":0,"embedding":[0.1,0.2]}],
            "usage":{"prompt_tokens":11,"completion_tokens":7}
        })).into_response(),
        Reply::Ok => axum::Json(json!({
            "id": "chatcmpl-mock",
            "object": "chat.completion",
            "model": "mock",
            "choices": [{"index": 0, "message": {"role": "assistant", "content": "你好"}, "finish_reason": "stop"}],
            "usage": {"prompt_tokens": 11, "completion_tokens": 7, "total_tokens": 18}
        }))
        .into_response(),
        Reply::ConcurrentOk(barrier) => {
            tokio::time::timeout(std::time::Duration::from_secs(5),barrier.wait()).await.expect("all ungated requests must reach upstream together");
            axum::Json(json!({"choices":[{"message":{"role":"assistant","content":"ok"},"finish_reason":"stop"}],"usage":{"prompt_tokens":3,"completion_tokens":1}})).into_response()
        }
        Reply::HeldStatus(entered, release, status) => {
            entered.notify_one();
            release.notified().await;
            (StatusCode::from_u16(status).unwrap(), axum::Json(json!({"error":{"message":"controlled upstream failure"}}))).into_response()
        }
        Reply::HeldOk(entered, release) => {
            entered.notify_one();
            release.notified().await;
            axum::Json(json!({"choices":[{"message":{"content":"ok"}}],"usage":{"prompt_tokens":3,"completion_tokens":1}})).into_response()
        }
        Reply::SlowOk(ms) => {
            tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
            axum::Json(json!({
                "choices": [{"index": 0, "message": {"role": "assistant", "content": "好"}, "finish_reason": "stop"}],
                "usage": {"prompt_tokens": 3, "completion_tokens": 1}
            }))
            .into_response()
        }
        Reply::SawRed => axum::Json(json!({
            "id": "chatcmpl-mock",
            "object": "chat.completion",
            "model": "mock",
            "choices": [{"index": 0, "message": {"role": "assistant", "content": "红"}, "finish_reason": "stop"}],
            "usage": {"prompt_tokens": 12, "completion_tokens": 1, "total_tokens": 13}
        }))
        .into_response(),
        Reply::ResponsesVision => {
            let image = v["input"][0]["content"][1]["image_url"].as_str().unwrap();
            let png = image.strip_prefix("data:image/png;base64,").unwrap();
            let answer = tokengo_server::prober::VISION_QUADRANTS.iter()
                .find(|(image, _)| *image == png).unwrap().1;
            let event = json!({
                "type":"response.completed",
                "response":{"id":"resp_vision","object":"response","status":"completed","output":[
                    {"type":"message","id":"msg_vision","status":"completed","role":"assistant",
                        "content":[{"type":"output_text","text":answer,"annotations":[]}]}
                ]}
            });
            ([("content-type", "text/event-stream")], format!("event: response.completed\ndata: {event}\n\n")).into_response()
        }
        // 演「额度给少了」：请求里 max_tokens 小于 N 就只说半句（finish_reason=length），
        // 给够了才答「红」。**别把额度压到 8** 的回归就靠它 —— 8 那版在这儿必然被截断。
        Reply::TruncatesBelow(n) => {
            let given = v.get("max_tokens").and_then(|m| m.as_u64()).unwrap_or(0);
            if given < n as u64 {
                axum::Json(json!({
                    "id": "chatcmpl-mock",
                    "object": "chat.completion",
                    "model": "mock",
                    "choices": [{"index": 0, "message": {"role": "assistant", "content": "这张图的左上角那一"},
                                 "finish_reason": "length"}],
                    "usage": {"prompt_tokens": 12, "completion_tokens": given, "total_tokens": 12 + given}
                }))
                .into_response()
            } else {
                axum::Json(json!({
                    "id": "chatcmpl-mock",
                    "object": "chat.completion",
                    "model": "mock",
                    "choices": [{"index": 0, "message": {"role": "assistant", "content": "红"}, "finish_reason": "stop"}],
                    "usage": {"prompt_tokens": 12, "completion_tokens": 1, "total_tokens": 13}
                }))
                .into_response()
            }
        }
        Reply::Enveloped => axum::Json(json!({
            "data": {
                "id": "chatcmpl-wrapped",
                "object": "chat.completion",
                "model": "mock",
                "choices": [{"index": 0, "message": {"role": "assistant", "content": "壳里的你好"}, "finish_reason": "stop"}],
                "usage": {"prompt_tokens": 31, "completion_tokens": 4, "total_tokens": 35}
            },
            "success": true
        }))
        .into_response(),
        Reply::Status(code, body) => (
            StatusCode::from_u16(code).unwrap(),
            body.to_string(),
        )
            .into_response(),
        Reply::Empty => axum::Json(json!({
            "id": "chatcmpl-empty",
            "object": "chat.completion",
            "model": "mock",
            "choices": [{"index": 0, "message": {"role": "assistant", "content": ""}, "finish_reason": "stop"}],
            "usage": {"prompt_tokens": 5, "completion_tokens": 0}
        }))
        .into_response(),
        Reply::RateLimited(secs) => Response::builder()
            .status(StatusCode::TOO_MANY_REQUESTS)
            .header("retry-after", secs.to_string())
            .header("content-type", "application/json")
            .body(axum::body::Body::from(
                r#"{"error":{"message":"Go usage limit exceeded"}}"#,
            ))
            .unwrap(),
        Reply::Slow(ms) => {
            tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
            axum::Json(json!({"choices": [], "usage": {}})).into_response()
        }
        Reply::BrokenSse => {
            let stream = futures_util::stream::unfold(0, |n| async move {
                match n {
                    0 => Some((Ok(Bytes::from_static(STREAM_TEXT.as_bytes())), 1)),
                    1 => {tokio::time::sleep(std::time::Duration::from_millis(30)).await;
                        Some((Err(std::io::Error::other("mock broken connection")), 2))},
                    _ => None,
                }
            });
            Response::builder().header("content-type", "text/event-stream")
                .body(axum::body::Body::from_stream(stream)).unwrap()
        }
        Reply::TimedSse(chunks) => {
            let stream = futures_util::stream::unfold(chunks.into_iter(), |mut chunks| async move {
                let (delay, text) = chunks.next()?;
                tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
                Some((Ok::<_, std::io::Error>(Bytes::from_static(text.as_bytes())), chunks))
            });
            Response::builder().header("content-type", "text/event-stream")
                .body(axum::body::Body::from_stream(stream)).unwrap()
        }
        Reply::Sse => Response::builder()
            .status(StatusCode::OK)
            .header("content-type", "text/event-stream")
            .body(axum::body::Body::from(
                "data: {\"choices\":[{\"delta\":{\"content\":\"你好\"}}]}\n\n\
                 data: {\"choices\":[{\"delta\":{\"content\":\"世界\"}}]}\n\n\
                 data: {\"usage\":{\"prompt_tokens\":21,\"completion_tokens\":13}}\n\n\
                 data: [DONE]\n\n",
            ))
            .unwrap(),
    }
}

/// 假上游的 `/v1/models`：默认回一份 OpenAI 形状的清单；
/// 队列里排了 `Status(…)` 就先按那个回（用来演"上游压根没做这个端点"）。
async fn mock_models(State(inner): State<Arc<MockInner>>, headers: HeaderMap, uri: Uri) -> Response {
    record(&inner, &headers, &uri, "", false, &Value::Null);
    match next_reply(&inner) {
        Reply::Status(code, body) => {
            (StatusCode::from_u16(code).unwrap(), body.to_string()).into_response()
        }
        _ => axum::Json(json!({
            "object": "list",
            "data": [
                {"id": "mock-chat-a", "object": "model"},
                {"id": "mock-chat-a", "object": "model"},
                // 这条故意带上「上游自报的信息」—— 面板的「模型」段要照抄它，
                // 没说的字段（比如能不能收图）就得留空，一个标签都不许编。
                {"id": "mock-embed-b", "object": "model", "owned_by": "mock-vendor",
                 "context_length": 8192, "pricing": {"prompt": "0", "completion": "0"}}
            ]
        }))
        .into_response(),
    }
}

/// 每次请求都记一条：路径、模型名、Authorization、自定义头、有没有带图。
/// GET 没有正文，模型名就记空的。
fn record(
    inner: &Arc<MockInner>,
    headers: &HeaderMap,
    uri: &Uri,
    model: &str,
    has_image: bool,
    body: &Value,
) {
    let custom = headers
        .iter()
        .filter(|(k, _)| k.as_str().starts_with("x-"))
        .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or("").to_string()))
        .collect::<Vec<_>>();
    inner.seen.lock().unwrap().push(Seen {
        path: uri.path().to_string(),
        model: model.to_string(),
        has_image,
        body: body.clone(),
        auth: headers
            .get("authorization")
            .and_then(|h| h.to_str().ok())
            .map(str::to_string),
        custom,
    });
}

fn next_reply(inner: &Arc<MockInner>) -> Reply {
    inner
        .replies
        .lock()
        .unwrap()
        .pop_front()
        .unwrap_or_else(|| inner.default.clone())
}

// ───────────────────────── 网关侧夹具 ─────────────────────────

struct Fixture {
    dir: std::path::PathBuf,
    state: Arc<AppState>,
    /// 建的时候声明了「不要替我勾名字」的渠道（见 ChannelSpec::no_declare）。
    no_declare: std::sync::Mutex<Vec<ChannelId>>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

fn fixture() -> Fixture {
    std::env::remove_var(tokengo_server::crypto::MASTER_KEY_ENV);
    let dir = std::env::temp_dir().join(format!("tokengo-proxy-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let cfg = Config {
        listen: "127.0.0.1:0".into(),
        db_path: dir.join("t.db"),
        master_key_path: dir.join("master.key").to_string_lossy().into_owned(),
        web_dir: None,
       log_dir: None,
 };
    Fixture {
        state: AppState::init(cfg).unwrap(),
        dir,
        no_declare: std::sync::Mutex::new(Vec::new()),
    }
}

const KEY: &str = "test-password";

impl Fixture {
    /// 配好对外 key（客户端拿它连网关）。
    fn with_key(&self) {
        let conn = self.state.conn();
        tokengo_server::db::sessions::set_gateway_key(&conn, &self.state.secrets, KEY).unwrap();
    }

    fn add_channel(&self, name: &str, base_url: &str, spec: ChannelSpec) -> ChannelId {
        let conn = self.state.conn();
        let id = tokengo_server::db::channels::create(
            &conn,
            &tokengo_server::db::channels::NewChannel {
                name: name.into(),
                base_url: base_url.into(),
                enabled: true,
                unwrap_envelope: spec.unwrap_envelope,
                max_concurrent: spec.cap,
            },
        )
        .unwrap();
        if let Some(s) = spec.secret {
            tokengo_server::db::channels::set_secret(&conn, &self.state.secrets, id, &s).unwrap();
        }
        tokengo_server::db::channels::set_headers(&conn, &self.state.secrets, id, &spec.headers).unwrap();
        let models: Vec<_> = spec
            .models
            .iter()
            .map(|(m, u)| {
                let mut mapping = tokengo_server::db::channels::ModelMapping::new(
                    m.clone(),
                    u.clone(),
                    spec.vision.iter().any(|v| v == m),
                );
                mapping.drop_fields = spec
                    .drop_fields
                    .iter()
                    .find(|(name, _)| name == m)
                    .map(|(_, fields)| fields.clone())
                    .unwrap_or_default();
                mapping
            })
            .collect();
        tokengo_server::db::channels::set_models(&conn, id, &models).unwrap();
        if spec.no_declare {
            self.no_declare.lock().unwrap().push(id);
        }
        id
    }

    /// 把这个**模型名**声明到这些渠道上，并让它们按入参顺序先试。
    ///
    /// 模型组那一层已经没有了（v0.11.0）：一个名字 = 勾了它的那些渠道，顺序 = 渠道的
    /// 全局顺序（面板「渠道」页从上到下）。所以这里做两件事：
    ///   1. 替「一个名字都还没勾」的渠道勾上这个名字（绝大多数用例测的是路由/重试/记账，
    ///      不是勾选本身）；
    ///   2. 把入参顺序压成渠道顺序 —— 用例里写 `serve("mock-chat", &[a, b])` 的意思就是
    ///      「先试 a 再试 b」，与在面板上把 a 上移到 b 之前等价。
    ///
    /// 要专门测「没勾就不放行」的用例，建渠道时加 `ChannelSpec { no_declare: true, .. }`。
    fn serve(&self, name: &str, channels: &[ChannelId]) {
        let conn = self.state.conn();
        let pinned = self.no_declare.lock().unwrap().clone();
        for id in channels {
            if pinned.contains(id) {
                continue;
            }
            let has_none = tokengo_server::db::channels::get(&conn, *id)
                .unwrap()
                .map(|c| c.models.is_empty())
                .unwrap_or(false);
            if has_none {
                tokengo_server::db::channels::set_models(
                    &conn,
                    *id,
                    &[tokengo_server::db::channels::ModelMapping::new(name, None, false)],
                )
                .unwrap();
            }
        }
        for (want, id) in channels.iter().enumerate() {
            for _ in 0..channels.len() {
                let order: Vec<i64> = tokengo_server::db::channels::list(&conn)
                    .unwrap()
                    .iter()
                    .map(|l| l.id.0)
                    .collect();
                match order.iter().position(|x| *x == id.0) {
                    Some(cur) if cur > want => {
                        tokengo_server::db::channels::reorder(&conn, *id, true).unwrap();
                    }
                    _ => break,
                }
            }
        }
    }

    fn fix_channel(&self, id: ChannelId, base_url: &str) {
        tokengo_server::db::channels::update(&self.state.conn(), id, "修好的渠道", base_url, true, false, 0)
            .unwrap();
    }

    fn routing(&self, name: &str) -> tokengo_shared::routing::RouteState {
        self.state
            .routing()
            .state(name)
            .cloned()
            .unwrap_or_default()
    }

    /// This oneshot fixture does not run main's diagnostic writer. HTTP body
    /// completion can leave jobs queued when the financial retry worker owns
    /// SQLite; one try_lock-based drain is therefore not a completion barrier.
    async fn flush_diagnostic_writes(&self) {
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            while self.state.pending_writes() > 0 {
                self.state.drain_writes();
                if self.state.pending_writes() > 0 {
                    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                }
            }
        }).await.expect("all queued and in-flight diagnostic writes must finish");
        assert_eq!(self.state.pending_writes(), 0);
    }

    /// 请求级账目：状态 / HTTP / 渠道号 / 错误原因（按 id 升序）。
    fn ledger(&self) -> Vec<(String, Option<i64>, Option<i64>, Option<String>)> {
        let conn = self.state.conn();
        let mut stmt = conn
            .prepare("SELECT status, http_status, channel_id, error FROM requests ORDER BY id")
            .unwrap();
        let v = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        v
    }

    fn request_rows(&self) -> Vec<(String, Option<i64>, i64, i64, i64, Option<String>)> {
        let conn = self.state.conn();
        let mut stmt = conn
            .prepare("SELECT status, channel_id, input_tokens, output_tokens, streamed, error FROM requests ORDER BY id")
            .unwrap();
        let v = stmt
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            })
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        v
    }

    fn attempts(&self) -> Vec<(i64, String, Option<i64>)> {
        let conn = self.state.conn();
        let mut stmt = conn
            .prepare("SELECT channel_id, outcome, http_status FROM attempts ORDER BY request_id, ordinal")
            .unwrap();
        let v = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        v
    }
}

#[derive(Default, Clone)]
struct ChannelSpec {
    secret: Option<String>,
    headers: Vec<(String, String)>,
    models: Vec<(String, Option<String>)>,
    /// 这些模型名在这条渠道上标「能看图」（写模型名，就是 models 里的第一个字段）。
    vision: Vec<String>,
    /// 这条渠道上某个模型名要丢掉的请求体顶层字段：`(模型名, [字段名, …])`。
    drop_fields: Vec<(String, Vec<String>)>,
    /// 这条渠道勾了「响应解包」。
    unwrap_envelope: bool,
    /// 这条渠道「同时最多几发」（0 = 不限）。
    cap: u32,
    /// 认死「一个名字都不勾」：入组时**不要**替我补勾这个组名。
    ///
    /// 夹具默认会补勾（见 `serve`）：没勾 = 不服务，而绝大多数用例
    /// 关心的是路由/重试/记账，不是白名单本身。专门测白名单的用例才用它。
    no_declare: bool,
}

impl ChannelSpec {
    /// 标一个模型名「能看图」。链式用：`ChannelSpec { ..Default::default() }.with_vision("mock-chat")`
    fn with_vision(mut self, model: &str) -> Self {
        self.vision.push(model.into());
        self
    }

    /// 给某个模型名配「要丢的字段」。链式用：`.with_drop_fields("beam-free", &["legacy_vendor_extension"])`
    fn with_drop_fields(mut self, model: &str, fields: &[&str]) -> Self {
        self.drop_fields
            .push((model.into(), fields.iter().map(|f| (*f).to_string()).collect()));
        self
    }
}

async fn post(
    f: &Fixture,
    uri: &str,
    key: Option<&str>,
    body: Value,
) -> (StatusCode, Bytes, Option<String>) {
    let mut b = axum::http::Request::builder()
        .method("POST")
        .uri(uri)
        .header("content-type", "application/json");
    if let Some(k) = key {
        b = b.header("authorization", format!("Bearer {k}"));
    }
    let req = b.body(axum::body::Body::from(body.to_string())).unwrap();
    let resp = app(f.state.clone()).oneshot(req).await.unwrap();
    let status = resp.status();
    let ctype = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20).await.unwrap();
    (status, bytes, ctype)
}

async fn get(f: &Fixture, uri: &str, key: Option<&str>) -> (StatusCode, Value) {
    let mut b = axum::http::Request::builder().method("GET").uri(uri);
    if let Some(k) = key {
        b = b.header("authorization", format!("Bearer {k}"));
    }
    let resp = app(f.state.clone())
        .oneshot(b.body(axum::body::Body::empty()).unwrap())
        .await
        .unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

const CHAT: &str = "/v1/chat/completions";

// ───────────────────────── 验收点 5：对外 key ─────────────────────────

#[tokio::test]
async fn v1_needs_the_gateway_key() {
    let f = fixture();
    let m = start_mock(Reply::Ok).await;
    f.with_key();
    let channel = f.add_channel("mock", &m.base, ChannelSpec::default());
    f.serve("mock-chat", &[channel]);

    // 没带 key
    let (s, _, _) = post(&f, CHAT, None, json!({"model": "mock-chat", "messages": []})).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "没 key 不许转发");

    // key 不对
    let (s, _, _) = post(&f, CHAT, Some("wrong"), json!({"model": "mock-chat", "messages": []})).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    // 带上就通
    let (s, _, _) = post(&f, CHAT, Some(KEY), json!({"model": "mock-chat", "messages": []})).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(m.count(), 1, "只应该真发出去一次");
}

/// 反证：一个 key 都没配的时候必须一律拒绝，绝不能"没配就放行"。
#[tokio::test]
async fn without_any_configured_key_everything_is_refused() {
    let f = fixture();
    let m = start_mock(Reply::Ok).await;
    let channel = f.add_channel("mock", &m.base, ChannelSpec::default());
    f.serve("mock-chat", &[channel]);

    let (s, _, _) = post(&f, CHAT, Some(KEY), json!({"model": "mock-chat", "messages": []})).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    assert_eq!(m.count(), 0, "没配 key 就一个字节都不该发出去");
}

// ───────────────────────── 正常转发 + 记账 ─────────────────────────

#[tokio::test]
async fn a_plain_chat_request_is_forwarded_and_accounted() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Ok).await;
    let channel = f.add_channel("mock", &m.base, ChannelSpec { secret: Some("sk-mock".into()), ..Default::default() });
    f.serve("mock-chat", &[channel]);

    let (s, body, ctype) = post(
        &f,
        CHAT,
        Some(KEY),
        json!({"model": "mock-chat", "messages": [{"role": "user", "content": "你好"}]}),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert!(ctype.unwrap().contains("json"));
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["choices"][0]["message"]["content"], "你好");

    // 上游确实收到了：路径对、正文里的 model 是 auto、带上了这条渠道的 key
    let seen = m.seen();
    assert_eq!(seen[0].path, "/v1/chat/completions");
    assert_eq!(seen[0].model, "mock-chat");
    assert_eq!(seen[0].auth.as_deref(), Some("Bearer sk-mock"));

    // 记账：一条请求 + 一条尝试，token 记上了
    let rows = f.request_rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0, "ok");
    assert_eq!(rows[0].1, Some(channel.0));
    assert_eq!((rows[0].2, rows[0].3), (11, 7), "token 账");
    assert_eq!(f.attempts(), vec![(channel.0, "success".to_string(), Some(200))]);
}

/// 按渠道改名 + 自定义请求头（含逐请求模板）真的发出去了。
#[tokio::test]
async fn per_channel_model_names_and_custom_headers_reach_the_upstream() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Ok).await;
    let channel = f.add_channel(
        "command-go",
        &m.base,
        ChannelSpec {
            secret: Some("sk-cg".into()),
            headers: vec![
                ("x-opencode-client".into(), "cli".into()),
                ("x-opencode-session".into(), "{{uuid}}".into()),
            ],
            models: vec![("mock-chat".into(), Some("deepseek/deepseek-v4.1-flash".into()))],
            vision: vec![],
            ..Default::default()
        },
    );
    f.serve("mock-chat", &[channel]);

    for _ in 0..2 {
        let (s, _, _) = post(&f, CHAT, Some(KEY), json!({"model": "mock-chat", "messages": []})).await;
        assert_eq!(s, StatusCode::OK);
    }

    let seen = m.seen();
    assert_eq!(seen.len(), 2);
    assert_eq!(
        seen[0].model, "deepseek/deepseek-v4.1-flash",
        "这条渠道认的上游模型名要替换上去"
    );
    let sess = |i: usize| {
        seen[i]
            .custom
            .iter()
            .find(|(k, _)| k == "x-opencode-session")
            .map(|(_, v)| v.clone())
            .unwrap()
    };
    assert_ne!(sess(0), sess(1), "{{uuid}} 必须逐请求换新的");
    assert!(seen[0]
        .custom
        .iter()
        .any(|(k, v)| k == "x-opencode-client" && v == "cli"));
}

// ───────────────────────── 验收点 1/2/3：真故障切换 ─────────────────────────

#[tokio::test]
async fn a_dead_primary_is_retried_then_the_next_channel_takes_over() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Ok).await;
    let dead = f.add_channel("坏渠道", "http://127.0.0.1:59999/v1", ChannelSpec::default());
    let good = f.add_channel("好渠道", &m.base, ChannelSpec::default());
    f.serve("mock-chat", &[dead, good]);

    let (s, body, _) = post(&f, CHAT, Some(KEY), json!({"model": "mock-chat", "messages": []})).await;
    assert_eq!(s, StatusCode::OK, "客户端必须拿到成功响应");
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["choices"][0]["message"]["content"], "你好");

    // 尝试级：坏渠道 3 次全败（1 + 2 次重试），好渠道 1 次成功
    let att = f.attempts();
    assert_eq!(att.len(), 4, "应该是 3 次失败 + 1 次成功：{att:?}");
    assert!(att[..3].iter().all(|(l, o, _)| *l == dead.0 && o == "channel_fault"));
    assert_eq!(att[3], (good.0, "success".to_string(), Some(200)));
    assert_eq!(m.count(), 1);

    // 成功结果只更新诊断观察；首次成功不累计历史切换次数。
    let st = f.routing("mock-chat");
    assert_eq!(st.active, Some(good), "当前渠道应该是第二条");
    assert_eq!(st.switch_count, 0,"first successful diagnostic observation is not a remembered source switch");
    let now = tokengo_server::db::now_ms();
    let probe = st.next_probe_at_ms.expect("要记下回切检查点");
    let delta = probe - now;
    assert!(
        (9 * 60 * 1000..=10 * 60 * 1000 + 5000).contains(&delta),
        "检查点该在 10 分钟后，实际差 {delta} ms"
    );

    // 下一请求重新尝试首选渠道，再切换到正常渠道。
    let (s, _, _) = post(&f, CHAT, Some(KEY), json!({"model": "mock-chat", "messages": []})).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(m.count(), 2);
    assert_eq!(f.attempts().len(), 8);
}

/// 所有渠道都坏 → 客户端拿到明确的 502，账上记 failed。
#[tokio::test]
async fn everything_down_returns_a_clear_502() {
    let f = fixture();
    f.with_key();
    let a = f.add_channel("坏渠道A", "http://127.0.0.1:59998/v1", ChannelSpec::default());
    let b = f.add_channel("坏渠道B", "http://127.0.0.1:59997/v1", ChannelSpec::default());
    f.serve("mock-chat", &[a, b]);

    let (s, body, _) = post(&f, CHAT, Some(KEY), json!({"model": "mock-chat", "messages": []})).await;
    assert_eq!(s, StatusCode::BAD_GATEWAY);
    let v: Value = serde_json::from_slice(&body).unwrap();
    let msg = v["error"]["message"].as_str().unwrap();
    assert!(msg.contains("所有渠道都失败了"), "错误要说清楚：{msg}");

    f.flush_diagnostic_writes().await;
    assert_eq!(f.attempts().len(), 6, "两条渠道各 3 次尝试");
    let rows = f.request_rows();
    assert_eq!(rows.len(), 1, "one failed HTTP request must produce one final request row");
    assert_eq!(rows[0].0, "failed");
    assert!(rows[0].5.as_deref().unwrap().contains("坏渠道B"));
}

fn assert_no_model_cooldowns(conn: &rusqlite::Connection) {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM model_cooldowns", [], |r| r.get(0)).unwrap();
    assert_eq!(count, 0);
}

/// 重试只影响当前请求，下一请求无需等待。
#[tokio::test]
async fn three_failures_do_not_block_the_next_request() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Ok).await;
    let a = f.add_channel("时好时坏的渠道", &m.base, ChannelSpec::default());
    f.serve("mock-chat", &[a]);

    // 两发 500 之后成功：客户端拿到正常回复，账上清零、没有任何冷却
    {
        let mut q = m.inner.replies.lock().unwrap();
        q.push_back(Reply::Status(500, "flaky"));
        q.push_back(Reply::Status(500, "flaky"));
    }
    let (s, body, _) = post(&f, CHAT, Some(KEY), json!({"model": "mock-chat", "messages": []})).await;
    assert_eq!(s, StatusCode::OK, "第三次重试该成功");
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["choices"][0]["message"]["content"], "你好");
    let att = f.attempts();
    assert_eq!(att.len(), 3, "失败两次 + 成功一次：{att:?}");
    assert_eq!(att[0].1, "channel_fault");
    assert_eq!(att[1].1, "channel_fault");
    assert_eq!(att[2].1, "success");
    assert_no_model_cooldowns(&f.state.conn());

    // 连续三次失败，原样返回最后一次上游错误。
    for _ in 0..3 { m.inner.replies.lock().unwrap().push_back(Reply::Status(500, "dead")); }
    let (s, _, _) = post(&f, CHAT, Some(KEY), json!({"model": "mock-chat", "messages": []})).await;
    assert_eq!(s, StatusCode::INTERNAL_SERVER_ERROR);
    let att = f.attempts();
    assert_eq!(att.len(), 6, "第二发请求该重试到第三次失败：{att:?}");
    assert_no_model_cooldowns(&f.state.conn());
    let count = m.count();
    let (s, _, _) = post(&f, CHAT, Some(KEY), json!({"model": "mock-chat", "messages": []})).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(m.count(), count + 1);
}

/// 上游真回了 500/429（不是网络错）也一样算渠道的毛病，重试 + 切换。
#[tokio::test]
async fn upstream_5xx_is_a_channel_fault_and_triggers_a_switch() {
    let f = fixture();
    f.with_key();
    let bad = start_mock(Reply::Status(500, "upstream exploded")).await;
    let good = start_mock(Reply::Ok).await;
    let a = f.add_channel("会500的渠道", &bad.base, ChannelSpec::default());
    let b = f.add_channel("好渠道", &good.base, ChannelSpec::default());
    f.serve("mock-chat", &[a, b]);

    let (s, _, _) = post(&f, CHAT, Some(KEY), json!({"model": "mock-chat", "messages": []})).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(bad.count(), 3, "5xx 要重试到第三次失败");
    assert_eq!(good.count(), 1);
    assert_eq!(f.routing("mock-chat").active, Some(b));
}

// ───────────────────────── 验收点 5：反证 ─────────────────────────

/// 反证（关键）：客户端自己写错（400）**不许**重试、不许换渠道。
/// 上一轮就是因为把 4xx 计进冷却，客户端连发几次错模型名就把唯一一条向量渠道打死了。
#[tokio::test]
async fn client_errors_are_returned_as_is_and_never_switch_channels() {
    let f = fixture();
    f.with_key();
    let bad = start_mock(Reply::Status(400, r#"{"error":{"message":"model not found"}}"#)).await;
    let good = start_mock(Reply::Ok).await;
    let a = f.add_channel("首选", &bad.base, ChannelSpec::default());
    let b = f.add_channel("备选", &good.base, ChannelSpec::default());
    f.serve("mock-chat", &[a, b]);

    for _ in 0..6 {
        let (s, body, _) = post(&f, CHAT, Some(KEY), json!({"model": "mock-chat", "messages": []})).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "上游的 400 要原样传给客户端");
        let v: Value = serde_json::from_slice(&body).unwrap();
        assert!(v["error"]["message"].as_str().unwrap().contains("model not found"));
    }

    f.flush_diagnostic_writes().await;

    assert_eq!(bad.count(), 6, "每次只该打一次（不重试）");
    assert_eq!(good.count(), 0, "备选渠道一次都不该被叫");
    assert_eq!(f.attempts().len(), 6, "六次请求 = 六次尝试，没有重试");
    assert!(
        f.attempts().iter().all(|(_, o, _)| o == "client_fault"),
        "要记成 client_fault，不能算渠道的毛病"
    );

    let st = f.routing("mock-chat");
    assert_eq!(st.active, None, "client errors must not create active-source routing memory");
    assert_eq!(st.switch_count, 0);
    assert_eq!(st.next_probe_at_ms, None);

    // 账上也不该算成渠道的锅
    let rows = f.request_rows();
    assert_eq!(rows.len(), 6, "six HTTP errors must produce six final request rows: {rows:?}");
    assert!(rows.iter().all(|r| r.0 == "client_error"), "{rows:?}");

    // 冷却表里也必须是干净的：客户端写错六次，一次都不许记到渠道头上
    assert_no_model_cooldowns(&f.state.conn());
}

/// 模型名压根没配 → 404，一次上游请求都不发。
#[tokio::test]
async fn an_unknown_model_is_404_without_touching_any_channel() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Ok).await;
    let channel = f.add_channel("mock", &m.base, ChannelSpec::default());
    f.serve("mock-chat", &[channel]);

    let (s, body, _) = post(&f, CHAT, Some(KEY), json!({"model": "no-such", "messages": []})).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let v: Value = serde_json::from_slice(&body).unwrap();
    let msg = v["error"]["message"].as_str().unwrap();
    assert!(msg.contains("这里没有") && msg.contains("勾上"), "文案要说清去哪儿勾上：{msg}");
    // **别在报错里点名某个具体模型名**（老文案写着「或者打 auto」）：线上不一定有那个名字，
    // 用户照着打反而又撞一个 404。
    assert!(!msg.contains("mock-chat"), "报错不该点名别的模型名：{msg}");
    assert_eq!(m.count(), 0);
    // 账上**要有一条**，记成 client_error（客户端写错名字），带上 HTTP 状态与原因。
    // 为什么改主意（2026-10-18）：面板「请求」页是用户排障的第一站，
    // 以前这三类 404 一条都不记，用户看到的是「客户端报 404、面板上干干净净」，只能靠猜。
    // 注意：只记请求级（attempt 级仍然空 —— 一次上游都没打过）。
    let rows = f.ledger();
    assert_eq!(rows.len(), 1, "路由不出去也要留一条账：{rows:?}");
    let (status, http, channel, err) = &rows[0];
    assert_eq!(status, "client_error");
    assert_eq!(*http, Some(404));
    assert_eq!(*channel, None, "没打过任何渠道，别挂渠道号");
    assert!(err.as_deref().unwrap_or("").contains("这里没有"), "{err:?}");
    assert!(f.attempts().is_empty(), "一次上游都没打过，不该有 attempt 行");
}

/// 名字勾了、但渠道停用了 → 404 说清是哪条渠道，而且**要留一条账**
/// （面板「请求」页是用户排障的第一站）。
#[tokio::test]
async fn a_name_whose_channels_are_all_off_is_404_and_recorded() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Ok).await;
    let channel = f.add_channel(
        "停用的渠道",
        &m.base,
        ChannelSpec {
            models: vec![("mock-chat".into(), None)],
            ..Default::default()
        },
    );
    f.serve("mock-chat", &[channel]);
    tokengo_server::db::channels::set_enabled(&f.state.conn(), channel, false).unwrap();

    let (s, body, _) = post(&f, CHAT, Some(KEY), json!({"model": "mock-chat", "messages": []})).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let v: Value = serde_json::from_slice(&body).unwrap();
    let msg = v["error"]["message"].as_str().unwrap();
    assert!(
        msg.contains("一条可用渠道都没有") && msg.contains("停用的渠道"),
        "要说清是哪条渠道停了：{msg}"
    );
    assert_eq!(m.count(), 0, "停用的渠道一个字节都不许发出去");

    let rows = f.ledger();
    assert_eq!(rows.len(), 1, "要留一条账：{rows:?}");
    assert_eq!(rows[0].0, "client_error");
    assert_eq!(rows[0].1, Some(404));
}

/// 组里全是停用的渠道 = 对外不该暴露，打了要 404 而不是 500。
#[tokio::test]
async fn a_name_whose_channels_are_all_disabled_is_404() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Ok).await;
    let channel = f.add_channel("停用的渠道", &m.base, ChannelSpec::default());
    f.serve("mock-chat", &[channel]);
    tokengo_server::db::channels::update(&f.state.conn(), channel, "停用的渠道", &m.base, false, false, 0).unwrap();

    let (s, _, _) = post(&f, CHAT, Some(KEY), json!({"model": "mock-chat", "messages": []})).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert_eq!(m.count(), 0, "停用的渠道一个字节都不许发出去");
}

/// 勾了别的名字的渠道，**不会收到这个名字的请求** —— 哪怕它排在这条链的最前面。
#[tokio::test]
async fn a_channel_that_declared_other_names_never_receives_this_name() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Ok).await;
    // 排在前面、base_url 也是坏的：它要是被选中，账上一定看得见
    let other = f.add_channel(
        "勾了别的名字的渠道",
        "http://127.0.0.1:1/v1",
        ChannelSpec {
            models: vec![("别的名字".into(), None)],
            ..Default::default()
        },
    );
    let mine = f.add_channel(
        "勾了这个名字的渠道",
        &m.base,
        ChannelSpec {
            models: vec![("mock-chat".into(), None)],
            ..Default::default()
        },
    );
    f.serve("mock-chat", &[other, mine]);

    let (s, _, _) = post(&f, CHAT, Some(KEY), json!({"model": "mock-chat", "messages": []})).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(m.count(), 1, "只发了一发");
    let att = f.attempts();
    assert_eq!(att.len(), 1, "一次就成，说明坏的那条没被碰过：{att:?}");
    assert_eq!(att[0].0, mine.0, "发给的是勾了这个名字的那条：{att:?}");
}

/// 一个名字没人勾 → 404，文案指向「去哪儿勾上」；勾上之后立刻能打。
///
/// 这就是「勾选就是白名单」在路由上的落点（v0.9.0 起是严格版；v0.11.0 起模型组那一层
/// 拿掉了，渠道直接服务它勾选的那些名字）。
#[tokio::test]
async fn a_name_nobody_declares_is_404_and_says_where_to_go() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Ok).await;
    let picky = f.add_channel(
        "挑名字的渠道",
        "http://127.0.0.1:1/v1", // 真发过去必失败；这条渠道本来就不该被选中
        ChannelSpec {
            models: vec![("别的名字".into(), None)],
            ..Default::default()
        },
    );
    let blank = f.add_channel(
        "一个都没勾的渠道",
        &m.base,
        ChannelSpec {
            no_declare: true,
            ..Default::default()
        },
    );
    f.serve("mock-chat", &[picky, blank]);

    let (s, body, _) = post(&f, CHAT, Some(KEY), json!({"model": "mock-chat", "messages": []})).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "谁都没勾 → 404");
    let v: Value = serde_json::from_slice(&body).unwrap();
    let msg = v["error"]["message"].as_str().unwrap();
    assert!(
        msg.contains("这里没有") && msg.contains("勾上"),
        "文案要指向「去面板把这个名字勾上」：{msg}"
    );
    assert_eq!(m.count(), 0, "一个字节都不许发出去");

    // 勾上这个名字之后，请求就发给它了（勾了才有放行）。
    tokengo_server::db::channels::set_models(
        &f.state.conn(),
        blank,
        &[tokengo_server::db::channels::ModelMapping::new(
            "mock-chat", None, false,
        )],
    )
    .unwrap();
    let (s, _, _) = post(&f, CHAT, Some(KEY), json!({"model": "mock-chat", "messages": []})).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(m.count(), 1, "勾上之后只发一发（挑名字那条仍被跳过）");
    let seen = m.seen();
    assert_eq!(seen[0].model.as_str(), "mock-chat", "没配别名就是原名透传");
}

/// 请求体不是 JSON / 缺 model：这是客户端自己的错，400，且不碰渠道。
#[tokio::test]
async fn a_malformed_body_is_a_400() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Ok).await;
    let channel = f.add_channel("mock", &m.base, ChannelSpec::default());
    f.serve("mock-chat", &[channel]);

    let req = axum::http::Request::builder()
        .method("POST")
        .uri(CHAT)
        .header("authorization", format!("Bearer {KEY}"))
        .body(axum::body::Body::from("这不是 json"))
        .unwrap();
    let resp = app(f.state.clone()).oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);

    let (s, _, _) = post(&f, CHAT, Some(KEY), json!({"messages": []})).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "缺 model 也是 400");
    assert_eq!(m.count(), 0);
}

// ───────────────────────── 流式 ─────────────────────────

#[tokio::test]
async fn learned_output_caps_only_bound_omitted_defaults_and_context_errors_still_fall_back() {
    let f = fixture();
    f.with_key();
    let small = start_mock(Reply::Ok).await;
    let a = f.add_channel("small", &small.base, ChannelSpec::default());
    f.serve("caps", &[a]);
    let learned_count = || f.state.conn().query_row(
        "SELECT count(*) FROM settings WHERE key LIKE 'learned_output_cap:v2:%'", [],
        |row| row.get::<_, i64>(0),
    ).unwrap();

    // An upstream cap error never permits changing a client's explicit limit.
    small.inner.replies.lock().unwrap().push_back(Reply::Status(400,
        r#"{"error":{"message":"max_tokens must be less than or equal to 64"}}"#));
    let (status, _, _) = post(&f, CHAT, Some(KEY), json!({"model":"caps","messages":[],"max_tokens":256})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(small.count(), 1, "explicit 256 must not be retried as 64");
    assert_eq!(small.seen()[0].body["max_tokens"], 256);
    assert_eq!(learned_count(), 0, "explicit requests must not silently establish a retry cap");

    // Only the gateway's omitted-limit default may be bounded and retried.
    small.inner.replies.lock().unwrap().push_back(Reply::Status(400,
        r#"{"error":{"message":"max_tokens must be less than or equal to 64"}}"#));
    let (status, _, _) = post(&f, CHAT, Some(KEY), json!({"model":"caps","messages":[]})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(small.count(), 3);
    assert_eq!(small.seen()[1].body["max_tokens"], 4096);
    assert_eq!(small.seen()[2].body["max_tokens"], 64);
    assert_eq!(learned_count(), 1);
    let (status, _, _) = post(&f, CHAT, Some(KEY), json!({"model":"caps","messages":[]})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(small.count(), 4);
    assert_eq!(small.seen()[3].body["max_tokens"], 64, "known limits must bound subsequent omitted defaults");

    // Once known, an explicit over-limit request is refused before dispatch.
    f.flush_diagnostic_writes().await;
    let attempts_before = f.attempts().len();
    let (status, body, _) = post(&f, CHAT, Some(KEY), json!({"model":"caps","messages":[],"max_tokens":256})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let error: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(error["error"]["type"], "source_output_limit");
    assert_eq!(small.count(), 4);
    f.flush_diagnostic_writes().await;
    assert_eq!(f.attempts().len(), attempts_before, "pre-dispatch rejection must not create an upstream attempt");
    let (status, _, _) = post(&f, CHAT, Some(KEY), json!({"model":"caps","messages":[],"max_tokens":64})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(small.seen()[4].body["max_tokens"], 64, "an allowed explicit cap remains unchanged");

    let wide = start_mock(Reply::Ok).await;
    let b = f.add_channel("wide", &wide.base, ChannelSpec::default());
    f.serve("other", &[b]);
    let (status, _, _) = post(&f, CHAT, Some(KEY), json!({"model":"other","messages":[],"max_tokens":256})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(wide.seen()[0].body["max_tokens"], 256, "learned caps must not leak to another channel");

    // A context failure still moves to another declared source, without
    // retrying the first source or copying its learned output cap.
    small.inner.replies.lock().unwrap().push_back(Reply::Status(400,
        r#"{"error":{"code":"context_length_exceeded","message":"maximum context length exceeded"}}"#));
    for id in [a, b] {
        let conn = f.state.conn();
        let mut mappings = tokengo_server::db::channels::get(&conn,id).unwrap().unwrap().models;
        mappings.push(tokengo_server::db::channels::ModelMapping::new("long",None,false));
        tokengo_server::db::channels::set_models(&conn,id,&mappings).unwrap();
    }
    f.serve("long", &[a,b]);
    let (status, _, _) = post(&f, CHAT, Some(KEY), json!({"model":"long","messages":[]})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(small.count(), 6, "context rejection is not retried on the same channel");
    assert_eq!(wide.count(), 2);
    assert_eq!(wide.seen()[1].body["max_tokens"], 4096);
}

#[tokio::test]
async fn streaming_is_passed_through_and_usage_is_scraped() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Ok).await;
    m.inner.replies.lock().unwrap().push_back(Reply::Sse);
    let channel = f.add_channel("mock", &m.base, ChannelSpec::default());
    f.serve("mock-chat", &[channel]);

    let (s, body, ctype) = post(
        &f,
        CHAT,
        Some(KEY),
        json!({"model": "mock-chat", "stream": true, "messages": []}),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    assert!(
        ctype.unwrap().contains("text/event-stream"),
        "流式的 content-type 要传下去"
    );
    let text = String::from_utf8_lossy(&body);
    assert!(text.contains("你好"), "内容要真转发：{text}");
    assert!(text.contains("[DONE]"));

    let rows = f.request_rows();
    assert_eq!(rows[0].0, "ok");
    assert_eq!(rows[0].4, 1, "要记成流式");
    assert_eq!((rows[0].2, rows[0].3), (21, 13), "SSE 里的 usage 要抠出来记账");
}

// An error after committing data must reach the client without losing the
// already-delivered prefix. A buffered to_bytes() would discard that prefix.
async fn native_chat_stream(f: &Fixture, model: &str) -> (String, Option<String>) {
    use futures_util::StreamExt;
    let req = axum::http::Request::builder()
        .method("POST")
        .uri(CHAT)
        .header("authorization", format!("Bearer {KEY}"))
        .header("content-type", "application/json")
        .body(axum::body::Body::from(
            json!({"model":model,"stream":true,"messages":[]}).to_string(),
        ))
        .unwrap();
    let response = app(f.state.clone()).oneshot(req).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let mut stream = response.into_body().into_data_stream();
    let mut bytes = Vec::new();
    let mut error = None;
    while let Some(chunk) = stream.next().await {
        assert!(error.is_none(), "the stream continued after a terminal error");
        match chunk {
            Ok(chunk) => bytes.extend_from_slice(&chunk),
            Err(e) => error = Some(e.to_string()),
        }
    }
    f.flush_diagnostic_writes().await;
    (String::from_utf8(bytes).unwrap(), error)
}

#[tokio::test]
async fn a_clean_eof_without_a_terminal_event_is_not_a_success_or_retried() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Status(200,
        "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"{\"}}]}}]}\n\n")).await;
    let channel = f.add_channel("partial", &m.base, ChannelSpec::default());
    f.serve("partial", &[channel]);
    let (body, error) = native_chat_stream(&f, "partial").await;
    assert!(body.contains("tool_calls"));
    assert!(error.unwrap().contains("结束标记"));
    let rows = f.request_rows();
    assert_eq!(rows[0].0, "failed", "clean HTTP EOF is not proof of a complete answer");
    assert!(rows[0].5.as_deref().unwrap_or("").contains("结束标记"));
    assert_eq!(m.count(), 1, "never retry an already delivered tool call");
}

// ───────────────────────── 验收点 6：客户端断开 ─────────────────────────

/// 反证：客户端中途断开，**不算渠道的账**，请求记成 canceled。
#[tokio::test]
async fn a_client_that_hangs_up_is_recorded_as_canceled() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Ok).await;
    m.inner.replies.lock().unwrap().push_back(Reply::Slow(1500));
    let channel = f.add_channel("慢渠道", &m.base, ChannelSpec::default());
    f.serve("mock-chat", &[channel]);

    let req = axum::http::Request::builder()
        .method("POST")
        .uri(CHAT)
        .header("authorization", format!("Bearer {KEY}"))
        .body(axum::body::Body::from(
            json!({"model": "mock-chat", "messages": []}).to_string(),
        ))
        .unwrap();
    let state = f.state.clone();
    let handle = tokio::spawn(async move {
        let _ = app(state).oneshot(req).await;
    });

    // 等它真打到上游了再"拔线"
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
    while m.count() == 0 && std::time::Instant::now() < deadline {
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(m.count(), 1, "上游应该已经收到了请求");
    handle.abort();
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;

    assert_no_model_cooldowns(&f.state.conn());
    let rows = f.request_rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        rows[0].0, "canceled",
        "客户端断开要记 canceled（默认的 failed 会冤枉这条渠道）：{rows:?}"
    );
    assert!(
        rows[0].5.as_deref().unwrap().contains("客户端断开"),
        "要说清是客户端断了：{:?}",
        rows[0].5
    );
}

// ───────────────────────── 验收点 4：后台探活回切 ─────────────────────────

#[tokio::test]
async fn the_prober_switches_back_once_the_primary_recovers() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Ok).await;
    let first = f.add_channel(
        "首选",
        "http://127.0.0.1:59996/v1",
        ChannelSpec {
            models: vec![("mock-chat".into(), Some("real-model".into()))],
            ..Default::default()
        },
    );
    let second = f.add_channel("备选", &m.base, ChannelSpec::default());
    f.serve("mock-chat", &[first, second]);

    // 先让首选真坏一次，制造一次切换
    let (s, _, _) = post(&f, CHAT, Some(KEY), json!({"model": "mock-chat", "messages": []})).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(f.routing("mock-chat").active, Some(second));

    // 首选修好了 + 把检查点提前到点
    f.fix_channel(first, &m.base);
    {
        let now = tokengo_server::db::now_ms();
        let mut st = f.routing("mock-chat");
        st.next_probe_at_ms = Some(now - 1);
        f.state.routing().restore("mock-chat", st);
    }

    let out = tokengo_server::prober::tick(&f.state, tokengo_server::db::now_ms()).await;
    assert_eq!(out.len(), 1, "到点的组应该被探：{out:?}");
    assert_eq!(
        out[0].outcome,
        tokengo_server::prober::ProbeOutcome::SwitchedBack
    );

    let st = f.routing("mock-chat");
    assert_eq!(st.active, Some(first), "首选活了就该切回来");
    assert_eq!(st.next_probe_at_ms, None, "回切后清掉检查点");
    assert_eq!(st.switch_count, 1, "only the explicit diagnostic probe changes its previous observed source");
    assert_eq!(f.request_rows().len(), 1, "探活不许写记账");
}

/// 反证：探活本身被上游判成 400（模型名不对）时**什么都不许动** ——
/// 不能凭一个 400 就把账号切成坏的，也不能把检查点推走。
#[tokio::test]
async fn an_inconclusive_probe_changes_nothing() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Status(400, "bad model name")).await;
    let first = f.add_channel(
        "首选",
        &m.base,
        ChannelSpec {
            models: vec![("mock-chat".into(), Some("real-model".into()))],
            ..Default::default()
        },
    );
    let second = f.add_channel("备选", "http://127.0.0.1:59995/v1", ChannelSpec::default());
    f.serve("mock-chat", &[first, second]);

    // 手工把状态摆成"切到了备选、检查点到点"
    let now = tokengo_server::db::now_ms();
    {
        let ids = [first, second];
        let mut r = f.state.routing();
        r.attempt_order("mock-chat", &ids, now);
        r.on_channel_exhausted("mock-chat", first, &ids, now);
    }
    let before = f.routing("mock-chat");
    {
        let mut st = before.clone();
        st.next_probe_at_ms = Some(now - 1);
        f.state.routing().restore("mock-chat", st);
    }

    let out = tokengo_server::prober::tick(&f.state, now).await;
    assert_eq!(out.len(), 1);
    assert!(
        matches!(
            out[0].outcome,
            tokengo_server::prober::ProbeOutcome::Inconclusive(_)
        ),
        "400 只能得出「没结论」：{out:?}"
    );
    let after = f.routing("mock-chat");
    assert_eq!(after.active, Some(second), "当前渠道不许变");
    assert_eq!(after.switch_count, before.switch_count, "切换次数不许变");
}

/// 探活真失败（连不上）→ 检查点往后推一个间隔，状态机不会变成"每次请求都戳坏渠道"。
#[tokio::test]
async fn a_failing_probe_pushes_the_checkpoint_forward() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Ok).await;
    let first = f.add_channel(
        "首选",
        "http://127.0.0.1:59994/v1",
        ChannelSpec {
            models: vec![("mock-chat".into(), Some("real-model".into()))],
            ..Default::default()
        },
    );
    let second = f.add_channel("备选", &m.base, ChannelSpec::default());
    f.serve("mock-chat", &[first, second]);

    let now = tokengo_server::db::now_ms();
    {
        let ids = [first, second];
        let mut r = f.state.routing();
        r.attempt_order("mock-chat", &ids, now);
        r.on_channel_exhausted("mock-chat", first, &ids, now);
    }
    {
        let mut st = f.routing("mock-chat");
        st.next_probe_at_ms = Some(now - 1);
        f.state.routing().restore("mock-chat", st);
    }

    let out = tokengo_server::prober::tick(&f.state, now).await;
    assert_eq!(out[0].outcome, tokengo_server::prober::ProbeOutcome::StillDown);

    let st = f.routing("mock-chat");
    assert_eq!(st.active, Some(second));
    let probe = st.next_probe_at_ms.unwrap();
    assert!(probe > now + 9 * 60 * 1000, "检查点要往后推，实际 {probe}");
}

/// 探活不许拿虚拟组名 `auto` 去发（那一定 400）：没配模型名就跳过并说明原因。
#[tokio::test]
async fn probing_skips_a_channel_without_any_model_name() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Ok).await;
    let channel = f.add_channel(
        "没配模型名的渠道",
        &m.base,
        ChannelSpec {
            no_declare: true, // 这条渠道就是要「一个名字都没配」
            ..Default::default()
        },
    );
    f.serve("mock-chat", &[channel]);
    {
        let mut r = f.state.routing();
        r.restore(
            "mock-chat",
            tokengo_shared::routing::RouteState {
                active: Some(channel),
                next_probe_at_ms: Some(tokengo_server::db::now_ms() - 1),
                switch_count: 0,
                last_switch_at_ms: None,
            },
        );
    }

    let out = tokengo_server::prober::tick(&f.state, tokengo_server::db::now_ms()).await;
    assert!(
        matches!(
            out[0].outcome,
            tokengo_server::prober::ProbeOutcome::Skipped(_)
        ),
        "{out:?}"
    );
    assert_eq!(m.count(), 0, "拿 auto 去探是白探，不如不探");
}

// ───────────────────────── /v1/models ─────────────────────────

/// `/v1/models` 只列真能用的名字；勾选过模型时**多一条保留名 auto**。
#[tokio::test]
async fn models_lists_only_what_really_works() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Ok).await;
    let a = f.add_channel(
        "a",
        &m.base,
        ChannelSpec {
            models: vec![("mock-chat".into(), None), ("bge-m3".into(), None)],
            ..Default::default()
        },
    );
    let b = f.add_channel("b", "http://127.0.0.1:59993/v1", ChannelSpec::default());
    f.serve("mock-chat", &[a]);
    f.serve("bge-m3", &[a, b]);
    f.serve("只剩停用渠道的名字", &[b]);
    tokengo_server::db::channels::update(&f.state.conn(), b, "b", "http://127.0.0.1:59993/v1", false, false, 0)
        .unwrap();

    let (s, v) = get(&f, "/v1/models", Some(KEY)).await;
    assert_eq!(s, StatusCode::OK);
    let ids: Vec<String> = v["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_str().unwrap().to_string())
        .collect();
    // auto 排在最前（它不是某一个模型名），其余按名字排；
    // 「只剩停用渠道的名字」不该出现 —— 一条能用的渠道都没有。
    assert_eq!(
        ids,
        vec!["auto".to_string(), "bge-m3".to_string(), "mock-chat".to_string()]
    );

    // 没 key 不给看
    let (s, _) = get(&f, "/v1/models", None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

// ───────────────────────── 向量端点 ─────────────────────────

#[tokio::test]
async fn embeddings_go_to_their_own_route() {
    let f = fixture();
    f.with_key();
    let chat_mock = start_mock(Reply::Ok).await;
    let vec_mock = start_mock(Reply::Ok).await;
    let chat_channel = f.add_channel("对话渠道", &chat_mock.base, ChannelSpec::default());
    let vec_channel = f.add_channel("向量渠道", &vec_mock.base, ChannelSpec::default());
    f.serve("mock-chat", &[chat_channel]);
    f.serve("bge-m3", &[vec_channel]);

    let (s, _, _) = post(&f, "/v1/embeddings", Some(KEY), json!({"model": "bge-m3", "input": "你好"})).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(vec_mock.count(), 1);
    assert_eq!(chat_mock.count(), 0, "向量请求不许跑到对话渠道上");
    let seen = vec_mock.seen();
    assert_eq!(seen[0].path, "/v1/embeddings");
}

/// 一次上游都没打时：**请求级**要有且只有一条 client_error 账（让用户看得见这次没成），
/// **尝试级**必须一行都没有（没打过就是没打过）。
///
/// 2026-10-18 调整口径：以前是「一条都不记」，结果是面板上「客户端报 404、这里干干净净」。
#[tokio::test]
async fn failed_before_any_attempt_records_the_request_but_no_attempt() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Ok).await;
    let channel = f.add_channel("停用的渠道", &m.base, ChannelSpec::default());
    f.serve("mock-chat", &[channel]);
    tokengo_server::db::channels::update(&f.state.conn(), channel, "停用的渠道", &m.base, false, false, 0).unwrap();

    let _ = post(&f, CHAT, Some(KEY), json!({"model": "mock-chat", "messages": []})).await;
    let rows = f.ledger();
    assert_eq!(rows.len(), 1, "要留一条请求级账：{rows:?}");
    assert_eq!(rows[0].0, "client_error");
    assert_eq!(rows[0].1, Some(404));
    assert!(f.attempts().is_empty(), "没打过上游就不该有 attempt 行");
}

/// 面板「测一下」：真发请求，通与不通都要有真凭据。
#[tokio::test]
async fn the_panel_probe_really_calls_the_channel() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Ok).await;
    let channel = f.add_channel(
        "mock",
        &m.base,
        ChannelSpec {
            secret: Some("sk-mock".into()),
            models: vec![("mock-chat".into(), Some("real-model".into()))],
            ..Default::default()
        },
    );
    let conn = f.state.conn();
    let token = tokengo_server::db::sessions::create_session(&conn, None).unwrap();
    drop(conn);

    let (s, v) = get_via_post(&f, &format!("/api/channels/{}/probe", channel.0), &token).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["ok"], true);
    assert_eq!(v["model_sent"], "real-model");
    assert_eq!(m.count(), 1, "绿点必须是真的探过");
    assert!(f.request_rows().is_empty(), "面板探活不许写记账");

    // 连不上的渠道回 ok=false + 原因，不许假装通
    let dead = f.add_channel(
        "死渠道",
        "http://127.0.0.1:59992/v1",
        ChannelSpec {
            models: vec![("mock-chat".into(), Some("m".into()))],
            ..Default::default()
        },
    );
    let (s, v) = get_via_post(&f, &format!("/api/channels/{}/probe", dead.0), &token).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["ok"], false);
    assert!(v["note"].as_str().unwrap().contains("连不上"), "{v}");
}

async fn get_via_post(f: &Fixture, uri: &str, session: &str) -> (StatusCode, Value) {
    let req = axum::http::Request::builder()
        .method("POST")
        .uri(uri)
        .header("authorization", format!("Bearer {session}"))
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = app(f.state.clone()).oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

/// 面板会话 + JSON 正文的 POST（管理面写操作用）。
async fn post_with_token(f: &Fixture, uri: &str, session: &str, body: Value) -> (StatusCode, Value) {
    let req = axum::http::Request::builder()
        .method("POST")
        .uri(uri)
        .header("content-type", "application/json")
        .header("authorization", format!("Bearer {session}"))
        .body(axum::body::Body::from(body.to_string()))
        .unwrap();
    let resp = app(f.state.clone()).oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

/// 面板接口的 PUT 调用（改模型组类型用）。
async fn put_with_token(f: &Fixture, uri: &str, session: &str, body: Value) -> (StatusCode, Value) {
    let req = axum::http::Request::builder()
        .method("PUT")
        .uri(uri)
        .header("content-type", "application/json")
        .header("authorization", format!("Bearer {session}"))
        .body(axum::body::Body::from(body.to_string()))
        .unwrap();
    let resp = app(f.state.clone()).oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

/// 面板会话的 GET（管理面读操作用）。
async fn get_with_token(f: &Fixture, uri: &str, session: &str) -> (StatusCode, Value) {
    let req = axum::http::Request::builder()
        .method("GET")
        .uri(uri)
        .header("authorization", format!("Bearer {session}"))
        .body(axum::body::Body::empty())
        .unwrap();
    let resp = app(f.state.clone()).oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

// ───────────────────────── 拉上游模型清单 ─────────────────────────

/// Explicit image-input metadata reaches aliases without paid probes or accounting.
#[tokio::test]
async fn catalog_refresh_and_channel_save_publish_explicit_vision_for_aliases() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Status(200, r#"{"data":[
        {"id":"real","input_modalities":["text","image"]},
        {"id":"image-output","architecture":{"modality":"text->image"}},
        {"id":"vision-name-only"}
    ]}"#)).await;
    let id = f.add_channel("mock", &m.base, ChannelSpec {
        models: vec![("alias".into(), Some("real".into())),
            ("image-output".into(), None), ("vision-name-only".into(), None)],
        ..Default::default()
    });
    let token = tokengo_server::db::sessions::create_session(&f.state.conn(), None).unwrap();
    let (s, v) = get_via_post(&f, &format!("/api/channels/{}/models", id.0), &token).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["ok"], true);
    let (_, listed) = get(&f, "/v1/models", Some(KEY)).await;
    let rows = listed["data"].as_array().unwrap();
    for (name, expected) in [("alias", true), ("image-output", false), ("vision-name-only", false)] {
        assert_eq!(rows.iter().find(|r| r["id"] == name).unwrap()["vision"], expected);
    }
    let (s, saved) = put_with_token(&f, &format!("/api/channels/{}", id.0), &token, json!({
        "name":"mock", "base_url":m.base, "models":[
            {"model":"real","upstream":null,"vision":false}
        ]
    })).await;
    assert_eq!(s, StatusCode::OK, "{saved}");
    assert_eq!(saved["models"][0]["vision"], true);
    let (_, listed) = get(&f, "/v1/models", Some(KEY)).await;
    assert_eq!(listed["data"].as_array().unwrap().iter()
        .find(|r| r["id"] == "real").unwrap()["vision"], true);
    assert_eq!(m.seen().len(), 1, "saving uses cached metadata, never a paid probe");
    assert!(f.request_rows().is_empty());
    assert!(f.attempts().is_empty());
    assert!(f.state.routing().state("alias").is_none());
}

#[tokio::test]
async fn the_panel_can_pull_the_upstream_model_list() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Ok).await;
    let channel = f.add_channel(
        "mock",
        &m.base,
        ChannelSpec {
            secret: Some("sk-mock".into()),
            headers: vec![("x-opencode-client".into(), "cli".into())],
            ..Default::default()
        },
    );
    let conn = f.state.conn();
    let token = tokengo_server::db::sessions::create_session(&conn, None).unwrap();
    drop(conn);

    let (s, v) = get_via_post(&f, &format!("/api/channels/{}/models", channel.0), &token).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["ok"], true, "{v}");
    // 重复的名字只留一个，顺序按上游给的
    assert_eq!(v["models"], json!(["mock-chat-a", "mock-embed-b"]), "{v}");
    assert_eq!(v["count"], 2);
    assert!(v["url"].as_str().unwrap().ends_with("/v1/models"), "{v}");
    // 「模型」段要的不只是名字：上游自报的归属方/上下文/价钱/能不能收图都跟着回来，
    // 上游没说的一律 null（面板上一个标签都不许显示 —— 别替上游吹）。
    let info = v["info"].as_array().expect("info 数组");
    assert_eq!(info.len(), 2, "info 去重后跟 models 一一对应：{v}");
    assert_eq!(info[0]["id"], "mock-chat-a");
    assert!(info[0]["owned_by"].is_null(), "上游没报归属方就得是 null：{v}");
    assert!(info[0]["context_window"].is_null(), "上游没报上下文就得是 null：{v}");
    assert!(info[0]["price_note"].is_null(), "上游没报价钱就得是 null：{v}");
    assert!(info[0]["vision"].is_null(), "上游没报能不能收图就得是 null：{v}");
    assert_eq!(info[1]["id"], "mock-embed-b");
    assert_eq!(info[1]["owned_by"], "mock-vendor");
    assert_eq!(info[1]["context_window"], 8192);
    assert_eq!(info[1]["is_free"], true, "每一档价都是 0 = 免费：{v}");
    assert!(info[1]["vision"].is_null(), "平价不等于能收图：{v}");

    // 真的发出去了，而且带的是**这条渠道自己的** key 和自定义头
    let seen = m.seen();
    assert_eq!(seen.len(), 1, "清单必须真去上游拉，不能是本地编的");
    assert_eq!(seen[0].path, "/v1/models");
    assert_eq!(seen[0].auth.as_deref(), Some("Bearer sk-mock"));
    assert_eq!(seen[0].custom, vec![("x-opencode-client".to_string(), "cli".to_string())]);

    // 和探活一个纪律：这不是用户请求，不许写记账
    assert!(f.request_rows().is_empty(), "拉清单不许写记账");
    assert!(f.attempts().is_empty(), "拉清单不许写尝试");
}

#[tokio::test]
async fn pulling_the_model_list_reports_a_real_failure() {
    let f = fixture();
    f.with_key();
    let conn = f.state.conn();
    let token = tokengo_server::db::sessions::create_session(&conn, None).unwrap();
    drop(conn);

    // 连不上：说清是哪个 URL，不许给一份编出来的清单
    let dead = f.add_channel("死渠道", "http://127.0.0.1:59993/v1", ChannelSpec::default());
    let (s, v) = get_via_post(&f, &format!("/api/channels/{}/models", dead.0), &token).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["ok"], false, "{v}");
    assert_eq!(v["models"], json!([]));
    assert!(v["note"].as_str().unwrap().contains("连不上"), "{v}");
    assert!(v["note"].as_str().unwrap().contains("59993"), "{v}");

    // 上游没做这个端点（404）：把状态码报出来，并附上正文开头
    let m = start_mock(Reply::Ok).await;
    m.inner.replies.lock().unwrap().push_back(Reply::Status(404, "404 page not found"));
    let channel = f.add_channel("没有清单的渠道", &m.base, ChannelSpec::default());
    let (s, v) = get_via_post(&f, &format!("/api/channels/{}/models", channel.0), &token).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["ok"], false, "{v}");
    assert_eq!(v["http_status"], 404);
    assert!(v["note"].as_str().unwrap().contains("不支持"), "{v}");

    // 200 但回的不是模型清单（常见：回的是一段 HTML 或错误 JSON）→ 说"没认出"，不编
    m.inner
        .replies
        .lock()
        .unwrap()
        .push_back(Reply::Status(200, r#"{"detail":"Not Found"}"#));
    let (s, v) = get_via_post(&f, &format!("/api/channels/{}/models", channel.0), &token).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["ok"], false, "{v}");
    assert_eq!(v["http_status"], 200);
    assert!(v["note"].as_str().unwrap().contains("没认出"), "{v}");
    assert!(v["note"].as_str().unwrap().contains("Not Found"), "{v}");

    // 200 且是清单形状但空的 → 那是"上游自己没报模型"，别说成"没认出"
    m.inner
        .replies
        .lock()
        .unwrap()
        .push_back(Reply::Status(200, r#"{"object":"list","data":[]}"#));
    let (s, v) = get_via_post(&f, &format!("/api/channels/{}/models", channel.0), &token).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["ok"], false, "{v}");
    assert_eq!(v["count"], 0);
    assert!(v["note"].as_str().unwrap().contains("一个模型名都没有"), "{v}");
    assert!(
        !v["note"].as_str().unwrap().contains("没认出"),
        "空清单和格式没认出是两回事：{v}"
    );

    assert!(f.request_rows().is_empty());
}

/// 渠道不存在时是 404，不能悄悄去打个空 URL。
#[tokio::test]
async fn pulling_models_for_an_unknown_channel_is_404() {
    let f = fixture();
    f.with_key();
    let conn = f.state.conn();
    let token = tokengo_server::db::sessions::create_session(&conn, None).unwrap();
    drop(conn);

    let (s, _) = get_via_post(&f, "/api/channels/9999/models", &token).await;
    assert_eq!(s, StatusCode::NOT_FOUND);

    // 没有面板会话同样不行：管理面全部要登录
    let (s, _) = get_via_post(&f, "/api/channels/9999/models", "not-a-session").await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

// ───────────────────── 视觉能力标记（阶段 4.1） ─────────────────────

/// 假上游自己判断"这次请求带没带图"。**故意不复用网关的实现**（`request_has_image`）：
/// 两边共用一份判断的话，一起错也测不出来。
fn body_has_image(v: &Value) -> bool {
    v.get("messages")
        .and_then(|m| m.as_array())
        .map(|ms| {
            ms.iter().any(|m| {
                m.get("content")
                    .and_then(|c| c.as_array())
                    .map(|ps| {
                        ps.iter()
                            .any(|p| p.get("type").and_then(|t| t.as_str()) == Some("image_url"))
                    })
                    .unwrap_or(false)
            })
        })
        .unwrap_or(false)
}

/// 一条带图的对话请求（形状就是客户端真会发的那个）。
fn image_chat_body(model: &str) -> Value {
    json!({
        "model": model,
        "messages": [{"role": "user", "content": [
            {"type": "text", "text": "这张图左上角那格是什么颜色？"},
            {"type": "image_url", "image_url": {
                "url": "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAIAAACQkWg2AAAAIklEQVR42mP4z8CAFTH8JxGNaqBIAy6Z//8ZsKJRDTTRAACmXD7QsJ/a+gAAAABJRU5ErkJggg=="
            }}
        ]}]
    })
}

/// 核心规矩：**带图的请求只走标了「能看图」的渠道**。
///
/// 两条渠道都配了同一个模型名，只有第二条标了能看图：
/// 图必须落到第二条上，而且**图得真发出去**（不是被网关剥掉再转发）。
#[tokio::test]
async fn an_image_request_only_goes_to_a_channel_marked_as_seeing() {
    let f = fixture();
    f.with_key();
    let text_only = start_mock(Reply::Ok).await;
    let can_see = start_mock(Reply::Ok).await;

    let a = f.add_channel(
        "纯文本上游",
        &text_only.base,
        ChannelSpec {
            secret: Some("sk-a".into()),
            models: vec![("mock-chat".into(), Some("m".into()))],
            vision: vec![],
            ..Default::default()
        },
    );
    let b = f.add_channel(
        "能看图的上游",
        &can_see.base,
        ChannelSpec {
            secret: Some("sk-b".into()),
            models: vec![("mock-chat".into(), Some("m".into()))],
            vision: vec![],
            ..Default::default()
        }
        .with_vision("mock-chat"),
    );
    f.serve("mock-chat", &[a, b]);

    let (s, body, _) = post(&f, CHAT, Some(KEY), image_chat_body("mock-chat")).await;
    assert_eq!(s, StatusCode::OK, "{}", String::from_utf8_lossy(&body));

    let seen = can_see.seen();
    assert_eq!(seen.len(), 1, "图应该落到标了能看图的那条渠道上：{seen:?}");
    assert_eq!(seen[0].model, "m", "发出去的是这条渠道认的模型名");
    assert!(seen[0].has_image, "图必须真发到上游，不能被网关吞掉");
    assert_eq!(
        text_only.count(),
        0,
        "没标能看图的渠道一次都不该被碰（否则上游会回一个含糊的 400）"
    );

    // 记账：成功一次，渠道是第二条
    let rows = f.request_rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0, "ok");
    assert_eq!(rows[0].1, Some(b.0), "账上记的必须是真干活的渠道");
}

/// 不带图的普通请求**不受视觉标记影响**：还是按优先级走第一条。
#[tokio::test]
async fn a_text_request_ignores_the_vision_marker() {
    let f = fixture();
    f.with_key();
    let text_only = start_mock(Reply::Ok).await;
    let can_see = start_mock(Reply::Ok).await;

    let a = f.add_channel(
        "纯文本上游",
        &text_only.base,
        ChannelSpec {
            secret: Some("sk-a".into()),
            models: vec![("mock-chat".into(), Some("m".into()))],
            vision: vec![],
            ..Default::default()
        },
    );
    let b = f.add_channel(
        "能看图的上游",
        &can_see.base,
        ChannelSpec {
            secret: Some("sk-b".into()),
            models: vec![("mock-chat".into(), Some("m".into()))],
            vision: vec![],
            ..Default::default()
        }
        .with_vision("mock-chat"),
    );
    f.serve("mock-chat", &[a, b]);

    let (s, _, _) = post(&f, CHAT, Some(KEY), json!({"model": "mock-chat", "messages": [{"role":"user","content":"你好"}]})).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(text_only.count(), 1, "普通请求还是走首选渠道");
    assert_eq!(can_see.count(), 0);
}

/// 带图请求**不许把整组的「当前渠道」改掉**。
///
/// 这是一个真踩过的坑：一开始把"筛过能看图的那几条渠道"当成整组的候选名单喂给
/// 路由状态机，结果一条带图请求命中那条能看图的渠道之后，状态机就把**整组**的当前渠道
/// 改成了它 —— 后面十分钟的纯文字请求全被一起改道。带图请求只该在能看图的小圈子里
/// 挑渠道，挑完之后纯文字请求还是走原来的首选。
#[tokio::test]
async fn an_image_request_does_not_reroute_the_plain_traffic() {
    let f = fixture();
    f.with_key();
    let text_only = start_mock(Reply::Ok).await;
    let can_see = start_mock(Reply::SawRed).await;

    let a = f.add_channel(
        "纯文本上游（首选）",
        &text_only.base,
        ChannelSpec {
            secret: Some("sk-a".into()),
            models: vec![("mock-chat".into(), Some("m".into()))],
            vision: vec![],
            ..Default::default()
        },
    );
    let b = f.add_channel(
        "能看图的上游（备选）",
        &can_see.base,
        ChannelSpec {
            secret: Some("sk-b".into()),
            models: vec![("mock-chat".into(), Some("m".into()))],
            vision: vec![],
            ..Default::default()
        }
        .with_vision("mock-chat"),
    );
    f.serve("mock-chat", &[a, b]);

    let plain = json!({"model": "mock-chat", "messages": [{"role": "user", "content": "你好"}]});
    let (s, _, _) = post(&f, CHAT, Some(KEY), plain.clone()).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!((text_only.count(), can_see.count()), (1, 0), "纯文字：走首选");

    let (s, body, _) = post(&f, CHAT, Some(KEY), image_chat_body("mock-chat")).await;
    assert_eq!(s, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    assert_eq!(
        (text_only.count(), can_see.count()),
        (1, 1),
        "带图：只有能看图的那条渠道该收到图"
    );

    // ← 关键的一半：带图请求发完之后，纯文字请求的走向必须没变
    let (s, _, _) = post(&f, CHAT, Some(KEY), plain).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(
        (text_only.count(), can_see.count()),
        (2, 1),
        "带图请求把整组的当前渠道改掉了：纯文字请求被带偏到能看图的那条渠道上"
    );

    // 顺带看住记账（第 1 行纯文字、第 2 行带图、第 3 行纯文字）
    let rows = f.request_rows();
    assert_eq!(rows.len(), 3, "{rows:?}");
    assert_eq!(rows[1].1, Some(b.0), "带图请求该记在能看图的那条渠道上");
    assert_eq!(rows[2].1, Some(a.0), "带图之后那发纯文字还是记在首选渠道上");
}

/// 一条能看图的渠道都没有时：**当场 422 说清楚**，不发上游、不把图悄悄丢掉。
#[tokio::test]
async fn an_image_request_without_a_seeing_channel_is_refused_up_front() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Ok).await;
    let channel = f.add_channel(
        "纯文本上游",
        &m.base,
        ChannelSpec {
            secret: Some("sk-a".into()),
            models: vec![("mock-chat".into(), Some("m".into()))],
            vision: vec![],
            ..Default::default()
        },
    );
    f.serve("mock-chat", &[channel]);

    let (s, body, _) = post(&f, CHAT, Some(KEY), image_chat_body("mock-chat")).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{}", String::from_utf8_lossy(&body));
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["error"]["code"], "no_vision_model", "{v}");
    assert_eq!(v["error"]["type"], "invalid_request_error", "{v}");
    let msg = v["error"]["message"].as_str().unwrap();
    assert!(msg.contains("能看图"), "要说清怎么解决：{msg}");
    assert!(msg.contains("测视觉"), "要指出去哪儿实测：{msg}");

    assert_eq!(m.count(), 0, "一条渠道都不该被碰");
    assert!(f.attempts().is_empty(), "没发过上游就没有尝试记录");

    // 记账要看得见这次被拦下的请求，且算客户端错（不是渠道的毛病）
    let rows = f.request_rows();
    assert_eq!(rows.len(), 1, "被拦下的请求也要落一条账：{rows:?}");
    assert_eq!(rows[0].0, "client_error");
    assert!(rows[0].5.as_deref().unwrap_or("").contains("能看图"));
}

/// `/v1/models` 要如实说每个模型名能不能吃图 —— 客户端据此决定发不发图。
#[tokio::test]
async fn the_model_list_says_which_names_can_see_images() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Ok).await;
    let text = f.add_channel(
        "纯文本",
        &m.base,
        ChannelSpec {
            secret: Some("sk-a".into()),
            models: vec![("mock-chat".into(), Some("m".into())), ("BAAI/bge-m3".into(), None)],
            vision: vec![],
            ..Default::default()
        },
    );
    let see = f.add_channel(
        "能看图",
        &m.base,
        ChannelSpec {
            secret: Some("sk-b".into()),
            models: vec![("mock-chat".into(), Some("m".into()))],
            vision: vec![],
            ..Default::default()
        }
        .with_vision("mock-chat"),
    );
    f.serve("mock-chat", &[text, see]);
    f.serve("BAAI/bge-m3", &[text]);

    let (s, v) = get(&f, "/v1/models", Some(KEY)).await;
    assert_eq!(s, StatusCode::OK);
    let data = v["data"].as_array().unwrap();
    let auto = data.iter().find(|x| x["id"] == "mock-chat").unwrap();
    let vecm = data.iter().find(|x| x["id"] == "BAAI/bge-m3").unwrap();
    assert_eq!(auto["vision"], true, "{v}");
    assert_eq!(vecm["vision"], false, "{v}");
}

/// 面板要能标「能看图」，也要能读回来（列表 + 每条渠道的个数）。
#[tokio::test]
async fn the_panel_can_mark_a_model_as_seeing_and_reads_it_back() {
    let f = fixture();
    f.with_key();
    let conn = f.state.conn();
    let token = tokengo_server::db::sessions::create_session(&conn, None).unwrap();
    drop(conn);

    let (s, v) = post_with_token(
        &f,
        "/api/channels",
        &token,
        json!({
            "name": "能看图的渠道",
            "base_url": "http://127.0.0.1:1/v1",
            "enabled": true,
            "key": "sk-x",
            "headers": [],
            "models": [
                {"model": "mock-chat", "upstream": null, "vision": true},
                {"model": "BAAI/bge-m3", "upstream": null, "vision": false}
            ]
        }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["vision_count"], 1, "这条渠道上有一个能看图的模型名：{v}");
    let auto = v["models"].as_array().unwrap().iter().find(|m| m["model"] == "mock-chat").unwrap();
    assert_eq!(auto["vision"], true, "{v}");
    let vecm = v["models"].as_array().unwrap().iter().find(|m| m["model"] == "BAAI/bge-m3").unwrap();
    assert_eq!(vecm["vision"], false, "{v}");

    // 重新读一遍（不是拿着刚写进去的回显糊弄）
    let (s, v) = get_with_token(&f, "/api/channels", &token).await;
    assert_eq!(s, StatusCode::OK);
    let channel = v["channels"].as_array().unwrap().iter().find(|l| l["id"] == 1).unwrap();
    assert_eq!(channel["vision_count"], 1, "{v}");

    // 模型行要带 can_see：这条渠道上的这个模型名标了能看图
    f.serve("mock-chat", &[ChannelId(1)]);
    let (s, v) = get_with_token(&f, "/api/model-routes", &token).await;
    assert_eq!(s, StatusCode::OK);
    let row = v["models"].as_array().unwrap().iter().find(|m| m["name"] == "mock-chat").unwrap();
    assert_eq!(row["can_see"], true, "{v}");
    assert_eq!(row["routed"], true, "有启用的渠道勾了它：{v}");
}

/// 「测视觉」：真发一张带图的请求，看上游答的是什么。
///
/// - 答"红" → 通了，而且**顺手把这行标上**（面板点一下就该有结果，不该再让人回去勾一遍）；
/// - 上游回 400（不收图）→ 明说不支持；
/// - 两种情况都**不写记账、不动路由状态**（跟探活、拉清单同纪律）。
#[tokio::test]
async fn vision_test_says_what_the_model_actually_answered() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::SawRed).await;
    let channel = f.add_channel(
        "某条渠道",
        &m.base,
        ChannelSpec {
            secret: Some("sk-a".into()),
            models: vec![("mock-chat".into(), Some("m".into()))],
            vision: vec![],
            ..Default::default()
        },
    );
    f.serve("mock-chat", &[channel]);
    let token = {
        let conn = f.state.conn();
        tokengo_server::db::sessions::create_session(&conn, None).unwrap()
    };

    let (s, v) = post_with_token(
        &f,
        &format!("/api/channels/{}/vision-test", channel.0),
        &token,
        json!({"model": "mock-chat", "upstream": "m"}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["ok"], true, "{v}");
    assert_eq!(v["reply"], "红", "{v}");
    assert_eq!(v["applied"], true, "测通了要顺手标上：{v}");
    assert!(v["note"].as_str().unwrap().contains("真看见了"), "{v}");

    // 上游收到的必须是真带图、且用这条渠道自己的 key
    let seen = m.seen();
    assert_eq!(seen.len(), 1);
    assert!(seen[0].has_image, "「测视觉」要真发图");
    assert_eq!(seen[0].auth.as_deref(), Some("Bearer sk-a"));

    // 标上了，而且读得回来
    let (_, v) = get_with_token(&f, "/api/channels", &token).await;
    let l = v["channels"].as_array().unwrap().iter().find(|l| l["id"] == channel.0).unwrap();
    assert_eq!(l["vision_count"], 1, "{v}");

    // 一次人工测试不许污染统计、不许动路由状态
    assert!(f.request_rows().is_empty(), "「测视觉」不该写记账");
    assert!(f.attempts().is_empty());
    assert_eq!(f.routing("mock-chat").switch_count, 0);

    // 反证：上游不收图（400）→ 不标绿，也不给一句含糊的"通了"
    m.inner
        .replies
        .lock()
        .unwrap()
        .push_back(Reply::Status(400, r#"{"error":{"message":"This model does not support image inputs"}}"#));
    let (s, v) = post_with_token(
        &f,
        &format!("/api/channels/{}/vision-test", channel.0),
        &token,
        json!({"model": "mock-chat", "upstream": "m"}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["ok"], false, "{v}");
    assert_eq!(v["http_status"], 400, "{v}");
    assert!(v["note"].as_str().unwrap().contains("不支持图像输入"), "{v}");
    assert!(f.request_rows().is_empty());

    // 渠道不存在是 404，没有面板会话是 401
    let (s, _) = post_with_token(&f, "/api/channels/9999/vision-test", &token, json!({"model": "mock-chat"})).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = post_with_token(&f, &format!("/api/channels/{}/vision-test", channel.0), "bad", json!({"model": "mock-chat"})).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

// ───────── 渠道级请求/响应适配：把两条 python 中转（3157 / 3158）的活接过来 ─────────

/// Explicit controls cannot be erased by a legacy drop_fields mapping.
/// Ordinary extension fields are removed only for their declared model/source.
#[tokio::test]
async fn explicit_reasoning_is_never_dropped_and_legacy_extensions_follow_the_declared_mapping() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Ok).await;
    let a = f.add_channel(
        "声明旧扩展兼容的渠道", &m.base,
        ChannelSpec {models:vec![("beam-free".into(),None)],..Default::default()}
            .with_drop_fields("beam-free", &["reasoning_effort", "legacy_vendor_extension"]),
    );
    f.serve("beam-free", &[a]);
    let b = f.add_channel(
        "未声明丢弃字段的渠道", &m.base,
        ChannelSpec {models:vec![("deepseek-v4.1-flash".into(),None)],..Default::default()},
    );
    f.serve("deepseek-v4.1-flash", &[b]);
    let body = json!({
        "model":"beam-free", "reasoning_effort":"high", "max_tokens":64,
        "legacy_vendor_extension":"opaque-value",
        "messages":[{"role":"user","content":"你好"}],
    });
    let (status, error, _) = post(&f, CHAT, Some(KEY), body.clone()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let error:Value=serde_json::from_slice(&error).unwrap();
    assert!(error["error"]["message"].as_str().unwrap().contains("reasoning_effort"));
    assert_eq!(m.count(), 0, "a protected explicit control must fail before dispatch");
    assert!(f.attempts().is_empty());

    let mut extension_only = body.clone();
    extension_only.as_object_mut().unwrap().remove("reasoning_effort");
    let (status, _, _) = post(&f, CHAT, Some(KEY), extension_only).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(m.count(), 1);
    let sent = m.seen()[0].clone();
    assert!(sent.body.get("legacy_vendor_extension").is_none());
    assert_eq!(sent.body["max_tokens"], 64);
    assert_eq!(sent.model, "beam-free");

    let mut other = body;
    other["model"] = json!("deepseek-v4.1-flash");
    let (status, _, _) = post(&f, CHAT, Some(KEY), other).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(m.count(), 2);
    let sent = m.seen()[1].clone();
    assert_eq!(sent.body["reasoning_effort"], "high");
    assert_eq!(sent.body["legacy_vendor_extension"], "opaque-value");
    assert_eq!(sent.body["max_tokens"], 64);
    assert_eq!(sent.model, "deepseek-v4.1-flash");
}

/// `{{session_id}}`：同一段对话的每次请求带同一个值，换一段对话必须换
/// —— 上游靠它认「这还是同一段对话」（命中提示缓存），现网那条 python 中转就是干这个的。
#[tokio::test]
async fn the_session_header_is_stable_within_one_conversation_and_new_for_another() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Ok).await;
    let a = f.add_channel(
        "要会话头的渠道",
        &m.base,
        ChannelSpec {
            models: vec![("mock-chat".into(), None)],
            headers: vec![
                ("x-opencode-session".into(), "{{session_id}}".into()),
                ("x-opencode-request".into(), "{{uuid}}".into()),
            ],
            ..Default::default()
        },
    );
    f.serve("mock-chat", &[a]);

    let turn1 = json!({"model": "mock-chat", "messages": [{"role": "user", "content": "帮我看下这段代码"}]});
    let (s, _, _) = post(&f, CHAT, Some(KEY), turn1).await;
    assert_eq!(s, StatusCode::OK);
    // 同一段对话的下一轮：第一条 user 消息没变，后面接了更多轮
    let (s, _, _) = post(
        &f,
        CHAT,
        Some(KEY),
        json!({"model": "mock-chat", "messages": [
            {"role": "user", "content": "帮我看下这段代码"},
            {"role": "assistant", "content": "好的"},
            {"role": "user", "content": "再改一下"}
        ]}),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    // 换一段对话
    let (s, _, _) = post(
        &f,
        CHAT,
        Some(KEY),
        json!({"model": "mock-chat", "messages": [{"role": "user", "content": "换个问题"}]}),
    )
    .await;
    assert_eq!(s, StatusCode::OK);

    let seen = m.seen();
    assert_eq!(seen.len(), 3);
    let pick = |i: usize, name: &str| {
        seen[i]
            .custom
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
            .unwrap_or_default()
    };
    assert_eq!(pick(0, "x-opencode-session"), pick(1, "x-opencode-session"), "同段对话必须同一个会话 ID");
    assert_ne!(pick(0, "x-opencode-session"), pick(2, "x-opencode-session"), "换一段对话要换 ID");
    assert_eq!(pick(0, "x-opencode-session").len(), 32);
    assert_ne!(
        pick(0, "x-opencode-request"),
        pick(1, "x-opencode-request"),
        "逐请求的那个头还是要每次都不一样"
    );
}

/// 「响应解包」：勾了的渠道剥掉外壳（cline.bot 形状），没勾的一律原样透传 —— 网关不替人猜。
#[tokio::test]
async fn the_envelope_is_unwrapped_only_when_the_channel_says_so() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Enveloped).await;
    let a = f.add_channel(
        "套壳上游（勾了解包）",
        &m.base,
        ChannelSpec {
            models: vec![("mock-chat".into(), None)],
            unwrap_envelope: true,
            ..Default::default()
        },
    );
    f.serve("mock-chat", &[a]);
    let b = f.add_channel(
        "同一个套壳上游（没勾解包）",
        &m.base,
        ChannelSpec {
            models: vec![("raw".into(), None)],
            ..Default::default()
        },
    );
    f.serve("raw", &[b]);

    // 勾了的：客户端拿到标准形状，token 账也照样记
    let (s, body, _) = post(
        &f,
        CHAT,
        Some(KEY),
        json!({"model": "mock-chat", "messages": [{"role": "user", "content": "你好"}]}),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["choices"][0]["message"]["content"], "壳里的你好", "勾了解包就得剥掉外层：{v}");
    assert!(v.get("data").is_none(), "外壳不许还在：{v}");
    assert_eq!(v["success"], true, "外壳上的 success 要留在里层：{v}");
    let rows = f.request_rows();
    assert_eq!(rows[0].2, 31, "剥壳之后照样要记上 token 账：{rows:?}");
    assert_eq!(rows[0].3, 4, "{rows:?}");

    // 反证：没勾的照原样透传
    let (s, body, _) = post(
        &f,
        CHAT,
        Some(KEY),
        json!({"model": "raw", "messages": [{"role": "user", "content": "你好"}]}),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert!(v.get("choices").is_none(), "没勾解包的渠道不许动响应：{v}");
    assert_eq!(v["data"]["choices"][0]["message"]["content"], "壳里的你好", "{v}");
}

// ───────── 模型按类型分开（对话 / 向量 / 重排）+ 顺手补的两条可靠性 ─────────

/// 用途挂在**名字**上（v0.10.0 起）：先「还没定」→ 实测学到 → 人手动定过之后流量不许覆盖。
#[tokio::test]
async fn the_model_kind_is_learned_from_real_traffic_and_then_frozen_by_a_human_choice() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Ok).await;
    let a = f.add_channel(
        "载荷渠道",
        &m.base,
        ChannelSpec {
            models: vec![("BAAI/bge-m3".into(), None), ("mock-chat".into(), None)],
            ..Default::default()
        },
    );
    f.serve("BAAI/bge-m3", &[a]);
    f.serve("mock-chat", &[a]);
    let token = {
        let conn = f.state.conn();
        tokengo_server::db::sessions::create_session(&conn, None).unwrap()
    };

    let find = |v: &Value, name: &str| -> Value {
        v["models"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["name"] == name)
            .unwrap()
            .clone()
    };

    // 一开始：两个名字都「还没定」，谁也不许按名字猜
    let (_, v) = get_with_token(&f, "/api/model-routes", &token).await;
    for name in ["BAAI/bge-m3", "mock-chat"] {
        let row = find(&v, name);
        assert_eq!(row["kind"], "", "{name} 不该凭空有个用途：{row}");
        assert_eq!(row["kind_source"], "");
    }

    // 真打一发向量请求 → 只有那一个名字被记成向量
    let (s, _, _) = post(
        &f,
        "/v1/embeddings",
        Some(KEY),
        json!({"model": "BAAI/bge-m3", "input": ["爱吃鱼"]}),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let (_, v) = get_with_token(&f, "/api/model-routes", &token).await;
    let vec_row = find(&v, "BAAI/bge-m3");
    assert_eq!(vec_row["kind"], "embeddings", "实测验到的用途要落库：{vec_row}");
    assert_eq!(vec_row["kind_source"], "auto");
    assert_eq!(vec_row["kind_label"], "向量");
    assert_eq!(find(&v, "mock-chat")["kind"], "", "没被碰过的名字不许跟着变");

    // /v1/models 也要如实说用途（客户端据此挑端点）
    let (_, v) = get(&f, "/v1/models", Some(KEY)).await;
    let m_ = v["data"].as_array().unwrap().iter().find(|x| x["id"] == "BAAI/bge-m3").unwrap();
    assert_eq!(m_["kind"], "embeddings", "{v}");
    assert_eq!(m_["vision"], false, "向量模型不看图：{m_}");

    // 人手动改成「对话」→ 来源变 manual，再来向量流量也不许把它改回去
    let (s, v) = put_with_token(
        &f,
        "/api/models/BAAI%2Fbge-m3/kind",
        &token,
        json!({"kind": "chat"}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["kind"], "chat");
    assert_eq!(v["kind_source"], "manual");
    let (s, _, _) = post(
        &f,
        "/v1/embeddings",
        Some(KEY),
        json!({"model": "BAAI/bge-m3", "input": ["再来一发"]}),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let (_, v) = get_with_token(&f, "/api/model-routes", &token).await;
    let row = find(&v, "BAAI/bge-m3");
    assert_eq!(row["kind"], "chat", "手动定过的用途不许被实测改掉：{row}");
    assert_eq!(row["kind_source"], "manual");

    // 交还给实测（kind=auto）→ 清空
    let (s, v) = put_with_token(&f, "/api/models/mock-chat/kind", &token, json!({"kind": "auto"})).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["kind"], "");

    // 乱写的用途要 400，不许悄悄当成交给实测
    let (s, _) = put_with_token(&f, "/api/models/mock-chat/kind", &token, json!({"kind": "随便"})).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

/// 空回复（200 但一句话没说）当**渠道的毛病**处理：立刻重试，不再把空泡泡丢给客户端。
#[tokio::test]
async fn an_empty_reply_is_retried_instead_of_being_passed_through() {
    let f = fixture();
    f.with_key();
    // 第一发回空，第二发正常 → 客户端拿到的是正常回复
    // （假上游的队列「先排的先回、排空了才用默认值」：默认给正常的，把空的那发排在最前）
    let m = start_mock(Reply::Ok).await;
    let a = f.add_channel("偶尔发呆的渠道", &m.base, ChannelSpec::default());
    f.serve("mock-chat", &[a]);
    m.inner.replies.lock().unwrap().push_back(Reply::Empty);
    let (s, body, _) = post(
        &f,
        CHAT,
        Some(KEY),
        json!({"model": "mock-chat", "messages": [{"role": "user", "content": "在吗"}]}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "空回复之后重试成功，客户端不该看到错误");
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["choices"][0]["message"]["content"], "你好", "拿到的必须是那发正常的：{v}");

    let att = f.attempts();
    assert_eq!(att.len(), 2, "第一次空回复、第二次正常：{att:?}");
    assert_eq!(att[0].1, "empty_reply", "空回复那次要记成 empty_reply：{att:?}");
    assert_eq!(att[1].1, "success");

    // 反证：一直空 → 重试到第三次失败都记 empty_reply，请求记失败并**说清原因**
    let f2 = fixture();
    f2.with_key();
    let m2 = start_mock(Reply::Empty).await;
    let b = f2.add_channel("一直发呆的渠道", &m2.base, ChannelSpec::default());
    f2.serve("mock-chat", &[b]);
    let (s, body, _) = post(
        &f2,
        CHAT,
        Some(KEY),
        json!({"model": "mock-chat", "messages": [{"role": "user", "content": "在吗"}]}),
    )
    .await;
    assert_ne!(s, StatusCode::OK, "整条链路都只回空，绝不能当成功");
    let text = String::from_utf8_lossy(&body);
    assert!(
        text.contains("一句话都没说"),
        "要说清上游一个字都没说，不能给个含糊的 502：{text}"
    );
    let att = f2.attempts();
    assert_eq!(att.len(), 3, "按重试策略走满 3 次：{att:?}");
    assert!(att.iter().all(|a| a.1 == "empty_reply"), "{att:?}");
    let rows = f2.request_rows();
    assert_eq!(rows[0].0, "failed", "{rows:?}");
    assert!(
        rows[0].5.as_deref().unwrap_or("").contains("一句话都没说"),
        "流水里要写清原因：{rows:?}"
    );
}

#[tokio::test]
async fn retry_after_and_body_pass_through_and_next_request_reaches_upstream() {
    let f = fixture();
    f.with_key();
    f.state.routing().cfg.retry_times = 0;
    let m = start_mock(Reply::Ok).await;
    m.inner.replies.lock().unwrap().push_back(Reply::RateLimited(300));
    let id = f.add_channel("限流", &m.base, ChannelSpec::default());
    f.serve("mock-chat", &[id]);

    let payload = json!({"model": "mock-chat", "messages": []});
    let req = axum::http::Request::builder()
        .method("POST")
        .uri(CHAT)
        .header("authorization", format!("Bearer {KEY}"))
        .header("content-type", "application/json")
        .body(axum::body::Body::from(payload.to_string())).unwrap();
    let response = app(f.state.clone()).oneshot(req).await.unwrap();
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(response.headers()["retry-after"], "300");
    let body = axum::body::to_bytes(response.into_body(), 1 << 20).await.unwrap();
    assert_eq!(&body[..], br#"{"error":{"message":"Go usage limit exceeded"}}"#);
    assert_eq!(m.count(), 1);
    assert_eq!(post(&f, CHAT, Some(KEY), payload).await.0, StatusCode::OK);
    assert_eq!(m.count(), 2);
}

#[tokio::test]
async fn long_retry_after_allows_fallback_without_persistent_cooldown() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::RateLimited(300)).await;
    let a = f.add_channel("配额没了的渠道", &m.base, ChannelSpec::default());
    let good = start_mock(Reply::Ok).await;
    let b = f.add_channel("好好的渠道", &good.base, ChannelSpec::default());
    f.serve("mock-chat", &[a, b]);

    let (s, body, _) = post(
        &f,
        CHAT,
        Some(KEY),
        json!({"model": "mock-chat", "messages": [{"role": "user", "content": "在吗"}]}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "第一条要等 300 秒 → 直接换下一条，客户端照样拿到回复");
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["choices"][0]["message"]["content"], "你好");
    let att = f.attempts();
    assert_eq!(att.len(), 2);
    assert_eq!(att[0].0, a.0);
    assert_eq!(att[0].2, Some(429));
    assert_eq!(att[1].0, b.0);
    assert_eq!(m.count(), 1);
    assert_no_model_cooldowns(&f.state.conn());
    m.inner.replies.lock().unwrap().push_back(Reply::Ok);
    assert_eq!(post(&f, CHAT, Some(KEY), json!({"model":"mock-chat","messages":[]})).await.0, StatusCode::OK);
    assert_eq!(m.count(), 2);
    assert_eq!(good.count(), 1);

    let f2 = fixture();
    f2.with_key();
    let m2 = start_mock(Reply::RateLimited(0)).await;
    let c = f2.add_channel("很快就好的渠道", &m2.base, ChannelSpec::default());
    f2.serve("mock-chat", &[c]);
    let (s, _, _) = post(
        &f2,
        CHAT,
        Some(KEY),
        json!({"model": "mock-chat", "messages": [{"role": "user", "content": "在吗"}]}),
    )
    .await;
    assert_eq!(s, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(f2.attempts().len(), 3);
}

// ───────── 面板上那个「一键启用/停用」开关 ─────────

/// 渠道顺序：面板上移/下移一位，路由立刻按新顺序试。
///
/// 模型组那一层拿掉之后（v0.11.0），「同一个模型名下先试哪条渠道」全由这一处决定 ——
/// 所以这条顺序必须是真能改的，而且改了立刻生效。
#[tokio::test]
async fn the_channel_order_can_be_moved_and_the_route_follows() {
    let f = fixture();
    f.with_key();
    // 第一条返回长等待 429，直接切换渠道。
    let slow = start_mock(Reply::RateLimited(300)).await;
    let good = start_mock(Reply::Ok).await;
    let a = f.add_channel("排前面的渠道", &slow.base, ChannelSpec::default());
    let b = f.add_channel("排后面的渠道", &good.base, ChannelSpec::default());
    f.serve("mock-chat", &[a, b]);
    let token = {
        let conn = f.state.conn();
        tokengo_server::db::sessions::create_session(&conn, None).unwrap()
    };
    // 顺手手动定个用途：挪顺序不该把这一列改掉
    let (s, _) = put_with_token(&f, "/api/models/mock-chat/kind", &token, json!({"kind": "chat"})).await;
    assert_eq!(s, StatusCode::OK);

    let (s, _, _) = post(&f, CHAT, Some(KEY), json!({"model": "mock-chat", "messages": []})).await;
    assert_eq!(s, StatusCode::OK);
    let att = f.attempts();
    assert_eq!(att[0].0, a.0, "先试的是排前面那条：{att:?}");

    // 面板上把 b 往上挪一位 → 顺序变成 [b, a]
    let (s, v) = post_with_token(&f, &format!("/api/channels/{}/move", b.0), &token, json!({"up": true})).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["order"], json!([b.0, a.0]), "回给面板的新顺序：{v}");

    let (s, _, _) = post(&f, CHAT, Some(KEY), json!({"model": "mock-chat", "messages": []})).await;
    assert_eq!(s, StatusCode::OK);
    let att = f.attempts();
    assert_eq!(att[att.len() - 1].0, b.0, "挪完之后先试 b：{att:?}");

    // 到顶/到底再点没反应，也不报错
    let (s, _) = post_with_token(&f, &format!("/api/channels/{}/move", b.0), &token, json!({"up": true})).await;
    assert_eq!(s, StatusCode::OK);

    // 只动了顺序：用途还是刚才手动定的那个
    let (_, v) = get_with_token(&f, "/api/model-routes", &token).await;
    let row = v["models"].as_array().unwrap().iter().find(|m| m["name"] == "mock-chat").unwrap();
    assert_eq!(row["kind"], "chat", "挪顺序不许把用途改掉：{row}");
    assert_eq!(row["kind_source"], "manual");
    assert_eq!(row["channels"], json!([b.0, a.0]), "行里给的顺序就是先试顺序：{row}");
}

/// 渠道卡片上那个开关：停用一条渠道之后，流量只走还启用的那条；
/// 两条都停 → 客户端拿不到 200（而不是悄悄放行）。
#[tokio::test]
async fn the_panel_switch_disables_a_channel_and_traffic_moves_off_it() {
    let f = fixture();
    f.with_key();
    let first = start_mock(Reply::Ok).await;
    let second = start_mock(Reply::Ok).await;
    let a = f.add_channel(
        "一号",
        &first.base,
        ChannelSpec { models: vec![("mock-chat".into(), None)], ..Default::default() },
    );
    let b = f.add_channel(
        "二号",
        &second.base,
        ChannelSpec { models: vec![("mock-chat".into(), None)], ..Default::default() },
    );
    f.serve("mock-chat", &[a, b]);
    let token = {
        let conn = f.state.conn();
        tokengo_server::db::sessions::create_session(&conn, None).unwrap()
    };

    // 停用一号 → 只剩二号，账上看得见
    let (s, v) = put_with_token(
        &f,
        &format!("/api/channels/{}/enabled", a.0),
        &token,
        json!({"enabled": false}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["enabled"], false);
    let (_, v) = get_with_token(&f, "/api/channels", &token).await;
    let c = |id: i64| {
        v["channels"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == id)
            .unwrap()
            .clone()
    };
    assert_eq!(c(a.0)["enabled"], false);
    assert_eq!(c(b.0)["enabled"], true);
    assert_eq!(c(a.0)["base_url"], first.base, "开关不许把别的字段改掉");

    let (s, body, _) = post(
        &f,
        CHAT,
        Some(KEY),
        json!({"model": "mock-chat", "messages": [{"role": "user", "content": "走哪条"}]}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{body:?}");
    assert_eq!(first.count(), 0, "停用的渠道不该再被叫");
    assert_eq!(second.count(), 1, "活的渠道该顶上");

    // 两条都停 → 不许假装成功
    let (s, _) = put_with_token(
        &f,
        &format!("/api/channels/{}/enabled", b.0),
        &token,
        json!({"enabled": true}),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let (s, _) = put_with_token(
        &f,
        &format!("/api/channels/{}/enabled", b.0),
        &token,
        json!({"enabled": false}),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let (s, body, _) = post(
        &f,
        CHAT,
        Some(KEY),
        json!({"model": "mock-chat", "messages": [{"role": "user", "content": "都没了"}]}),
    )
    .await;
    assert_ne!(s, StatusCode::OK, "两条渠道都停用，不许回 200：{body:?}");
    assert_eq!(first.count() + second.count(), 1, "都停用后上游一次都不该再被打");

    // 不存在的渠道 → 404
    let (s, _) = put_with_token(&f, "/api/channels/9999/enabled", &token, json!({"enabled": false})).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

/// 「测视觉」的额度不能压到 8：模型先来半句铺垫就把额度用光，颜色词还没出口，
/// 明明能看图的模型被误判成「看不见」—— 用户报的就是这个假红。
///
/// 这一版：第一发给 64 token，够答；真的被 `finish_reason=length` 截断时，
/// 再给 256 重问一次，并且如实把「重问过」写进回答里。
#[tokio::test]
async fn vision_test_gives_enough_room_and_retries_when_truncated() {
    let f = fixture();
    f.with_key();
    // 额度 < 32 才截断：给 64 就一次答对（回归「别压到 8」）
    let roomy = start_mock(Reply::TruncatesBelow(32)).await;
    let a = f.add_channel(
        "够额度的渠道",
        &roomy.base,
        ChannelSpec {
            secret: Some("sk-a".into()),
            models: vec![("mock-chat".into(), Some("m".into()))],
            ..Default::default()
        },
    );
    let token = {
        let conn = f.state.conn();
        tokengo_server::db::sessions::create_session(&conn, None).unwrap()
    };
    let (s, v) = post_with_token(
        &f,
        &format!("/api/channels/{}/vision-test", a.0),
        &token,
        json!({"model": "mock-chat", "upstream": "m"}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["ok"], true, "给了 64 就该答对：{v}");
    assert_eq!(v["max_tokens"], 64, "{v}");
    assert_eq!(v["retried_with_more_tokens"], false, "一次就成，不必重问：{v}");
    assert_eq!(roomy.count(), 1, "只该打一发");

    // 额度 < 200 才截断：第一发 64 会被截断，重问 256 才答对
    let tight = start_mock(Reply::TruncatesBelow(200)).await;
    let b = f.add_channel(
        "要更多额度的渠道",
        &tight.base,
        ChannelSpec {
            secret: Some("sk-b".into()),
            models: vec![("mock-chat".into(), Some("m".into()))],
            ..Default::default()
        },
    );
    let (s, v) = post_with_token(
        &f,
        &format!("/api/channels/{}/vision-test", b.0),
        &token,
        json!({"model": "mock-chat", "upstream": "m"}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["ok"], true, "截断之后多给额度答对了，要算它能看图：{v}");
    assert_eq!(v["retried_with_more_tokens"], true, "{v}");
    assert_eq!(v["max_tokens"], 256, "重问要给更多：{v}");
    assert_eq!(v["reply"], "红", "{v}");
    assert!(v["note"].as_str().unwrap().contains("真看见了"), "{v}");
    assert_eq!(tight.count(), 2, "截断那一发 + 重问那一发 = 两发");
    // 两发都要真带图
    let seen = tight.seen();
    assert!(seen.iter().all(|x| x.has_image), "重问也要带图");
}

/// 一直截断（额度怎么给都不够）：不许判成「能看图」，而且要说清是**被截断**，
/// 别让用户以为模型看不见。
#[tokio::test]
async fn a_reply_that_stays_truncated_is_not_a_yes_and_says_so() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::TruncatesBelow(99_999)).await;
    let ch = f.add_channel(
        "永远截断的渠道",
        &m.base,
        ChannelSpec {
            secret: Some("sk-a".into()),
            models: vec![("mock-chat".into(), Some("m".into()))],
            ..Default::default()
        },
    );
    let token = {
        let conn = f.state.conn();
        tokengo_server::db::sessions::create_session(&conn, None).unwrap()
    };
    let (s, v) = post_with_token(
        &f,
        &format!("/api/channels/{}/vision-test", ch.0),
        &token,
        json!({"model": "mock-chat", "upstream": "m"}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["ok"], false, "没答出颜色就不许判成能看图：{v}");
    assert_eq!(v["applied"], false, "更不许把标记落库：{v}");
    let note = v["note"].as_str().unwrap();
    assert!(note.contains("截断"), "要明说是被截断：{note}");
    assert!(note.contains("256"), "要把给了多少额度说出来：{note}");
    assert_eq!(m.count(), 2, "截断 + 重问 = 两发，不多打");
    // 没标上
    let (_, v) = get_with_token(&f, "/api/channels", &token).await;
    let l = v["channels"].as_array().unwrap().iter().find(|l| l["id"] == ch.0).unwrap();
    assert_eq!(l["vision_count"], 0, "{v}");
}

/// 名字里带 `/`（`BAAI/bge-m3`）时，面板接口的路径参数**必须转义**才匹配得上。
#[tokio::test]
async fn a_model_name_with_a_slash_works_in_the_panel_api() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Ok).await;
    let a = f.add_channel(
        "渠道",
        &m.base,
        ChannelSpec {
            models: vec![("BAAI/bge-m3".into(), None)],
            ..Default::default()
        },
    );
    f.serve("BAAI/bge-m3", &[a]);
    let token = {
        let conn = f.state.conn();
        tokengo_server::db::sessions::create_session(&conn, None).unwrap()
    };

    // 不转义：路径被当成三段，路由匹配不上（这就是那个 404 的来源）
    let (s, _) = put_with_token(
        &f,
        "/api/models/BAAI/bge-m3/kind",
        &token,
        json!({"kind": "embeddings"}),
    )
    .await;
    assert_eq!(s, StatusCode::NOT_FOUND, "不转义就该匹配不上");

    // 转义之后：定得掉，也读得回来
    let (s, v) = put_with_token(
        &f,
        "/api/models/BAAI%2Fbge-m3/kind",
        &token,
        json!({"kind": "embeddings"}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["kind"], "embeddings");
    assert_eq!(v["kind_source"], "manual");

    // 「立刻试首选」（回切检查点归零）那条也一样要转义
    let (s, _) = post_with_token(&f, "/api/routing/BAAI%2Fbge-m3/reprobe", &token, json!({})).await;
    assert_eq!(s, StatusCode::OK, "转义的名字也要能回切");
    // 不存在的名字是 404（不许假装成功）
    let (s, _) = post_with_token(&f, "/api/routing/没这个名字/reprobe", &token, json!({})).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

/// 删/挪一个不存在的东西 → 404，不许 500、也不许假装成功。
#[tokio::test]
async fn deleting_something_that_is_not_there_says_404_not_500() {
    let f = fixture();
    f.with_key();
    let token = {
        let conn = f.state.conn();
        tokengo_server::db::sessions::create_session(&conn, None).unwrap()
    };

    // 渠道：建了再删（200），删第二下要 404
    let m = start_mock(Reply::Ok).await;
    let ch = f.add_channel("删两次的渠道", &m.base, ChannelSpec::default());
    let req = |uri: &str| {
        axum::http::Request::builder()
            .method("DELETE")
            .uri(uri.to_string())
            .header("authorization", format!("Bearer {token}"))
            .body(axum::body::Body::empty())
            .unwrap()
    };
    let resp = app(f.state.clone())
        .oneshot(req(&format!("/api/channels/{}", ch.0)))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let resp = app(f.state.clone())
        .oneshot(req(&format!("/api/channels/{}", ch.0)))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND, "删第二下要 404，不许 500");

    // 改一个不存在的渠道的顺序：也 404（不是 500，也不是悄悄什么都没做还回 200）
    let (s, _) = post_with_token(&f, "/api/channels/99987/move", &token, json!({"up": true})).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

/// 「这条请求到底带没带图」要记进账：用户报「模型识别不了图片」时，先看这一列就能分清
/// 是**客户端根本没把图发上来**，还是网关/上游看不见。
///
/// 三种情形都钉住：纯文字 = 不带图；带图且有人能看 = 带图 + 成功；
/// 带图但一条能看图的渠道都没有 = 带图 + 422（图确实到了网关，只是没人能接）。
#[tokio::test]
async fn the_request_log_says_whether_an_image_came_in() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Ok).await;
    let plain = f.add_channel(
        "看不见的渠道",
        &m.base,
        ChannelSpec {
            models: vec![("mock-chat".into(), None)],
            vision: vec![],
            ..Default::default()
        },
    );
    f.serve("mock-chat", &[plain]);
    let token = {
        let conn = f.state.conn();
        tokengo_server::db::sessions::create_session(&conn, None).unwrap()
    };
    let img = json!({"type": "image_url", "image_url": {"url": "data:image/png;base64,iVBORw0KGgo="}});

    // ① 纯文字
    let (s, _, _) = post(
        &f,
        CHAT,
        Some(KEY),
        json!({"model": "mock-chat", "messages": [{"role": "user", "content": "在吗"}]}),
    )
    .await;
    assert_eq!(s, StatusCode::OK);

    // ② 带图，但这条渠道没标能看图 → 422，账上仍要记「带图」
    let (s, _, _) = post(
        &f,
        CHAT,
        Some(KEY),
        json!({"model": "mock-chat", "messages": [{"role": "user", "content": [
            {"type": "text", "text": "这是什么"},
            img.clone(),
        ]}]}),
    )
    .await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "没人能看图要给 422");

    // ③ 把渠道标成能看图 → 同样带图的一发应当成功
    {
        let conn = f.state.conn();
        tokengo_server::db::channels::set_model_vision(&conn, plain, "mock-chat", true).unwrap();
    }
    let (s, _, _) = post(
        &f,
        CHAT,
        Some(KEY),
        json!({"model": "mock-chat", "messages": [{"role": "user", "content": [
            {"type": "text", "text": "这是什么"},
            img.clone(),
        ]}]}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "标了能看图就该走起来");

    // 账上读回来：三条请求的 has_image 依次是 否 / 是 / 是
    let (s, v) = get_with_token(&f, "/api/logs?limit=10", &token).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let logs = v["logs"].as_array().unwrap();
    let got: Vec<(String, bool)> = logs
        .iter()
        .rev()
        .map(|r| (r["status"].as_str().unwrap().to_string(), r["has_image"].as_bool().unwrap()))
        .collect();
    assert_eq!(
        got,
        vec![
            ("ok".to_string(), false),
            ("client_error".to_string(), true),
            ("ok".to_string(), true),
        ],
        "账上要能分清哪条带了图：{v}"
    );
}

// ─────────────────── 验收点：每条渠道的并发上限（v0.5.0，2026-10-18） ───────────────────

/// 一条渠道标了「同时最多 2 发」，同时来 4 发：**上游最多同时看到 2 发**，
/// 另外 2 发在网关门口排队，最后全都成功（不是被拒）。
///
/// 反证：让网关不看 `max_concurrent`（当 0 处理）→ 上游会同时看到 4 发，这条用例变红。
#[tokio::test]
async fn a_channel_cap_queues_instead_of_stampeding_the_upstream() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::SlowOk(120)).await;
    let ch = f.add_channel(
        "限并发",
        &m.base,
        ChannelSpec { cap: 2, ..Default::default() },
    );
    f.serve("mock-chat", &[ch]);

    let futures: Vec<_> = (0..4)
        .map(|i| {
            let f = &f;
            async move {
                post(
                    f,
                    CHAT,
                    Some(KEY),
                    json!({"model": "mock-chat", "messages": [{"role": "user", "content": format!("第{i}发")}]}),
                )
                .await
            }
        })
        .collect();
    let outs = futures_util::future::join_all(futures).await;

    for (s, body, _) in &outs {
        assert_eq!(*s, StatusCode::OK, "排队的请求最终也要成功：{body:?}");
    }
    assert_eq!(m.count(), 4, "四发最后都该真发出去");
    assert_eq!(
        m.peak_inflight(),
        2,
        "上限 2 就该真跑满 2（只跑到 1 说明排队过头了），实际 {}",
        m.peak_inflight()
    );
}

/// 上限 0 = 不限：四发同时打过去，上游就该同时看到四发（行为与改版前一致）。
#[tokio::test]
async fn without_a_cap_requests_are_not_gated() {
    let f = fixture();
    f.with_key();
    // Synchronize arrivals rather than assuming authentication fits a 120ms sleep window.
    let m = start_mock(Reply::ConcurrentOk(Arc::new(tokio::sync::Barrier::new(4)))).await;
    let ch = f.add_channel("不限", &m.base, ChannelSpec::default());
    f.serve("mock-chat", &[ch]);

    let futures: Vec<_> = (0..4)
        .map(|i| {
            let f = &f;
            async move {
                post(
                    f,
                    CHAT,
                    Some(KEY),
                    json!({"model": "mock-chat", "messages": [{"role": "user", "content": format!("第{i}发")}]}),
                )
                .await
            }
        })
        .collect();
    let outs = futures_util::future::join_all(futures).await;
    for (s, _, _) in &outs {
        assert_eq!(*s, StatusCode::OK);
    }
    assert_eq!(m.peak_inflight(), 4, "不配上限就不拦：四发同时上去");
}

/// 一条渠道满了 → **先换别的渠道**（不是干等）。两条渠道各限 1，同时来 2 发：
/// 两发分别落到两条渠道上，每家同时只看到 1 发。
#[tokio::test]
async fn a_saturated_channel_makes_the_request_try_the_other_one() {
    let f = fixture();
    f.with_key();
    let a = start_mock(Reply::SlowOk(120)).await;
    let b = start_mock(Reply::SlowOk(120)).await;
    let ca = f.add_channel("甲", &a.base, ChannelSpec { cap: 1, ..Default::default() });
    let cb = f.add_channel("乙", &b.base, ChannelSpec { cap: 1, ..Default::default() });
    f.serve("mock-chat", &[ca, cb]);

    let futures: Vec<_> = (0..2)
        .map(|i| {
            let f = &f;
            async move {
                post(
                    f,
                    CHAT,
                    Some(KEY),
                    json!({"model": "mock-chat", "messages": [{"role": "user", "content": format!("第{i}发")}]}),
                )
                .await
            }
        })
        .collect();
    let outs = futures_util::future::join_all(futures).await;
    for (s, _, _) in &outs {
        assert_eq!(*s, StatusCode::OK);
    }
    assert!(a.peak_inflight() <= 1, "甲最多同时 1 发，实际 {}", a.peak_inflight());
    assert!(b.peak_inflight() <= 1, "乙最多同时 1 发，实际 {}", b.peak_inflight());
    assert_eq!(a.count() + b.count(), 2, "两发都发出去了");
}

/// **并发一上来，成功的请求绝不许变成 500**（2026-10-18 压测踩出来的真缺陷）。
///
/// 改版前：64 并发打 256 发，稳定有 3%~4% 拿到 500，正文是
/// 「persist_state(auto) 被重入调用 —— 调用方正持有数据库锁」——
/// 那发请求上游其实已经答好了（尝试账全是 success），只是记账抢不到库锁。
///
/// 反证：把 `persist_state` 改回「抢不到锁就报错」→ 这里会零星出现 500。
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn high_concurrency_never_turns_a_good_request_into_a_500() {
    const N: usize = 256;
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::SlowOk(20)).await;
    let ch = f.add_channel("mock", &m.base, ChannelSpec::default());
    f.serve("mock-chat", &[ch]);

    let futures: Vec<_> = (0..N)
        .map(|i| {
            let f = &f;
            async move {
                post(
                    f,
                    CHAT,
                    Some(KEY),
                    json!({"model": "mock-chat", "messages": [{"role": "user", "content": format!("第{i}发")}]}),
                )
                .await
            }
        })
        .collect();
    let outs = futures_util::future::join_all(futures).await;

    let bad: Vec<_> = outs
        .iter()
        .filter(|(s, _, _)| *s != StatusCode::OK)
        .map(|(s, b, _)| format!("{s} {}", String::from_utf8_lossy(b)))
        .collect();
    assert!(bad.is_empty(), "并发下不许出现非 200，实际 {} 发：{:?}", bad.len(), bad.first());

    // One drain is not a completion barrier: the financial outbox retry worker
    // may hold the DB, and drain_writes deliberately requeues the remaining batch.
    // Prove this using a real held DB mutex rather than relying on load timing.
    let queued_after_http = f.state.pending_writes();
    assert!(queued_after_http > 0, "outbound progress is queued for these requests");
    {
        let held = f.state.conn();
        assert_eq!(f.state.drain_writes(), 0, "a busy DB must defer the batch");
        let deferred = f.state.pending_writes();
        // Repeated routing-state jobs may coalesce; request/attempt completeness
        // is verified below, so do not confuse that intentional coalescing with loss.
        assert!(deferred > 0 && deferred <= queued_after_http, "a busy DB must retain unfinished jobs");
        drop(held);
    }
    // 账要记全：等待队列与正在交付的批次均归零，最终完整性条件不放宽。
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        while f.state.pending_writes() > 0 {
            f.state.drain_writes();
            if f.state.pending_writes() > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
        }
    }).await.expect("all deferred diagnostic writes must drain within ten seconds");
    let n_ok: i64 = f
        .state
        .conn()
        .query_row(
            "SELECT count(*) FROM requests WHERE status = 'ok'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n_ok as usize, N, "每一发都要记成成功");
    let conn = f.state.conn();
    let (total, running):(i64,i64)=conn.query_row("SELECT COUNT(*),SUM(status='running') FROM requests",[],|row|Ok((row.get(0)?,row.get(1)?))).unwrap();
    let (attempts, successful_attempts):(i64,i64)=conn.query_row("SELECT COUNT(*),SUM(outcome='success') FROM attempts",[],|row|Ok((row.get(0)?,row.get(1)?))).unwrap();
    assert_eq!((total,running,attempts,successful_attempts),(N as i64,0,N as i64,N as i64),"all requests and their attempts must be terminal and complete");
    eprintln!("HTTP {N}/{N} successful; deferred at HTTP end={queued_after_http}; final pending=0; requests={total}, running={running}, attempts={attempts}, successful_attempts={successful_attempts}");
}

// ───────────────────────── 保留名 auto ─────────────────────────

/// `auto`：在**用户勾选过的模型**里挑一个现在最优的现场发出去。
///
/// 排序看实测（最近在失败的排后面），所以这条用例先把 cand-a 打成一败涂地，
/// 再打 auto —— 它该绕开 cand-a，直接落到 cand-b。
#[tokio::test]
async fn the_reserved_auto_picks_among_the_checked_models() {
    let f = fixture();
    f.with_key();
    let a = f.add_channel(
        "挂了的那条",
        "http://127.0.0.1:1/v1", // 连不上
        ChannelSpec::default(),
    );
    let good = start_mock(Reply::Ok).await;
    let b = f.add_channel("好好的那条", &good.base, ChannelSpec::default());
    f.serve("cand-a", &[a]);
    f.serve("cand-b", &[b]);

    // 先把 cand-a 打出毛病（4 次尝试全记成渠道的毛病）
    let (s, _, _) = post(&f, CHAT, Some(KEY), json!({"model": "cand-a", "messages": []})).await;
    assert_ne!(s, StatusCode::OK, "这条渠道本来就是坏的");
    let before = good.count();

    // 再打 auto：cand-a 刚失败过 → 该先挑 cand-b
    let (s, body, _) = post(&f, CHAT, Some(KEY), json!({"model": "auto", "messages": [{"role": "user", "content": "在吗"}]})).await;
    assert_eq!(s, StatusCode::OK, "{body:?}");
    assert_eq!(good.count(), before + 1, "上游真被打了");
    let seen = good.seen();
    assert_eq!(
        seen.last().unwrap().model.as_str(),
        "cand-b",
        "发给上游的必须是它挑中的那个模型名（不是 auto）"
    );

    // 账上写清「真正被叫的是谁」
    let served: Vec<String> = {
        let conn = f.state.conn();
        let mut stmt = conn.prepare("SELECT served_model FROM requests ORDER BY id").unwrap();
        let v = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        v
    };
    assert_eq!(served.len(), 2);
    assert_eq!(served[1], "cand-b", "auto 那一发要记下它挑中了谁：{served:?}");
}

/// `auto` 只挑**能走这个端点**的模型：对话请求不会去挑向量模型。
#[tokio::test]
async fn auto_only_picks_models_of_the_same_kind() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Ok).await;
    let ch = f.add_channel(
        "什么都能发的渠道",
        &m.base,
        ChannelSpec {
            models: vec![("向量那个".into(), None), ("对话那个".into(), None)],
            ..Default::default()
        },
    );
    f.serve("向量那个", &[ch]);
    f.serve("对话那个", &[ch]);
    let token = {
        let conn = f.state.conn();
        tokengo_server::db::sessions::create_session(&conn, None).unwrap()
    };
    // 把「向量那个」定成向量模型（自动挑要按用途分家）
    let (s, _) = put_with_token(&f, "/api/models/向量那个/kind", &token, json!({"kind": "embeddings"})).await;
    assert_eq!(s, StatusCode::OK);

    // 对话请求打 auto：候选里只该有「对话那个」
    let (_, v) = get_with_token(&f, "/api/model-routes", &token).await;
    assert_eq!(v["auto"]["chat"], json!(["对话那个"]), "{v}");
    assert_eq!(v["auto"]["embeddings"], json!(["向量那个"]), "{v}");

    let (s, _, _) = post(&f, CHAT, Some(KEY), json!({"model": "auto", "messages": []})).await;
    assert_eq!(s, StatusCode::OK);
    let seen = m.seen();
    assert_eq!(seen[0].model.as_str(), "对话那个", "别拿对话请求去打听向量模型");
}

/// `auto` 的候选链会**挨个往下试**：第一个候选整条都挂了，就落到下一个候选，
/// 全程只碰用户勾选过的名字。
#[tokio::test]
async fn auto_falls_over_to_the_next_candidate() {
    let f = fixture();
    f.with_key();
    let bad = start_mock(Reply::Status(500, "boom")).await;
    let good = start_mock(Reply::Ok).await;
    let a = f.add_channel("会 500 的渠道", &bad.base, ChannelSpec::default());
    let b = f.add_channel("好好的渠道", &good.base, ChannelSpec::default());
    // 名字排序：a-先试 在前，所以 auto 第一个挑它
    f.serve("a-先试", &[a]);
    f.serve("b-后试", &[b]);

    let (s, body, _) = post(
        &f,
        "/v1/chat/completions",
        Some(KEY),
        json!({"model": "auto", "messages": [{"role": "user", "content": "在吗"}]}),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "第一个候选挂了，要落到第二个：{body:?}");
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["choices"][0]["message"]["content"], "你好");

    let att = f.attempts();
    assert!(att.iter().any(|x| x.0 == a.0), "先试过第一个候选：{att:?}");
    assert_eq!(att.last().unwrap().0, b.0, "最后落到第二个候选：{att:?}");
}

/// 用户口径：**勾选（指定）使用的模型为 0 时，客户端不显示 auto** —— 打了也要 404 说清。
///
/// 反证（现网那种情况）：一条渠道只勾了 `auto` 自己，等于一个模型都没指定 ——
/// auto 不是兜底，它挑不出任何东西。
#[tokio::test]
async fn the_auto_row_is_hidden_when_nothing_is_checked() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Ok).await;
    // 一条渠道都不建：清单是空的，连 auto 都没有
    let (s, v) = get(&f, "/v1/models", Some(KEY)).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["data"], json!([]), "一个模型都没勾，清单就该是空的：{v}");

    // 只勾了 auto 自己（上游中继常见）：仍然等于一个都没指定
    let only_auto = f.add_channel(
        "只勾了 auto 的渠道",
        &m.base,
        ChannelSpec {
            models: vec![("auto".into(), None)],
            ..Default::default()
        },
    );
    f.serve("别的名字", &[only_auto]);
    let (s, v) = get(&f, "/v1/models", Some(KEY)).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(v["data"], json!([]), "只勾了 auto 自己 = 一个都没指定：{v}");
    let (s, body, _) = post(&f, CHAT, Some(KEY), json!({"model": "auto", "messages": []})).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "挑不出东西就 404，不做兜底");
    let v: Value = serde_json::from_slice(&body).unwrap();
    let msg = v["error"]["message"].as_str().unwrap();
    assert!(msg.contains("没有可挑的模型"), "要说清 auto 挑不出模型：{msg}");
    assert_eq!(m.count(), 0, "一条渠道都不许碰");

    // 勾上一个真模型名 → auto 立刻出现，也真能挑到它
    tokengo_server::db::channels::set_models(
        &f.state.conn(),
        only_auto,
        &[tokengo_server::db::channels::ModelMapping::new("真模型", None, false)],
    )
    .unwrap();
    let (s, v) = get(&f, "/v1/models", Some(KEY)).await;
    assert_eq!(s, StatusCode::OK);
    let ids: Vec<String> = v["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(ids, vec!["auto".to_string(), "真模型".to_string()], "{v}");
    let (s, _, _) = post(&f, CHAT, Some(KEY), json!({"model": "auto", "messages": []})).await;
    assert_eq!(s, StatusCode::OK);
    let seen = m.seen();
    assert_eq!(seen.last().unwrap().model.as_str(), "真模型");
}

/// auto 保留模型基本字段、vision/kind及已文档化的参数扩展，不泄漏路由结构。
///
/// 缘由（2026-10-18 现网）：某客户端把清单读了以后按类型过滤，`kind` 是空的行整条不显示 ——
/// 于是 auto 在客户端里凭空消失。以前这条还塞过 `auto` / `picks` 两个自定义字段，
/// 这些路由内部字段继续禁止；新 model_parameters 扩展只提供动态/未知说明。
/// 历史严格解析客户端是否接受新扩展仍需单独复验，不能由本测试推断。
#[tokio::test]
async fn the_auto_row_looks_like_a_plain_model_and_says_what_it_can_do() {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::Ok).await;
    let ch = f.add_channel(
        "什么都能发的渠道",
        &m.base,
        ChannelSpec {
            models: vec![("对话那个".into(), None), ("向量那个".into(), None)],
            ..Default::default()
        },
    );
    f.serve("对话那个", &[ch]);
    f.serve("向量那个", &[ch]);
    let token = {
        let conn = f.state.conn();
        tokengo_server::db::sessions::create_session(&conn, None).unwrap()
    };
    let (s, _) = put_with_token(&f, "/api/models/向量那个/kind", &token, json!({"kind": "embeddings"})).await;
    assert_eq!(s, StatusCode::OK);

    let (s, v) = get(&f, "/v1/models", Some(KEY)).await;
    assert_eq!(s, StatusCode::OK);
    let auto = v["data"].as_array().unwrap().iter().find(|x| x["id"] == "auto").unwrap();
    let keys: Vec<String> = auto.as_object().unwrap().keys().cloned().collect();
    assert_eq!(
        keys,
        vec!["created", "id", "kind", "model_parameters", "object", "owned_by", "vision"],
        "只允许模型基本字段、用途与已定义的参数扩展，不能混入路由内部字段：{auto}"
    );
    assert_eq!(auto["kind"], "chat", "能干对话就得说自己能干对话：{auto}");
    assert_eq!(auto["vision"], false, "{auto}");
    assert!(auto["created"].as_i64().unwrap() > 0, "created 得像个真时间：{auto}");
    let parameters=auto["model_parameters"].clone();
    assert_eq!(parameters["evidence"],json!({"source":"dynamic","live_capacity_verified":false}));
    assert!(parameters["context_window"].is_null());
    assert!(parameters["protocol"].is_null());
    assert_eq!(parameters["context_limits"],json!({"manual":null,"source_declared":null}));
    for field in ["source_limits","admission_bounds"] {
        assert_eq!(parameters[field],json!({"max_input_tokens":null,"max_output_tokens":null}));
    }
    assert_eq!(parameters["max_input_tokens"],json!({"thinking_on":null,"thinking_off":null}));
    for field in ["max_tokens","max_completion_tokens"] {
        assert_eq!(parameters["output_limits"][field],json!({"thinking_on":null,"thinking_off":null,"semantics":null}));
    }
    for field in ["protocols","output_parameters","source_variants"] {assert_eq!(parameters[field],json!([]));}
    assert_eq!(parameters["reasoning"]["status"],"unknown");
    assert_eq!(parameters["reasoning"]["levels"],json!([]));
    assert!(!parameters["constraints"].as_array().unwrap().is_empty());
    let serialized=parameters.to_string();
    for internal in ["\"channel_id\"","\"source_id\"","\"base_url\"","\"source_url\"","\"upstream_model\"","\"picks\"","什么都能发的渠道","对话那个","向量那个","://"] {
        assert!(!serialized.contains(internal),"动态参数不能暴露内部来源：{serialized}");
    }

    // 只有向量模型可用时，auto 说的是「我能干向量」——这样按类型过滤的客户端才留得住它
    let (s, _) = put_with_token(&f, "/api/models/对话那个/kind", &token, json!({"kind": "embeddings"})).await;
    assert_eq!(s, StatusCode::OK);
    let (s, v) = get(&f, "/v1/models", Some(KEY)).await;
    assert_eq!(s, StatusCode::OK);
    let auto = v["data"].as_array().unwrap().iter().find(|x| x["id"] == "auto").unwrap();
    assert_eq!(auto["kind"], "embeddings", "{auto}");
    assert_eq!(auto["model_parameters"],parameters,"用途变化不能将动态入口变成固定容量承诺");
}

#[tokio::test]
async fn failed_requests_never_teach_a_model_type() {
    for reply in [Reply::Status(400,"bad request"), Reply::Empty] {
        let f = fixture(); f.with_key();
        let mock = start_mock(reply).await;
        let ch = f.add_channel("failed", &mock.base, ChannelSpec::default());
        f.serve("untouched", &[ch]);
        let (status,_,_) = post(&f,CHAT,Some(KEY),json!({"model":"untouched","messages":[]})).await;
        assert_ne!(status,StatusCode::OK);
        assert!(tokengo_server::db::kinds::get(&f.state.conn(),"untouched").unwrap().is_none());
    }
}

#[tokio::test]
async fn completed_stream_teaches_the_served_model_type() {
    let f = fixture(); f.with_key();
    let mock = start_mock(Reply::Sse).await;
    let ch = f.add_channel("stream", &mock.base, ChannelSpec::default());
    f.serve("stream-model", &[ch]);
    let (status,_,_) = post(&f,CHAT,Some(KEY),json!({"model":"auto","messages":[],"stream":true})).await;
    assert_eq!(status,StatusCode::OK);
    let conn = f.state.conn();
    let kind = tokengo_server::db::kinds::get(&conn,"stream-model").unwrap().unwrap();
    assert_eq!(kind.kind,tokengo_shared::ModelKind::Chat);
    assert!(tokengo_server::db::kinds::get(&conn,"auto").unwrap().is_none());
}

#[tokio::test]
async fn autonomous_type_detection_needs_no_user_traffic_and_respects_scope() {
    let f=fixture(); f.with_key();
    let mock=start_mock(Reply::Ok).await;
    let ch=f.add_channel("detect",&mock.base,ChannelSpec::default());
    f.serve("public",&[ch]);
    tokengo_server::db::channels::set_models(&f.state.conn(),ch,&[
        tokengo_server::db::channels::ModelMapping::new("public",Some("upstream-real".into()),false),
        tokengo_server::db::channels::ModelMapping::new("auto",None,false),
    ]).unwrap();
    tokengo_server::type_detector::tick(&f.state).await.unwrap();
    assert_eq!(mock.count(),1);
    assert_eq!(mock.seen()[0].model,"upstream-real");
    let conn=f.state.conn();
    assert_eq!(tokengo_server::db::kinds::get(&conn,"public").unwrap().unwrap().kind,tokengo_shared::ModelKind::Chat);
    assert_eq!(conn.query_row("SELECT COUNT(*) FROM requests",[],|x|x.get::<_,i64>(0)).unwrap(),0);
    assert_eq!(conn.query_row("SELECT COUNT(*) FROM attempts",[],|x|x.get::<_,i64>(0)).unwrap(),0);
    assert_eq!(conn.query_row("SELECT COUNT(*) FROM routing_state",[],|x|x.get::<_,i64>(0)).unwrap(),0);
    drop(conn);
    tokengo_server::type_detector::tick(&f.state).await.unwrap();
    assert_eq!(mock.count(),1,"identified models must not be probed again");
}

#[tokio::test]
async fn autonomous_detection_checks_embedding_and_rerank_response_shapes() {
    for (body,expected) in [
        (r#"{"data":[{"embedding":[0.1,0.2]}]}"#,tokengo_shared::ModelKind::Embeddings),
        (r#"{"results":[{"index":0,"relevance_score":0.6}]}"#,tokengo_shared::ModelKind::Rerank),
    ] {
        let f=fixture(); let mock=start_mock(Reply::Status(200,body)).await;
        let ch=f.add_channel("detect",&mock.base,ChannelSpec::default()); f.serve("test",&[ch]);
        tokengo_server::type_detector::tick(&f.state).await.unwrap();
        assert_eq!(tokengo_server::db::kinds::get(&f.state.conn(),"test").unwrap().unwrap().kind,expected);
    }
}

#[tokio::test]
async fn failed_autonomous_detection_backs_off_and_disabled_models_are_skipped() {
    let f=fixture();let mock=start_mock(Reply::Status(429,"limited")).await;
    let ch=f.add_channel("detect",&mock.base,ChannelSpec::default());f.serve("test",&[ch]);
    tokengo_server::type_detector::tick(&f.state).await.unwrap();
    tokengo_server::type_detector::tick(&f.state).await.unwrap();
    assert_eq!(mock.count(),1,"429 must stop the endpoint loop and back off");
    assert!(tokengo_server::db::kinds::get(&f.state.conn(),"test").unwrap().is_none());
    tokengo_server::db::channels::update(&f.state.conn(),ch,"detect",&mock.base,false,false,0).unwrap();
    tokengo_server::type_detector::tick(&f.state).await.unwrap();
    assert_eq!(mock.count(),1);
}

#[tokio::test]
async fn detector_background_task_identifies_without_any_client_request() {
    let f=fixture();let mock=start_mock(Reply::Ok).await;
    let ch=f.add_channel("background",&mock.base,ChannelSpec::default());f.serve("background-model",&[ch]);
    let task=tokengo_server::type_detector::spawn(f.state.clone());
    for _ in 0..100 {
        if tokengo_server::db::kinds::get(&f.state.conn(),"background-model").unwrap().is_some() { break; }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    task.abort();
    assert_eq!(mock.count(),1);
    assert_eq!(tokengo_server::db::kinds::get(&f.state.conn(),"background-model").unwrap().unwrap().kind,tokengo_shared::ModelKind::Chat);
}

#[tokio::test]
async fn autonomous_vision_verifies_real_model_alias_and_enables_auto_images() {
    let f=fixture();f.with_key();let mock=start_mock(Reply::SawRed).await;
    let ch=f.add_channel("images",&mock.base,ChannelSpec::default());f.serve("public",&[ch]);
    tokengo_server::db::channels::set_models(&f.state.conn(),ch,&[tokengo_server::db::channels::ModelMapping::new("public",Some("real-image-model".into()),false)]).unwrap();
    tokengo_server::db::kinds::learn(&f.state.conn(),"public",tokengo_shared::ModelKind::Chat).unwrap();
    tokengo_server::vision_detector::tick(&f.state).await.unwrap();
    assert_eq!(mock.count(),1);assert_eq!(mock.seen()[0].model,"real-image-model");
    let conn=f.state.conn();assert!(tokengo_server::db::channels::get(&conn,ch).unwrap().unwrap().models[0].vision);
    assert_eq!(conn.query_row("SELECT COUNT(*) FROM requests",[],|r|r.get::<_,i64>(0)).unwrap(),0);
    drop(conn);
    let (_,v)=get(&f,"/v1/models",Some(KEY)).await;
    assert_eq!(v["data"].as_array().unwrap().iter().find(|r|r["id"]=="auto").unwrap()["vision"],true);
    tokengo_server::vision_detector::tick(&f.state).await.unwrap();assert_eq!(mock.count(),1);
}
#[tokio::test]
async fn autonomous_vision_rechecks_exhausted_chat_probe_using_native_responses() {
    use tokengo_server::{db, protocol::Protocol, protocol_config};

    let f = fixture();
    let mock = start_mock(Reply::ResponsesVision).await;
    let ch = f.add_channel("native responses", &mock.base, ChannelSpec {
        secret: Some("sk-vision".into()),
        ..Default::default()
    });
    f.serve("public", &[ch]);
    {
        let conn = f.state.conn();
        db::channels::set_models(&conn, ch, &[db::channels::ModelMapping::new("public", Some("native-model".into()), false)]).unwrap();
        db::kinds::learn(&conn, "public", tokengo_shared::ModelKind::Chat).unwrap();
    }
    mock.inner.replies.lock().unwrap().push_back(Reply::Status(400, "chat rejected"));
    tokengo_server::vision_detector::tick(&f.state).await.unwrap();
    {
        let conn = f.state.conn();
        conn.execute("UPDATE model_vision_checks SET tries=3 WHERE channel_id=?1", [ch.0]).unwrap();
        protocol_config::save(&conn, ch.0, &protocol_config::Capabilities {
            native: vec![Protocol::Chat, Protocol::Responses],
            ..Default::default()
        }).unwrap();
    }
    tokengo_server::vision_detector::tick(&f.state).await.unwrap();
    let seen = mock.seen();
    assert_eq!(seen.len(), 2, "old Chat backoff must not prevent a Responses test");
    assert_eq!(seen[0].path, "/v1/chat/completions");
    let sent = &seen[1];
    assert_eq!(sent.path, "/v1/responses");
    assert_eq!(sent.model, "native-model");
    assert_eq!(sent.auth.as_deref(), Some("Bearer sk-vision"));
    let image = &sent.body["input"][0]["content"][1];
    assert_eq!(image["type"], "input_image");
    assert!(image["image_url"].as_str().unwrap().starts_with("data:image/png;base64,"));
    assert!(sent.body.get("messages").is_none());
    assert!(sent.body.get("max_tokens").is_none());
    assert!(db::channels::get(&f.state.conn(), ch).unwrap().unwrap().models[0].vision);
    assert!(f.request_rows().is_empty());
    tokengo_server::vision_detector::tick(&f.state).await.unwrap();
    assert_eq!(mock.count(), 2);
}

#[tokio::test]
async fn native_responses_vision_ignores_guessed_colors_and_respects_manual_off() {
    use tokengo_server::{db, protocol::Protocol, protocol_config};

    let f = fixture();
    let mock = start_mock(Reply::Status(200, r#"{"status":"completed","output":[{"type":"message","role":"assistant","content":[{"type":"output_text","text":"RED,RED,RED,RED"}]}]}"#)).await;
    let ch = f.add_channel("native responses", &mock.base, ChannelSpec::default());
    f.serve("unclassified", &[ch]);
    {
        let conn = f.state.conn();
        protocol_config::save(&conn, ch.0, &protocol_config::Capabilities {
            native: vec![Protocol::Responses],
            ..Default::default()
        }).unwrap();
        assert_eq!(db::model_routes::routes_for(&conn, "unclassified").unwrap().unwrap().kind,
            tokengo_shared::ModelKind::Unknown);
    }
    tokengo_server::vision_detector::tick(&f.state).await.unwrap();
    assert_eq!(mock.count(), 1);
    assert_eq!(mock.seen()[0].path, "/v1/responses");
    assert!(!db::channels::get(&f.state.conn(), ch).unwrap().unwrap().models[0].vision);
    {
        let conn = f.state.conn();
        db::channels::set_manual_model_vision(&conn, ch, "unclassified", false).unwrap();
        conn.execute("UPDATE model_vision_checks SET next_at=0", []).unwrap();
    }
    tokengo_server::vision_detector::tick(&f.state).await.unwrap();
    assert_eq!(mock.count(), 1, "manual Off prevents further background calls");
}

#[tokio::test]
async fn failed_vision_does_not_grant_capability_and_backs_off() {
    let f=fixture();let mock=start_mock(Reply::Status(429,"limited")).await;
    let ch=f.add_channel("images",&mock.base,ChannelSpec::default());f.serve("public",&[ch]);
    tokengo_server::db::kinds::learn(&f.state.conn(),"public",tokengo_shared::ModelKind::Chat).unwrap();
    tokengo_server::vision_detector::tick(&f.state).await.unwrap();
    tokengo_server::vision_detector::tick(&f.state).await.unwrap();assert_eq!(mock.count(),1);
    assert!(!tokengo_server::db::channels::get(&f.state.conn(),ch).unwrap().unwrap().models[0].vision);
}

#[tokio::test]
async fn recent_calls_keep_user_agent_and_stream_first_byte_latency() {
    let f=fixture(); f.with_key(); let m=start_mock(Reply::Sse).await;
    let ch=f.add_channel("detail",&m.base,ChannelSpec::default());f.serve("test-detail",&[ch]);
    let request=axum::http::Request::builder().method("POST").uri(CHAT)
        .header("authorization",format!("Bearer {KEY}"))
        .header("content-type","application/json").header("user-agent","UI-regression/1.0")
        .header("x-real-ip","192.0.2.45")
        .body(axum::body::Body::from(json!({"model":"test-detail","messages":[],"stream":true}).to_string())).unwrap();
    let resp=tokengo_server::app(f.state.clone()).oneshot(request).await.unwrap();
    let _=axum::body::to_bytes(resp.into_body(),usize::MAX).await.unwrap();
    let conn=f.state.conn();let row=tokengo_server::db::requests::recent(&conn,1).unwrap().remove(0);
    assert_eq!(row.user_agent.as_deref(),Some("UI-regression/1.0"));
    assert_eq!(row.client_ip.as_deref(),Some("192.0.2.45"));
    assert!(row.first_byte_ms.is_some()); assert!(row.streamed);
}

#[tokio::test]
async fn auto_scores_same_channel_models_separately_and_scope_changes_apply_immediately() {
    let f=fixture();f.with_key();tokengo_server::db::policy::save(&f.state.conn(),&tokengo_server::db::policy::Policy{strategy:"stable".into(),explore:false}).unwrap();let m=start_mock(Reply::Ok).await;
    let ch=f.add_channel("same upstream",&m.base,ChannelSpec{models:vec![("a".into(),None),("b".into(),Some("real-b".into()))],..Default::default()});
    let conn=f.state.conn();
    let rid=tokengo_server::db::requests::start(&conn,CHAT,"auto",None,false).unwrap();
    conn.execute("UPDATE requests SET status='ok' WHERE id=?1",[rid]).unwrap();
    for (name,outcome,duration) in [("a","channel_fault",100),("b","success",20)] {
        conn.execute("INSERT INTO attempts(request_id,ordinal,channel_id,outcome,duration_ms,model_name) VALUES(?1,0,?2,?3,?4,?5)",rusqlite::params![rid,ch.0,outcome,duration,name]).unwrap();
    }
    drop(conn);
    let (s,_,_)=post(&f,CHAT,Some(KEY),json!({"model":"auto","messages":[]})).await;assert_eq!(s,StatusCode::OK);
    assert_eq!(m.seen().last().unwrap().model,"real-b");
    let conn=f.state.conn();
    let row:(String,String)=conn.query_row("SELECT model_name,upstream_model FROM attempts ORDER BY id DESC LIMIT 1",[],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();
    assert_eq!(row,("b".into(),"real-b".into()));drop(conn);
    tokengo_server::db::channels::set_models(&f.state.conn(),ch,&[tokengo_server::db::channels::ModelMapping::new("a",None,false)]).unwrap();
    let (s,_,_)=post(&f,CHAT,Some(KEY),json!({"model":"auto","messages":[]})).await;assert_eq!(s,StatusCode::OK);
    assert_eq!(m.seen().last().unwrap().model,"a");
}
#[tokio::test]
async fn scoring_keeps_failed_candidate_identity_after_auto_fallback() {
    let f=fixture();f.with_key();let m=start_mock(Reply::Ok).await;
    let ch=f.add_channel("same",&m.base,ChannelSpec{models:vec![("a".into(),None),("b".into(),None)],..Default::default()});
    // Three attempts on a fail, then b succeeds on the same upstream.
    for _ in 0..3 {m.inner.replies.lock().unwrap().push_back(Reply::Status(500,"broken-a"));}
    let (s,_,_)=post(&f,CHAT,Some(KEY),json!({"model":"auto","messages":[]})).await;assert_eq!(s,StatusCode::OK);
    let conn=f.state.conn();let scores=tokengo_server::db::scores::all(&conn,tokengo_server::db::now_ms()).unwrap();
    assert_eq!(scores["a"].faults,3);assert_eq!(scores["b"].successes,1);
    assert!(scores["b"].value()>scores["a"].value());
    let _=ch;
}
#[tokio::test]
async fn unknown_model_refusal_has_explicit_code_and_never_calls_upstream() {
    let f=fixture();f.with_key();let m=start_mock(Reply::Ok).await;
    f.add_channel("upstream",&m.base,ChannelSpec::default());
    let (status,_,_)=post(&f,CHAT,Some(KEY),json!({"model":"absent","messages":[]})).await;
    assert_eq!(status,StatusCode::NOT_FOUND);assert_eq!(m.count(),0);
    let c=f.state.conn();let row=tokengo_server::db::requests::recent(&c,1).unwrap().remove(0);
    assert_eq!(row.error_code.as_deref(),Some("model_not_configured"));assert!(row.channel_id.is_none());
}

#[tokio::test]
async fn sequence_returns_to_primary_on_next_request_without_reset() {
 let f=fixture();f.with_key();let m=start_mock(Reply::Ok).await;
 f.add_channel("same",&m.base,ChannelSpec{models:vec![("a".into(),None),("b".into(),None)],..Default::default()});
 for _ in 0..3 {let (s,_,_)=post(&f,CHAT,Some(KEY),json!({"model":"auto","messages":[]})).await;assert_eq!(s,StatusCode::OK);assert_eq!(m.seen().last().unwrap().model,"a");}
 for _ in 0..3 {m.inner.replies.lock().unwrap().push_back(Reply::Status(500,"a failed"));}
 let (s,_,_)=post(&f,CHAT,Some(KEY),json!({"model":"auto","messages":[]})).await;assert_eq!(s,StatusCode::OK);assert_eq!(m.seen().last().unwrap().model,"b");
    assert_no_model_cooldowns(&f.state.conn());
 let (s,_,_)=post(&f,CHAT,Some(KEY),json!({"model":"auto","messages":[]})).await;assert_eq!(s,StatusCode::OK);assert_eq!(m.seen().last().unwrap().model,"a");
}
#[tokio::test]
async fn auto_returns_current_upstream_status_on_repeated_failures() {
 let f=fixture();f.with_key();let m=start_mock(Reply::Status(500,"down")).await;
 f.add_channel("same",&m.base,ChannelSpec{models:vec![("a".into(),None)],..Default::default()});
 let _=post(&f,CHAT,Some(KEY),json!({"model":"auto","messages":[]})).await;
 let count=m.count();let (s,_,_)=post(&f,CHAT,Some(KEY),json!({"model":"auto","messages":[]})).await;
 assert_eq!(s,StatusCode::INTERNAL_SERVER_ERROR);assert_eq!(m.count(),count+3);
 let c=f.state.conn();let r=tokengo_server::db::requests::recent(&c,1).unwrap().remove(0);
 assert_eq!(r.status,"failed");assert_ne!(r.error_code.as_deref(),Some("models_cooling"));
}

#[tokio::test]
async fn admin_can_save_policy_move_order_and_reset_cooldown() {
 let f=fixture();let m=start_mock(Reply::Ok).await;
 let ch=f.add_channel("upstream",&m.base,ChannelSpec{models:vec![("a".into(),None),("b".into(),None)],..Default::default()});
 let token=tokengo_server::db::sessions::create_session(&f.state.conn(),None).unwrap();
 let(s,_)=put_with_token(&f,"/api/auto-policy",&token,json!({"strategy":"fastest","explore":true})).await;assert_eq!(s,StatusCode::OK);
 let(s,_)=post_with_token(&f,"/api/model-order/move",&token,json!({"model":"b","up":true})).await;assert_eq!(s,StatusCode::OK);
 let(_,v)=get_with_token(&f,"/api/auto-policy",&token).await;assert_eq!(v["policy"]["explore"],true);assert_eq!(v["order"][0],"b");
 let(s,_)=put_with_token(&f,"/api/auto-policy",&token,json!({"strategy":"smart","explore":false})).await;assert_eq!(s,StatusCode::BAD_REQUEST);
 f.state.conn().execute("INSERT OR REPLACE INTO model_cooldowns(channel_id,model_name,upstream_model,failures) VALUES(?1,'a','a',3)",[ch.0]).unwrap();
 let(s,_)=post_with_token(&f,"/api/model-cooldown/reset",&token,json!({"model":"a","channel_id":ch.0})).await;assert_eq!(s,StatusCode::OK);
 assert_eq!(f.state.conn().query_row("SELECT COALESCE(MAX(failures),0) FROM model_cooldowns WHERE channel_id=?1 AND model_name='a'", [ch.0], |r|r.get::<_,i64>(0)).unwrap(),0);
}

#[tokio::test]
async fn idle_auto_skips_loaded_model_and_releases_request_occupancy(){
 let f=fixture();f.with_key();let m=start_mock(Reply::Ok).await;
 f.add_channel("same",&m.base,ChannelSpec{models:vec![("a".into(),None),("b".into(),None)],..Default::default()});
 tokengo_server::db::policy::save(&f.state.conn(),&tokengo_server::db::policy::Policy{strategy:"idle".into(),explore:false}).unwrap();
 let busy=f.state.model_loads.acquire("a");
 let(s,_,_)=post(&f,CHAT,Some(KEY),json!({"model":"auto","messages":[]})).await;assert_eq!(s,StatusCode::OK);assert_eq!(m.seen().last().unwrap().model,"b");
 drop(busy);
 let(s,_,_)=post(&f,CHAT,Some(KEY),json!({"model":"auto","messages":[]})).await;assert_eq!(s,StatusCode::OK);assert_eq!(m.seen().last().unwrap().model,"a");assert!(f.state.model_loads.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn reserved_auto_cannot_be_saved_as_channel_model(){
 let f=fixture();let token=tokengo_server::db::sessions::create_session(&f.state.conn(),None).unwrap();
 let(s,_)=post_with_token(&f,"/api/channels",&token,json!({"name":"old","base_url":"http://x","models":[{"model":"auto"}]})).await;
 assert_eq!(s,StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn model_switch_controls_direct_auto_and_listing_without_deleting_mapping(){
 let f=fixture();f.with_key();let m=start_mock(Reply::Ok).await;
 let ch=f.add_channel("same",&m.base,ChannelSpec{models:vec![("a".into(),None),("b".into(),None)],..Default::default()});
 let token=tokengo_server::db::sessions::create_session(&f.state.conn(),None).unwrap();
 let(s,_)=put_with_token(&f,"/api/model-enabled",&token,json!({"model":"a","enabled":false})).await;assert_eq!(s,StatusCode::OK);
 let(s,_,_)=post(&f,CHAT,Some(KEY),json!({"model":"a","messages":[]})).await;assert_eq!(s,StatusCode::FORBIDDEN);assert_eq!(m.count(),0);
 let(s,_,_)=post(&f,CHAT,Some(KEY),json!({"model":"auto","messages":[]})).await;assert_eq!(s,StatusCode::OK);assert_eq!(m.seen().last().unwrap().model,"b");
 {let c=f.state.conn();assert!(!tokengo_server::db::model_routes::servable(&c).unwrap().iter().any(|r|r.name=="a"));assert_eq!(tokengo_server::db::channels::get(&c,ch).unwrap().unwrap().models.len(),2);tokengo_server::db::model_routes::set_enabled(&c,"b",false).unwrap();assert!(!tokengo_server::db::model_routes::auto_available(&c).unwrap());}
 let(s,_)=put_with_token(&f,"/api/model-enabled",&token,json!({"model":"a","enabled":true})).await;assert_eq!(s,StatusCode::OK);
 let(s,_,_)=post(&f,CHAT,Some(KEY),json!({"model":"a","messages":[]})).await;assert_eq!(s,StatusCode::OK);
}

#[tokio::test]
async fn channel_api_accepts_custom_alias(){let f=fixture();let t=tokengo_server::db::sessions::create_session(&f.state.conn(),None).unwrap();let(s,body)=post_with_token(&f,"/api/channels",&t,json!({"name":"x","base_url":"http://x","models":[{"model":"alias","upstream":"real"}]})).await;assert_eq!(s,StatusCode::OK);assert_eq!(body["models"][0]["model"],"alias");assert_eq!(body["models"][0]["upstream"],"real");}

#[tokio::test]
async fn in_flight_request_is_running_and_records_upstream_before_completion() {
    let f=fixture(); f.with_key();
    let entered=Arc::new(tokio::sync::Notify::new());
    let release=Arc::new(tokio::sync::Notify::new());
    let m=start_mock(Reply::HeldOk(entered.clone(),release.clone())).await;
    let ch=f.add_channel("delayed", &m.base, ChannelSpec::default());
    f.serve("mock-chat", &[ch]);
    let call=post(&f,CHAT,Some(KEY),json!({"model":"auto","messages":[{"role":"user","content":"hello"}]}));
    let sample=async {
        // Cold Argon2 can take over 500ms when the parallel suite saturates CPU.
        // Arrival is a protocol event; the watchdog only guards a stuck test.
        tokio::time::timeout(std::time::Duration::from_secs(30),entered.notified()).await.expect("request must reach the controlled upstream");
        assert_eq!(m.count(),1);
        f.state.drain_writes();
        let c=f.state.conn();
        let row=tokengo_server::db::requests::recent(&c,1).unwrap().remove(0);
        assert_eq!(row.status,"running");
        assert_eq!(row.channel_id,Some(ch.0));
        assert_eq!(row.served_model,"mock-chat");
        let stats=tokengo_server::db::requests::stats_since(&c,0).unwrap();
        assert_eq!(stats.failed,0);
        assert_eq!(stats.by_model[0].model,"mock-chat");
        drop(c);
        release.notify_one();
    };
    let (result,())=tokio::join!(call,sample);
    assert_eq!(result.0,StatusCode::OK);
    f.state.drain_writes();
    let row=tokengo_server::db::requests::recent(&f.state.conn(),1).unwrap().remove(0);
    assert_eq!(row.status,"ok"); assert_eq!(row.channel_id,Some(ch.0));
}


#[tokio::test]
async fn direct_model_ignores_legacy_cooldown_and_recovery_lease() {
    let f=fixture();f.with_key();let m=start_mock(Reply::Ok).await;
    let id=f.add_channel("down",&m.base,ChannelSpec::default());f.serve("mock-chat",&[id]);
    f.state.conn().execute(
        "INSERT OR REPLACE INTO model_cooldowns(channel_id,model_name,upstream_model,failures,until_ms,lease_until)
         VALUES(?1,'mock-chat','mock-chat',5,?2,?2)",
        [id.0, tokengo_server::db::now_ms() + 300_000],
    ).unwrap();
    let (s,_,_)=post(&f,CHAT,Some(KEY),json!({"model":"mock-chat","messages":[]})).await;
    assert_eq!(s,StatusCode::OK);
    assert_eq!(m.count(),1);
}

#[tokio::test]
async fn review_documents_remaining_header_and_usage_boundaries() {
    let f=fixture(); f.with_key();
    let m=start_mock(Reply::Status(200,r#"{"choices":[{"message":{"content":"ok"},"finish_reason":"stop"}]}"#)).await;
    let id=f.add_channel("boundary",&m.base,ChannelSpec {
        headers:vec![("X-API-Key".into(),"review-synthetic-secret".into())],..Default::default()
    });f.serve("mock-chat",&[id]);
    let raw:String=f.state.conn().query_row("SELECT value FROM channel_headers WHERE channel_id=?1",[id.0],|r|r.get(0)).unwrap();
    assert!(!raw.contains("review-synthetic-secret"));
    let token=tokengo_server::db::sessions::create_session(&f.state.conn(),None).unwrap();
    let (status,list)=get_with_token(&f,"/api/channels",&token).await;
    assert_eq!(status,StatusCode::OK);
    assert_eq!(list["channels"][0]["headers"][0]["value"],"********");
    let (status,_,_)=post(&f,CHAT,Some(KEY),json!({"model":"mock-chat","messages":[]})).await;
    assert_eq!(status,StatusCode::OK);f.state.drain_writes();
    let row=&f.request_rows()[0];assert_eq!((row.2,row.3),(0,0));
    let token=tokengo_server::db::sessions::create_session(&f.state.conn(),None).unwrap();
    let (_,list)=get_with_token(&f,"/api/logs",&token).await;
    assert_eq!(list["logs"][0]["usage_source"],"unreported");
    assert_eq!(list["logs"][0]["input_tokens_known"],false);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fixed_delay_real_http_four_concurrency_levels_balance_the_ledger() {
    concurrent_http_accounting(false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn priced_real_http_960_requests_settle_financial_and_diagnostic_ledgers() {
    concurrent_http_accounting(true).await;
}

async fn concurrent_http_accounting(priced: bool) {
    let f = fixture();
    f.with_key();
    let m = start_mock(Reply::SlowOk(200)).await;
    let id = f.add_channel("load", &m.base, ChannelSpec::default());
    f.serve("mock-chat", &[id]);
    assert!(f.state.check_gateway_key(KEY));
    if priced {
        use tokengo_server::db::billing::{self, Price};
        billing::create_price(
            &f.state.conn(),
            &Price{currency:"CNY".into(),
                id: 0,
                channel_id: id.0,
                model: "mock-chat".into(),
                input_micro_per_million: 1_000_000,
                output_micro_per_million: 1_000_000,
                max_input_tokens: 1024,
                max_output_tokens: 100,
            },
            "load-test",
        )
        .unwrap();
        billing::set_budget(&f.state.conn(), "user", 1, Some(1_000_000), "load-test").unwrap();
        f.state.spawn_writer();
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn({
        let state = f.state.clone();
        async move { axum::serve(listener, app(state)).await.unwrap() }
    });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let mut total = 0;
    for concurrency in [16, 32, 64, 128] {
        let gate = Arc::new(tokio::sync::Semaphore::new(concurrency));
        let started = std::time::Instant::now();
        let jobs = (0..concurrency * 4).map(|_| {
            let client = client.clone();
            let gate = gate.clone();
            async move {
                let _permit = gate.acquire_owned().await.unwrap();
                let t = std::time::Instant::now();
                let r = client
                    .post(format!("http://{addr}/v1/chat/completions"))
                    .bearer_auth(KEY)
                    .json(&if priced {
                        json!({"model":"mock-chat","messages":[],"max_tokens":8})
                    } else {
                        json!({"model":"mock-chat","messages":[]})
                    })
                    .send()
                    .await
                    .unwrap();
                let status = r.status();
                let v: Value = r.json().await.unwrap();
                assert_eq!(status, StatusCode::OK, "unexpected response: {v}");
                assert!(v["choices"].is_array());
                t.elapsed().as_millis()
            }
        });
        let mut timings = futures_util::future::join_all(jobs).await;
        timings.sort_unstable();
        println!(
            "concurrency={concurrency} requests={} errors=0 p50={}ms p95={}ms elapsed={}ms",
            timings.len(),
            timings[timings.len() / 2],
            timings[timings.len() * 95 / 100],
            started.elapsed().as_millis()
        );
        total += concurrency * 4;
    }
    {
        let conn = f.state.conn();
        let (ok, running): (i64, i64) = conn
            .query_row(
                "SELECT sum(status='ok'),sum(status='running') FROM requests",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        println!(
            "HTTP complete: ok={ok} running={running} deferred={}",
            f.state.pending_writes()
        );
    }
    // Diagnostic writes and durable financial settlement are independent
    // queues. HTTP completion (or an empty diagnostic queue) does not mean the
    // outbox retry worker has settled every reservation yet. Observe both
    // completion conditions before asserting exact ledger and budget totals.
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            f.state.drain_writes();
            let unsettled: i64 = f.state.conn().query_row(
                "SELECT count(*) FROM billing_ledger WHERE settled_ms IS NULL",
                [], |r| r.get(0),
            ).unwrap();
            if f.state.pending_writes() == 0 && unsettled == 0 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("diagnostic writes and financial settlements must finish after HTTP load");
    let conn = f.state.conn();
    let (requests, ok, running): (i64, i64, i64) = conn
        .query_row(
            "SELECT count(*),sum(status='ok'),sum(status='running') FROM requests",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    let attempts: i64 = conn
        .query_row("SELECT count(*) FROM attempts", [], |r| r.get(0))
        .unwrap();
    assert_eq!(
        (requests, ok, running, attempts),
        (total as i64, total as i64, 0, total as i64)
    );
    println!("ledger requests={requests} ok={ok} running={running} attempts={attempts}");
    let (ledger,settled,held,debit):(i64,i64,i64,i64)=conn.query_row("SELECT count(*),COALESCE(sum(status='success'),0),COALESCE(sum(status='reserved'),0),COALESCE(sum(debit_micro),0) FROM billing_ledger",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).unwrap();
    if priced {
        assert_eq!(
            (ledger, settled, held, debit),
            (total as i64, total as i64, 0, total as i64 * 4)
        );
        let budget = tokengo_server::db::billing::budgets(&conn, Some("user"), Some(1))
            .unwrap()
            .remove(0);
        assert_eq!((budget.spent_micro, budget.reserved_micro), (debit, 0));
    } else {
        let unpriced: i64 = conn.query_row("SELECT count(*) FROM billing_ledger WHERE status='unpriced' AND price_id IS NULL AND debit_micro IS NULL AND settled_ms IS NOT NULL", [], |r|r.get(0)).unwrap();
        assert_eq!((ledger,unpriced,held),(total as i64,total as i64,0),"unknown monetary costs must remain unknown, with no pending reservation");
    }
    let outbox = f.dir.join("t.db.billing-outbox");
    let pending_intents = match std::fs::read_dir(outbox) {
        Ok(entries) => entries.map(|entry| entry.expect("outbox entry must be readable"))
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json" || ext == "tmp"))
            .count(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => 0,
        Err(error) => panic!("outbox must be readable: {error}"),
    };
    assert_eq!(pending_intents, 0);
    assert_eq!(
        conn.query_row("PRAGMA synchronous", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        2,
        "financial durability must remain FULL"
    );
    println!("financial ledger={ledger} settled={settled} held={held} debit={debit} pending_intents={pending_intents}");
    server.abort();
}

#[tokio::test]
async fn sessions_respect_explicit_id_and_gateway_key_namespace() {
    let f=fixture(); f.with_key();
    let m=start_mock(Reply::Ok).await;
    let id=f.add_channel("session",&m.base,ChannelSpec {
        headers:vec![("x-session".into(),"{{session_id}}".into())],..Default::default()
    }); f.serve("mock-chat",&[id]);
    let other=tokengo_server::db::gateway_keys::generate();
    tokengo_server::db::gateway_keys::create(&f.state.conn(),&f.state.secrets,"other",&other,false).unwrap();
    for (key,sid) in [(KEY,"a"),(KEY,"b"),(other.as_str(),"a"),(KEY,"a")] {
        let (s,_,_)=post(&f,CHAT,Some(key),json!({"model":"mock-chat","session_id":sid,"messages":[{"role":"user","content":"hello"}]})).await;
        assert_eq!(s,StatusCode::OK);
    }
    let ids:Vec<_>=m.seen().iter().map(|s|s.custom.iter().find(|(n,_)|n=="x-session").unwrap().1.clone()).collect();
    assert_ne!(ids[0],ids[1]); assert_ne!(ids[0],ids[2]); assert_eq!(ids[0],ids[3]);
}

#[tokio::test]
async fn retry_budget_caps_attempt_headers_but_not_active_streams() {
    let f=fixture(); f.with_key();
    { let mut r=f.state.routing(); r.cfg.attempt_timeout_ms=1000; r.cfg.request_budget_ms=120; }
    let m=start_mock(Reply::SlowOk(600)).await;
    let id=f.add_channel("slow",&m.base,ChannelSpec::default()); f.serve("mock-chat",&[id]);
    assert!(f.state.check_gateway_key(KEY));
    let start=std::time::Instant::now();
    let (status,_,_)=post(&f,CHAT,Some(KEY),json!({"model":"mock-chat","messages":[]})).await;
    assert_ne!(status,StatusCode::OK);
    assert!(start.elapsed().as_millis()<400,"elapsed {:?}",start.elapsed());
    f.state.drain_writes(); assert_ne!(f.request_rows()[0].0,"running");
}

#[tokio::test]
async fn invalid_success_bodies_fail_over_before_committing() {
    for (path, body) in [(CHAT, json!({"model":"mock-chat","messages":[]})),
        ("/v1/embeddings", json!({"model":"mock-chat","input":"x"})),
        ("/v1/rerank", json!({"model":"mock-chat","query":"x","documents":["x"]}))] {
        for invalid in ["not json", "null", "{}"] {
            let f=fixture(); f.with_key();
            let bad=start_mock(Reply::Status(200, invalid)).await;
            let id=f.add_channel("bad",&bad.base,ChannelSpec::default());
            f.serve("mock-chat",&[id]);
            let (status,_,_)=post(&f,path,Some(KEY),body.clone()).await;
            assert_eq!(status,StatusCode::BAD_GATEWAY,"{path}: {invalid}");
            f.state.drain_writes();
            assert_eq!(f.request_rows()[0].0,"failed");
            assert!(f.attempts().iter().all(|a|a.1!="success"));
        }
    }
}

#[tokio::test]
async fn nonstream_body_timeout_is_not_an_empty_success() {
    let f=fixture();f.with_key();f.state.routing().cfg.nonstream_timeout_ms=80;
    let bad=start_mock(Reply::TimedSse(vec![(0,"{"),(350,"}")])).await;
    let good=start_mock(Reply::Ok).await;
    let a=f.add_channel("bad",&bad.base,ChannelSpec::default());
    let b=f.add_channel("good",&good.base,ChannelSpec::default());
    f.serve("mock-chat",&[a,b]);
    let (status,body,_)=post(&f,CHAT,Some(KEY),json!({"model":"mock-chat","messages":[]})).await;
    assert_eq!(status,StatusCode::OK);
    assert!(!body.is_empty()); assert_eq!(good.count(),1);
    f.state.drain_writes(); assert_eq!(f.request_rows()[0].0,"ok");
    assert!(f.attempts().iter().any(|a|a.1=="empty_reply"));
}

#[tokio::test]
async fn probes_reject_invalid_success_bodies() {
    for invalid in ["not json", "null", "{}", "{\"choices\":[]}"] {
        let f=fixture();
        let bad=start_mock(Reply::Status(200,invalid)).await;
        let id=f.add_channel("bad",&bad.base,ChannelSpec::default());
        f.serve("mock-chat",&[id]);
        let token=tokengo_server::db::sessions::create_session(&f.state.conn(),None).unwrap();
        let (_,value)=get_via_post(&f,&format!("/api/channels/{}/probe",id.0),&token).await;
        assert_eq!(value["ok"],false,"{invalid}: {value}");
        assert!(f.request_rows().is_empty());
    }
}

fn stream_deadline(f: &Fixture, ms: u64) {
    f.state.routing().cfg.attempt_timeout_ms = ms;
}

const STREAM_TEXT: &str = "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"text\"}}]}\n\n";

#[tokio::test]
async fn active_stream_outlives_attempt_deadline_and_accepts_final_line_without_newline() {
    let f=fixture();f.with_key();stream_deadline(&f, 300);
    let m=start_mock(Reply::TimedSse(vec![(0,STREAM_TEXT),(180,STREAM_TEXT),(180,STREAM_TEXT),(180,"data: [DONE]")])).await;
    let id=f.add_channel("active",&m.base,ChannelSpec::default());f.serve("mock-chat",&[id]);
    let start=std::time::Instant::now();
    let (status,body,_)=post(&f,CHAT,Some(KEY),json!({"model":"mock-chat","stream":true,"messages":[]})).await;
    assert_eq!(status,StatusCode::OK);assert!(start.elapsed().as_millis()>300);
    assert!(body.ends_with(b"data: [DONE]"));assert_eq!(m.count(),1);
    assert_eq!(f.request_rows()[0].0,"ok");
    assert_no_model_cooldowns(&f.state.conn());
}

#[tokio::test]
async fn idle_stream_times_out_once_and_reports_idle_not_missing_marker() {
    let f=fixture();f.with_key();stream_deadline(&f,150);
    let m=start_mock(Reply::TimedSse(vec![(0,STREAM_TEXT),(600,"data: [DONE]\n\n")])).await;
    let id=f.add_channel("idle",&m.base,ChannelSpec::default());f.serve("mock-chat",&[id]);
    let req=axum::http::Request::builder().method("POST").uri(CHAT)
        .header("authorization",format!("Bearer {KEY}"))
        .body(axum::body::Body::from(json!({"model":"mock-chat","stream":true,"messages":[]}).to_string())).unwrap();
    let response=app(f.state.clone()).oneshot(req).await.unwrap();
    assert!(axum::body::to_bytes(response.into_body(),1<<20).await.is_err());
    let rows=f.request_rows();assert_eq!(rows[0].0,"failed");
    let note=rows[0].5.as_deref().unwrap();assert!(note.contains("空闲超时"),"{note}");assert!(!note.contains("缺少结束标记"));
    assert_eq!(m.count(),1);assert_eq!(f.attempts().len(),1);
    assert_no_model_cooldowns(&f.state.conn());
}

#[tokio::test]
async fn dropping_stream_body_is_canceled_without_cooldown_failure() {
    let f=fixture();f.with_key();stream_deadline(&f,150);
    let m=start_mock(Reply::TimedSse(vec![(0,STREAM_TEXT),(600,"data: [DONE]\n\n")])).await;
    let id=f.add_channel("cancel",&m.base,ChannelSpec::default());f.serve("mock-chat",&[id]);
    let req=axum::http::Request::builder().method("POST").uri(CHAT).header("authorization",format!("Bearer {KEY}"))
        .body(axum::body::Body::from(json!({"model":"mock-chat","stream":true,"messages":[]}).to_string())).unwrap();
    let response=app(f.state.clone()).oneshot(req).await.unwrap();
    let mut body=response.into_body().into_data_stream();
    use futures_util::StreamExt;
    assert!(body.next().await.unwrap().is_ok());drop(body);
    assert_eq!(f.request_rows()[0].0,"canceled");
    assert_no_model_cooldowns(&f.state.conn());
}


#[tokio::test]
async fn streaming_headers_still_have_a_deadline() {
    let f=fixture();f.with_key();stream_deadline(&f,100);
    let m=start_mock(Reply::Slow(500)).await;
    let id=f.add_channel("headers",&m.base,ChannelSpec::default());f.serve("mock-chat",&[id]);
    let (_,_,_)=post(&f,CHAT,Some(KEY),json!({"model":"mock-chat","stream":true,"messages":[]})).await;
    let rows=f.request_rows();assert_eq!(rows[0].0,"failed");
    assert!(rows[0].5.as_deref().unwrap().contains("等待上游响应超时"));assert_eq!(m.count(),1);
}

#[tokio::test]
async fn stream_keeps_receiving_after_thirty_seconds() {
    let f=fixture();f.with_key();stream_deadline(&f,30_000);
    let m=start_mock(Reply::TimedSse(vec![(0,STREAM_TEXT),(11_000,STREAM_TEXT),(11_000,STREAM_TEXT),(10_000,"data: [DONE]\n\n")])).await;
    let id=f.add_channel("long",&m.base,ChannelSpec::default());f.serve("mock-chat",&[id]);
    let (s,body,_)=post(&f,CHAT,Some(KEY),json!({"model":"mock-chat","stream":true,"messages":[]})).await;
    assert_eq!(s,StatusCode::OK);assert!(body.ends_with(b"data: [DONE]\n\n"));
    assert_eq!(f.request_rows()[0].0,"ok");assert_eq!(m.count(),1);
}


#[tokio::test]
async fn broken_stream_reports_transport_failure_once() {
    let f=fixture();f.with_key();let m=start_mock(Reply::BrokenSse).await;
    let id=f.add_channel("broken",&m.base,ChannelSpec::default());f.serve("mock-chat",&[id]);
    let req=axum::http::Request::builder().method("POST").uri(CHAT).header("authorization",format!("Bearer {KEY}"))
        .body(axum::body::Body::from(json!({"model":"mock-chat","stream":true,"messages":[]}).to_string())).unwrap();
    let response=app(f.state.clone()).oneshot(req).await.unwrap();
    assert!(axum::body::to_bytes(response.into_body(),1<<20).await.is_err());
    let rows=f.request_rows();assert_eq!(rows[0].0,"failed");
    assert!(rows[0].5.as_deref().unwrap().contains("连接异常中断"));
    assert_eq!(m.count(),1);assert_eq!(f.attempts().len(),1);
    assert_no_model_cooldowns(&f.state.conn());
}

#[tokio::test]
async fn usage_zero_missing_partial_and_api_coverage() {
    for (path, body, reply, input, output) in [
        (CHAT,json!({"model":"mock-chat","messages":[]}),r#"{"choices":[{"message":{"content":"ok"}}],"usage":{"prompt_tokens":0,"completion_tokens":0}}"#,Some(0),Some(0)),
        (CHAT,json!({"model":"mock-chat","messages":[]}),r#"{"choices":[{"message":{"content":"ok"}}]}"#,None,None),
        ("/v1/embeddings",json!({"model":"mock-chat","input":"x"}),r#"{"data":[{"embedding":[1,2]}],"usage":{"prompt_tokens":8}}"#,Some(8),None),
        ("/v1/rerank",json!({"model":"mock-chat","query":"x","documents":["x"]}),r#"{"results":[{"index":0,"relevance_score":1}],"usage":{"input_tokens":3,"output_tokens":0}}"#,Some(3),Some(0)),
        (CHAT,json!({"model":"mock-chat","messages":[]}),r#"{"choices":[{"message":{"content":"ok"}}],"usage":{"prompt_tokens":-1,"completion_tokens":"2"}}"#,None,None),
    ] {
        let f=fixture();f.with_key();
        let m=start_mock(Reply::Status(200,reply)).await;
        let id=f.add_channel("usage",&m.base,ChannelSpec::default());f.serve("mock-chat",&[id]);
        let (status,_,_)=post(&f,path,Some(KEY),body).await;assert_eq!(status,StatusCode::OK);
        f.state.drain_writes();
        let token=tokengo_server::db::sessions::create_session(&f.state.conn(),None).unwrap();
        let (_,list)=get_with_token(&f,"/api/logs",&token).await;
        let r=&list["logs"][0];
        assert_eq!(r["input_tokens"],input.unwrap_or(0));assert_eq!(r["output_tokens"],output.unwrap_or(0));
        assert_eq!(r["input_tokens_known"],input.is_some());assert_eq!(r["output_tokens_known"],output.is_some());
        let (_,detail)=get_with_token(&f,&format!("/api/requests/{}",r["id"]),&token).await;
        assert_eq!(detail["request"],*r);
        let (_,stats)=get_with_token(&f,"/api/stats",&token).await;
        let unknown=i64::from(input.is_none()||output.is_none());
        assert_eq!(stats["stats"]["usage"]["unknown_requests"],unknown);
        for key in ["by_model","by_client","by_channel"] {assert_eq!(stats["stats"][key][0]["usage"]["unknown_requests"],unknown);}
        let kind=stats["stats"]["by_kind"].as_array().unwrap().iter().find(|k|k["requests"]==1).unwrap();
        assert_eq!(kind["usage"]["unknown_requests"],unknown);
    }
}

const USAGE_PARTIAL: &str="data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"x\"}}],\"usage\":{\"prompt_tokens\":0}}\n\n";
#[tokio::test]
async fn usage_stream_chunks_preserve_partial_on_cancel_and_failure() {
    for mode in [0,1,2] {
        let f=fixture();f.with_key();stream_deadline(&f,100);
        let chunks=if mode==0 { vec![(0,USAGE_PARTIAL),(0,"data: {\"usage\":{\"completion_tokens\":0}}\n\n"),(0,"data: [DONE]\n\n")] }else{vec![(0,USAGE_PARTIAL),(400,"data: [DONE]\n\n")]};
        let m=start_mock(Reply::TimedSse(chunks)).await;
        let id=f.add_channel("usage-stream",&m.base,ChannelSpec::default());f.serve("mock-chat",&[id]);
        let req=axum::http::Request::builder().method("POST").uri(CHAT).header("authorization",format!("Bearer {KEY}"))
            .body(axum::body::Body::from(json!({"model":"mock-chat","stream":true,"messages":[]}).to_string())).unwrap();
        let response=app(f.state.clone()).oneshot(req).await.unwrap();
        if mode==1 {use futures_util::StreamExt;let mut body=response.into_body().into_data_stream();assert!(body.next().await.unwrap().is_ok());drop(body);}
        else {let body=axum::body::to_bytes(response.into_body(),1<<20).await;assert_eq!(body.is_ok(),mode==0);}
        f.state.drain_writes();
        let rows=tokengo_server::db::requests::recent(&f.state.conn(),1).unwrap();let r=&rows[0];
        assert_eq!(r.status,["ok","canceled","failed"][mode]);assert!(r.input_tokens_known);assert_eq!(r.input_tokens,0);
        assert_eq!(r.output_tokens_known,mode==0);assert_eq!(r.usage_source,"upstream");assert!(r.streamed);
        let stats=tokengo_server::db::requests::stats_since(&f.state.conn(),0).unwrap();
        assert_eq!(stats.usage.unknown_requests,i64::from(mode!=0));
        assert_eq!(m.count(),1);
    }
}

// Account faults use real HTTP responses, not a mocked classifier.
#[tokio::test]
async fn explicit_account_fault_switches_once_and_pauses_all_models() {
 for (status,code) in [(400,"insufficient_balance"),(402,"insufficient_balance"),(401,"invalid_api_key"),(429,"account_quota_exhausted")] {
    let f=fixture();f.with_key();
    let text=match code {"invalid_api_key"=>r#"{"error":{"code":"invalid_api_key"}}"#,"account_quota_exhausted"=>r#"{"error":{"code":"account_quota_exhausted"}}"#,_=>r#"{"error":{"code":"insufficient_balance"}}"#};
    let bad=start_mock(Reply::Status(status,text)).await;let good=start_mock(Reply::Ok).await;
    let a=f.add_channel("bad",&bad.base,ChannelSpec::default());let b=f.add_channel("good",&good.base,ChannelSpec::default());
    f.serve("mock-chat",&[a,b]);
    for id in [a,b]{tokengo_server::db::channels::set_models(&f.state.conn(),id,&["mock-chat","other-chat"].map(|n|tokengo_server::db::channels::ModelMapping::new(n,None,false))).unwrap();}
    let (s,_,_)=post(&f,CHAT,Some(KEY),json!({"model":"mock-chat","messages":[]})).await;
    assert_eq!(s,StatusCode::OK);assert_eq!(bad.count(),1);
    let (s,_,_)=post(&f,CHAT,Some(KEY),json!({"model":"other-chat","messages":[]})).await;
    assert_eq!(s,StatusCode::OK);assert_eq!(bad.count(),1);
    let c=f.state.conn();assert_eq!(tokengo_server::db::faults::rows(&c).unwrap().len(),1);
    assert_eq!(tokengo_server::db::channels::get(&c,a).unwrap().unwrap().enabled,true);
    assert_no_model_cooldowns(&c);
 }
}
#[tokio::test]
async fn model_permission_fault_does_not_pause_other_models() {
 let f=fixture();f.with_key();let bad=start_mock(Reply::Status(403,r#"{"error":{"code":"model_access_denied"}}"#)).await;let good=start_mock(Reply::Ok).await;
 let a=f.add_channel("a",&bad.base,ChannelSpec::default());let b=f.add_channel("b",&good.base,ChannelSpec::default());f.serve("mock-chat",&[a,b]);
 for id in [a,b]{tokengo_server::db::channels::set_models(&f.state.conn(),id,&["mock-chat","other"].map(|n|tokengo_server::db::channels::ModelMapping::new(n,None,false))).unwrap();}
 assert_eq!(post(&f,CHAT,Some(KEY),json!({"model":"mock-chat","messages":[]})).await.0,StatusCode::OK);
 assert_eq!(post(&f,CHAT,Some(KEY),json!({"model":"other","messages":[]})).await.0,StatusCode::OK);
 assert_eq!(bad.count(),2);
}
#[tokio::test]
async fn ambiguous_payment_error_is_not_an_account_fault() {
 let f=fixture();f.with_key();let bad=start_mock(Reply::Status(402,r#"{"error":{"message":"余额不足 maybe"}}"#)).await;let good=start_mock(Reply::Ok).await;
 let a=f.add_channel("a",&bad.base,ChannelSpec::default());let b=f.add_channel("b",&good.base,ChannelSpec::default());f.serve("mock-chat",&[a,b]);
 assert_eq!(post(&f,CHAT,Some(KEY),json!({"model":"mock-chat","messages":[]})).await.0.as_u16(),402);
 assert_eq!(good.count(),0);assert!(tokengo_server::db::faults::rows(&f.state.conn()).unwrap().is_empty());
}
#[tokio::test]
async fn account_trial_is_single_and_only_success_clears_pause() {
 let f=fixture();f.with_key();let bad=start_mock(Reply::Status(401,r#"{"error":{"code":"invalid_api_key"}}"#)).await;let good=start_mock(Reply::Ok).await;
 let a=f.add_channel("a",&bad.base,ChannelSpec::default());f.serve("mock-chat",&[a]);
 let _=post(&f,CHAT,Some(KEY),json!({"model":"mock-chat","messages":[]})).await;
 assert_eq!(bad.count(),1);
 let (status,body,_)=post(&f,CHAT,Some(KEY),json!({"model":"mock-chat","messages":[]})).await;
 assert_eq!(status,StatusCode::SERVICE_UNAVAILABLE);
 assert_eq!(serde_json::from_slice::<Value>(&body).unwrap()["error"]["type"],"source_unavailable");
 assert_eq!(bad.count(),1);
 tokengo_server::db::faults::retry(&f.state.conn(),a.0,"").unwrap();
 let _=post(&f,CHAT,Some(KEY),json!({"model":"mock-chat","messages":[]})).await;
 assert_eq!(bad.count(),2);assert!(!tokengo_server::db::faults::rows(&f.state.conn()).unwrap()[0].ready);
 f.fix_channel(a,&good.base);
 assert_eq!(post(&f,CHAT,Some(KEY),json!({"model":"mock-chat","messages":[]})).await.0,StatusCode::OK);
 assert!(tokengo_server::db::faults::rows(&f.state.conn()).unwrap().is_empty());
}

#[tokio::test]
async fn nonstream_completion_has_its_own_deadline() {
    let f=fixture();f.with_key();stream_deadline(&f,50);
    f.state.routing().cfg.nonstream_timeout_ms=800;
    let m=start_mock(Reply::SlowOk(220)).await;
    let a=f.add_channel("long-json",&m.base,ChannelSpec::default());f.serve("mock-chat",&[a]);
    let (status,_,_)=post(&f,CHAT,Some(KEY),json!({"model":"mock-chat","messages":[]})).await;
    assert_eq!(status,StatusCode::OK);assert_eq!(m.count(),1);
    assert_eq!(f.request_rows()[0].0,"ok");
}

#[tokio::test]
async fn nonstream_long_timeout_switches_without_same_candidate_retry() {
    let f=fixture();f.with_key();stream_deadline(&f,20);
    f.state.routing().cfg.nonstream_timeout_ms=150;
    let bad=start_mock(Reply::SlowOk(600)).await;let good=start_mock(Reply::Ok).await;
    let a=f.add_channel("slow",&bad.base,ChannelSpec::default());
    let b=f.add_channel("good",&good.base,ChannelSpec::default());f.serve("mock-chat",&[a,b]);
    let (status,_,_)=post(&f,CHAT,Some(KEY),json!({"model":"mock-chat","messages":[]})).await;
    assert_eq!(status,StatusCode::OK);assert_eq!(bad.count(),1);assert_eq!(good.count(),1);
    assert!(f.state.conn().query_row("select count(*) from attempts where error like '%非流式完成超时%'",[],|r|r.get::<_,i64>(0)).unwrap()>0);
    assert_no_model_cooldowns(&f.state.conn());
}

#[test]
fn nonstream_request_budget_is_shared_across_candidates() {
    // A dedicated runtime isolates these deadlines from unrelated Argon2 tests.
    // Arrival handshakes prove both candidates were reached; the first response
    // is a controlled failure, rather than a timer that can wake after all budget.
    std::thread::spawn(|| {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(async {
            let f = fixture(); f.with_key();
            assert!(f.state.authenticate_gateway_key(KEY.to_owned()).await);
            { let mut r=f.state.routing(); r.cfg.retry_times=0; r.cfg.nonstream_timeout_ms=4000; r.cfg.request_budget_ms=3000; }
            let a_entered=Arc::new(tokio::sync::Notify::new());
            let a_release=Arc::new(tokio::sync::Notify::new());
            let b_entered=Arc::new(tokio::sync::Notify::new());
            let b_release=Arc::new(tokio::sync::Notify::new());
            let a_mock=start_mock(Reply::HeldStatus(a_entered.clone(),a_release.clone(),500)).await;
            let b_mock=start_mock(Reply::HeldOk(b_entered.clone(),b_release.clone())).await;
            let a=f.add_channel("controlled-a",&a_mock.base,ChannelSpec::default());
            let b=f.add_channel("pending-b",&b_mock.base,ChannelSpec::default());
            f.serve("mock-chat",&[a,b]);
            let stages=async {
                a_entered.notified().await;
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                a_release.notify_one();
                b_entered.notified().await;
            };
            let request=post(&f,CHAT,Some(KEY),json!({"model":"mock-chat","messages":[]}));
            let ((status,_,_),())=tokio::time::timeout(std::time::Duration::from_secs(30),async {tokio::join!(request,stages)}).await.expect("both candidate handshakes and the shared deadline must complete");
            b_release.notify_one();
            assert!(!status.is_success());
            let spent:i64=f.state.conn().query_row("SELECT SUM(duration_ms) FROM attempts",[],|row|row.get(0)).unwrap();
            assert!(spent<3600,"upstream attempts used {spent}ms; independent 4s timeouts would consume about 5s");
            assert_eq!(a_mock.count(),1); assert_eq!(b_mock.count(),1);
            assert_eq!(f.attempts().len(),2);
        });
    }).join().expect("shared-budget test thread panicked");
}

#[tokio::test]
async fn cancel_nonstream_releases_without_failure() {
    let f=fixture();f.with_key();
    let entered=Arc::new(tokio::sync::Notify::new());
    let release=Arc::new(tokio::sync::Notify::new());
    let m=start_mock(Reply::HeldOk(entered.clone(),release.clone())).await;
    let a=f.add_channel("cancel-json",&m.base,ChannelSpec::default());f.serve("mock-chat",&[a]);
    let state=f.state.clone();
    let task=tokio::spawn(async move {
        let req=axum::http::Request::builder().method("POST").uri(CHAT).header("authorization",format!("Bearer {KEY}"))
            .body(axum::body::Body::from(json!({"model":"mock-chat","messages":[]}).to_string())).unwrap();
        app(state).oneshot(req).await
    });
    tokio::time::timeout(std::time::Duration::from_secs(30),entered.notified()).await
        .expect("the upstream must receive the request before cancellation");
    assert_eq!(m.count(),1);task.abort();let _=task.await;
    release.notify_one();
    assert_eq!(f.request_rows()[0].0,"canceled");
    assert_no_model_cooldowns(&f.state.conn());
}

#[tokio::test]
async fn nonstream_json_can_complete_after_thirty_seconds() {
    let f=fixture();f.with_key();let m=start_mock(Reply::SlowOk(32000)).await;
    let a=f.add_channel("long-real-json",&m.base,ChannelSpec::default());f.serve("mock-chat",&[a]);
    let (status,body,_)=post(&f,CHAT,Some(KEY),json!({"model":"mock-chat","messages":[]})).await;
    assert_eq!(status,StatusCode::OK);assert!(!body.is_empty());assert_eq!(m.count(),1);
    assert_eq!(f.request_rows()[0].0,"ok");
    assert!(f.state.conn().query_row("select duration_ms from attempts limit 1",[],|r|r.get::<_,i64>(0)).unwrap()>=32000);
}

#[path = "support/pool_virtual_cases.rs"]
mod pool_virtual_cases;

#[path = "support/rerank_usage_cases.rs"]
mod rerank_usage_cases;

#[tokio::test]
async fn rerank_document_backfill_precedes_runtime_validation() {
    for response in [
        r#"{"results":[{"index":1,"relevance_score":0.9,"document":null},{"index":0,"relevance_score":0.2,"document":null}]}"#,
        r#"{"results":[{"index":1,"relevance_score":0.9},{"index":0,"relevance_score":0.2}]}"#,
        r#"{"results":[{"index":1,"relevance_score":0.9,"document":{}},{"index":0,"relevance_score":0.2,"document":{}}]}"#,
    ] {
        for object_documents in [false, true] {
            let f = fixture();
            f.with_key();
            f.state.routing().cfg.retry_times = 0;
            let upstream = start_mock(Reply::Status(200, response)).await;
            let id = f.add_channel("rerank-backfill", &upstream.base, ChannelSpec::default());
            f.serve("mock-chat", &[id]);
            let documents = if object_documents {
                json!([{"text":"原文第一篇 alpha","source":"first"},{"text":"原文第二篇 beta","source":"second"}])
            } else {
                json!(["原文第一篇 alpha", "原文第二篇 beta"])
            };
            let request = json!({"model":"mock-chat","query":"原文","documents":documents,"top_n":2,"return_documents":true});
            let (status, bytes, _) = post(&f, "/v1/rerank", Some(KEY), request.clone()).await;
            assert_eq!(status, StatusCode::OK, "object_documents={object_documents}, response={response}: {}", String::from_utf8_lossy(&bytes));
            let delivered: Value = serde_json::from_slice(&bytes).unwrap();
            let results = delivered["results"].as_array().unwrap();
            assert_eq!(results.len(), 2);
            for (row, index, text, score) in [
                (&results[0], 1, "原文第二篇 beta", 0.9),
                (&results[1], 0, "原文第一篇 alpha", 0.2),
            ] {
                assert_eq!(row["index"], index);
                assert_eq!(row["document"]["text"], text, "backfill must use the original indexed text, including object input");
                assert_eq!(row["relevance_score"], score, "existing relevance scores must survive document backfill and runtime validation");
                assert!(row["document"]["text"].is_string(), "object input must not be nested beneath document.text");
            }
            assert_eq!(upstream.count(), 1);
            assert_eq!(upstream.seen()[0].path, "/v1/rerank");
            assert_eq!(upstream.seen()[0].body["documents"], request["documents"], "request documents must reach the provider unchanged");
        }
    }
}


#[tokio::test]
async fn native_chat_eof_requires_a_terminal_event_or_all_finished_choices() {
    const STOP: &str = "data: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n";
    for finished in [false, true] {
        let f = fixture();
        f.with_key();
        let mut chunks = vec![(0, STREAM_TEXT)];
        if finished { chunks.push((0, STOP)); }
        let first = start_mock(Reply::TimedSse(chunks)).await;
        let backup = start_mock(Reply::Sse).await;
        let a = f.add_channel("native", &first.base, ChannelSpec::default());
        let b = f.add_channel("unused", &backup.base, ChannelSpec::default());
        f.serve("mock-chat", &[a, b]);
        let (body, error) = native_chat_stream(&f, "mock-chat").await;
        assert_eq!(error.is_none(), finished);
        assert_eq!(body, if finished { format!("{STREAM_TEXT}{STOP}") } else { STREAM_TEXT.to_owned() });
        assert_eq!(first.count(), 1);
        assert_eq!(backup.count(), 0);
        assert_eq!(f.request_rows()[0].0, if finished { "ok" } else { "failed" });
    }
}

#[tokio::test]
async fn direct_vector_invalid_batch_rows_are_rejected_before_committing() {
    let embed = json!({"model":"mock-chat","input":["one","two"]});
    let rank = json!({"model":"mock-chat","query":"test","documents":["one","two","three"],"top_n":2});
    for (path, request, body) in [
        ("/v1/embeddings", &embed, r#"{"data":[{"index":0,"embedding":[1]}]}"#),
        ("/v1/embeddings", &embed, r#"{"data":[{"index":0,"embedding":[1]},{"index":0,"embedding":[2]}]}"#),
        ("/v1/rerank", &rank, r#"{"results":[{"index":99,"relevance_score":1},{"index":0,"relevance_score":0.1}]}"#),
        ("/v1/rerank", &rank, r#"{"results":[{"index":0,"relevance_score":1},{"index":0,"relevance_score":0.1}]}"#),
        ("/v1/rerank", &rank, r#"{"results":[{"index":0,"relevance_score":1}]}"#),
    ] {
        let f = fixture();
        f.with_key();
        f.state.routing().cfg.retry_times = 0;
        let m = start_mock(Reply::Status(200, body)).await;
        let source = f.add_channel("malformed", &m.base, ChannelSpec::default());
        f.serve("mock-chat", &[source]);
        let (status, reply, _) = post(&f, path, Some(KEY), request.clone()).await;
        assert_eq!(status, StatusCode::BAD_GATEWAY, "{body} {reply:?}");
        assert_eq!(m.count(), 1);
        f.flush_diagnostic_writes().await;
        assert_eq!(f.request_rows()[0].0, "failed");
    }
}
