//! OpenAI-compatible image transport for explicitly configured upstream sources.
use super::{ApiError, identity::AdminAuth, images, proxy::GatewayKey};
use crate::{
    SharedState,
    db::{self, billing, channels, provider_pool},
};
use axum::{
    Json, Router,
    body::Bytes,
    extract::{Multipart, Path, State},
    http::{HeaderMap, StatusCode, header},
    routing::get,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;
use tokengo_shared::{Channel, ChannelId};

pub(super) const MULTIPART_LIMIT: usize = 64 * 1024 * 1024;
const RESPONSE_LIMIT: usize = 64 * 1024 * 1024;
const DEFAULT_TIMEOUT_SECONDS: u64 = 150;
const MAX_TIMEOUT_SECONDS: u64 = 900;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Config {
    pub generations: bool,
    pub edits: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_seconds: Option<u64>,
}
impl Config {
    fn timeout(self) -> Duration {
        Duration::from_secs(self.timeout_seconds.unwrap_or(DEFAULT_TIMEOUT_SECONDS))
    }

    fn permits(self, path: &str) -> bool {
        if path == images::EDIT_PATH {
            self.edits
        } else {
            self.generations
        }
    }
    pub(super) fn enabled(self) -> bool {
        self.generations || self.edits
    }
}

pub(super) fn router() -> Router<SharedState> {
    Router::new().route(
        "/api/image-upstream/{channel}",
        get(get_config).put(put_config),
    )
}
fn setting(channel: i64) -> String {
    format!("openai_image_upstream:{channel}")
}

pub(super) fn load(c: &Connection, channel: i64) -> db::Result<Config> {
    db::settings::get(c, &setting(channel))?
        .map(|value| {
            serde_json::from_str(&value).map_err(|_| {
                db::DbError::Other("Invalid saved image upstream configuration".into())
            })
        })
        .transpose()
        .map(Option::unwrap_or_default)
}

pub(super) fn valid_base(raw: &str) -> bool {
    reqwest::Url::parse(raw.trim()).ok().is_some_and(|url| {
        matches!(url.scheme(), "http" | "https")
            && url.host_str().is_some()
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
    })
}

async fn get_config(
    _admin: AdminAuth,
    State(state): State<SharedState>,
    Path(channel): Path<i64>,
) -> Result<Json<Config>, ApiError> {
    let c = state.conn();
    if channels::get(&c, ChannelId(channel))?.is_none() {
        return Err(ApiError::not_found("Source does not exist"));
    }
    Ok(Json(load(&c, channel)?))
}
async fn put_config(
    admin: AdminAuth,
    State(state): State<SharedState>,
    Path(channel): Path<i64>,
    Json(config): Json<Config>,
) -> Result<Json<Config>, ApiError> {
    let c = state.conn();
    let source = channels::get(&c, ChannelId(channel))?
        .ok_or_else(|| ApiError::not_found("Source does not exist"))?;
    if config
        .timeout_seconds
        .is_some_and(|seconds| !(1..=MAX_TIMEOUT_SECONDS).contains(&seconds))
    {
        return Err(ApiError::bad_request(format!(
            "Image upstream timeout_seconds must be between 1 and {MAX_TIMEOUT_SECONDS}"
        )));
    }
    if config.enabled()
        && (!valid_base(&source.base_url) || images::is_qwen_image_base(&source.base_url))
    {
        return Err(ApiError::bad_request(
            "Use an HTTP or HTTPS OpenAI-compatible image upstream base URL",
        ));
    }
    let value = serde_json::to_value(config)
        .map_err(|_| ApiError::internal("Image config serialization failed"))?;
    db::in_tx(&c, |c| {
        db::settings::set(c, &setting(channel), &value.to_string())?;
        db::identity::audit(
            c,
            None,
            "image_upstream.configure",
            "channel",
            channel,
            json!({"actor":admin.actor_label(),"config":value}),
        )
    })?;
    Ok(Json(config))
}

#[derive(Debug)]
pub(super) struct Part {
    pub name: String,
    pub bytes: Bytes,
    filename: Option<String>,
    mime: Option<String>,
}
pub(super) async fn parts(mut multipart: Multipart) -> Result<Vec<Part>, ApiError> {
    let mut parts = Vec::new();
    while let Some(field) = multipart.next_field().await.map_err(multipart_error)? {
        let name = field.name().unwrap_or_default();
        if parts.len() >= 48
            || name.is_empty()
            || name.len() > 64
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'[' | b']'))
        {
            return Err(ApiError::bad_request("Invalid image edit multipart field"));
        }
        let name = name.to_owned();
        let filename = field.file_name().map(|raw| {
            // Only an ASCII extension is needed by upstream decoders.
            raw.rsplit_once('.')
                .map(|(_, ext)| ext)
                .filter(|ext| {
                    !ext.is_empty()
                        && ext.len() <= 8
                        && ext.bytes().all(|b| b.is_ascii_alphanumeric())
                })
                .map_or_else(|| "upload".into(), |ext| format!("upload.{ext}"))
        });
        let mime = field.content_type().map(str::to_owned);
        let bytes = field.bytes().await.map_err(multipart_error)?;
        parts.push(Part {
            name,
            bytes,
            filename,
            mime,
        });
    }
    Ok(parts)
}
fn multipart_error(error: axum::extract::multipart::MultipartError) -> ApiError {
    ApiError::new(error.status(), "invalid_edit_request", error.body_text())
}
pub(super) fn text_field<'a>(parts: &'a [Part], name: &str) -> Result<Option<&'a str>, ApiError> {
    let mut matching = parts.iter().filter(|part| part.name == name);
    let Some(part) = matching.next() else {
        return Ok(None);
    };
    if matching.next().is_some() || part.filename.is_some() {
        return Err(ApiError::bad_request(format!(
            "Exactly one text {name} field is accepted"
        )));
    }
    std::str::from_utf8(&part.bytes)
        .map(Some)
        .map_err(|_| ApiError::bad_request(format!("Invalid text {name} field")))
}

