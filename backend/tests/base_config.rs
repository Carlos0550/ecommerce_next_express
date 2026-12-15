use std::{collections::HashMap, path::Path, time::Duration};

use cinnamon_api::config::{Config, parse_duration};
use rstest::rstest;

const ALL_VARS: &[&str] = &[
    "DATABASE_URL",
    "JWT_SECRET",
    "JWT_EXPIRES_IN",
    "NODE_ENV",
    "PORT",
    "ALLOWED_ORIGINS",
    "APP_TZ",
    "BCRYPT_SALT_ROUNDS",
    "REDIS_URL",
    "UPLOADS_DIR",
    "LOG_LEVEL",
    "RESEND_API_KEY",
    "RESEND_FROM",
    "SALES_EMAIL_TO",
    "STORE_URL",
    "ADMINISTRATIVE_PANEL_URL",
    "RUSTFS_ENDPOINT",
    "RUSTFS_PORT",
    "RUSTFS_USE_SSL",
    "RUSTFS_ACCESS_KEY",
    "RUSTFS_SECRET_KEY",
    "RUSTFS_BUCKET",
    "RUSTFS_PUBLIC_URL",
    "TRUST_PROXY",
    "LOCAL_ADMIN_EMAIL",
    "LOCAL_ADMIN_PASSWORD",
    "LOCAL_ADMIN_NAME",
];

const DEV_MIN: &[(&str, &str)] = &[
    ("DATABASE_URL", "postgres://u:p@localhost:5432/db"),
    ("JWT_SECRET", "secreto-de-prueba"),
];

const PROD_FULL: &[(&str, &str)] = &[
    ("NODE_ENV", "production"),
    ("DATABASE_URL", "postgresql://u:p@db:5432/cinnamon"),
    ("JWT_SECRET", "secreto-de-prueba"),
    ("RESEND_API_KEY", "re_123"),
    ("RESEND_FROM", "Tienda <no-reply@tienda.test>"),
    ("STORE_URL", "https://tienda.test"),
    ("ADMINISTRATIVE_PANEL_URL", "https://admin.tienda.test"),
    ("RUSTFS_ENDPOINT", "rustfs.tienda.test"),
    ("RUSTFS_PORT", "9000"),
    ("RUSTFS_USE_SSL", "true"),
    ("RUSTFS_ACCESS_KEY", "ak"),
    ("RUSTFS_SECRET_KEY", "sk"),
    ("RUSTFS_BUCKET", "images"),
];

const PROD_REQUIRED: &[&str] = &[
    "RESEND_API_KEY",
    "RESEND_FROM",
    "STORE_URL",
    "ADMINISTRATIVE_PANEL_URL",
    "RUSTFS_ENDPOINT",
    "RUSTFS_PORT",
    "RUSTFS_ACCESS_KEY",
    "RUSTFS_SECRET_KEY",
];

fn set_env(vars: &[(&str, &str)]) {
    for name in ALL_VARS {
        unsafe { std::env::remove_var(name) };
    }
    for (name, value) in vars {
        unsafe { std::env::set_var(name, value) };
    }
}

fn without(vars: &[(&'static str, &'static str)], name: &str) -> Vec<(&'static str, &'static str)> {
    vars.iter().filter(|(k, _)| *k != name).cloned().collect()
}

fn with(
    vars: &[(&'static str, &'static str)],
    extra: &[(&'static str, &'static str)],
) -> Vec<(&'static str, &'static str)> {
    let mut merged: Vec<_> = vars
        .iter()
        .filter(|(k, _)| !extra.iter().any(|(e, _)| e == k))
        .cloned()
        .collect();
    merged.extend_from_slice(extra);
    merged
}

fn load(vars: &[(&str, &str)]) -> Result<Config, String> {
    let map: HashMap<String, String> = vars
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    Config::from_map(&map).map_err(|e| e.to_string())
}

