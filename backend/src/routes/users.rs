use axum::Router;
use axum::extract::{Path, RawQuery, State};
use axum::routing::{delete, get, post, put};
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::{FromRow, Postgres, QueryBuilder};

use crate::auth::extract::AdminUser;
use crate::auth::input::{Body, integer_id, js_number};
use crate::auth::service;
use crate::error::AppError;
use crate::http::Json;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/new", post(create))
        .route("/api/auth/users", get(list))
        .route("/api/auth/users/{id}/disable", put(disable))
        .route("/api/auth/users/{id}/enable", put(enable))
        .route("/api/auth/users/{id}", delete(remove))
}

type Reply = Result<Json<Value>, AppError>;

async fn create(
    State(state): State<AppState>,
    _admin: AdminUser,
    Json(body): Json<Value>,
) -> Reply {
    Ok(Json(service::new_user(&state, &Body::new(body)).await?))
}

#[derive(Serialize, FromRow)]
struct ListedUser {
    id: String,
    name: String,
    email: String,
    role: String,
    phone: Option<String>,
    is_active: bool,
}

pub(crate) fn query_params(raw: Option<String>) -> Vec<(String, String)> {
    let Some(raw) = raw else {
        return Vec::new();
    };
    raw.split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (decode(key), decode(value))
        })
        .collect()
}

fn decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => out.push(b' '),
            b'%' if index + 2 < bytes.len() => {
                match (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                    (Some(high), Some(low)) => {
                        out.push(high * 16 + low);
                        index += 2;
                    }
                    _ => out.push(b'%'),
                }
            }
            other => out.push(other),
        }
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

pub(crate) fn param(params: &[(String, String)], key: &str) -> Option<String> {
    let values: Vec<&str> = params
        .iter()
        .filter(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
        .collect();
    if values.is_empty() {
        None
    } else {
        Some(values.join(","))
    }
}

fn number_or(raw: Option<String>, default: f64) -> f64 {
    raw.and_then(|text| js_number(&text))
        .filter(|n| *n != 0.0)
        .unwrap_or(default)
}

fn escape_like(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

fn push_filter<'a>(builder: &mut QueryBuilder<Postgres>, role: &'a str, search: &'a str) {
    builder
        .push(r#" WHERE role = "#)
        .push_bind(role)
        .push(r#"::"UserRole""#);
    if !search.is_empty() {
        let pattern = format!("%{}%", escape_like(search));
        builder
            .push(" AND (name ILIKE ")
            .push_bind(pattern.clone())
            .push(" OR email ILIKE ")
            .push_bind(pattern)
            .push(")");
    }
}

async fn list(State(state): State<AppState>, _admin: AdminUser, RawQuery(raw): RawQuery) -> Reply {
    let params = query_params(raw);
    let page = number_or(param(&params, "page"), 1.0).max(1.0);
    let limit = number_or(param(&params, "limit"), 10.0).clamp(1.0, 100.0);
    let search = param(&params, "search")
        .unwrap_or_default()
        .trim()
        .to_string();
    let admin = param(&params, "type")
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "user".to_string())
        .to_lowercase()
        == "admin";
    let role = if admin { "ADMIN" } else { "CUSTOMER" };

    if page.fract() != 0.0 || limit.fract() != 0.0 || page > 1e9 {
        return Err(AppError::database_validation());
    }
    let (page_n, limit_n) = (page as i64, limit as i64);

    let mut count = QueryBuilder::<Postgres>::new(r#"SELECT count(*) FROM "User""#);
    push_filter(&mut count, role, &search);
    let total: i64 = count.build_query_scalar().fetch_one(&state.db).await?;

    let mut select = QueryBuilder::<Postgres>::new(
        r#"SELECT id::text AS id, name, email, role::text AS role, phone, is_active FROM "User""#,
    );
    push_filter(&mut select, role, &search);
    select
        .push(" ORDER BY created_at DESC, id DESC LIMIT ")
        .push_bind(limit_n)
        .push(" OFFSET ")
        .push_bind((page_n - 1) * limit_n);
    let users: Vec<ListedUser> = select.build_query_as().fetch_all(&state.db).await?;

    let total_pages = if total == 0 {
        1
    } else {
        (total + limit_n - 1) / limit_n
    };
    Ok(Json(json!({
        "ok": true,
        "users": users,
        "pagination": {
            "total": total,
            "page": page_n,
            "limit": limit_n,
            "totalPages": total_pages,
            "hasNextPage": page_n < total_pages,
            "hasPrevPage": page_n > 1,
        },
    })))
}

fn parse_id(raw: &str) -> Result<i32, AppError> {
    match js_number(raw) {
        Some(value) => integer_id(value),
        None => Err(AppError::database_validation()),
    }
}

async fn ensure_exists(state: &AppState, id: i32) -> Result<(), AppError> {
    let found: Option<(i32,)> = sqlx::query_as(r#"SELECT id FROM "User" WHERE id = $1"#)
        .bind(id)
        .fetch_optional(&state.db)
        .await?;
    found.map(|_| ()).ok_or_else(AppError::user_not_found)
}

async fn set_active(state: &AppState, raw_id: &str, active: bool) -> Reply {
    let id = parse_id(raw_id)?;
    ensure_exists(state, id).await?;
    sqlx::query(r#"UPDATE "User" SET is_active = $1, updated_at = now() WHERE id = $2"#)
        .bind(active)
        .bind(id)
        .execute(&state.db)
        .await?;
    Ok(Json(json!({ "ok": true })))
}

async fn disable(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<String>,
) -> Reply {
    set_active(&state, &id, false).await
}

async fn enable(State(state): State<AppState>, _admin: AdminUser, Path(id): Path<String>) -> Reply {
    set_active(&state, &id, true).await
}

async fn remove(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(raw_id): Path<String>,
) -> Reply {
    let id = parse_id(&raw_id)?;
    ensure_exists(&state, id).await?;
    sqlx::query(r#"DELETE FROM "User" WHERE id = $1"#)
        .bind(id)
        .execute(&state.db)
        .await?;
    Ok(Json(json!({ "ok": true })))
}
