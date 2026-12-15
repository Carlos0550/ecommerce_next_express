use std::collections::HashMap;
use std::fmt;
use std::time::Duration;

const DEFAULT_TZ: &str = "America/Argentina/Buenos_Aires";

#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub jwt_secret: String,
    pub jwt_expires_in: String,
    pub is_production: bool,
    pub port: u16,
    pub allowed_origins: Vec<String>,
    pub app_tz: String,
    pub bcrypt_salt_rounds: u32,
    pub redis_url: Option<String>,
    pub uploads_dir: String,
    pub temp_uploads_dir: String,
    pub purge_state_file: String,
    pub log_level: Option<String>,
    pub resend_api_key: Option<String>,
    pub resend_from: Option<String>,
    pub sales_email_to: Option<String>,
    pub store_url: Option<String>,
    pub administrative_panel_url: Option<String>,
    pub rustfs_endpoint: String,
    pub rustfs_port: u16,
    pub rustfs_use_ssl: bool,
    pub rustfs_access_key: String,
    pub rustfs_secret_key: String,
    pub rustfs_bucket: String,
    pub rustfs_public_url: Option<String>,
    pub trust_proxy: u32,
    pub local_admin_email: Option<String>,
    pub local_admin_password: Option<String>,
    pub local_admin_name: Option<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    Missing(Vec<&'static str>),
    Invalid { var: &'static str, reason: String },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigError::Missing(vars) => write!(
                f,
                "Variables de entorno obligatorias ausentes: {}",
                vars.join(", ")
            ),
            ConfigError::Invalid { var, reason } => {
                write!(f, "Variable de entorno {var} inválida: {reason}")
            }
        }
    }
}

impl std::error::Error for ConfigError {}

fn default_temp_uploads_dir() -> String {
    std::env::temp_dir()
        .join("cinnamon-uploads")
        .to_string_lossy()
        .to_string()
}

fn default_purge_state_file() -> String {
    std::env::temp_dir()
        .join("cinnamon-product-purge-lastrun")
        .to_string_lossy()
        .to_string()
}

impl Config {
    pub fn from_env() -> Result<Config, ConfigError> {
        Config::from_lookup(|name| std::env::var(name).ok())
    }

    pub fn from_map(vars: &HashMap<String, String>) -> Result<Config, ConfigError> {
        Config::from_lookup(|name| vars.get(name).cloned())
    }

    pub fn from_lookup<F>(lookup: F) -> Result<Config, ConfigError>
    where
        F: Fn(&str) -> Option<String>,
    {
        let get = |name: &str| -> Option<String> {
            lookup(name)
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };

        let is_production = get("NODE_ENV").as_deref() == Some("production");
        let mut missing: Vec<&'static str> = Vec::new();

        let database_url = get("DATABASE_URL");
        if database_url.is_none() {
            missing.push("DATABASE_URL");
        }
        let jwt_secret = get("JWT_SECRET");
        if jwt_secret.is_none() {
            missing.push("JWT_SECRET");
        }

        let mut require_in_production = |name: &'static str| -> Option<String> {
            let value = get(name);
            if is_production && value.is_none() {
                missing.push(name);
            }
            value
        };

        let resend_api_key = require_in_production("RESEND_API_KEY");
        let resend_from = require_in_production("RESEND_FROM");
        let store_url = require_in_production("STORE_URL");
        let administrative_panel_url = require_in_production("ADMINISTRATIVE_PANEL_URL");
        let rustfs_endpoint = require_in_production("RUSTFS_ENDPOINT");
        let rustfs_port_raw = require_in_production("RUSTFS_PORT");
        let rustfs_use_ssl_raw = require_in_production("RUSTFS_USE_SSL");
        let rustfs_access_key = require_in_production("RUSTFS_ACCESS_KEY");
        let rustfs_secret_key = require_in_production("RUSTFS_SECRET_KEY");

        if !missing.is_empty() {
            return Err(ConfigError::Missing(missing));
        }

        let database_url = database_url.unwrap_or_default();
        if !(database_url.starts_with("postgres://") || database_url.starts_with("postgresql://")) {
            return Err(ConfigError::Invalid {
                var: "DATABASE_URL",
                reason: "debe empezar con postgres:// o postgresql://".to_string(),
            });
        }

        let port = parse_number::<u16>(get("PORT"), "PORT", 3001)?;
        let bcrypt_salt_rounds =
            parse_number::<u32>(get("BCRYPT_SALT_ROUNDS"), "BCRYPT_SALT_ROUNDS", 10)?;
        let trust_proxy = parse_number::<u32>(get("TRUST_PROXY"), "TRUST_PROXY", 0)?;
        let rustfs_port = parse_number::<u16>(rustfs_port_raw, "RUSTFS_PORT", 9000)?;