#[rstest]
#[case("7d", Some(Duration::from_secs(7 * 86_400)))]
#[case("12h", Some(Duration::from_secs(12 * 3_600)))]
#[case("90m", Some(Duration::from_secs(90 * 60)))]
#[case("45s", Some(Duration::from_secs(45)))]
#[case("500ms", Some(Duration::from_millis(500)))]
#[case("2w", Some(Duration::from_secs(14 * 86_400)))]
#[case("1y", Some(Duration::from_secs(31_557_600)))]
#[case("3600", Some(Duration::from_secs(3_600)))]
#[case("", None)]
#[case("abc", None)]
#[case("7x", None)]
fn parse_duration_follows_the_ms_format(#[case] input: &str, #[case] expected: Option<Duration>) {
    assert_eq!(parse_duration(input), expected, "entrada {input:?}");
}

#[test]
fn dev_with_only_required_vars_loads_with_defaults() {
    let config = load(DEV_MIN).expect("config");
    assert!(!config.is_production);
    assert_eq!(config.port, 3001);
    assert_eq!(config.jwt_expires_in, "7d");
    assert_eq!(config.rustfs_bucket, "images");
    assert_eq!(config.trust_proxy, 0);
    assert_eq!(Path::new(&config.uploads_dir), Path::new("uploads"));
    assert!(config.allowed_origins.is_empty());
}

#[test]
fn required_values_are_read_as_given() {
    let config = load(DEV_MIN).expect("config");
    assert_eq!(config.database_url, "postgres://u:p@localhost:5432/db");
    assert_eq!(config.jwt_secret, "secreto-de-prueba");
}

#[test]
fn overrides_replace_defaults() {
    let vars = with(
        DEV_MIN,
        &[
            ("PORT", "8080"),
            ("JWT_EXPIRES_IN", "12h"),
            ("RUSTFS_BUCKET", "archivos"),
            ("TRUST_PROXY", "2"),
            ("UPLOADS_DIR", "/data/uploads"),
        ],
    );
    let config = load(&vars).expect("config");
    assert_eq!(config.port, 8080);
    assert_eq!(config.jwt_expires_in, "12h");
    assert_eq!(config.rustfs_bucket, "archivos");
    assert_eq!(config.trust_proxy, 2);
    assert_eq!(Path::new(&config.uploads_dir), Path::new("/data/uploads"));
}

#[test]
fn allowed_origins_are_split_by_comma_and_trimmed() {
    let vars = with(
        DEV_MIN,
        &[(
            "ALLOWED_ORIGINS",
            " https://a.test , https://b.test,https://c.test ",
        )],
    );
    let config = load(&vars).expect("config");
    assert_eq!(
        config.allowed_origins,
        vec!["https://a.test", "https://b.test", "https://c.test"]
    );
}

#[rstest]
#[case("production", true)]
#[case("development", false)]
#[case("test", false)]
fn node_env_production_switches_production_mode(#[case] node_env: &str, #[case] expected: bool) {
    let vars: Vec<(&str, &str)> = PROD_FULL
        .iter()
        .cloned()
        .map(|(k, v)| {
            if k == "NODE_ENV" {
                (k, node_env)
            } else {
                (k, v)
            }
        })
        .collect();
    let config = load(&vars).expect("config");
    assert_eq!(config.is_production, expected);
}

#[rstest]
#[case("DATABASE_URL")]
#[case("JWT_SECRET")]
fn missing_required_var_fails_naming_it_in_dev(#[case] missing: &str) {
    let error = load(&without(DEV_MIN, missing)).expect_err("debe fallar");
    assert!(
        error.contains(missing),
        "el error no nombra {missing}: {error}"
    );
}

#[rstest]
#[case("DATABASE_URL")]
#[case("JWT_SECRET")]
fn missing_required_var_fails_naming_it_in_production(#[case] missing: &str) {
    let error = load(&without(PROD_FULL, missing)).expect_err("debe fallar");
    assert!(
        error.contains(missing),
        "el error no nombra {missing}: {error}"
    );
}

#[rstest]
#[case("JWT_SECRET")]
#[case("DATABASE_URL")]
fn empty_required_var_counts_as_missing(#[case] name: &'static str) {
    let vars = with(DEV_MIN, &[(name, "")]);
    let error = load(&vars).expect_err("debe fallar");
    assert!(error.contains(name), "{error}");
}

