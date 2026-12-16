#![allow(dead_code)]

use serde_json::{Value, json};
use sqlx::{AssertSqlSafe, PgPool};

use super::{
    Reply, Rq,
    e1::{Harness, Part, assert_app_error, authed, multipart_body},
    e3::file_part,
};

pub const CREATE: &str = "/api/orders/create";
pub const MINE: &str = "/api/orders/";
pub const ADMIN_LIST: &str = "/api/orders/admin";
pub const FORBIDDEN_MESSAGE: &str = "No tenés permiso para realizar esta acción";
pub const ORDER_NOT_FOUND: &str = "Pedido no encontrado";
pub const ROW_KEYS: [&str; 18] = [
    "id",
    "userId",
    "items",
    "total",
    "payment_method",
    "created_at",
    "buyer_email",
    "buyer_name",
    "saleId",
    "transfer_receipt_path",
    "buyer_phone",
    "subtotal",
    "status",
    "buyer_street",
    "buyer_city",
    "buyer_postal_code",
    "buyer_province",
    "delivery",
];
pub const STATUSES: [&str; 7] = [
    "PENDING",
    "PAID",
    "PROCESSING",
    "SHIPPED",
    "DELIVERED",
    "CANCELLED",
    "REFUNDED",
];

pub fn customer() -> Value {
    json!({
        "name": " Ana Gómez ",
        "email": " ana@cliente.test ",
        "street": " Calle 123 ",
        "city": " Rosario ",
        "postal_code": " 2000 ",
        "phone": " 1155550000 ",
        "province": " Santa Fe ",
        "pickup": true,
    })
}

pub fn item(id: &str, quantity: Value) -> Value {
    json!({ "product_id": id, "quantity": quantity })
}

pub fn create_body(items: Value) -> Value {
    json!({ "items": items, "payment_method": "transferencia", "customer": customer() })
}

pub fn create_rq(body: &Value) -> Rq {
    super::e1::json_rq("POST", CREATE, body)
}

pub fn create_rq_as(token: &str, body: &Value) -> Rq {
    super::e1::authed_json("POST", CREATE, token, body)
}

pub const DEFAULT_DELIVERY: &str = "Envío en la zona";

