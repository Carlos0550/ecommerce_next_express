#![allow(dead_code)]

use serde_json::{Value, json};
use sqlx::{PgPool, Row};

use super::{Reply, e1::*};

pub const FAQ_UPDATED_AT: &str = "2024-02-01T00:00:00.000Z";
pub const PRODUCT_CREATED_AT: &str = "2024-05-06T07:08:09.123Z";
pub const UNAVAILABLE_MESSAGE: &str = "El producto no está disponible";
pub const NOT_IN_CART_MESSAGE: &str = "Ítem no encontrado en el carrito";
pub const DB_VALIDATION_MESSAGE: &str = "Datos inválidos para la base de datos";
pub const ADMIN_CART_MESSAGE: &str = "Los administradores no pueden realizar acciones de carrito";

pub fn detail(path: &str, code: &str, message: &str) -> Value {
    json!({"path": path, "message": message, "code": code})
}

pub fn expected_string(received: &str) -> Value {
    json!(format!(
        "Invalid input: expected string, received {received}"
    ))
}

pub async fn faq(
    pool: &PgPool,
    id: &str,
    position: i32,
    is_active: bool,
    created_at: &str,
    deleted_at: Option<&str>,
) {
    sqlx::query(
        r#"INSERT INTO "FAQ" (id, question, answer, "position", is_active, deleted_at, created_at, updated_at)
           VALUES ($1, $2, $3, $4, $5, $6::text::timestamp, $7::text::timestamptz,
                   timestamptz '2024-02-01 00:00:00+00')"#,
    )
    .bind(id)
    .bind(format!("Pregunta {id}"))
    .bind(format!("Respuesta {id}"))
    .bind(position)
    .bind(is_active)
    .bind(deleted_at)
    .bind(created_at)
    .execute(pool)
    .await
    .unwrap();
}

pub fn faq_json(
    id: &str,
    position: i32,
    is_active: bool,
    created_at: &str,
    deleted_at: Option<&str>,
) -> Value {
    json!({
        "id": id,
        "question": format!("Pregunta {id}"),
        "answer": format!("Respuesta {id}"),
        "position": position,
        "is_active": is_active,
        "deleted_at": deleted_at,
        "created_at": created_at,
        "updated_at": FAQ_UPDATED_AT,
    })
}

