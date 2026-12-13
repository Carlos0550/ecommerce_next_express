use std::time::{SystemTime, UNIX_EPOCH};

use axum::Router;
use axum::extract::{DefaultBodyLimit, FromRequest, Multipart, Request, State};
use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::{AssertSqlSafe, FromRow, Postgres, QueryBuilder};

use crate::auth::extract::AuthUser;
use crate::error::AppError;
use crate::http::Json;
use crate::state::AppState;

const MAX_IMAGE_BYTES: usize = 30 * 1024 * 1024;
const MAX_FIELD_BYTES: usize = 1024 * 1024;
const MAX_BODY_BYTES: usize = 40 * 1024 * 1024;
const ALLOWED_EXTENSIONS: [&str; 5] = [".jpg", ".jpeg", ".png", ".gif", ".webp"];
const ALLOWED_MIME: [&str; 4] = ["image/jpeg", "image/png", "image/webp", "image/gif"];

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/profile/me", get(me).put(update_me))
        .route(
            "/api/profile/avatar",
            post(avatar).layer(DefaultBodyLimit::max(MAX_BODY_BYTES)),
        )
}

#[derive(Serialize, FromRow)]
struct ProfileRecord {
    id: i32,
    email: String,
    name: String,
    profile_image: Option<String>,
    phone: Option<String>,
    shipping_street: Option<String>,
    shipping_postal_code: Option<String>,
    shipping_city: Option<String>,
    shipping_province: Option<String>,
}

const PROFILE_COLUMNS: &str = "id, email, name, profile_image, phone, shipping_street, shipping_postal_code, shipping_city, shipping_province";

