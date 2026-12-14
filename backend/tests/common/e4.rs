#![allow(dead_code)]

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use axum::Router;
use cinnamon_api::{
    config::Config,
    mail::{Email, MailError, Mailer},
    state::AppState,
};
use serde_json::{Map, Number, Value, json};
use sqlx::{AssertSqlSafe, PgPool};

use super::{
    Capture, MemMailer, MemStorage, Reply, dev_config,
    e1::{Harness, Seed, assert_app_error, node_token},
    e2::looks_like_cuid,
    e3::{keys_of, sorted},
};

pub const SALES: &str = "/api/sales";
pub const SALE_OK_MESSAGE: &str = "Venta guardada exitosamente.";
pub const MISSING_PRODUCTS_MESSAGE: &str = "Campos requeridos: payment_method, source, products";
pub const SALE_NOT_FOUND: &str = "Venta no encontrada";
pub const BA: &str = "America/Argentina/Buenos_Aires";
pub const ALL_METHODS: &str =
    r#"Invalid option: expected one of "TARJETA"|"EFECTIVO"|"QR"|"NINGUNO"|"TRANSFERENCIA""#;
pub const ALL_SOURCES: &str = r#"Invalid option: expected one of "WEB"|"CAJA""#;
pub const SALE_KEYS: [&str; 14] = [
    "id",
    "payment_method",
    "source",
    "created_at",
    "userId",
    "total",
    "tax",
    "loadedManually",
    "manualProducts",
    "paymentMethods",
    "items",
    "products",
    "user",
    "orders",
];
pub const PRODUCT_KEYS: [&str; 11] = [
    "id",
    "title",
    "price",
    "is_active",
    "created_at",
    "images",
    "categoryId",
    "state",
    "stock",
    "options",
    "deleted_at",
];
pub const ORDER_KEYS: [&str; 17] = [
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
];
pub const ORDER_CREATED_AT: &str = "2024-06-07T08:09:10.111Z";

pub fn sale_body(ids: &[&str]) -> Value {
    json!({"payment_method": "EFECTIVO", "source": "CAJA", "product_ids": ids})
}

pub fn manual_body(items: Value) -> Value {
    json!({
        "payment_method": "EFECTIVO",
        "source": "CAJA",
        "product_ids": [],
        "loadedManually": true,
        "manualProducts": items,
    })
}

pub fn put_body(ids: &[&str]) -> Value {
    json!({"payment_method": "TARJETA", "product_ids": ids})
}

pub fn admin_claims_for(seed: &Seed) -> String {
    node_token(seed.id, &seed.email, &seed.name, "ADMIN")
}

