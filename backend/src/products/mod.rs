pub mod drafts;
pub mod jobs;
pub mod urls;

use serde_json::{Map, Value, json};
use sqlx::AssertSqlSafe;

use crate::egresos::schema::{parse_float, query_number};
use crate::error::AppError;
use crate::http::upload::Upload;
use crate::sales::TIMESTAMP;
use crate::sales::money;
use crate::state::AppState;

pub const STATES: [&str; 5] = ["active", "inactive", "draft", "out_stock", "deleted"];
const SORTABLE: [(&str, &str); 10] = [
    ("id", "p.id"),
    ("title", "p.title"),
    ("price", "p.price"),
    ("is_active", "p.is_active"),
    ("created_at", "p.created_at"),
    ("categoryId", r#"p."categoryId""#),
    ("description", "p.description"),
    ("state", "p.state"),
    ("stock", "p.stock"),
    ("deleted_at", "p.deleted_at"),
];

pub type Body = Map<String, Value>;

pub fn product_not_found() -> AppError {
    AppError::not_found("product_not_found", "Producto no encontrado")
}

pub fn resource_not_found() -> AppError {
    AppError::not_found("not_found", "Recurso no encontrado")
}

fn already_deleted() -> AppError {
    AppError::bad_request("already_deleted", "El producto ya fue eliminado")
}

pub fn product_fields() -> String {
    format!(
        r#"'id', p.id, 'title', p.title, 'price', trim_scale(p.price)::text,
           'is_active', p.is_active,
           'created_at', to_char(p.created_at AT TIME ZONE 'UTC', {TIMESTAMP}),
           'images', p.images, 'categoryId', p."categoryId", 'state', p.state::text,
           'stock', p.stock, 'options', p.options,
           'deleted_at', to_char(p.deleted_at, {TIMESTAMP})"#
    )
}

pub fn category_object(alias: &str) -> String {
    format!(
        r#"json_build_object('id', {alias}.id, 'title', {alias}.title, 'image', {alias}.image,
           'created_at', to_char({alias}.created_at AT TIME ZONE 'UTC', {TIMESTAMP}),
           'is_active', {alias}.is_active, 'status', {alias}.status::text,
           'deleted_at', to_char({alias}.deleted_at, {TIMESTAMP}))"#
    )
}

fn with_category_sql() -> String {
    format!(
        r#"json_build_object({}, 'category',
             CASE WHEN c.id IS NULL THEN NULL ELSE {} END)"#,
        product_fields(),
        category_object("c")
    )
}

fn present(state: &AppState, mut product: Value) -> Value {
    let storage = state.storage.as_ref();
    if let Some(images) = product.get_mut("images") {
        urls::rewrite_images(storage, images);
    }
    if let Some(image) = product.get_mut("category").and_then(|c| c.get_mut("image")) {
        urls::rewrite_value(storage, image);
    }
    product
}

fn js_number(value: &Value) -> f64 {
    match value {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::String(s) => query_number(s).unwrap_or(f64::NAN),
        Value::Null => 0.0,
        Value::Array(items) => match items.as_slice() {
            [] => 0.0,
            [Value::String(s)] => query_number(s).unwrap_or(f64::NAN),
            [one @ (Value::Number(_) | Value::Bool(_) | Value::Null)] => match one {
                Value::Null => 0.0,
                other => js_number(other),
            },
            _ => f64::NAN,
        },
        Value::Object(_) => f64::NAN,
    }
}

pub fn parse_int(text: &str) -> f64 {
    let trimmed = text.trim_start();
    let (negative, digits) = match trimmed.as_bytes().first() {
        Some(b'-') => (true, &trimmed[1..]),
        Some(b'+') => (false, &trimmed[1..]),
        _ => (false, trimmed),
    };
    let end = digits
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(digits.len());
    if end == 0 {
        return f64::NAN;
    }
    let value: f64 = digits[..end].parse().unwrap_or(f64::NAN);
    if negative { -value } else { value }
}

fn blank(value: Option<&Value>) -> bool {
    matches!(value, None | Some(Value::Null)) || value == Some(&Value::String(String::new()))
}

