use serde_json::{Map, Value, json};

use crate::auth::input::js_number;
use crate::error::AppError;
use crate::routes::profile::type_name;

const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;
pub(crate) const DATE_PATTERN: &str = r"/^\d{4}-\d{2}-\d{2}$/";
const PAYMENT_METHODS: [&str; 5] = ["TARJETA", "EFECTIVO", "QR", "NINGUNO", "TRANSFERENCIA"];

#[derive(Default)]
pub(crate) struct Flat {
    form: Vec<Value>,
    fields: Map<String, Value>,
}

impl Flat {
    pub(crate) fn form(&mut self, message: impl Into<String>) {
        self.form.push(Value::String(message.into()));
    }

    pub(crate) fn field(&mut self, key: &str, message: impl Into<String>) {
        let entry = self
            .fields
            .entry(key.to_string())
            .or_insert_with(|| Value::Array(Vec::new()));
        if let Value::Array(items) = entry {
            items.push(Value::String(message.into()));
        }
    }

    pub(crate) fn finish(self) -> Result<(), AppError> {
        if self.form.is_empty() && self.fields.is_empty() {
            Ok(())
        } else {
            Err(AppError::invalid_payload(json!({
                "formErrors": self.form,
                "fieldErrors": self.fields,
            })))
        }
    }
}

pub(crate) fn received(value: Option<&Value>) -> &'static str {
    value.map_or("undefined", type_name)
}

pub(crate) fn expected_string(value: Option<&Value>) -> String {
    format!(
        "Invalid input: expected string, received {}",
        received(value)
    )
}

fn payment_methods_message() -> String {
    let listed: Vec<String> = PAYMENT_METHODS.iter().map(|m| format!("\"{m}\"")).collect();
    format!("Invalid option: expected one of {}", listed.join("|"))
}

fn text_field(
    map: &Map<String, Value>,
    key: &str,
    required: bool,
    min_message: Option<&str>,
    flat: &mut Flat,
) -> Option<String> {
    match map.get(key) {
        None if !required => None,
        Some(Value::String(text)) => {
            if text.is_empty() {
                flat.field(
                    key,
                    min_message.unwrap_or("Too small: expected string to have >=1 characters"),
                );
                None
            } else {
                Some(text.clone())
            }
        }
        other => {
            flat.field(key, expected_string(other));
            None
        }
    }
}

fn optional_text(map: &Map<String, Value>, key: &str, flat: &mut Flat) -> Option<String> {
    match map.get(key) {
        None => None,
        Some(Value::String(text)) => Some(text.clone()),
        other => {
            flat.field(key, expected_string(other));
            None
        }
    }
}

pub fn parse_float(text: &str) -> f64 {
    let trimmed =
        text.trim_start_matches(|c: char| (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}');
    let (negative, body) = match trimmed.as_bytes().first() {
        Some(b'-') => (true, &trimmed[1..]),
        Some(b'+') => (false, &trimmed[1..]),
        _ => (false, trimmed),
    };
    if body.starts_with("Infinity") {
        return if negative {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
    }
    let bytes = body.as_bytes();
    let mut end = 0;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
    }
    let mut digits = end;
    if end < bytes.len() && bytes[end] == b'.' {
        let mut fraction = end + 1;
        while fraction < bytes.len() && bytes[fraction].is_ascii_digit() {
            fraction += 1;
        }
        digits += fraction - end - 1;
        end = fraction;
    }
    if digits == 0 {
        return f64::NAN;
    }
    if end < bytes.len() && (bytes[end] == b'e' || bytes[end] == b'E') {
        let mut probe = end + 1;
        if probe < bytes.len() && (bytes[probe] == b'+' || bytes[probe] == b'-') {
            probe += 1;
        }
        let start = probe;
        while probe < bytes.len() && bytes[probe].is_ascii_digit() {
            probe += 1;
        }
        if probe > start {
            end = probe;
        }
    }
    let literal = body[..end].trim_end_matches('.');
    let value: f64 = literal.parse().unwrap_or(f64::NAN);
    if negative { -value } else { value }
}

fn amount_field(map: &Map<String, Value>, required: bool, flat: &mut Flat) -> Option<f64> {
    let number = match map.get("amount") {
        None if !required => return None,
        Some(Value::Number(number)) => number.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(text)) => parse_float(text),
        _ => {
            flat.field("amount", "Invalid input");
            return None;
        }
    };
    if number.is_finite() && number > 0.0 {
        Some(number)
    } else {
        flat.field("amount", "El monto debe ser mayor a 0");
        None
    }
}

