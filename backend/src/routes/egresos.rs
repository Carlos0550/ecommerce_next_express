use axum::Router;
use axum::extract::{Path, RawQuery, State};
use axum::http::StatusCode;
use axum::routing::{MethodRouter, delete, get, post, put};
use serde_json::Value;

use super::users::query_params;
use crate::auth::extract::AdminUser;
use crate::egresos::{self, schema};
use crate::error::AppError;
use crate::http::{Json, OptionalJson};
use crate::state::AppState;

type Reply = Result<Json<Value>, AppError>;

fn both(router: Router<AppState>, path: &str, methods: MethodRouter<AppState>) -> Router<AppState> {
    router
        .route(path, methods.clone())
        .route(&format!("{path}/"), methods)
}

pub fn router() -> Router<AppState> {
    let mut router = Router::new();
    router = both(
        router,
        "/api/egresos/categories",
        get(list_categories)
            .post(create_category)
            .merge(put_egreso("categories"))
            .merge(delete_egreso("categories")),
    );
    router = both(
        router,
        "/api/egresos/categories/active",
        get(list_active_categories)
            .merge(put_category("active"))
            .merge(delete_category("active")),
    );
    router = both(
        router,
        "/api/egresos/categories/{id}",
        put(update_category).delete(remove_category),
    );
    router = both(router, "/api/egresos", get(list));
    router = both(
        router,
        "/api/egresos/total",
        get(total)
            .merge(put_egreso("total"))
            .merge(delete_egreso("total")),
    );
    router = both(
        router,
        "/api/egresos/save",
        post(save)
            .merge(get_egreso("save"))
            .merge(put_egreso("save"))
            .merge(delete_egreso("save")),
    );
    both(
        router,
        "/api/egresos/{id}",
        get(show).put(update).delete(remove),
    )
}

fn get_egreso(id: &'static str) -> MethodRouter<AppState> {
    get(
        move |State(state): State<AppState>, _admin: AdminUser| async move {
            Ok::<_, AppError>(Json(egresos::get(&state.db, id).await?))
        },
    )
}

fn put_egreso(id: &'static str) -> MethodRouter<AppState> {
    put(
        move |State(state): State<AppState>,
              _admin: AdminUser,
              OptionalJson(body): OptionalJson| async move {
            update_egreso(&state, id, body).await
        },
    )
}

fn delete_egreso(id: &'static str) -> MethodRouter<AppState> {
    delete(
        move |State(state): State<AppState>, _admin: AdminUser| async move {
            Ok::<_, AppError>(Json(egresos::remove(&state.db, id).await?))
        },
    )
}

fn put_category(id: &'static str) -> MethodRouter<AppState> {
    put(
        move |State(state): State<AppState>,
              _admin: AdminUser,
              OptionalJson(body): OptionalJson| async move {
            update_category_by(&state, id, body).await
        },
    )
}

fn delete_category(id: &'static str) -> MethodRouter<AppState> {
    delete(
        move |State(state): State<AppState>, _admin: AdminUser| async move {
            Ok::<_, AppError>(Json(egresos::remove_category(&state.db, id).await?))
        },
    )
}

async fn list(State(state): State<AppState>, _admin: AdminUser, RawQuery(raw): RawQuery) -> Reply {
    let query = schema::parse_list_query(&query_params(raw))?;
    Ok(Json(egresos::list(&state.db, &query).await?))
}

async fn total(State(state): State<AppState>, _admin: AdminUser, RawQuery(raw): RawQuery) -> Reply {
    let query = schema::parse_list_query(&query_params(raw))?;
    Ok(Json(egresos::total(&state.db, &query).await?))
}

async fn show(State(state): State<AppState>, _admin: AdminUser, Path(id): Path<String>) -> Reply {
    Ok(Json(egresos::get(&state.db, &id).await?))
}

async fn save(
    State(state): State<AppState>,
    admin: AdminUser,
    OptionalJson(body): OptionalJson,
) -> Result<(StatusCode, Json<Value>), AppError> {
    let input = schema::parse_egreso(body.as_ref(), true)?;
    let item = egresos::create(&state.db, input, admin.0.id).await?;
    Ok((StatusCode::CREATED, Json(item)))
}

async fn update_egreso(state: &AppState, id: &str, body: Option<Value>) -> Reply {
    let input = schema::parse_egreso(body.as_ref(), false)?;
    Ok(Json(egresos::update(&state.db, id, input).await?))
}

async fn update(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<String>,
    OptionalJson(body): OptionalJson,
) -> Reply {
    update_egreso(&state, &id, body).await
}

async fn remove(State(state): State<AppState>, _admin: AdminUser, Path(id): Path<String>) -> Reply {
    Ok(Json(egresos::remove(&state.db, &id).await?))
}

async fn list_categories(State(state): State<AppState>, _admin: AdminUser) -> Reply {
    Ok(Json(egresos::list_categories(&state.db, false).await?))
}

async fn list_active_categories(State(state): State<AppState>, _admin: AdminUser) -> Reply {
    Ok(Json(egresos::list_categories(&state.db, true).await?))
}

async fn create_category(
    State(state): State<AppState>,
    _admin: AdminUser,
    OptionalJson(body): OptionalJson,
) -> Result<(StatusCode, Json<Value>), AppError> {
    let input = schema::parse_category(body.as_ref(), true)?;
    let item = egresos::create_category(&state.db, input).await?;
    Ok((StatusCode::CREATED, Json(item)))
}

async fn update_category_by(state: &AppState, id: &str, body: Option<Value>) -> Reply {
    let input = schema::parse_category(body.as_ref(), false)?;
    Ok(Json(egresos::update_category(&state.db, id, input).await?))
}

async fn update_category(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<String>,
    OptionalJson(body): OptionalJson,
) -> Reply {
    update_category_by(&state, &id, body).await
}

async fn remove_category(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<String>,
) -> Reply {
    Ok(Json(egresos::remove_category(&state.db, &id).await?))
}
