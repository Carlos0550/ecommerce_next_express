pub mod js;

use serde::Serialize;
use serde_json::{Number, Value, json};
use sqlx::{FromRow, PgPool};

use crate::error::AppError;
use crate::state::AppState;

const TIMESTAMP: &str = r#"'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'"#;

#[derive(Serialize, FromRow)]
pub struct Item {
    id: String,
    #[serde(rename = "productId")]
    #[sqlx(rename = "productId")]
    product_id: String,
    quantity: i32,
    price_has_changed: bool,
    #[serde(rename = "cartId")]
    #[sqlx(rename = "cartId")]
    cart_id: i32,
    selected_options: Value,
}

#[derive(FromRow)]
struct Line {
    id: String,
    quantity: i32,
    price_has_changed: bool,
    selected_options: Value,
}

#[derive(FromRow)]
struct Product {
    is_active: bool,
    state: String,
    stock: i32,
    price: f64,
}

pub struct Incoming {
    pub product_id: String,
    pub quantity: i64,
    pub price: Option<f64>,
    pub options: Value,
}

pub fn decimal_to_number(text: &str) -> Value {
    if let Ok(integer) = text.parse::<i64>() {
        return json!(integer);
    }
    text.parse::<f64>()
        .ok()
        .and_then(Number::from_f64)
        .map_or_else(|| json!(0), Value::Number)
}

pub async fn cart_id(state: &AppState, user_id: i32) -> Result<i32, AppError> {
    let existing: Option<i32> = sqlx::query_scalar(r#"SELECT id FROM "Cart" WHERE "userId" = $1"#)
        .bind(user_id)
        .fetch_optional(&state.db)
        .await?;
    if let Some(id) = existing {
        return Ok(id);
    }
    let id: i32 = sqlx::query_scalar(
        r#"INSERT INTO "Cart" ("userId") VALUES ($1)
           ON CONFLICT ("userId") DO UPDATE SET "userId" = EXCLUDED."userId"
           RETURNING id"#,
    )
    .bind(user_id)
    .fetch_one(&state.db)
    .await?;
    Ok(id)
}

pub async fn get_cart(state: &AppState, user_id: i32) -> Result<Value, AppError> {
    let id = cart_id(state, user_id).await?;
    let sql = format!(
        r#"SELECT json_build_object(
            'id', oi.id,
            'productId', oi."productId",
            'quantity', oi.quantity,
            'price_has_changed', oi.price_has_changed,
            'cartId', oi."cartId",
            'selected_options', oi.selected_options,
            'product', json_build_object(
                'id', p.id,
                'title', p.title,
                'price', trim_scale(p.price)::text,
                'is_active', p.is_active,
                'created_at', to_char(p.created_at AT TIME ZONE 'UTC', {TIMESTAMP}),
                'images', p.images,
                'categoryId', p."categoryId",
                'state', p.state::text,
                'stock', p.stock,
                'options', p.options,
                'deleted_at', to_char(p.deleted_at, {TIMESTAMP})
            )
        )
        FROM "OrderItems" oi JOIN "Products" p ON p.id = oi."productId"
        WHERE oi."cartId" = $1 ORDER BY oi.id"#
    );
    let items: Vec<Value> = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_all(&state.db)
        .await?;
    let total: String = sqlx::query_scalar(
        r#"SELECT COALESCE(trim_scale(sum(p.price * oi.quantity)), 0)::text
           FROM "OrderItems" oi JOIN "Products" p ON p.id = oi."productId"
           WHERE oi."cartId" = $1"#,
    )
    .bind(id)
    .fetch_one(&state.db)
    .await?;
    Ok(json!({
        "id": id,
        "total": decimal_to_number(&total),
        "userId": user_id,
        "items": items,
    }))
}

