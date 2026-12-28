//! 路由层。按本机实际用量取舍（见 `docs/02-按需功能清单.md`），只留真在跑的端点。
//!
//! **对外只做四个端点。** 3 天 10 万次请求里：向量 86%、对话 14%，
//! 其余 41 个端点一次都没被调用过，一律不做。

pub mod passthrough_admin;
pub mod passthrough_probe;
pub mod operations;
pub mod operations_tokens;
pub mod providers;
pub mod accounts;
pub mod account_overview;
pub mod managed_users;
pub mod oauth;
pub mod network;
pub mod identity;
pub mod billing;
mod pricing_options;
pub(crate) mod model_limits;
mod model_specifications;
pub mod audio;
pub mod images;
mod openai_images;
pub mod admin;
pub mod model_routing;
pub mod proxy;
pub mod status;
pub mod web;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;

/// 接口错误。响应体形状沿用现网 FreeLLMAPI 的 `{"error":{"message":…}}`，
/// 客户端那边不用改解析。
#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub message: String,
    /// 机器可读的类型标识，面板按它分支。
    pub kind: &'static str,
    pub code: Option<&'static str>,
}

impl ApiError {
    pub fn new(status: StatusCode, kind: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            kind,
            code: None,
            message: message.into(),
        }
    }

    pub fn with_code(mut self, code: &'static str) -> Self {
        self.code = Some(code);
        self
    }

    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "invalid_request_error", message)
    }

    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self::new(StatusCode::UNAUTHORIZED, "unauthorized", message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, "not_found", message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, "internal_error", message)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let mut error = serde_json::json!({"message": self.message, "type": self.kind});
        if let Some(code) = self.code {
            error["code"] = serde_json::json!(code);
        }
        (
            self.status,
            Json(serde_json::json!({"error": error})),
        )
            .into_response()
    }
}

impl From<crate::db::DbError> for ApiError {
    fn from(e: crate::db::DbError) -> Self {
        match e {
            crate::db::DbError::Sqlite(err) => {
                tracing::error!("internal database error: {err}");
                Self::internal("内部存储错误")
            }
            crate::db::DbError::Other(msg) => Self::internal(msg),
        }
    }
}

impl From<crate::crypto::CryptoError> for ApiError {
    fn from(e: crate::crypto::CryptoError) -> Self {
        tracing::error!("internal crypto error: {e}");
        Self::internal("内部加密错误")
    }
}

/// 客户端 IP。优先取反代填的转发头（对外入口是雷池 → Cloudflare，直连 IP 没意义）。
/// 若配置了 `TOKENGO_TRUSTED_PROXIES`（逗号分隔的 IP 列表），仅在直连 `peer` 命中可信代理时采信转发头，否则直接返回 `peer`。
pub fn client_ip(headers: &axum::http::HeaderMap) -> Option<String> {
    for h in ["x-forwarded-for", "x-real-ip"] {
        if let Some(v) = headers.get(h).and_then(|v| v.to_str().ok()) {
            if let Some(first) = v.split(',').next() {
                if !first.trim().is_empty() {
                    return Some(first.trim().to_string());
                }
            }
        }
    }
    None
}

pub fn client_ip_with_peer(
    headers: &axum::http::HeaderMap,
    peer: Option<std::net::SocketAddr>,
) -> Option<String> {
    let peer_ip = peer.map(|p| p.ip().to_string());
    if let Ok(raw) = std::env::var("TOKENGO_TRUSTED_PROXIES") {
        let trusted: Vec<&str> = raw
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if !trusted.is_empty() {
            let is_trusted = peer_ip
                .as_deref()
                .is_some_and(|ip| trusted.iter().any(|t| *t == ip));
            if !is_trusted {
                return peer_ip;
            }
        }
    }
    client_ip(headers).or(peer_ip)
}

/// 在阻塞线程池上使用独立只读 WAL 快照执行重查询，避免占用 Tokio worker 或阻塞写连接锁。
/// 内存库（测试环境 `:memory:`）自动回退到共享连接。
pub async fn read_db<T: Send + 'static>(
    state: &crate::SharedState,
    f: impl FnOnce(&rusqlite::Connection) -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    let state = state.clone();
    tokio::task::spawn_blocking(move || {
        if state.cfg.db_path == std::path::Path::new(":memory:") {
            return f(&state.conn());
        }
        let conn = rusqlite::Connection::open_with_flags(
            &state.cfg.db_path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(crate::db::DbError::from)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))
            .map_err(crate::db::DbError::from)?;
        conn.execute_batch("BEGIN DEFERRED")
            .map_err(crate::db::DbError::from)?;
        let res = f(&conn);
        let _ = conn.execute_batch("COMMIT");
        res
    })
    .await
    .map_err(|_| ApiError::internal("读取任务执行失败"))?
}

/// 暂未实现端点的统一响应：明确说"还没做"，并标出属于哪个阶段。
/// 阶段推进时逐个替换掉，最终应该只剩 0 个调用点。
pub fn unbuilt(stage: u8, route: &str) -> Response {
    (
        StatusCode::NOT_IMPLEMENTED,
        Json(serde_json::json!({
            "error": {
                "message": format!("{route} 尚未实现（计划在阶段 {stage}）"),
                "type": "not_implemented",
                "stage": stage,
            }
        })),
    )
        .into_response()
}

pub mod virtual_models;

pub mod shared_virtual_models;

pub mod provider_diagnostics;

#[cfg(test)]
mod audit_fix_tests {
    use super::*;
    use std::net::{IpAddr, Ipv4Addr, SocketAddr};

    #[test]
    fn sqlite_error_is_sanitized_while_other_is_preserved() {
        let sqlite_err = ApiError::from(crate::db::DbError::Sqlite(rusqlite::Error::InvalidQuery));
        assert_eq!(sqlite_err.status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(sqlite_err.message, "内部存储错误");

        let domain_err = ApiError::from(crate::db::DbError::Other("来源不存在".into()));
        assert_eq!(domain_err.message, "来源不存在");
    }

    #[test]
    fn client_ip_with_peer_respects_trusted_proxies() {
        let mut headers = axum::http::HeaderMap::new();
        headers.insert("x-forwarded-for", "203.0.113.9".parse().unwrap());
        let untrusted = Some(SocketAddr::new(IpAddr::V4(Ipv4Addr::new(198, 51, 100, 7)), 4321));
        let trusted = Some(SocketAddr::new(IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)), 4321));

        std::env::set_var("TOKENGO_TRUSTED_PROXIES", "127.0.0.1,10.0.0.2");
        assert_eq!(client_ip_with_peer(&headers, untrusted).as_deref(), Some("198.51.100.7"));
        assert_eq!(client_ip_with_peer(&headers, trusted).as_deref(), Some("203.0.113.9"));
        std::env::remove_var("TOKENGO_TRUSTED_PROXIES");

        assert_eq!(client_ip_with_peer(&headers, untrusted).as_deref(), Some("203.0.113.9"));
    }
}
