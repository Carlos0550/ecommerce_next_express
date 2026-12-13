#![allow(dead_code)]

use serde_json::{Map, Value, json};
use sqlx::{AssertSqlSafe, PgPool};

use super::{Reply, Rq, e1::*};

pub const BIZ_REQUIRED: [&str; 5] = ["name", "email", "phone", "city", "state"];
pub const PALETTES: [&str; 8] = [
    "kuromi",
    "mono",
    "blush",
    "sage",
    "ocean",
    "sunset",
    "midnight",
    "argentina",
];
pub const PALETTE_MESSAGE: &str = "Paleta inválida. Valores: kuromi | mono | blush | sage | ocean | sunset | midnight | argentina";
pub const WA_SECRETS: [&str; 5] = [
    "wa-token-secreto",
    "wa-key-secreta",
    "wa-webhook-secreto",
    "5491155550000",
    "5491100000000",
];
pub const BIZ_KEYS: [&str; 16] = [
    "id",
    "name",
    "email",
    "phone",
    "address",
    "city",
    "state",
    "description",
    "business_image",
    "favicon",
    "type",
    "hero_image",
    "active_palette",
    "banner_config",
    "cc_vencimiento_dias",
    "bankData",
];
pub const EGRESO_UPDATED_AT: &str = "2024-02-01T00:00:00.000Z";
pub const INVALID_PAYLOAD: &str = "Datos inválidos";
pub const INVALID_DATE: &str = "Fecha inválida";
pub const DATE_PATTERN: &str = "Fecha inválida (YYYY-MM-DD)";
pub const EGRESO_METHODS: [&str; 5] = ["TARJETA", "EFECTIVO", "QR", "NINGUNO", "TRANSFERENCIA"];

pub struct World {
    pub h: Harness,
    pub admin: Seed,
    pub customer: Seed,
}

pub async fn world(pool: PgPool) -> World {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    let customer = seed_customer(&h.pool, "ana@tienda.com").await;
    World { h, admin, customer }
}

pub async fn world_with(h: Harness) -> World {
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    let customer = seed_customer(&h.pool, "ana@tienda.com").await;
    World { h, admin, customer }
}

impl World {
    pub async fn get(&self, path: &str) -> Reply {
        self.h.authed("GET", path, &self.admin.token).await
    }

    pub async fn delete(&self, path: &str) -> Reply {
        self.h.authed("DELETE", path, &self.admin.token).await
    }

    pub async fn send_json(&self, method: &str, path: &str, body: &Value) -> Reply {
        self.h
            .authed_json(method, path, &self.admin.token, body)
            .await
    }

    pub async fn anonymous(&self, path: &str) -> Reply {
        self.h.send(Rq::get(path)).await
    }
}

pub fn with(mut value: Value, key: &str, new: Value) -> Value {
    value.as_object_mut().unwrap().insert(key.to_string(), new);
    value
}

pub fn without(mut value: Value, key: &str) -> Value {
    value.as_object_mut().unwrap().shift_remove(key);
    value
}

pub fn keys_of(value: &Value) -> Vec<String> {
    let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    keys
}

pub fn sorted(keys: &[&str]) -> Vec<String> {
    let mut keys: Vec<String> = keys.iter().map(|k| k.to_string()).collect();
    keys.sort();
    keys
}

pub fn biz_body() -> Value {
    json!({
        "name": "Mi Tienda",
        "email": "mi@tienda.test",
        "phone": "1144443333",
        "city": "Rosario",
        "state": "Santa Fe",
    })
}

pub async fn insert_business(pool: &PgPool, id: &str) {
    sqlx::query(
        r#"INSERT INTO "BusinessData"
             (id, name, email, phone, address, city, state, description, type, active_palette,
              cc_vencimiento_dias, whatsapp_access_token, whatsapp_api_key, whatsapp_connected,
              whatsapp_enabled, whatsapp_phone_number, whatsapp_session_id,
              whatsapp_webhook_secret, whatsapp_allowed_remitents)
           VALUES ($1, 'Tienda Test', 'tienda@negocio.test', '1155550000', 'Calle Falsa 123',
                   'Rosario', 'Santa Fe', 'Somos una tienda', 'Indumentaria', 'mono', 45,
                   'wa-token-secreto', 'wa-key-secreta', true, true, '5491155550000', 7,
                   'wa-webhook-secreto', '5491100000000,5491100000001')"#,
    )
    .bind(id)
    .execute(pool)
    .await
    .unwrap();
}

