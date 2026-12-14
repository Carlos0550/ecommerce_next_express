mod common;

use axum::{
    Router,
    extract::State,
    http::StatusCode,
    middleware::{from_fn, from_fn_with_state},
    routing::get as get_route,
};
use cinnamon_api::{
    error::AppError,
    http::{error_render::render_errors, request_id::request_id},
};
use common::*;
use rstest::rstest;
use serde_json::json;
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::time::Duration;

#[derive(Clone, Copy)]
enum Mode {
    Execute,
    FetchOne,
}

fn probe(pool: PgPool, sql: &'static str, mode: Mode) -> Router {
    Router::new()
        .route(
            "/probe",
            get_route(move |State(pool): State<PgPool>| async move {
                match mode {
                    Mode::Execute => {
                        sqlx::query(sql).execute(&pool).await?;
                    }
                    Mode::FetchOne => {
                        sqlx::query(sql).fetch_one(&pool).await?;
                    }
                }
                Ok::<_, AppError>("ok")
            }),
        )
        .with_state(pool)
}

async fn run(pool: PgPool, sql: &'static str, mode: Mode) -> Reply {
    get(&probe(pool, sql, mode), "/probe").await
}

async fn temp_schema() -> PgPool {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_secs(3))
        .connect_lazy(&url)
        .unwrap();
    sqlx::raw_sql(
        r#"
        CREATE TEMP TABLE "User" (
            id integer PRIMARY KEY,
            email text NOT NULL UNIQUE,
            name text NOT NULL,
            password text NOT NULL
        );
        CREATE TEMP TABLE "Cart" (
            id integer PRIMARY KEY,
            "userId" integer NOT NULL REFERENCES "User"(id)
        );
        INSERT INTO "User" (id, email, name, password) VALUES (1, 'a@a.com', 'a', 'x');
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();
    pool
}

#[tokio::test]
async fn unique_violation_is_409() {
    let pool = temp_schema().await;
    let reply = run(
        pool,
        r#"INSERT INTO "User" (id, email, name, password) VALUES (2, 'a@a.com', 'b', 'y')"#,
        Mode::Execute,
    )
    .await;
    assert_error(&reply, 409, "unique_violation", "Recurso duplicado");
}

#[tokio::test]
async fn foreign_key_violation_is_409() {
    let pool = temp_schema().await;
    let reply = run(
        pool,
        r#"INSERT INTO "Cart" (id, "userId") VALUES (1, 999)"#,
        Mode::Execute,
    )
    .await;
    assert_error(
        &reply,
        409,
        "foreign_key_violation",
        "Violación de referencia",
    );
}

