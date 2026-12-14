use axum::Router;
use axum::extract::{Path, State};
use axum::routing::{get, patch, post};
use serde_json::{Value, json};

use crate::auth::extract::AuthUser;
use crate::auth::input::js_truthy;
use crate::cart::{self, Incoming, js};
use crate::error::AppError;
use crate::http::{Json, OptionalJson};
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/cart", get(show).delete(clear))
        .route("/api/cart/", get(show).delete(clear))
        .route("/api/cart/items", post(add_item))
        .route(
            "/api/cart/items/{product_id}",
            patch(update_item).delete(remove_item),
        )
        .route("/api/cart/merge", post(merge))
}

type Reply = Result<Json<Value>, AppError>;

struct Body(Option<Value>);

impl Body {
    fn field(&self, key: &str) -> Option<&Value> {
        self.0.as_ref()?.as_object()?.get(key)
    }
}

fn is_admin(user: &AuthUser) -> bool {
    user.claims.subject_type == "admin"
}

fn forbid_admin(user: &AuthUser) -> Result<(), AppError> {
    if is_admin(user) {
        Err(AppError::forbidden(
            "forbidden",
            "Los administradores no pueden realizar acciones de carrito",
        ))
    } else {
        Ok(())
    }
}

fn product_id(body: &Body, param: Option<&str>) -> Result<String, AppError> {
    let raw = match body.field("product_id").filter(|value| js_truthy(value)) {
        Some(value) => js::to_string(Some(value)),
        None => param.unwrap_or_default().to_string(),
    };
    let id = raw.trim().to_string();
    if id.is_empty() {
        Err(AppError::missing_fields(&["product_id"]))
    } else {
        Ok(id)
    }
}

fn whole(quantity: f64) -> Result<i64, AppError> {
    if quantity.fract() == 0.0 {
        Ok(quantity as i64)
    } else {
        Err(AppError::database_validation())
    }
}

fn quantity(body: &Body) -> Result<i64, AppError> {
    let number = match body.field("quantity") {
        None | Some(Value::Null) => 1.0,
        Some(value) => js::to_number(value),
    };
    let number = if number.is_nan() { 1.0 } else { number };
    whole(number.max(1.0))
}

fn options_or_empty(body: &Body) -> Value {
    body.field("options")
        .filter(|value| js_truthy(value))
        .cloned()
        .unwrap_or_else(|| json!([]))
}

async fn show(State(state): State<AppState>, user: AuthUser) -> Reply {
    if is_admin(&user) {
        return Ok(Json(json!({
            "ok": true,
            "cart": { "items": [], "total": 0, "is_admin": true },
        })));
    }
    let cart = cart::get_cart(&state, user.id).await?;
    Ok(Json(json!({ "ok": true, "cart": cart })))
}

async fn add_item(
    State(state): State<AppState>,
    user: AuthUser,
    OptionalJson(body): OptionalJson,
) -> Reply {
    let body = Body(body);
    forbid_admin(&user)?;
    let id = product_id(&body, None)?;
    let quantity = quantity(&body)?;
    let options = options_or_empty(&body);
    let (item, total) = cart::add_item(&state, user.id, &id, quantity, &options).await?;
    Ok(Json(json!({ "ok": true, "item": item, "total": total })))
}

async fn update_item(
    State(state): State<AppState>,
    user: AuthUser,
    Path(param): Path<String>,
    OptionalJson(body): OptionalJson,
) -> Reply {
    let body = Body(body);
    forbid_admin(&user)?;
    let id = product_id(&body, Some(&param))?;
    let quantity = quantity(&body)?;
    let total = cart::update_item(&state, user.id, &id, quantity, body.field("options")).await?;
    Ok(Json(json!({ "ok": true, "total": total })))
}

async fn remove_item(
    State(state): State<AppState>,
    user: AuthUser,
    Path(param): Path<String>,
    OptionalJson(body): OptionalJson,
) -> Reply {
    let body = Body(body);
    forbid_admin(&user)?;
    let id = product_id(&body, Some(&param))?;
    let total = cart::remove_item(&state, user.id, &id, body.field("options")).await?;
    Ok(Json(json!({ "ok": true, "total": total })))
}

async fn clear(
    State(state): State<AppState>,
    user: AuthUser,
    OptionalJson(_body): OptionalJson,
) -> Reply {
    forbid_admin(&user)?;
    cart::clear(&state, user.id).await?;
    Ok(Json(json!({ "ok": true })))
}

fn incoming(entry: &Value) -> Result<Incoming, AppError> {
    if entry.is_null() {
        return Err(AppError::internal(
            "Cannot read properties of null (reading 'product_id')",
        ));
    }
    let field = |key: &str| entry.as_object().and_then(|map| map.get(key));
    let number = field("quantity").map_or(f64::NAN, js::to_number);
    let number = if number.is_nan() || number == 0.0 {
        1.0
    } else {
        number
    };
    Ok(Incoming {
        product_id: js::to_string(field("product_id")),
        quantity: whole(number)?,
        price: field("price")
            .and_then(Value::as_number)
            .and_then(|price| price.as_f64()),
        options: field("options")
            .filter(|value| js_truthy(value))
            .cloned()
            .unwrap_or_else(|| json!([])),
    })
}

async fn merge(
    State(state): State<AppState>,
    user: AuthUser,
    OptionalJson(body): OptionalJson,
) -> Reply {
    let body = Body(body);
    forbid_admin(&user)?;
    let entries = match body.field("items") {
        Some(Value::Array(entries)) if !entries.is_empty() => entries,
        _ => return Err(AppError::missing_fields(&["items"])),
    };
    let incoming = entries
        .iter()
        .map(incoming)
        .collect::<Result<Vec<_>, _>>()?;
    let total = cart::merge(&state, user.id, &incoming).await?;
    Ok(Json(json!({ "ok": true, "total": total })))
}