pub fn seeded_business(id: &str) -> Value {
    json!({
        "id": id,
        "name": "Tienda Test",
        "email": "tienda@negocio.test",
        "phone": "1155550000",
        "address": "Calle Falsa 123",
        "city": "Rosario",
        "state": "Santa Fe",
        "description": "Somos una tienda",
        "type": "Indumentaria",
        "active_palette": "mono",
        "banner_config": null,
        "cc_vencimiento_dias": 45,
        "bankData": [],
    })
}

pub async fn set_text(pool: &PgPool, id: &str, column: &str, value: Option<&str>) {
    sqlx::query(AssertSqlSafe(format!(
        r#"UPDATE "BusinessData" SET "{column}" = $1 WHERE id = $2"#
    )))
    .bind(value)
    .bind(id)
    .execute(pool)
    .await
    .unwrap();
}

pub async fn set_banner(pool: &PgPool, id: &str, value: Option<Value>) {
    sqlx::query(r#"UPDATE "BusinessData" SET banner_config = $1 WHERE id = $2"#)
        .bind(value)
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
}

pub async fn set_palette(pool: &PgPool, id: &str, palette: &str) {
    set_text(pool, id, "active_palette", Some(palette)).await;
}

pub async fn insert_bank(
    pool: &PgPool,
    id: &str,
    business_id: &str,
    bank: &str,
    alias: Option<&str>,
    cbu: Option<&str>,
) {
    sqlx::query(
        r#"INSERT INTO "BusinessBankData" (id, bank_name, account_number, account_holder, "businessId", alias, cbu)
           VALUES ($1, $2, '000-111', 'Tienda SA', $3, $4, $5)"#,
    )
    .bind(id)
    .bind(bank)
    .bind(business_id)
    .bind(alias)
    .bind(cbu)
    .execute(pool)
    .await
    .unwrap();
}

pub fn bank_json(
    id: &str,
    business_id: &str,
    bank: &str,
    alias: Option<&str>,
    cbu: Option<&str>,
) -> Value {
    json!({
        "id": id,
        "bank_name": bank,
        "account_number": "000-111",
        "account_holder": "Tienda SA",
        "businessId": business_id,
        "alias": alias,
        "cbu": cbu,
    })
}

pub async fn snapshot(pool: &PgPool, id: &str) -> Option<Value> {
    sqlx::query_scalar(r#"SELECT to_jsonb(b) FROM "BusinessData" b WHERE id = $1"#)
        .bind(id)
        .fetch_optional(pool)
        .await
        .unwrap()
}

pub async fn all_businesses(pool: &PgPool) -> Vec<Value> {
    sqlx::query_scalar(r#"SELECT to_jsonb(b) FROM "BusinessData" b ORDER BY id"#)
        .fetch_all(pool)
        .await
        .unwrap()
}

pub async fn bank_rows(pool: &PgPool, business_id: &str) -> Vec<Value> {
    sqlx::query_scalar(
        r#"SELECT to_jsonb(b) FROM "BusinessBankData" b WHERE "businessId" = $1 ORDER BY bank_name"#,
    )
    .bind(business_id)
    .fetch_all(pool)
    .await
    .unwrap()
}

pub async fn business_count(pool: &PgPool) -> i64 {
    sqlx::query_scalar(r#"SELECT count(*) FROM "BusinessData""#)
        .fetch_one(pool)
        .await
        .unwrap()
}

pub async fn bank_count(pool: &PgPool) -> i64 {
    sqlx::query_scalar(r#"SELECT count(*) FROM "BusinessBankData""#)
        .fetch_one(pool)
        .await
        .unwrap()
}

pub fn normalized(mut value: Value) -> Value {
    if let Some(banks) = value.get_mut("bankData").and_then(Value::as_array_mut) {
        banks.sort_by(|a, b| {
            a["bank_name"]
                .as_str()
                .unwrap_or("")
                .cmp(b["bank_name"].as_str().unwrap_or(""))
        });
    }
    value
}

pub fn strip_ids(mut value: Value) -> Value {
    if let Some(object) = value.as_object_mut() {
        object.shift_remove("id");
        if let Some(banks) = object.get_mut("bankData").and_then(Value::as_array_mut) {
            for bank in banks {
                if let Some(bank) = bank.as_object_mut() {
                    bank.shift_remove("id");
                    bank.shift_remove("businessId");
                }
            }
        }
    }
    normalized(value)
}

pub fn assert_no_whatsapp(reply: &Reply) {
    let text = reply.text();
    for secret in WA_SECRETS {
        assert!(!text.contains(secret), "filtra {secret}: {text}");
    }
    assert!(!text.contains("whatsapp"), "filtra whatsapp: {text}");
    assert!(!text.contains("webhook"), "filtra webhook: {text}");
}

pub fn default_banner() -> Value {
    json!({
        "variant": "split-grid",
        "image_source": "auto-products",
        "eyebrow": "",
        "title_main": "",
        "title_accent": "",
        "subtitle": "",
        "cta_label": "",
        "cta_href": "",
        "product_ids": [],
        "custom_images": [],
    })
}

pub fn banner_with(overrides: Value) -> Value {
    let mut base = default_banner();
    let map: &mut Map<String, Value> = base.as_object_mut().unwrap();
    for (key, value) in overrides.as_object().unwrap() {
        map.insert(key.clone(), value.clone());
    }
    base
}

pub fn file_part<'a>(
    name: &'a str,
    filename: &'a str,
    content_type: &'a str,
    data: Vec<u8>,
) -> Part<'a> {
    Part {
        name,
        filename: Some(filename),
        content_type: Some(content_type),
        data,
    }
}

pub fn text_part<'a>(name: &'a str, value: &str) -> Part<'a> {
    Part {
        name,
        filename: None,
        content_type: None,
        data: value.as_bytes().to_vec(),
    }
}

pub fn upload_rq(token: &str, uri: &str, parts: &[Part]) -> Rq {
    let (header, body) = multipart_body(parts);
    authed("POST", uri, token)
        .header("content-type", &header)
        .body(body)
}

pub fn image_rq(token: &str, uri: &str, filename: &str, content_type: &str, data: Vec<u8>) -> Rq {
    upload_rq(
        token,
        uri,
        &[file_part("file", filename, content_type, data)],
    )
}

pub fn assert_stored_name(key: &str, prefix: &str, name: &str) {
    let rest = key
        .strip_prefix(prefix)
        .unwrap_or_else(|| panic!("key inesperada: {key} (prefijo {prefix})"));
    let (ms, tail) = rest
        .split_once('-')
        .unwrap_or_else(|| panic!("key sin nombre: {key}"));
    assert_eq!(ms.len(), 13, "{key}");
    assert!(ms.chars().all(|c| c.is_ascii_digit()), "{key}");
    assert_eq!(tail, name, "{key}");
}

pub fn assert_plain_error(reply: &Reply, error: &str, message: &str) {
    assert_eq!(reply.status.as_u16(), 400, "{}", reply.text());
    assert_eq!(reply.json(), json!({"error": error, "message": message}));
}

pub fn assert_invalid_payload(reply: &Reply, field_errors: Value) {
    assert_app_error(reply, 400, "invalid_payload", INVALID_PAYLOAD);
    assert_eq!(
        reply.json()["details"],
        json!({"formErrors": [], "fieldErrors": field_errors}),
        "{}",
        reply.text()
    );
}

pub fn assert_form_error(reply: &Reply, message: &str) {
    assert_app_error(reply, 400, "invalid_payload", INVALID_PAYLOAD);
    assert_eq!(
        reply.json()["details"],
        json!({"formErrors": [message], "fieldErrors": {}}),
        "{}",
        reply.text()
    );
}

pub fn expected_string(received: &str) -> String {
    format!("Invalid input: expected string, received {received}")
}

pub fn enum_message() -> String {
    r#"Invalid option: expected one of "TARJETA"|"EFECTIVO"|"QR"|"NINGUNO"|"TRANSFERENCIA""#
        .to_string()
}

pub fn date_pattern_message() -> String {
    r"Invalid string: must match pattern /^\d{4}-\d{2}-\d{2}$/".to_string()
}

pub async fn ecat(
    pool: &PgPool,
    id: &str,
    title: &str,
    created_at: &str,
    is_active: bool,
    status: &str,
    deleted_at: Option<&str>,
) {
    sqlx::query(
        r#"INSERT INTO "EgresosCategories" (id, title, description, color, created_at, is_active, status, deleted_at)
           VALUES ($1, $2, $3, '#112233', $4::text::timestamptz, $5, $6::text::"EgresoCategoryStatus",
                   $7::text::timestamp)"#,
    )
    .bind(id)
    .bind(title)
    .bind(format!("Desc de {id}"))
    .bind(created_at)
    .bind(is_active)
    .bind(status)
    .bind(deleted_at)
    .execute(pool)
    .await
    .unwrap();
}

pub async fn ecat_active(pool: &PgPool, id: &str, title: &str, created_at: &str) {
    ecat(pool, id, title, created_at, true, "active", None).await;
}

pub fn ecat_json(
    id: &str,
    title: &str,
    created_at: &str,
    is_active: bool,
    status: &str,
    deleted_at: Option<&str>,
) -> Value {
    json!({
        "id": id,
        "title": title,
        "description": format!("Desc de {id}"),
        "color": "#112233",
        "created_at": created_at,
        "is_active": is_active,
        "status": status,
        "deleted_at": deleted_at,
    })
}

pub fn ecat_active_json(id: &str, title: &str, created_at: &str) -> Value {
    ecat_json(id, title, created_at, true, "active", None)
}

pub struct EgresoSeed<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub description: Option<&'a str>,
    pub amount: &'a str,
    pub method: &'a str,
    pub category: &'a str,
    pub date: &'a str,
    pub created_at: &'a str,
    pub is_active: bool,
    pub deleted_at: Option<&'a str>,
    pub user_id: Option<i32>,
}