pub struct Core {
    pub title: String,
    pub price: f64,
    pub stock: i64,
}

pub fn validate_core(body: &Body) -> Result<Core, AppError> {
    let title = match body.get("title") {
        Some(Value::String(t)) if !t.trim().is_empty() => t.trim().to_string(),
        _ => return Err(AppError::missing_fields(&["title"])),
    };
    let price = body.get("price");
    if blank(price) {
        return Err(AppError::missing_fields(&["price"]));
    }
    let price = match price {
        Some(Value::String(s)) => parse_float(s),
        Some(other) => js_number(other),
        None => f64::NAN,
    };
    if !price.is_finite() || price < 0.0 {
        return Err(AppError::invalid_payload(
            json!({"field": "price", "reason": "must be >= 0"}),
        ));
    }
    let stock = body.get("stock");
    if blank(stock) {
        return Err(AppError::missing_fields(&["stock"]));
    }
    let stock = match stock {
        Some(Value::String(s)) => parse_int(s),
        Some(other) => js_number(other),
        None => f64::NAN,
    };
    if !stock.is_finite() || stock < 0.0 || stock.fract() != 0.0 {
        return Err(AppError::invalid_payload(
            json!({"field": "stock", "reason": "must be integer >= 0"}),
        ));
    }
    Ok(Core {
        title,
        price,
        stock: stock as i64,
    })
}

fn stock_i32(stock: i64) -> Result<i32, AppError> {
    i32::try_from(stock).map_err(|_| AppError::database_validation())
}

fn derived_state(stock: i64) -> &'static str {
    if stock > 0 { "active" } else { "out_stock" }
}

