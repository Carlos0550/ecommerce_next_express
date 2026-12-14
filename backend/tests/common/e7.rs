#![allow(dead_code)]

use std::path::Path;

use serde_json::{Value, json};
use sqlx::{AssertSqlSafe, PgPool};

use super::e1::{
    Harness, Part, assert_app_error, authed, multipart_body, png, seed_admin, seed_customer,
};
use super::e3::World;
use super::{MemStorage, Reply, Rq, dev_config};

pub const PRODUCTS: &str = "/api/products";
pub const BASE: &str = "http://storage.test/images";
pub const PRODUCT_KEYS: [&str; 12] = [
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
    "category",
];
pub const CATEGORY_KEYS: [&str; 7] = [
    "id",
    "title",
    "image",
    "created_at",
    "is_active",
    "status",
    "deleted_at",
];
pub const STATE_REASON: &str = "must be one of: active, inactive, draft, out_stock, deleted";

pub fn url(path: &str) -> String {
    format!("{PRODUCTS}{path}")
}

pub fn stored(key: &str) -> String {
    format!("{BASE}/{key}")
}

pub async fn world_in(pool: PgPool, dir: &Path) -> World {
    let mut config = dev_config();
    config.temp_uploads_dir = dir.to_string_lossy().to_string();
    world_with_storage(pool, dir, MemStorage::new(), config).await
}

pub async fn world_failing(pool: PgPool, dir: &Path) -> World {
    let mut config = dev_config();
    config.temp_uploads_dir = dir.to_string_lossy().to_string();
    world_with_storage(pool, dir, MemStorage::failing(), config).await
}

async fn world_with_storage(
    pool: PgPool,
    _dir: &Path,
    storage: MemStorage,
    config: cinnamon_api::config::Config,
) -> World {
    let h = Harness::with_storage(config, pool, storage);
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    let customer = seed_customer(&h.pool, "ana@tienda.com").await;
    World { h, admin, customer }
}

pub async fn category(
    pool: &PgPool,
    id: &str,
    title: &str,
    image: Option<&str>,
    status: &str,
    minute: i32,
) {
    sqlx::query(
        r#"INSERT INTO "Categories" (id, title, image, status, deleted_at, created_at)
           VALUES ($1, $2, $3, $4::"CategoryStatus",
                   CASE WHEN $4 = 'deleted' THEN TIMESTAMP '2024-01-01 00:00:00' END,
                   TIMESTAMPTZ '2024-01-01 00:00:00+00' + make_interval(mins => $5))"#,
    )
    .bind(id)
    .bind(title)
    .bind(image)
    .bind(status)
    .bind(minute)
    .execute(pool)
    .await
    .unwrap();
}

pub struct P<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub price: &'a str,
    pub stock: i32,
    pub state: &'a str,
    pub category: Option<&'a str>,
    pub images: Value,
    pub minute: i32,
    pub is_active: bool,
}

impl<'a> P<'a> {
    pub fn new(id: &'a str, minute: i32) -> Self {
        P {
            id,
            title: id,
            price: "10.00",
            stock: 5,
            state: "active",
            category: None,
            images: json!([]),
            minute,
            is_active: true,
        }
    }
}

pub async fn product(pool: &PgPool, p: P<'_>) {
    sqlx::query(
        r#"INSERT INTO "Products" (id, title, price, stock, state, "categoryId", images, created_at,
                                  is_active, description, tags, options)
           VALUES ($1, $2, $3::numeric, $4, $5::"ProductState", $6, $7,
                   TIMESTAMPTZ '2024-01-01 00:00:00+00' + make_interval(mins => $8), $9,
                   'descripción guardada', '["etiqueta"]'::jsonb, '[{"name":"Talle","values":["S"]}]'::jsonb)"#,
    )
    .bind(p.id)
    .bind(p.title)
    .bind(p.price)
    .bind(p.stock)
    .bind(p.state)
    .bind(p.category)
    .bind(p.images)
    .bind(p.minute)
    .bind(p.is_active)
    .execute(pool)
    .await
    .unwrap();
}

