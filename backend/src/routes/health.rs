use axum::Router;
use axum::extract::State;
use axum::routing::get;
use serde::Serialize;
use utoipa::ToSchema;

use crate::error::AppError;
use crate::http::Json;
use crate::state::AppState;

#[derive(Debug, Serialize, ToSchema)]
pub struct HealthResponse {
    pub ok: bool,
    pub db: String,
}

pub fn router() -> Router<AppState> {
    Router::new().route("/api/health", get(health))
}

#[utoipa::path(
    get,
    path = "/api/health",
    tag = "health",
    responses(
        (status = 200, description = "API y base de datos disponibles", body = HealthResponse),
        (status = 500, description = "Base de datos no disponible", body = crate::routes::docs::ErrorResponse)
    )
)]
pub async fn health(State(state): State<AppState>) -> Result<Json<HealthResponse>, AppError> {
    sqlx::query("SELECT 1")
        .execute(&state.db)
        .await
        .map_err(|e| AppError::internal(e.to_string()))?;
    Ok(Json(HealthResponse {
        ok: true,
        db: "connected".to_string(),
    }))
}