pub async fn egreso(pool: &PgPool, e: &EgresoSeed<'_>) {
    sqlx::query(
        r#"INSERT INTO "Egresos"
             (id, title, description, amount, payment_method, "categoryId", egreso_date, created_at,
              updated_at, is_active, deleted_at, "userId")
           VALUES ($1, $2, $3, $4::text::numeric, $5::text::"PaymentMethod", $6, $7::text::date,
                   $8::text::timestamptz, timestamptz '2024-02-01 00:00:00+00', $9,
                   $10::text::timestamp, $11)"#,
    )
    .bind(e.id)
    .bind(e.title)
    .bind(e.description)
    .bind(e.amount)
    .bind(e.method)
    .bind(e.category)
    .bind(e.date)
    .bind(e.created_at)
    .bind(e.is_active)
    .bind(e.deleted_at)
    .bind(e.user_id)
    .execute(pool)
    .await
    .unwrap();
}

pub async fn quick_egreso(pool: &PgPool, id: &str, category: &str, amount: &str, date: &str) {
    egreso(
        pool,
        &EgresoSeed {
            id,
            title: id,
            description: None,
            amount,
            method: "EFECTIVO",
            category,
            date,
            created_at: "2026-01-01T00:00:00.000Z",
            is_active: true,
            deleted_at: None,
            user_id: None,
        },
    )
    .await;
}