pub async fn row(pool: &PgPool, id: &str) -> Option<Value> {
    sqlx::query_scalar(
        r#"SELECT json_build_object('title', title, 'price', trim_scale(price)::text, 'stock', stock,
             'state', state::text, 'categoryId', "categoryId", 'images', images,
             'description', description, 'tags', tags, 'options', options,
             'deleted_at', deleted_at IS NOT NULL,
             'deleted_recent', deleted_at > (now() AT TIME ZONE 'UTC') - interval '1 minute')
           FROM "Products" WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .unwrap()
}

pub async fn category_row(pool: &PgPool, id: &str) -> Option<Value> {
    sqlx::query_scalar(
        r#"SELECT json_build_object('title', title, 'image', image, 'status', status::text,
             'deleted', deleted_at IS NOT NULL) FROM "Categories" WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .unwrap()
}

pub async fn category_id(pool: &PgPool, title: &str) -> String {
    sqlx::query_scalar(r#"SELECT id FROM "Categories" WHERE title = $1"#)
        .bind(title)
        .fetch_one(pool)
        .await
        .unwrap()
}

pub async fn count(pool: &PgPool, table: &str) -> i64 {
    sqlx::query_scalar(AssertSqlSafe(format!(r#"SELECT count(*) FROM "{table}""#)))
        .fetch_one(pool)
        .await
        .unwrap()
}

pub async fn order_item(pool: &PgPool, user_id: i32, product: &str) {
    let cart = match super::e2::cart_id(pool, user_id).await {
        Some(cart) => cart,
        None => super::e2::make_cart(pool, user_id, "0").await,
    };
    sqlx::query(r#"INSERT INTO "OrderItems" (id, "cartId", "productId") VALUES ($1, $2, $3)"#)
        .bind(format!("oi_{product}"))
        .bind(cart)
        .bind(product)
        .execute(pool)
        .await
        .unwrap();
}

pub async fn set_deleted(pool: &PgPool, id: &str, days_ago: i32) {
    sqlx::query(
        r#"UPDATE "Products" SET state = 'deleted',
             deleted_at = (now() AT TIME ZONE 'UTC') - make_interval(days => $2) WHERE id = $1"#,
    )
    .bind(id)
    .bind(days_ago)
    .execute(pool)
    .await
    .unwrap();
}

pub fn text<'a>(name: &'a str, value: &str) -> Part<'a> {
    Part {
        name,
        filename: None,
        content_type: None,
        data: value.as_bytes().to_vec(),
    }
}

pub fn image(name: &'static str) -> Part<'static> {
    Part {
        name,
        filename: Some("foto.png"),
        content_type: Some("image/png"),
        data: png(),
    }
}

pub fn file(
    name: &'static str,
    filename: &'static str,
    content_type: &'static str,
    data: Vec<u8>,
) -> Part<'static> {
    Part {
        name,
        filename: Some(filename),
        content_type: Some(content_type),
        data,
    }
}

pub fn form_rq(method: &str, path: &str, token: &str, parts: &[Part]) -> Rq {
    let (header, body) = multipart_body(parts);
    authed(method, path, token)
        .header("content-type", &header)
        .body(body)
}

pub async fn form(w: &World, method: &str, path: &str, parts: &[Part<'_>]) -> Reply {
    w.h.send(form_rq(method, path, &w.admin.token, parts)).await
}

pub fn fields(title: &str, price: &str, stock: &str) -> Vec<Part<'static>> {
    vec![
        text("title", title),
        text("price", price),
        text("stock", stock),
    ]
}

pub fn assert_invalid_payload(reply: &Reply, details: Value) {
    assert_app_error(reply, 400, "invalid_payload", "Datos inválidos");
    assert_eq!(reply.json()["details"], details, "{}", reply.text());
}

pub fn assert_missing(reply: &Reply, fields: &[&str]) {
    assert_app_error(
        reply,
        400,
        "missing_fields",
        &format!("Campos requeridos: {}", fields.join(", ")),
    );
}

pub fn assert_product_shape(product: &Value) {
    let mut keys: Vec<&str> = product
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort();
    let mut expected = PRODUCT_KEYS.to_vec();
    expected.sort();
    assert_eq!(keys, expected, "{product}");
}

pub fn ids(list: &Value) -> Vec<String> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap().to_string())
        .collect()
}

pub fn temp_files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}
