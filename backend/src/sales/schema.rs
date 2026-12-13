use serde_json::{Map, Value, json};

use super::{ManualProduct, PaymentSplit, SaveSale};
use crate::error::AppError;
use crate::routes::profile::type_name;

pub const PAYMENT_METHODS: [&str; 5] = ["TARJETA", "EFECTIVO", "QR", "NINGUNO", "TRANSFERENCIA"];
pub const SOURCES: [&str; 2] = ["WEB", "CAJA"];
const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

struct Issues(Vec<Value>);

impl Issues {
    fn push(&mut self, path: &str, code: &str, message: String) {
        self.0
            .push(json!({ "path": path, "code": code, "message": message }));
    }

    fn type_error(&mut self, path: &str, expected: &str, value: Option<&Value>) {
        self.push(
            path,
            "invalid_type",
            format!(
                "Invalid input: expected {expected}, received {}",
                value.map_or("undefined", type_name)
            ),
        );
    }

    fn option_error(&mut self, path: &str, options: &[&str]) {
        let listed: Vec<String> = options.iter().map(|o| format!("\"{o}\"")).collect();
        self.push(
            path,
            "invalid_value",
            format!("Invalid option: expected one of {}", listed.join("|")),
        );
    }
}

fn join(parent: &str, key: &str) -> String {
    if parent.is_empty() {
        key.to_string()
    } else {
        format!("{parent}.{key}")
    }
}

fn choice(
    map: &Map<String, Value>,
    key: &str,
    path: &str,
    options: &[&str],
    issues: &mut Issues,
) -> Option<String> {
    match map.get(key) {
        Some(Value::String(text)) if options.contains(&text.as_str()) => Some(text.clone()),
        _ => {
            issues.option_error(&join(path, key), options);
            None
        }
    }
}

fn number_of(value: &Value) -> f64 {
    value.as_f64().unwrap_or(f64::NAN)
}

fn positive_number(
    map: &Map<String, Value>,
    key: &str,
    path: &str,
    issues: &mut Issues,
) -> Option<f64> {
    let at = join(path, key);
    match map.get(key) {
        Some(Value::Number(number)) => {
            let value = number.as_f64().unwrap_or(f64::NAN);
            if value > 0.0 {
                Some(value)
            } else {
                issues.push(
                    &at,
                    "too_small",
                    "Too small: expected number to be >0".to_string(),
                );
                None
            }
        }
        other => {
            issues.type_error(&at, "number", other);
            None
        }
    }
}

fn positive_int(
    map: &Map<String, Value>,
    key: &str,
    path: &str,
    issues: &mut Issues,
) -> Option<i64> {
    let at = join(path, key);
    match map.get(key) {
        Some(Value::Number(number)) => {
            let value = number.as_f64().unwrap_or(f64::NAN);
            if value.fract() != 0.0 {
                issues.type_error(&at, "int", Some(&Value::Number(number.clone())));
                return None;
            }
            if value > MAX_SAFE_INTEGER {
                issues.push(
                    &at,
                    "too_big",
                    "Too big: expected int to be <=9007199254740991".to_string(),
                );
                return None;
            }
            if value < -MAX_SAFE_INTEGER {
                issues.push(
                    &at,
                    "too_small",
                    "Too small: expected int to be >=-9007199254740991".to_string(),
                );
            }
            if value > 0.0 {
                Some(value as i64)
            } else {
                issues.push(
                    &at,
                    "too_small",
                    "Too small: expected number to be >0".to_string(),
                );
                None
            }
        }
        other => {
            issues.type_error(&at, "number", other);
            None
        }
    }
}

