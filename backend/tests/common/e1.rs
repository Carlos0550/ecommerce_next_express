use std::sync::Arc;

use axum::Router;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use cinnamon_api::{config::Config, mail::Email, state::AppState};
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{AssertSqlSafe, PgPool};

use super::{
    MemMailer, MemStorage, Reply, Rq, assert_error, assert_request_id_matches, call, dev_config,
};

pub const ADMIN_PW: &str = "Admin123";
pub const CUSTOMER_PW: &str = "Cliente123";
pub const IAT: i64 = 1_700_000_000;
pub const EXP: i64 = 4_102_444_800;
pub const WEAK_MESSAGE: &str =
    "La contraseña debe tener al menos 6 caracteres, una minúscula, una mayúscula y un número";
pub const INVALID_RESET_MESSAGE: &str = "El link de recuperación no es válido o venció";
pub const AUTH_LIMIT_MESSAGE: &str = "Demasiados intentos. Esperá 15 minutos.";
pub const REGISTER_LIMIT_MESSAGE: &str = "Demasiados registros. Esperá 1 hora.";
pub const SIMULATED_UPDATED_AT: &str = "2020-01-01 00:00:00+00";

pub struct Harness {
    pub app: Router,
    pub pool: PgPool,
    pub mailer: Arc<MemMailer>,
    pub storage: Arc<MemStorage>,
}

impl Harness {
    pub fn new(pool: PgPool) -> Self {
        Self::build(dev_config(), pool, MemStorage::new(), MemMailer::new())
    }

    pub fn with_config(config: Config, pool: PgPool) -> Self {
        Self::build(config, pool, MemStorage::new(), MemMailer::new())
    }

    pub fn with_mailer(pool: PgPool, mailer: MemMailer) -> Self {
        Self::build(dev_config(), pool, MemStorage::new(), mailer)
    }

    pub fn with_storage(config: Config, pool: PgPool, storage: MemStorage) -> Self {
        Self::build(config, pool, storage, MemMailer::new())
    }

    fn build(config: Config, pool: PgPool, storage: MemStorage, mailer: MemMailer) -> Self {
        let storage = Arc::new(storage);
        let mailer = Arc::new(mailer);
        let state = AppState::new(pool.clone(), config, storage.clone(), mailer.clone());
        Self {
            app: cinnamon_api::app::build_app(state),
            pool,
            mailer,
            storage,
        }
    }

    pub async fn send(&self, rq: Rq) -> Reply {
        call(&self.app, rq).await
    }

    pub async fn post(&self, path: &str, body: &Value) -> Reply {
        self.send(json_rq("POST", path, body)).await
    }

    pub async fn authed(&self, method: &str, path: &str, token: &str) -> Reply {
        self.send(authed(method, path, token)).await
    }

    pub async fn authed_json(&self, method: &str, path: &str, token: &str, body: &Value) -> Reply {
        self.send(authed_json(method, path, token, body)).await
    }
}

pub fn app_with_dead_db() -> Router {
    super::app_with_pool(dev_config(), super::dead_pool())
}

pub fn json_rq(method: &str, path: &str, body: &Value) -> Rq {
    Rq::new(method, path).json_body(body.to_string())
}

pub fn authed(method: &str, path: &str, token: &str) -> Rq {
    Rq::new(method, path).header("authorization", &format!("Bearer {token}"))
}

pub fn authed_json(method: &str, path: &str, token: &str, body: &Value) -> Rq {
    authed(method, path, token).json_body(body.to_string())
}

pub fn secret() -> String {
    dev_config().jwt_secret
}

pub fn sign_with(claims: &Value, secret: &str) -> String {
    encode(
        &Header::new(Algorithm::HS256),
        claims,
        &EncodingKey::from_secret(secret.as_bytes()).unwrap(),
    )
    .unwrap()
}

pub fn sign_value(claims: &Value) -> String {
    sign_with(claims, &secret())
}