fn payment_field(map: &Map<String, Value>, required: bool, flat: &mut Flat) -> Option<String> {
    match map.get("payment_method") {
        None if !required => None,
        Some(Value::String(text)) if PAYMENT_METHODS.contains(&text.as_str()) => Some(text.clone()),
        _ => {
            flat.field("payment_method", payment_methods_message());
            None
        }
    }
}

pub(crate) fn is_date_shape(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes.iter().enumerate().all(|(index, byte)| match index {
            4 | 7 => *byte == b'-',
            _ => byte.is_ascii_digit(),
        })
}

fn date_field(map: &Map<String, Value>, required: bool, flat: &mut Flat) -> Option<String> {
    match map.get("egreso_date") {
        None if !required => None,
        Some(Value::String(text)) => {
            if is_date_shape(text) {
                Some(text.clone())
            } else {
                flat.field("egreso_date", "Fecha inválida (YYYY-MM-DD)");
                None
            }
        }
        other => {
            flat.field("egreso_date", expected_string(other));
            None
        }
    }
}

pub(crate) fn object_of<'a>(
    body: Option<&'a Value>,
    flat: &mut Flat,
) -> Option<&'a Map<String, Value>> {
    match body.and_then(Value::as_object) {
        Some(map) => Some(map),
        None => {
            flat.form(format!(
                "Invalid input: expected object, received {}",
                received(body)
            ));
            None
        }
    }
}

#[derive(Default)]
pub struct EgresoInput {
    pub title: Option<String>,
    pub description: Option<String>,
    pub amount: Option<f64>,
    pub payment_method: Option<String>,
    pub category_id: Option<String>,
    pub egreso_date: Option<String>,
}

pub fn parse_egreso(body: Option<&Value>, create: bool) -> Result<EgresoInput, AppError> {
    let mut flat = Flat::default();
    let mut input = EgresoInput::default();
    if let Some(map) = object_of(body, &mut flat) {
        input = EgresoInput {
            title: text_field(
                map,
                "title",
                create,
                create.then_some("El título es obligatorio"),
                &mut flat,
            ),
            description: optional_text(map, "description", &mut flat),
            amount: amount_field(map, create, &mut flat),
            payment_method: payment_field(map, create, &mut flat),
            category_id: text_field(
                map,
                "category_id",
                create,
                create.then_some("La categoría es obligatoria"),
                &mut flat,
            ),
            egreso_date: date_field(map, create, &mut flat),
        };
    }
    flat.finish()?;
    Ok(input)
}

#[derive(Default)]
pub struct CategoryInput {
    pub title: Option<String>,
    pub description: Option<String>,
    pub color: Option<String>,
}

fn is_color(text: &str) -> bool {
    let Some(hex) = text.strip_prefix('#') else {
        return false;
    };
    (hex.len() == 3 || hex.len() == 6) && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn parse_category(body: Option<&Value>, create: bool) -> Result<CategoryInput, AppError> {
    let mut flat = Flat::default();
    let mut input = CategoryInput::default();
    if let Some(map) = object_of(body, &mut flat) {
        let title = text_field(
            map,
            "title",
            create,
            create.then_some("El título es obligatorio"),
            &mut flat,
        );
        let description = optional_text(map, "description", &mut flat);
        let color = match map.get("color") {
            None => None,
            Some(Value::String(text)) => {
                if is_color(text) {
                    Some(text.clone())
                } else {
                    flat.field("color", "Color inválido");
                    None
                }
            }
            other => {
                flat.field("color", expected_string(other));
                None
            }
        };
        input = CategoryInput {
            title,
            description,
            color,
        };
    }
    flat.finish()?;
    Ok(input)
}

pub struct ListQuery {
    pub page: i64,
    pub limit: i64,
    pub search: Option<String>,
    pub category_id: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
}

pub(crate) fn query_number(text: &str) -> Option<f64> {
    let trimmed =
        text.trim_matches(|c: char| (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}');
    for (prefix, radix) in [
        ("0x", 16),
        ("0X", 16),
        ("0b", 2),
        ("0B", 2),
        ("0o", 8),
        ("0O", 8),
    ] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            return u64::from_str_radix(rest, radix).ok().map(|n| n as f64);
        }
    }
    match trimmed {
        "Infinity" | "+Infinity" => Some(f64::INFINITY),
        "-Infinity" => Some(f64::NEG_INFINITY),
        _ => js_number(trimmed),
    }
}

