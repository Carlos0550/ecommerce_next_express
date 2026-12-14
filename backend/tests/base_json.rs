mod common;

use axum::{Router, routing::post};
use cinnamon_api::http::Json;
use common::*;
use rstest::rstest;
use serde_json::{Value, json};

fn echo_app() -> Router {
    Router::new().route(
        "/echo",
        post(|Json(value): Json<Value>| async move { Json(value) }),
    )
}

fn padded_json(total_len: usize) -> Vec<u8> {
    let overhead = r#"{"a":""}"#.len();
    let filler = "x".repeat(total_len - overhead);
    format!(r#"{{"a":"{filler}"}}"#).into_bytes()
}

#[tokio::test]
async fn valid_json_reaches_the_handler() {
    let reply = call(
        &echo_app(),
        Rq::post("/echo").json_body(r#"{"nombre":"ñandú","n":[1,2]}"#),
    )
    .await;
    assert_eq!(reply.status.as_u16(), 200);
    assert_eq!(reply.json(), json!({"nombre": "ñandú", "n": [1, 2]}));
    assert_eq!(
        reply.header("content-type"),
        Some("application/json; charset=utf-8")
    );
}

#[tokio::test]
async fn declared_content_length_over_the_limit_is_413() {
    let reply = call(
        &echo_app(),
        Rq::post("/echo")
            .header("content-type", "application/json")
            .header("content-length", "200000")
            .body("{}"),
    )
    .await;
    assert_eq!(reply.status.as_u16(), 413);
    assert_eq!(reply.json()["error"], "payload_too_large");
}

#[tokio::test]
async fn non_json_content_type_is_rejected_as_invalid_json() {
    let reply = call(
        &echo_app(),
        Rq::post("/echo")
            .header("content-type", "text/plain")
            .body(r#"{"a":1}"#),
    )
    .await;
    assert_error(&reply, 400, "invalid_json", "JSON inválido");
}

#[tokio::test]
async fn json_content_type_with_charset_is_accepted() {
    let reply = call(
        &echo_app(),
        Rq::post("/echo")
            .header("content-type", "Application/JSON; charset=utf-8")
            .body(r#"{"a":1}"#),
    )
    .await;
    assert_eq!(reply.status.as_u16(), 200);
}

#[tokio::test]
async fn top_level_primitives_are_rejected_as_invalid_json() {
    let reply = call(&echo_app(), Rq::post("/echo").json_body("42")).await;
    assert_error(&reply, 400, "invalid_json", "JSON inválido");
}

#[tokio::test]
async fn json_that_does_not_fit_the_handler_type_is_a_400() {
    let app = Router::new().route(
        "/typed",
        post(|Json(value): Json<std::collections::HashMap<String, u8>>| async move { Json(value) }),
    );
    let reply = call(
        &app,
        Rq::post("/typed").json_body(r#"{"a":"no-es-numero"}"#),
    )
    .await;
    assert_eq!(reply.status.as_u16(), 400);
}

#[rstest]
#[case("{bad")]
#[case("")]
#[case("{\"a\":")]
#[case("not json")]
#[tokio::test]
async fn invalid_json_is_400_invalid_json(#[case] body: &str) {
    let reply = call(&echo_app(), Rq::post("/echo").json_body(body)).await;
    assert_error(&reply, 400, "invalid_json", "JSON inválido");
}

#[tokio::test]
async fn body_over_100kb_is_413_payload_too_large() {
    let reply = call(
        &echo_app(),
        Rq::post("/echo").json_body(padded_json(102_401)),
    )
    .await;
    assert_error(
        &reply,
        413,
        "payload_too_large",
        "El cuerpo supera el límite permitido",
    );
}

#[tokio::test]
async fn body_of_exactly_100kb_is_accepted() {
    let reply = call(
        &echo_app(),
        Rq::post("/echo").json_body(padded_json(102_400)),
    )
    .await;
    assert_eq!(reply.status.as_u16(), 200);
}
