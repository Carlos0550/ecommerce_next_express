mod common;

use common::*;
use rstest::rstest;

#[tokio::test]
async fn not_found_response_is_logged_as_warn_with_fields() {
    let (log, _guard) = capture();
    let reply = call(
        &app(dev_config()),
        Rq::get("/api/no-existe?x=1").header("x-request-id", "rid-log-1"),
    )
    .await;
    assert_eq!(reply.status.as_u16(), 404);
    let event = log.event_with_message("GET /api/no-existe?x=1 404");
    assert_eq!(event["level"], "WARN");
    assert_eq!(event["fields"]["requestId"], "rid-log-1");
    assert_eq!(event["fields"]["method"], "GET");
    assert_eq!(event["fields"]["url"], "/api/no-existe?x=1");
    assert_eq!(event["fields"]["status"], 404);
    assert!(event["fields"]["durationMs"].is_number());
}

#[tokio::test]
async fn ok_response_is_logged_as_info() {
    let (log, _guard) = capture();
    let reply = get(&app_with_pool(dev_config(), lazy_pool()), "/api/health").await;
    assert_eq!(reply.status.as_u16(), 200);
    let event = log.event_with_message("GET /api/health 200");
    assert_eq!(event["level"], "INFO");
    assert_eq!(event["fields"]["status"], 200);
}

#[tokio::test]
async fn server_error_response_is_logged_as_error() {
    let (log, _guard) = capture();
    let reply = get(&app_with_pool(dev_config(), dead_pool()), "/api/health").await;
    assert_eq!(reply.status.as_u16(), 500);
    let event = log.event_with_message("GET /api/health 500");
    assert_eq!(event["level"], "ERROR");
    assert_eq!(event["fields"]["status"], 500);
}

#[tokio::test]
async fn generated_request_id_matches_the_one_in_the_log() {
    let (log, _guard) = capture();
    let reply = get(&app(dev_config()), "/api/no-existe").await;
    let event = log.event_with_message("GET /api/no-existe 404");
    assert_eq!(
        event["fields"]["requestId"].as_str(),
        reply.header("x-request-id")
    );
}

#[rstest]
#[case("POST", "{\"password\":\"clave-super-secreta\"}")]
#[case("PUT", "{\"token\":\"tok-super-secreto\"}")]
#[tokio::test]
async fn request_bodies_are_never_logged(#[case] method: &str, #[case] body: &str) {
    let (log, _guard) = capture();
    call(
        &app(dev_config()),
        Rq::new(method, "/api/no-existe").json_body(body),
    )
    .await;
    let raw = log.raw();
    assert!(raw.contains(&format!("{method} /api/no-existe 404")));
    assert!(!raw.contains("super-secret"));
}
