mod common;

use common::e1::*;
use common::*;
use rstest::rstest;
use serde_json::json;
use sqlx::PgPool;

const POST_ROUTES: [&str; 6] = [
    "/api/shop/login",
    "/api/admin/login",
    "/api/login",
    "/api/shop/register",
    "/api/register",
    "/api/shop/password/reset",
];

fn padded_json(total_len: usize) -> Vec<u8> {
    let overhead = r#"{"a":""}"#.len();
    format!(r#"{{"a":"{}"}}"#, "x".repeat(total_len - overhead)).into_bytes()
}

#[rstest]
#[case("{bad")]
#[case("")]
#[case("{\"email\":")]
#[case("not json")]
#[case("[1,2")]
#[tokio::test]
async fn invalid_json_is_400_with_request_id(#[case] body: &str) {
    for path in POST_ROUTES {
        let reply = call(
            &app_with_dead_db(),
            Rq::post(path)
                .json_body(body)
                .header("x-request-id", "rid-json-1"),
        )
        .await;
        assert_app_error(&reply, 400, "invalid_json", "JSON inválido");
        assert_eq!(reply.header("x-request-id"), Some("rid-json-1"));
        assert_eq!(reply.json()["requestId"], json!("rid-json-1"));
    }
}

#[tokio::test]
async fn non_json_content_type_is_rejected_on_a_real_route() {
    let reply = call(
        &app_with_dead_db(),
        Rq::post("/api/shop/login")
            .header("content-type", "text/plain")
            .body(r#"{"email":"a@a.com","password":"x"}"#),
    )
    .await;
    assert_app_error(&reply, 400, "invalid_json", "JSON inválido");
}

#[tokio::test]
async fn body_over_100kb_is_413_on_a_real_route() {
    for path in POST_ROUTES {
        let reply = call(
            &app_with_dead_db(),
            Rq::post(path).json_body(padded_json(102_401)),
        )
        .await;
        assert_app_error(
            &reply,
            413,
            "payload_too_large",
            "El cuerpo supera el límite permitido",
        );
        assert_request_id_matches(&reply);
    }
}

#[tokio::test]
async fn declared_length_over_the_limit_is_413_without_reading_the_body() {
    let reply = call(
        &app_with_dead_db(),
        Rq::post("/api/shop/login")
            .header("content-type", "application/json")
            .header("content-length", "5000000")
            .body("{}"),
    )
    .await;
    assert_app_error(
        &reply,
        413,
        "payload_too_large",
        "El cuerpo supera el límite permitido",
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn body_of_exactly_100kb_reaches_the_handler(pool: PgPool) {
    let h = Harness::new(pool);
    let reply = h
        .send(Rq::post("/api/shop/login").json_body(padded_json(102_400)))
        .await;
    assert_invalid_credentials(&reply);
}

#[sqlx::test(migrations = "./migrations")]
async fn json_error_carries_generated_request_id_when_the_client_sends_none(pool: PgPool) {
    let h = Harness::new(pool);
    let reply = h.send(Rq::post("/api/shop/login").json_body("{bad")).await;
    assert_app_error(&reply, 400, "invalid_json", "JSON inválido");
    assert_request_id_matches(&reply);
    assert!(!reply.header("x-request-id").unwrap().is_empty());
}
