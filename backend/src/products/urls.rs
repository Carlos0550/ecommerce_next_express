use serde_json::Value;

use crate::storage::Storage;

pub fn rewrite(storage: &dyn Storage, stored: &str) -> String {
    if stored.is_empty() {
        return String::new();
    }
    let base = storage.public_base();
    if let Ok(url) = reqwest::Url::parse(stored) {
        return format!("{base}{}", url.path());
    }
    let bucket = storage.bucket();
    let trimmed = stored.trim_start_matches('/');
    let prefixed = format!("{}/", bucket.to_lowercase());
    if trimmed.to_lowercase().starts_with(&prefixed) {
        format!("{base}/{trimmed}")
    } else {
        format!("{base}/{bucket}/{trimmed}")
    }
}

pub fn rewrite_value(storage: &dyn Storage, value: &mut Value) {
    if let Value::String(text) = value {
        *text = rewrite(storage, text);
    }
}

pub fn rewrite_images(storage: &dyn Storage, value: &mut Value) {
    if let Value::Array(items) = value {
        for item in items {
            rewrite_value(storage, item);
        }
    }
}

pub fn key_of(storage: &dyn Storage, url: &str) -> Option<String> {
    if let Ok(parsed) = reqwest::Url::parse(url) {
        let prefix = format!("/{}/", storage.bucket());
        if let Some(key) = parsed.path().strip_prefix(&prefix)
            && !key.is_empty()
        {
            return Some(key.to_string());
        }
    }
    storage.key_from_url(url)
}

pub async fn delete_urls(storage: &dyn Storage, urls: &[Value]) {
    for url in urls.iter().filter_map(Value::as_str) {
        if let Some(key) = key_of(storage, url)
            && let Err(error) = storage.delete(&key).await
        {
            tracing::warn!(error = %error, key, "product_image_delete_failed");
        }
    }
}
