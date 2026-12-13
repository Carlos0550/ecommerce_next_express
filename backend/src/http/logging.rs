use std::time::Instant;

use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::Response;

use super::client_ip::client_ip;
use super::request_id::X_REQUEST_ID;
use crate::state::AppState;

pub async fn log_requests(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let started = Instant::now();
    let method = req.method().to_string();
    let url = req
        .uri()
        .path_and_query()
        .map(|pq| pq.as_str().to_string())
        .unwrap_or_else(|| req.uri().path().to_string());
    let request_id = req
        .headers()
        .get(&X_REQUEST_ID)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let ip = client_ip(req.headers(), req.extensions(), state.config.trust_proxy);

    let response = next.run(req).await;

    let status = response.status().as_u16();
    let duration_ms = started.elapsed().as_millis() as u64;
    let message = format!("{method} {url} {status}");

    if status >= 500 {
        tracing::error!(requestId = %request_id, method = %method, url = %url, status, durationMs = duration_ms, ip = %ip, "{message}");
    } else if status >= 400 {
        tracing::warn!(requestId = %request_id, method = %method, url = %url, status, durationMs = duration_ms, ip = %ip, "{message}");
    } else {
        tracing::info!(requestId = %request_id, method = %method, url = %url, status, durationMs = duration_ms, ip = %ip, "{message}");
    }

    response
}
