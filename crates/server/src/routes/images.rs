use super::{ApiError, client_ip, openai_images, proxy::GatewayKey};
use crate::{
    SharedState,
    db::{self, billing, requests},
    egress,
};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Multipart, Path, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;
use tokengo_shared::Channel;

const MODEL: &str = "qwen-image-3.0-pro";
const BASE_URL: &str = "https://token-plan.maas.qianwenaiapi.com/compatible-mode/v1";
const NATIVE_URL: &str = "https://token-plan.maas.qianwenaiapi.com/api/v1/services/aigc/multimodal-generation/generation";
pub(super) const PATH: &str = "/v1/images/generations";
pub(super) const EDIT_PATH: &str = "/v1/images/edits";
pub(super) const SIZE_2K: &str = "2048x2048";
pub(super) const MAX_REFERENCES: usize = 3;
const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;

pub(super) const SIZE: &str = "1024x1024";
pub(super) const IMAGE_COUNT: u32 = 1;

pub(super) fn is_qwen_image_base(base_url: &str) -> bool {
    base_url.trim_end_matches('/') == BASE_URL
}

pub(super) fn supports_source(base_url: &str, model: &str, upstream: &str) -> bool {
    is_qwen_image_base(base_url)
        && tokengo_shared::same_model_name(model, MODEL)
        && upstream == MODEL
}

pub fn router() -> Router<SharedState> {
    Router::new()
        .merge(openai_images::router())
        .route(PATH, post(generate))
        .route(
            EDIT_PATH,
            post(edit).layer(DefaultBodyLimit::max(openai_images::MULTIPART_LIMIT)),
        )
        .route(
            "/api/image-pricing/{channel}",
            get(get_rates).put(put_rates),
        )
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
    fn native_body(&self, references: &[String]) -> Result<Value, ApiError> {
        if self.model != MODEL {
            return Err(ApiError::not_found("Unsupported image generation model"));
        }
        let size = self.size.as_deref().unwrap_or(SIZE);
        if self.prompt.trim().is_empty()
            || self.prompt.len() > 32 * 1024
            || self.n.unwrap_or(IMAGE_COUNT) != IMAGE_COUNT
            || !matches!(size, SIZE | SIZE_2K)
            || self.response_format.as_deref().unwrap_or("url") != "url"
        {
            return Err(ApiError::bad_request(
                "Provide a prompt for one 1024x1024 or 2048x2048 image with URL output",
            ));
        }
        let mut content: Vec<Value> = references
            .iter()
            .map(|reference| json!({"image":reference}))
            .collect();
        content.push(json!({"text":self.prompt}));
        Ok(json!({
            "model": MODEL,
            "input": {"messages":[{"role":"user","content":content}]},
            "parameters":{"n":IMAGE_COUNT,"size": if size == SIZE_2K { "2048*2048" } else { "1024*1024" }}
        }))
    }

    fn is_2k(&self) -> bool {
        self.size.as_deref() == Some(SIZE_2K)
    }
}

fn image_data_url(bytes: &[u8]) -> Result<String, ApiError> {
    let mime = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        "image/jpeg"
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        "image/webp"
    } else {
        return Err(ApiError::bad_request(
            "Reference image must be PNG, JPEG or WebP",
        ));
    };
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(ApiError::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            "image_too_large",
            "Reference image exceeds 8 MiB",
        ));
    }
    Ok(format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
}