pub async fn faq_count(pool: &PgPool) -> i64 {
    sqlx::query_scalar(r#"SELECT count(*) FROM "FAQ""#)
        .fetch_one(pool)
        .await
        .unwrap()
}

pub struct FaqRow {
    pub question: String,
    pub answer: String,
    pub position: i32,
    pub is_active: bool,
    pub deleted: bool,
    pub touched: bool,
}

pub async fn faq_row(pool: &PgPool, id: &str) -> Option<FaqRow> {
    sqlx::query(
        r#"SELECT question, answer, "position", is_active, deleted_at IS NOT NULL AS deleted,
                  updated_at > timestamptz '2024-02-01 00:00:00+00' AS touched
           FROM "FAQ" WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .unwrap()
    .map(|r| FaqRow {
        question: r.get("question"),
        answer: r.get("answer"),
        position: r.get("position"),
        is_active: r.get("is_active"),
        deleted: r.get("deleted"),
        touched: r.get("touched"),
    })
}

pub async fn deleted_at_is_utc_now(pool: &PgPool, id: &str) -> bool {
    sqlx::query_scalar(
        r#"SELECT deleted_at BETWEEN (now() AT TIME ZONE 'utc') - interval '2 minutes'
                                 AND (now() AT TIME ZONE 'utc') + interval '2 minutes'
           FROM "FAQ" WHERE id = $1"#,
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

pub async fn category(pool: &PgPool, id: &str, title: &str) {
    sqlx::query(r#"INSERT INTO "Categories" (id, title) VALUES ($1, $2)"#)
        .bind(id)
        .bind(title)
        .execute(pool)
        .await
        .unwrap();
}

pub async fn product(pool: &PgPool, id: &str, price: &str, stock: i32) {
    product_with(pool, id, price, stock, "active", true).await;
}

pub async fn product_with(
    pool: &PgPool,
    id: &str,
    price: &str,
    stock: i32,
    state: &str,
    is_active: bool,
) {
    sqlx::query(
        r#"INSERT INTO "Products"
             (id, title, price, is_active, created_at, images, tags, description, state, stock, options)
           VALUES ($1, $2, $3::text::numeric, $4, timestamptz '2024-05-06 07:08:09.123+00',
                   '["u1","u2"]'::jsonb, '["a","b"]'::jsonb, $5, $6::text::"ProductState", $7,
                   '[{"name":"Talle","values":["S","M"]}]'::jsonb)"#,
    )
    .bind(id)
    .bind(format!("Producto {id}"))
    .bind(price)
    .bind(is_active)
    .bind(format!("Descripcion {id}"))
    .bind(state)
    .bind(stock)
    .execute(pool)
    .await
    .unwrap();
}

pub async fn soft_delete_product(pool: &PgPool, id: &str) {
    sqlx::query(r#"UPDATE "Products" SET deleted_at = now() WHERE id = $1"#)
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
}

pub fn product_json(id: &str, price: &str, stock: i32) -> Value {
    json!({
        "id": id,
        "title": format!("Producto {id}"),
        "price": price,
        "is_active": true,
        "created_at": PRODUCT_CREATED_AT,
        "images": ["u1", "u2"],
        "categoryId": null,
        "state": "active",
        "stock": stock,
        "options": [{"name": "Talle", "values": ["S", "M"]}],
        "deleted_at": null,
    })
}

pub async fn make_cart(pool: &PgPool, user_id: i32, total: &str) -> i32 {
    sqlx::query_scalar(
        r#"INSERT INTO "Cart" (total, "userId") VALUES ($1::text::numeric, $2) RETURNING id"#,
    )
    .bind(total)
    .bind(user_id)
    .fetch_one(pool)
    .await
    .unwrap()
}

pub async fn cart_id(pool: &PgPool, user_id: i32) -> Option<i32> {
    sqlx::query_scalar(r#"SELECT id FROM "Cart" WHERE "userId" = $1"#)
        .bind(user_id)
        .fetch_optional(pool)
        .await
        .unwrap()
}

pub async fn put_line(
    pool: &PgPool,
    id: &str,
    cart_id: i32,
    product_id: &str,
    quantity: i32,
    price_has_changed: bool,
    options: Value,
) {
    sqlx::query(
        r#"INSERT INTO "OrderItems" (id, "productId", quantity, price_has_changed, "cartId", selected_options)
           VALUES ($1, $2, $3, $4, $5, $6)"#,
    )
    .bind(id)
    .bind(product_id)
    .bind(quantity)
    .bind(price_has_changed)
    .bind(cart_id)
    .bind(options)
    .execute(pool)
    .await
    .unwrap();
}

pub async fn set_cart_total(pool: &PgPool, cart_id: i32, total: &str) {
    sqlx::query(r#"UPDATE "Cart" SET total = $1::text::numeric WHERE id = $2"#)
        .bind(total)
        .bind(cart_id)
        .execute(pool)
        .await
        .unwrap();
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub id: String,
    pub product_id: String,
    pub quantity: i32,
    pub price_has_changed: bool,
    pub options: Value,
}

pub async fn lines(pool: &PgPool, user_id: i32) -> Vec<Line> {
    sqlx::query(
        r#"SELECT oi.id, oi."productId", oi.quantity, oi.price_has_changed, oi.selected_options
           FROM "OrderItems" oi JOIN "Cart" c ON c.id = oi."cartId"
           WHERE c."userId" = $1 ORDER BY oi.id"#,
    )
    .bind(user_id)
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .map(|r| Line {
        id: r.get("id"),
        product_id: r.get("productId"),
        quantity: r.get("quantity"),
        price_has_changed: r.get("price_has_changed"),
        options: r.get("selected_options"),
    })
    .collect()
}

pub async fn qty_of(pool: &PgPool, user_id: i32) -> Vec<(String, i32)> {
    lines(pool, user_id)
        .await
        .into_iter()
        .map(|l| (l.product_id, l.quantity))
        .collect()
}

pub async fn line_count(pool: &PgPool) -> i64 {
    sqlx::query_scalar(r#"SELECT count(*) FROM "OrderItems""#)
        .fetch_one(pool)
        .await
        .unwrap()
}

pub async fn cart_count(pool: &PgPool) -> i64 {
    sqlx::query_scalar(r#"SELECT count(*) FROM "Cart""#)
        .fetch_one(pool)
        .await
        .unwrap()
}

pub async fn cart_total(pool: &PgPool, user_id: i32) -> Option<String> {
    sqlx::query_scalar(r#"SELECT total::text FROM "Cart" WHERE "userId" = $1"#)
        .bind(user_id)
        .fetch_optional(pool)
        .await
        .unwrap()
}

pub async fn assert_total_consistent(pool: &PgPool, user_id: i32) {
    let row = sqlx::query(
        r#"SELECT c.total::text AS stored,
                  COALESCE(sum(p.price * oi.quantity), 0)::numeric(12,2)::text AS computed
           FROM "Cart" c
           LEFT JOIN "OrderItems" oi ON oi."cartId" = c.id
           LEFT JOIN "Products" p ON p.id = oi."productId"
           WHERE c."userId" = $1 GROUP BY c.id"#,
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
    .unwrap();
    let stored: String = row.get("stored");
    let computed: String = row.get("computed");
    assert_eq!(stored, computed, "Cart.total no coincide con sus líneas");
}

pub fn ok_total(reply: &Reply) -> Value {
    assert_eq!(reply.status.as_u16(), 200, "body: {}", reply.text());
    let body = reply.json();
    assert_eq!(body["ok"], json!(true), "body: {body}");
    body["total"].clone()
}

pub fn opts(pairs: &[(&str, &str)]) -> Value {
    Value::Array(
        pairs
            .iter()
            .map(|(name, value)| json!({"name": name, "value": value}))
            .collect(),
    )
}

pub fn looks_like_cuid(value: &Value) -> bool {
    value.as_str().is_some_and(|s| {
        s.len() == 25
            && s.starts_with('c')
            && s.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    })
}

pub struct Cart {
    pub admin: Seed,
    pub ana: Seed,
    pub beto: Seed,
}

pub async fn cart_users(pool: &PgPool) -> Cart {
    Cart {
        admin: seed_admin(pool, "jefe@tienda.com").await,
        ana: seed_customer(pool, "ana@tienda.com").await,
        beto: seed_customer(pool, "beto@tienda.com").await,
    }
}
