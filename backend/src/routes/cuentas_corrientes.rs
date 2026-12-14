use axum::Router;
use axum::extract::{Path, RawQuery, State};
use axum::http::StatusCode;
use axum::routing::{MethodRouter, get, post, put};
use serde_json::{Value, json};

use super::users::query_params;
use crate::auth::extract::AdminUser;
use crate::cuentas_corrientes::{self as cc, schema};
use crate::error::AppError;
use crate::http::{Json, OptionalJson};
use crate::state::AppState;

type Reply = Result<Json<Value>, AppError>;
type Created = Result<(StatusCode, Json<Value>), AppError>;

fn both(router: Router<AppState>, path: &str, methods: MethodRouter<AppState>) -> Router<AppState> {
    router
        .route(path, methods.clone())
        .route(&format!("{path}/"), methods)
}

pub fn router() -> Router<AppState> {
    let base = "/api/cuentas-corrientes";
    let mut router = Router::new();
    router = both(
        router,
        &format!("{base}/clientes"),
        get(list_clientes).post(create_cliente),
    );
    router = both(
        router,
        &format!("{base}/clientes/{{id}}"),
        get(get_cliente).put(update_cliente).delete(delete_cliente),
    );
    router = both(
        router,
        &format!("{base}/clientes/{{id}}/ciclos"),
        get(list_ciclos),
    );
    router = both(
        router,
        &format!("{base}/clientes/{{id}}/deudas"),
        post(add_deudas),
    );
    router = both(
        router,
        &format!("{base}/deudas/{{id}}"),
        put(update_deuda).delete(delete_deuda),
    );
    router = both(
        router,
        &format!("{base}/ciclos/{{id}}/pagos"),
        post(add_pago),
    );
    both(
        router,
        &format!("{base}/pagos/{{id}}"),
        put(update_pago).delete(delete_pago),
    )
}

async fn list_clientes(
    State(state): State<AppState>,
    _admin: AdminUser,
    RawQuery(raw): RawQuery,
) -> Reply {
    let query = schema::parse_list(&query_params(raw))?;
    Ok(Json(cc::list_clientes(&state, query).await?))
}

async fn create_cliente(
    State(state): State<AppState>,
    _admin: AdminUser,
    OptionalJson(body): OptionalJson,
) -> Created {
    let input = schema::parse_cliente(body.as_ref(), true)?;
    Ok((
        StatusCode::CREATED,
        Json(cc::create_cliente(&state, input).await?),
    ))
}

async fn get_cliente(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<String>,
) -> Reply {
    Ok(Json(cc::get_cliente(&state, &id).await?))
}

async fn update_cliente(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<String>,
    OptionalJson(body): OptionalJson,
) -> Reply {
    let input = schema::parse_cliente(body.as_ref(), false)?;
    Ok(Json(cc::update_cliente(&state, &id, input).await?))
}

async fn delete_cliente(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<String>,
) -> Reply {
    cc::delete_cliente(&state, &id).await?;
    Ok(Json(json!({ "ok": true, "message": "Cliente eliminado" })))
}

async fn list_ciclos(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<String>,
    RawQuery(raw): RawQuery,
) -> Reply {
    let range = schema::parse_range(&query_params(raw))?;
    Ok(Json(cc::list_ciclos(&state, &id, range).await?))
}

async fn add_deudas(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<String>,
    OptionalJson(body): OptionalJson,
) -> Created {
    let input = schema::parse_deudas(body.as_ref())?;
    Ok((
        StatusCode::CREATED,
        Json(cc::add_deudas(&state, &id, input).await?),
    ))
}

async fn update_deuda(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<String>,
    OptionalJson(body): OptionalJson,
) -> Reply {
    let input = schema::parse_deuda_update(body.as_ref())?;
    Ok(Json(cc::update_deuda(&state, &id, input).await?))
}

async fn delete_deuda(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<String>,
) -> Reply {
    cc::delete_deuda(&state, &id).await?;
    Ok(Json(json!({ "ok": true, "message": "Deuda eliminada" })))
}

async fn add_pago(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<String>,
    OptionalJson(body): OptionalJson,
) -> Created {
    let input = schema::parse_pago(body.as_ref(), true)?;
    Ok((
        StatusCode::CREATED,
        Json(cc::add_pago(&state, &id, input).await?),
    ))
}

async fn update_pago(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<String>,
    OptionalJson(body): OptionalJson,
) -> Reply {
    let input = schema::parse_pago(body.as_ref(), false)?;
    Ok(Json(cc::update_pago(&state, &id, input).await?))
}

async fn delete_pago(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<String>,
) -> Reply {
    cc::delete_pago(&state, &id).await?;
    Ok(Json(json!({ "ok": true, "message": "Pago eliminado" })))
}
