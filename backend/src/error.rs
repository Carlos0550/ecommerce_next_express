use std::ops::Deref;

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::{Map, Value, json};

#[derive(Debug, Clone)]
pub struct ErrorData {
    pub status: StatusCode,
    pub code: String,
    pub message: String,
    pub details: Option<Value>,
    pub expose: bool,
    internal: bool,
}

#[derive(Debug, Clone)]
pub struct AppError(Box<ErrorData>);

impl Deref for AppError {
    type Target = ErrorData;

    fn deref(&self) -> &ErrorData {
        &self.0
    }
}

impl AppError {
    pub fn new(status: StatusCode, code: impl Into<String>, message: impl Into<String>) -> Self {
        AppError(Box::new(ErrorData {
            status,
            code: code.into(),
            message: message.into(),
            details: None,
            expose: status.as_u16() < 500,
            internal: false,
        }))
    }

    pub fn bad_request(code: impl Into<String>, message: impl Into<String>) -> Self {
        AppError::new(StatusCode::BAD_REQUEST, code, message)
    }

    pub fn unauthorized(code: impl Into<String>, message: impl Into<String>) -> Self {
        AppError::new(StatusCode::UNAUTHORIZED, code, message)
    }

    pub fn forbidden(code: impl Into<String>, message: impl Into<String>) -> Self {
        AppError::new(StatusCode::FORBIDDEN, code, message)
    }

    pub fn not_found(code: impl Into<String>, message: impl Into<String>) -> Self {
        AppError::new(StatusCode::NOT_FOUND, code, message)
    }

    pub fn conflict(code: impl Into<String>, message: impl Into<String>) -> Self {
        AppError::new(StatusCode::CONFLICT, code, message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        AppError(Box::new(ErrorData {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            code: "internal_error".to_string(),
            message: message.into(),
            details: None,
            expose: false,
            internal: true,
        }))
    }

    pub fn with_details(mut self, details: Value) -> Self {
        self.0.details = Some(details);
        self
    }

    pub fn with_expose(mut self, expose: bool) -> Self {
        self.0.expose = expose;
        self
    }

    pub fn render(&self, request_id: Option<&str>, production: bool) -> Value {
        let message = if self.internal {
            if production {
                "Error interno del servidor".to_string()
            } else {
                self.message.clone()
            }
        } else if production && !self.expose {
            "Error en el procesamiento".to_string()
        } else {
            self.message.clone()
        };
        let mut body = Map::new();
        body.insert("ok".to_string(), Value::Bool(false));
        body.insert("error".to_string(), Value::String(self.code.clone()));
        body.insert("message".to_string(), Value::String(message));
        if let Some(details) = &self.details {
            body.insert("details".to_string(), details.clone());
        }
        if let Some(id) = request_id {
            body.insert("requestId".to_string(), Value::String(id.to_string()));
        }
        Value::Object(body)
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for AppError {}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let body = self.render(None, false);
        let mut response = (self.status, Json(body)).into_response();
        response.extensions_mut().insert(self);
        response
    }
}

impl From<sqlx::Error> for AppError {
    fn from(error: sqlx::Error) -> Self {
        match &error {
            sqlx::Error::RowNotFound => AppError::not_found("not_found", "Recurso no encontrado"),
            sqlx::Error::Database(db) => match db.code().as_deref() {
                Some("23505") => AppError::conflict("unique_violation", "Recurso duplicado"),
                Some("23503") => {
                    AppError::conflict("foreign_key_violation", "Violación de referencia")
                }
                _ => AppError::bad_request("database_error", "Error de base de datos"),
            },
            _ => AppError::internal(error.to_string()),
        }
    }
}

pub fn not_found_body(method: &str, original_url: &str) -> Value {
    json!({
        "ok": false,
        "error": "not_found",
        "message": format!("Ruta no encontrada: {method} {original_url}"),
    })
}
