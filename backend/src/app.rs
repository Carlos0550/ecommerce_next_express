use std::sync::Arc;

use axum::Router;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::middleware::{from_fn, from_fn_with_state};
use axum::response::{IntoResponse, Response};

use crate::error::not_found_body;
use crate::http::cors::cors;
use crate::http::error_render::render_errors;
use crate::http::json::Json;
use crate::http::logging::log_requests;
use crate::http::rate_limit::{RateLimitState, rate_limit};
use crate::http::request_id::request_id;
use crate::http::security_headers::security_headers;
use crate::routes;
use crate::state::AppState;

async fn not_found(req: Request) -> Response {
    let url = req
        .uri()
        .path_and_query()
        .map(|pq| pq.as_str())
        .unwrap_or_else(|| req.uri().path());
    let body = not_found_body(req.method().as_str(), url);
    (StatusCode::NOT_FOUND, Json(body)).into_response()
}

pub fn build_app(state: AppState) -> Router {
    let production = state.config.is_production;
    let limits = Arc::new(RateLimitState::new(state.config.trust_proxy));

    routes::router(production)
        .fallback(not_found)
        .method_not_allowed_fallback(not_found)
        .layer(from_fn_with_state(limits, rate_limit))
        .layer(from_fn_with_state(state.clone(), cors))
        .layer(from_fn_with_state(production, render_errors))
        .layer(from_fn_with_state(state.clone(), log_requests))
        .layer(from_fn(request_id))
        .layer(from_fn(security_headers))
        .with_state(state)
}
