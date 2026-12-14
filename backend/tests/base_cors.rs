mod common;

use common::*;
use rstest::rstest;
use serde_json::json;

const PATH: &str = "/api/no-existe";

fn dev(origins: &[&str]) -> axum::Router {
    app(with_origins(dev_config(), origins))
}

fn prod(origins: &[&str]) -> axum::Router {
    app(with_origins(prod_config(), origins))
}

#[tokio::test]
async fn request_without_origin_is_allowed_in_dev() {
    let reply = get(&dev(&[]), PATH).await;
    assert_eq!(reply.status.as_u16(), 404);
    assert!(reply.headers.get("access-control-allow-origin").is_none());
}

#[tokio::test]
async fn request_without_origin_is_allowed_in_production_even_with_empty_list() {
    let reply = get(&prod(&[]), PATH).await;
    assert_eq!(reply.status.as_u16(), 404);
}

#[tokio::test]
async fn listed_origin_is_allowed_with_credentials() {
    let reply = call(
        &dev(&["https://tienda.example.com", "https://admin.example.com"]),
        Rq::get(PATH).origin("https://admin.example.com"),
    )
    .await;
    assert_eq!(reply.status.as_u16(), 404);
    assert_eq!(
        reply.header("access-control-allow-origin"),
        Some("https://admin.example.com")
    );
    assert_eq!(
        reply.header("access-control-allow-credentials"),
        Some("true")
    );
}

#[tokio::test]
async fn listed_origin_is_allowed_in_production() {
    let reply = call(
        &prod(&["https://tienda.example.com"]),
        Rq::get(PATH).origin("https://tienda.example.com"),
    )
    .await;
    assert_eq!(reply.status.as_u16(), 404);
    assert_eq!(
        reply.header("access-control-allow-origin"),
        Some("https://tienda.example.com")
    );
}

#[rstest]
#[case("http://localhost:5173")]
#[case("http://localhost:9999")]
#[case("http://127.0.0.1:8080")]
#[case("https://localhost")]
#[tokio::test]
async fn localhost_origins_are_allowed_in_dev_even_if_not_listed(#[case] origin: &str) {
    let reply = call(
        &dev(&["https://tienda.example.com"]),
        Rq::get(PATH).origin(origin),
    )
    .await;
    assert_eq!(reply.status.as_u16(), 404);
    assert_eq!(reply.header("access-control-allow-origin"), Some(origin));
}

#[rstest]
#[case("http://localhost:5173")]
#[case("http://127.0.0.1:8080")]
#[tokio::test]
async fn localhost_origins_are_rejected_in_production_when_not_listed(#[case] origin: &str) {
    let reply = call(
        &prod(&["https://tienda.example.com"]),
        Rq::get(PATH).origin(origin),
    )
    .await;
    assert_error(&reply, 403, "cors_not_allowed", "Origen no permitido");
}

#[tokio::test]
async fn unlisted_origin_is_rejected_in_dev_with_exact_body() {
    let reply = call(
        &dev(&["https://tienda.example.com"]),
        Rq::get(PATH).origin("https://evil.example.org"),
    )
    .await;
    assert_error(&reply, 403, "cors_not_allowed", "CORS: Origen no permitido");
    assert_request_id_matches(&reply);
    assert!(reply.headers.get("access-control-allow-origin").is_none());
}

#[tokio::test]
async fn unlisted_origin_is_rejected_in_production_with_exact_body() {
    let reply = call(
        &prod(&["https://tienda.example.com"]),
        Rq::get(PATH).origin("https://evil.example.org"),
    )
    .await;
    assert_error(&reply, 403, "cors_not_allowed", "Origen no permitido");
    assert_request_id_matches(&reply);
}

#[tokio::test]
async fn production_with_empty_list_rejects_any_origin() {
    let reply = call(
        &prod(&[]),
        Rq::get(PATH).origin("https://tienda.example.com"),
    )
    .await;
    assert_error(&reply, 403, "cors_not_allowed", "Origen no permitido");
}

#[tokio::test]
async fn rejected_origin_keeps_security_headers_and_request_id() {
    let reply = call(
        &dev(&[]),
        Rq::get(PATH)
            .origin("https://evil.example.org")
            .header("x-request-id", "rid-cors"),
    )
    .await;
    assert_eq!(reply.status.as_u16(), 403);
    assert_eq!(reply.header("x-request-id"), Some("rid-cors"));
    assert_eq!(reply.json()["requestId"], json!("rid-cors"));
    assert_eq!(reply.header("x-content-type-options"), Some("nosniff"));
}

#[tokio::test]
async fn preflight_from_allowed_origin_is_204_with_cors_headers() {
    let reply = call(
        &dev(&["https://tienda.example.com"]),
        Rq::new("OPTIONS", "/api/admin/login")
            .origin("https://tienda.example.com")
            .header("access-control-request-method", "POST")
            .header(
                "access-control-request-headers",
                "content-type,authorization",
            ),
    )
    .await;
    assert_eq!(reply.status.as_u16(), 204);
    assert_eq!(
        reply.header("access-control-allow-origin"),
        Some("https://tienda.example.com")
    );
    assert_eq!(
        reply.header("access-control-allow-credentials"),
        Some("true")
    );
    assert_eq!(
        reply.header("access-control-allow-methods"),
        Some("GET,POST,PUT,PATCH,DELETE,OPTIONS")
    );
    assert_eq!(
        reply.header("access-control-allow-headers"),
        Some("Content-Type,Authorization")
    );
    assert!(reply.body.is_empty());
}

#[tokio::test]
async fn preflight_from_localhost_is_204_in_dev() {
    let reply = call(
        &dev(&[]),
        Rq::new("OPTIONS", PATH)
            .origin("http://localhost:5173")
            .header("access-control-request-method", "GET"),
    )
    .await;
    assert_eq!(reply.status.as_u16(), 204);
    assert_eq!(
        reply.header("access-control-allow-origin"),
        Some("http://localhost:5173")
    );
}

#[tokio::test]
async fn preflight_from_unlisted_origin_is_403() {
    let reply = call(
        &prod(&["https://tienda.example.com"]),
        Rq::new("OPTIONS", PATH)
            .origin("https://evil.example.org")
            .header("access-control-request-method", "POST"),
    )
    .await;
    assert_error(&reply, 403, "cors_not_allowed", "Origen no permitido");
}
