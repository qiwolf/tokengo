use super::{client_ip, proxy::GatewayKey, ApiError};
use crate::{
    db::{self, billing, requests},
    egress, SharedState,
};
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::post,
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::Duration;
use tokengo_shared::Channel;

const MODEL: &str = "qwen-image-3.0-pro";
const BASE_URL: &str = "https://token-plan.maas.qianwenaiapi.com/compatible-mode/v1";
const NATIVE_URL: &str = "https://token-plan.maas.qianwenaiapi.com/api/v1/services/aigc/multimodal-generation/generation";
pub(super) const PATH: &str = "/v1/images/generations";

pub(super) const SIZE: &str = "1024x1024";
pub(super) const IMAGE_COUNT: u32 = 1;

pub(super) fn supports_source(base_url: &str, model: &str, upstream: &str) -> bool {
    base_url.trim_end_matches('/') == BASE_URL
        && tokengo_shared::same_model_name(model, MODEL)
        && upstream == MODEL
}

pub fn router() -> Router<SharedState> {
    Router::new().route(PATH, post(generate))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImageRequest {
    model: String,
    prompt: String,
    n: Option<u32>,
    size: Option<String>,
    response_format: Option<String>,
}

impl ImageRequest {
    fn native_body(&self) -> Result<Value, ApiError> {
        if self.model != MODEL {
            return Err(ApiError::not_found("Unsupported image generation model"));
        }
        if self.prompt.trim().is_empty()
            || self.n.unwrap_or(IMAGE_COUNT) != IMAGE_COUNT
            || self.size.as_deref().unwrap_or(SIZE) != SIZE
            || self.response_format.as_deref().unwrap_or("url") != "url"
        {
            return Err(ApiError::bad_request(
                "Provide a prompt for one 1024x1024 image with URL output",
            ));
        }
        Ok(json!({
            "model": MODEL,
            "input": {"messages":[{"role":"user","content":[{"text":self.prompt}]}]},
            "parameters":{"n":IMAGE_COUNT,"size":"1024*1024"}
        }))
    }
}

struct Source {
    channel: Channel,
    credential: db::provider_pool::CredentialRef,
    secret: String,
    price: Option<billing::UnitPrice>,
}

fn source(state: &SharedState, auth: &db::identity::AuthContext) -> Result<Source, ApiError> {
    if !auth.permits_model(MODEL) {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "model_denied",
            "Image model is not permitted",
        ));
    }
    let conn = state.conn();
    for channel in db::model_routes::channels_for(&conn, MODEL)? {
        if !channel.enabled
            || !supports_source(&channel.base_url, MODEL, channel.model_alias.as_deref().unwrap_or(MODEL))
        {
            continue;
        }
        let Some(credential) = db::provider_pool::source_credential(&conn, channel.id.0)? else {
            continue;
        };
        if !credential.enabled {
            continue;
        }
        let price = billing::unit_price(&conn, MODEL, channel.id.0)?;
        if price.as_ref().is_some_and(|p| p.unit != "image")
            || !auth.permits_channel(
                channel.id.0,
                price.as_ref().is_none_or(|p| p.micro_per_unit > 0),
            )
        {
            continue;
        }
        let Some(secret) =
            db::provider_pool::load_source_secret(&conn, &state.secrets, channel.id.0)?
        else {
            continue;
        };
        return Ok(Source {
            channel,
            credential,
            secret,
            price,
        });
    }
    Err(ApiError::not_found(
        "No active authorized Qwen image source is configured",
    ))
}

fn upstream_error() -> ApiError {
    ApiError::new(
        StatusCode::BAD_GATEWAY,
        "image_upstream_error",
        "Qwen image generation did not return a usable image",
    )
}

fn result_url(body: &Value) -> Option<url::Url> {
    let content = body
        .pointer("/output/choices/0/message/content")?
        .as_array()?;
    let mut images = content.iter().filter_map(|item| item.get("image"));
    let url = url::Url::parse(images.next()?.as_str()?).ok()?;
    if images.next().is_some()
        || url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    Some(url)
}

fn measured_quantity(body: &Value) -> Option<i64> {
    let usage = body.get("usage")?;
    (usage["input_image_count"].as_u64()? == 0
        && usage["output_image_count"].as_u64()? == 1
        && usage["output_image_type"].as_str()? == "qima_output_1k"
        && usage["output_width"].as_u64()? == 1024
        && usage["output_height"].as_u64()? == 1024)
        .then_some(1000)
}

