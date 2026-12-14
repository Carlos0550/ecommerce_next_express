use axum::Router;
use axum::extract::State;
use axum::routing::{get, post};
use serde_json::{Value, json};

use crate::auth::extract::{AdminUser, AuthUser, CustomerUser};
use crate::auth::input::{Body, is_email_valid};
use crate::auth::reset::{self, Realm};
use crate::auth::service::{self, LoginKind};
use crate::error::AppError;
use crate::http::Json;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/auth/validate", get(validate))
        .route("/api/validate-token", get(validate_token))
        .route("/api/admin/login", post(admin_login))
        .route("/api/admin/register", post(admin_register))
        .route("/api/admin/password/reset", post(admin_reset))
        .route(
            "/api/admin/password/reset/confirm",
            post(admin_reset_confirm),
        )
        .route("/api/admin/password/change", post(password_change_admin))
        .route("/api/admin/validate-token", get(admin_validate_token))
        .route("/api/shop/login", post(shop_login))
        .route("/api/shop/register", post(shop_register))
        .route("/api/shop/password/reset", post(shop_reset))
        .route("/api/shop/password/reset/confirm", post(shop_reset_confirm))
        .route("/api/shop/password/change", post(password_change_shop))
        .route("/api/shop/validate-token", get(shop_validate_token))
        .route("/api/login", post(legacy_login))
        .route("/api/register", post(legacy_register))
}

type Reply = Result<Json<Value>, AppError>;

fn role_claim(user: &AuthUser) -> Value {
    if user.claims.role.is_empty() {
        json!(if user.claims.subject_type == "admin" {
            1
        } else {
            2
        })
    } else {
        json!(user.claims.role)
    }
}

fn subject_type_claim(user: &AuthUser, fallback: &str) -> String {
    if user.claims.subject_type.is_empty() {
        fallback.to_string()
    } else {
        user.claims.subject_type.clone()
    }
}

async fn validate(user: AuthUser) -> Json<Value> {
    Json(json!({
        "ok": true,
        "id": user.claims.sub,
        "email": user.claims.email,
        "name": user.claims.name,
        "is_active": true,
        "role": role_claim(&user),
        "profileImage": null,
        "subjectType": subject_type_claim(&user, "user"),
    }))
}

async fn validate_token(State(state): State<AppState>, user: AuthUser) -> Reply {
    let active: Option<(bool,)> = sqlx::query_as(r#"SELECT is_active FROM "User" WHERE id = $1"#)
        .bind(user.id)
        .fetch_optional(&state.db)
        .await?;
    Ok(Json(json!({
        "ok": true,
        "id": user.claims.sub,
        "email": user.claims.email,
        "name": user.claims.name,
        "is_active": active.is_some_and(|(flag,)| flag),
        "role": user.claims.role,
        "profileImage": null,
        "subjectType": user.claims.subject_type,
    })))
}

async fn admin_validate_token(AdminUser(user): AdminUser) -> Json<Value> {
    let role = if user.claims.role.is_empty() {
        json!(1)
    } else {
        json!(user.claims.role)
    };
    Json(json!({
        "ok": true,
        "id": user.claims.sub,
        "email": user.claims.email,
        "name": user.claims.name,
        "is_active": true,
        "role": role,
        "profileImage": null,
        "is_clerk": false,
        "subjectType": subject_type_claim(&user, "admin"),
    }))
}

async fn shop_validate_token(CustomerUser(user): CustomerUser) -> Json<Value> {
    let role = if user.claims.role.is_empty() {
        json!(2)
    } else {
        json!(user.claims.role)
    };
    Json(json!({
        "ok": true,
        "id": user.claims.sub,
        "email": user.claims.email,
        "name": user.claims.name,
        "is_active": true,
        "role": role,
        "profileImage": null,
        "subjectType": subject_type_claim(&user, "user"),
    }))
}

async fn admin_login(State(state): State<AppState>, Json(body): Json<Value>) -> Reply {
    let body = Body::new(body);
    Ok(Json(
        service::login(&state, LoginKind::Admin, body.credentials()).await?,
    ))
}

async fn shop_login(State(state): State<AppState>, Json(body): Json<Value>) -> Reply {
    let body = Body::new(body);
    Ok(Json(
        service::login(&state, LoginKind::Shop, body.credentials()).await?,
    ))
}

async fn legacy_login(State(state): State<AppState>, Json(body): Json<Value>) -> Reply {
    let body = Body::new(body);
    if let Some(email) = body.text("email")
        && !email.is_empty()
        && !is_email_valid(email)
    {
        return Err(AppError::invalid_email());
    }
    Ok(Json(
        service::login(&state, LoginKind::Admin, body.credentials()).await?,
    ))
}

async fn shop_register(State(state): State<AppState>, Json(body): Json<Value>) -> Reply {
    Ok(Json(
        service::register_shop(&state, &Body::new(body)).await?,
    ))
}

async fn legacy_register(State(state): State<AppState>, Json(body): Json<Value>) -> Reply {
    let body = Body::new(body);
    match body.text("email") {
        Some(email) if is_email_valid(email) && !email.is_empty() => {}
        _ => return Err(AppError::invalid_email()),
    }
    Ok(Json(service::register_shop(&state, &body).await?))
}

async fn admin_register(
    State(state): State<AppState>,
    _admin: AdminUser,
    Json(body): Json<Value>,
) -> Reply {
    Ok(Json(
        service::register_admin(&state, &Body::new(body)).await?,
    ))
}

async fn request_reset(state: &AppState, realm: Realm, body: Value) -> Reply {
    let body = Body::new(body);
    body.require(&["email"])?;
    if let Some(email) = body.text("email") {
        reset::request(state, realm, email).await?;
    }
    Ok(Json(json!({ "ok": true })))
}

async fn confirm_reset(state: &AppState, realm: Realm, body: Value) -> Reply {
    let body = Body::new(body);
    body.require(&["token", "new_password"])?;
    let new_password = body.password("new_password")?;
    let token = body
        .text("token")
        .ok_or_else(AppError::invalid_reset_token)?;
    reset::confirm(state, realm, token, new_password).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn admin_reset(State(state): State<AppState>, Json(body): Json<Value>) -> Reply {
    request_reset(&state, Realm::Admin, body).await
}

async fn shop_reset(State(state): State<AppState>, Json(body): Json<Value>) -> Reply {
    request_reset(&state, Realm::Shop, body).await
}

async fn admin_reset_confirm(State(state): State<AppState>, Json(body): Json<Value>) -> Reply {
    confirm_reset(&state, Realm::Admin, body).await
}

async fn shop_reset_confirm(State(state): State<AppState>, Json(body): Json<Value>) -> Reply {
    confirm_reset(&state, Realm::Shop, body).await
}

async fn password_change_admin(
    State(state): State<AppState>,
    AdminUser(user): AdminUser,
    Json(body): Json<Value>,
) -> Reply {
    Ok(Json(
        service::change_password(&state, user.id, &Body::new(body)).await?,
    ))
}

async fn password_change_shop(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<Value>,
) -> Reply {
    Ok(Json(
        service::change_password(&state, user.id, &Body::new(body)).await?,
    ))
}