pub fn node_claims(id: i32, email: &str, name: &str, role: &str) -> Value {
    json!({
        "sub": id.to_string(),
        "email": email,
        "name": name,
        "role": role,
        "subjectType": if role == "ADMIN" { "admin" } else { "user" },
        "iat": IAT,
        "exp": EXP,
    })
}

pub fn node_token(id: i32, email: &str, name: &str, role: &str) -> String {
    sign_value(&node_claims(id, email, name, role))
}

pub fn decode_token(token: &str) -> Value {
    let key = DecodingKey::from_secret(secret().as_bytes()).unwrap();
    decode::<Value>(token, &key, &Validation::new(Algorithm::HS256))
        .unwrap_or_else(|e| panic!("token no verifica con HS256 y JWT_SECRET: {e}; token: {token}"))
        .claims
}

pub fn unsigned_token(claims: &Value) -> String {
    let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"none","typ":"JWT"}"#);
    let payload = URL_SAFE_NO_PAD.encode(claims.to_string().as_bytes());
    format!("{header}.{payload}.")
}

pub fn token_ttl_seconds(token: &str) -> i64 {
    let claims = decode_token(token);
    claims["exp"].as_i64().unwrap() - claims["iat"].as_i64().unwrap()
}

pub struct Seed {
    pub id: i32,
    pub email: String,
    pub name: String,
    pub role: String,
    pub token: String,
}

pub async fn seed(pool: &PgPool, email: &str, role: &str, password: &str, active: bool) -> Seed {
    let name = email.split('@').next().unwrap().to_string();
    let hash = bcrypt::hash(password, 4).unwrap();
    let id: i32 = sqlx::query_scalar(AssertSqlSafe(format!(
        r#"INSERT INTO "User" (email, name, password, role, is_active, created_at, updated_at)
           VALUES ($1, $2, $3, $4::"UserRole", $5, timestamptz '{SIMULATED_UPDATED_AT}', timestamptz '{SIMULATED_UPDATED_AT}')
           RETURNING id"#
    )))
    .bind(email)
    .bind(&name)
    .bind(hash)
    .bind(role)
    .bind(active)
    .fetch_one(pool)
    .await
    .unwrap();
    let token = node_token(id, email, &name, role);
    Seed {
        id,
        email: email.to_string(),
        name,
        role: role.to_string(),
        token,
    }
}

pub async fn seed_admin(pool: &PgPool, email: &str) -> Seed {
    seed(pool, email, "ADMIN", ADMIN_PW, true).await
}

pub async fn seed_customer(pool: &PgPool, email: &str) -> Seed {
    seed(pool, email, "CUSTOMER", CUSTOMER_PW, true).await
}

pub async fn seed_business(pool: &PgPool, name: &str, palette: &str) {
    sqlx::query(
        r#"INSERT INTO "BusinessData" (id, name, email, phone, address, city, state, active_palette)
           VALUES ('biz1', $1, 'tienda@negocio.test', '1155550000', 'Calle Falsa 123', 'Rosario', 'Santa Fe', $2)"#,
    )
    .bind(name)
    .bind(palette)
    .execute(pool)
    .await
    .unwrap();
}