async fn generate(
    key: GatewayKey,
    State(state): State<SharedState>,
    headers: HeaderMap,
    Json(input): Json<ImageRequest>,
) -> Result<Json<Value>, ApiError> {
    let body = input.native_body()?;
    let _admission = crate::admission::acquire_request_only(state.clone(), &key.auth)?;
    let selected = source(&state, &key.auth)?;
    let channel = state
        .channel_gate(selected.channel.id.0, selected.channel.max_concurrent)
        .ok_or_else(|| ApiError::internal("Image channel concurrency unavailable"))?;
    let credential = state
        .credential_gate(selected.credential.id, selected.credential.max_concurrent)
        .ok_or_else(|| ApiError::internal("Image credential concurrency unavailable"))?;
    let (_channel, _credential) = tokio::time::timeout(Duration::from_secs(60), async {
        let channel = channel.acquire_owned().await?;
        let credential = credential.acquire_owned().await?;
        Ok::<_, ()>((channel, credential))
    })
    .await
    .map_err(|_| {
        ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "source_busy",
            "Image source busy",
        )
    })?
    .map_err(|_| ApiError::internal("Image source concurrency unavailable"))?;
    let auth = db::identity::context(&state.conn(), key.auth.key_id)?
        .ok_or_else(|| ApiError::unauthorized("Key no longer active"))?;
    if auth.effective_policy().tpm.is_some() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "image_tpm_unsupported",
            "Image generation cannot measure token quotas",
        ));
    }
    let source = source(&state, &auth)?;
    if source.channel.id != selected.channel.id
        || source.credential != selected.credential
        || source.channel.max_concurrent != selected.channel.max_concurrent
        || source.price != selected.price
    {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "source_changed",
            "Image source changed while queued",
        ));
    }
    let client = egress::source_client(&state, &source.channel, egress::Purpose::ImageGeneration)
        .map_err(|_| ApiError::internal("Image outbound policy unavailable"))?;
    let outgoing = client
        .post(NATIVE_URL)
        .bearer_auth(&source.secret)
        .timeout(Duration::from_secs(150))
        .json(&body)
        .build()
        .map_err(|_| ApiError::internal("Invalid image upstream configuration"))?;
    let mut tracking = track_request(state.clone(), &auth, &source, &headers)?;
    tracking.dispatched = true;
    let mut response = client
        .execute(outgoing)
        .await
        .map_err(|_| upstream_error())?;
    tracking.status = Some(response.status().as_u16());
    if !response.status().is_success() {
        tracking.finish(None, "upstream_error");
        return Err(upstream_error());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| upstream_error())? {
        if bytes.len().saturating_add(chunk.len()) > 1024 * 1024 {
            return Err(upstream_error());
        }
        bytes.extend_from_slice(&chunk);
    }
    let result: Value = serde_json::from_slice(&bytes).map_err(|_| upstream_error())?;
    let url = result_url(&result).ok_or_else(upstream_error)?;
    tracking.finish(measured_quantity(&result), "success");
    Ok(Json(
        json!({"created": db::now_ms() / 1000, "data": [{"url":url.as_str()}]}),
    ))
}

