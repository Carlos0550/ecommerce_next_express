use std::time::{SystemTime, UNIX_EPOCH};

use axum::Router;
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde_json::{Value, json};

use crate::auth::extract::AdminUser;
use crate::error::AppError;
use crate::http::upload::{MAX_BODY_BYTES, UploadError, check_magic_bytes, read_upload};
use crate::http::{Json, OptionalJson};
use crate::state::AppState;
use crate::store_settings;

type Reply = Result<Json<Value>, AppError>;

pub fn router() -> Router<AppState> {
    let image = post(upload_image).layer(DefaultBodyLimit::max(MAX_BODY_BYTES));
    Router::new()
        .route("/api/store", get(read_public).put(save))
        .route("/api/store/", get(read_public).put(save))
        .route("/api/store/admin", get(read_admin))
        .route("/api/store/admin/", get(read_admin))
        .route("/api/store/image", image.clone())
        .route("/api/store/image/", image)
}

async fn read_public(State(state): State<AppState>) -> Reply {
    let store = store_settings::read_public(&state.db).await?;
    Ok(Json(json!({ "store": store })))
}

async fn read_admin(State(state): State<AppState>, _admin: AdminUser) -> Reply {
    let store = store_settings::read_admin(&state.db).await?;
    Ok(Json(json!({ "store": store })))
}

async fn save(
    State(state): State<AppState>,
    _admin: AdminUser,
    OptionalJson(body): OptionalJson,
) -> Reply {
    let raw = body.as_ref().and_then(|body| body.get("store"));
    let store = store_settings::save(&state.db, raw).await?;
    Ok(Json(json!({ "store": store })))
}

fn sanitized_name(original: &str) -> String {
    original
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'-' {
                char::from(byte)
            } else {
                '_'
            }
        })
        .collect()
}

fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

async fn upload_image(State(state): State<AppState>, _admin: AdminUser, req: Request) -> Response {
    match store_image(&state, req).await {
        Ok(body) => Json(body).into_response(),
        Err(error) => error.into_response(),
    }
}

async fn store_image(state: &AppState, req: Request) -> Result<Value, UploadError> {
    let parsed = read_upload(state, req, "file", &[]).await?;
    let Some(file) = parsed.file else {
        return Err(
            AppError::bad_request("missing_file", "No se proporcionó ningún archivo").into(),
        );
    };
    check_magic_bytes(&file)?;
    let key = format!(
        "business/store/store-{}-{}",
        now_millis(),
        sanitized_name(&file.original_name)
    );
    let url = state
        .storage
        .put(&key, file.bytes, &file.content_type)
        .await
        .map_err(|error| {
            tracing::error!(error = %error, "store_image_upload_failed");
            UploadError::App(AppError::image_upload_failed())
        })?;
    Ok(json!({ "success": true, "url": url }))
}
