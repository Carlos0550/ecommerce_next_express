mod banner;
mod payload;

use serde_json::Value;
use sqlx::{AssertSqlSafe, PgPool, Postgres, QueryBuilder, Transaction};

use crate::error::AppError;
use crate::state::AppState;

pub use payload::{Banner, Payload, parse};

const BUSINESS_JSON: &str = r#"SELECT json_build_object(
    'id', b.id,
    'name', b.name,
    'email', b.email,
    'phone', b.phone,
    'address', b.address,
    'city', b.city,
    'state', b.state,
    'description', b.description,
    'business_image', b.business_image,
    'favicon', b.favicon,
    'type', b.type,
    'hero_image', b.hero_image,
    'active_palette', b.active_palette,
    'banner_config', b.banner_config,
    'cc_vencimiento_dias', b.cc_vencimiento_dias,
    'bankData', COALESCE((
        SELECT json_agg(json_build_object(
            'id', k.id,
            'bank_name', k.bank_name,
            'account_number', k.account_number,
            'account_holder', k.account_holder,
            'businessId', k."businessId",
            'alias', k.alias,
            'cbu', k.cbu
        ) ORDER BY k.id)
        FROM "BusinessBankData" k WHERE k."businessId" = b.id
    ), '[]'::json)
) FROM "BusinessData" b"#;

fn is_http(text: &str) -> bool {
    text.starts_with("http://") || text.starts_with("https://")
}

pub fn not_configured() -> AppError {
    AppError::not_found("business_not_configured", "Negocio no configurado")
}

pub fn not_found() -> AppError {
    AppError::not_found("business_not_found", "Negocio no encontrado")
}

pub async fn fetch_by_id(pool: &PgPool, id: &str) -> Result<Option<Value>, AppError> {
    let sql = format!("{BUSINESS_JSON} WHERE b.id = $1");
    let row: Option<Value> = sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(pool)
        .await?;
    Ok(row)
}

async fn fetch_first(pool: &PgPool) -> Result<Option<Value>, AppError> {
    let sql = format!("{BUSINESS_JSON} ORDER BY b.id ASC LIMIT 1");
    let row: Option<Value> = sqlx::query_scalar(AssertSqlSafe(sql))
        .fetch_optional(pool)
        .await?;
    Ok(row)
}

