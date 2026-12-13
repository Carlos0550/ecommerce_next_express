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
                Some("23503") | Some("23001") => {
                    AppError::conflict("foreign_key_violation", "Violación de referencia")
                }
                _ => AppError::bad_request("database_error", "Error de base de datos"),
            },
            _ => AppError::internal(error.to_string()),
        }
    }
}

impl AppError {
    pub fn missing_fields(fields: &[&str]) -> AppError {
        AppError::bad_request(
            "missing_fields",
            format!("Campos requeridos: {}", fields.join(", ")),
        )
        .with_details(json!({ "fields": fields }))
    }

    pub fn invalid_credentials() -> AppError {
        AppError::unauthorized("invalid_credentials", "Credenciales inválidas")
    }

    pub fn invalid_old_password() -> AppError {
        AppError::unauthorized("invalid_old_password", "La contraseña actual es incorrecta")
    }

    pub fn email_taken() -> AppError {
        AppError::conflict("email_already_registered", "El correo ya está registrado")
    }

    pub fn user_not_found() -> AppError {
        AppError::not_found("user_not_found", "Usuario no encontrado")
    }

    pub fn admin_registration_disabled() -> AppError {
        AppError::forbidden(
            "admin_registration_disabled",
            "El registro de administradores no está habilitado",
        )
    }

    pub fn invalid_email() -> AppError {
        AppError::bad_request("invalid_email", "Email inválido")
    }

    pub fn weak_password() -> AppError {
        AppError::bad_request(
            "weak_password",
            "La contraseña debe tener al menos 6 caracteres, una minúscula, una mayúscula y un número",
        )
    }

    pub fn invalid_reset_token() -> AppError {
        AppError::bad_request(
            "invalid_reset_token",
            "El link de recuperación no es válido o venció",
        )
    }

    pub fn image_upload_failed() -> AppError {
        AppError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "image_upload_failed",
            "Error al subir la imagen",
        )
    }

    pub fn signed_url_failed() -> AppError {
        AppError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "signed_url_failed",
            "Error al generar la URL firmada",
        )
    }

    pub fn database_validation() -> AppError {
        AppError::bad_request(
            "database_validation_error",
            "Datos inválidos para la base de datos",
        )
    }

    pub fn invalid_payload(details: Value) -> AppError {
        AppError::bad_request("invalid_payload", "Datos inválidos").with_details(details)
    }

    pub fn validation_issues(issues: Vec<Value>) -> AppError {
        AppError::bad_request("validation_error", "Datos de entrada inválidos")
            .with_details(Value::Array(issues))
    }
}

pub fn not_found_body(method: &str, original_url: &str) -> Value {
    json!({
        "ok": false,
        "error": "not_found",
        "message": format!("Ruta no encontrada: {method} {original_url}"),
    })
}