pub async fn db_hash(pool: &PgPool, id: i32) -> String {
    sqlx::query_scalar(r#"SELECT password FROM "User" WHERE id = $1"#)
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

pub async fn db_active(pool: &PgPool, id: i32) -> bool {
    sqlx::query_scalar(r#"SELECT is_active FROM "User" WHERE id = $1"#)
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

pub async fn set_active(pool: &PgPool, id: i32, active: bool) {
    sqlx::query(r#"UPDATE "User" SET is_active = $1 WHERE id = $2"#)
        .bind(active)
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
}

pub async fn user_count(pool: &PgPool) -> i64 {
    sqlx::query_scalar(r#"SELECT count(*) FROM "User""#)
        .fetch_one(pool)
        .await
        .unwrap()
}

pub async fn id_of(pool: &PgPool, email: &str) -> Option<i32> {
    sqlx::query_scalar(r#"SELECT id FROM "User" WHERE email = $1"#)
        .bind(email)
        .fetch_optional(pool)
        .await
        .unwrap()
}

pub async fn text_col(pool: &PgPool, id: i32, column: &str) -> Option<String> {
    sqlx::query_scalar(AssertSqlSafe(format!(
        r#"SELECT "{column}"::text FROM "User" WHERE id = $1"#
    )))
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

pub async fn touched_since_seed(pool: &PgPool, id: i32) -> bool {
    sqlx::query_scalar(AssertSqlSafe(format!(
        r#"SELECT updated_at > timestamptz '{SIMULATED_UPDATED_AT}' FROM "User" WHERE id = $1"#
    )))
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

pub fn password_matches(plain: &str, hash: &str) -> bool {
    bcrypt::verify(plain, hash).unwrap_or(false)
}

pub fn sha256_hex(input: &str) -> String {
    Sha256::digest(input.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn is_strong(password: &str) -> bool {
    password.chars().count() >= 6
        && password.chars().any(|c| c.is_ascii_lowercase())
        && password.chars().any(|c| c.is_ascii_uppercase())
        && password.chars().any(|c| c.is_ascii_digit())
}

pub fn is_generated_shape(password: &str) -> bool {
    password.len() == 16
        && password
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub fn is_iso_ms(value: &Value) -> bool {
    let Some(text) = value.as_str() else {
        return false;
    };
    let b = text.as_bytes();
    b.len() == 24
        && b[4] == b'-'
        && b[7] == b'-'
        && b[10] == b'T'
        && b[13] == b':'
        && b[16] == b':'
        && b[19] == b'.'
        && b[23] == b'Z'
        && [0, 1, 2, 3, 5, 6, 8, 9, 11, 12, 14, 15, 17, 18, 20, 21, 22]
            .iter()
            .all(|&i| b[i].is_ascii_digit())
}

pub fn only_mail(harness: &Harness) -> Email {
    let mut sent = harness.mailer.sent();
    assert_eq!(sent.len(), 1, "mails enviados: {sent:?}");
    sent.remove(0)
}

pub fn mail_text(email: &Email) -> String {
    email.text.clone().expect("el mail no tiene texto")
}

pub fn mail_html(email: &Email) -> String {
    email.html.clone().expect("el mail no tiene html")
}

pub fn password_from_text(text: &str) -> String {
    text.split("tu contraseña es: ")
        .nth(1)
        .unwrap_or_else(|| panic!("el texto no trae la contraseña: {text}"))
        .to_string()
}

pub fn reset_link(email: &Email) -> String {
    let text = mail_text(email);
    text.split("entrá a ")
        .nth(1)
        .and_then(|rest| rest.split(". El link vence").next())
        .unwrap_or_else(|| panic!("el texto no trae el link: {text}"))
        .to_string()
}

pub fn reset_token(email: &Email) -> String {
    let link = reset_link(email);
    link.split("/recuperar?token=")
        .nth(1)
        .and_then(|rest| rest.split('&').next())
        .unwrap_or_else(|| panic!("el link no trae el token: {link}"))
        .to_string()
}

pub fn assert_auth_error(reply: &Reply, status: u16, code: &str) {
    assert_eq!(
        reply.status.as_u16(),
        status,
        "status; body: {}",
        reply.text()
    );
    assert_eq!(reply.text(), format!(r#"{{"ok":false,"error":"{code}"}}"#));
}

pub fn assert_app_error(reply: &Reply, status: u16, code: &str, message: &str) {
    assert_error(reply, status, code, message);
    assert_request_id_matches(reply);
}

pub fn assert_missing_fields(reply: &Reply, fields: &[&str]) {
    assert_app_error(
        reply,
        400,
        "missing_fields",
        &format!("Campos requeridos: {}", fields.join(", ")),
    );
    assert_eq!(reply.json()["details"], json!({ "fields": fields }));
}

pub fn assert_weak_password(reply: &Reply) {
    assert_app_error(reply, 400, "weak_password", WEAK_MESSAGE);
}

pub fn assert_invalid_credentials(reply: &Reply) {
    assert_app_error(reply, 401, "invalid_credentials", "Credenciales inválidas");
    assert!(reply.json().get("token").is_none());
}

pub fn assert_invalid_reset_token(reply: &Reply) {
    assert_app_error(reply, 400, "invalid_reset_token", INVALID_RESET_MESSAGE);
}

pub fn assert_limited(reply: &Reply, message: &str) {
    assert_eq!(reply.status.as_u16(), 429, "body: {}", reply.text());
    assert_eq!(
        reply.json(),
        json!({"ok": false, "error": "too_many_requests", "message": message})
    );
}

pub fn assert_ok(reply: &Reply) {
    assert_eq!(reply.status.as_u16(), 200, "body: {}", reply.text());
    assert_eq!(reply.json(), json!({"ok": true}));
}

pub struct Part<'a> {
    pub name: &'a str,
    pub filename: Option<&'a str>,
    pub content_type: Option<&'a str>,
    pub data: Vec<u8>,
}

pub fn multipart_body(parts: &[Part]) -> (String, Vec<u8>) {
    let boundary = "----cinnamon-e1-boundary";
    let mut body: Vec<u8> = Vec::new();
    for part in parts {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        let mut disposition = format!("Content-Disposition: form-data; name=\"{}\"", part.name);
        if let Some(filename) = part.filename {
            disposition.push_str(&format!("; filename=\"{filename}\""));
        }
        body.extend_from_slice(disposition.as_bytes());
        body.extend_from_slice(b"\r\n");
        if let Some(content_type) = part.content_type {
            body.extend_from_slice(format!("Content-Type: {content_type}\r\n").as_bytes());
        }
        body.extend_from_slice(b"\r\n");
        body.extend_from_slice(&part.data);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

pub fn avatar_rq(
    token: &str,
    field: &str,
    filename: &str,
    content_type: &str,
    data: Vec<u8>,
) -> Rq {
    let (header, body) = multipart_body(&[Part {
        name: field,
        filename: Some(filename),
        content_type: Some(content_type),
        data,
    }]);
    authed("POST", "/api/profile/avatar", token)
        .header("content-type", &header)
        .body(body)
}

pub fn png() -> Vec<u8> {
    let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    bytes.extend_from_slice(&[
        0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15,
        0xC4, 0x89,
    ]);
    bytes.extend_from_slice(&[
        0, 0, 0, 13, b'I', b'D', b'A', b'T', 0x78, 0x9C, 0x62, 0, 1, 0, 0, 5, 0, 1, 0x0D, 0x0A,
        0x2D, 0xB4,
    ]);
    bytes.extend_from_slice(&[0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82]);
    bytes
}

pub fn jpeg() -> Vec<u8> {
    vec![
        0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0x01, 0x00, 0x00,
        0x01, 0x00, 0x01, 0x00, 0x00, 0xFF, 0xD9,
    ]
}

pub fn gif() -> Vec<u8> {
    let mut bytes = b"GIF89a".to_vec();
    bytes.extend_from_slice(&[
        0x01, 0x00, 0x01, 0x00, 0x80, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0x00, 0x21, 0xF9,
        0x04, 0x01, 0x00, 0x00, 0x00, 0x00, 0x2C, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00,
        0x00, 0x02, 0x02, 0x44, 0x01, 0x00, 0x3B,
    ]);
    bytes
}

pub fn webp() -> Vec<u8> {
    let mut bytes = b"RIFF".to_vec();
    bytes.extend_from_slice(&[0x1A, 0x00, 0x00, 0x00]);
    bytes.extend_from_slice(b"WEBPVP8 ");
    bytes.extend_from_slice(&[0x0E, 0x00, 0x00, 0x00]);
    bytes.extend_from_slice(&[
        0x30, 0x01, 0x00, 0x9D, 0x01, 0x2A, 0x01, 0x00, 0x01, 0x00, 0x0E, 0xC0, 0xFE, 0x25,
    ]);
    bytes
}

pub fn padded(mut bytes: Vec<u8>, total: usize) -> Vec<u8> {
    bytes.resize(total, 0);
    bytes
}