pub(super) fn model_name(name: Option<&str>) -> Result<&str, ApiError> {
    name.filter(|name| !name.trim().is_empty() && name.len() <= 256)
        .ok_or_else(|| ApiError::bad_request("A valid image model is required"))
}

pub(super) struct Source {
    channel: Channel,
    credential: Option<provider_pool::CredentialRef>,
    model: String,
    secret: Option<String>,
    price: Option<billing::UnitPrice>,
    timeout: Duration,
}

pub(super) fn select(
    state: &SharedState,
    auth: &db::identity::AuthContext,
    model: &str,
    path: &str,
) -> Result<Option<Source>, ApiError> {
    if !auth.permits_model(model) {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "model_denied",
            "Image model is not permitted",
        ));
    }
    let c = state.conn();
    for mut channel in db::model_routes::channels_for(&c, model)? {
        if !channel.enabled {
            continue;
        }
        let id = channel.id.0;
        let credential = provider_pool::source_credential(&c, id)?;
        if credential
            .as_ref()
            .is_some_and(|credential| !credential.enabled)
        {
            continue;
        }
        let upstream_model = channel.model_alias.as_deref().unwrap_or(model);
        if images::supports_source(&channel.base_url, model, upstream_model) && credential.is_some()
        {
            // Keep the configured priority relative to the existing Qwen route.
            let price = billing::unit_price(&c, model, id)?;
            if auth.permits_channel(
                id,
                price.as_ref().is_none_or(|price| price.micro_per_unit > 0),
            ) {
                return Ok(None);
            }
        }
        let config = load(&c, id)?;
        if !config.permits(path)
            || !valid_base(&channel.base_url)
            || images::is_qwen_image_base(&channel.base_url)
        {
            continue;
        }
        let oauth: bool = c
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM oauth_channel_bindings WHERE channel_id=?1)",
                [id],
                |r| r.get(0),
            )
            .map_err(db::DbError::from)?;
        if oauth {
            continue;
        }
        let price = billing::unit_price(&c, model, id)?;
        if price.as_ref().is_some_and(|price| price.unit != "image")
            || !auth.permits_channel(
                id,
                price.as_ref().is_none_or(|price| price.micro_per_unit > 0),
            )
        {
            continue;
        }
        let upstream_model = upstream_model.to_owned();
        channel.headers = channels::headers(&c, &state.secrets, channel.id)?;
        let secret = provider_pool::load_source_secret(&c, &state.secrets, id)?;
        return Ok(Some(Source {
            channel,
            credential,
            model: upstream_model,
            secret,
            price,
            timeout: config.timeout(),
        }));
    }
    Ok(None)
}