#[tokio::test]
async fn deleting_a_referenced_row_is_409_foreign_key_violation() {
    let pool = temp_schema().await;
    sqlx::query(r#"INSERT INTO "Cart" (id, "userId") VALUES (1, 1)"#)
        .execute(&pool)
        .await
        .unwrap();
    let reply = run(pool, r#"DELETE FROM "User" WHERE id = 1"#, Mode::Execute).await;
    assert_error(
        &reply,
        409,
        "foreign_key_violation",
        "Violación de referencia",
    );
}

#[tokio::test]
async fn row_not_found_is_404() {
    let pool = temp_schema().await;
    let reply = run(pool, "SELECT 1 WHERE false", Mode::FetchOne).await;
    assert_error(&reply, 404, "not_found", "Recurso no encontrado");
}

#[tokio::test]
async fn not_null_violation_is_400_database_error() {
    let pool = temp_schema().await;
    let reply = run(
        pool,
        r#"INSERT INTO "User" (id, email, password) VALUES (3, 'c@c.com', 'x')"#,
        Mode::Execute,
    )
    .await;
    assert_error(&reply, 400, "database_error", "Error de base de datos");
}

#[tokio::test]
async fn invalid_sql_is_400_database_error() {
    let pool = temp_schema().await;
    let reply = run(pool, r#"SELECT * FROM "TablaQueNoExiste""#, Mode::Execute).await;
    assert_error(&reply, 400, "database_error", "Error de base de datos");
}

fn rendered(error: &AppError, request_id: Option<&str>, production: bool) -> serde_json::Value {
    error.render(request_id, production)
}

#[rstest]
#[case(false, "boom interno")]
#[case(true, "Error en el procesamiento")]
fn server_error_without_expose_hides_message_only_in_production(
    #[case] production: bool,
    #[case] message: &str,
) {
    let error = AppError::new(StatusCode::BAD_GATEWAY, "upstream_failed", "boom interno");
    assert_eq!(
        rendered(&error, None, production),
        json!({"ok": false, "error": "upstream_failed", "message": message})
    );
}

#[test]
fn server_error_with_expose_keeps_its_message_in_production() {
    let error =
        AppError::new(StatusCode::BAD_GATEWAY, "upstream_failed", "visible").with_expose(true);
    assert_eq!(rendered(&error, None, true)["message"], "visible");
}

#[rstest]
#[case(StatusCode::BAD_REQUEST)]
#[case(StatusCode::UNAUTHORIZED)]
#[case(StatusCode::NOT_FOUND)]
#[case(StatusCode::CONFLICT)]
fn client_error_keeps_its_message_in_production(#[case] status: StatusCode) {
    let error = AppError::new(status, "codigo", "mensaje del cliente");
    assert_eq!(
        rendered(&error, None, true)["message"],
        "mensaje del cliente"
    );
}

#[rstest]
#[case(false, "detalle tecnico")]
#[case(true, "Error interno del servidor")]
fn unmapped_error_is_500_internal_error_and_hidden_in_production(
    #[case] production: bool,
    #[case] message: &str,
) {
    let error = AppError::internal("detalle tecnico");
    assert_eq!(error.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        rendered(&error, None, production),
        json!({"ok": false, "error": "internal_error", "message": message})
    );
}

#[test]
fn rendered_error_orders_keys_like_node() {
    let error = AppError::bad_request("missing_fields", "Campos requeridos: email")
        .with_details(json!({"fields": ["email"]}));
    let text = serde_json::to_string(&rendered(&error, Some("rid-1"), false)).unwrap();
    assert_eq!(
        text,
        r#"{"ok":false,"error":"missing_fields","message":"Campos requeridos: email","details":{"fields":["email"]},"requestId":"rid-1"}"#
    );
}

#[test]
fn rendered_error_omits_request_id_and_details_when_absent() {
    let body = rendered(
        &AppError::not_found("user_not_found", "Usuario no encontrado"),
        None,
        false,
    );
    assert!(body.get("requestId").is_none());
    assert!(body.get("details").is_none());
}

#[rstest]
#[case(AppError::bad_request("a", "m"), 400)]
#[case(AppError::unauthorized("a", "m"), 401)]
#[case(AppError::forbidden("a", "m"), 403)]
#[case(AppError::not_found("a", "m"), 404)]
#[case(AppError::conflict("a", "m"), 409)]
#[case(AppError::internal("m"), 500)]
fn constructors_set_the_http_status(#[case] error: AppError, #[case] status: u16) {
    assert_eq!(error.status.as_u16(), status);
    assert_eq!(error.expose, status < 500);
}

#[test]
fn display_shows_code_and_message() {
    assert_eq!(
        AppError::conflict("dup", "Duplicado").to_string(),
        "dup: Duplicado"
    );
}

#[test]
fn unmapped_database_failure_is_an_internal_error() {
    let error = AppError::from(sqlx::Error::PoolTimedOut);
    assert_eq!(error.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(error.code, "internal_error");
}

fn failing_app(production: bool, error: fn() -> AppError) -> Router {
    Router::new()
        .route(
            "/fail",
            get_route(move || async move { Err::<&'static str, AppError>(error()) }),
        )
        .layer(from_fn_with_state(production, render_errors))
        .layer(from_fn(request_id))
}

#[tokio::test]
async fn pipeline_adds_request_id_to_error_bodies() {
    let app = failing_app(false, || {
        AppError::unauthorized("invalid_credentials", "Credenciales inválidas")
    });
    let reply = call(&app, Rq::get("/fail").header("x-request-id", "rid-err")).await;
    assert_error(&reply, 401, "invalid_credentials", "Credenciales inválidas");
    assert_eq!(reply.json()["requestId"], "rid-err");
    assert_eq!(
        reply.header("content-type"),
        Some("application/json; charset=utf-8")
    );
}

#[tokio::test]
async fn pipeline_hides_server_error_message_in_production() {
    let app = failing_app(true, || {
        AppError::new(StatusCode::BAD_GATEWAY, "upstream", "secreto")
    });
    let reply = get(&app, "/fail").await;
    assert_error(&reply, 502, "upstream", "Error en el procesamiento");
    assert_request_id_matches(&reply);
}

#[tokio::test]
async fn pipeline_hides_unmapped_error_in_production() {
    let app = failing_app(true, || AppError::internal("pg: conexion rota"));
    let reply = get(&app, "/fail").await;
    assert_error(&reply, 500, "internal_error", "Error interno del servidor");
}
