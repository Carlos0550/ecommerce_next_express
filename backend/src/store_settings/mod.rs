pub mod validate;

use std::collections::HashSet;

use rust_decimal::Decimal;
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::error::AppError;
use crate::sales::money;

type DeliveryRow = (
    String,
    String,
    Option<String>,
    String,
    String,
    Option<String>,
    Option<String>,
    bool,
);

const DELIVERY_COLUMNS: &str = r#"SELECT id, name, detail, kind, pricing, price::text,
       free_from::text, active FROM "DeliveryOptions""#;

#[derive(Clone)]
pub struct Delivery {
    pub id: String,
    pub name: String,
    pub detail: Option<String>,
    pub kind: String,
    pub pricing: String,
    pub price: Option<Decimal>,
    pub free_from: Option<Decimal>,
    pub active: bool,
}

pub struct Charge {
    pub pricing: String,
    pub cost: Decimal,
}

impl Delivery {
    fn from_row(row: DeliveryRow) -> Result<Delivery, AppError> {
        let (id, name, detail, kind, pricing, price, free_from, active) = row;
        Ok(Delivery {
            id,
            name,
            detail,
            kind,
            pricing,
            price: price.as_deref().map(money::from_text).transpose()?,
            free_from: free_from.as_deref().map(money::from_text).transpose()?,
            active,
        })
    }

    fn json(&self) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "detail": self.detail,
            "kind": self.kind,
            "pricing": self.pricing,
            "price": self.price.map(money::decimal_number),
            "free_from": self.free_from.map(money::decimal_number),
            "active": self.active,
        })
    }

    pub fn charge(&self, subtotal: Decimal) -> Charge {
        match (self.pricing.as_str(), self.price) {
            ("fixed", Some(price)) => {
                if self.free_from.is_some_and(|from| subtotal >= from) {
                    Charge {
                        pricing: "free".to_string(),
                        cost: Decimal::ZERO,
                    }
                } else {
                    Charge {
                        pricing: "fixed".to_string(),
                        cost: price,
                    }
                }
            }
            ("free", _) => Charge {
                pricing: "free".to_string(),
                cost: Decimal::ZERO,
            },
            _ => Charge {
                pricing: "arrange".to_string(),
                cost: Decimal::ZERO,
            },
        }
    }
}

fn invalid_store(issues: Vec<Value>) -> AppError {
    AppError::bad_request("invalid_store", "Revisá los datos de la tienda")
        .with_details(Value::Array(issues))
}

fn missing_settings() -> AppError {
    AppError::internal("Falta la configuración de la tienda")
}

fn assemble(config: Value, deliveries: &[Delivery]) -> Value {
    let mut store = match config {
        Value::Object(map) => map,
        _ => serde_json::Map::new(),
    };
    store.insert(
        "delivery_options".into(),
        Value::Array(deliveries.iter().map(Delivery::json).collect()),
    );
    Value::Object(store)
}

async fn deliveries(pool: &PgPool) -> Result<Vec<Delivery>, AppError> {
    let rows: Vec<DeliveryRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        r#"{DELIVERY_COLUMNS} ORDER BY "position" ASC, id ASC"#
    )))
    .fetch_all(pool)
    .await?;
    rows.into_iter().map(Delivery::from_row).collect()
}

pub async fn active_deliveries(pool: &PgPool) -> Result<Vec<Delivery>, AppError> {
    let mut all = deliveries(pool).await?;
    all.retain(|delivery| delivery.active);
    Ok(all)
}

async fn config(pool: &PgPool) -> Result<Value, AppError> {
    let config: Option<Value> = sqlx::query_scalar(r#"SELECT config FROM "StoreSettings""#)
        .fetch_optional(pool)
        .await?;
    config.ok_or_else(missing_settings)
}

pub async fn is_visible(pool: &PgPool) -> Result<bool, AppError> {
    let config: Option<Value> = sqlx::query_scalar(r#"SELECT config FROM "StoreSettings""#)
        .fetch_optional(pool)
        .await?;
    Ok(config
        .and_then(|config| config.get("visible").and_then(Value::as_bool))
        .unwrap_or(true))
}

pub async fn read_admin(pool: &PgPool) -> Result<Value, AppError> {
    let config = config(pool).await?;
    Ok(assemble(config, &deliveries(pool).await?))
}

pub async fn read_public(pool: &PgPool) -> Result<Value, AppError> {
    let mut config = config(pool).await?;
    if let Some(Value::Array(sections)) = config.get_mut("sections") {
        sections.retain(|section| section.get("hidden").and_then(Value::as_bool) != Some(true));
    }
    Ok(assemble(config, &active_deliveries(pool).await?))
}

pub async fn save(pool: &PgPool, raw: Option<&Value>) -> Result<Value, AppError> {
    let mut tx = pool.begin().await?;
    sqlx::query(r#"SELECT id FROM "StoreSettings" WHERE id = 1 FOR UPDATE"#)
        .fetch_optional(&mut *tx)
        .await?;
    let known: Vec<String> = sqlx::query_scalar(r#"SELECT id FROM "DeliveryOptions""#)
        .fetch_all(&mut *tx)
        .await?;
    let known: HashSet<String> = known.into_iter().collect();
    let validated = validate::run(raw, &known).map_err(invalid_store)?;
    sqlx::query(
        r#"INSERT INTO "StoreSettings" (id, config) VALUES (1, $1)
           ON CONFLICT (id) DO UPDATE SET config = EXCLUDED.config"#,
    )
    .bind(&validated.config)
    .execute(&mut *tx)
    .await?;
    sqlx::query(r#"DELETE FROM "DeliveryOptions""#)
        .execute(&mut *tx)
        .await?;
    for (position, delivery) in (0i32..).zip(&validated.deliveries) {
        sqlx::query(
            r#"INSERT INTO "DeliveryOptions"
               (id, name, detail, kind, pricing, price, free_from, active, "position")
               VALUES ($1, $2, $3, $4, $5, $6::numeric, $7::numeric, $8, $9)"#,
        )
        .bind(&delivery.id)
        .bind(&delivery.name)
        .bind(&delivery.detail)
        .bind(&delivery.kind)
        .bind(&delivery.pricing)
        .bind(delivery.price.map(|price| price.to_string()))
        .bind(delivery.free_from.map(|price| price.to_string()))
        .bind(delivery.active)
        .bind(position)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(assemble(validated.config, &validated.deliveries))
}
