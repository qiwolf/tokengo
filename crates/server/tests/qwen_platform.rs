//! New sources must select the official Qwen contract without saved overrides.
//! Exercise the same create/list management API used by the channel editor.
use axum::{body::Body, http::{Request, StatusCode}};
use serde_json::{json, Value};
use tokengo_server::{app, db, AppState, Config, SharedState};
use tower::ServiceExt;

struct Fixture {
    dir: std::path::PathBuf,
    state: SharedState,
    token: String,
}
impl Drop for Fixture {
    fn drop(&mut self) { std::fs::remove_dir_all(&self.dir).ok(); }
}
impl Fixture {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("qwen-platform-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let state = AppState::init(Config {
            db_path: dir.join("test.db"),
            master_key_path: dir.join("master.key").to_string_lossy().into_owned(),
            ..Config::default()
        }).unwrap();
        db::sessions::set_panel_password(&state.conn(), "qwen-contract-test-password").unwrap();
        let token = db::sessions::create_session(&state.conn(), None).unwrap();
        Self { dir, state, token }
    }
    async fn call(&self, method: &str, path: &str, body: Option<Value>) -> Value {
        let mut builder = Request::builder().method(method).uri(path)
            .header("authorization", format!("Bearer {}", self.token));
        let body = match body {
            Some(value) => {
                builder = builder.header("content-type", "application/json");
                Body::from(value.to_string())
            }
            None => Body::empty(),
        };
        let response = app(self.state.clone()).oneshot(builder.body(body).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), 1 << 20).await.unwrap();
        let value: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(status, StatusCode::OK, "{method} {path}: {value}");
        value
    }
    async fn create(&self, url: &str, models: Value, protocols: Option<Value>) -> i64 {
        let mut body = json!({"name":format!("qwen-source-{}",uuid::Uuid::new_v4()),
            "base_url":url,"models":models});
        if let Some(protocols) = protocols { body["protocols"] = protocols; }
        self.call("POST", "/api/channels", Some(body)).await["id"].as_i64().unwrap()
    }
    async fn channel(&self, id: i64) -> Value {
        self.call("GET", "/api/channels", None).await["channels"].as_array().unwrap()
            .iter().find(|row| row["id"] == id).unwrap().clone()
    }
    fn assert_no_manual_parameters_or_inference(&self) {
        let c = self.state.conn();
        for table in ["channel_reasoning_settings", "requests", "billing_ledger"] {
            let count: i64 = c.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0)).unwrap();
            assert_eq!(count, 0, "automatic contract matching must not write {table}");
        }
    }
}
fn model<'a>(channel: &'a Value, name: &str) -> &'a Value {
    channel["models"].as_array().unwrap().iter().find(|row| row["model"] == name).unwrap()
}
fn assert_documented(mapping: &Value, upstream: &str, levels: Value, default: &str) {
    assert_eq!(mapping["parameter_contract"]["core"]["provider"], "dashscope");
    assert_eq!(mapping["parameter_contract"]["provider"]["model"], upstream);
    assert_eq!(mapping["parameter_contract"]["provider"]["known_model"], true);
    assert_eq!(mapping["reasoning"]["status"], "supported");
    assert_eq!(mapping["reasoning"]["levels"], levels);
    assert_eq!(mapping["reasoning"]["source"], "official_documentation");
    assert_eq!(mapping["reasoning"]["upstream_default"], default);
    assert!(mapping["reasoning"]["default_effort"].is_null(), "preserve provider defaults");
    assert_eq!(mapping["reasoning"]["configured_default"], false);
}

#[tokio::test]
async fn new_qwen_token_plan_source_matches_models_without_manual_configuration() {
    let f = Fixture::new();
    let id = f.create("https://token-plan.maas.qianwenaiapi.com/compatible-mode/v1",
        json!([{"model":"qwen3.8-max"},{"model":"qwen3.8-flash"},{"model":"qwen4-max"}]),None).await;
    let channel = f.channel(id).await;
    assert!(channel["protocols"]["parameter_profile"].is_null());
    for name in ["qwen3.8-max", "qwen3.8-flash"] {
        assert_documented(model(&channel,name),name,json!(["none","low","medium","xhigh"]),"xhigh");
    }
    assert_documented(model(&channel,"qwen4-max"),"qwen4-max",json!(["none","low","high","xhigh"]),"high");
    f.assert_no_manual_parameters_or_inference();
}

#[tokio::test]
async fn subsequent_qwen_source_matches_by_upstream_id_and_preserves_persisted_state() {
    let f = Fixture::new();
    let first = f.create("https://token-plan.maas.qianwenaiapi.com/compatible-mode/v1",
        json!([{"model":"first-qwen","upstream":"qwen3.8-max"}]),None).await;
    let later = f.create("https://maas.qianwenaiapi.com/compatible-mode/v1/",
        json!([{"model":"customer-alias","upstream":"qwen4-max"}]),None).await;
    let channel = f.channel(later).await;
    assert_documented(model(&channel,"customer-alias"),"qwen4-max",json!(["none","low","high","xhigh"]),"high");
    let first_channel = f.channel(first).await;
    assert_documented(model(&first_channel,"first-qwen"),"qwen3.8-max",json!(["none","low","medium","xhigh"]),"xhigh");
    let c = f.state.conn();
    let cached: i64 = c.query_row("SELECT count(*) FROM channel_reasoning_catalog", [], |r|r.get(0)).unwrap();
    assert_eq!(cached,0,"documentation fallback must not impersonate an upstream catalog read");
    drop(c);
    f.assert_no_manual_parameters_or_inference();
}

#[tokio::test]
async fn qwen_matching_respects_native_override_lookalike_hosts_and_non_chat_models() {
    let f = Fixture::new();
    let native = f.create("https://token-plan.maas.qianwenaiapi.com/compatible-mode/v1",
        json!([{"model":"qwen4-max"}]),
        Some(json!({"native":["chat"],"allow_conversion":false,"parameter_profile":"native"}))).await;
    let lookalike = f.create("https://token-plan.maas.qianwenaiapi.com.evil.test/compatible-mode/v1",
        json!([{"model":"qwen4-max"}]),None).await;
    for id in [native,lookalike] {
        let channel = f.channel(id).await;
        let mapping = model(&channel,"qwen4-max");
        assert_eq!(mapping["parameter_contract"]["core"]["provider"],"unknown");
        assert_eq!(mapping["reasoning"]["status"],"unknown");
        assert_eq!(mapping["reasoning"]["levels"],json!([]));
    }
    let id = f.create("https://token-plan.maas.qianwenaiapi.com/compatible-mode/v1",
        json!([{"model":"qwen-image-3.0-pro"},{"model":"qwen-audio-3.0-asr-flash"},{"model":"qwen-future"}]),None).await;
    let channel = f.channel(id).await;
    for mapping in channel["models"].as_array().unwrap() {
        assert_eq!(mapping["parameter_contract"]["provider"]["known_model"],false);
        assert_eq!(mapping["reasoning"]["status"],"unknown");
        assert_eq!(mapping["reasoning"]["levels"],json!([]));
    }
    f.assert_no_manual_parameters_or_inference();
}
