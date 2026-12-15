use serde::Serialize;
use serde_json::{Map, Value};
use sqlx::{FromRow, PgPool};

use crate::error::AppError;

#[derive(Serialize, FromRow)]
pub struct BankAccount {
    id: String,
    bank_name: String,
    account_number: String,
    account_holder: String,
    alias: Option<String>,
    cbu: Option<String>,
}

fn required(map: &Map<String, Value>, key: &str) -> Option<String> {
    let text = map.get(key)?.as_str()?.trim();
    (!text.is_empty()).then(|| text.to_string())
}

fn optional(map: &Map<String, Value>, key: &str) -> Option<Option<String>> {
    match map.get(key) {
        None | Some(Value::Null) => Some(None),
        Some(Value::String(text)) => {
            let text = text.trim();
            Some((!text.is_empty()).then(|| text.to_string()))
        }
        Some(_) => None,
    }
}

fn parse_account(raw: &Value) -> Option<BankAccount> {
    let map = raw.as_object()?;
    Some(BankAccount {
        id: cuid::cuid1(),
        bank_name: required(map, "bank_name")?,
        account_number: required(map, "account_number")?,
        account_holder: required(map, "account_holder")?,
        alias: optional(map, "alias")?,
        cbu: optional(map, "cbu")?,
    })
}

fn parse(raw: Option<&Value>) -> Option<Vec<BankAccount>> {
    raw?.as_array()?.iter().map(parse_account).collect()
}

pub async fn list(pool: &PgPool) -> Result<Vec<BankAccount>, AppError> {
    let accounts = sqlx::query_as(
        r#"SELECT id, bank_name, account_number, account_holder, alias, cbu
           FROM "BankAccounts" ORDER BY "position" ASC, id ASC"#,
    )
    .fetch_all(pool)
    .await?;
    Ok(accounts)
}

pub async fn replace(pool: &PgPool, raw: Option<&Value>) -> Result<Vec<BankAccount>, AppError> {
    let accounts = parse(raw).ok_or_else(|| {
        AppError::bad_request(
            "invalid_bank_accounts",
            "Completá banco, titular y número en cada cuenta",
        )
    })?;
    let mut tx = pool.begin().await?;
    sqlx::query(r#"DELETE FROM "BankAccounts""#)
        .execute(&mut *tx)
        .await?;
    for (position, account) in (0i32..).zip(&accounts) {
        sqlx::query(
            r#"INSERT INTO "BankAccounts"
               (id, bank_name, account_number, account_holder, alias, cbu, "position")
               VALUES ($1, $2, $3, $4, $5, $6, $7)"#,
        )
        .bind(&account.id)
        .bind(&account.bank_name)
        .bind(&account.account_number)
        .bind(&account.account_holder)
        .bind(&account.alias)
        .bind(&account.cbu)
        .bind(position)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(accounts)
}