        let allowed_origins = get("ALLOWED_ORIGINS")
            .map(|raw| {
                raw.split(',')
                    .map(|origin| origin.trim().to_string())
                    .filter(|origin| !origin.is_empty())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();

        let mut warnings = Vec::new();
        let app_tz = match get("APP_TZ") {
            Some(tz) if jiff::tz::TimeZone::get(&tz).is_ok() => tz,
            Some(tz) => {
                warnings.push(format!("APP_TZ inválida ({tz}), se usa {DEFAULT_TZ}"));
                DEFAULT_TZ.to_string()
            }
            None => DEFAULT_TZ.to_string(),
        };

        Ok(Config {
            database_url,
            jwt_secret: jwt_secret.unwrap_or_default(),
            jwt_expires_in: get("JWT_EXPIRES_IN").unwrap_or_else(|| "7d".to_string()),
            is_production,
            port,
            allowed_origins,
            app_tz,
            bcrypt_salt_rounds,
            redis_url: get("REDIS_URL"),
            uploads_dir: get("UPLOADS_DIR").unwrap_or_else(|| "uploads".to_string()),
            temp_uploads_dir: get("TEMP_UPLOADS_DIR").unwrap_or_else(default_temp_uploads_dir),
            purge_state_file: get("PRODUCT_PURGE_STATE_FILE")
                .unwrap_or_else(default_purge_state_file),
            log_level: get("LOG_LEVEL"),
            resend_api_key,
            resend_from,
            sales_email_to: get("SALES_EMAIL_TO"),
            store_url,
            administrative_panel_url,
            rustfs_endpoint: rustfs_endpoint.unwrap_or_else(|| "localhost".to_string()),
            rustfs_port,
            rustfs_use_ssl: rustfs_use_ssl_raw.as_deref() == Some("true"),
            rustfs_access_key: rustfs_access_key.unwrap_or_else(|| "rustfsadmin".to_string()),
            rustfs_secret_key: rustfs_secret_key.unwrap_or_else(|| "rustfsadmin".to_string()),
            rustfs_bucket: get("RUSTFS_BUCKET").unwrap_or_else(|| "images".to_string()),
            rustfs_public_url: get("RUSTFS_PUBLIC_URL")
                .map(|url| url.trim_end_matches('/').to_string()),
            trust_proxy,
            local_admin_email: get("LOCAL_ADMIN_EMAIL"),
            local_admin_password: lookup("LOCAL_ADMIN_PASSWORD").filter(|v| !v.is_empty()),
            local_admin_name: get("LOCAL_ADMIN_NAME"),
            warnings,
        })
    }

    pub fn for_tests() -> Config {
        Config {
            database_url: "postgres://cinnamon:cinnamon@127.0.0.1:5440/cinnamon".to_string(),
            jwt_secret: "test-jwt-secret-for-cinnamon-tests".to_string(),
            jwt_expires_in: "7d".to_string(),
            is_production: false,
            port: 3001,
            allowed_origins: Vec::new(),
            app_tz: DEFAULT_TZ.to_string(),
            bcrypt_salt_rounds: 4,
            redis_url: None,
            uploads_dir: "uploads".to_string(),
            temp_uploads_dir: default_temp_uploads_dir(),
            purge_state_file: default_purge_state_file(),
            log_level: None,
            resend_api_key: None,
            resend_from: Some("Cinnamon <no-reply@cinnamon.test>".to_string()),
            sales_email_to: None,
            store_url: Some("http://localhost:3001".to_string()),
            administrative_panel_url: Some("http://localhost:3000".to_string()),
            rustfs_endpoint: "localhost".to_string(),
            rustfs_port: 9000,
            rustfs_use_ssl: false,
            rustfs_access_key: "rustfsadmin".to_string(),
            rustfs_secret_key: "rustfsadmin".to_string(),
            rustfs_bucket: "images".to_string(),
            rustfs_public_url: None,
            trust_proxy: 0,
            local_admin_email: None,
            local_admin_password: None,
            local_admin_name: None,
            warnings: Vec::new(),
        }
    }
}

fn parse_number<T>(raw: Option<String>, var: &'static str, default: T) -> Result<T, ConfigError>
where
    T: std::str::FromStr,
{
    match raw {
        None => Ok(default),
        Some(value) => value.parse::<T>().map_err(|_| ConfigError::Invalid {
            var,
            reason: format!("valor no válido: {value}"),
        }),
    }
}

pub fn parse_duration(input: &str) -> Option<Duration> {
    if input.is_empty() || input.len() > 100 {
        return None;
    }
    let bytes = input.as_bytes();
    let mut index = 0;
    let mut dots = 0;
    while index < bytes.len() && (bytes[index].is_ascii_digit() || bytes[index] == b'.') {
        if bytes[index] == b'.' {
            dots += 1;
        }
        index += 1;
    }
    if index == 0 || dots > 1 {
        return None;
    }
    let number_text = &input[..index];
    if number_text == "." {
        return None;
    }
    let number: f64 = number_text.parse().ok()?;
    let rest = input[index..].trim_start_matches(' ');
    let unit = rest.to_ascii_lowercase();
    let millis_per_unit: f64 = match unit.as_str() {
        "" => 1000.0,
        "ms" | "msec" | "msecs" | "millisecond" | "milliseconds" => 1.0,
        "s" | "sec" | "secs" | "second" | "seconds" => 1000.0,
        "m" | "min" | "mins" | "minute" | "minutes" => 60_000.0,
        "h" | "hr" | "hrs" | "hour" | "hours" => 3_600_000.0,
        "d" | "day" | "days" => 86_400_000.0,
        "w" | "week" | "weeks" => 604_800_000.0,
        "y" | "yr" | "yrs" | "year" | "years" => 31_557_600_000.0,
        _ => return None,
    };
    let millis = number * millis_per_unit;
    if !millis.is_finite() || millis < 0.0 || millis > u64::MAX as f64 {
        return None;
    }
    Some(Duration::from_millis(millis.round() as u64))
}