fn read_qwen_edit(
    parts: Vec<openai_images::Part>,
) -> Result<(ImageRequest, Vec<String>), ApiError> {
    let mut fields = serde_json::Map::new();
    let mut references = Vec::new();
    for part in parts {
        match part.name.as_str() {
            "image" | "image[]" => {
                if references.len() == MAX_REFERENCES {
                    return Err(ApiError::bad_request(
                        "At most three reference images are accepted",
                    ));
                }
                references.push(image_data_url(&part.bytes)?);
            }
            "model" | "prompt" | "n" | "size" | "response_format"
                if !fields.contains_key(&part.name) =>
            {
                let value = std::str::from_utf8(&part.bytes)
                    .map_err(|_| ApiError::bad_request("Invalid image edit text field"))?;
                if value.len() > 32 * 1024 {
                    return Err(ApiError::bad_request("Image edit field is too large"));
                }
                let value = if part.name == "n" {
                    json!(
                        value
                            .parse::<u32>()
                            .map_err(|_| ApiError::bad_request("Invalid image count"))?
                    )
                } else {
                    json!(value)
                };
                fields.insert(part.name, value);
            }
            _ => {
                return Err(ApiError::bad_request(
                    "Unknown or repeated image edit field",
                ));
            }
        }
    }
    if references.is_empty() {
        return Err(ApiError::bad_request(
            "At least one reference image is required",
        ));
    }
    let request = serde_json::from_value(Value::Object(fields))
        .map_err(|_| ApiError::bad_request("Image edit requires a model and prompt"))?;
    Ok((request, references))
}
fn check_rate_source(state: &SharedState, channel: i64) -> Result<(), ApiError> {
    let conn = state.conn();
    if db::channels::get(&conn, tokengo_shared::ChannelId(channel))?.is_some_and(|row| {
        row.models.iter().any(|mapping| {
            supports_source(
                &row.base_url,
                &mapping.model,
                crate::model_registry::upstream(mapping),
            )
        })
    }) {
        return Ok(());
    }
    Err(ApiError::not_found(
        "No matching image model on this source",
    ))
}

async fn get_rates(
    _admin: super::identity::AdminAuth,
    State(state): State<SharedState>,
    Path(channel): Path<i64>,
) -> Result<Json<billing::ImageRates>, ApiError> {
    check_rate_source(&state, channel)?;
    Ok(Json(billing::image_rates(&state.conn(), channel)?))
}

async fn put_rates(
    admin: super::identity::AdminAuth,
    State(state): State<SharedState>,
    Path(channel): Path<i64>,
    Json(rates): Json<billing::ImageRates>,
) -> Result<Json<billing::ImageRates>, ApiError> {
    check_rate_source(&state, channel)?;
    billing::set_image_rates(&state.conn(), channel, rates, &admin.actor_label())?;
    Ok(Json(rates))
}

struct Source {
    channel: Channel,
    credential: db::provider_pool::CredentialRef,
    secret: String,
    price: Option<billing::UnitPrice>,
    component_rates: Option<billing::ImageRateSnapshot>,
}

