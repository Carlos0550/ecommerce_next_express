use serde_json::{Map, Value};

use crate::error::AppError;

pub struct Body(Map<String, Value>);

impl Body {
    pub fn new(value: Value) -> Body {
        match value {
            Value::Object(map) => Body(map),
            _ => Body(Map::new()),
        }
    }

    pub fn truthy(&self, key: &str) -> bool {
        self.0.get(key).is_some_and(js_truthy)
    }

    pub fn value(&self, key: &str) -> Option<&Value> {
        self.0.get(key)
    }

    pub fn text(&self, key: &str) -> Option<&str> {
        self.0.get(key).and_then(Value::as_str)
    }

    pub fn require(&self, keys: &[&str]) -> Result<(), AppError> {
        if keys.iter().all(|key| self.truthy(key)) {
            Ok(())
        } else {
            Err(AppError::missing_fields(keys))
        }
    }

    pub fn required_text(&self, key: &str) -> Result<&str, AppError> {
        self.text(key).ok_or_else(AppError::database_validation)
    }

    pub fn password(&self, key: &str) -> Result<&str, AppError> {
        match self.text(key) {
            Some(value) if crate::auth::password::is_strong(value) => Ok(value),
            _ => Err(AppError::weak_password()),
        }
    }

    pub fn credentials(&self) -> Option<(&str, &str)> {
        match (self.text("email"), self.text("password")) {
            (Some(email), Some(password)) if !email.is_empty() && !password.is_empty() => {
                Some((email, password))
            }
            _ => None,
        }
    }
}

pub fn js_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().is_some_and(|n| n != 0.0 && !n.is_nan()),
        Value::String(text) => !text.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

pub fn js_number(text: &str) -> Option<f64> {
    let trimmed = text.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    if trimmed.is_empty() {
        return Some(0.0);
    }
    let body = trimmed.strip_prefix(['+', '-']).unwrap_or(trimmed);
    let valid_chars = body
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-'));
    if !valid_chars || !body.starts_with(|c: char| c.is_ascii_digit() || c == '.') {
        return None;
    }
    trimmed.parse::<f64>().ok().filter(|n| n.is_finite())
}

pub fn integer_id(value: f64) -> Result<i32, AppError> {
    if value.fract() == 0.0 && value >= f64::from(i32::MIN) && value <= f64::from(i32::MAX) {
        Ok(value as i32)
    } else {
        Err(AppError::database_validation())
    }
}

pub fn capitalize(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut previous_word = false;
    for ch in name.chars() {
        let word = ch.is_ascii_alphanumeric() || ch == '_';
        if word && !previous_word {
            out.push(ch.to_ascii_uppercase());
        } else {
            out.push(ch);
        }
        previous_word = word;
    }
    out
}

pub fn normalize_name(name: &str) -> String {
    name.trim().to_lowercase()
}

fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

fn in_ranges(ch: char, ranges: &[(u32, u32)]) -> bool {
    let code = ch as u32;
    ranges.iter().any(|(lo, hi)| code >= *lo && code <= *hi)
}

const UTF8_LOCAL: [(u32, u32); 3] = [(0xA1, 0xD7FF), (0xF900, 0xFDCF), (0xFDF0, 0xFFEF)];
const UTF8_QUOTED: [(u32, u32); 3] = [(0xA0, 0xD7FF), (0xF900, 0xFDCF), (0xFDF0, 0xFFEF)];

fn local_part_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || "!#$%&'*+-/=?^_`{|}~".contains(ch) || in_ranges(ch, &UTF8_LOCAL)
}

fn quoted_ok(inner: &str) -> bool {
    let chars: Vec<char> = inner.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        let ch = chars[index];
        let code = ch as u32;
        if ch == '\\' {
            index += 1;
            let Some(next) = chars.get(index) else {
                return false;
            };
            let next_code = *next as u32;
            let ok = matches!(next_code, 0x01..=0x09 | 0x0b | 0x0c | 0x0d..=0x7f)
                || in_ranges(*next, &UTF8_QUOTED);
            if !ok {
                return false;
            }
        } else {
            let ok = ch.is_whitespace()
                || matches!(code, 0x01..=0x08 | 0x0b | 0x0c | 0x0e..=0x1f | 0x7f | 0x21 | 0x23..=0x5b | 0x5d..=0x7e)
                || in_ranges(ch, &UTF8_QUOTED);
            if !ok {
                return false;
            }
        }
        index += 1;
    }
    true
}

fn fqdn_ok(domain: &str) -> bool {
    let parts: Vec<&str> = domain.split('.').collect();
    let tld = parts[parts.len() - 1];
    if parts.len() < 2 {
        return false;
    }
    let tld_chars: Vec<char> = tld.chars().collect();
    let plain_tld = tld_chars.len() >= 2
        && tld_chars.iter().all(|c| {
            c.is_ascii_alphabetic()
                || in_ranges(
                    *c,
                    &[
                        (0xA1, 0xA8),
                        (0xAA, 0xD7FF),
                        (0xF900, 0xFDCF),
                        (0xFDF0, 0xFFEF),
                    ],
                )
        });
    let lower = tld.to_ascii_lowercase();
    let punycode_tld = lower.len() >= 4
        && lower.starts_with("xn")
        && lower[2..]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-');
    if !plain_tld && !punycode_tld {
        return false;
    }
    if tld.chars().any(|c| c.is_whitespace() || c == '\u{feff}') {
        return false;
    }
    if !tld.is_empty() && tld.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    parts.iter().all(|part| {
        if utf16_len(part) > 63 || part.is_empty() {
            return false;
        }
        if !part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || (c as u32) >= 0xA1)
        {
            return false;
        }
        if part.chars().any(|c| ('\u{ff01}'..='\u{ff5e}').contains(&c)) {
            return false;
        }
        if part.starts_with('-') || part.ends_with('-') {
            return false;
        }
        !part.contains('_')
    })
}

pub fn is_email_valid(email: &str) -> bool {
    if utf16_len(email) > 254 {
        return false;
    }
    let mut parts: Vec<&str> = email.split('@').collect();
    let domain = parts.pop().unwrap_or("");
    let user = parts.join("@");
    if user.len() > 64 || domain.len() > 254 {
        return false;
    }
    if !fqdn_ok(domain) {
        return false;
    }
    if user.len() >= 2 && user.starts_with('"') && user.ends_with('"') {
        return quoted_ok(&user[1..user.len() - 1]);
    }
    user.split('.')
        .all(|part| !part.is_empty() && part.chars().all(local_part_char))
}