#[rstest]
#[case("mysql://u:p@h/db")]
#[case("localhost:5432/db")]
#[case("http://h/db")]
fn database_url_must_be_postgres(#[case] url: &'static str) {
    let vars = with(DEV_MIN, &[("DATABASE_URL", url)]);
    let error = load(&vars).expect_err("debe fallar");
    assert!(error.contains("DATABASE_URL"), "{error}");
}

#[rstest]
#[case("postgres://u:p@h:5432/db")]
#[case("postgresql://u:p@h:5432/db")]
fn database_url_accepts_both_postgres_schemes(#[case] url: &'static str) {
    let vars = with(DEV_MIN, &[("DATABASE_URL", url)]);
    let config = load(&vars).expect("config");
    assert_eq!(config.database_url, url);
}

#[test]
fn production_with_every_required_var_loads() {
    let config = load(PROD_FULL).expect("config");
    assert!(config.is_production);
    assert_eq!(config.rustfs_bucket, "images");
    assert_eq!(config.port, 3001);
}

#[rstest]
#[case("RESEND_API_KEY")]
#[case("RESEND_FROM")]
#[case("STORE_URL")]
#[case("ADMINISTRATIVE_PANEL_URL")]
#[case("RUSTFS_ENDPOINT")]
#[case("RUSTFS_PORT")]
#[case("RUSTFS_ACCESS_KEY")]
#[case("RUSTFS_SECRET_KEY")]
fn production_requires_each_business_var(#[case] missing: &str) {
    assert!(PROD_REQUIRED.contains(&missing));
    let error = load(&without(PROD_FULL, missing)).expect_err("debe fallar");
    assert!(
        error.contains(missing),
        "el error no nombra {missing}: {error}"
    );
}

#[rstest]
#[case("RESEND_API_KEY")]
#[case("RESEND_FROM")]
#[case("STORE_URL")]
#[case("ADMINISTRATIVE_PANEL_URL")]
#[case("RUSTFS_ENDPOINT")]
#[case("RUSTFS_PORT")]
#[case("RUSTFS_ACCESS_KEY")]
#[case("RUSTFS_SECRET_KEY")]
fn outside_production_business_vars_are_optional(#[case] name: &str) {
    let vars = without(&without(PROD_FULL, "NODE_ENV"), name);
    let config = load(&vars).expect("config");
    assert!(!config.is_production);
}

#[test]
fn for_tests_is_a_valid_development_config() {
    let config = Config::for_tests();
    assert!(!config.is_production);
    assert!(config.database_url.starts_with("postgres"));
    assert!(!config.jwt_secret.is_empty());
}

#[test]
fn from_env_reads_the_process_environment() {
    let vars = with(DEV_MIN, &[("PORT", "4100"), ("TRUST_PROXY", "1")]);
    set_env(&vars);
    let config = Config::from_env().expect("config");
    assert_eq!(config.port, 4100);
    assert_eq!(config.trust_proxy, 1);
    assert_eq!(config.jwt_secret, "secreto-de-prueba");
}

#[test]
fn from_env_without_required_vars_names_them() {
    set_env(&[]);
    let error = Config::from_env().expect_err("debe fallar").to_string();
    assert!(
        error.contains("DATABASE_URL") && error.contains("JWT_SECRET"),
        "{error}"
    );
}

#[rstest]
#[case("PORT", "abc")]
#[case("PORT", "70000")]
#[case("TRUST_PROXY", "-1")]
#[case("TRUST_PROXY", "uno")]
#[case("BCRYPT_SALT_ROUNDS", "x")]
fn numeric_vars_must_be_numbers(#[case] name: &'static str, #[case] value: &'static str) {
    let vars = with(DEV_MIN, &[(name, value)]);
    let error = load(&vars).expect_err("debe fallar");
    assert!(error.contains(name), "{error}");
}

#[test]
fn invalid_app_tz_falls_back_to_default_with_a_warning() {
    let vars = with(DEV_MIN, &[("APP_TZ", "Mars/Olympus")]);
    let config = load(&vars).expect("config");
    assert_eq!(config.app_tz, "America/Argentina/Buenos_Aires");
    assert!(config.warnings.iter().any(|w| w.contains("APP_TZ")));
}