fn source(
    state: &SharedState,
    auth: &db::identity::AuthContext,
    request: &ImageRequest,
    input_count: usize,
) -> Result<Source, ApiError> {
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
            || !supports_source(
                &channel.base_url,
                MODEL,
                channel.model_alias.as_deref().unwrap_or(MODEL),
            )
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
        if price.as_ref().is_some_and(|p| p.unit != "image") {
            continue;
        }
        let component_rates = if input_count > 0 || request.is_2k() {
            let Some(base) = price.as_ref() else { continue };
            let rates = billing::image_rates(&conn, channel.id.0)?;
            let input_rate = if input_count > 0 {
                rates.input_micro_per_image
            } else {
                Some(0)
            };
            let output_rate = if request.is_2k() {
                rates.output_2k_micro_per_image
            } else {
                Some(base.micro_per_unit)
            };
            let (Some(input_micro_per_image), Some(output_micro_per_image)) =
                (input_rate, output_rate)
            else {
                continue;
            };
            let side = if request.is_2k() { 2048 } else { 1024 };
            Some(billing::ImageRateSnapshot {
                width: side,
                height: side,
                input_micro_per_image,
                output_micro_per_image,
            })
        } else {
            None
        };
        let paid = match component_rates {
            Some(rates) => rates.input_micro_per_image > 0 || rates.output_micro_per_image > 0,
            None => price.as_ref().is_none_or(|p| p.micro_per_unit > 0),
        };
        if !auth.permits_channel(channel.id.0, paid) {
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
            component_rates,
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
        "Image upstream did not return a usable image",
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

fn measured_counts(body: &Value, is_2k: bool, reference_count: usize) -> Option<(i64, i64)> {
    let usage = body.get("usage")?;
    let side = if is_2k { 2048 } else { 1024 };
    let output_type = if is_2k {
        "qima_output_2k"
    } else {
        "qima_output_1k"
    };
    let input_type = if is_2k {
        "qima_input_2k"
    } else {
        "qima_input_1k"
    };
    let input_count = usage["input_image_count"].as_u64()?;
    let output_count = usage["output_image_count"].as_u64()?;
    (input_count == reference_count as u64
        && output_count == u64::from(IMAGE_COUNT)
        && usage["output_image_type"].as_str()? == output_type
        && (input_count == 0 || usage["input_image_type"].as_str()? == input_type)
        && usage["output_width"].as_u64()? == side
        && usage["output_height"].as_u64()? == side)
        .then_some((input_count as i64, output_count as i64))
}

async fn generate(
    key: GatewayKey,
    State(state): State<SharedState>,
    headers: HeaderMap,
    Json(input): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    let model = openai_images::model_name(input["model"].as_str())?.to_owned();
    if let Some(source) = openai_images::select(&state, &key.auth, &model, PATH)? {
        return openai_images::forward(
            key,
            state,
            headers,
            &model,
            PATH,
            source,
            openai_images::Input::Generation(input),
        )
        .await;
    }
    if model != MODEL {
        return Err(no_image_source());
    }
    let input = serde_json::from_value(input)
        .map_err(|_| ApiError::bad_request("Invalid Qwen image request"))?;
    forward_image(key, state, headers, input, Vec::new(), PATH).await
}

async fn edit(
    key: GatewayKey,
    State(state): State<SharedState>,
    headers: HeaderMap,
    multipart: Multipart,
) -> Result<Json<Value>, ApiError> {
    let parts = openai_images::parts(multipart).await?;
    let model = openai_images::model_name(openai_images::text_field(&parts, "model")?)?.to_owned();
    if let Some(source) = openai_images::select(&state, &key.auth, &model, EDIT_PATH)? {
        return openai_images::forward(
            key,
            state,
            headers,
            &model,
            EDIT_PATH,
            source,
            openai_images::Input::Edit(parts),
        )
        .await;
    }
    if model != MODEL {
        return Err(no_image_source());
    }
    let (input, references) = read_qwen_edit(parts)?;
    forward_image(key, state, headers, input, references, EDIT_PATH).await
}

fn no_image_source() -> ApiError {
    ApiError::not_found("No active authorized image source is configured")
}

pub(super) async fn acquire_source(
    state: &SharedState,
    channel: &Channel,
    credential: Option<&db::provider_pool::CredentialRef>,
) -> Result<
    (
        crate::state::ChannelPermit,
        Option<crate::state::ChannelPermit>,
    ),
    ApiError,
> {
    let channel = state
        .channel_gate(channel.id.0, channel.max_concurrent)
        .ok_or_else(|| ApiError::internal("Image channel concurrency unavailable"))?;
    let credential = credential
        .map(|c| {
            state
                .credential_gate(c.id, c.max_concurrent)
                .ok_or_else(|| ApiError::internal("Image credential concurrency unavailable"))
        })
        .transpose()?;
    tokio::time::timeout(Duration::from_secs(60), async {
        let channel = channel.acquire_owned().await?;
        let credential = match credential {
            Some(gate) => Some(gate.acquire_owned().await?),
            None => None,
        };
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
    .map_err(|_| ApiError::internal("Image source concurrency unavailable"))
}

pub(super) fn check_quota(auth: &db::identity::AuthContext) -> Result<(), ApiError> {
    if auth.effective_policy().tpm.is_some() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "image_tpm_unsupported",
            "Image generation cannot measure token quotas",
        ));
    }
    Ok(())
}
async fn forward_image(
    key: GatewayKey,
    state: SharedState,
    headers: HeaderMap,
    input: ImageRequest,
    references: Vec<String>,
    path: &str,
) -> Result<Json<Value>, ApiError> {
    let reference_count = references.len();
    let body = input.native_body(&references)?;
    let _admission = crate::admission::acquire_request_only(state.clone(), &key.auth)?;
    let selected = source(&state, &key.auth, &input, reference_count)?;
    let _permits = acquire_source(&state, &selected.channel, Some(&selected.credential)).await?;
    let auth = db::identity::context(&state.conn(), key.auth.key_id)?
        .ok_or_else(|| ApiError::unauthorized("Key no longer active"))?;
    check_quota(&auth)?;
    let source = source(&state, &auth, &input, reference_count)?;
    if source.channel.id != selected.channel.id
        || source.credential != selected.credential
        || source.channel.max_concurrent != selected.channel.max_concurrent
        || source.price != selected.price
        || source.component_rates != selected.component_rates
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
    let mut tracking = track_request(
        state.clone(),
        &auth,
        &headers,
        path,
        TrackedSource {
            channel: &source.channel,
            model: MODEL,
            upstream_model: MODEL,
            price: source.price.as_ref(),
            component_rates: source.component_rates,
            reference_count,
            expected_outputs: i64::from(IMAGE_COUNT),
            protocol: "qwen_native",
        },
    )?;
    tracking.dispatched = true;
    let response = client
        .execute(outgoing)
        .await
        .map_err(|_| upstream_error())?;
    tracking.status = Some(response.status().as_u16());
    if !response.status().is_success() {
        tracking.finish(None, "upstream_error");
        return Err(upstream_error());
    }
    let result = read_image_response(response, 1024 * 1024).await?;
    let url = result_url(&result).ok_or_else(upstream_error)?;
    tracking.finish(
        measured_counts(&result, input.is_2k(), reference_count),
        "success",
    );
    Ok(Json(
        json!({"created": db::now_ms() / 1000, "data": [{"url":url.as_str()}]}),
    ))
}

pub(super) async fn read_image_response(
    mut response: reqwest::Response,
    limit: usize,
) -> Result<Value, ApiError> {
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| upstream_error())? {
        if chunk.len() > limit.saturating_sub(bytes.len()) {
            return Err(upstream_error());
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| upstream_error())
}

pub(super) struct TrackedSource<'a> {
    pub channel: &'a Channel,
    pub model: &'a str,
    pub upstream_model: &'a str,
    pub price: Option<&'a billing::UnitPrice>,
    pub component_rates: Option<billing::ImageRateSnapshot>,
    pub reference_count: usize,
    pub expected_outputs: i64,
    pub protocol: &'a str,
}

