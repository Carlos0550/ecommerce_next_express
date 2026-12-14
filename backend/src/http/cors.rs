use axum::extract::{Request, State};
use axum::http::header::{
    ACCESS_CONTROL_ALLOW_CREDENTIALS, ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS,
    ACCESS_CONTROL_ALLOW_ORIGIN, CONTENT_LENGTH, ORIGIN, VARY,
};
use axum::http::{HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::error::AppError;
use crate::state::AppState;

const ALLOWED_METHODS: &str = "GET,POST,PUT,PATCH,DELETE,OPTIONS";
const ALLOWED_HEADERS: &str = "Content-Type,Authorization";
const MSG_NOT_CONFIGURED: &str = "CORS: ALLOWED_ORIGINS debe configurarse en producción";
const MSG_NOT_ALLOWED: &str = "CORS: Origen no permitido";

fn evaluate(origin: &str, production: bool, allowed: &[String]) -> Result<(), &'static str> {
    if production && allowed.is_empty() {
        return Err(MSG_NOT_CONFIGURED);
    }
    if allowed.iter().any(|o| o == origin) {
        return Ok(());
    }
    if !production && (origin.contains("localhost") || origin.contains("127.0.0.1")) {
        return Ok(());
    }
    Err(MSG_NOT_ALLOWED)
}

pub async fn cors(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let production = state.config.is_production;
    let origin = req
        .headers()
        .get(ORIGIN)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);

    if let Some(origin) = origin.as_deref()
        && let Err(reason) = evaluate(origin, production, &state.config.allowed_origins)
    {
        tracing::warn!(origin = %origin, "{reason}");
        let message = if production {
            "Origen no permitido"
        } else {
            reason
        };
        return AppError::new(StatusCode::FORBIDDEN, "cors_not_allowed", message).into_response();
    }

    let preflight = req.method() == Method::OPTIONS;
    let mut response = if preflight {
        let mut response = Response::new(axum::body::Body::empty());
        *response.status_mut() = StatusCode::NO_CONTENT;
        let headers = response.headers_mut();
        headers.insert(
            ACCESS_CONTROL_ALLOW_METHODS,
            HeaderValue::from_static(ALLOWED_METHODS),
        );
        headers.insert(
            ACCESS_CONTROL_ALLOW_HEADERS,
            HeaderValue::from_static(ALLOWED_HEADERS),
        );
        headers.insert(CONTENT_LENGTH, HeaderValue::from_static("0"));
        response
    } else {
        next.run(req).await
    };

    let headers = response.headers_mut();
    if let Some(origin) = origin.as_deref()
        && let Ok(value) = HeaderValue::from_str(origin)
    {
        headers.insert(ACCESS_CONTROL_ALLOW_ORIGIN, value);
    }
    headers.append(VARY, HeaderValue::from_static("Origin"));
    headers.insert(
        ACCESS_CONTROL_ALLOW_CREDENTIALS,
        HeaderValue::from_static("true"),
    );
    response
}