async fn recompute_total(pool: &PgPool, cart_id: i32) -> Result<Value, AppError> {
    let total: String = sqlx::query_scalar(
        r#"UPDATE "Cart" SET total = COALESCE((
               SELECT round(sum(p.price * oi.quantity), 2)
               FROM "OrderItems" oi JOIN "Products" p ON p.id = oi."productId"
               WHERE oi."cartId" = $1), 0)
           WHERE id = $1
           RETURNING trim_scale(total)::text"#,
    )
    .bind(cart_id)
    .fetch_one(pool)
    .await?;
    Ok(decimal_to_number(&total))
}

async fn lines(pool: &PgPool, cart_id: i32, product_id: &str) -> Result<Vec<Line>, AppError> {
    Ok(sqlx::query_as(
        r#"SELECT id, quantity, price_has_changed, selected_options FROM "OrderItems"
           WHERE "cartId" = $1 AND "productId" = $2 ORDER BY id"#,
    )
    .bind(cart_id)
    .bind(product_id)
    .fetch_all(pool)
    .await?)
}

async fn product(pool: &PgPool, product_id: &str) -> Result<Option<Product>, AppError> {
    Ok(sqlx::query_as(
        r#"SELECT is_active, state::text AS state, stock, price::float8 AS price
           FROM "Products" WHERE id = $1"#,
    )
    .bind(product_id)
    .fetch_optional(pool)
    .await?)
}

fn available(product: &Option<Product>) -> Option<&Product> {
    product
        .as_ref()
        .filter(|product| product.is_active && product.state == "active")
}

fn pick<'a>(lines: &'a [Line], options: Option<&Value>) -> &'a Line {
    match options {
        Some(options @ Value::Array(_)) => lines
            .iter()
            .find(|line| js::options_equal(&line.selected_options, options))
            .unwrap_or(&lines[0]),
        _ => &lines[0],
    }
}

fn item_not_found() -> AppError {
    AppError::not_found("cart_item_not_found", "Ítem no encontrado en el carrito")
}

async fn insert_line(
    pool: &PgPool,
    cart_id: i32,
    product_id: &str,
    quantity: i32,
    price_has_changed: bool,
    options: &Value,
) -> Result<Item, AppError> {
    Ok(sqlx::query_as(
        r#"INSERT INTO "OrderItems" (id, "productId", quantity, price_has_changed, "cartId", selected_options)
           VALUES ($1, $2, $3, $4, $5, $6)
           RETURNING id, "productId", quantity, price_has_changed, "cartId", selected_options"#,
    )
    .bind(cuid::cuid1())
    .bind(product_id)
    .bind(quantity)
    .bind(price_has_changed)
    .bind(cart_id)
    .bind(options)
    .fetch_one(pool)
    .await?)
}

pub async fn add_item(
    state: &AppState,
    user_id: i32,
    product_id: &str,
    quantity: i64,
    options: &Value,
) -> Result<(Item, Value), AppError> {
    let pool = &state.db;
    let cart = cart_id(state, user_id).await?;
    let found = product(pool, product_id).await?;
    let Some(product) = available(&found) else {
        return Err(AppError::bad_request(
            "product_not_available",
            "El producto no está disponible",
        )
        .with_details(json!({ "productId": product_id })));
    };
    let existing = lines(pool, cart, product_id).await?;
    let matched = existing
        .iter()
        .find(|line| js::options_equal(&line.selected_options, options));
    let current = matched.map_or(0, |line| i64::from(line.quantity));
    let requested = current.saturating_add(quantity);
    if i64::from(product.stock) < requested {
        return Err(AppError::conflict(
            "insufficient_stock",
            format!("Stock insuficiente (disponible: {})", product.stock),
        )
        .with_details(json!({ "available": product.stock })));
    }
    let requested = i32::try_from(requested).map_err(|_| AppError::database_validation())?;
    let item = match matched {
        Some(line) => {
            sqlx::query_as(
                r#"UPDATE "OrderItems" SET quantity = $1 WHERE id = $2
                   RETURNING id, "productId", quantity, price_has_changed, "cartId", selected_options"#,
            )
            .bind(requested)
            .bind(&line.id)
            .fetch_one(pool)
            .await?
        }
        None => insert_line(pool, cart, product_id, requested, false, options).await?,
    };
    let total = recompute_total(pool, cart).await?;
    Ok((item, total))
}

