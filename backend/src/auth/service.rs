use serde::Serialize;
use serde_json::{Value, json};
use sqlx::{AssertSqlSafe, FromRow};

use super::input::{Body, capitalize, normalize_name};
use super::{email, jwt, password};
use crate::error::AppError;
use crate::state::AppState;

const USER_COLUMNS: &str = r#"id, email, is_active,
    to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"') AS created_at,
    to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"') AS updated_at,
    name, role::text AS role, profile_image, phone, shipping_city, shipping_postal_code,
    shipping_province, shipping_street"#;

#[derive(Debug, Serialize, FromRow)]
pub struct UserRecord {
    pub id: i32,
    pub email: String,
    pub is_active: bool,
    pub created_at: String,
    pub updated_at: String,
    pub name: String,
    pub role: String,
    pub profile_image: Option<String>,
    pub phone: Option<String>,
    pub shipping_city: Option<String>,
    pub shipping_postal_code: Option<String>,
    pub shipping_province: Option<String>,
    pub shipping_street: Option<String>,
}

#[derive(FromRow)]
struct LoginRow {
    id: i32,
    email: String,
    password: String,
    name: String,
    role: String,
    profile_image: Option<String>,
    is_active: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginKind {
    Admin,
    Shop,
}

pub async fn login(
    state: &AppState,
    kind: LoginKind,
    credentials: Option<(&str, &str)>,
) -> Result<Value, AppError> {
    let (email, plain) = credentials.ok_or_else(AppError::invalid_credentials)?;
    let role = match kind {
        LoginKind::Admin => "ADMIN",
        LoginKind::Shop => "CUSTOMER",
    };
    let user: LoginRow = sqlx::query_as(
        r#"SELECT id, email, password, name, role::text AS role, profile_image, is_active
           FROM "User" WHERE email = $1 AND role = $2::"UserRole" LIMIT 1"#,
    )
    .bind(email)
    .bind(role)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(AppError::invalid_credentials)?;
    if !user.is_active || !password::verify(plain, &user.password).await {
        return Err(AppError::invalid_credentials());
    }
    let (subject_type, token_image) = match kind {
        LoginKind::Admin => ("admin", None),
        LoginKind::Shop => ("user", Some(user.profile_image.clone())),
    };
    let token = jwt::issue(
        &state.config,
        user.id,
        &user.email,
        &user.name,
        role,
        subject_type,
        token_image,
    );
    let user_json = match kind {
        LoginKind::Admin => json!({
            "id": user.id,
            "email": user.email,
            "name": user.name,
            "role": user.role,
            "profile_image": user.profile_image,
            "is_active": user.is_active,
        }),
        LoginKind::Shop => json!({
            "id": user.id,
            "email": user.email,
            "name": user.name,
            "role": user.role,
            "is_active": user.is_active,
            "profile_image": user.profile_image,
        }),
    };
    Ok(json!({ "ok": true, "token": token, "user": user_json }))
}

async fn email_exists(state: &AppState, email: &str) -> Result<bool, AppError> {
    let found: Option<(i32,)> = sqlx::query_as(r#"SELECT id FROM "User" WHERE email = $1"#)
        .bind(email)
        .fetch_optional(&state.db)
        .await?;
    Ok(found.is_some())
}

async fn insert_user(
    state: &AppState,
    email: &str,
    password_hash: &str,
    name: &str,
    role: &str,
    phone: Option<&str>,
) -> Result<UserRecord, AppError> {
    let sql = format!(
        r#"INSERT INTO "User" (email, password, name, role, is_active, phone, updated_at)
           VALUES ($1, $2, $3, $4::"UserRole", true, $5, now())
           RETURNING {USER_COLUMNS}"#
    );
    Ok(sqlx::query_as(AssertSqlSafe(sql))
        .bind(email)
        .bind(password_hash)
        .bind(name)
        .bind(role)
        .bind(phone)
        .fetch_one(&state.db)
        .await?)
}

pub async fn register_shop(state: &AppState, body: &Body) -> Result<Value, AppError> {
    body.require(&["email", "name", "password"])?;
    let plain = body.password("password")?;
    if body.truthy("asAdmin") {
        return Err(AppError::admin_registration_disabled());
    }
    let email = body.required_text("email")?;
    let name = body.required_text("name")?;
    if email_exists(state, email).await? {
        return Err(AppError::email_taken());
    }
    let normalized = normalize_name(name);
    let hashed = password::hash(plain, state.config.bcrypt_salt_rounds).await?;
    let user = insert_user(state, email, &hashed, &normalized, "CUSTOMER", None).await?;
    email::send_welcome(
        state,
        "register_shop_email_failed",
        user.id,
        &user.email,
        &capitalize(&normalized),
        plain,
    )
    .await;
    let token = jwt::issue(
        &state.config,
        user.id,
        &user.email,
        &user.name,
        "CUSTOMER",
        "user",
        None,
    );
    Ok(json!({
        "ok": true,
        "token": token,
        "user": { "id": user.id, "email": user.email, "name": user.name },
    }))
}

pub async fn register_admin(state: &AppState, body: &Body) -> Result<Value, AppError> {
    body.require(&["email", "name"])?;
    let email = body.required_text("email")?;
    let name = body.required_text("name")?;
    if email_exists(state, email).await? {
        return Err(AppError::email_taken());
    }
    let normalized = normalize_name(name);
    let generated = password::generate();
    let hashed = password::hash(&generated, state.config.bcrypt_salt_rounds).await?;
    let user = insert_user(state, email, &hashed, &normalized, "ADMIN", None).await?;
    email::send_welcome(
        state,
        "register_admin_email_failed",
        user.id,
        &user.email,
        &capitalize(&normalized),
        &generated,
    )
    .await;
    Ok(json!({ "ok": true, "user": user }))
}

fn js_string_of(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.trim().to_string()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

fn is_admin_role_id(value: &Value) -> bool {
    match value {
        Value::Number(number) => number.as_f64() == Some(1.0),
        Value::String(text) => super::input::js_number(text) == Some(1.0),
        Value::Bool(flag) => *flag,
        _ => false,
    }
}

pub async fn new_user(state: &AppState, body: &Body) -> Result<Value, AppError> {
    body.require(&["name", "email", "role_id"])?;
    let role_id = body.value("role_id").cloned().unwrap_or(Value::Null);
    let role = if is_admin_role_id(&role_id) {
        "ADMIN"
    } else {
        "CUSTOMER"
    };
    let email = body.required_text("email")?;
    let name = body.required_text("name")?;
    if email_exists(state, email).await? {
        return Err(AppError::email_taken());
    }
    let generated = password::generate();
    let hashed = password::hash(&generated, state.config.bcrypt_salt_rounds).await?;
    let normalized = normalize_name(name);
    let phone = body
        .value("phone")
        .filter(|v| super::input::js_truthy(v))
        .and_then(js_string_of);
    let user = insert_user(state, email, &hashed, &normalized, role, phone.as_deref()).await?;
    email::send_new_user(
        state,
        user.id,
        &user.email,
        &capitalize(&normalized),
        role == "ADMIN",
        &generated,
    )
    .await;
    Ok(json!({ "ok": true, "user": user }))
}

pub async fn change_password(
    state: &AppState,
    user_id: i32,
    body: &Body,
) -> Result<Value, AppError> {
    body.require(&["old_password", "new_password"])?;
    let new_password = body.password("new_password")?;
    let current: Option<(String,)> = sqlx::query_as(r#"SELECT password FROM "User" WHERE id = $1"#)
        .bind(user_id)
        .fetch_optional(&state.db)
        .await?;
    let (stored,) = current.ok_or_else(AppError::user_not_found)?;
    let old = body.text("old_password").unwrap_or("");
    if !password::verify(old, &stored).await {
        return Err(AppError::invalid_old_password());
    }
    let hashed = password::hash(new_password, state.config.bcrypt_salt_rounds).await?;
    sqlx::query(r#"UPDATE "User" SET password = $1, updated_at = now() WHERE id = $2"#)
        .bind(hashed)
        .bind(user_id)
        .execute(&state.db)
        .await?;
    Ok(json!({ "ok": true }))
}