fn manual_products(
    map: &Map<String, Value>,
    issues: &mut Issues,
    out: &mut Vec<ManualProduct>,
) -> bool {
    let items = match map.get("manualProducts") {
        None => return false,
        Some(Value::Array(items)) => items,
        other => {
            issues.type_error("manualProducts", "array", other);
            return false;
        }
    };
    for (index, item) in items.iter().enumerate() {
        let path = format!("manualProducts.{index}");
        let Some(entry) = item.as_object() else {
            issues.type_error(&path, "object", Some(item));
            continue;
        };
        let quantity = positive_int(entry, "quantity", &path, issues);
        let title = match entry.get("title") {
            Some(Value::String(text)) if !text.is_empty() => Some(text.clone()),
            Some(Value::String(_)) => {
                issues.push(
                    &join(&path, "title"),
                    "too_small",
                    "Too small: expected string to have >=1 characters".to_string(),
                );
                None
            }
            other => {
                issues.type_error(&join(&path, "title"), "string", other);
                None
            }
        };
        let price = positive_number(entry, "price", &path, issues);
        if let (Some(quantity), Some(title), Some(price)) = (quantity, title, price) {
            out.push(ManualProduct {
                quantity,
                title,
                price,
                options: None,
            });
        }
    }
    true
}

fn payment_splits(
    map: &Map<String, Value>,
    issues: &mut Issues,
    out: &mut Vec<PaymentSplit>,
) -> bool {
    let items = match map.get("payment_methods") {
        None => return false,
        Some(Value::Array(items)) => items,
        other => {
            issues.type_error("payment_methods", "array", other);
            return false;
        }
    };
    for (index, item) in items.iter().enumerate() {
        let path = format!("payment_methods.{index}");
        let Some(entry) = item.as_object() else {
            issues.type_error(&path, "object", Some(item));
            continue;
        };
        let method = choice(entry, "method", &path, &PAYMENT_METHODS, issues);
        let amount = positive_number(entry, "amount", &path, issues);
        if let (Some(method), Some(amount)) = (method, amount) {
            out.push(PaymentSplit { method, amount });
        }
    }
    if items.len() > 2 {
        issues.push(
            "payment_methods",
            "too_big",
            "Too big: expected array to have <=2 items".to_string(),
        );
    }
    true
}

pub fn parse_save(body: Option<&Value>) -> Result<SaveSale, AppError> {
    let mut issues = Issues(Vec::new());
    let Some(map) = body.and_then(Value::as_object) else {
        issues.type_error("", "object", body);
        return Err(failure(issues));
    };
    let mut sale = SaveSale::default();
    if let Some(method) = choice(map, "payment_method", "", &PAYMENT_METHODS, &mut issues) {
        sale.payment_method = method;
    }
    if let Some(source) = choice(map, "source", "", &SOURCES, &mut issues) {
        sale.source = source;
    }
    match map.get("product_ids") {
        Some(Value::Array(ids)) => {
            for (index, id) in ids.iter().enumerate() {
                match id {
                    Value::String(text) => sale.product_ids.push(text.clone()),
                    other => {
                        issues.type_error(&format!("product_ids.{index}"), "string", Some(other))
                    }
                }
            }
        }
        other => issues.type_error("product_ids", "array", other),
    }
    match map.get("user_sale") {
        None => {}
        Some(Value::Object(user_sale)) => match user_sale.get("user_id") {
            None => {}
            Some(Value::String(id)) => sale.user_id = Some(id.clone()),
            other => issues.type_error("user_sale.user_id", "string", other),
        },
        other => issues.type_error("user_sale", "object", other),
    }
    match map.get("tax") {
        None => {}
        Some(Value::Number(number)) => sale.tax = Some(number_of(&Value::Number(number.clone()))),
        other => issues.type_error("tax", "number", other),
    }
    match map.get("loadedManually") {
        None => {}
        Some(Value::Bool(flag)) => sale.loaded_manually = *flag,
        other => issues.type_error("loadedManually", "boolean", other),
    }
    manual_products(map, &mut issues, &mut sale.manual_products);
    payment_splits(map, &mut issues, &mut sale.payment_methods);
    if issues.0.is_empty() {
        Ok(sale)
    } else {
        Err(failure(issues))
    }
}

fn failure(issues: Issues) -> AppError {
    AppError::bad_request("validation_error", "validation_error")
        .with_details(json!({ "issues": issues.0 }))
}
