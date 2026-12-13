pub mod analytics;
pub(crate) mod dates;
pub(crate) mod mail;
pub(crate) mod money;
mod query;
pub mod schema;

use std::collections::HashMap;
use std::time::Duration;

use rust_decimal::Decimal;
use serde_json::{Map, Value, json};
use sqlx::{AssertSqlSafe, PgPool, Postgres, Transaction};

use crate::auth::input::js_truthy;
use crate::cart::js::{to_number, to_string};
use crate::error::AppError;
use crate::state::AppState;
use schema::{PAYMENT_METHODS, SOURCES};

pub use query::ListParams;

pub(crate) const TIMESTAMP: &str = r#"'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'"#;
const RECEIPT_TTL: Duration = Duration::from_secs(3600);

#[derive(Debug, Clone, Default)]
pub struct SaleItem {
    pub product_id: String,
    pub quantity: i64,
    pub options: Option<Value>,
}

#[derive(Debug, Clone)]
pub struct ManualProduct {
    pub quantity: i64,
    pub title: String,
    pub price: f64,
    pub options: Option<Value>,
}

#[derive(Debug, Clone)]
pub struct PaymentSplit {
    pub method: String,
    pub amount: f64,
}

#[derive(Debug, Clone, Default)]
pub struct SaveSale {
    pub payment_method: String,
    pub source: String,
    pub product_ids: Vec<String>,
    pub user_id: Option<String>,
    pub tax: Option<f64>,
    pub loaded_manually: bool,
    pub manual_products: Vec<ManualProduct>,
    pub payment_methods: Vec<PaymentSplit>,
    pub items: Vec<SaleItem>,
    pub sale_date: Option<String>,
    pub skip_stock_decrement: bool,
}

struct Line {
    id: String,
    title: String,
    price: Decimal,
    quantity: i64,
    options: Option<Value>,
}

impl Line {
    fn json(&self) -> Value {
        let mut map = Map::new();
        map.insert("id".to_string(), Value::String(self.id.clone()));
        map.insert("title".to_string(), Value::String(self.title.clone()));
        map.insert("price".to_string(), money::decimal_number(self.price));
        map.insert("quantity".to_string(), json!(self.quantity));
        if let Some(options) = &self.options {
            map.insert("options".to_string(), options.clone());
        }
        Value::Object(map)
    }
}

pub fn sale_not_found() -> AppError {
    AppError::not_found("sale_not_found", "Venta no encontrada")
}

fn product_not_found(id: &str) -> AppError {
    AppError::bad_request("product_not_found", format!("Producto no encontrado: {id}"))
        .with_details(json!({ "productId": id }))
}

fn insufficient_stock(id: &str, requested: i64) -> AppError {
    AppError::conflict("conflict", "insufficient_stock")
        .with_details(json!({ "product_id": id, "requested": requested }))
}

fn record_not_found() -> AppError {
    AppError::not_found("not_found", "Recurso no encontrado")
}

fn clamp_quantity(quantity: i64) -> i64 {
    quantity.max(1)
}

fn js_string_number(text: &str) -> f64 {
    let trimmed = text.trim();
    let lower = trimmed.to_ascii_lowercase();
    for (prefix, radix) in [("0x", 16), ("0o", 8), ("0b", 2)] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            return i64::from_str_radix(rest, radix).map_or(f64::NAN, |n| n as f64);
        }
    }
    crate::auth::input::js_number(text).unwrap_or(f64::NAN)
}

async fn existing_user(pool: &PgPool, raw: Option<&str>) -> Result<Option<i32>, AppError> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let number = js_string_number(raw);
    if number.is_nan()
        || number == 0.0
        || number.fract() != 0.0
        || number < f64::from(i32::MIN)
        || number > f64::from(i32::MAX)
    {
        return Ok(None);
    }
    let id = number as i32;
    let found: Option<i32> = sqlx::query_scalar(r#"SELECT id FROM "User" WHERE id = $1"#)
        .bind(id)
        .fetch_optional(pool)
        .await?;
    Ok(found)
}