pub async fn delivery_id(pool: &PgPool, name: &str) -> String {
    sqlx::query_scalar(r#"SELECT id FROM "DeliveryOptions" WHERE name = $1"#)
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
}

pub async fn with_delivery(h: &Harness, body: &Value) -> Value {
    let mut body = body.clone();
    if body.get("delivery_option_id").is_none() {
        body["delivery_option_id"] = json!(delivery_id(&h.pool, DEFAULT_DELIVERY).await);
    }
    body
}

pub async fn create(h: &Harness, body: &Value) -> Reply {
    h.send(create_rq(&with_delivery(h, body).await)).await
}

pub async fn create_as(h: &Harness, token: &str, body: &Value) -> Reply {
    h.send(create_rq_as(token, &with_delivery(h, body).await))
        .await
}

pub fn created_id(reply: &Reply) -> String {
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    reply.json()["order_id"].as_str().unwrap().to_string()
}

pub async fn row(pool: &PgPool, id: &str) -> Value {
    sqlx::query_scalar(
        r#"SELECT json_build_object(
             'userId', "userId", 'items', items, 'total', total::text,
             'subtotal', subtotal::text, 'payment_method', payment_method,
             'buyer_email', buyer_email, 'buyer_name', buyer_name, 'buyer_phone', buyer_phone,
             'buyer_street', buyer_street, 'buyer_city', buyer_city,
             'buyer_postal_code', buyer_postal_code, 'buyer_province', buyer_province,
             'saleId', "saleId", 'transfer_receipt_path', transfer_receipt_path,
             'status', status::text)
           FROM "Orders" WHERE id = $1"#,
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

pub async fn order_ids(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar(r#"SELECT id FROM "Orders" ORDER BY id"#)
        .fetch_all(pool)
        .await
        .unwrap()
}

pub async fn stock(pool: &PgPool, id: &str) -> (i32, String) {
    sqlx::query_as(r#"SELECT stock, state::text FROM "Products" WHERE id = $1"#)
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

pub async fn set_stock(pool: &PgPool, id: &str, stock: i32) {
    sqlx::query(r#"UPDATE "Products" SET stock = $2 WHERE id = $1"#)
        .bind(id)
        .bind(stock)
        .execute(pool)
        .await
        .unwrap();
}

pub async fn set_product(pool: &PgPool, id: &str, column: &str, value: &str) {
    sqlx::query(AssertSqlSafe(format!(
        r#"UPDATE "Products" SET {column} = {value} WHERE id = $1"#
    )))
    .bind(id)
    .execute(pool)
    .await
    .unwrap();
}

pub async fn shipping(pool: &PgPool, id: i32) -> Value {
    sqlx::query_scalar(
        r#"SELECT json_build_object('phone', phone, 'shipping_street', shipping_street,
             'shipping_postal_code', shipping_postal_code, 'shipping_city', shipping_city,
             'shipping_province', shipping_province)
           FROM "User" WHERE id = $1"#,
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

pub async fn set_shipping(pool: &PgPool, id: i32) {
    sqlx::query(
        r#"UPDATE "User" SET phone = '1100000000', shipping_street = 'Vieja 1',
             shipping_postal_code = '1000', shipping_city = 'CABA', shipping_province = 'Buenos Aires'
           WHERE id = $1"#,
    )
    .bind(id)
    .execute(pool)
    .await
    .unwrap();
}

pub async fn sale_of(pool: &PgPool, sale_id: &str) -> Value {
    sqlx::query_scalar(
        r#"SELECT json_build_object('source', s.source::text, 'payment_method', s.payment_method::text,
             'userId', s."userId", 'total', s.total::text,
             'items', s.items)
           FROM "Sales" s WHERE s.id = $1"#,
    )
    .bind(sale_id)
    .fetch_one(pool)
    .await
    .unwrap()
}

pub async fn sale_count(pool: &PgPool) -> i64 {
    sqlx::query_scalar(r#"SELECT count(*) FROM "Sales""#)
        .fetch_one(pool)
        .await
        .unwrap()
}

pub struct OrderSeed<'a> {
    pub id: &'a str,
    pub user_id: Option<i32>,
    pub created_at: &'a str,
    pub status: &'a str,
    pub payment_method: &'a str,
    pub buyer_email: Option<&'a str>,
    pub buyer_name: Option<&'a str>,
    pub sale_id: Option<&'a str>,
    pub receipt: Option<&'a str>,
}

impl<'a> OrderSeed<'a> {
    pub fn new(id: &'a str, created_at: &'a str) -> Self {
        OrderSeed {
            id,
            user_id: None,
            created_at,
            status: "PENDING",
            payment_method: "TRANSFERENCIA",
            buyer_email: Some("comprador@mail.test"),
            buyer_name: Some("Comprador"),
            sale_id: None,
            receipt: None,
        }
    }
}

pub async fn seed_order(pool: &PgPool, o: &OrderSeed<'_>) {
    sqlx::query(
        r#"INSERT INTO "Orders"
             (id, "userId", items, total, subtotal, payment_method, created_at, buyer_email, buyer_name,
              "saleId", transfer_receipt_path, status)
           VALUES ($1, $2, '[{"id":"p1","quantity":2}]'::jsonb, 30.50, 30.50, $3, $4::text::timestamptz,
                   $5, $6, $7, $8, $9::text::"OrderStatus")"#,
    )
    .bind(o.id)
    .bind(o.user_id)
    .bind(o.payment_method)
    .bind(o.created_at)
    .bind(o.buyer_email)
    .bind(o.buyer_name)
    .bind(o.sale_id)
    .bind(o.receipt)
    .bind(o.status)
    .execute(pool)
    .await
    .unwrap();
}

pub async fn quick_order(pool: &PgPool, id: &str, user_id: Option<i32>, minute: u32) {
    let at = format!("2025-03-04T10:{minute:02}:00.000Z");
    let mut seed = OrderSeed::new(id, &at);
    seed.user_id = user_id;
    seed_order(pool, &seed).await;
}

pub fn ids_of(list: &Value) -> Vec<String> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|o| o["id"].as_str().unwrap().to_string())
        .collect()
}

pub fn receipt_uri(id: &str) -> String {
    format!("/api/orders/{id}/receipt")
}

pub fn receipt_rq(token: Option<&str>, id: &str, parts: &[Part]) -> Rq {
    let (header, body) = multipart_body(parts);
    let rq = match token {
        Some(token) => authed("POST", &receipt_uri(id), token),
        None => Rq::new("POST", &receipt_uri(id)),
    };
    rq.header("content-type", &header).body(body)
}

pub fn png_part(data: Vec<u8>) -> Part<'static> {
    file_part("file", "comprobante.png", "image/png", data)
}

pub fn assert_forbidden(reply: &Reply) {
    assert_app_error(reply, 403, "forbidden", FORBIDDEN_MESSAGE);
}

pub fn assert_order_not_found(reply: &Reply) {
    assert_app_error(reply, 404, "order_not_found", ORDER_NOT_FOUND);
}

pub fn assert_db_validation(reply: &Reply) {
    assert_eq!(reply.status.as_u16(), 400, "{}", reply.text());
    assert_eq!(reply.json()["error"], json!("database_validation_error"));
}
