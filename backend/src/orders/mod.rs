mod mail;

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use rust_decimal::Decimal;
use serde_json::{Value, json};
use sqlx::{AssertSqlSafe, Postgres, Transaction};

use crate::auth::input::{js_number, js_truthy};
use crate::cart::js::{to_number, to_string};
use crate::error::AppError;
use crate::sales::money;
use crate::sales::{self, SaleItem, SaveSale, TIMESTAMP};
use crate::state::AppState;
use crate::store_settings::{self, Delivery};

pub const STATUSES: [&str; 7] = [
    "PENDING",
    "PAID",
    "PROCESSING",
    "SHIPPED",
    "DELIVERED",
    "CANCELLED",
    "REFUNDED",
];
const RECEIPT_TTL: Duration = Duration::from_secs(3600);

pub struct CreateItem {
    pub product_id: String,
    pub quantity: f64,
    pub options: Value,
}

pub struct Customer {
    pub name: String,
    pub email: String,
    pub phone: Option<String>,
    pub street: String,
    pub postal_code: String,
    pub city: String,
    pub province: Option<String>,
}

pub struct CreateOrder {
    pub items: Vec<CreateItem>,
    pub payment_method: String,
    pub customer: Customer,
    pub delivery_option_id: Option<String>,
    pub expected_total: Option<f64>,
}

pub fn order_not_found() -> AppError {
    AppError::not_found("order_not_found", "Pedido no encontrado")
}

pub fn forbidden() -> AppError {
    AppError::forbidden("forbidden", "No tenés permiso para realizar esta acción")
}

pub fn invalid_payment_method() -> AppError {
    AppError::bad_request("invalid_payment_method", "Método de pago inválido")
}

pub fn receipt_upload_failed() -> AppError {
    AppError::new(
        axum::http::StatusCode::INTERNAL_SERVER_ERROR,
        "receipt_upload_failed",
        "Error al subir el comprobante",
    )
}

fn invalid_customer_data() -> AppError {
    AppError::bad_request("invalid_customer_data", "Datos del cliente inválidos")
}

pub fn store_closed() -> AppError {
    AppError::conflict("store_closed", "Tienda por el momento no disponible")
}

fn delivery_unavailable() -> AppError {
    AppError::conflict(
        "delivery_unavailable",
        "Esa forma de entrega ya no está disponible. Elegí otra.",
    )
}

fn total_changed(subtotal: Decimal, cost: Decimal, total: Decimal) -> AppError {
    AppError::conflict(
        "total_changed",
        "El total cambió. Revisá tu pedido antes de confirmar.",
    )
    .with_details(json!({
        "subtotal": money::decimal_number(subtotal),
        "delivery_cost": money::decimal_number(cost),
        "total": money::decimal_number(total),
    }))
}

pub async fn ensure_open(state: &AppState) -> Result<(), AppError> {
    if store_settings::is_visible(&state.db).await? {
        Ok(())
    } else {
        Err(store_closed())
    }
}

fn invalid_products(missing: Vec<String>) -> AppError {
    AppError::bad_request("invalid_products", "Productos inválidos")
        .with_details(json!({ "missing_product_ids": missing }))
}

fn invalid_status() -> AppError {
    AppError::bad_request("invalid_status", "Estado inválido")
}

fn receipt_not_found() -> AppError {
    AppError::not_found("receipt_not_found", "Comprobante no encontrado")
}

fn field<'a>(value: Option<&'a Value>, key: &str) -> Option<&'a Value> {
    value
        .and_then(Value::as_object)
        .and_then(|map| map.get(key))
}

fn text_or_empty(value: Option<&Value>) -> String {
    match value {
        Some(value) if js_truthy(value) => to_string(Some(value)).trim().to_string(),
        _ => String::new(),
    }
}

fn optional_text(value: Option<&Value>) -> Option<String> {
    match value {
        Some(value) if js_truthy(value) => Some(to_string(Some(value)).trim().to_string()),
        _ => None,
    }
}

fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

pub fn is_buyer_email(email: &str) -> bool {
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    let clean = |part: &str| {
        !part.is_empty() && !part.contains('@') && !part.chars().any(char::is_whitespace)
    };
    if !clean(local) || !clean(domain) {
        return false;
    }
    domain
        .char_indices()
        .any(|(index, ch)| ch == '.' && index > 0 && index + 1 < domain.len())
}

fn js_or_one(value: Option<&Value>) -> f64 {
    let number = value.map_or(f64::NAN, to_number);
    if number == 0.0 || number.is_nan() {
        1.0
    } else {
        number
    }
}

pub fn parse_create(body: Option<&Value>) -> Result<CreateOrder, AppError> {
    let items = match field(body, "items") {
        Some(Value::Array(items)) if !items.is_empty() => items,
        _ => return Err(AppError::missing_fields(&["items"])),
    };
    let payment_method = text_or_empty(field(body, "payment_method"));
    if payment_method.is_empty() {
        return Err(AppError::missing_fields(&["payment_method"]));
    }
    let mut parsed = Vec::with_capacity(items.len());
    for item in items {
        if item.is_null() {
            return Err(AppError::internal(
                "Cannot read properties of null (reading 'product_id')",
            ));
        }
        let item = Some(item);
        parsed.push(CreateItem {
            product_id: to_string(field(item, "product_id")),
            quantity: js_or_one(field(item, "quantity")),
            options: match field(item, "options") {
                Some(options) if js_truthy(options) => options.clone(),
                _ => json!([]),
            },
        });
    }
    let customer = field(body, "customer").filter(|value| js_truthy(value));
    let get = |key: &str| text_or_empty(field(customer, key));
    let customer = Customer {
        name: get("name"),
        email: get("email"),
        phone: optional_text(field(customer, "phone")),
        street: get("street"),
        postal_code: get("postal_code"),
        city: get("city"),
        province: optional_text(field(customer, "province")),
    };
    if utf16_len(&customer.name) < 2 || !is_buyer_email(&customer.email) {
        return Err(invalid_customer_data());
    }
    let delivery_option_id = optional_text(field(body, "delivery_option_id"));
    let expected_total = match field(body, "expected_total") {
        None | Some(Value::Null) => None,
        Some(value) => Some(to_number(value)),
    };
    Ok(CreateOrder {
        items: parsed,
        payment_method,
        customer,
        delivery_option_id,
        expected_total,
    })
}

struct Chosen {
    name: String,
    kind: String,
    delivery: Option<Delivery>,
}

async fn choose_delivery(state: &AppState, id: Option<&str>) -> Result<Chosen, AppError> {
    let active = store_settings::active_deliveries(&state.db).await?;
    if active.is_empty() {
        return Ok(Chosen {
            name: "Entrega a coordinar".to_string(),
            kind: "shipping".to_string(),
            delivery: None,
        });
    }
    let Some(id) = id else {
        return Err(AppError::missing_fields(&["delivery_option_id"]));
    };
    let delivery = active
        .into_iter()
        .find(|delivery| delivery.id == id)
        .ok_or_else(delivery_unavailable)?;
    Ok(Chosen {
        name: delivery.name.clone(),
        kind: delivery.kind.clone(),
        delivery: Some(delivery),
    })
}

fn same_amount(left: Decimal, right: Decimal) -> bool {
    money::round_cents(left) == money::round_cents(right)
}

struct Product {
    title: String,
    price: Decimal,
    stock: i32,
}

struct Snapshot {
    id: String,
    title: String,
    price: Decimal,
    quantity: f64,
    options: Value,
    stock: i32,
}

impl Snapshot {
    fn json(&self) -> Value {
        json!({
            "id": self.id,
            "title": self.title,
            "price": money::decimal_number(self.price),
            "quantity": money::number(self.quantity),
            "options": self.options,
            "stock": self.stock,
        })
    }
}

fn non_empty(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|text| !text.is_empty())
}