pub struct Eg {
    pub id: &'static str,
    pub title: &'static str,
    pub description: Option<&'static str>,
    pub amount: &'static str,
    pub shown: &'static str,
    pub method: &'static str,
    pub category: &'static str,
    pub date: &'static str,
    pub created_at: &'static str,
}

pub const CATEGORIES: [(&str, &str, &str); 2] = [
    ("cs", "Servicios", "2024-01-01T00:00:00.000Z"),
    ("ci", "Insumos", "2024-01-02T00:00:00.000Z"),
];

pub const DATASET: [Eg; 5] = [
    Eg {
        id: "a",
        title: "Luz mensual",
        description: Some("Factura de electricidad"),
        amount: "1500.00",
        shown: "1500",
        method: "TARJETA",
        category: "cs",
        date: "2026-03-10",
        created_at: "2026-03-11T10:00:00.000Z",
    },
    Eg {
        id: "b",
        title: "Internet",
        description: None,
        amount: "10.50",
        shown: "10.5",
        method: "EFECTIVO",
        category: "cs",
        date: "2026-03-10",
        created_at: "2026-03-12T10:00:00.000Z",
    },
    Eg {
        id: "c",
        title: "Resmas de papel",
        description: Some("Compra para la OFICINA"),
        amount: "2000.00",
        shown: "2000",
        method: "QR",
        category: "ci",
        date: "2026-02-28",
        created_at: "2026-03-01T10:00:00.000Z",
    },
    Eg {
        id: "d",
        title: "Café",
        description: Some("luz natural no"),
        amount: "300.25",
        shown: "300.25",
        method: "NINGUNO",
        category: "ci",
        date: "2026-03-31",
        created_at: "2026-04-01T09:00:00.000Z",
    },
    Eg {
        id: "e",
        title: "Seguro",
        description: None,
        amount: "99.99",
        shown: "99.99",
        method: "TRANSFERENCIA",
        category: "cs",
        date: "2026-01-15",
        created_at: "2026-01-16T09:00:00.000Z",
    },
];

