use axum::{
    Json, Router,
    body::{Body, Bytes, to_bytes},
    http::{Request, StatusCode},
    routing::post,
};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokengo_server::{AppState, Config, SharedState, app, db};
use tower::ServiceExt;

const MODEL: &str = "local-image";
const UPSTREAM_MODEL: &str = "omni/image-fixture";
const PIXEL: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAACklEQVR4nGNgAAIAAAUAAXpeqz8AAAAASUVORK5CYII=";

async fn request(
    state: &SharedState,
    method: &str,
    path: &str,
    key: Option<&str>,
    content_type: &str,
    body: impl Into<Body>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", content_type);
    if let Some(key) = key {
        builder = builder.header("authorization", format!("Bearer {key}"));
    }
    let response = app(state.clone())
        .oneshot(builder.body(body.into()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    (
        status,
        serde_json::from_slice(&to_bytes(response.into_body(), 1 << 20).await.unwrap()).unwrap(),
    )
}

#[tokio::test]
async fn standard_images_forward_json_and_multipart_and_meter_actual_results() {
    let capture = Arc::new(Mutex::new(Vec::new()));
    let generation = capture.clone();
    let editing = capture.clone();
    let mock=Router::new()
        .route("/prefix/v1/images/generations",post(move |headers:axum::http::HeaderMap,body:Bytes| {
            let seen=generation.clone();
            async move {
                let body:Value=serde_json::from_slice(&body).unwrap();
                seen.lock().unwrap().push((headers.get("authorization").unwrap().to_str().unwrap().to_owned(),body.to_string()));
                if body["prompt"]=="malformed" {
                    return Json(json!({"data":[{}]}));
                }
                Json(json!({"created":42,"data":[{"b64_json":PIXEL}],"usage":{"total_tokens":23}}))
            }
        }))
        .route("/prefix/v1/images/edits",post(move |headers:axum::http::HeaderMap,multipart:axum::extract::Multipart| {
            let seen=editing.clone();
            async move {
                let mut multipart=multipart;
                let mut fields=Vec::new();
                while let Some(field)=multipart.next_field().await.unwrap() {
                    let name=field.name().unwrap().to_owned();
                    let payload=field.bytes().await.unwrap();
                    fields.push(json!([name,String::from_utf8(payload.to_vec()).unwrap()]));
                }
                seen.lock().unwrap().push((headers.get("authorization").unwrap().to_str().unwrap().to_owned(),json!(fields).to_string()));
                Json(json!({"data":[{"url":"https://images.invalid/example.png"}]}))
            }
        }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/prefix/v1", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        axum::serve(listener, mock).await.unwrap();
    });
    let dir = std::env::temp_dir().join(format!("tokengo-image-openai-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let state = AppState::init(Config {
        db_path: dir.join("db"),
        master_key_path: dir.join("master").to_string_lossy().into_owned(),
        ..Default::default()
    })
    .unwrap();
    let (channel, key, admin) = {
        let conn = state.conn();
        let channel = db::channels::create(
            &conn,
            &db::channels::NewChannel {
                name: "Omni fixture".into(),
                base_url: url,
                enabled: true,
                unwrap_envelope: false,
                max_concurrent: 1,
            },
        )
        .unwrap();
        db::channels::set_secret(&conn, &state.secrets, channel, "upstream-only").unwrap();
        db::channels::set_models(
            &conn,
            channel,
            &[db::channels::ModelMapping::new(
                MODEL,
                Some(UPSTREAM_MODEL.into()),
                false,
            )],
        )
        .unwrap();
        db::kinds::set(&conn, MODEL, tokengo_shared::ModelKind::Image).unwrap();
        db::provider_pool::backfill(&conn, &state.secrets).unwrap();
        let (_, key) = db::identity::create_key(
            &conn,
            1,
            "fixture gateway key",
            &Default::default(),
            None,
            None,
        )
        .unwrap();
        let admin = db::sessions::create_session(&conn, None).unwrap();
        (channel.0, key, admin)
    };
    let input = json!({"model":MODEL,"prompt":"draw","size":"1024x1536","quality":"medium","n":2});
    let path = "/v1/images/generations";
    let cfg_path = format!("/api/image-upstream/{channel}");
    assert_eq!(
        request(
            &state,
            "POST",
            path,
            Some(&key),
            "application/json",
            input.to_string()
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        request(
            &state,
            "PUT",
            &cfg_path,
            Some(&key),
            "application/json",
            r#"{"generations":true,"edits":true}"#
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        request(
            &state,
            "PUT",
            &cfg_path,
            Some(&admin),
            "application/json",
            r#"{"generations":true,"edits":true}"#
        )
        .await
        .0,
        StatusCode::OK
    );
    let (status, reply) = request(
        &state,
        "POST",
        path,
        Some(&key),
        "application/json",
        input.to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reply}");
    assert_eq!(reply["data"][0]["b64_json"], PIXEL);
    assert_eq!(reply["usage"]["total_tokens"], 23);

    {
        let conn = state.conn();
        db::billing::create_unit_price(
            &conn,
            &db::billing::UnitPrice {
                id: 0,
                channel_id: channel,
                model: MODEL.into(),
                currency: "CNY".into(),
                unit: "image".into(),
                micro_per_unit: 15000,
                max_quantity_milli: 1000,
            },
            "fixture",
        )
        .unwrap();
    }
    let boundary = "fixture-image-boundary";
    let mut body = String::new();
    for (name, value) in [("model", MODEL), ("prompt", "edit it"), ("quality", "high")] {
        body.push_str(&format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
        ));
    }
    for (name, data) in [("image[]", "original"), ("mask", "mask-contents")] {
        body.push_str(&format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"fixture.png\"\r\nContent-Type: image/png\r\n\r\n{data}\r\n"));
    }
    body.push_str(&format!("--{boundary}--\r\n"));
    let (status, reply) = request(
        &state,
        "POST",
        "/v1/images/edits",
        Some(&key),
        &format!("multipart/form-data; boundary={boundary}"),
        body,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{reply}");
    assert_eq!(
        reply["data"][0]["url"],
        "https://images.invalid/example.png"
    );
    let (status, _) = request(
        &state,
        "POST",
        path,
        Some(&key),
        "application/json",
        json!({"model":MODEL,"prompt":"malformed"}).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);

    {
        let observed = capture.lock().unwrap();
        assert_eq!(observed.len(), 3);
        assert!(
            observed
                .iter()
                .all(|(authorization, _)| authorization == "Bearer upstream-only")
        );
        let received: Value = serde_json::from_str(&observed[0].1).unwrap();
        assert_eq!(
            received,
            json!({"model":UPSTREAM_MODEL,"prompt":"draw","size":"1024x1536","quality":"medium","n":2})
        );
        let received: Value = serde_json::from_str(&observed[1].1).unwrap();
        assert_eq!(
            received,
            json!([
                ["model", UPSTREAM_MODEL],
                ["prompt", "edit it"],
                ["quality", "high"],
                ["image[]", "original"],
                ["mask", "mask-contents"]
            ])
        );
        let conn = state.conn();
        let mut statement=conn.prepare("SELECT quantity_milli, debit_micro, usage_certainty FROM billing_ledger WHERE channel_id=?1 ORDER BY id").unwrap();
        let ledger = statement
            .query_map([channel], |row| {
                Ok((
                    row.get::<_, Option<i64>>(0)?,
                    row.get::<_, Option<i64>>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(
            ledger,
            vec![
                (Some(1000), None, "unpriced".into()),
                (Some(1000), Some(15000), "measured".into()),
                (None, None, "unknown".into())
            ]
        );
    }
    // Reject the update *after* reservation. Bound the wait from a different
    // thread so a synchronous mutex regression cannot hang the test executor.
    state.conn().execute_batch("CREATE TEMP TRIGGER reject_image_snapshot BEFORE UPDATE OF source_snapshot ON billing_ledger BEGIN SELECT RAISE(ABORT,'snapshot failure'); END;").unwrap();
    let worker = state.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let (status, _) = runtime.block_on(request(
            &worker, "POST", path, Some(&key), "application/json", input.to_string(),
        ));
        let pending: i64 = worker.conn().query_row(
            "SELECT count(*) FROM billing_ledger WHERE status='reserved'", [], |r| r.get(0),
        ).unwrap();
        tx.send((status, pending)).unwrap();
    });
    let (status, pending) = rx.recv_timeout(Duration::from_secs(5))
        .expect("failed image setup must release the database lock before settlement");
    thread.join().unwrap();
    assert!(status.is_server_error(), "{status}");
    assert_eq!(pending, 0);
    assert_eq!(capture.lock().unwrap().len(), 3, "not sent upstream");
    task.abort();
    drop(state);
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn image_timeout_override_is_validated_and_isolated_to_one_channel() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        let mock = Router::new().route(
            "/v1/images/generations",
            post(|| async {
                tokio::time::sleep(Duration::from_millis(1500)).await;
                Json(json!({"data":[{"b64_json":PIXEL}]}))
            }),
        );
        axum::serve(listener, mock).await.unwrap();
    });
    let dir = std::env::temp_dir().join(format!("tokengo-image-timeout-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let state = AppState::init(Config {
        db_path: dir.join("db"),
        master_key_path: dir.join("master").to_string_lossy().into_owned(),
        ..Default::default()
    })
    .unwrap();
    let (overridden, legacy, key, admin) = {
        let conn = state.conn();
        let create_source = |name: &str| {
            let channel = db::channels::create(
                &conn,
                &db::channels::NewChannel {
                    name: name.into(),
                    base_url: url.clone(),
                    enabled: true,
                    unwrap_envelope: false,
                    max_concurrent: 1,
                },
            )
            .unwrap();
            db::channels::set_models(
                &conn,
                channel,
                &[db::channels::ModelMapping::new(name, None, false)],
            )
            .unwrap();
            channel.0
        };
        let overridden = create_source("timeout-override");
        let legacy = create_source("timeout-legacy");
        let (_, key) = db::identity::create_key(
            &conn,
            1,
            "fixture gateway key",
            &Default::default(),
            None,
            None,
        )
        .unwrap();
        let admin = db::sessions::create_session(&conn, None).unwrap();
        (overridden, legacy, key, admin)
    };
    let config_path = |channel| format!("/api/image-upstream/{channel}");
    for (id, config) in [
        (overridden, json!({"generations":true,"edits":false,"timeout_seconds":1})),
        (legacy, json!({"generations":true,"edits":false})),
    ] {
        let path = config_path(id);
        let (status, body) = request(
            &state, "PUT", &path, Some(&admin), "application/json", config.to_string(),
        ).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body, config);
    }
    for invalid in [0, 901] {
        let (status, _) = request(
            &state,
            "PUT",
            &config_path(overridden),
            Some(&admin),
            "application/json",
            json!({"generations":true,"edits":false,"timeout_seconds":invalid}).to_string(),
        ).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let (status, config) = request(
        &state,
        "GET",
        &config_path(overridden),
        Some(&admin),
        "application/json",
        Body::empty(),
    ).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(config["timeout_seconds"], 1);
    for (model, expected) in [
        ("timeout-override", StatusCode::BAD_GATEWAY),
        ("timeout-legacy", StatusCode::OK),
    ] {
        let (status, body) = request(
            &state,
            "POST",
            "/v1/images/generations",
            Some(&key),
            "application/json",
            json!({"model":model,"prompt":"draw"}).to_string(),
        ).await;
        assert_eq!(status, expected, "{model}: {body}");
    }
    task.abort();
    drop(state);
    std::fs::remove_dir_all(dir).unwrap();
}