fn track_request(
    state: SharedState,
    auth: &db::identity::AuthContext,
    source: &Source,
    headers: &HeaderMap,
) -> Result<Tracking, ApiError> {
    let conn = state.conn();
    let start = db::now_ms();
    let request = requests::start(&conn, PATH, MODEL, client_ip(headers).as_deref(), false)?;
    let mut tracking = Tracking {
        state: state.clone(),
        request,
        start,
        channel: source.channel.id.0,
        reservation: None,
        dispatched: false,
        status: None,
        finished: false,
    };
    let snapshot = serde_json::to_string(auth)
        .map_err(|_| ApiError::internal("Image identity snapshot unavailable"))?;
    conn.execute("UPDATE requests SET user_id=?2,key_id=?3,auth_snapshot=?4,request_path=?5,user_agent=?6 WHERE id=?1",
        rusqlite::params![request, auth.user_id, auth.key_id, snapshot, PATH, headers.get("user-agent").and_then(|h| h.to_str().ok())])
        .map_err(db::DbError::from)?;
    let attempt = uuid::Uuid::new_v4().to_string();
    tracking.reservation = Some(
        match &source.price {
            Some(price) => billing::reserve_units(
                &conn,
                auth.user_id,
                auth.key_id,
                request,
                &attempt,
                price,
                1000,
            ),
            None => billing::reserve_unpriced_image(
                &conn,
                auth.user_id,
                auth.key_id,
                request,
                &attempt,
                source.channel.id.0,
                MODEL,
            ),
        }
        .map_err(|e| match e {
            db::DbError::Other(message) => {
                ApiError::new(StatusCode::PAYMENT_REQUIRED, "billing_unavailable", message)
            }
            e => e.into(),
        })?,
    );
    let provenance = json!({"kind":"image_generation","size":"1024x1024","channel_name":source.channel.name,"upstream_model":MODEL});
    conn.execute(
        "UPDATE billing_ledger SET source_snapshot=?2 WHERE id=?1",
        rusqlite::params![tracking.reservation, provenance.to_string()],
    )
    .map_err(db::DbError::from)?;
    Ok(tracking)
}

struct Tracking {
    state: SharedState,
    request: i64,
    start: i64,
    channel: i64,
    reservation: Option<i64>,
    dispatched: bool,
    status: Option<u16>,
    finished: bool,
}

impl Tracking {
    fn finish(&mut self, quantity: Option<i64>, outcome: &str) {
        self.finished = true;
        if let Some(id) = self.reservation.take() {
            if crate::billing_writer::settle_units(&self.state, id, quantity, outcome).is_err() {
                tracing::error!(
                    reservation_id = id,
                    "Image settlement pending durable reconciliation"
                );
            }
        }
        let elapsed = (db::now_ms() - self.start).max(0);
        if self.dispatched {
            self.state
                .enqueue_write(crate::state::WriteJob::Attempt(requests::AttemptArgs {
                    request_id: self.request,
                    ordinal: 1,
                    channel_id: self.channel,
                    model_name: MODEL.into(),
                    upstream_model: MODEL.into(),
                    outcome: outcome.into(),
                    http_status: self.status,
                    duration_ms: elapsed,
                    first_byte_ms: None,
                    error: None,
                }));
        }
        let success = outcome == "success";
        self.state
            .enqueue_write(crate::state::WriteJob::Finish(requests::FinishArgs {
                request_id: self.request,
                status: if success {
                    requests::Status::Ok
                } else {
                    requests::Status::Failed
                },
                http_status: self.status,
                channel_id: Some(self.channel),
                latency_ms: elapsed,
                first_byte_ms: None,
                input_tokens: 0,
                output_tokens: 0,
                input_tokens_known: false,
                output_tokens_known: false,
                usage_source: if quantity == Some(1000) {
                    "image_count"
                } else {
                    "unreported"
                }
                .into(),
                streamed: false,
                error: None,
                served_model: Some(MODEL.into()),
                error_code: (!success).then(|| outcome.into()),
            }));
    }
}

impl Drop for Tracking {
    fn drop(&mut self) {
        if !self.finished {
            if self.dispatched {
                self.finish(None, "upstream_incomplete");
            } else {
                self.finish(Some(0), "not_sent");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sends_one_text_image_and_rejects_other_billing_classes() {
        let mut request = ImageRequest {
            model: MODEL.into(),
            prompt: "An apple".into(),
            n: None,
            size: None,
            response_format: None,
        };
        assert_eq!(
            request.native_body().unwrap()["parameters"],
            json!({"size":"1024*1024","n":1})
        );
        request.size = Some("2048x2048".into());
        assert!(request.native_body().is_err());
        request.size = None;
        request.n = Some(2);
        assert!(request.native_body().is_err());
    }

    #[test]
    fn only_verified_1k_usage_is_billed() {
        let mut response = json!({"usage":{"output_image_count":1,"output_width":1024,
            "output_height":1024,"output_image_type":"qima_output_1k","input_image_count":0}});
        assert_eq!(measured_quantity(&response), Some(1000));
        response["usage"]["output_image_count"] = json!(2);
        assert_eq!(measured_quantity(&response), None);
        assert_eq!(measured_quantity(&json!({})), None);
    }
}