pub async fn set_category(pool: &PgPool, product: &str, category: &str) {
    sqlx::query(r#"UPDATE "Products" SET "categoryId" = $1 WHERE id = $2"#)
        .bind(category)
        .bind(product)
        .execute(pool)
        .await
        .unwrap();
}

pub async fn set_category_status(pool: &PgPool, category: &str, status: &str) {
    sqlx::query(r#"UPDATE "Categories" SET status = $1::text::"CategoryStatus" WHERE id = $2"#)
        .bind(status)
        .bind(category)
        .execute(pool)
        .await
        .unwrap();
}

pub async fn set_price(pool: &PgPool, product: &str, price: &str) {
    sqlx::query(r#"UPDATE "Products" SET price = $1::text::numeric WHERE id = $2"#)
        .bind(price)
        .bind(product)
        .execute(pool)
        .await
        .unwrap();
}

pub async fn stock_of(pool: &PgPool, id: &str) -> i32 {
    sqlx::query_scalar(r#"SELECT stock FROM "Products" WHERE id = $1"#)
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

pub async fn state_of(pool: &PgPool, id: &str) -> String {
    sqlx::query_scalar(r#"SELECT state::text FROM "Products" WHERE id = $1"#)
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

pub async fn product_snapshot(pool: &PgPool) -> Vec<Value> {
    sqlx::query_scalar(r#"SELECT to_jsonb(p) FROM "Products" p ORDER BY id"#)
        .fetch_all(pool)
        .await
        .unwrap()
}

pub async fn sale_ids(pool: &PgPool) -> Vec<String> {
    sqlx::query_scalar(r#"SELECT id FROM "Sales" ORDER BY id"#)
        .fetch_all(pool)
        .await
        .unwrap()
}

pub async fn sale_count(pool: &PgPool) -> i64 {
    sqlx::query_scalar(r#"SELECT count(*) FROM "Sales""#)
        .fetch_one(pool)
        .await
        .unwrap()
}

pub async fn the_only_sale(pool: &PgPool) -> String {
    let mut ids = sale_ids(pool).await;
    assert_eq!(ids.len(), 1, "ventas: {ids:?}");
    ids.remove(0)
}

pub async fn sale_row(pool: &PgPool, id: &str) -> Option<Value> {
    sqlx::query_scalar(
        r#"SELECT to_jsonb(s) || jsonb_build_object('total_text', s.total::text, 'tax_text', s.tax::text)
           FROM "Sales" s WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .unwrap()
}

pub async fn links_of(pool: &PgPool, sale: &str) -> Vec<String> {
    sqlx::query_scalar(r#"SELECT "A" FROM "_ProductsToSales" WHERE "B" = $1 ORDER BY 1"#)
        .bind(sale)
        .fetch_all(pool)
        .await
        .unwrap()
}

pub async fn link(pool: &PgPool, sale: &str, product: &str) {
    sqlx::query(r#"INSERT INTO "_ProductsToSales" ("A", "B") VALUES ($1, $2)"#)
        .bind(product)
        .bind(sale)
        .execute(pool)
        .await
        .unwrap();
}

pub async fn created_within_a_minute_of_now(pool: &PgPool, id: &str) -> bool {
    sqlx::query_scalar(
        r#"SELECT created_at BETWEEN now() - interval '1 minute' AND now() + interval '1 minute'
           FROM "Sales" WHERE id = $1"#,
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

pub async fn created_local_date(pool: &PgPool, id: &str) -> String {
    sqlx::query_scalar(AssertSqlSafe(format!(
        r#"SELECT to_char(created_at AT TIME ZONE '{BA}', 'YYYY-MM-DD') FROM "Sales" WHERE id = $1"#
    )))
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

pub async fn created_time_gap_secs(pool: &PgPool, id: &str) -> f64 {
    sqlx::query_scalar(AssertSqlSafe(format!(
        r#"SELECT abs(extract(epoch from ((created_at AT TIME ZONE '{BA}')::time
                                         - (now() AT TIME ZONE '{BA}')::time)))::float8
           FROM "Sales" WHERE id = $1"#
    )))
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

pub async fn local_day(pool: &PgPool, offset_days: i32) -> String {
    sqlx::query_scalar(AssertSqlSafe(format!(
        r#"SELECT to_char((now() AT TIME ZONE '{BA}') + make_interval(days => $1), 'YYYY-MM-DD')"#
    )))
    .bind(offset_days)
    .fetch_one(pool)
    .await
    .unwrap()
}

pub struct SaleSeed<'a> {
    pub id: &'a str,
    pub method: &'a str,
    pub source: &'a str,
    pub created_at: &'a str,
    pub total: &'a str,
    pub tax: &'a str,
    pub user_id: Option<i32>,
    pub manual: bool,
    pub items: Value,
    pub manual_products: Value,
    pub payment_methods: Value,
}

impl<'a> SaleSeed<'a> {
    pub fn new(id: &'a str, created_at: &'a str) -> Self {
        Self {
            id,
            method: "EFECTIVO",
            source: "CAJA",
            created_at,
            total: "0",
            tax: "0",
            user_id: None,
            manual: false,
            items: json!([]),
            manual_products: json!([]),
            payment_methods: json!([]),
        }
    }
}

pub fn at(iso: &str) -> String {
    format!("timestamptz '{iso}'")
}

pub async fn seed_sale(pool: &PgPool, s: &SaleSeed<'_>) {
    sqlx::query(AssertSqlSafe(format!(
        r#"INSERT INTO "Sales"
             (id, payment_method, source, created_at, "userId", total, tax, "loadedManually",
              "manualProducts", "paymentMethods", items)
           VALUES ($1, $2::text::"PaymentMethod", $3::text::"SaleSource", {}, $4,
                   $5::text::numeric, $6::text::numeric, $7, $8, $9, $10)"#,
        s.created_at
    )))
    .bind(s.id)
    .bind(s.method)
    .bind(s.source)
    .bind(s.user_id)
    .bind(s.total)
    .bind(s.tax)
    .bind(s.manual)
    .bind(&s.manual_products)
    .bind(&s.payment_methods)
    .bind(&s.items)
    .execute(pool)
    .await
    .unwrap();
}

pub async fn quick_sale(pool: &PgPool, id: &str, created_at: &str, source: &str, total: &str) {
    seed_sale(
        pool,
        &SaleSeed {
            source,
            total,
            ..SaleSeed::new(id, created_at)
        },
    )
    .await;
}

pub async fn fill_user(pool: &PgPool, id: i32) {
    sqlx::query(
        r#"UPDATE "User" SET phone = '1122223333', shipping_street = 'Calle Secreta 99',
               shipping_city = 'Rosario', shipping_postal_code = '2000',
               shipping_province = 'Santa Fe', profile_image = 'avatar-secreto.png'
           WHERE id = $1"#,
    )
    .bind(id)
    .execute(pool)
    .await
    .unwrap();
}

pub const SENSITIVE: [&str; 8] = [
    "password",
    "$2b$",
    "1122223333",
    "Calle Secreta 99",
    "shipping_",
    "avatar-secreto.png",
    "profile_image",
    "\"role\"",
];

pub fn assert_no_sensitive(reply: &Reply) {
    let text = reply.text();
    for needle in SENSITIVE {
        assert!(!text.contains(needle), "filtra {needle}: {text}");
    }
}

pub async fn order(
    pool: &PgPool,
    id: &str,
    sale_id: Option<&str>,
    user_id: Option<i32>,
    receipt: Option<&str>,
) {
    sqlx::query(
        r#"INSERT INTO "Orders"
             (id, "userId", items, total, payment_method, created_at, buyer_email, buyer_name,
              "saleId", transfer_receipt_path, buyer_phone, subtotal, status, buyer_street,
              buyer_city, buyer_postal_code, buyer_province)
           VALUES ($1, $2, '[{"id":"p1","quantity":1}]'::jsonb, 50.00, 'TRANSFERENCIA',
                   timestamptz '2024-06-07 08:09:10.111+00', 'comprador@mail.test', 'Comprador',
                   $3, $4, '1133334444', 45.00, 'PAID'::"OrderStatus", 'Calle 1', 'Rosario',
                   '2000', 'Santa Fe')"#,
    )
    .bind(id)
    .bind(user_id)
    .bind(sale_id)
    .bind(receipt)
    .execute(pool)
    .await
    .unwrap();
}

pub fn order_json(
    id: &str,
    sale_id: Option<&str>,
    user_id: Option<i32>,
    receipt: Option<&str>,
) -> Value {
    json!({
        "id": id,
        "userId": user_id,
        "items": [{"id": "p1", "quantity": 1}],
        "total": "50",
        "payment_method": "TRANSFERENCIA",
        "created_at": ORDER_CREATED_AT,
        "buyer_email": "comprador@mail.test",
        "buyer_name": "Comprador",
        "saleId": sale_id,
        "transfer_receipt_path": receipt,
        "buyer_phone": "1133334444",
        "subtotal": "45",
        "status": "PAID",
        "buyer_street": "Calle 1",
        "buyer_city": "Rosario",
        "buyer_postal_code": "2000",
        "buyer_province": "Santa Fe",
    })
}

pub async fn order_sale_id(pool: &PgPool, id: &str) -> Option<String> {
    sqlx::query_scalar(r#"SELECT "saleId" FROM "Orders" WHERE id = $1"#)
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

pub async fn order_count(pool: &PgPool) -> i64 {
    sqlx::query_scalar(r#"SELECT count(*) FROM "Orders""#)
        .fetch_one(pool)
        .await
        .unwrap()
}

pub fn saved_id(reply: &Reply) -> String {
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let body = reply.json();
    assert_eq!(
        keys_of(&body),
        sorted(&["message", "saleId", "success"]),
        "{body}"
    );
    assert_eq!(body["success"], json!(true));
    assert_eq!(body["message"], json!(SALE_OK_MESSAGE));
    assert!(looks_like_cuid(&body["saleId"]), "{body}");
    body["saleId"].as_str().unwrap().to_string()
}

pub fn assert_validation(reply: &Reply, expected: &[(&str, &str, &str)]) {
    assert_app_error(reply, 400, "validation_error", "validation_error");
    let issues: Vec<Value> = expected
        .iter()
        .map(|(path, code, message)| json!({"path": path, "code": code, "message": message}))
        .collect();
    assert_eq!(
        reply.json()["details"],
        json!({"issues": issues}),
        "{}",
        reply.text()
    );
}

pub fn assert_insufficient(reply: &Reply, product: &str, requested: i64) {
    assert_app_error(reply, 409, "conflict", "insufficient_stock");
    assert_eq!(
        reply.json()["details"],
        json!({"product_id": product, "requested": requested}),
        "{}",
        reply.text()
    );
}

pub fn assert_sale_not_found(reply: &Reply) {
    assert_app_error(reply, 404, "sale_not_found", SALE_NOT_FOUND);
}

pub fn loose(value: &Value) -> Value {
    match value {
        Value::Number(n) => Value::Number(Number::from_f64(n.as_f64().unwrap()).unwrap()),
        Value::Array(items) => Value::Array(items.iter().map(loose).collect()),
        Value::Object(map) => {
            let mut out = Map::new();
            for (key, inner) in map {
                out.insert(key.clone(), loose(inner));
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

pub fn without_null_options(value: &Value) -> Value {
    match value {
        Value::Array(items) => Value::Array(items.iter().map(without_null_options).collect()),
        Value::Object(map) => {
            let mut out = Map::new();
            for (key, inner) in map {
                if key == "options" && inner.is_null() {
                    continue;
                }
                out.insert(key.clone(), inner.clone());
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

pub fn assert_json_loose(actual: &Value, expected: &Value) {
    assert_eq!(
        loose(&without_null_options(actual)),
        loose(&without_null_options(expected)),
        "actual: {actual}"
    );
}

pub fn assert_numbers(actual: &Value, expected: &Value, path: &str) {
    match (actual, expected) {
        (Value::Number(a), Value::Number(e)) => {
            if e.is_i64() || e.is_u64() {
                assert!(
                    a.is_i64() || a.is_u64(),
                    "{path}: se esperaba el entero {e} y vino {a}"
                );
                assert_eq!(a, e, "{path}");
            } else {
                let (a, e) = (a.as_f64().unwrap(), e.as_f64().unwrap());
                assert!(
                    (a - e).abs() <= 1e-9 * e.abs().max(1.0),
                    "{path}: se esperaba {e} y vino {a}"
                );
            }
        }
        (Value::Array(a), Value::Array(e)) => {
            assert_eq!(a.len(), e.len(), "{path}: largo; actual {actual}");
            for (index, (a, e)) in a.iter().zip(e).enumerate() {
                assert_numbers(a, e, &format!("{path}[{index}]"));
            }
        }
        (Value::Object(a), Value::Object(e)) => {
            assert_eq!(
                keys_of(actual),
                keys_of(expected),
                "{path}: claves; actual {actual}"
            );
            for (key, e) in e {
                assert_numbers(&a[key], e, &format!("{path}.{key}"));
            }
        }
        (a, e) => assert_eq!(a, e, "{path}"),
    }
}

pub async fn wait_for_mails(h: &Harness, count: usize) -> Vec<Email> {
    wait_for_sent(&h.mailer, count).await
}

pub async fn wait_for_sent(mailer: &MemMailer, count: usize) -> Vec<Email> {
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let sent = mailer.sent();
            if sent.len() >= count {
                return sent;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("no llegaron {count} mails; enviados: {:?}", mailer.sent()))
}

pub struct Direct {
    pub state: AppState,
    pub mailer: Arc<MemMailer>,
    pub pool: PgPool,
}

pub fn direct(pool: PgPool) -> Direct {
    direct_with(dev_config(), pool)
}

pub fn direct_with(config: Config, pool: PgPool) -> Direct {
    let mailer = Arc::new(MemMailer::new());
    let state = AppState::new(
        pool.clone(),
        config,
        Arc::new(MemStorage::new()),
        mailer.clone(),
    );
    Direct {
        state,
        mailer,
        pool,
    }
}

pub async fn wait_for_log(logs: &Capture, needle: &str) {
    tokio::time::timeout(Duration::from_secs(3), async {
        while !logs.raw().contains(needle) {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("el log no trae {needle}: {}", logs.raw()));
}

pub fn sorted_recipients(email: &Email) -> Vec<String> {
    let mut to = email.to.clone();
    to.sort();
    to
}

pub struct HangMailer;

#[async_trait]
impl Mailer for HangMailer {
    async fn send(&self, _email: Email) -> Result<(), MailError> {
        std::future::pending().await
    }
}

pub fn hanging_app(pool: PgPool) -> Router {
    let state = AppState::new(
        pool,
        dev_config(),
        Arc::new(MemStorage::new()),
        Arc::new(HangMailer),
    );
    cinnamon_api::app::build_app(state)
}

pub fn local_at(offset_days: i32, time: &str) -> String {
    format!(
        "(((now() AT TIME ZONE '{BA}')::date + ({offset_days})) + time '{time}') AT TIME ZONE '{BA}'"
    )
}

pub async fn day_sale(
    pool: &PgPool,
    id: &str,
    offset_days: i32,
    time: &str,
    source: &str,
    total: &str,
) {
    quick_sale(pool, id, &local_at(offset_days, time), source, total).await;
}

pub async fn wait_for_warn(logs: &Capture) -> Value {
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Some(event) = logs.events().into_iter().find(|e| e["level"] == "WARN") {
                return event;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("no hubo ningún warn: {}", logs.raw()))
}

pub fn settle_sale(mut sale: Value) -> Value {
    assert!(super::e1::is_iso_ms(&sale["created_at"]), "{sale}");
    sale["created_at"] = Value::Null;
    sale
}

pub fn by_id(mut items: Vec<Value>) -> Vec<Value> {
    items.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    items
}

pub fn sale_ids_of(reply: &Reply) -> Vec<String> {
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    reply.json()["sales"]
        .as_array()
        .unwrap_or_else(|| panic!("sin sales: {}", reply.text()))
        .iter()
        .map(|s| s["id"].as_str().unwrap().to_string())
        .collect()
}

pub fn strs(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}