async fn category_exists(state: &AppState, id: &str) -> Result<bool, AppError> {
    let found: Option<String> = sqlx::query_scalar(r#"SELECT id FROM "Categories" WHERE id = $1"#)
        .bind(id)
        .fetch_optional(&state.db)
        .await?;
    Ok(found.is_some())
}

pub async fn upload_image(
    state: &AppState,
    folder: &str,
    prefix: &str,
    file: Upload,
) -> Result<(String, String), AppError> {
    let millis = jiff::Timestamp::now().as_millisecond();
    let random: u32 = rand::random_range(0..1_000_000_000);
    let key = format!("{folder}/{prefix}-{millis}-{random}");
    state
        .storage
        .put(&key, file.bytes, &file.content_type)
        .await
        .map(|url| (key, url))
        .map_err(|error| {
            tracing::error!(error = %error, "product_image_upload_failed");
            AppError::image_upload_failed()
        })
}

async fn discard(state: &AppState, key: &str) {
    if let Err(error) = state.storage.delete(key).await {
        tracing::warn!(error = %error, key, "product_image_rollback_failed");
    }
}

pub async fn save_product(
    state: &AppState,
    body: &Body,
    file: Option<Upload>,
) -> Result<Value, AppError> {
    let core = validate_core(body)?;
    let category = match body.get("category_id") {
        Some(Value::String(id)) if !id.is_empty() => Some(id.clone()),
        _ => None,
    };
    if let Some(id) = &category
        && !category_exists(state, id).await?
    {
        return Err(resource_not_found());
    }
    let stock = stock_i32(core.stock)?;
    let price = money::from_f64(core.price)?;
    let uploaded = match file {
        Some(file) => Some(upload_image(state, "products", "product", file).await?),
        None => None,
    };
    let images: Vec<String> = uploaded.iter().map(|(_, url)| url.clone()).collect();
    let id = cuid::cuid1();
    let sql = format!(
        r#"INSERT INTO "Products" AS p (id, title, description, price, tags, "categoryId", images, state, stock, options)
           VALUES ($1, $2, '', $3::numeric, '[]'::jsonb, $4, $5, $6::"ProductState", $7, '[]'::jsonb)
           RETURNING json_build_object({})"#,
        product_fields()
    );
    let inserted: Result<Value, sqlx::Error> = sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(&id)
        .bind(&core.title)
        .bind(price.to_string())
        .bind(&category)
        .bind(json!(images))
        .bind(derived_state(core.stock))
        .bind(stock)
        .fetch_one(&state.db)
        .await;
    match inserted {
        Ok(product) => Ok(json!({ "ok": true, "product": product })),
        Err(error) => {
            if let Some((key, _)) = &uploaded {
                discard(state, key).await;
            }
            Err(error.into())
        }
    }
}

fn image_list(body: &Body, names: [&'static str; 2]) -> Result<Option<Vec<Value>>, AppError> {
    let Some((name, raw)) = names
        .iter()
        .find_map(|name| body.get(*name).filter(|v| !v.is_null()).map(|v| (*name, v)))
    else {
        return Ok(None);
    };
    let invalid = || AppError::invalid_payload(json!({"field": name, "reason": "invalid json"}));
    match raw {
        Value::Array(items) => Ok(Some(items.clone())),
        Value::String(text) if text.trim().is_empty() => Ok(Some(Vec::new())),
        Value::String(text) => match serde_json::from_str::<Value>(text) {
            Ok(Value::Array(items)) => Ok(Some(items)),
            _ => Err(invalid()),
        },
        _ => Err(invalid()),
    }
}

enum CategoryChange {
    Keep,
    Clear,
    Set(String),
}

pub async fn update_product(
    state: &AppState,
    id: &str,
    body: &Body,
    file: Option<Upload>,
) -> Result<Value, AppError> {
    let core = validate_core(body)?;
    let existing_list = image_list(body, ["existingImageUrls", "existing_image_urls"])?;
    let deleted_list =
        image_list(body, ["deletedImageUrls", "deleted_image_urls"])?.unwrap_or_default();
    let current: Option<(String, Value)> =
        sqlx::query_as(r#"SELECT state::text, images FROM "Products" WHERE id = $1"#)
            .bind(id)
            .fetch_optional(&state.db)
            .await?;
    let (current_state, current_images) = current.ok_or_else(product_not_found)?;
    if current_state == "deleted" {
        return Err(already_deleted());
    }
    let new_state = match body.get("state") {
        Some(Value::String(s)) if !s.is_empty() => {
            if !STATES.contains(&s.as_str()) {
                return Err(AppError::database_validation());
            }
            s.clone()
        }
        Some(Value::Null | Value::Bool(false)) | None => derived_state(core.stock).to_string(),
        Some(Value::String(_)) => derived_state(core.stock).to_string(),
        Some(_) => return Err(AppError::database_validation()),
    };
    let category = match body.get("category_id") {
        None => CategoryChange::Keep,
        Some(Value::String(s)) if !s.is_empty() => CategoryChange::Set(s.clone()),
        Some(Value::String(_) | Value::Null) => CategoryChange::Clear,
        Some(_) => return Err(AppError::database_validation()),
    };
    if let CategoryChange::Set(category) = &category
        && !category_exists(state, category).await?
    {
        return Err(resource_not_found());
    }
    let stock = stock_i32(core.stock)?;
    let price = money::from_f64(core.price)?;
    let mut images = match existing_list {
        Some(list) => list,
        None => current_images.as_array().cloned().unwrap_or_default(),
    };
    let uploaded = match file {
        Some(file) => Some(upload_image(state, "products", "product", file).await?),
        None => None,
    };
    if let Some((_, url)) = &uploaded {
        images.push(json!(url));
    }
    let (keep, category_id) = match category {
        CategoryChange::Keep => (true, None),
        CategoryChange::Clear => (false, None),
        CategoryChange::Set(id) => (false, Some(id)),
    };
    let updated = sqlx::query(
        r#"UPDATE "Products" SET title = $2, price = $3::numeric, stock = $4,
             state = $5::"ProductState", images = $6,
             "categoryId" = CASE WHEN $7 THEN "categoryId" ELSE $8 END
           WHERE id = $1"#,
    )
    .bind(id)
    .bind(&core.title)
    .bind(price.to_string())
    .bind(stock)
    .bind(&new_state)
    .bind(json!(images))
    .bind(keep)
    .bind(&category_id)
    .execute(&state.db)
    .await;
    if let Err(error) = updated {
        if let Some((key, _)) = &uploaded {
            discard(state, key).await;
        }
        return Err(error.into());
    }
    urls::delete_urls(state.storage.as_ref(), &deleted_list).await;
    Ok(json!({ "ok": true, "images": images }))
}

async fn live_state(state: &AppState, id: &str) -> Result<(), AppError> {
    let found: Option<String> =
        sqlx::query_scalar(r#"SELECT state::text FROM "Products" WHERE id = $1"#)
            .bind(id)
            .fetch_optional(&state.db)
            .await?;
    match found.as_deref() {
        None => Err(product_not_found()),
        Some("deleted") => Err(already_deleted()),
        Some(_) => Ok(()),
    }
}

pub async fn delete_product(state: &AppState, id: &str) -> Result<(), AppError> {
    live_state(state, id).await?;
    sqlx::query(
        r#"UPDATE "Products" SET state = 'deleted', deleted_at = now() AT TIME ZONE 'UTC' WHERE id = $1"#,
    )
    .bind(id)
    .execute(&state.db)
    .await?;
    Ok(())
}

pub fn check_state(value: &str) -> Result<(), AppError> {
    if STATES.contains(&value) {
        Ok(())
    } else {
        Err(AppError::invalid_payload(json!({
            "field": "state",
            "reason": format!("must be one of: {}", STATES.join(", ")),
        })))
    }
}

pub async fn change_status(state: &AppState, id: &str, new_state: &str) -> Result<(), AppError> {
    check_state(new_state)?;
    live_state(state, id).await?;
    sqlx::query(
        r#"UPDATE "Products" SET state = $2::"ProductState",
             deleted_at = CASE WHEN $2 = 'deleted' THEN now() AT TIME ZONE 'UTC' ELSE deleted_at END
           WHERE id = $1"#,
    )
    .bind(id)
    .bind(new_state)
    .execute(&state.db)
    .await?;
    Ok(())
}

pub async fn update_stock(state: &AppState, id: &str, raw: &str) -> Result<Value, AppError> {
    let quantity = parse_int(raw);
    if !quantity.is_finite() || quantity < 0.0 {
        return Err(AppError::bad_request(
            "invalid_stock",
            "Cantidad de stock inválida",
        ));
    }
    live_state(state, id).await?;
    let stock = stock_i32(quantity as i64)?;
    let new_state = derived_state(i64::from(stock));
    sqlx::query(r#"UPDATE "Products" SET stock = $2, state = $3::"ProductState" WHERE id = $1"#)
        .bind(id)
        .bind(stock)
        .bind(new_state)
        .execute(&state.db)
        .await?;
    Ok(json!({ "ok": true, "stock": stock, "state": new_state }))
}

pub struct ListQuery {
    pub page: f64,
    pub limit: f64,
    pub title: Vec<String>,
    pub category_id: Option<String>,
    pub is_active: Option<bool>,
    pub state: Option<String>,
    pub public: bool,
    pub sort_by: Option<String>,
    pub sort_order: Option<String>,
}

fn whole(value: f64) -> Result<i64, AppError> {
    if value.is_finite() && value.fract() == 0.0 {
        Ok(value as i64)
    } else {
        Err(AppError::database_validation())
    }
}

pub fn number_or(raw: Option<&str>, default: f64) -> f64 {
    match raw.and_then(query_number) {
        Some(n) if n != 0.0 && !n.is_nan() => n,
        _ => default,
    }
}

pub async fn list_products(state: &AppState, query: ListQuery) -> Result<Value, AppError> {
    let page = whole(query.page)?;
    let limit = whole(query.limit)?;
    let order = match query.sort_by.as_deref() {
        None => "p.created_at DESC, p.id DESC".to_string(),
        Some(key) => {
            let column = SORTABLE
                .iter()
                .find(|(name, _)| *name == key)
                .map(|(_, column)| *column)
                .ok_or_else(AppError::database_validation)?;
            let direction = if query.sort_order.as_deref() == Some("desc") {
                "DESC"
            } else {
                "ASC"
            };
            format!("{column} {direction}, p.id ASC")
        }
    };
    if let Some(s) = &query.state
        && !STATES.contains(&s.as_str())
    {
        return Err(AppError::database_validation());
    }
    let filter = r#"FROM "Products" p LEFT JOIN "Categories" c ON c.id = p."categoryId"
        WHERE (cardinality($1::text[]) = 0 OR EXISTS (
                 SELECT 1 FROM unnest($1::text[]) t WHERE strpos(lower(p.title), lower(t)) > 0))
          AND ($2::text IS NULL OR p."categoryId" = $2)
          AND ($3::bool IS NULL OR p.is_active = $3)
          AND ($4::text IS NULL OR p.state::text = $4)
          AND (NOT $5 OR (p.is_active AND p.state = 'active' AND p.stock > 0))"#;
    let total: i64 = sqlx::query_scalar(AssertSqlSafe(format!("SELECT count(*) {filter}")))
        .bind(&query.title)
        .bind(&query.category_id)
        .bind(query.is_active)
        .bind(&query.state)
        .bind(query.public)
        .fetch_one(&state.db)
        .await?;
    let rows: Vec<Value> = sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT {} {filter} ORDER BY {order} LIMIT $6 OFFSET $7",
        with_category_sql()
    )))
    .bind(&query.title)
    .bind(&query.category_id)
    .bind(query.is_active)
    .bind(&query.state)
    .bind(query.public)
    .bind(limit)
    .bind((page - 1) * limit)
    .fetch_all(&state.db)
    .await?;
    let products: Vec<Value> = rows.into_iter().map(|p| present(state, p)).collect();
    let mut pages = (total + limit - 1) / limit;
    if query.public && pages == 0 {
        pages = 1;
    }
    Ok(json!({
        "ok": true,
        "products": products,
        "pagination": {
            "total": total,
            "page": page,
            "limit": limit,
            "totalPages": pages,
            "hasNextPage": page < pages,
            "hasPrevPage": page > 1,
        },
    }))
}

pub async fn best_sellers(state: &AppState, limit: i64) -> Result<Value, AppError> {
    let sql = format!(
        r#"WITH sold AS (
             SELECT item ->> 'id' AS product_id,
                    sum((item ->> 'quantity')::numeric) AS units
             FROM "Sales" s,
                  jsonb_array_elements(
                    CASE WHEN jsonb_typeof(s.items) = 'array' THEN s.items ELSE '[]'::jsonb END
                  ) item
             WHERE s.source IN ('WEB', 'CAJA')
               AND s.created_at >= now() - interval '90 days'
               AND NOT EXISTS (
                 SELECT 1 FROM "Orders" o
                 WHERE o."saleId" = s.id AND o.status IN ('CANCELLED', 'REFUNDED'))
               AND jsonb_typeof(item -> 'id') = 'string'
               AND jsonb_typeof(item -> 'quantity') = 'number'
             GROUP BY item ->> 'id'
           )
           SELECT {} FROM sold
           JOIN "Products" p ON p.id = sold.product_id
           LEFT JOIN "Categories" c ON c.id = p."categoryId"
           WHERE sold.units > 0
             AND p.is_active AND p.state = 'active' AND p.stock > 0
           ORDER BY sold.units DESC, p.created_at DESC, p.id ASC
           LIMIT $1"#,
        with_category_sql()
    );
    let rows: Vec<Value> = sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(limit)
        .fetch_all(&state.db)
        .await?;
    let products: Vec<Value> = rows.into_iter().map(|p| present(state, p)).collect();
    Ok(json!({ "ok": true, "products": products }))
}

pub async fn selection(state: &AppState, ids: &[String]) -> Result<Value, AppError> {
    if ids.is_empty() {
        return Ok(json!({ "ok": true, "products": [] }));
    }
    let sql = format!(
        r#"SELECT {} FROM unnest($1::text[]) WITH ORDINALITY AS wanted(id, ord)
           JOIN "Products" p ON p.id = wanted.id
           LEFT JOIN "Categories" c ON c.id = p."categoryId"
           WHERE p.is_active AND p.state = 'active' AND p.stock > 0
           ORDER BY wanted.ord"#,
        with_category_sql()
    );
    let rows: Vec<Value> = sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(ids)
        .fetch_all(&state.db)
        .await?;
    let products: Vec<Value> = rows.into_iter().map(|p| present(state, p)).collect();
    Ok(json!({ "ok": true, "products": products }))
}

pub async fn public_product(state: &AppState, id: &str) -> Result<Value, AppError> {
    let sql = format!(
        r#"SELECT {} FROM "Products" p LEFT JOIN "Categories" c ON c.id = p."categoryId"
           WHERE p.id = $1 AND p.is_active AND p.state = 'active' AND p.stock > 0"#,
        with_category_sql()
    );
    let product: Option<Value> = sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(&state.db)
        .await?;
    let product = product.ok_or_else(product_not_found)?;
    Ok(json!({ "ok": true, "product": present(state, product) }))
}

pub async fn public_categories(state: &AppState) -> Result<Value, AppError> {
    let sql = format!(
        r#"SELECT {} FROM "Categories" c WHERE c.status = 'active' ORDER BY c.created_at, c.id"#,
        category_object("c")
    );
    let mut rows: Vec<Value> = sqlx::query_scalar(AssertSqlSafe(sql))
        .fetch_all(&state.db)
        .await?;
    for row in &mut rows {
        if let Some(image) = row.get_mut("image") {
            urls::rewrite_value(state.storage.as_ref(), image);
        }
    }
    Ok(json!({ "ok": true, "categories": rows }))
}

pub async fn admin_categories(state: &AppState) -> Result<Value, AppError> {
    let object = format!(
        r#"json_build_object('id', c.id, 'title', c.title, 'image', c.image,
                 'created_at', to_char(c.created_at AT TIME ZONE 'UTC', {TIMESTAMP}),
                 'is_active', c.is_active,
                 'status', CASE c.status WHEN 'active' THEN 1 WHEN 'inactive' THEN 2 ELSE 3 END,
                 'deleted_at', to_char(c.deleted_at, {TIMESTAMP}),
                 'products', coalesce((SELECT json_agg(json_build_object({}) ORDER BY p.created_at, p.id)
                                       FROM "Products" p WHERE p."categoryId" = c.id), '[]'::json))"#,
        product_fields()
    );
    let sql = format!(r#"SELECT {object} FROM "Categories" c ORDER BY c.created_at, c.id"#);
    let mut rows: Vec<Value> = sqlx::query_scalar(AssertSqlSafe(sql))
        .fetch_all(&state.db)
        .await?;
    for row in &mut rows {
        if let Some(image) = row.get_mut("image") {
            urls::rewrite_value(state.storage.as_ref(), image);
        }
    }
    Ok(json!({ "ok": true, "categories": rows }))
}

fn category_title(body: &Body) -> Result<String, AppError> {
    match body.get("title") {
        Some(Value::String(t)) if !t.is_empty() => Ok(t.trim().to_lowercase()),
        _ => Err(AppError::missing_fields(&["title"])),
    }
}

pub async fn create_category(
    state: &AppState,
    body: &Body,
    file: Option<Upload>,
) -> Result<(), AppError> {
    let title = category_title(body)?;
    let taken: Option<String> =
        sqlx::query_scalar(r#"SELECT id FROM "Categories" WHERE title = $1 LIMIT 1"#)
            .bind(&title)
            .fetch_optional(&state.db)
            .await?;
    if taken.is_some() {
        return Err(AppError::conflict(
            "category_exists",
            "Esta categoría ya existe",
        ));
    }
    let image = match file {
        Some(file) => match upload_image(state, "categories", "category", file).await {
            Ok((_, url)) => url,
            Err(_) => {
                tracing::warn!("category_image_upload_failed");
                String::new()
            }
        },
        None => String::new(),
    };
    sqlx::query(r#"INSERT INTO "Categories" (id, title, image) VALUES ($1, $2, $3)"#)
        .bind(cuid::cuid1())
        .bind(&title)
        .bind(&image)
        .execute(&state.db)
        .await?;
    Ok(())
}

pub async fn update_category(
    state: &AppState,
    id: &str,
    body: &Body,
    file: Option<Upload>,
) -> Result<(), AppError> {
    let title = category_title(body)?;
    let current: Option<Option<String>> =
        sqlx::query_scalar(r#"SELECT image FROM "Categories" WHERE id = $1"#)
            .bind(id)
            .fetch_optional(&state.db)
            .await?;
    let Some(old_image) = current else {
        return Err(AppError::not_found(
            "category_not_found",
            "Categoría no encontrada",
        ));
    };
    let taken: Option<String> =
        sqlx::query_scalar(r#"SELECT id FROM "Categories" WHERE title = $1 AND id <> $2 LIMIT 1"#)
            .bind(&title)
            .bind(id)
            .fetch_optional(&state.db)
            .await?;
    if taken.is_some() {
        return Err(AppError::conflict(
            "category_title_taken",
            "Ya existe una categoría con este título",
        ));
    }
    let new_image = match file {
        Some(file) => Some(upload_image(state, "categories", "category", file).await?.1),
        None => None,
    };
    sqlx::query(r#"UPDATE "Categories" SET title = $2, image = coalesce($3, image) WHERE id = $1"#)
        .bind(id)
        .bind(&title)
        .bind(&new_image)
        .execute(&state.db)
        .await?;
    if new_image.is_some()
        && let Some(old) = old_image.filter(|o| !o.is_empty())
    {
        urls::delete_urls(state.storage.as_ref(), &[Value::String(old)]).await;
    }
    Ok(())
}

pub async fn category_status(state: &AppState, id: &str, raw: &str) -> Result<(), AppError> {
    let number = parse_int(raw);
    let status = if number == 1.0 {
        "active"
    } else if number == 2.0 {
        "inactive"
    } else if number == 3.0 {
        "deleted"
    } else {
        return Err(AppError::invalid_payload(
            json!({"field": "status", "reason": "must be 1, 2 or 3"}),
        ));
    };
    let done = sqlx::query(
        r#"UPDATE "Categories" SET status = $2::"CategoryStatus",
             deleted_at = CASE WHEN $2 = 'deleted' THEN now() AT TIME ZONE 'UTC' ELSE NULL END
           WHERE id = $1"#,
    )
    .bind(id)
    .bind(status)
    .execute(&state.db)
    .await?;
    if done.rows_affected() == 0 {
        return Err(resource_not_found());
    }
    Ok(())
}

fn as_trimmed(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::String(s)) => Some(s.trim().to_string()),
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    }
}

fn as_number(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::Number(n)) => n.as_f64().filter(|f| f.is_finite()),
        Some(Value::String(s)) if !s.trim().is_empty() => query_number(s).filter(|f| f.is_finite()),
        _ => None,
    }
}

pub fn parse_slots(raw: Option<&Value>) -> Result<Vec<Value>, AppError> {
    let slots = match raw {
        Some(Value::Array(items)) => items.clone(),
        Some(Value::String(text)) if !text.trim().is_empty() => {
            match serde_json::from_str::<Value>(text) {
                Ok(Value::Array(items)) => items,
                Ok(_) => Vec::new(),
                Err(_) => {
                    return Err(AppError::bad_request(
                        "invalid_slots",
                        "slots debe ser JSON válido",
                    ));
                }
            }
        }
        _ => Vec::new(),
    };
    if slots.is_empty() {
        return Err(AppError::bad_request(
            "empty_slots",
            "No se recibieron productos para crear",
        ));
    }
    Ok(slots)
}

fn slot_error(index: usize, message: &str) -> Value {
    json!({ "index": index, "status": "error", "message": message })
}

fn slot_images(slot: &Value) -> Result<usize, AppError> {
    let invalid = || {
        AppError::bad_request(
            "invalid_images",
            "Cada producto lleva entre 1 y 10 imágenes",
        )
    };
    let count = match slot.get("images") {
        None | Some(Value::Null) => 1,
        Some(Value::Number(n)) => n.as_u64().ok_or_else(invalid)?,
        Some(Value::String(text))
            if !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) =>
        {
            text.parse::<u64>().map_err(|_| invalid())?
        }
        _ => return Err(invalid()),
    };
    if (1..=10).contains(&count) {
        Ok(count as usize)
    } else {
        Err(invalid())
    }
}

async fn discard_all(state: &AppState, keys: &[String]) {
    for key in keys {
        discard(state, key).await;
    }
}

async fn bulk_slot(state: &AppState, slot: &Value, files: Vec<Upload>) -> Result<String, String> {
    let title = as_trimmed(slot.get("title")).filter(|t| !t.is_empty());
    let Some(title) = title else {
        return Err("Título requerido".into());
    };
    let price = as_number(slot.get("price")).filter(|p| *p >= 0.0);
    let Some(price) = price else {
        return Err("Precio inválido".into());
    };
    let stock = as_number(slot.get("stock"))
        .map(f64::trunc)
        .filter(|s| *s >= 0.0);
    let Some(stock) = stock else {
        return Err("Stock inválido".into());
    };
    let category = as_trimmed(slot.get("category_id")).filter(|c| !c.is_empty());
    let mut keys: Vec<String> = Vec::with_capacity(files.len());
    let mut urls: Vec<String> = Vec::with_capacity(files.len());
    for file in files {
        match upload_image(state, "products", "product", file).await {
            Ok((key, url)) => {
                keys.push(key);
                urls.push(url);
            }
            Err(error) => {
                discard_all(state, &keys).await;
                return Err(error.message.clone());
            }
        }
    }
    let failed = |message: &str| message.to_string();
    let outcome: Result<String, String> = async {
        if let Some(category) = &category {
            match category_exists(state, category).await {
                Ok(true) => {}
                Ok(false) => return Err(failed("Categoría no encontrada")),
                Err(_) => return Err(failed("No se pudo crear el producto")),
            }
        }
        let price = money::from_f64(price).map_err(|_| failed("No se pudo crear el producto"))?;
        let stock = i32::try_from(stock as i64).map_err(|_| failed("No se pudo crear el producto"))?;
        let id = cuid::cuid1();
        sqlx::query(
            r#"INSERT INTO "Products" (id, title, description, price, tags, "categoryId", images, state, stock, options)
               VALUES ($1, $2, '', $3::numeric, '[]'::jsonb, $4, $5, 'active', $6, '[]'::jsonb)"#,
        )
        .bind(&id)
        .bind(&title)
        .bind(price.to_string())
        .bind(&category)
        .bind(json!(urls))
        .bind(stock)
        .execute(&state.db)
        .await
        .map_err(|error| {
            tracing::warn!(error = %error, "bulk_product_create_failed");
            failed("No se pudo crear el producto")
        })?;
        Ok(id)
    }
    .await;
    if outcome.is_err() {
        discard_all(state, &keys).await;
    }
    outcome
}

pub async fn bulk(
    state: &AppState,
    slots: Vec<Value>,
    files: Vec<Upload>,
) -> Result<(bool, Value), AppError> {
    let counts = slots
        .iter()
        .map(slot_images)
        .collect::<Result<Vec<usize>, AppError>>()?;
    let expected: usize = counts.iter().sum();
    if files.len() != expected {
        return Err(AppError::bad_request(
            "files_mismatch",
            format!(
                "La cantidad de imágenes ({}) no coincide con la esperada ({})",
                files.len(),
                expected
            ),
        ));
    }
    let mut results = Vec::with_capacity(slots.len());
    let mut created = 0;
    let mut files = files.into_iter();
    for (index, (slot, count)) in slots.iter().zip(counts).enumerate() {
        let own: Vec<Upload> = files.by_ref().take(count).collect();
        match bulk_slot(state, slot, own).await {
            Ok(id) => {
                created += 1;
                results.push(json!({ "index": index, "status": "ok", "productId": id }));
            }
            Err(message) => results.push(slot_error(index, &message)),
        }
    }
    let failed = results.len() - created;
    Ok((
        failed == 0,
        json!({ "ok": true, "created": created, "failed": failed, "results": results }),
    ))
}
