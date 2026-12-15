use axum::Router;
use axum::extract::State;
use axum::routing::get;
use serde_json::{Value, json};

use crate::auth::extract::AdminUser;
use crate::bank_accounts;
use crate::error::AppError;
use crate::http::{Json, OptionalJson};
use crate::state::AppState;

type Reply = Result<Json<Value>, AppError>;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/bank-accounts", get(read).put(replace))
        .route("/api/bank-accounts/", get(read).put(replace))
}

async fn read(State(state): State<AppState>) -> Reply {
    let accounts = bank_accounts::list(&state.db).await?;
    Ok(Json(json!({ "accounts": accounts })))
}

async fn replace(
    State(state): State<AppState>,
    _admin: AdminUser,
    OptionalJson(body): OptionalJson,
) -> Reply {
    let raw = body.as_ref().and_then(|body| body.get("accounts"));
    let accounts = bank_accounts::replace(&state.db, raw).await?;
    Ok(Json(json!({ "accounts": accounts })))
}
