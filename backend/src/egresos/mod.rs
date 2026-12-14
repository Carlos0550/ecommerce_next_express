pub mod schema;

use serde_json::{Value, json};
use sqlx::{AssertSqlSafe, PgPool, Postgres, QueryBuilder};

use crate::cart::decimal_to_number;
use crate::error::AppError;
use crate::text::js_trim;
use schema::{CategoryInput, EgresoInput, ListQuery, calendar_date};

const TIMESTAMP: &str = r#"'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'"#;
const DATE: &str = r#"'YYYY-MM-DD"T00:00:00.000Z"'"#;

fn category_object(alias: &str) -> String {
    format!(
        r#"json_build_object(
            'id', {alias}.id,
            'title', {alias}.title,
            'description', {alias}.description,
            'color', {alias}.color,
            'created_at', to_char({alias}.created_at AT TIME ZONE 'UTC', {TIMESTAMP}),
            'is_active', {alias}.is_active,
            'status', {alias}.status::text,
            'deleted_at', to_char({alias}.deleted_at, {TIMESTAMP})
        )"#
    )
}

fn egreso_select() -> String {
    let category = category_object("c");
    format!(
        r#"SELECT json_build_object(
            'id', e.id,
            'title', e.title,
            'description', e.description,
            'amount', trim_scale(e.amount)::text,
            'payment_method', e.payment_method::text,
            'categoryId', e."categoryId",
            'egreso_date', to_char(e.egreso_date, {DATE}),
            'created_at', to_char(e.created_at AT TIME ZONE 'UTC', {TIMESTAMP}),
            'updated_at', to_char(e.updated_at AT TIME ZONE 'UTC', {TIMESTAMP}),
            'is_active', e.is_active,
            'deleted_at', to_char(e.deleted_at, {TIMESTAMP}),
            'userId', e."userId",
            'category', {category}
        ) FROM "Egresos" e JOIN "EgresosCategories" c ON c.id = e."categoryId""#
    )
}

