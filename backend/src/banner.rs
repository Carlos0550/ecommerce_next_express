use serde_json::{Map, Value};
use sqlx::PgPool;

use crate::error::AppError;
use crate::text::utf16_prefix;

const VARIANTS: [&str; 5] = ["none", "split-grid", "split-single", "centered", "overlay"];
const SOURCES: [&str; 3] = ["auto-products", "products", "custom"];
const MAX_ITEMS: usize = 8;

fn choice(raw: Option<&Value>, allowed: &[&str], default: &str) -> Value {
    match raw {
        Some(Value::String(text)) if allowed.contains(&text.as_str()) => {
            Value::String(text.clone())
        }
        _ => Value::String(default.to_string()),
    }
}

fn limited(raw: Option<&Value>, max: usize) -> Value {
    match raw {
        Some(Value::String(text)) => Value::String(utf16_prefix(text, max)),
        _ => Value::String(String::new()),
    }
}

fn strings(raw: Option<&Value>, trim: bool) -> Value {
    let Some(Value::Array(items)) = raw else {
        return Value::Array(Vec::new());
    };
    let picked = items
        .iter()
        .filter_map(Value::as_str)
        .map(|text| {
            if trim {
                crate::text::js_trim(text)
            } else {
                text
            }
        })
        .filter(|text| !trim || !text.is_empty())
        .take(MAX_ITEMS)
        .map(|text| Value::String(text.to_string()))
        .collect();
    Value::Array(picked)
}

fn sanitize(raw: &Value) -> Option<Value> {
    let map = raw.as_object()?;
    let mut out = Map::new();
    out.insert(
        "variant".into(),
        choice(map.get("variant"), &VARIANTS, "split-grid"),
    );
    out.insert(
        "image_source".into(),
        choice(map.get("image_source"), &SOURCES, "auto-products"),
    );
    out.insert("eyebrow".into(), limited(map.get("eyebrow"), 80));
    out.insert("title_main".into(), limited(map.get("title_main"), 80));
    out.insert("title_accent".into(), limited(map.get("title_accent"), 80));
    out.insert("subtitle".into(), limited(map.get("subtitle"), 280));
    out.insert("cta_label".into(), limited(map.get("cta_label"), 40));
    out.insert("cta_href".into(), limited(map.get("cta_href"), 240));
    out.insert("product_ids".into(), strings(map.get("product_ids"), true));
    out.insert(
        "custom_images".into(),
        strings(map.get("custom_images"), false),
    );
    Some(Value::Object(out))
}

pub async fn read(pool: &PgPool) -> Result<Option<Value>, AppError> {
    let config: Option<Value> = sqlx::query_scalar(r#"SELECT config FROM "Banner""#)
        .fetch_optional(pool)
        .await?;
    Ok(config)
}

pub async fn save(pool: &PgPool, raw: Option<&Value>) -> Result<Value, AppError> {
    let config = raw
        .and_then(sanitize)
        .ok_or_else(|| AppError::bad_request("invalid_banner", "Banner inválido"))?;
    sqlx::query(
        r#"INSERT INTO "Banner" (config) VALUES ($1)
           ON CONFLICT (id) DO UPDATE SET config = EXCLUDED.config"#,
    )
    .bind(&config)
    .execute(pool)
    .await?;
    Ok(config)
}
