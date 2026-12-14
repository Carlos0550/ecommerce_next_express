use serde_json::Value;

use super::banner;
use crate::auth::input::{Body, js_truthy};
use crate::error::AppError;

pub struct Bank {
    pub bank_name: String,
    pub account_number: String,
    pub account_holder: String,
    pub alias: Option<String>,
    pub cbu: Option<String>,
}

pub enum Banner {
    Absent,
    Null,
    Config(Value),
}

pub struct Payload {
    pub name: String,
    pub email: String,
    pub phone: String,
    pub address: String,
    pub city: String,
    pub state: String,
    pub kind: Option<String>,
    pub description: String,
    pub business_image: String,
    pub favicon: String,
    pub hero_image: String,
    pub banner: Banner,
    pub cc_vencimiento_dias: i32,
    pub banks: Vec<Bank>,
}

const DEFAULT_CC_DAYS: i32 = 30;

fn text_or_empty(body: &Body, key: &str, invalid: &mut bool) -> String {
    match body.value(key) {
        Some(Value::String(text)) => text.clone(),
        Some(other) if js_truthy(other) => {
            *invalid = true;
            String::new()
        }
        _ => String::new(),
    }
}

fn optional_text(body: &Body, key: &str, invalid: &mut bool) -> Option<String> {
    match body.value(key) {
        Some(Value::String(text)) if !text.is_empty() => Some(text.clone()),
        Some(other) if !other.is_string() && js_truthy(other) => {
            *invalid = true;
            None
        }
        _ => None,
    }
}

fn nullable_text(value: Option<&Value>, invalid: &mut bool) -> Option<String> {
    match value {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) => Some(text.clone()),
        Some(_) => {
            *invalid = true;
            None
        }
    }
}

fn required_text(value: Option<&Value>, invalid: &mut bool) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        _ => {
            *invalid = true;
            String::new()
        }
    }
}

fn days(body: &Body, invalid: &mut bool) -> i32 {
    let Some(Value::Number(number)) = body.value("cc_vencimiento_dias") else {
        return DEFAULT_CC_DAYS;
    };
    let Some(value) = number.as_f64().filter(|n| n.is_finite() && *n > 0.0) else {
        return DEFAULT_CC_DAYS;
    };
    let floored = value.floor();
    if floored > f64::from(i32::MAX) {
        *invalid = true;
        return DEFAULT_CC_DAYS;
    }
    floored as i32
}

fn banks(body: &Body, invalid: &mut bool) -> Result<Vec<Bank>, AppError> {
    let Some(Value::Array(items)) = body.value("bankData") else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for item in items {
        match item {
            Value::Null => {
                return Err(AppError::internal(
                    "Cannot read properties of null (reading 'bank_name')",
                ));
            }
            Value::Object(map) => out.push(Bank {
                bank_name: required_text(map.get("bank_name"), invalid),
                account_number: required_text(map.get("account_number"), invalid),
                account_holder: required_text(map.get("account_holder"), invalid),
                alias: nullable_text(map.get("alias"), invalid),
                cbu: nullable_text(map.get("cbu"), invalid),
            }),
            _ => *invalid = true,
        }
    }
    Ok(out)
}

fn banner_of(body: &Body, create: bool, invalid: &mut bool) -> Banner {
    match body.value("banner_config") {
        None => Banner::Absent,
        Some(Value::Null) if !create => Banner::Null,
        Some(raw) => match banner::sanitize(raw) {
            Some(config) => Banner::Config(config),
            None => {
                if !create {
                    *invalid = true;
                }
                Banner::Absent
            }
        },
    }
}

pub fn parse(body: &Body, create: bool) -> Result<Payload, AppError> {
    let mut invalid = false;
    let banks = banks(body, &mut invalid)?;
    let payload = Payload {
        name: required_text(body.value("name"), &mut invalid),
        email: required_text(body.value("email"), &mut invalid),
        phone: text_or_empty(body, "phone", &mut invalid),
        address: text_or_empty(body, "address", &mut invalid),
        city: text_or_empty(body, "city", &mut invalid),
        state: text_or_empty(body, "state", &mut invalid),
        kind: optional_text(body, "type", &mut invalid),
        description: text_or_empty(body, "description", &mut invalid),
        business_image: text_or_empty(body, "business_image", &mut invalid),
        favicon: text_or_empty(body, "favicon", &mut invalid),
        hero_image: text_or_empty(body, "hero_image", &mut invalid),
        banner: banner_of(body, create, &mut invalid),
        cc_vencimiento_dias: days(body, &mut invalid),
        banks,
    };
    if invalid {
        Err(AppError::database_validation())
    } else {
        Ok(payload)
    }
}