pub async fn seed_dataset(pool: &PgPool, user_id: i32) {
    for (id, title, created) in CATEGORIES {
        ecat_active(pool, id, title, created).await;
    }
    for e in DATASET.iter() {
        egreso(
            pool,
            &EgresoSeed {
                id: e.id,
                title: e.title,
                description: e.description,
                amount: e.amount,
                method: e.method,
                category: e.category,
                date: e.date,
                created_at: e.created_at,
                is_active: true,
                deleted_at: None,
                user_id: Some(user_id),
            },
        )
        .await;
    }
    egreso(
        pool,
        &EgresoSeed {
            id: "x1",
            title: "Luz vieja",
            description: Some("borrado"),
            amount: "5000.00",
            method: "TARJETA",
            category: "cs",
            date: "2026-03-10",
            created_at: "2026-03-13T10:00:00.000Z",
            is_active: false,
            deleted_at: Some("2026-03-20T00:00:00"),
            user_id: Some(user_id),
        },
    )
    .await;
    egreso(
        pool,
        &EgresoSeed {
            id: "x2",
            title: "Luz apagada",
            description: Some("inactivo"),
            amount: "7000.00",
            method: "TARJETA",
            category: "cs",
            date: "2026-03-10",
            created_at: "2026-03-14T10:00:00.000Z",
            is_active: false,
            deleted_at: None,
            user_id: Some(user_id),
        },
    )
    .await;
}

pub fn expected_egreso(id: &str, user_id: i32) -> Value {
    let e = DATASET.iter().find(|e| e.id == id).unwrap();
    let (cat_id, cat_title, cat_created) = CATEGORIES.iter().find(|c| c.0 == e.category).unwrap();
    json!({
        "id": e.id,
        "title": e.title,
        "description": e.description,
        "amount": e.shown,
        "payment_method": e.method,
        "categoryId": e.category,
        "egreso_date": format!("{}T00:00:00.000Z", e.date),
        "created_at": e.created_at,
        "updated_at": EGRESO_UPDATED_AT,
        "is_active": true,
        "deleted_at": null,
        "userId": user_id,
        "category": ecat_active_json(cat_id, cat_title, cat_created),
    })
}

pub fn expected_items(ids: &[&str], user_id: i32) -> Value {
    Value::Array(ids.iter().map(|id| expected_egreso(id, user_id)).collect())
}

pub fn item_ids(reply: &Reply) -> Vec<String> {
    assert_eq!(reply.status.as_u16(), 200, "body: {}", reply.text());
    reply.json()["data"]["items"]
        .as_array()
        .unwrap_or_else(|| panic!("sin items: {}", reply.text()))
        .iter()
        .map(|i| i["id"].as_str().unwrap().to_string())
        .collect()
}

pub fn category_ids(reply: &Reply) -> Vec<String> {
    assert_eq!(reply.status.as_u16(), 200, "body: {}", reply.text());
    reply.json()["items"]
        .as_array()
        .unwrap_or_else(|| panic!("sin items: {}", reply.text()))
        .iter()
        .map(|i| i["id"].as_str().unwrap().to_string())
        .collect()
}

pub async fn egreso_row(pool: &PgPool, id: &str) -> Option<Value> {
    sqlx::query_scalar(
        r#"SELECT to_jsonb(e) || jsonb_build_object('egreso_date_text', e.egreso_date::text,
                                                   'amount_text', e.amount::text,
                                                   'touched', e.updated_at > timestamptz '2024-02-01 00:00:00+00')
           FROM "Egresos" e WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(pool)
    .await
    .unwrap()
}

pub async fn egreso_count(pool: &PgPool) -> i64 {
    sqlx::query_scalar(r#"SELECT count(*) FROM "Egresos""#)
        .fetch_one(pool)
        .await
        .unwrap()
}

pub async fn ecat_row(pool: &PgPool, id: &str) -> Option<Value> {
    sqlx::query_scalar(r#"SELECT to_jsonb(c) FROM "EgresosCategories" c WHERE id = $1"#)
        .bind(id)
        .fetch_optional(pool)
        .await
        .unwrap()
}

pub async fn ecat_count(pool: &PgPool) -> i64 {
    sqlx::query_scalar(r#"SELECT count(*) FROM "EgresosCategories""#)
        .fetch_one(pool)
        .await
        .unwrap()
}

pub async fn deleted_at_is_now(pool: &PgPool, table: &str, id: &str) -> bool {
    sqlx::query_scalar(AssertSqlSafe(format!(
        r#"SELECT deleted_at BETWEEN (now() AT TIME ZONE 'utc') - interval '2 minutes'
                                 AND (now() AT TIME ZONE 'utc') + interval '2 minutes'
           FROM "{table}" WHERE id = $1"#
    )))
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

pub fn egreso_body() -> Value {
    json!({
        "title": "Alquiler",
        "description": "Local de la calle",
        "amount": 1200,
        "payment_method": "TRANSFERENCIA",
        "category_id": "cs",
        "egreso_date": "2026-03-10",
    })
}
