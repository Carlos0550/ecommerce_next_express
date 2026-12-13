use std::time::{SystemTime, UNIX_EPOCH};

use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::{Config, parse_duration};

const DEFAULT_EXPIRES_SECS: u64 = 7 * 24 * 60 * 60;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    pub sub: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub role: String,
    #[serde(rename = "subjectType", default)]
    pub subject_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_image: Option<String>,
    #[serde(default)]
    pub iat: u64,
    #[serde(default)]
    pub exp: u64,
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn sign(config: &Config, claims: &Claims) -> String {
    let Ok(key) = EncodingKey::from_secret(config.jwt_secret.as_bytes()) else {
        return String::new();
    };
    encode(&Header::new(Algorithm::HS256), claims, &key).unwrap_or_default()
}

pub fn issue(
    config: &Config,
    user_id: i32,
    email: &str,
    name: &str,
    role: &str,
    subject_type: &str,
    profile_image: Option<Option<String>>,
) -> String {
    let iat = now_secs();
    let lifetime = parse_duration(&config.jwt_expires_in)
        .map(|d| d.as_millis() as u64 / 1000)
        .unwrap_or(DEFAULT_EXPIRES_SECS);
    let claims = Claims {
        sub: user_id.to_string(),
        email: email.to_string(),
        name: name.to_string(),
        role: role.to_string(),
        subject_type: subject_type.to_string(),
        profile_image: profile_image.clone().flatten(),
        iat,
        exp: iat + lifetime,
    };
    let Ok(mut value) = serde_json::to_value(&claims) else {
        return String::new();
    };
    if let (Some(None), Some(map)) = (&profile_image, value.as_object_mut()) {
        map.insert("profile_image".to_string(), Value::Null);
    }
    let Ok(key) = EncodingKey::from_secret(config.jwt_secret.as_bytes()) else {
        return String::new();
    };
    encode(&Header::new(Algorithm::HS256), &value, &key).unwrap_or_default()
}

pub fn verify(config: &Config, token: &str) -> Option<Claims> {
    let mut validation = Validation::new(Algorithm::HS256);
    validation.algorithms = vec![Algorithm::HS256, Algorithm::HS384, Algorithm::HS512];
    validation.leeway = 0;
    validation.validate_exp = false;
    validation.validate_nbf = false;
    validation.validate_aud = false;
    validation.required_spec_claims.clear();

    let key = DecodingKey::from_secret(config.jwt_secret.as_bytes()).ok()?;
    let data = decode::<Value>(token, &key, &validation).ok()?;
    let value = data.claims;

    let now = now_secs() as f64;
    if let Some(exp) = value.get("exp")
        && now >= exp.as_f64()?
    {
        return None;
    }
    if let Some(nbf) = value.get("nbf")
        && nbf.as_f64()? > now
    {
        return None;
    }

    serde_json::from_value(value).ok()
}
