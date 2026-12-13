use axum::extract::{FromRequest, Multipart, Request};
use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};

use crate::error::AppError;
use crate::http::Json;
use crate::state::AppState;

pub const MAX_BODY_BYTES: usize = 40 * 1024 * 1024;

const MAX_IMAGE_BYTES: usize = 30 * 1024 * 1024;
const MAX_FIELD_BYTES: usize = 1024 * 1024;
const ALLOWED_EXTENSIONS: [&str; 5] = [".jpg", ".jpeg", ".png", ".gif", ".webp"];
const ALLOWED_MIME: [&str; 4] = ["image/jpeg", "image/png", "image/webp", "image/gif"];

pub enum UploadError {
    App(AppError),
    Raw(StatusCode, Value),
}

impl From<AppError> for UploadError {
    fn from(error: AppError) -> Self {
        UploadError::App(error)
    }
}

impl From<sqlx::Error> for UploadError {
    fn from(error: sqlx::Error) -> Self {
        UploadError::App(error.into())
    }
}

impl IntoResponse for UploadError {
    fn into_response(self) -> Response {
        match self {
            UploadError::App(error) => error.into_response(),
            UploadError::Raw(status, body) => (status, Json(body)).into_response(),
        }
    }
}

fn multer_error(error: &str, message: &str) -> UploadError {
    UploadError::Raw(
        StatusCode::BAD_REQUEST,
        json!({ "error": error, "message": message }),
    )
}

fn unexpected_field() -> UploadError {
    multer_error("Error al subir imagen", "Unexpected field")
}

fn invalid_format(message: &str) -> UploadError {
    multer_error("Formato inválido", message)
}

fn stream_error(error: impl std::fmt::Display) -> UploadError {
    UploadError::App(AppError::internal(error.to_string()))
}

fn base_name(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or(name)
}

fn extension(name: &str) -> String {
    match name.rfind('.') {
        Some(index) if index > 0 => name[index..].to_ascii_lowercase(),
        _ => String::new(),
    }
}

pub struct Upload {
    pub original_name: String,
    pub content_type: String,
    pub bytes: Vec<u8>,
}

#[derive(Default)]
pub struct Parsed {
    pub file: Option<Upload>,
    pub fields: Vec<(String, String)>,
}

impl Parsed {
    pub fn field(&self, name: &str) -> Vec<&str> {
        self.fields
            .iter()
            .filter(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
            .collect()
    }
}

fn is_multipart(req: &Request) -> bool {
    req.headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.to_ascii_lowercase().starts_with("multipart/"))
}

pub async fn read_upload(
    state: &AppState,
    req: Request,
    file_field: &str,
    text_fields: &[&str],
) -> Result<Parsed, UploadError> {
    let mut many = read_uploads(state, req, file_field, 1, text_fields).await?;
    Ok(Parsed {
        file: many.files.pop(),
        fields: many.fields,
    })
}

#[derive(Default)]
pub struct ParsedMany {
    pub files: Vec<Upload>,
    pub fields: Vec<(String, String)>,
}

pub fn is_multipart_request(req: &Request) -> bool {
    is_multipart(req)
}

pub async fn read_uploads(
    state: &AppState,
    req: Request,
    file_field: &str,
    max_files: usize,
    text_fields: &[&str],
) -> Result<ParsedMany, UploadError> {
    if !is_multipart(&req) {
        return Ok(ParsedMany::default());
    }
    let mut multipart = Multipart::from_request(req, state)
        .await
        .map_err(stream_error)?;
    let mut parsed = ParsedMany::default();

    while let Some(mut field) = multipart.next_field().await.map_err(stream_error)? {
        let file_name = field.file_name().map(|name| base_name(name).to_string());
        match file_name {
            None => {
                let wanted = field
                    .name()
                    .filter(|name| text_fields.contains(name))
                    .map(str::to_string);
                let mut collected: Vec<u8> = Vec::new();
                let mut size = 0usize;
                while let Some(chunk) = field.chunk().await.map_err(stream_error)? {
                    size += chunk.len();
                    if size > MAX_FIELD_BYTES {
                        return Err(multer_error(
                            "Error al subir imagen",
                            "Field value too long",
                        ));
                    }
                    if wanted.is_some() {
                        collected.extend_from_slice(&chunk);
                    }
                }
                if let Some(name) = wanted {
                    parsed
                        .fields
                        .push((name, String::from_utf8_lossy(&collected).into_owned()));
                }
            }
            Some(name) if name.is_empty() => {
                while field.chunk().await.map_err(stream_error)?.is_some() {}
            }
            Some(name) => {
                if field.name() != Some(file_field) || parsed.files.len() >= max_files {
                    return Err(unexpected_field());
                }
                let content_type = field.content_type().unwrap_or("text/plain").to_string();
                if !content_type.starts_with("image/") {
                    return Err(invalid_format("Solo se permiten archivos de imagen"));
                }
                if !ALLOWED_EXTENSIONS.contains(&extension(&name).as_str()) {
                    return Err(invalid_format(
                        "Formato de imagen no permitido. Use: .jpg, .jpeg, .png, .gif, .webp",
                    ));
                }
                let mut bytes = Vec::new();
                while let Some(chunk) = field.chunk().await.map_err(stream_error)? {
                    if bytes.len() + chunk.len() > MAX_IMAGE_BYTES {
                        return Err(multer_error(
                            "Imagen demasiado grande",
                            "El tamaño de la imagen excede el límite de 30MB",
                        ));
                    }
                    bytes.extend_from_slice(&chunk);
                }
                parsed.files.push(Upload {
                    original_name: name,
                    content_type,
                    bytes,
                });
            }
        }
    }
    Ok(parsed)
}

fn invalid_file_type(message: &str) -> UploadError {
    UploadError::Raw(
        StatusCode::BAD_REQUEST,
        json!({ "ok": false, "error": "invalid_file_type", "message": message }),
    )
}

pub fn check_magic_bytes(upload: &Upload) -> Result<(), UploadError> {
    let detected = infer::get(&upload.bytes).map(|kind| kind.mime_type());
    if detected.is_some_and(|mime| ALLOWED_MIME.contains(&mime)) {
        Ok(())
    } else {
        Err(invalid_file_type(
            "El contenido del archivo no coincide con un formato de imagen permitido",
        ))
    }
}
