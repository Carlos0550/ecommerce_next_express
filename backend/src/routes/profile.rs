use std::time::{SystemTime, UNIX_EPOCH};

use axum::Router;
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::{AssertSqlSafe, FromRow, Postgres, QueryBuilder};

use crate::auth::extract::AuthUser;
use crate::error::AppError;
use crate::http::Json;
use crate::http::upload::{MAX_BODY_BYTES, UploadError, check_magic_bytes, read_upload};
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/profile/me", get(me).put(update_me))
        .route(
            "/api/profile/avatar",
            post(avatar).layer(DefaultBodyLimit::max(MAX_BODY_BYTES)),
        )
}

#[derive(Serialize, FromRow)]
struct ProfileRecord {
    id: i32,
    email: String,
    name: String,
    profile_image: Option<String>,
    phone: Option<String>,
    shipping_street: Option<String>,
    shipping_postal_code: Option<String>,
    shipping_city: Option<String>,
    shipping_province: Option<String>,
}

const PROFILE_COLUMNS: &str = "id, email, name, profile_image, phone, shipping_street, shipping_postal_code, shipping_city, shipping_province";

async fn me(State(state): State<AppState>, user: AuthUser) -> Result<Json<Value>, AppError> {
    let sql = format!(r#"SELECT {PROFILE_COLUMNS} FROM "User" WHERE id = $1"#);
    let record: Option<ProfileRecord> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(user.id)
        .fetch_optional(&state.db)
        .await?;
    Ok(Json(json!({ "ok": true, "user": record })))
}

const PROFILE_FIELDS: [(&str, usize, Option<usize>); 6] = [
    ("name", 1, None),
    ("phone", 5, Some(20)),
    ("shipping_street", 1, None),
    ("shipping_postal_code", 3, Some(12)),
    ("shipping_city", 1, None),
    ("shipping_province", 1, None),
];

pub(crate) fn type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

pub(crate) fn issue(path: &str, message: String, code: &str) -> Value {
    json!({ "path": path, "message": message, "code": code })
}

fn validate_profile(body: &Value) -> Result<Vec<(&'static str, String)>, AppError> {
    let Some(map) = body.as_object() else {
        return Err(AppError::validation_issues(vec![issue(
            "",
            format!(
                "Invalid input: expected object, received {}",
                type_name(body)
            ),
            "invalid_type",
        )]));
    };
    let mut issues = Vec::new();
    let mut values = Vec::new();
    for (key, min, max) in PROFILE_FIELDS {
        let Some(value) = map.get(key) else {
            continue;
        };
        let Some(text) = value.as_str() else {
            issues.push(issue(
                key,
                format!(
                    "Invalid input: expected string, received {}",
                    type_name(value)
                ),
                "invalid_type",
            ));
            continue;
        };
        let length = text.encode_utf16().count();
        if length < min {
            issues.push(issue(
                key,
                format!("Too small: expected string to have >={min} characters"),
                "too_small",
            ));
        }
        if let Some(max) = max.filter(|max| length > *max) {
            issues.push(issue(
                key,
                format!("Too big: expected string to have <={max} characters"),
                "too_big",
            ));
        }
        values.push((key, text.to_string()));
    }
    if issues.is_empty() {
        Ok(values)
    } else {
        Err(AppError::validation_issues(issues))
    }
}

async fn update_me(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<Value>,
) -> Result<Json<Value>, AppError> {
    let values = validate_profile(&body)?;
    let mut builder = QueryBuilder::<Postgres>::new(r#"UPDATE "User" SET updated_at = now()"#);
    for (column, value) in &values {
        builder
            .push(", ")
            .push(*column)
            .push(" = ")
            .push_bind(value);
    }
    builder.push(" WHERE id = ").push_bind(user.id);
    builder.push(format!(" RETURNING {PROFILE_COLUMNS}"));
    let record: ProfileRecord = builder.build_query_as().fetch_one(&state.db).await?;
    Ok(Json(json!({ "ok": true, "user": record })))
}

fn storage_key(user_id: i32, original_name: &str) -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let random: u32 = rand::random_range(0..=1_000_000_000);
    let suffix = original_name.rsplit('.').next().unwrap_or("");
    format!("avatars/avatar-{user_id}-{millis}-{random}.{suffix}")
}

async fn avatar(State(state): State<AppState>, user: AuthUser, req: Request) -> Response {
    match store_avatar(&state, user.id, req).await {
        Ok(body) => Json(body).into_response(),
        Err(error) => error.into_response(),
    }
}

async fn store_avatar(state: &AppState, user_id: i32, req: Request) -> Result<Value, UploadError> {
    let upload = read_upload(state, req, "image", &[]).await?.file;
    if let Some(upload) = &upload {
        check_magic_bytes(upload)?;
    }
    let Some(upload) = upload else {
        return Err(AppError::missing_fields(&["image"]).into());
    };

    let key = storage_key(user_id, &upload.original_name);
    let url = state
        .storage
        .put(&key, upload.bytes, &upload.content_type)
        .await
        .map_err(|error| {
            tracing::error!(error = %error, "avatar_upload_failed");
            AppError::image_upload_failed()
        })?;

    let record: (i32, String, String, Option<String>) = sqlx::query_as(
        r#"UPDATE "User" SET profile_image = $1, updated_at = now() WHERE id = $2
           RETURNING id, email, name, profile_image"#,
    )
    .bind(&url)
    .bind(user_id)
    .fetch_one(&state.db)
    .await?;
    Ok(json!({
        "ok": true,
        "user": {
            "id": record.0,
            "email": record.1,
            "name": record.2,
            "profile_image": record.3,
        },
        "url": url,
    }))
}