fn sale_time(
    sale_date: Option<&str>,
    now: jiff::Timestamp,
    tz: &str,
) -> Result<jiff::Timestamp, AppError> {
    let Some(text) = sale_date.filter(|text| !text.is_empty()) else {
        return Ok(now);
    };
    let date = dates::parse_day(text).ok_or_else(dates::invalid_time_value)?;
    let clock = dates::local(now, tz)?;
    dates::instant(
        date.at(
            clock.hour(),
            clock.minute(),
            clock.second(),
            i32::from(clock.millisecond()) * 1_000_000,
        ),
        tz,
    )
}

pub(crate) async fn decrement_stock(
    tx: &mut Transaction<'_, Postgres>,
    counts: &[(String, i64)],
) -> Result<(), AppError> {
    for (id, quantity) in counts {
        let result = sqlx::query(
            r#"UPDATE "Products" SET stock = (stock::bigint - $2)::integer
               WHERE id = $1 AND stock::bigint >= $2"#,
        )
        .bind(id)
        .bind(*quantity)
        .execute(&mut **tx)
        .await?;
        if result.rows_affected() != 1 {
            return Err(insufficient_stock(id, *quantity));
        }
        sqlx::query(
            r#"UPDATE "Products"
               SET state = CASE WHEN stock = 0 THEN 'out_stock'::"ProductState" ELSE state END
               WHERE id = $1"#,
        )
        .bind(id)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

fn stock_counts(input: &SaveSale) -> Vec<(String, i64)> {
    let mut order: Vec<(String, i64)> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut add = |id: &str, quantity: i64| {
        if let Some(position) = index.get(id) {
            order[*position].1 += quantity;
        } else {
            index.insert(id.to_string(), order.len());
            order.push((id.to_string(), quantity));
        }
    };
    if input.items.is_empty() {
        for id in &input.product_ids {
            add(id, 1);
        }
    } else {
        for item in &input.items {
            add(&item.product_id, clamp_quantity(item.quantity));
        }
    }
    order
}

fn unique_ids(ids: impl Iterator<Item = String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    ids.filter(|id| seen.insert(id.clone())).collect()
}

async fn fetch_prices(
    pool: &PgPool,
    ids: &[String],
) -> Result<HashMap<String, (String, Decimal)>, AppError> {
    let rows: Vec<(String, String, String)> =
        sqlx::query_as(r#"SELECT id, title, price::text FROM "Products" WHERE id = ANY($1)"#)
            .bind(ids)
            .fetch_all(pool)
            .await?;
    let mut found = HashMap::new();
    for (id, title, price) in rows {
        found.insert(id, (title, money::from_text(&price)?));
    }
    Ok(found)
}

fn split_json(splits: &[PaymentSplit]) -> Value {
    Value::Array(
        splits
            .iter()
            .map(|split| json!({ "method": split.method, "amount": money::number(split.amount) }))
            .collect(),
    )
}

fn manual_json(items: &[ManualProduct]) -> Value {
    Value::Array(
        items
            .iter()
            .map(|item| {
                let mut map = Map::new();
                map.insert("quantity".to_string(), json!(item.quantity));
                map.insert("title".to_string(), Value::String(item.title.clone()));
                map.insert("price".to_string(), money::number(item.price));
                if let Some(options) = &item.options {
                    map.insert("options".to_string(), options.clone());
                }
                Value::Object(map)
            })
            .collect(),
    )
}

fn percent(tax: Option<f64>) -> f64 {
    match tax {
        Some(value) if value.is_finite() && value != 0.0 => value,
        _ => 0.0,
    }
}

fn totals(subtotal: Decimal, tax_percent: f64) -> Result<(Decimal, Decimal), AppError> {
    let rate = money::div(money::from_f64(tax_percent)?, Decimal::ONE_HUNDRED)?;
    let tax_amount = money::mul(subtotal, rate)?;
    let final_total = money::add(subtotal, tax_amount)?;
    Ok((tax_amount, final_total))
}

pub async fn save_sale(state: &AppState, input: SaveSale) -> Result<String, AppError> {
    let tz = state.config.app_tz.as_str();
    let is_manual = input.loaded_manually;
    let mut lines: Vec<Line> = Vec::new();
    let mut subtotal = Decimal::ZERO;
    if !is_manual {
        let incoming: Vec<(String, i64, Option<Value>)> = if input.items.is_empty() {
            input
                .product_ids
                .iter()
                .map(|id| (id.clone(), 1, Some(json!([]))))
                .collect()
        } else {
            input
                .items
                .iter()
                .map(|item| {
                    (
                        item.product_id.clone(),
                        clamp_quantity(item.quantity),
                        item.options.clone(),
                    )
                })
                .collect()
        };
        let ids = unique_ids(incoming.iter().map(|(id, _, _)| id.clone()));
        let found = fetch_prices(&state.db, &ids).await?;
        for (id, quantity, options) in incoming {
            let (title, price) = found.get(&id).ok_or_else(|| product_not_found(&id))?;
            let line_price = money::mul(*price, Decimal::from(quantity))?;
            subtotal = money::add(subtotal, line_price)?;
            lines.push(Line {
                id,
                title: title.clone(),
                price: line_price,
                quantity,
                options,
            });
        }
    } else {
        for item in &input.manual_products {
            let line_price =
                money::mul(Decimal::from(item.quantity), money::from_f64(item.price)?)?;
            subtotal = money::add(subtotal, line_price)?;
            lines.push(Line {
                id: String::new(),
                title: item.title.clone(),
                price: line_price,
                quantity: item.quantity,
                options: item.options.clone(),
            });
        }
    }
    let primary_method = input
        .payment_methods
        .first()
        .map(|split| split.method.clone())
        .filter(|method| !method.is_empty())
        .unwrap_or_else(|| input.payment_method.clone());
    let tax_percent = percent(input.tax);
    let (tax_amount, final_total) = totals(subtotal, tax_percent)?;
    let total = money::round_cents(final_total);
    let now = dates::now();
    let created_at = sale_time(input.sale_date.as_deref(), now, tz)?;
    let user_id = existing_user(&state.db, input.user_id.as_deref()).await?;
    let counts = if !is_manual && !input.skip_stock_decrement {
        stock_counts(&input)
    } else {
        Vec::new()
    };
    let link_ids: Vec<String> = if is_manual {
        Vec::new()
    } else {
        unique_ids(
            lines
                .iter()
                .map(|line| line.id.clone())
                .filter(|id| !id.is_empty()),
        )
    };
    let manual_products = is_manual.then(|| manual_json(&input.manual_products));
    let items_json = Value::Array(lines.iter().map(Line::json).collect());
    let sale_id = cuid::cuid1();

    let mut tx = state.db.begin().await?;
    sqlx::query(
        r#"INSERT INTO "Sales"
             (id, payment_method, source, "userId", total, tax, created_at, "loadedManually",
              "manualProducts", "paymentMethods", items)
           VALUES ($1, $2::"PaymentMethod", $3::"SaleSource", $4, $5::numeric, $6::numeric,
                   $7::timestamptz, $8, COALESCE($9::jsonb, '[]'::jsonb), $10::jsonb, $11::jsonb)"#,
    )
    .bind(&sale_id)
    .bind(&primary_method)
    .bind(&input.source)
    .bind(user_id)
    .bind(total.to_string())
    .bind(money::from_f64(tax_percent)?.to_string())
    .bind(dates::iso(created_at))
    .bind(is_manual)
    .bind(manual_products)
    .bind(split_json(&input.payment_methods))
    .bind(items_json)
    .execute(&mut *tx)
    .await?;
    if !link_ids.is_empty() {
        sqlx::query(r#"INSERT INTO "_ProductsToSales" ("A", "B") SELECT unnest($1::text[]), $2"#)
            .bind(&link_ids)
            .bind(&sale_id)
            .execute(&mut *tx)
            .await?;
    }
    decrement_stock(&mut tx, &counts).await?;
    tx.commit().await?;

    let message = mail::SaleMail {
        sale_id: sale_id.clone(),
        source: input.source.clone(),
        payment_method: primary_method,
        lines: lines
            .iter()
            .map(|line| mail::MailLine {
                title: line.title.clone(),
                quantity: line.quantity,
                options: line.options.clone(),
                price: line.price,
            })
            .collect(),
        subtotal,
        tax_percent,
        tax_amount,
        final_total: total,
        created_at,
        user_id,
    };
    let state = state.clone();
    tokio::spawn(async move {
        mail::send(&state, message).await;
    });
    Ok(sale_id)
}

fn product_object() -> String {
    format!(
        r#"json_build_object(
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
        )"#
    )
}

fn order_object() -> String {
    format!(
        r#"json_build_object(
            'id', o.id,
            'userId', o."userId",
            'items', o.items,
            'total', trim_scale(o.total)::text,
            'payment_method', o.payment_method,
            'created_at', to_char(o.created_at AT TIME ZONE 'UTC', {TIMESTAMP}),
            'buyer_email', o.buyer_email,
            'buyer_name', o.buyer_name,
            'saleId', o."saleId",
            'transfer_receipt_path', o.transfer_receipt_path,
            'buyer_phone', o.buyer_phone,
            'subtotal', trim_scale(o.subtotal)::text,
            'status', o.status::text,
            'buyer_street', o.buyer_street,
            'buyer_city', o.buyer_city,
            'buyer_postal_code', o.buyer_postal_code,
            'buyer_province', o.buyer_province
        )"#
    )
}

fn sale_select(with_orders: bool) -> String {
    let product = product_object();
    let orders = if with_orders {
        format!(
            r#",
            'orders', COALESCE(
                (SELECT json_agg({} ORDER BY o.created_at, o.id) FROM "Orders" o WHERE o."saleId" = s.id),
                '[]'::json)"#,
            order_object()
        )
    } else {
        String::new()
    };
    format!(
        r#"SELECT json_build_object(
            'id', s.id,
            'payment_method', s.payment_method::text,
            'source', s.source::text,
            'created_at', to_char(s.created_at AT TIME ZONE 'UTC', {TIMESTAMP}),
            'userId', s."userId",
            'total', trim_scale(s.total)::text,
            'tax', trim_scale(s.tax)::text,
            'loadedManually', s."loadedManually",
            'manualProducts', s."manualProducts",
            'paymentMethods', s."paymentMethods",
            'items', s.items,
            'products', COALESCE(
                (SELECT json_agg({product} ORDER BY p.id)
                   FROM "_ProductsToSales" l JOIN "Products" p ON p.id = l."A"
                  WHERE l."B" = s.id),
                '[]'::json),
            'user', (SELECT json_build_object('id', u.id, 'name', u.name, 'email', u.email)
                       FROM "User" u WHERE u.id = s."userId"){orders}
        ) FROM "Sales" s"#
    )
}

pub async fn list(state: &AppState, params: ListParams) -> Result<Value, AppError> {
    let tz = state.config.app_tz.as_str();
    let window = query::window(&params, tz)?;
    let mut filter =
        String::from(" WHERE s.created_at >= $1::timestamptz AND s.created_at <= $2::timestamptz");
    if params.pending {
        filter.push_str(" AND s.source = 'WEB'::\"SaleSource\"");
    }
    let start = dates::iso(window.start);
    let end = dates::iso(window.end);
    let (total, sum): (i64, Option<String>) = sqlx::query_as(AssertSqlSafe(format!(
        r#"SELECT count(*), trim_scale(sum(s.total))::text FROM "Sales" s{filter}"#
    )))
    .bind(&start)
    .bind(&end)
    .fetch_one(&state.db)
    .await?;
    let sql = format!(
        "{}{filter} ORDER BY s.created_at DESC, s.id ASC LIMIT $3 OFFSET $4",
        sale_select(true)
    );
    let sales: Vec<Value> = sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(&start)
        .bind(&end)
        .bind(window.take)
        .bind(window.skip)
        .fetch_all(&state.db)
        .await?;
    let total_pages = if total == 0 {
        1
    } else {
        (total + window.take - 1) / window.take
    };
    let sum_value = match (total, sum) {
        (0, _) | (_, None) => json!(0),
        (_, Some(text)) => Value::String(text),
    };
    Ok(json!({
        "success": true,
        "sales": sales,
        "pagination": {
            "total": total,
            "page": money::number(window.page),
            "limit": window.take,
            "totalPages": total_pages,
            "hasNextPage": window.page < total_pages as f64,
            "hasPrevPage": window.page > 1.0,
            "start_date": dates::format_day(window.start_day),
            "end_date": dates::format_day(window.end_day),
        },
        "totalSalesByDate": sum_value,
    }))
}

pub async fn receipt(state: &AppState, id: &str) -> Result<Value, AppError> {
    let path: Option<Option<String>> = sqlx::query_scalar(
        r#"SELECT transfer_receipt_path FROM "Orders" WHERE "saleId" = $1 LIMIT 1"#,
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?;
    let path = path
        .flatten()
        .filter(|path| !path.is_empty())
        .ok_or_else(|| AppError::not_found("receipt_not_found", "Comprobante no encontrado"))?;
    let url = state
        .storage
        .signed_url(&path, RECEIPT_TTL)
        .await
        .map_err(|error| {
            tracing::error!(error = %error, "createSignedUrl_failed");
            AppError::signed_url_failed()
        })?;
    Ok(json!({ "success": true, "url": url }))
}

pub async fn delete(state: &AppState, id: &str) -> Result<Value, AppError> {
    let exists: Option<String> = sqlx::query_scalar(r#"SELECT id FROM "Sales" WHERE id = $1"#)
        .bind(id)
        .fetch_optional(&state.db)
        .await?;
    if exists.is_none() {
        return Err(sale_not_found());
    }
    let mut tx = state.db.begin().await?;
    sqlx::query(r#"UPDATE "Orders" SET "saleId" = NULL WHERE "saleId" = $1"#)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(r#"DELETE FROM "Sales" WHERE id = $1"#)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(json!({ "success": true }))
}

fn property<'a>(value: &'a Value, key: &str) -> Result<Option<&'a Value>, AppError> {
    match value {
        Value::Null => Err(AppError::internal(format!(
            "Cannot read properties of null (reading '{key}')"
        ))),
        Value::Object(map) => Ok(map.get(key)),
        _ => Ok(None),
    }
}

fn truthy(value: Option<&Value>) -> bool {
    value.is_some_and(js_truthy)
}

fn non_empty_array(value: Option<&Value>) -> Option<&Vec<Value>> {
    match value {
        Some(Value::Array(items)) if !items.is_empty() => Some(items),
        _ => None,
    }
}

fn number_of(value: Option<&Value>) -> f64 {
    value.map_or(f64::NAN, to_number)
}

fn js_or_zero(value: f64) -> f64 {
    if value.is_nan() { 0.0 } else { value }
}

fn clamp_js_quantity(value: f64) -> f64 {
    let number = if value.is_nan() || value == 0.0 {
        1.0
    } else {
        value
    };
    number.max(1.0)
}

fn enum_value(value: &Value, options: &[&str]) -> Result<String, AppError> {
    match value {
        Value::String(text) if options.contains(&text.as_str()) => Ok(text.clone()),
        _ => Err(AppError::database_validation()),
    }
}

pub async fn update(state: &AppState, id: &str, body: Option<&Value>) -> Result<Value, AppError> {
    let tz = state.config.app_tz.as_str();
    let existing: Option<(String, String)> =
        sqlx::query_as(r#"SELECT source::text, payment_method::text FROM "Sales" WHERE id = $1"#)
            .bind(id)
            .fetch_optional(&state.db)
            .await?;
    let (existing_source, existing_method) = existing.ok_or_else(sale_not_found)?;
    if existing_source == "WEB" {
        return Err(AppError::bad_request(
            "edit_not_allowed_for_web",
            "No se puede editar una venta del canal web",
        ));
    }
    let body = body.ok_or_else(|| {
        AppError::internal("Cannot read properties of undefined (reading 'product_ids')")
    })?;
    let get = |key: &str| body.as_object().and_then(|map| map.get(key));
    let has_products = non_empty_array(get("product_ids")).is_some();
    let is_manual = truthy(get("loadedManually"));
    let has_manual = is_manual && non_empty_array(get("manualProducts")).is_some();
    if !truthy(get("payment_method")) || (!has_products && !has_manual) {
        return Err(AppError::bad_request("invalid_payload", "Datos inválidos"));
    }

    let mut subtotal = Decimal::ZERO;
    let mut link_ids: Vec<String> = Vec::new();
    let mut manual_items: Vec<Value> = Vec::new();
    if !is_manual {
        let incoming: Vec<(String, f64)> = match non_empty_array(get("items")) {
            Some(items) => {
                let mut out = Vec::new();
                for item in items {
                    let product_id = to_string(property(item, "product_id")?);
                    let quantity = clamp_js_quantity(number_of(property(item, "quantity")?));
                    out.push((product_id, quantity));
                }
                out
            }
            None => match get("product_ids") {
                Some(Value::Array(ids)) => {
                    ids.iter().map(|id| (to_string(Some(id)), 1.0)).collect()
                }
                _ => Vec::new(),
            },
        };
        let ids = unique_ids(incoming.iter().map(|(id, _)| id.clone()));
        let found = fetch_prices(&state.db, &ids).await?;
        for (id, quantity) in &incoming {
            if let Some((_, price)) = found.get(id) {
                let line = money::mul(*price, money::from_f64(*quantity)?)?;
                subtotal = money::add(subtotal, line)?;
            }
        }
        if found.len() != ids.len() {
            return Err(record_not_found());
        }
        link_ids = ids;
    } else {
        if let Some(Value::Array(items)) = get("manualProducts") {
            manual_items = items.clone();
        }
        for item in &manual_items {
            let quantity = number_of(property(item, "quantity")?);
            let price = number_of(property(item, "price")?);
            let line = money::mul(money::from_f64(quantity)?, money::from_f64(price)?)?;
            subtotal = money::add(subtotal, line)?;
        }
    }
    let tax_percent = js_or_zero(number_of(get("tax")));
    let (_, final_total) = totals(subtotal, tax_percent)?;
    let total = money::round_cents(final_total);

    let method_value = {
        let split = match get("payment_methods") {
            Some(Value::Array(items)) => items
                .first()
                .and_then(|first| first.as_object())
                .and_then(|map| map.get("method"))
                .filter(|value| js_truthy(value)),
            _ => None,
        };
        split
            .or(get("payment_method").filter(|value| js_truthy(value)))
            .cloned()
            .unwrap_or_else(|| Value::String(existing_method.clone()))
    };
    let payment_method = enum_value(&method_value, &PAYMENT_METHODS)?;
    let source_value = get("source")
        .filter(|value| js_truthy(value))
        .cloned()
        .unwrap_or_else(|| Value::String(existing_source.clone()));
    let source = enum_value(&source_value, &SOURCES)?;
    let splits = match get("payment_methods") {
        Some(Value::Array(items)) => Value::Array(items.clone()),
        _ => json!([]),
    };
    let created_at = match get("sale_date") {
        Some(Value::String(text)) => sale_time(Some(text), dates::now(), tz)?,
        Some(other) if js_truthy(other) => return Err(dates::invalid_time_value()),
        _ => dates::now(),
    };
    let manual_products = is_manual.then(|| Value::Array(manual_items));

    let mut tx = state.db.begin().await?;
    sqlx::query(
        r#"UPDATE "Sales"
           SET payment_method = $2::"PaymentMethod", source = $3::"SaleSource",
               tax = $4::numeric, total = $5::numeric, created_at = $6::timestamptz,
               "loadedManually" = $7, "manualProducts" = COALESCE($8::jsonb, "manualProducts"),
               "paymentMethods" = $9::jsonb
           WHERE id = $1"#,
    )
    .bind(id)
    .bind(&payment_method)
    .bind(&source)
    .bind(money::from_f64(tax_percent)?.to_string())
    .bind(total.to_string())
    .bind(dates::iso(created_at))
    .bind(is_manual)
    .bind(manual_products)
    .bind(splits)
    .execute(&mut *tx)
    .await?;
    sqlx::query(r#"DELETE FROM "_ProductsToSales" WHERE "B" = $1"#)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    if !link_ids.is_empty() {
        sqlx::query(r#"INSERT INTO "_ProductsToSales" ("A", "B") SELECT unnest($1::text[]), $2"#)
            .bind(&link_ids)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;

    let sql = format!("{} WHERE s.id = $1", sale_select(false));
    let sale: Value = sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(id)
        .fetch_one(&state.db)
        .await?;
    Ok(json!({ "success": true, "sale": sale }))
}
