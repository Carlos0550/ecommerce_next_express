use axum::body::Body;
use axum::extract::{FromRequest, Request};
use axum::http::header::{CONTENT_LENGTH, CONTENT_TYPE, TRANSFER_ENCODING};
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use http_body_util::BodyExt;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::error::AppError;

pub const BODY_LIMIT: usize = 100 * 1024;

#[derive(Debug, Clone, Copy, Default)]
pub struct Json<T>(pub T);

fn invalid_json() -> AppError {
    AppError::bad_request("invalid_json", "JSON inválido")
}

fn payload_too_large() -> AppError {
    AppError::new(
        StatusCode::PAYLOAD_TOO_LARGE,
        "payload_too_large",
        "El cuerpo supera el límite permitido",
    )
}

fn is_json_content_type(req: &Request) -> bool {
    req.headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| {
            v.split(';')
                .next()
                .unwrap_or("")
                .trim()
                .eq_ignore_ascii_case("application/json")
        })
        .unwrap_or(false)
}

pub async fn read_limited(body: Body, limit: usize) -> Result<Vec<u8>, AppError> {
    let mut body = body;
    let mut buffer: Vec<u8> = Vec::new();
    while let Some(frame) = body.frame().await {
        let frame = frame.map_err(|_| invalid_json())?;
        if let Ok(data) = frame.into_data() {
            if buffer.len() + data.len() > limit {
                return Err(payload_too_large());
            }
            buffer.extend_from_slice(&data);
        }
    }
    Ok(buffer)
}

impl<S, T> FromRequest<S> for Json<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = AppError;

    async fn from_request(req: Request, _state: &S) -> Result<Self, Self::Rejection> {
        let declared = req
            .headers()
            .get(CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<usize>().ok());
        if declared.is_some_and(|length| length > BODY_LIMIT) {
            return Err(payload_too_large());
        }
        if !is_json_content_type(&req) {
            return Err(invalid_json());
        }

        let bytes = read_limited(req.into_body(), BODY_LIMIT).await?;
        let first = bytes
            .iter()
            .copied()
            .find(|b| !b.is_ascii_whitespace())
            .ok_or_else(invalid_json)?;
        if first != b'{' && first != b'[' {
            return Err(invalid_json());
        }

        let mut deserializer = serde_json::Deserializer::from_slice(&bytes);
        match serde_path_to_error::deserialize::<_, T>(&mut deserializer) {
            Ok(value) => Ok(Json(value)),
            Err(error) => {
                let path = error.path().to_string();
                let inner = error.into_inner();
                if inner.is_data() {
                    let path = if path == "." { String::new() } else { path };
                    Err(
                        AppError::bad_request("validation_error", "Datos de entrada inválidos")
                            .with_details(json!([{
                                "path": path,
                                "message": inner.to_string(),
                                "code": "invalid_type",
                            }])),
                    )
                } else {
                    Err(invalid_json())
                }
            }
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct OptionalJson(pub Option<Value>);

impl<S> FromRequest<S> for OptionalJson
where
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request(req: Request, _state: &S) -> Result<Self, Self::Rejection> {
        let declared = req
            .headers()
            .get(CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<usize>().ok());
        if declared.is_some_and(|length| length > BODY_LIMIT) {
            return Err(payload_too_large());
        }
        if !is_json_content_type(&req) {
            return Ok(OptionalJson(None));
        }
        let has_body = req.headers().contains_key(CONTENT_LENGTH)
            || req.headers().contains_key(TRANSFER_ENCODING);

        let bytes = read_limited(req.into_body(), BODY_LIMIT).await?;
        if bytes.is_empty() {
            return Ok(OptionalJson(has_body.then(|| json!({}))));
        }
        let first = bytes
            .iter()
            .copied()
            .find(|b| !b.is_ascii_whitespace())
            .ok_or_else(invalid_json)?;
        if first != b'{' && first != b'[' {
            return Err(invalid_json());
        }
        let value = serde_json::from_slice::<Value>(&bytes).map_err(|_| invalid_json())?;
        Ok(OptionalJson(Some(value)))
    }
}

impl<T: Serialize> IntoResponse for Json<T> {
    fn into_response(self) -> Response {
        match serde_json::to_vec(&self.0) {
            Ok(bytes) => {
                let mut response = Response::new(Body::from(bytes));
                response.headers_mut().insert(
                    CONTENT_TYPE,
                    HeaderValue::from_static("application/json; charset=utf-8"),
                );
                response
            }
            Err(error) => AppError::internal(error.to_string()).into_response(),
        }
    }
}
