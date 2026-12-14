use axum::Router;
use axum::extract::{Path, RawQuery, State};
use axum::http::HeaderValue;
use axum::http::header::CACHE_CONTROL;
use axum::response::{IntoResponse, Response};
use axum::routing::{MethodRouter, delete, get, post, put};
use serde_json::{Value, json};

use super::users::{param, query_params};
use crate::auth::extract::AdminUser;
use crate::error::AppError;
use crate::http::{Json, OptionalJson};
use crate::sales::{self, ListParams, schema};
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
        "/api/sales/save",
        post(save)
            .merge(put_sale("save"))
            .merge(delete_sale("save")),
    );
    router = both(router, "/api/sales", get(list));
    router = both(
        router,
        "/api/sales/analytics",
        get(analytics)
            .merge(put_sale("analytics"))
            .merge(delete_sale("analytics")),
    );
    router = both(router, "/api/sales/{id}/receipt", get(receipt));
    both(router, "/api/sales/{id}", put(update).delete(remove))
}

fn put_sale(id: &'static str) -> MethodRouter<AppState> {
    put(
        move |State(state): State<AppState>,
              _admin: AdminUser,
              OptionalJson(body): OptionalJson| async move {
            Ok::<_, AppError>(Json(sales::update(&state, id, body.as_ref()).await?))
        },
    )
}

fn delete_sale(id: &'static str) -> MethodRouter<AppState> {
    delete(
        move |State(state): State<AppState>, _admin: AdminUser| async move {
            Ok::<_, AppError>(Json(sales::delete(&state, id).await?))
        },
    )
}

async fn save(
    State(state): State<AppState>,
    _admin: AdminUser,
    OptionalJson(body): OptionalJson,
) -> Reply {
    let sale = schema::parse_save(body.as_ref())?;
    let has_products = !sale.product_ids.is_empty();
    let has_manual = sale.loaded_manually && !sale.manual_products.is_empty();
    if !has_products && !has_manual {
        return Err(AppError::missing_fields(&[
            "payment_method",
            "source",
            "products",
        ]));
    }
    let sale_id = sales::save_sale(&state, sale).await?;
    Ok(Json(json!({
        "success": true,
        "message": "Venta guardada exitosamente.",
        "saleId": sale_id,
    })))
}

async fn list(
    State(state): State<AppState>,
    _admin: AdminUser,
    RawQuery(raw): RawQuery,
) -> Result<Response, AppError> {
    let body = sales::list(&state, ListParams::from_raw(raw)).await?;
    let mut response = Json(body).into_response();
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(response)
}

async fn analytics(
    State(state): State<AppState>,
    _admin: AdminUser,
    RawQuery(raw): RawQuery,
) -> Reply {
    let params = query_params(raw);
    let start = param(&params, "start_date");
    let end = param(&params, "end_date");
    Ok(Json(
        sales::analytics::analytics(&state, start.as_deref(), end.as_deref()).await?,
    ))
}

async fn receipt(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<String>,
) -> Reply {
    Ok(Json(sales::receipt(&state, &id).await?))
}

async fn update(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<String>,
    OptionalJson(body): OptionalJson,
) -> Reply {
    Ok(Json(sales::update(&state, &id, body.as_ref()).await?))
}

async fn remove(State(state): State<AppState>, _admin: AdminUser, Path(id): Path<String>) -> Reply {
    Ok(Json(sales::delete(&state, &id).await?))
}