pub(super) fn track_request(
    state: SharedState,
    auth: &db::identity::AuthContext,
    headers: &HeaderMap,
    path: &str,
    source: TrackedSource<'_>,
) -> Result<Tracking, ApiError> {
    let reference_count = source.reference_count;
    // Locals drop in reverse declaration order. On any early return (including
    // snapshot failure), release the DB before Tracking::drop settles not_sent.
    let mut tracking;
    let conn = state.conn();
    let start = db::now_ms();
    let request = requests::start(
        &conn,
        path,
        source.model,
        client_ip(headers).as_deref(),
        false,
    )?;
    tracking = Tracking {
        state: state.clone(),
        request,
        start,
        channel: source.channel.id.0,
        model: source.model.into(),
        upstream_model: source.upstream_model.into(),
        reservation: None,
        dispatched: false,
        status: None,
        finished: false,
        component_pricing: false,
    };
    let snapshot = serde_json::to_string(auth)
        .map_err(|_| ApiError::internal("Image identity snapshot unavailable"))?;
    conn.execute("UPDATE requests SET user_id=?2,key_id=?3,auth_snapshot=?4,request_path=?5,user_agent=?6 WHERE id=?1",
        rusqlite::params![request, auth.user_id, auth.key_id, snapshot, path, headers.get("user-agent").and_then(|h| h.to_str().ok())])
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
                source.expected_outputs * 1000,
            ),
            None => billing::reserve_unpriced_image(
                &conn,
                auth.user_id,
                auth.key_id,
                request,
                &attempt,
                source.channel.id.0,
                source.model,
                source.expected_outputs * 1000,
            ),
        }
        .map_err(|e| match e {
            db::DbError::Other(message) => {
                ApiError::new(StatusCode::PAYMENT_REQUIRED, "billing_unavailable", message)
            }
            e => e.into(),
        })?,
    );
    let mut provenance = json!({
        "kind": if reference_count == 0 { "image_generation" } else { "image_edit" },
        "size": if source.component_rates.is_some_and(|rates| rates.width == 2048) { SIZE_2K } else { SIZE },
        "channel_name": source.channel.name, "upstream_model": source.upstream_model, "image_protocol": source.protocol,
        "image_rates":source.component_rates,
    });
    if source.protocol == "openai" {
        provenance
            .as_object_mut()
            .expect("snapshot is an object")
            .remove("size");
    }
    if let Some(rates) = source.component_rates {
        let (_, _, estimate) = rates.charges(reference_count as i64, i64::from(IMAGE_COUNT))?;
        conn.execute(
            "UPDATE billing_ledger SET source_snapshot=?2,reserved_micro=?3 WHERE id=?1",
            rusqlite::params![tracking.reservation, provenance.to_string(), estimate],
        )
        .map_err(db::DbError::from)?;
        tracking.component_pricing = true;
    } else {
        conn.execute(
            "UPDATE billing_ledger SET source_snapshot=?2 WHERE id=?1",
            rusqlite::params![tracking.reservation, provenance.to_string()],
        )
        .map_err(db::DbError::from)?;
    }
    Ok(tracking)
}