async fn me(State(state): State<AppState>, user: AuthUser) -> Result<Json<Value>, AppError> {
    let sql = format!(r#"SELECT {PROFILE_COLUMNS} FROM "User" WHERE id = $1"#);
    let record: Option<ProfileRecord> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(user.id)
        .fetch_optional(&state.db)
        .await?;
    Ok(Json(json!({ "ok": true, "user": record })))
}

const PROFILE_FIELDS: [(&str, usize, Option<usize>); 6] = [
    ("name", 1, None),
    ("phone", 5, Some(20)),
    ("shipping_street", 1, None),
    ("shipping_postal_code", 3, Some(12)),
    ("shipping_city", 1, None),
    ("shipping_province", 1, None),
];

pub(crate) fn type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

pub(crate) fn issue(path: &str, message: String, code: &str) -> Value {
    json!({ "path": path, "message": message, "code": code })
}

fn validate_profile(body: &Value) -> Result<Vec<(&'static str, String)>, AppError> {
    let Some(map) = body.as_object() else {
        return Err(AppError::validation_issues(vec![issue(
            "",
            format!(
                "Invalid input: expected object, received {}",
                type_name(body)
            ),
            "invalid_type",
        )]));
    };
    let mut issues = Vec::new();
    let mut values = Vec::new();
    for (key, min, max) in PROFILE_FIELDS {
        let Some(value) = map.get(key) else {
            continue;
        };
        let Some(text) = value.as_str() else {
            issues.push(issue(
                key,
                format!(
                    "Invalid input: expected string, received {}",
                    type_name(value)
                ),
                "invalid_type",
            ));
            continue;
        };
        let length = text.encode_utf16().count();
        if length < min {
            issues.push(issue(
                key,
                format!("Too small: expected string to have >={min} characters"),
                "too_small",
            ));
        }
        if let Some(max) = max.filter(|max| length > *max) {
            issues.push(issue(
                key,
                format!("Too big: expected string to have <={max} characters"),
                "too_big",
            ));
        }
        values.push((key, text.to_string()));
    }
    if issues.is_empty() {
        Ok(values)
    } else {
        Err(AppError::validation_issues(issues))
    }
}

async fn update_me(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<Value>,
) -> Result<Json<Value>, AppError> {
    let values = validate_profile(&body)?;
    let mut builder = QueryBuilder::<Postgres>::new(r#"UPDATE "User" SET updated_at = now()"#);
    for (column, value) in &values {
        builder
            .push(", ")
            .push(*column)
            .push(" = ")
            .push_bind(value);
    }
    builder.push(" WHERE id = ").push_bind(user.id);
    builder.push(format!(" RETURNING {PROFILE_COLUMNS}"));
    let record: ProfileRecord = builder.build_query_as().fetch_one(&state.db).await?;
    Ok(Json(json!({ "ok": true, "user": record })))
}

enum AvatarError {
    App(AppError),
    Raw(StatusCode, Value),
}

impl From<AppError> for AvatarError {
    fn from(error: AppError) -> Self {
        AvatarError::App(error)
    }
}

impl From<sqlx::Error> for AvatarError {
    fn from(error: sqlx::Error) -> Self {
        AvatarError::App(error.into())
    }
}

impl IntoResponse for AvatarError {
    fn into_response(self) -> Response {
        match self {
            AvatarError::App(error) => error.into_response(),
            AvatarError::Raw(status, body) => (status, Json(body)).into_response(),
        }
    }
}

fn multer_error(error: &str, message: &str) -> AvatarError {
    AvatarError::Raw(
        StatusCode::BAD_REQUEST,
        json!({ "error": error, "message": message }),
    )
}

fn unexpected_field() -> AvatarError {
    multer_error("Error al subir imagen", "Unexpected field")
}

fn invalid_format(message: &str) -> AvatarError {
    multer_error("Formato inválido", message)
}

fn stream_error(error: impl std::fmt::Display) -> AvatarError {
    AvatarError::App(AppError::internal(error.to_string()))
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

struct Upload {
    original_name: String,
    content_type: String,
    bytes: Vec<u8>,
}

fn is_multipart(req: &Request) -> bool {
    req.headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.to_ascii_lowercase().starts_with("multipart/"))
}

async fn read_upload(state: &AppState, req: Request) -> Result<Option<Upload>, AvatarError> {
    if !is_multipart(&req) {
        return Ok(None);
    }
    let mut multipart = Multipart::from_request(req, state)
        .await
        .map_err(stream_error)?;
    let mut upload: Option<Upload> = None;

    while let Some(mut field) = multipart.next_field().await.map_err(stream_error)? {
        let file_name = field.file_name().map(|name| base_name(name).to_string());
        match file_name {
            None => {
                let mut size = 0usize;
                while let Some(chunk) = field.chunk().await.map_err(stream_error)? {
                    size += chunk.len();
                    if size > MAX_FIELD_BYTES {
                        return Err(multer_error(
                            "Error al subir imagen",
                            "Field value too long",
                        ));
                    }
                }
            }
            Some(name) if name.is_empty() => {
                while field.chunk().await.map_err(stream_error)?.is_some() {}
            }
            Some(name) => {
                if field.name() != Some("image") || upload.is_some() {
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
                upload = Some(Upload {
                    original_name: name,
                    content_type,
                    bytes,
                });
            }
        }
    }
    Ok(upload)
}

fn invalid_file_type(message: &str) -> AvatarError {
    AvatarError::Raw(
        StatusCode::BAD_REQUEST,
        json!({ "ok": false, "error": "invalid_file_type", "message": message }),
    )
}

fn storage_key(user_id: i32, original_name: &str) -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let random: u32 = rand::random_range(0..=1_000_000_000);
    let suffix = original_name.rsplit('.').next().unwrap_or("");
    format!("avatars/avatar-{user_id}-{millis}-{random}.{suffix}")
}

async fn avatar(State(state): State<AppState>, user: AuthUser, req: Request) -> Response {
    match store_avatar(&state, user.id, req).await {
        Ok(body) => Json(body).into_response(),
        Err(error) => error.into_response(),
    }
}

async fn store_avatar(state: &AppState, user_id: i32, req: Request) -> Result<Value, AvatarError> {
    let upload = read_upload(state, req).await?;
    if let Some(upload) = &upload {
        let detected = infer::get(&upload.bytes).map(|kind| kind.mime_type());
        if !detected.is_some_and(|mime| ALLOWED_MIME.contains(&mime)) {
            return Err(invalid_file_type(
                "El contenido del archivo no coincide con un formato de imagen permitido",
            ));
        }
    }
    let Some(upload) = upload else {
        return Err(AppError::missing_fields(&["image"]).into());
    };

    let key = storage_key(user_id, &upload.original_name);
    let url = state
        .storage
        .put(&key, upload.bytes, &upload.content_type)
        .await
        .map_err(|error| {
            tracing::error!(error = %error, "avatar_upload_failed");
            AppError::image_upload_failed()
        })?;

    let record: (i32, String, String, Option<String>) = sqlx::query_as(
        r#"UPDATE "User" SET profile_image = $1, updated_at = now() WHERE id = $2
           RETURNING id, email, name, profile_image"#,
    )
    .bind(&url)
    .bind(user_id)
    .fetch_one(&state.db)
    .await?;
    Ok(json!({
        "ok": true,
        "user": {
            "id": record.0,
            "email": record.1,
            "name": record.2,
            "profile_image": record.3,
        },
        "url": url,
    }))
}