pub(super) enum Input {
    Generation(Value),
    Edit(Vec<Part>),
}
impl Input {
    fn validate(&self) -> Result<(i64, usize), ApiError> {
        let (prompt, n, references) = match self {
            Self::Generation(body) => {
                if body
                    .get("stream")
                    .is_some_and(|value| value != &Value::Bool(false))
                {
                    return Err(ApiError::bad_request(
                        "Streaming image responses are unsupported",
                    ));
                }
                let n = body
                    .get("n")
                    .map(|n| {
                        n.as_i64()
                            .ok_or_else(|| ApiError::bad_request("Invalid image count"))
                    })
                    .transpose()?
                    .unwrap_or(1);
                (body.get("prompt").and_then(Value::as_str), n, 0)
            }
            Self::Edit(parts) => {
                let mut files = parts
                    .iter()
                    .filter(|part| matches!(part.name.as_str(), "image" | "image[]"));
                let mut count = 0;
                for part in &mut files {
                    if part.filename.is_none() || part.bytes.is_empty() {
                        return Err(ApiError::bad_request(
                            "Reference images must be uploaded files",
                        ));
                    }
                    count += 1;
                }
                if !(1..=16).contains(&count) {
                    return Err(ApiError::bad_request(
                        "Upload one to sixteen reference images",
                    ));
                }
                if text_field(parts, "stream")?.is_some_and(|stream| stream != "false") {
                    return Err(ApiError::bad_request(
                        "Streaming image responses are unsupported",
                    ));
                }
                let n = text_field(parts, "n")?
                    .map(|n| {
                        n.parse::<i64>()
                            .map_err(|_| ApiError::bad_request("Invalid image count"))
                    })
                    .transpose()?
                    .unwrap_or(1);
                (text_field(parts, "prompt")?, n, count)
            }
        };
        if !matches!(prompt,Some(prompt) if !prompt.trim().is_empty()) || !(1..=10).contains(&n) {
            return Err(ApiError::bad_request(
                "Provide an image prompt and an output count from one to ten",
            ));
        }
        Ok((n, references))
    }
    fn apply(self, model: &str, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match self {
            Self::Generation(mut json) => {
                json["model"] = model.into();
                request.json(&json)
            }
            Self::Edit(parts) => {
                let boundary = format!("tokengo-{}", uuid::Uuid::new_v4());
                let mut bytes = Vec::new();
                for part in parts {
                    bytes.extend_from_slice(
                        format!(
                            "--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"",
                            part.name
                        )
                        .as_bytes(),
                    );
                    if let Some(filename) = part.filename {
                        bytes.extend_from_slice(format!("; filename=\"{filename}\"").as_bytes());
                    }
                    if let Some(mime) = part.mime {
                        bytes.extend_from_slice(format!("\r\nContent-Type: {mime}").as_bytes());
                    }
                    bytes.extend_from_slice(b"\r\n\r\n");
                    bytes.extend_from_slice(if part.name == "model" {
                        model.as_bytes()
                    } else {
                        &part.bytes
                    });
                    bytes.extend_from_slice(b"\r\n");
                }
                bytes.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
                request
                    .header(
                        header::CONTENT_TYPE,
                        format!("multipart/form-data; boundary={boundary}"),
                    )
                    .body(bytes)
            }
        }
    }
}