pub(super) struct Tracking {
    state: SharedState,
    request: i64,
    start: i64,
    channel: i64,
    model: String,
    upstream_model: String,
    reservation: Option<i64>,
    pub dispatched: bool,
    pub status: Option<u16>,
    finished: bool,
    component_pricing: bool,
}

impl Tracking {
    pub(super) fn finish(&mut self, counts: Option<(i64, i64)>, outcome: &str) {
        self.finished = true;
        if let Some(id) = self.reservation.take() {
            let settlement = if self.component_pricing {
                crate::billing_writer::settle_images(&self.state, id, counts, outcome)
            } else {
                crate::billing_writer::settle_units(
                    &self.state,
                    id,
                    counts.map(|(_, output)| output * 1000),
                    outcome,
                )
            };
            if settlement.is_err() {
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
                    model_name: self.model.clone(),
                    upstream_model: self.upstream_model.clone(),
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
                usage_source: if counts.is_some_and(|(_, output)| output > 0) {
                    "image_count"
                } else {
                    "unreported"
                }
                .into(),
                streamed: false,
                error: None,
                served_model: Some(self.model.clone()),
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
                self.finish(Some((0, 0)), "not_sent");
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
            request.native_body(&[]).unwrap()["parameters"],
            json!({"size":"1024*1024","n":1})
        );
        request.size = Some("2048x2048".into());
        assert_eq!(
            request.native_body(&[]).unwrap()["parameters"]["size"],
            "2048*2048"
        );
        request.size = None;
        request.n = Some(2);
        assert!(request.native_body(&[]).is_err());
    }

    #[test]
    fn edit_forwards_reference_images_and_checks_both_meter_counts() {
        let request = ImageRequest {
            model: MODEL.into(),
            prompt: "Change the color".into(),
            n: None,
            size: Some(SIZE_2K.into()),
            response_format: None,
        };
        let reference = image_data_url(b"\x89PNG\r\n\x1a\nfixture").unwrap();
        let native = request
            .native_body(&[reference.clone(), reference.clone()])
            .unwrap();
        assert_eq!(
            native["input"]["messages"][0]["content"],
            json!([
                {"image":reference}, {"image":reference}, {"text":"Change the color"}
            ])
        );
        assert!(image_data_url(b"not image").is_err());
        let mut response = json!({"usage": {"output_width":2048,"output_height":2048,
            "input_image_count":2,"input_image_type":"qima_input_2k",
            "output_image_count":1,"output_image_type":"qima_output_2k"}});
        assert_eq!(measured_counts(&response, true, 2), Some((2, 1)));
        assert_eq!(measured_counts(&response, true, 3), None);
        response["usage"]["input_image_type"] = json!("qima_input_1k");
        assert_eq!(measured_counts(&response, true, 2), None);
    }

    #[test]
    fn only_verified_1k_usage_is_billed() {
        let mut response = json!({"usage":{"output_image_count":1,"output_width":1024,
            "output_height":1024,"output_image_type":"qima_output_1k","input_image_count":0}});
        assert_eq!(measured_counts(&response, false, 0), Some((0, 1)));
        response["usage"]["output_image_count"] = json!(2);
        assert_eq!(measured_counts(&response, false, 0), None);
        assert_eq!(measured_counts(&json!({}), false, 0), None);
    }
}