#[test]
fn valid_app_tz_is_kept_and_default_applies_when_absent() {
    let kept = load(&with(DEV_MIN, &[("APP_TZ", "Europe/Madrid")])).expect("config");
    assert_eq!(kept.app_tz, "Europe/Madrid");
    assert!(kept.warnings.is_empty());
    let default = load(DEV_MIN).expect("config");
    assert_eq!(default.app_tz, "America/Argentina/Buenos_Aires");
    assert_eq!(default.bcrypt_salt_rounds, 10);
}

#[rstest]
#[case("true", true)]
#[case("false", false)]
#[case("1", false)]
fn rustfs_use_ssl_is_true_only_for_the_word_true(
    #[case] raw: &'static str,
    #[case] expected: bool,
) {
    let vars = with(PROD_FULL, &[("RUSTFS_USE_SSL", raw)]);
    assert_eq!(load(&vars).expect("config").rustfs_use_ssl, expected);
}

#[test]
fn production_rustfs_values_are_read() {
    let config = load(PROD_FULL).expect("config");
    assert_eq!(config.rustfs_endpoint, "rustfs.tienda.test");
    assert_eq!(config.rustfs_port, 9000);
    assert_eq!(config.rustfs_access_key, "ak");
    assert_eq!(config.rustfs_secret_key, "sk");
    assert_eq!(
        config.resend_from.as_deref(),
        Some("Tienda <no-reply@tienda.test>")
    );
}

#[rstest]
#[case("1.5h", Some(Duration::from_secs(5_400)))]
#[case("2 days", Some(Duration::from_secs(172_800)))]
#[case("1.5.2h", None)]
#[case(".", None)]
#[case("-1d", None)]
fn parse_duration_accepts_ms_variants(#[case] input: &str, #[case] expected: Option<Duration>) {
    assert_eq!(parse_duration(input), expected, "entrada {input:?}");
}

#[rstest]
#[case("http://localhost:9000", "http://localhost:9000")]
#[case("http://localhost:9000/", "http://localhost:9000")]
#[case("https://s3.tienda.test//", "https://s3.tienda.test")]
fn rustfs_public_url_drops_trailing_slashes(#[case] raw: &'static str, #[case] expected: &str) {
    let vars = with(DEV_MIN, &[("RUSTFS_PUBLIC_URL", raw)]);
    let config = load(&vars).expect("config");
    assert_eq!(config.rustfs_public_url.as_deref(), Some(expected));
}

#[test]
fn rustfs_public_url_is_optional() {
    let config = load(DEV_MIN).expect("config");
    assert_eq!(config.rustfs_public_url, None);
}

#[test]
fn local_admin_vars_are_optional_and_blank_counts_as_absent() {
    let blank = with(
        DEV_MIN,
        &[
            ("LOCAL_ADMIN_EMAIL", " "),
            ("LOCAL_ADMIN_PASSWORD", ""),
            ("LOCAL_ADMIN_NAME", ""),
        ],
    );
    for vars in [DEV_MIN.to_vec(), blank] {
        let config = load(&vars).expect("config");
        assert_eq!(config.local_admin_email, None);
        assert_eq!(config.local_admin_password, None);
        assert_eq!(config.local_admin_name, None);
    }
}

#[test]
fn local_admin_vars_are_read_keeping_the_password_verbatim() {
    let vars = with(
        DEV_MIN,
        &[
            ("LOCAL_ADMIN_EMAIL", " local@tienda.com "),
            ("LOCAL_ADMIN_PASSWORD", " Secreta987 "),
            ("LOCAL_ADMIN_NAME", " Ana Local "),
        ],
    );
    let config = load(&vars).expect("config");
    assert_eq!(
        config.local_admin_email.as_deref(),
        Some("local@tienda.com")
    );
    assert_eq!(config.local_admin_password.as_deref(), Some(" Secreta987 "));
    assert_eq!(config.local_admin_name.as_deref(), Some("Ana Local"));
}