pub(crate) fn page_number(
    values: &[&str],
    key: &str,
    max: Option<f64>,
    flat: &mut Flat,
) -> Option<i64> {
    match values {
        [] => None,
        [one] => {
            let Some(number) = query_number(one) else {
                flat.field(key, "Invalid input: expected number, received NaN");
                return None;
            };
            if !number.is_finite() {
                flat.field(key, "Invalid input: expected number, received number");
                return None;
            }
            if number.fract() != 0.0 {
                flat.field(key, "Invalid input: expected int, received number");
                return None;
            }
            let before = flat
                .fields
                .get(key)
                .map_or(0, |v| v.as_array().map_or(0, Vec::len));
            if number > MAX_SAFE_INTEGER {
                flat.field(key, "Too big: expected int to be <=9007199254740991");
            } else if number < -MAX_SAFE_INTEGER {
                flat.field(key, "Too small: expected int to be >=-9007199254740991");
            }
            if number < 1.0 {
                flat.field(key, "Too small: expected number to be >=1");
            }
            if let Some(max) = max.filter(|max| number > *max) {
                flat.field(key, format!("Too big: expected number to be <={max}"));
            }
            let after = flat
                .fields
                .get(key)
                .map_or(0, |v| v.as_array().map_or(0, Vec::len));
            (before == after).then_some(number as i64)
        }
        _ => {
            flat.field(key, "Invalid input");
            None
        }
    }
}

pub(crate) fn string_param(
    values: &[&str],
    key: &str,
    pattern: Option<&str>,
    flat: &mut Flat,
) -> Option<String> {
    match values {
        [] => None,
        [one] => match pattern {
            Some(pattern) if !is_date_shape(one) => {
                flat.field(key, format!("Invalid string: must match pattern {pattern}"));
                None
            }
            _ => Some((*one).to_string()),
        },
        _ => {
            flat.field(key, "Invalid input: expected string, received array");
            None
        }
    }
}

pub fn parse_list_query(params: &[(String, String)]) -> Result<ListQuery, AppError> {
    let values = |key: &str| -> Vec<&str> {
        params
            .iter()
            .filter(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
            .collect()
    };
    let mut flat = Flat::default();
    let page = page_number(&values("page"), "page", None, &mut flat);
    let limit = page_number(&values("limit"), "limit", Some(100.0), &mut flat);
    let search = string_param(&values("search"), "search", None, &mut flat);
    let category_id = string_param(&values("category_id"), "category_id", None, &mut flat);
    let start_date = string_param(
        &values("start_date"),
        "start_date",
        Some(DATE_PATTERN),
        &mut flat,
    );
    let end_date = string_param(
        &values("end_date"),
        "end_date",
        Some(DATE_PATTERN),
        &mut flat,
    );
    flat.finish()?;
    Ok(ListQuery {
        page: page.unwrap_or(1),
        limit: limit.unwrap_or(20),
        search,
        category_id,
        start_date,
        end_date,
    })
}

pub fn calendar_date(text: &str) -> bool {
    let year: i32 = text[0..4].parse().unwrap_or(0);
    let month: u32 = text[5..7].parse().unwrap_or(0);
    let day: u32 = text[8..10].parse().unwrap_or(0);
    if year < 1 || !(1..=12).contains(&month) || day < 1 {
        return false;
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let days = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    day <= days
}