fn stock_integer(quantity: f64) -> Result<i64, AppError> {
    if quantity.fract() == 0.0 && quantity >= 1.0 && quantity <= f64::from(i32::MAX) {
        Ok(quantity as i64)
    } else {
        Err(AppError::database_validation())
    }
}

async fn load_products(
    state: &AppState,
    ids: &[String],
) -> Result<HashMap<String, Product>, AppError> {
    let rows: Vec<(String, String, String, i32)> = sqlx::query_as(
        r#"SELECT id, title, price::text, stock FROM "Products" WHERE id = ANY($1)"#,
    )
    .bind(ids)
    .fetch_all(&state.db)
    .await?;
    let mut products = HashMap::new();
    for (id, title, price, stock) in rows {
        products.insert(
            id,
            Product {
                title,
                price: money::from_text(&price)?,
                stock,
            },
        );
    }
    Ok(products)
}

fn snapshots(
    items: &[CreateItem],
    products: &HashMap<String, Product>,
) -> Result<Vec<Snapshot>, AppError> {
    let ids: Vec<String> = items.iter().map(|i| i.product_id.clone()).collect();
    let snapshot: Vec<Snapshot> = items
        .iter()
        .filter_map(|item| {
            products.get(&item.product_id).map(|product| Snapshot {
                id: item.product_id.clone(),
                title: product.title.clone(),
                price: product.price,
                quantity: item.quantity.max(1.0),
                options: item.options.clone(),
                stock: product.stock,
            })
        })
        .collect();
    if snapshot.is_empty() {
        return Err(invalid_products(ids));
    }
    if snapshot.len() != items.len() {
        let found: HashSet<&str> = snapshot.iter().map(|s| s.id.as_str()).collect();
        let missing = ids
            .iter()
            .filter(|id| !found.contains(id.as_str()))
            .cloned()
            .collect();
        return Err(invalid_products(missing));
    }
    let short: Vec<Value> = snapshot
        .iter()
        .filter(|s| f64::from(s.stock) < s.quantity)
        .map(|s| {
            json!({
                "product_id": s.id,
                "title": s.title,
                "available": s.stock,
                "requested": money::number(s.quantity),
            })
        })
        .collect();
    if !short.is_empty() {
        return Err(
            AppError::conflict("insufficient_stock", "Stock insuficiente")
                .with_details(json!({ "out_of_stock": short })),
        );
    }
    Ok(snapshot)
}

fn grouped(snapshot: &[Snapshot]) -> Result<Vec<(String, i64)>, AppError> {
    let mut order: Vec<(String, i64)> = Vec::new();
    let mut index: HashMap<&str, usize> = HashMap::new();
    for line in snapshot {
        let quantity = stock_integer(line.quantity)?;
        match index.get(line.id.as_str()) {
            Some(position) => order[*position].1 += quantity,
            None => {
                index.insert(&line.id, order.len());
                order.push((line.id.clone(), quantity));
            }
        }
    }
    Ok(order)
}