fn category_select() -> String {
    let category = category_object("c");
    format!(r#"SELECT {category} FROM "EgresosCategories" c"#)
}

fn egreso_not_found() -> AppError {
    AppError::not_found("egreso_not_found", "Egreso no encontrado")
}

fn category_not_found() -> AppError {
    AppError::not_found("egreso_category_not_found", "Categoría no encontrada")
}

fn category_unavailable() -> AppError {
    AppError::bad_request(
        "category_unavailable",
        "La categoría seleccionada no existe o está inactiva",
    )
}

fn invalid_date() -> AppError {
    AppError::bad_request("invalid_date", "Fecha inválida")
}

fn title_taken() -> AppError {
    AppError::conflict(
        "category_title_taken",
        "Ya existe una categoría con ese título",
    )
}

fn clean(text: &str) -> Option<String> {
    let trimmed = js_trim(text);
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn amount_text(amount: f64) -> String {
    amount.to_string()
}

async fn fetch_egreso(pool: &PgPool, id: &str) -> Result<Option<Value>, AppError> {
    let sql = format!("{} WHERE e.id = $1", egreso_select());
    let row: Option<Value> = sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(pool)
        .await?;
    Ok(row)
}

async fn fetch_category(pool: &PgPool, id: &str) -> Result<Option<Value>, AppError> {
    let sql = format!("{} WHERE c.id = $1", category_select());
    let row: Option<Value> = sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(pool)
        .await?;
    Ok(row)
}

async fn live_egreso(pool: &PgPool, id: &str) -> Result<(), AppError> {
    let deleted: Option<bool> =
        sqlx::query_scalar(r#"SELECT deleted_at IS NOT NULL FROM "Egresos" WHERE id = $1"#)
            .bind(id)
            .fetch_optional(pool)
            .await?;
    match deleted {
        Some(false) => Ok(()),
        _ => Err(egreso_not_found()),
    }
}

async fn ensure_category_usable(pool: &PgPool, id: &str) -> Result<(), AppError> {
    let row: Option<(bool, bool)> = sqlx::query_as(
        r#"SELECT is_active, deleted_at IS NOT NULL FROM "EgresosCategories" WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    match row {
        Some((true, false)) => Ok(()),
        _ => Err(category_unavailable()),
    }
}

fn check_date(text: &str) -> Result<(), AppError> {
    if calendar_date(text) {
        Ok(())
    } else {
        Err(invalid_date())
    }
}

fn push_dates(builder: &mut QueryBuilder<Postgres>, start: &Option<String>, end: &Option<String>) {
    if let Some(start) = start {
        builder
            .push(" AND e.egreso_date >= ")
            .push_bind(start.clone());
        builder.push("::text::date");
    }
    if let Some(end) = end {
        builder
            .push(" AND e.egreso_date <= ")
            .push_bind(end.clone());
        builder.push("::text::date");
    }
}

fn push_category_filter(builder: &mut QueryBuilder<Postgres>, category_id: &Option<String>) {
    if let Some(id) = category_id.as_ref().filter(|id| !js_trim(id).is_empty()) {
        builder
            .push(r#" AND e."categoryId" = "#)
            .push_bind(id.clone());
    }
}

fn like_pattern(term: &str) -> String {
    let mut out = String::from("%");
    for ch in term.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(ch);
    }
    out.push('%');
    out
}

fn validate_dates(query: &ListQuery) -> Result<(), AppError> {
    for date in [&query.start_date, &query.end_date].into_iter().flatten() {
        check_date(date)?;
    }
    Ok(())
}

pub async fn list(pool: &PgPool, query: &ListQuery) -> Result<Value, AppError> {
    validate_dates(query)?;
    let filters = |builder: &mut QueryBuilder<Postgres>| {
        builder.push(" WHERE e.is_active = true AND e.deleted_at IS NULL");
        if let Some(term) = query.search.as_deref().and_then(clean) {
            let pattern = like_pattern(&term);
            builder
                .push(" AND (e.title ILIKE ")
                .push_bind(pattern.clone());
            builder.push(" OR e.description ILIKE ").push_bind(pattern);
            builder.push(")");
        }
        push_category_filter(builder, &query.category_id);
        push_dates(builder, &query.start_date, &query.end_date);
    };
    let offset = (query.page - 1)
        .checked_mul(query.limit)
        .ok_or_else(AppError::database_validation)?;

    let mut items = QueryBuilder::<Postgres>::new(egreso_select());
    filters(&mut items);
    items.push(" ORDER BY e.egreso_date DESC, e.created_at DESC, e.id ASC LIMIT ");
    items.push_bind(query.limit);
    items.push(" OFFSET ").push_bind(offset);
    let rows: Vec<Value> = items.build_query_scalar().fetch_all(pool).await?;

    let mut count = QueryBuilder::<Postgres>::new(r#"SELECT count(*) FROM "Egresos" e"#);
    filters(&mut count);
    let total: i64 = count.build_query_scalar().fetch_one(pool).await?;

    let total_pages = (total + query.limit - 1) / query.limit;
    Ok(json!({
        "ok": true,
        "data": {
            "items": rows,
            "pagination": {
                "total": total,
                "page": query.page,
                "limit": query.limit,
                "totalPages": total_pages,
                "hasNextPage": query.page < total_pages,
                "hasPrevPage": query.page > 1,
            },
        },
    }))
}

pub async fn total(pool: &PgPool, query: &ListQuery) -> Result<Value, AppError> {
    validate_dates(query)?;
    let mut builder = QueryBuilder::<Postgres>::new(
        r#"SELECT trim_scale(COALESCE(sum(e.amount), 0))::text, count(*) FROM "Egresos" e
           WHERE e.is_active = true AND e.deleted_at IS NULL"#,
    );
    push_category_filter(&mut builder, &query.category_id);
    push_dates(&mut builder, &query.start_date, &query.end_date);
    let (sum, count): (String, i64) = builder.build_query_as().fetch_one(pool).await?;
    Ok(json!({
        "ok": true,
        "data": { "total": decimal_to_number(&sum), "count": count },
    }))
}

pub async fn get(pool: &PgPool, id: &str) -> Result<Value, AppError> {
    let item = fetch_egreso(pool, id).await?.ok_or_else(egreso_not_found)?;
    if !item["deleted_at"].is_null() {
        return Err(egreso_not_found());
    }
    Ok(json!({ "ok": true, "item": item }))
}

pub async fn create(pool: &PgPool, input: EgresoInput, user_id: i32) -> Result<Value, AppError> {
    let category_id = input.category_id.unwrap_or_default();
    ensure_category_usable(pool, &category_id).await?;
    let date = input.egreso_date.unwrap_or_default();
    check_date(&date)?;
    let id = cuid::cuid1();
    sqlx::query(
        r#"INSERT INTO "Egresos"
           (id, title, description, amount, payment_method, "categoryId", egreso_date, "userId", updated_at)
           VALUES ($1, $2, $3, $4::text::numeric, $5::text::"PaymentMethod", $6, $7::text::date, $8, now())"#,
    )
    .bind(&id)
    .bind(js_trim(&input.title.unwrap_or_default()))
    .bind(input.description.as_deref().and_then(clean))
    .bind(amount_text(input.amount.unwrap_or_default()))
    .bind(input.payment_method.unwrap_or_default())
    .bind(&category_id)
    .bind(&date)
    .bind(user_id)
    .execute(pool)
    .await?;
    let item = fetch_egreso(pool, &id)
        .await?
        .ok_or_else(|| AppError::internal("egreso no encontrado tras crearlo"))?;
    Ok(json!({ "ok": true, "item": item }))
}

pub async fn update(pool: &PgPool, id: &str, input: EgresoInput) -> Result<Value, AppError> {
    live_egreso(pool, id).await?;
    if let Some(category_id) = &input.category_id {
        ensure_category_usable(pool, category_id).await?;
    }
    if let Some(date) = &input.egreso_date {
        check_date(date)?;
    }
    let mut builder = QueryBuilder::<Postgres>::new(r#"UPDATE "Egresos" SET updated_at = now()"#);
    if let Some(title) = &input.title {
        builder
            .push(", title = ")
            .push_bind(js_trim(title).to_string());
    }
    if let Some(description) = &input.description {
        builder
            .push(", description = ")
            .push_bind(clean(description));
    }
    if let Some(amount) = input.amount {
        builder.push(", amount = ").push_bind(amount_text(amount));
        builder.push("::text::numeric");
    }
    if let Some(method) = &input.payment_method {
        builder
            .push(", payment_method = ")
            .push_bind(method.clone());
        builder.push(r#"::text::"PaymentMethod""#);
    }
    if let Some(category_id) = &input.category_id {
        builder
            .push(r#", "categoryId" = "#)
            .push_bind(category_id.clone());
    }
    if let Some(date) = &input.egreso_date {
        builder.push(", egreso_date = ").push_bind(date.clone());
        builder.push("::text::date");
    }
    builder.push(" WHERE id = ").push_bind(id.to_string());
    builder.build().execute(pool).await?;
    let item = fetch_egreso(pool, id).await?.ok_or_else(egreso_not_found)?;
    Ok(json!({ "ok": true, "item": item }))
}

pub async fn remove(pool: &PgPool, id: &str) -> Result<Value, AppError> {
    live_egreso(pool, id).await?;
    sqlx::query(
        r#"UPDATE "Egresos" SET deleted_at = now() AT TIME ZONE 'UTC', is_active = false,
           updated_at = now() WHERE id = $1"#,
    )
    .bind(id)
    .execute(pool)
    .await?;
    Ok(json!({ "ok": true, "message": "Egreso eliminado" }))
}

pub async fn list_categories(pool: &PgPool, only_active: bool) -> Result<Value, AppError> {
    let mut sql = category_select();
    if only_active {
        sql.push_str(" WHERE c.is_active = true AND c.status <> 'deleted'");
    }
    sql.push_str(" ORDER BY c.created_at ASC, c.id ASC");
    let items: Vec<Value> = sqlx::query_scalar(AssertSqlSafe(sql))
        .fetch_all(pool)
        .await?;
    Ok(json!({ "ok": true, "items": items }))
}

async fn title_exists(pool: &PgPool, title: &str, except: Option<&str>) -> Result<bool, AppError> {
    let found: Option<i32> = sqlx::query_scalar(
        r#"SELECT 1 FROM "EgresosCategories"
           WHERE lower(title) = lower($1) AND ($2::text IS NULL OR id <> $2) LIMIT 1"#,
    )
    .bind(title)
    .bind(except)
    .fetch_optional(pool)
    .await?;
    Ok(found.is_some())
}

pub async fn create_category(pool: &PgPool, input: CategoryInput) -> Result<Value, AppError> {
    let title = js_trim(&input.title.unwrap_or_default()).to_string();
    if title_exists(pool, &title, None).await? {
        return Err(title_taken());
    }
    let id = cuid::cuid1();
    sqlx::query(
        r#"INSERT INTO "EgresosCategories" (id, title, description, color) VALUES ($1, $2, $3, $4)"#,
    )
    .bind(&id)
    .bind(&title)
    .bind(input.description.as_deref().and_then(clean))
    .bind(input.color)
    .execute(pool)
    .await?;
    let item = fetch_category(pool, &id)
        .await?
        .ok_or_else(|| AppError::internal("categoría no encontrada tras crearla"))?;
    Ok(json!({ "ok": true, "item": item }))
}

async fn live_category(pool: &PgPool, id: &str) -> Result<(), AppError> {
    let deleted: Option<bool> = sqlx::query_scalar(
        r#"SELECT deleted_at IS NOT NULL FROM "EgresosCategories" WHERE id = $1"#,
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    match deleted {
        Some(false) => Ok(()),
        _ => Err(category_not_found()),
    }
}

pub async fn update_category(
    pool: &PgPool,
    id: &str,
    input: CategoryInput,
) -> Result<Value, AppError> {
    live_category(pool, id).await?;
    if let Some(title) = &input.title
        && title_exists(pool, js_trim(title), Some(id)).await?
    {
        return Err(title_taken());
    }
    let mut assignments = Vec::new();
    let mut builder = QueryBuilder::<Postgres>::new(r#"UPDATE "EgresosCategories" SET "#);
    if let Some(title) = &input.title {
        assignments.push(1);
        builder
            .push("title = ")
            .push_bind(js_trim(title).to_string());
    }
    if let Some(description) = &input.description {
        if !assignments.is_empty() {
            builder.push(", ");
        }
        assignments.push(1);
        builder.push("description = ").push_bind(clean(description));
    }
    if let Some(color) = &input.color {
        if !assignments.is_empty() {
            builder.push(", ");
        }
        assignments.push(1);
        builder.push("color = ").push_bind(color.clone());
    }
    if !assignments.is_empty() {
        builder.push(" WHERE id = ").push_bind(id.to_string());
        builder.build().execute(pool).await?;
    }
    let item = fetch_category(pool, id)
        .await?
        .ok_or_else(category_not_found)?;
    Ok(json!({ "ok": true, "item": item }))
}

pub async fn remove_category(pool: &PgPool, id: &str) -> Result<Value, AppError> {
    live_category(pool, id).await?;
    let active: i64 = sqlx::query_scalar(
        r#"SELECT count(*) FROM "Egresos" WHERE "categoryId" = $1 AND deleted_at IS NULL"#,
    )
    .bind(id)
    .fetch_one(pool)
    .await?;
    if active > 0 {
        return Err(AppError::conflict(
            "category_has_active_egresos",
            format!("No se puede eliminar: la categoría tiene {active} egreso(s) activo(s)"),
        )
        .with_details(json!({ "activeEgresos": active })));
    }
    sqlx::query(
        r#"UPDATE "EgresosCategories"
           SET deleted_at = now() AT TIME ZONE 'UTC', is_active = false, status = 'deleted'
           WHERE id = $1"#,
    )
    .bind(id)
    .execute(pool)
    .await?;
    Ok(json!({ "ok": true, "message": "Categoría eliminada" }))
}
