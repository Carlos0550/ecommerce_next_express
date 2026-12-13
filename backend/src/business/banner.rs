use serde_json::{Map, Value};

use super::is_http;
use crate::state::AppState;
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

pub fn sanitize(raw: &Value) -> Option<Value> {
    let empty = Map::new();
    let map = match raw {
        Value::Object(map) => map,
        Value::Array(_) => &empty,
        _ => return None,
    };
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

fn resolve(state: &AppState, relative: &str) -> String {
    state.storage.public_url(&format!("business/{relative}"))
}

pub fn resolve_urls(business: &mut Value, state: &AppState) {
    let Some(map) = business.as_object_mut() else {
        return;
    };
    for key in ["business_image", "favicon", "hero_image"] {
        let resolved = match map.get(key) {
            Some(Value::String(text)) if !text.is_empty() => Some(if is_http(text) {
                text.clone()
            } else {
                resolve(state, text)
            }),
            _ => None,
        };
        match resolved {
            Some(url) => {
                map.insert(key.to_string(), Value::String(url));
            }
            None => {
                map.remove(key);
            }
        }
    }
    if let Some(Value::Object(config)) = map.get_mut("banner_config") {
        let images: Vec<Value> = match config.get("custom_images") {
            Some(Value::Array(items)) => items
                .iter()
                .map(|item| match item {
                    Value::String(text) if !text.is_empty() && !is_http(text) => {
                        Value::String(resolve(state, text))
                    }
                    other => other.clone(),
                })
                .collect(),
            _ => Vec::new(),
        };
        config.insert("custom_images".into(), Value::Array(images));
    }
}