async fn existing_user(state: &AppState, user_id: Option<i32>) -> Result<Option<i32>, AppError> {
    let Some(id) = user_id else {
        return Ok(None);
    };
    let found: Option<i32> = sqlx::query_scalar(r#"SELECT id FROM "User" WHERE id = $1"#)
        .bind(id)
        .fetch_optional(&state.db)
        .await?;
    Ok(found)
}

async fn save_buyer(
    tx: &mut Transaction<'_, Postgres>,
    user_id: i32,
    customer: &Customer,
) -> Result<(), AppError> {
    sqlx::query(
        r#"UPDATE "User" SET phone = COALESCE($2, phone),
             shipping_street = COALESCE($3, shipping_street),
             shipping_postal_code = COALESCE($4, shipping_postal_code),
             shipping_city = COALESCE($5, shipping_city),
             shipping_province = COALESCE($6, shipping_province),
             updated_at = now()
           WHERE id = $1"#,
    )
    .bind(user_id)
    .bind(non_empty(&customer.phone))
    .bind(Some(customer.street.as_str()).filter(|t| !t.is_empty()))
    .bind(Some(customer.postal_code.as_str()).filter(|t| !t.is_empty()))
    .bind(Some(customer.city.as_str()).filter(|t| !t.is_empty()))
    .bind(non_empty(&customer.province))
    .execute(&mut **tx)
    .await?;
    let cart: Option<i32> = sqlx::query_scalar(r#"SELECT id FROM "Cart" WHERE "userId" = $1"#)
        .bind(user_id)
        .fetch_optional(&mut **tx)
        .await?;
    if let Some(cart) = cart {
        sqlx::query(r#"DELETE FROM "OrderItems" WHERE "cartId" = $1"#)
            .bind(cart)
            .execute(&mut **tx)
            .await?;
        sqlx::query(r#"UPDATE "Cart" SET total = 0 WHERE id = $1"#)
            .bind(cart)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

fn normalized_method(method: &str) -> String {
    let upper = method.to_uppercase();
    if upper == "EN_LOCAL" {
        "EFECTIVO".to_string()
    } else {
        upper
    }
}

pub async fn create(
    state: &AppState,
    user_id: Option<i32>,
    input: CreateOrder,
) -> Result<Value, AppError> {
    let chosen = choose_delivery(state, input.delivery_option_id.as_deref()).await?;
    let mut customer = input.customer;
    if chosen.kind == "pickup" {
        customer.street = String::new();
        customer.city = String::new();
        customer.postal_code = String::new();
        customer.province = None;
    } else if utf16_len(&customer.street) < 3
        || utf16_len(&customer.city) < 2
        || utf16_len(&customer.postal_code) < 3
    {
        return Err(invalid_customer_data());
    }
    let ids: Vec<String> = input.items.iter().map(|i| i.product_id.clone()).collect();
    let products = load_products(state, &ids).await?;
    let snapshot = snapshots(&input.items, &products)?;
    let counts = grouped(&snapshot)?;
    let mut subtotal = Decimal::ZERO;
    for line in &snapshot {
        let quantity = Decimal::from(stock_integer(line.quantity)?);
        subtotal = money::add(subtotal, money::mul(line.price, quantity)?)?;
    }
    let (delivery_pricing, delivery_cost) = match &chosen.delivery {
        Some(delivery) => {
            let charge = delivery.charge(subtotal);
            (charge.pricing, charge.cost)
        }
        None => ("arrange".to_string(), Decimal::ZERO),
    };
    let total = money::add(subtotal, delivery_cost)?;
    if let Some(expected) = input.expected_total
        && !money::from_f64(expected).is_ok_and(|expected| same_amount(expected, total))
    {
        return Err(total_changed(subtotal, delivery_cost, total));
    }
    let method = normalized_method(&input.payment_method);
    let user_id = existing_user(state, user_id).await?;
    let items_json = Value::Array(snapshot.iter().map(Snapshot::json).collect());
    let order_id = cuid::cuid1();
    let customer = &customer;

    let mut tx = state.db.begin().await?;
    sqlx::query(
        r#"INSERT INTO "Orders"
             (id, "userId", items, total, subtotal, payment_method, buyer_email, buyer_phone,
              buyer_name, buyer_street, buyer_city, buyer_postal_code, buyer_province,
              delivery_name, delivery_kind, delivery_pricing, delivery_cost)
           VALUES ($1, $2, $3, $4::numeric, $5::numeric, $6, $7, $8, $9, $10, $11, $12, $13,
                   $14, $15, $16, $17::numeric)"#,
    )
    .bind(&order_id)
    .bind(user_id)
    .bind(&items_json)
    .bind(total.to_string())
    .bind(subtotal.to_string())
    .bind(&method)
    .bind(Some(customer.email.as_str()).filter(|t| !t.is_empty()))
    .bind(non_empty(&customer.phone))
    .bind(Some(customer.name.as_str()).filter(|t| !t.is_empty()))
    .bind(Some(customer.street.as_str()).filter(|t| !t.is_empty()))
    .bind(Some(customer.city.as_str()).filter(|t| !t.is_empty()))
    .bind(Some(customer.postal_code.as_str()).filter(|t| !t.is_empty()))
    .bind(non_empty(&customer.province))
    .bind(&chosen.name)
    .bind(&chosen.kind)
    .bind(&delivery_pricing)
    .bind(delivery_cost.to_string())
    .execute(&mut *tx)
    .await?;
    sales::decrement_stock(&mut tx, &counts).await?;
    if let Some(user_id) = user_id {
        save_buyer(&mut tx, user_id, customer).await?;
    }
    tx.commit().await?;

    let sale = SaveSale {
        payment_method: method,
        source: "WEB".to_string(),
        product_ids: ids,
        user_id: user_id.map(|id| id.to_string()),
        items: input
            .items
            .iter()
            .map(|item| SaleItem {
                product_id: item.product_id.clone(),
                quantity: item.quantity as i64,
                options: Some(item.options.clone()),
            })
            .collect(),
        skip_stock_decrement: true,
        ..Default::default()
    };
    match sales::save_sale(state, sale).await {
        Ok(sale_id) => {
            sqlx::query(r#"UPDATE "Orders" SET "saleId" = $2 WHERE id = $1"#)
                .bind(&order_id)
                .bind(&sale_id)
                .execute(&state.db)
                .await?;
        }
        Err(error) => {
            tracing::warn!(orderId = %order_id, err = %error, "order_sale_link_failed");
        }
    }

    let purchase = mail::Purchase {
        order_id: order_id.clone(),
        lines: snapshot
            .iter()
            .map(|line| mail::Line {
                title: format!("{} x{}", line.title, money::number(line.quantity)),
                amount: line.price * Decimal::from(line.quantity as i64),
            })
            .collect(),
        subtotal,
        delivery_name: chosen.name.clone(),
        delivery_pricing: delivery_pricing.clone(),
        delivery_cost,
        total,
        payment_method: input.payment_method.clone(),
        buyer_name: customer.name.clone(),
        buyer_email: customer.email.clone(),
    };
    let mail_state = state.clone();
    tokio::spawn(async move { mail::send(&mail_state, purchase).await });

    Ok(json!({
        "ok": true,
        "order_id": order_id,
        "subtotal": money::decimal_number(subtotal),
        "delivery_cost": money::decimal_number(delivery_cost),
        "total": money::decimal_number(total),
    }))
}

const DELIVERY_JSON: &str = r#"CASE WHEN o.delivery_name IS NULL THEN NULL ELSE
              json_build_object('name', o.delivery_name, 'kind', o.delivery_kind,
                'pricing', o.delivery_pricing,
                'cost', trim_scale(o.delivery_cost)::text) END"#;

fn row_fields() -> String {
    format!(
        r#"'id', o.id,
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
            'buyer_province', o.buyer_province,
            'delivery', {DELIVERY_JSON}"#
    )
}

fn query_number(raw: Option<&str>, default: &str) -> f64 {
    let text = raw.filter(|t| !t.is_empty()).unwrap_or(default);
    js_number(text).unwrap_or(f64::NAN)
}

fn whole(value: f64) -> Result<i64, AppError> {
    if value.is_finite() && value.fract() == 0.0 && value.abs() < 9_007_199_254_740_992.0 {
        Ok(value as i64)
    } else {
        Err(AppError::database_validation())
    }
}

fn total_pages(total: i64, take: i64) -> i64 {
    let pages = (total + take - 1) / take;
    if pages == 0 { 1 } else { pages }
}

pub async fn list_mine(
    state: &AppState,
    user_id: i32,
    page: Option<&str>,
    limit: Option<&str>,
) -> Result<Value, AppError> {
    let page = query_number(page, "1");
    let limit = query_number(limit, "10");
    let take = if limit.is_nan() {
        f64::NAN
    } else {
        limit.max(1.0)
    };
    let start = if page.is_nan() {
        f64::NAN
    } else {
        page.max(1.0)
    };
    let take = whole(take)?;
    let skip = whole((start - 1.0) * take as f64)?;
    if take <= 0 || skip < 0 {
        return Err(AppError::database_validation());
    }
    let sql = format!(
        r#"SELECT json_build_object(
             'id', o.id, 'items', o.items, 'total', trim_scale(o.total)::text,
             'subtotal', trim_scale(o.subtotal)::text, 'payment_method', o.payment_method,
             'status', o.status::text, 'transfer_receipt_path', o.transfer_receipt_path,
             'delivery', {DELIVERY_JSON},
             'created_at', to_char(o.created_at AT TIME ZONE 'UTC', {TIMESTAMP}),
             'createdAt', to_char(o.created_at AT TIME ZONE 'UTC', {TIMESTAMP}))
           FROM "Orders" o WHERE o."userId" = $1
           ORDER BY o.created_at DESC, o.id DESC LIMIT $2 OFFSET $3"#
    );
    let orders: Vec<Value> = sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(user_id)
        .bind(take)
        .bind(skip)
        .fetch_all(&state.db)
        .await?;
    let total: i64 = sqlx::query_scalar(r#"SELECT count(*) FROM "Orders" WHERE "userId" = $1"#)
        .bind(user_id)
        .fetch_one(&state.db)
        .await?;
    let pages = total_pages(total, take);
    Ok(json!({
        "ok": true,
        "orders": orders,
        "page": money::number(page),
        "total": total,
        "totalPages": pages,
        "hasNextPage": page < pages as f64,
        "hasPrevPage": page > 1.0,
    }))
}

pub struct AdminQuery {
    pub status: Option<String>,
    pub q: Option<String>,
    pub page: Option<String>,
    pub limit: Option<String>,
}

fn or_default(value: f64, default: f64) -> f64 {
    if value == 0.0 || value.is_nan() {
        default
    } else {
        value
    }
}

pub async fn list_admin(state: &AppState, query: AdminQuery) -> Result<Value, AppError> {
    let status = query.status.filter(|s| !s.is_empty() && s != "ALL");
    if let Some(status) = &status
        && !STATUSES.contains(&status.as_str())
    {
        return Err(AppError::database_validation());
    }
    let term = query
        .q
        .map(|q| q.trim().to_string())
        .filter(|q| !q.is_empty());
    let limit = or_default(query_number(query.limit.as_deref(), "20"), 20.0);
    let take = whole(limit.clamp(1.0, 100.0))?;
    let raw_page = or_default(query_number(query.page.as_deref(), "1"), 1.0);
    let page = raw_page.max(1.0);
    let skip = whole((page - 1.0) * take as f64)?;

    let filter = r#"($1::text IS NULL OR o.status::text = $1)
        AND ($2::text IS NULL OR strpos(lower(o.id), lower($2)) > 0
             OR strpos(lower(coalesce(o.buyer_email, '')), lower($2)) > 0
             OR strpos(lower(coalesce(o.buyer_name, '')), lower($2)) > 0
             OR strpos(lower(coalesce(o."saleId", '')), lower($2)) > 0)"#;
    let sql = format!(
        r#"SELECT json_build_object({},
             'user', (SELECT json_build_object('id', u.id, 'name', u.name, 'email', u.email)
                      FROM "User" u WHERE u.id = o."userId"),
             'sale', (SELECT json_build_object('id', s.id, 'source', s.source::text,
                        'payment_method', s.payment_method::text)
                      FROM "Sales" s WHERE s.id = o."saleId"))
           FROM "Orders" o WHERE {filter}
           ORDER BY o.created_at DESC, o.id DESC LIMIT $3 OFFSET $4"#,
        row_fields()
    );
    let orders: Vec<Value> = sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(&status)
        .bind(&term)
        .bind(take)
        .bind(skip)
        .fetch_all(&state.db)
        .await?;
    let total: i64 = sqlx::query_scalar(AssertSqlSafe(format!(
        r#"SELECT count(*) FROM "Orders" o WHERE {filter}"#
    )))
    .bind(&status)
    .bind(&term)
    .fetch_one(&state.db)
    .await?;
    let pages = total_pages(total, take);
    Ok(json!({
        "ok": true,
        "orders": orders,
        "pagination": {
            "total": total,
            "page": money::number(page),
            "limit": take,
            "totalPages": pages,
            "hasNextPage": raw_page < pages as f64,
            "hasPrevPage": raw_page > 1.0,
        },
    }))
}

pub async fn update_status(
    state: &AppState,
    id: &str,
    body: Option<&Value>,
) -> Result<Value, AppError> {
    let status = match field(body, "status") {
        Some(value) if js_truthy(value) => to_string(Some(value)).to_uppercase(),
        _ => String::new(),
    };
    if !STATUSES.contains(&status.as_str()) {
        return Err(invalid_status());
    }
    let sql = format!(
        r#"UPDATE "Orders" o SET status = $2::"OrderStatus" WHERE o.id = $1
           RETURNING json_build_object({})"#,
        row_fields()
    );
    let order: Option<Value> = sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(id)
        .bind(&status)
        .fetch_optional(&state.db)
        .await?;
    match order {
        Some(order) => Ok(json!({ "ok": true, "order": order })),
        None => Err(order_not_found()),
    }
}

pub struct OrderAccess {
    pub user_id: Option<i32>,
    pub payment_method: String,
    pub receipt: Option<String>,
}

pub async fn access(state: &AppState, id: &str) -> Result<OrderAccess, AppError> {
    let row: Option<(Option<i32>, String, Option<String>)> = sqlx::query_as(
        r#"SELECT "userId", payment_method, transfer_receipt_path FROM "Orders" WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?;
    let (user_id, payment_method, receipt) = row.ok_or_else(order_not_found)?;
    Ok(OrderAccess {
        user_id,
        payment_method,
        receipt,
    })
}

pub fn check_owner(
    order: &OrderAccess,
    user_id: Option<i32>,
    is_admin: bool,
) -> Result<(), AppError> {
    if is_admin {
        return Ok(());
    }
    match (user_id, order.user_id) {
        (Some(user), Some(owner)) if user == owner => Ok(()),
        (None, None) => Ok(()),
        _ => Err(forbidden()),
    }
}

pub fn receipt_key(order_id: &str) -> String {
    format!(
        "receipt-{order_id}-{}",
        jiff::Timestamp::now().as_millisecond()
    )
}

pub async fn store_receipt(
    state: &AppState,
    order_id: &str,
    bytes: Vec<u8>,
    content_type: &str,
) -> Result<Value, AppError> {
    let key = receipt_key(order_id);
    state
        .storage
        .put_receipt(&key, bytes, content_type)
        .await
        .map_err(|error| {
            tracing::error!(orderId = %order_id, error = %error, "receipt_upload_failed");
            receipt_upload_failed()
        })?;
    sqlx::query(r#"UPDATE "Orders" SET transfer_receipt_path = $2 WHERE id = $1"#)
        .bind(order_id)
        .bind(&key)
        .execute(&state.db)
        .await?;
    Ok(json!({ "ok": true, "path": key }))
}

pub async fn receipt_url(state: &AppState, order: &OrderAccess) -> Result<Value, AppError> {
    let Some(path) = order.receipt.as_deref().filter(|p| !p.is_empty()) else {
        return Err(receipt_not_found());
    };
    let url = state
        .storage
        .signed_url(path, RECEIPT_TTL)
        .await
        .map_err(|error| {
            tracing::error!(error = %error, "signed_url_failed");
            AppError::signed_url_failed()
        })?;
    Ok(json!({ "ok": true, "url": url }))
}

pub fn is_transfer(order: &OrderAccess) -> bool {
    order.payment_method.to_uppercase() == "TRANSFERENCIA"
}
