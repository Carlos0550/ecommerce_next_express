use axum::Router;
use axum::extract::{DefaultBodyLimit, Path, RawQuery, Request, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{MethodRouter, get, patch, post};
use serde_json::Value;

use super::users::{param, query_params};
use crate::auth::extract::{AdminUser, AuthUser, MaybeUser};
use crate::error::AppError;
use crate::http::upload::{MAX_BODY_BYTES, UploadError, check_magic_bytes, read_upload};
use crate::http::{Json, OptionalJson};
use crate::orders::{self, AdminQuery};
use crate::state::AppState;

type Reply = Result<Json<Value>, AppError>;

fn both(router: Router<AppState>, path: &str, methods: MethodRouter<AppState>) -> Router<AppState> {
    router
        .route(path, methods.clone())
        .route(&format!("{path}/"), methods)
}

pub fn router() -> Router<AppState> {
    let mut router = Router::new();
    router = both(router, "/api/orders/create", post(create));
    router = both(router, "/api/orders", get(mine));
    router = both(router, "/api/orders/admin", get(admin));
    router = both(router, "/api/orders/{id}/status", patch(status));
    both(
        router,
        "/api/orders/{id}/receipt",
        post(upload_receipt)
            .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
            .get(receipt),
    )
}

async fn create(
    State(state): State<AppState>,
    user: MaybeUser,
    OptionalJson(body): OptionalJson,
) -> Reply {
    orders::ensure_open(&state).await?;
    let input = orders::parse_create(body.as_ref())?;
    let user_id = user.0.map(|user| user.id);
    Ok(Json(orders::create(&state, user_id, input).await?))
}

async fn mine(State(state): State<AppState>, user: AuthUser, RawQuery(raw): RawQuery) -> Reply {
    let params = query_params(raw);
    let page = param(&params, "page");
    let limit = param(&params, "limit");
    Ok(Json(
        orders::list_mine(&state, user.id, page.as_deref(), limit.as_deref()).await?,
    ))
}

async fn admin(State(state): State<AppState>, _admin: AdminUser, RawQuery(raw): RawQuery) -> Reply {
    let params = query_params(raw);
    let query = AdminQuery {
        status: param(&params, "status"),
        q: param(&params, "q"),
        page: param(&params, "page"),
        limit: param(&params, "limit"),
    };
    Ok(Json(orders::list_admin(&state, query).await?))
}

async fn status(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<String>,
    OptionalJson(body): OptionalJson,
) -> Reply {
    Ok(Json(
        orders::update_status(&state, &id, body.as_ref()).await?,
    ))
}

async fn upload_receipt(
    State(state): State<AppState>,
    user: MaybeUser,
    Path(id): Path<String>,
    req: Request,
) -> Response {
    match store(&state, user, &id, req).await {
        Ok(body) => Json(body).into_response(),
        Err(error) => error.into_response(),
    }
}

async fn store(
    state: &AppState,
    user: MaybeUser,
    id: &str,
    req: Request,
) -> Result<Value, UploadError> {
    let upload = read_upload(state, req, "file", &[]).await?.file;
    if let Some(upload) = &upload {
        check_magic_bytes(upload)?;
    }
    let order = orders::access(state, id).await?;
    let is_admin = user.is_admin();
    orders::check_owner(&order, user.0.map(|u| u.id), is_admin)?;
    if !orders::is_transfer(&order) {
        return Err(orders::invalid_payment_method().into());
    }
    let Some(upload) = upload else {
        return Err(AppError::missing_fields(&["file"]).into());
    };
    Ok(orders::store_receipt(state, id, upload.bytes, &upload.content_type).await?)
}

async fn receipt(State(state): State<AppState>, user: AuthUser, Path(id): Path<String>) -> Reply {
    let order = orders::access(&state, &id).await?;
    let is_admin = user.claims.role == "ADMIN";
    if !is_admin {
        match order.user_id {
            Some(owner) if owner == user.id => {}
            _ => return Err(orders::forbidden()),
        }
    }
    Ok(Json(orders::receipt_url(&state, &order).await?))
}