pub(super) async fn forward(
    key: GatewayKey,
    state: SharedState,
    headers: HeaderMap,
    model: &str,
    path: &str,
    selected: Source,
    input: Input,
) -> Result<Json<Value>, ApiError> {
    let (expected, references) = input.validate()?;
    let _admission = crate::admission::acquire_request_only(state.clone(), &key.auth)?;
    let _permits =
        images::acquire_source(&state, &selected.channel, selected.credential.as_ref()).await?;
    let auth = db::identity::context(&state.conn(), key.auth.key_id)?
        .ok_or_else(|| ApiError::unauthorized("Key no longer active"))?;
    images::check_quota(&auth)?;
    let fresh = select(&state, &auth, model, path)?.ok_or_else(source_changed)?;
    if fresh.channel.id != selected.channel.id
        || fresh.channel.base_url != selected.channel.base_url
        || fresh.channel.max_concurrent != selected.channel.max_concurrent
        || fresh.credential != selected.credential
        || fresh.model != selected.model
        || fresh.price != selected.price
        || fresh.timeout != selected.timeout
    {
        return Err(source_changed());
    }
    let client = crate::egress::source_client(
        &state,
        &fresh.channel,
        crate::egress::Purpose::ImageGeneration,
    )
    .map_err(|_| ApiError::internal("Image outbound policy unavailable"))?;
    let endpoint = path.strip_prefix("/v1/").expect("known image endpoint");
    let mut request = client
        .post(crate::upstream::join_url(&fresh.channel.base_url, endpoint))
        .timeout(fresh.timeout);
    for (name, value) in crate::upstream::build_headers(
        &fresh.channel,
        fresh.secret.as_deref(),
        &crate::upstream::new_uuid(),
        db::now_ms(),
        None,
    ) {
        if matches!(
            name.to_ascii_lowercase().as_str(),
            "host"
                | "content-type"
                | "content-length"
                | "transfer-encoding"
                | "connection"
                | "cookie"
        ) {
            continue;
        }
        let mut value = header::HeaderValue::from_str(&value)
            .map_err(|_| ApiError::internal("Invalid image upstream header"))?;
        value.set_sensitive(true);
        request = request.header(name, value);
    }
    let outgoing = input
        .apply(&fresh.model, request)
        .build()
        .map_err(|_| ApiError::internal("Invalid image upstream request"))?;
    let mut tracking = images::track_request(
        state.clone(),
        &auth,
        &headers,
        path,
        images::TrackedSource {
            channel: &fresh.channel,
            model,
            upstream_model: &fresh.model,
            price: fresh.price.as_ref(),
            component_rates: None,
            reference_count: references,
            expected_outputs: expected,
            protocol: "openai",
        },
    )?;
    tracking.dispatched = true;
    let response = client
        .execute(outgoing)
        .await
        .map_err(|_| upstream_error())?;
    tracking.status = Some(response.status().as_u16());
    if !response.status().is_success() {
        let status = response.status();
        tracking.finish(None, "upstream_error");
        let status = if status.is_client_error() {
            status
        } else {
            StatusCode::BAD_GATEWAY
        };
        return Err(ApiError::new(
            status,
            "image_upstream_error",
            "Image upstream rejected the request",
        ));
    }
    let value = images::read_image_response(response, RESPONSE_LIMIT).await?;
    let count = completed_images(&value, expected).ok_or_else(upstream_error)?;
    tracking.finish(Some((references as i64, count)), "success");
    Ok(Json(value))
}
fn source_changed() -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        "source_changed",
        "Image source changed while queued",
    )
}
fn upstream_error() -> ApiError {
    ApiError::new(
        StatusCode::BAD_GATEWAY,
        "image_upstream_error",
        "Upstream did not return a usable image response",
    )
}
fn completed_images(body: &Value, expected: i64) -> Option<i64> {
    let items = body.get("data")?.as_array()?;
    let count = i64::try_from(items.len()).ok()?;
    if count == 0 || count > expected {
        return None;
    }
    items
        .iter()
        .all(|item| {
            item["url"]
                .as_str()
                .and_then(|url| reqwest::Url::parse(url).ok())
                .is_some_and(|url| {
                    matches!(url.scheme(), "http" | "https")
                        && url.host_str().is_some()
                        && url.username().is_empty()
                        && url.password().is_none()
                })
                || item["b64_json"]
                    .as_str()
                    .is_some_and(|b64| STANDARD.decode(b64).is_ok_and(|data| !data.is_empty()))
        })
        .then_some(count)
}
