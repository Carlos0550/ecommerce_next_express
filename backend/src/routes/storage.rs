use std::path::{Component, Path, PathBuf};

use axum::Router;
use axum::body::Body;
use axum::extract::{Path as UrlPath, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_LENGTH, CONTENT_TYPE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::Response;
use axum::routing::get;
use tokio_util::io::ReaderStream;

use crate::error::AppError;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new().route("/api/storage/{bucket}/{*path}", get(serve_file))
}

fn forbidden() -> AppError {
    AppError::forbidden("forbidden", "Ruta no permitida")
}

fn content_type_for(path: &str) -> &'static str {
    let extension = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());
    match extension.as_deref() {
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("png") => "image/png",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("pdf") => "application/pdf",
        Some("txt") => "text/plain",
        _ => "application/octet-stream",
    }
}

fn is_safe(segment: &str) -> bool {
    !segment.contains("..")
        && !segment.contains('\\')
        && !segment.contains('\0')
        && Path::new(segment)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

#[utoipa::path(
    get,
    path = "/api/storage/{bucket}/{path}",
    tag = "storage",
    params(
        ("bucket" = String, Path, description = "Bucket"),
        ("path" = String, Path, description = "Ruta del archivo dentro del bucket")
    ),
    responses(
        (status = 200, description = "Contenido del archivo"),
        (status = 403, description = "Ruta no permitida", body = crate::routes::docs::ErrorResponse),
        (status = 404, description = "Archivo no encontrado", body = crate::routes::docs::ErrorResponse)
    )
)]
pub async fn serve_file(
    State(state): State<AppState>,
    UrlPath((bucket, path)): UrlPath<(String, String)>,
) -> Result<Response, AppError> {
    if !is_safe(&bucket) || !is_safe(&path) {
        return Err(forbidden());
    }

    let full: PathBuf = Path::new(&state.config.uploads_dir)
        .join("storage")
        .join(&bucket)
        .join(&path);

    let not_found = || AppError::not_found("file_not_found", "Archivo no encontrado");

    let metadata = tokio::fs::metadata(&full).await.map_err(|_| not_found())?;
    if !metadata.is_file() {
        return Err(not_found());
    }
    let file = tokio::fs::File::open(&full)
        .await
        .map_err(|_| not_found())?;

    let mut response = Response::new(Body::from_stream(ReaderStream::new(file)));
    *response.status_mut() = StatusCode::OK;
    let headers = response.headers_mut();
    headers.insert(
        CONTENT_TYPE,
        HeaderValue::from_static(content_type_for(&path)),
    );
    headers.insert(
        CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=31536000"),
    );
    headers.insert(CONTENT_LENGTH, HeaderValue::from(metadata.len()));
    Ok(response)
}