pub async fn first_id(pool: &PgPool) -> Result<Option<String>, AppError> {
    let id: Option<String> =
        sqlx::query_scalar(r#"SELECT id FROM "BusinessData" ORDER BY id ASC LIMIT 1"#)
            .fetch_optional(pool)
            .await?;
    Ok(id)
}

pub async fn exists(pool: &PgPool, id: &str) -> Result<bool, AppError> {
    let found: Option<i32> = sqlx::query_scalar(r#"SELECT 1 FROM "BusinessData" WHERE id = $1"#)
        .bind(id)
        .fetch_optional(pool)
        .await?;
    Ok(found.is_some())
}

async fn insert_banks(
    tx: &mut Transaction<'_, Postgres>,
    business_id: &str,
    payload: &Payload,
) -> Result<(), AppError> {
    for bank in &payload.banks {
        sqlx::query(
            r#"INSERT INTO "BusinessBankData"
               (id, bank_name, account_number, account_holder, "businessId", alias, cbu)
               VALUES ($1, $2, $3, $4, $5, $6, $7)"#,
        )
        .bind(cuid::cuid1())
        .bind(&bank.bank_name)
        .bind(&bank.account_number)
        .bind(&bank.account_holder)
        .bind(business_id)
        .bind(&bank.alias)
        .bind(&bank.cbu)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

pub async fn create(pool: &PgPool, payload: &Payload) -> Result<Value, AppError> {
    let id = cuid::cuid1();
    let banner = match &payload.banner {
        Banner::Config(value) => Some(value.clone()),
        _ => None,
    };
    let mut tx = pool.begin().await?;
    sqlx::query(
        r#"INSERT INTO "BusinessData"
           (id, name, email, phone, address, city, state, type, description,
            business_image, favicon, hero_image, banner_config, cc_vencimiento_dias)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)"#,
    )
    .bind(&id)
    .bind(&payload.name)
    .bind(&payload.email)
    .bind(&payload.phone)
    .bind(&payload.address)
    .bind(&payload.city)
    .bind(&payload.state)
    .bind(&payload.kind)
    .bind(&payload.description)
    .bind(&payload.business_image)
    .bind(&payload.favicon)
    .bind(&payload.hero_image)
    .bind(banner)
    .bind(payload.cc_vencimiento_dias)
    .execute(&mut *tx)
    .await?;
    insert_banks(&mut tx, &id, payload).await?;
    tx.commit().await?;
    fetch_by_id(pool, &id)
        .await?
        .ok_or_else(|| AppError::internal("negocio no encontrado tras crearlo"))
}

pub async fn update(pool: &PgPool, id: &str, payload: &Payload) -> Result<Value, AppError> {
    let mut tx = pool.begin().await?;
    let mut builder = QueryBuilder::<Postgres>::new(r#"UPDATE "BusinessData" SET name = "#);
    builder.push_bind(&payload.name);
    builder.push(", email = ").push_bind(&payload.email);
    builder.push(", phone = ").push_bind(&payload.phone);
    builder.push(", address = ").push_bind(&payload.address);
    builder.push(", city = ").push_bind(&payload.city);
    builder.push(", state = ").push_bind(&payload.state);
    if let Some(kind) = &payload.kind {
        builder.push(", type = ").push_bind(kind);
    }
    builder
        .push(", description = ")
        .push_bind(&payload.description);
    builder
        .push(", business_image = ")
        .push_bind(&payload.business_image);
    builder.push(", favicon = ").push_bind(&payload.favicon);
    builder
        .push(", hero_image = ")
        .push_bind(&payload.hero_image);
    match &payload.banner {
        Banner::Absent => {}
        Banner::Null => {
            builder.push(", banner_config = NULL");
        }
        Banner::Config(value) => {
            builder.push(", banner_config = ").push_bind(value);
        }
    }
    builder
        .push(", cc_vencimiento_dias = ")
        .push_bind(payload.cc_vencimiento_dias);
    builder.push(" WHERE id = ").push_bind(id);
    builder.build().execute(&mut *tx).await?;
    sqlx::query(r#"DELETE FROM "BusinessBankData" WHERE "businessId" = $1"#)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    insert_banks(&mut tx, id, payload).await?;
    tx.commit().await?;
    fetch_by_id(pool, id).await?.ok_or_else(not_found)
}

pub async fn read_public(state: &AppState) -> Result<Value, AppError> {
    let mut business = fetch_first(&state.db).await?.ok_or_else(not_configured)?;
    banner::resolve_urls(&mut business, state);
    Ok(business)
}

pub async fn set_palette(pool: &PgPool, palette: &str) -> Result<(), AppError> {
    let id = first_id(pool).await?.ok_or_else(not_found)?;
    sqlx::query(r#"UPDATE "BusinessData" SET active_palette = $1 WHERE id = $2"#)
        .bind(palette)
        .bind(&id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn active_palette(pool: &PgPool) -> String {
    let found: Option<String> =
        sqlx::query_scalar(r#"SELECT active_palette FROM "BusinessData" ORDER BY id ASC LIMIT 1"#)
            .fetch_optional(pool)
            .await
            .ok()
            .flatten();
    match found {
        Some(name) if crate::mail::palettes::is_valid_palette_name(&name) => name,
        _ => crate::mail::palettes::DEFAULT_PALETTE.to_string(),
    }
}

pub async fn set_image_field(
    pool: &PgPool,
    id: &str,
    field: &str,
    url: &str,
) -> Result<(), AppError> {
    let column = match field {
        "favicon" => "favicon",
        "hero_image" => "hero_image",
        _ => "business_image",
    };
    let sql = format!(r#"UPDATE "BusinessData" SET {column} = $1 WHERE id = $2 RETURNING id"#);
    let _: String = sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(url)
        .bind(id)
        .fetch_one(pool)
        .await?;
    Ok(())
}