pub async fn update_item(
    state: &AppState,
    user_id: i32,
    product_id: &str,
    quantity: i64,
    options: Option<&Value>,
) -> Result<Value, AppError> {
    let pool = &state.db;
    let cart = cart_id(state, user_id).await?;
    let existing = lines(pool, cart, product_id).await?;
    if existing.is_empty() {
        return Err(item_not_found());
    }
    let target = pick(&existing, options);
    let quantity = i32::try_from(quantity).map_err(|_| AppError::database_validation())?;
    sqlx::query(r#"UPDATE "OrderItems" SET quantity = $1 WHERE id = $2"#)
        .bind(quantity)
        .bind(&target.id)
        .execute(pool)
        .await?;
    recompute_total(pool, cart).await
}

pub async fn remove_item(
    state: &AppState,
    user_id: i32,
    product_id: &str,
    options: Option<&Value>,
) -> Result<Value, AppError> {
    let pool = &state.db;
    let cart = cart_id(state, user_id).await?;
    let existing = lines(pool, cart, product_id).await?;
    if existing.is_empty() {
        return Err(item_not_found());
    }
    let target = pick(&existing, options);
    sqlx::query(r#"DELETE FROM "OrderItems" WHERE id = $1"#)
        .bind(&target.id)
        .execute(pool)
        .await?;
    recompute_total(pool, cart).await
}

pub async fn clear(state: &AppState, user_id: i32) -> Result<(), AppError> {
    let cart = cart_id(state, user_id).await?;
    sqlx::query(r#"DELETE FROM "OrderItems" WHERE "cartId" = $1"#)
        .bind(cart)
        .execute(&state.db)
        .await?;
    sqlx::query(r#"UPDATE "Cart" SET total = 0 WHERE id = $1"#)
        .bind(cart)
        .execute(&state.db)
        .await?;
    Ok(())
}

pub async fn merge(
    state: &AppState,
    user_id: i32,
    incoming: &[Incoming],
) -> Result<Value, AppError> {
    let pool = &state.db;
    let cart = cart_id(state, user_id).await?;
    for entry in incoming {
        let found = product(pool, &entry.product_id).await?;
        let Some(product) = available(&found) else {
            continue;
        };
        if entry.quantity > 0 && i64::from(product.stock) < entry.quantity {
            continue;
        }
        let existing = lines(pool, cart, &entry.product_id).await?;
        let matched = existing
            .iter()
            .find(|line| js::options_equal(&line.selected_options, &entry.options));
        let price_changed = entry.price.is_some_and(|price| price != product.price);
        match matched {
            Some(line) if entry.quantity <= 0 => {
                sqlx::query(r#"DELETE FROM "OrderItems" WHERE id = $1"#)
                    .bind(&line.id)
                    .execute(pool)
                    .await?;
            }
            Some(line) => {
                let quantity =
                    i32::try_from(entry.quantity).map_err(|_| AppError::database_validation())?;
                sqlx::query(
                    r#"UPDATE "OrderItems" SET quantity = $1, price_has_changed = $2 WHERE id = $3"#,
                )
                .bind(quantity)
                .bind(price_changed || line.price_has_changed)
                .bind(&line.id)
                .execute(pool)
                .await?;
            }
            None if entry.quantity > 0 => {
                let quantity =
                    i32::try_from(entry.quantity).map_err(|_| AppError::database_validation())?;
                insert_line(
                    pool,
                    cart,
                    &entry.product_id,
                    quantity,
                    price_changed,
                    &entry.options,
                )
                .await?;
            }
            None => {}
        }
    }
    recompute_total(pool, cart).await
}
