use std::cmp::Ordering;

use serde_json::Value;

use crate::auth::input::{js_number, js_truthy};

pub fn to_number(value: &Value) -> f64 {
    match value {
        Value::Null => 0.0,
        Value::Bool(flag) => f64::from(u8::from(*flag)),
        Value::Number(number) => number.as_f64().unwrap_or(f64::NAN),
        Value::String(text) => js_number(text).unwrap_or(f64::NAN),
        Value::Array(items) => match items.as_slice() {
            [] => 0.0,
            [Value::Null] => 0.0,
            [Value::Number(number)] => number.as_f64().unwrap_or(f64::NAN),
            [Value::String(text)] => js_number(text).unwrap_or(f64::NAN),
            _ => f64::NAN,
        },
        Value::Object(_) => f64::NAN,
    }
}

pub fn number_to_string(number: f64) -> String {
    if number.fract() == 0.0 && number.abs() < 1e21 {
        format!("{number:.0}")
    } else {
        number.to_string()
    }
}

pub fn to_string(value: Option<&Value>) -> String {
    match value {
        None => "undefined".to_string(),
        Some(Value::Null) => "null".to_string(),
        Some(Value::Bool(flag)) => flag.to_string(),
        Some(Value::Number(number)) => number_to_string(number.as_f64().unwrap_or(f64::NAN)),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| match item {
                Value::Null => String::new(),
                other => to_string(Some(other)),
            })
            .collect::<Vec<_>>()
            .join(","),
        Some(Value::Object(_)) => "[object Object]".to_string(),
    }
}

pub fn stringify(value: &Value) -> String {
    match value {
        Value::Number(number) => match number.as_f64() {
            Some(float) if float.is_finite() => number_to_string(float),
            _ => "null".to_string(),
        },
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().map(stringify).collect();
            format!("[{}]", parts.join(","))
        }
        Value::Object(map) => {
            let parts: Vec<String> = map
                .iter()
                .map(|(key, item)| format!("{}:{}", Value::String(key.clone()), stringify(item)))
                .collect();
            format!("{{{}}}", parts.join(","))
        }
        other => other.to_string(),
    }
}

fn fold(ch: char) -> (u8, char, bool, bool) {
    let upper = ch.is_uppercase();
    let lower = ch.to_lowercase().next().unwrap_or(ch);
    let (base, accented) = match lower {
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => ('a', true),
        'é' | 'è' | 'ê' | 'ë' => ('e', true),
        'í' | 'ì' | 'î' | 'ï' => ('i', true),
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' => ('o', true),
        'ú' | 'ù' | 'û' | 'ü' => ('u', true),
        'ñ' => ('n', true),
        'ç' => ('c', true),
        other => (other, false),
    };
    let class = if base.is_whitespace() {
        0
    } else if base.is_alphabetic() {
        3
    } else if base.is_numeric() {
        2
    } else {
        1
    };
    (class, base, accented, upper)
}

fn locale_compare(left: &str, right: &str) -> Ordering {
    let a: Vec<_> = left.chars().map(fold).collect();
    let b: Vec<_> = right.chars().map(fold).collect();
    let primary = a
        .iter()
        .map(|f| (f.0, f.1))
        .cmp(b.iter().map(|f| (f.0, f.1)));
    primary
        .then_with(|| a.iter().map(|f| f.2).cmp(b.iter().map(|f| f.2)))
        .then_with(|| a.iter().map(|f| f.3).cmp(b.iter().map(|f| f.3)))
}

fn sort_key(item: &Value) -> Option<String> {
    match item {
        Value::Null => None,
        Value::Object(map) => match map.get("name") {
            None | Some(Value::Null) => Some(String::new()),
            Some(Value::String(text)) => Some(text.clone()),
            Some(other) if !js_truthy(other) => Some(String::new()),
            Some(_) => None,
        },
        _ => Some(String::new()),
    }
}

fn sorted(items: &[Value]) -> Option<Vec<&Value>> {
    if items.len() < 2 {
        return Some(items.iter().collect());
    }
    let mut keyed: Vec<(String, &Value)> = Vec::with_capacity(items.len());
    for item in items {
        keyed.push((sort_key(item)?, item));
    }
    keyed.sort_by(|a, b| locale_compare(&a.0, &b.0));
    Some(keyed.into_iter().map(|(_, item)| item).collect())
}

pub fn options_equal(stored: &Value, incoming: &Value) -> bool {
    let (a_truthy, b_truthy) = (js_truthy(stored), js_truthy(incoming));
    if !a_truthy && !b_truthy {
        return true;
    }
    if !a_truthy || !b_truthy {
        return false;
    }
    let (Value::Array(a), Value::Array(b)) = (stored, incoming) else {
        return stringify(stored) == stringify(incoming);
    };
    if a.len() != b.len() {
        return false;
    }
    let (Some(sorted_a), Some(sorted_b)) = (sorted(a), sorted(b)) else {
        return false;
    };
    sorted_a
        .iter()
        .map(|item| stringify(item))
        .eq(sorted_b.iter().map(|item| stringify(item)))
}
