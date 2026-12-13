use axum::Router;
use axum::extract::{Path, RawQuery, State};
use axum::routing::{get, put};
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::{AssertSqlSafe, FromRow, Postgres, QueryBuilder};

use super::profile::{issue, type_name};
use super::users::{param, query_params};
use crate::auth::extract::AdminUser;
use crate::auth::input::js_number;
use crate::error::AppError;
use crate::http::{Json, OptionalJson};
use crate::state::AppState;

const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;
const DEFAULT_PAGE: i64 = 1;
const DEFAULT_LIMIT: i64 = 50;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/faq", get(list_public).post(create))
        .route("/api/faq/", get(list_public).post(create))
        .route(
            "/api/faq/admin",
            get(list_admin).put(update_admin).delete(remove_admin),
        )
        .route("/api/faq/{id}", put(update).delete(remove))
}

type Reply = Result<Json<Value>, AppError>;

const FAQ_COLUMNS: &str = r#""FAQ".id, "FAQ".question, "FAQ".answer, "FAQ"."position", "FAQ".is_active,
    to_char("FAQ".deleted_at, 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"') AS deleted_at,
    to_char("FAQ".created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"') AS created_at,
    to_char("FAQ".updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"') AS updated_at"#;

const FAQ_ORDER: &str = r#"ORDER BY "FAQ"."position" ASC, "FAQ".created_at DESC, "FAQ".id ASC"#;

#[derive(Serialize, FromRow)]
struct Faq {
    id: String,
    question: String,
    answer: String,
    position: i32,
    is_active: bool,
    deleted_at: Option<String>,
    created_at: String,
    updated_at: String,
}

fn faq_not_found() -> AppError {
    AppError::not_found("faq_not_found", "FAQ no encontrada")
}

async fn list_public(State(state): State<AppState>) -> Reply {
    let sql = format!(
        r#"SELECT {FAQ_COLUMNS} FROM "FAQ" WHERE is_active = true AND deleted_at IS NULL {FAQ_ORDER}"#
    );
    let items: Vec<Faq> = sqlx::query_as(AssertSqlSafe(sql))
        .fetch_all(&state.db)
        .await?;
    Ok(Json(json!({ "ok": true, "items": items })))
}

fn list_number(raw: Option<String>) -> Option<Option<f64>> {
    let raw = raw?;
    if raw.is_empty() {
        return None;
    }
    Some(js_number(&raw).filter(|n| n.fract() == 0.0 && *n >= 1.0 && *n <= MAX_SAFE_INTEGER))
}

fn list_window(raw: Option<String>) -> (i64, i64) {
    let params = query_params(raw);
    let page = list_number(param(&params, "page"));
    let limit = list_number(param(&params, "limit"));
    if matches!(page, Some(None)) || matches!(limit, Some(None)) {
        return (DEFAULT_PAGE, DEFAULT_LIMIT);
    }
    (
        page.flatten().map_or(DEFAULT_PAGE, |n| n as i64),
        limit.flatten().map_or(DEFAULT_LIMIT, |n| n as i64),
    )
}

async fn list_admin(
    State(state): State<AppState>,
    _admin: AdminUser,
    RawQuery(raw): RawQuery,
) -> Reply {
    let (page, limit) = list_window(raw);
    let offset = (page - 1)
        .checked_mul(limit)
        .ok_or_else(AppError::database_validation)?;
    let sql = format!(r#"SELECT {FAQ_COLUMNS} FROM "FAQ" {FAQ_ORDER} LIMIT $1 OFFSET $2"#);
    let items: Vec<Faq> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(limit)
        .bind(offset)
        .fetch_all(&state.db)
        .await?;
    let total: i64 = sqlx::query_scalar(r#"SELECT count(*) FROM "FAQ""#)
        .fetch_one(&state.db)
        .await?;
    Ok(Json(
        json!({ "ok": true, "items": items, "page": page, "total": total }),
    ))
}

#[derive(Default)]
struct FaqInput {
    question: Option<String>,
    answer: Option<String>,
    position: Option<i64>,
    is_active: Option<bool>,
}

fn received(value: Option<&Value>) -> &'static str {
    value.map_or("undefined", type_name)
}

fn text_field(
    map: &serde_json::Map<String, Value>,
    key: &str,
    required: bool,
    issues: &mut Vec<Value>,
) -> Option<String> {
    let value = map.get(key);
    match value {
        None if !required => None,
        Some(Value::String(text)) => {
            if text.is_empty() {
                issues.push(issue(
                    key,
                    "Too small: expected string to have >=1 characters".to_string(),
                    "too_small",
                ));
                None
            } else {
                Some(text.clone())
            }
        }
        other => {
            issues.push(issue(
                key,
                format!(
                    "Invalid input: expected string, received {}",
                    received(other)
                ),
                "invalid_type",
            ));
            None
        }
    }
}

fn position_field(
    map: &serde_json::Map<String, Value>,
    required: bool,
    issues: &mut Vec<Value>,
) -> Option<i64> {
    let value = match map.get("position") {
        None if required => return Some(0),
        None => return None,
        Some(value) => value,
    };
    let Some(number) = value.as_number().and_then(|n| n.as_f64()) else {
        issues.push(issue(
            "position",
            format!(
                "Invalid input: expected number, received {}",
                type_name(value)
            ),
            "invalid_type",
        ));
        return None;
    };
    if number.fract() != 0.0 {
        issues.push(issue(
            "position",
            "Invalid input: expected int, received number".to_string(),
            "invalid_type",
        ));
        None
    } else if number < 0.0 {
        issues.push(issue(
            "position",
            "Too small: expected number to be >=0".to_string(),
            "too_small",
        ));
        None
    } else if number > MAX_SAFE_INTEGER {
        issues.push(issue(
            "position",
            "Too big: expected int to be <=9007199254740991".to_string(),
            "too_big",
        ));
        None
    } else {
        Some(number as i64)
    }
}

fn active_field(
    map: &serde_json::Map<String, Value>,
    required: bool,
    issues: &mut Vec<Value>,
) -> Option<bool> {
    match map.get("is_active") {
        None if required => Some(true),
        None => None,
        Some(Value::Bool(flag)) => Some(*flag),
        Some(other) => {
            issues.push(issue(
                "is_active",
                format!(
                    "Invalid input: expected boolean, received {}",
                    type_name(other)
                ),
                "invalid_type",
            ));
            None
        }
    }
}

fn parse_faq(body: Option<&Value>, create: bool) -> Result<FaqInput, AppError> {
    let Some(map) = body.and_then(Value::as_object) else {
        return Err(AppError::validation_issues(vec![issue(
            "",
            format!(
                "Invalid input: expected object, received {}",
                received(body)
            ),
            "invalid_type",
        )]));
    };
    let mut issues = Vec::new();
    let input = FaqInput {
        question: text_field(map, "question", create, &mut issues),
        answer: text_field(map, "answer", create, &mut issues),
        position: position_field(map, create, &mut issues),
        is_active: active_field(map, create, &mut issues),
    };
    if issues.is_empty() {
        Ok(input)
    } else {
        Err(AppError::validation_issues(issues))
    }
}

async fn create(
    State(state): State<AppState>,
    _admin: AdminUser,
    OptionalJson(body): OptionalJson,
) -> Result<(axum::http::StatusCode, Json<Value>), AppError> {
    let input = parse_faq(body.as_ref(), true)?;
    let sql = format!(
        r#"INSERT INTO "FAQ" (id, question, answer, "position", is_active, updated_at)
           VALUES ($1, $2, $3, $4::bigint, $5, now())
           RETURNING {FAQ_COLUMNS}"#
    );
    let item: Faq = sqlx::query_as(AssertSqlSafe(sql))
        .bind(cuid::cuid1())
        .bind(input.question)
        .bind(input.answer)
        .bind(input.position)
        .bind(input.is_active)
        .fetch_one(&state.db)
        .await?;
    Ok((
        axum::http::StatusCode::CREATED,
        Json(json!({ "ok": true, "item": item })),
    ))
}

async fn update_faq(state: &AppState, id: &str, body: Option<&Value>) -> Reply {
    let input = parse_faq(body, false)?;
    let mut builder = QueryBuilder::<Postgres>::new(r#"UPDATE "FAQ" SET updated_at = now()"#);
    if let Some(question) = &input.question {
        builder.push(", question = ").push_bind(question);
    }
    if let Some(answer) = &input.answer {
        builder.push(", answer = ").push_bind(answer);
    }
    if let Some(position) = input.position {
        builder
            .push(r#", "position" = "#)
            .push_bind(position)
            .push("::bigint");
    }
    if let Some(is_active) = input.is_active {
        builder.push(", is_active = ").push_bind(is_active);
    }
    builder.push(" WHERE id = ").push_bind(id);
    builder.push(format!(r#" RETURNING {FAQ_COLUMNS}"#));
    let item: Option<Faq> = builder.build_query_as().fetch_optional(&state.db).await?;
    let item = item.ok_or_else(faq_not_found)?;
    Ok(Json(json!({ "ok": true, "item": item })))
}

async fn update(
    State(state): State<AppState>,
    _admin: AdminUser,
    Path(id): Path<String>,
    OptionalJson(body): OptionalJson,
) -> Reply {
    update_faq(&state, &id, body.as_ref()).await
}

async fn update_admin(
    State(state): State<AppState>,
    _admin: AdminUser,
    OptionalJson(body): OptionalJson,
) -> Reply {
    update_faq(&state, "admin", body.as_ref()).await
}

async fn remove_faq(state: &AppState, id: &str) -> Reply {
    let result = sqlx::query(
        r#"UPDATE "FAQ" SET deleted_at = now() AT TIME ZONE 'UTC', is_active = false,
           updated_at = now() WHERE id = $1"#,
    )
    .bind(id)
    .execute(&state.db)
    .await?;
    if result.rows_affected() == 0 {
        return Err(faq_not_found());
    }
    Ok(Json(json!({ "ok": true })))
}

async fn remove(State(state): State<AppState>, _admin: AdminUser, Path(id): Path<String>) -> Reply {
    remove_faq(&state, &id).await
}

async fn remove_admin(State(state): State<AppState>, _admin: AdminUser) -> Reply {
    remove_faq(&state, "admin").await
}
