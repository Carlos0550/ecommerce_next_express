mod common;

use common::*;
use rstest::rstest;
use serde_json::json;
use uuid::Uuid;

const CSP: &str = "default-src 'self';base-uri 'self';font-src 'self' https: data:;form-action 'self';frame-ancestors 'self';img-src 'self' data:;object-src 'none';script-src 'self';script-src-attr 'none';style-src 'self' https: 'unsafe-inline';upgrade-insecure-requests";

#[rstest]
#[case("content-security-policy", CSP)]
#[case("cross-origin-opener-policy", "same-origin")]
#[case("cross-origin-resource-policy", "same-origin")]
#[case("origin-agent-cluster", "?1")]
#[case("referrer-policy", "no-referrer")]
#[case("strict-transport-security", "max-age=31536000; includeSubDomains")]
#[case("x-content-type-options", "nosniff")]
#[case("x-dns-prefetch-control", "off")]
#[case("x-download-options", "noopen")]
#[case("x-frame-options", "SAMEORIGIN")]
#[case("x-permitted-cross-domain-policies", "none")]
#[case("x-xss-protection", "0")]
#[tokio::test]
async fn security_header_has_helmet_default_value(#[case] name: &str, #[case] value: &str) {
    let reply = get(&app(dev_config()), "/api/no-existe").await;
    assert_eq!(reply.header(name), Some(value), "header {name}");
}

#[rstest]
#[case("x-powered-by")]
#[case("cross-origin-embedder-policy")]
#[tokio::test]
async fn header_that_helmet_does_not_send_is_absent(#[case] name: &str) {
    let reply = get(&app(dev_config()), "/api/no-existe").await;
    assert!(reply.headers.get(name).is_none(), "header {name} presente");
}

#[tokio::test]
async fn security_headers_also_present_in_production() {
    let reply = get(&app(prod_config()), "/api/no-existe").await;
    assert_eq!(reply.header("x-frame-options"), Some("SAMEORIGIN"));
    assert_eq!(reply.header("x-content-type-options"), Some("nosniff"));
    assert!(reply.headers.get("x-powered-by").is_none());
}

#[tokio::test]
async fn request_id_sent_by_client_is_reused() {
    let reply = call(
        &app(dev_config()),
        Rq::get("/api/no-existe").header("x-request-id", "mi-id-123"),
    )
    .await;
    assert_eq!(reply.header("x-request-id"), Some("mi-id-123"));
}

#[tokio::test]
async fn request_id_is_generated_as_uuid_v4_when_missing() {
    let reply = get(&app(dev_config()), "/api/no-existe").await;
    let id = reply.header("x-request-id").expect("x-request-id");
    let parsed = Uuid::parse_str(id).expect("uuid");
    assert_eq!(parsed.get_version_num(), 4);
}

#[tokio::test]
async fn request_id_is_generated_when_client_sends_empty_one() {
    let reply = call(
        &app(dev_config()),
        Rq::get("/api/no-existe").header("x-request-id", ""),
    )
    .await;
    let id = reply.header("x-request-id").expect("x-request-id");
    assert_eq!(Uuid::parse_str(id).unwrap().get_version_num(), 4);
}

#[tokio::test]
async fn request_id_differs_between_requests() {
    let app = app(dev_config());
    let first = get(&app, "/api/no-existe").await;
    let second = get(&app, "/api/no-existe").await;
    assert_ne!(first.header("x-request-id"), second.header("x-request-id"));
}

#[tokio::test]
async fn health_reports_connected_database() {
    let reply = get(&app_with_pool(dev_config(), lazy_pool()), "/api/health").await;
    assert_eq!(reply.status.as_u16(), 200);
    assert_eq!(reply.json(), json!({"ok": true, "db": "connected"}));
    assert!(reply.header("x-request-id").is_some());
}

#[tokio::test]
async fn health_with_database_down_is_500_internal_error_in_dev() {
    let reply = get(&app_with_pool(dev_config(), dead_pool()), "/api/health").await;
    assert_eq!(reply.status.as_u16(), 500);
    let body = reply.json();
    assert_eq!(body["ok"], json!(false));
    assert_eq!(body["error"], json!("internal_error"));
    assert!(!body["message"].as_str().unwrap().is_empty());
    assert_ne!(body["message"], json!("Error interno del servidor"));
    assert_request_id_matches(&reply);
}

#[tokio::test]
async fn health_with_database_down_hides_message_in_production() {
    let reply = get(&app_with_pool(prod_config(), dead_pool()), "/api/health").await;
    assert_error(&reply, 500, "internal_error", "Error interno del servidor");
    assert_request_id_matches(&reply);
}

#[rstest]
#[case("GET", "/api/no-existe", "Ruta no encontrada: GET /api/no-existe")]
#[case(
    "GET",
    "/api/no-existe?x=1&y=dos",
    "Ruta no encontrada: GET /api/no-existe?x=1&y=dos"
)]
#[case(
    "POST",
    "/otra/ruta/profunda",
    "Ruta no encontrada: POST /otra/ruta/profunda"
)]
#[case("DELETE", "/", "Ruta no encontrada: DELETE /")]
#[case(
    "PUT",
    "/api/health/extra",
    "Ruta no encontrada: PUT /api/health/extra"
)]
#[tokio::test]
async fn unknown_route_is_404_with_exact_body(
    #[case] method: &str,
    #[case] uri: &str,
    #[case] message: &str,
) {
    let reply = call(&app(dev_config()), Rq::new(method, uri)).await;
    assert_eq!(reply.status.as_u16(), 404);
    assert_eq!(
        reply.json(),
        json!({"ok": false, "error": "not_found", "message": message})
    );
}

#[tokio::test]
async fn not_found_in_production_has_same_body() {
    let reply = get(&app(prod_config()), "/api/no-existe?a=b").await;
    assert_eq!(
        reply.json(),
        json!({"ok": false, "error": "not_found", "message": "Ruta no encontrada: GET /api/no-existe?a=b"})
    );
}

#[tokio::test]
async fn docs_json_exists_outside_production() {
    let reply = get(&app(dev_config()), "/docs.json").await;
    assert_eq!(reply.status.as_u16(), 200);
    let body = reply.json();
    assert!(body["openapi"].as_str().unwrap().starts_with('3'));
    assert!(body["info"]["title"].is_string());
    assert!(body["paths"].is_object());
}

#[tokio::test]
async fn docs_page_points_to_docs_json_outside_production() {
    let reply = get(&app(dev_config()), "/docs").await;
    assert_eq!(reply.status.as_u16(), 200);
    assert!(
        reply
            .header("content-type")
            .unwrap()
            .starts_with("text/html")
    );
    let html = reply.text().to_lowercase();
    assert!(html.contains("swagger"));
    assert!(html.contains("/docs.json"));
}

#[rstest]
#[case("/docs.json")]
#[case("/docs")]
#[tokio::test]
async fn docs_are_404_in_production(#[case] path: &str) {
    let reply = get(&app(prod_config()), path).await;
    assert_eq!(reply.status.as_u16(), 404);
    assert_eq!(
        reply.json(),
        json!({"ok": false, "error": "not_found", "message": format!("Ruta no encontrada: GET {path}")})
    );
}
