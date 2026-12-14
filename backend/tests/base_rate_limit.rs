mod common;

use axum::Router;
use common::*;
use rstest::rstest;
use serde_json::json;

const AUTH_PATHS: [&str; 4] = [
    "/api/admin/login",
    "/api/admin/password/reset",
    "/api/shop/login",
    "/api/shop/password/reset",
];

const AUTH_MESSAGE: &str = "Demasiados intentos. Esperá 15 minutos.";

fn dev_app() -> Router {
    app(dev_config())
}

fn proxied_app(hops: u32) -> Router {
    app(with_trust_proxy(dev_config(), hops))
}

async fn hit(app: &Router, path: &str, ip: &str) -> Reply {
    call(app, Rq::post(path).ip(ip)).await
}

async fn hit_n(app: &Router, path: &str, ip: &str, n: usize) {
    for i in 0..n {
        let reply = hit(app, path, ip).await;
        assert_ne!(
            reply.status.as_u16(),
            429,
            "pedido {} de {n} ya limitado",
            i + 1
        );
    }
}

fn assert_limited(reply: &Reply, message: &str) {
    assert_eq!(reply.status.as_u16(), 429);
    assert_eq!(
        reply.json(),
        json!({"ok": false, "error": "too_many_requests", "message": message})
    );
}

#[rstest]
#[case("/api/admin/login")]
#[case("/api/admin/password/reset")]
#[case("/api/shop/login")]
#[case("/api/shop/password/reset")]
#[tokio::test]
async fn auth_route_blocks_the_31st_request(#[case] path: &str) {
    let app = dev_app();
    hit_n(&app, path, "10.0.0.1", 30).await;
    let reply = hit(&app, path, "10.0.0.1").await;
    assert_limited(&reply, AUTH_MESSAGE);
}

#[tokio::test]
async fn auth_counter_is_shared_by_the_four_routes() {
    let app = dev_app();
    hit_n(&app, AUTH_PATHS[0], "10.0.0.1", 10).await;
    hit_n(&app, AUTH_PATHS[1], "10.0.0.1", 10).await;
    hit_n(&app, AUTH_PATHS[2], "10.0.0.1", 10).await;
    let reply = hit(&app, AUTH_PATHS[3], "10.0.0.1").await;
    assert_limited(&reply, AUTH_MESSAGE);
}

#[tokio::test]
async fn auth_limit_applies_to_any_http_method() {
    let app = dev_app();
    for (i, method) in ["GET", "POST", "PUT", "DELETE", "PATCH"]
        .iter()
        .cycle()
        .take(30)
        .enumerate()
    {
        let reply = call(&app, Rq::new(method, AUTH_PATHS[i % 4])).await;
        assert_ne!(reply.status.as_u16(), 429);
    }
    let reply = call(&app, Rq::new("GET", AUTH_PATHS[0])).await;
    assert_limited(&reply, AUTH_MESSAGE);
}

#[tokio::test]
async fn first_allowed_request_carries_standard_headers() {
    let reply = hit(&dev_app(), "/api/shop/login", "10.0.0.1").await;
    assert_eq!(reply.header("ratelimit-policy"), Some("30;w=900"));
    assert_eq!(reply.header("ratelimit-limit"), Some("30"));
    assert_eq!(reply.header("ratelimit-remaining"), Some("29"));
    let reset: u32 = reply.header("ratelimit-reset").unwrap().parse().unwrap();
    assert!(reset > 0 && reset <= 900);
    assert!(reply.headers.get("x-ratelimit-limit").is_none());
    assert!(reply.headers.get("x-ratelimit-remaining").is_none());
}

#[tokio::test]
async fn remaining_goes_down_with_each_request() {
    let app = dev_app();
    hit_n(&app, "/api/shop/login", "10.0.0.1", 4).await;
    let reply = hit(&app, "/api/shop/login", "10.0.0.1").await;
    assert_eq!(reply.header("ratelimit-remaining"), Some("25"));
}

#[tokio::test]
async fn limited_response_has_retry_after_and_request_id() {
    let app = dev_app();
    hit_n(&app, "/api/admin/login", "10.0.0.1", 30).await;
    let reply = call(
        &app,
        Rq::post("/api/admin/login")
            .ip("10.0.0.1")
            .header("x-request-id", "rid-429"),
    )
    .await;
    assert_eq!(reply.status.as_u16(), 429);
    assert_eq!(reply.header("ratelimit-remaining"), Some("0"));
    assert_eq!(reply.header("ratelimit-limit"), Some("30"));
    assert_eq!(reply.header("ratelimit-policy"), Some("30;w=900"));
    let retry: u32 = reply.header("retry-after").unwrap().parse().unwrap();
    assert!(retry > 0 && retry <= 900);
    assert_eq!(reply.header("x-request-id"), Some("rid-429"));
    assert_eq!(reply.header("x-content-type-options"), Some("nosniff"));
    assert!(reply.headers.get("x-ratelimit-limit").is_none());
}

#[rstest]
#[case(
    "/api/shop/register",
    3,
    "Demasiados registros. Esperá 1 hora.",
    "3;w=3600"
)]
#[case(
    "/api/orders/create",
    10,
    "Demasiados pedidos. Esperá 1 hora.",
    "10;w=3600"
)]
#[case(
    "/api/products/save-product",
    20,
    "Demasiadas subidas. Esperá un minuto.",
    "20;w=60"
)]
#[tokio::test]
async fn dedicated_limiter_blocks_after_its_maximum(
    #[case] path: &str,
    #[case] max: usize,
    #[case] message: &str,
    #[case] policy: &str,
) {
    let app = dev_app();
    hit_n(&app, path, "10.0.0.1", max).await;
    let reply = hit(&app, path, "10.0.0.1").await;
    assert_limited(&reply, message);
    assert_eq!(reply.header("ratelimit-policy"), Some(policy));
}

#[tokio::test]
async fn dedicated_limiter_counts_per_ip() {
    let app = dev_app();
    hit_n(&app, "/api/shop/register", "10.0.0.1", 3).await;
    let reply = hit(&app, "/api/shop/register", "10.0.0.1").await;
    assert_eq!(reply.status.as_u16(), 429);
    let other = hit(&app, "/api/shop/register", "10.0.0.9").await;
    assert_ne!(other.status.as_u16(), 429);
}

#[tokio::test]
async fn different_socket_ip_has_its_own_counter() {
    let app = dev_app();
    hit_n(&app, "/api/admin/login", "10.0.0.1", 30).await;
    assert_eq!(
        hit(&app, "/api/admin/login", "10.0.0.1")
            .await
            .status
            .as_u16(),
        429
    );
    let other = hit(&app, "/api/admin/login", "10.0.0.2").await;
    assert_ne!(other.status.as_u16(), 429);
    assert_eq!(other.header("ratelimit-remaining"), Some("29"));
}

#[tokio::test]
async fn limiters_do_not_share_counters_with_each_other() {
    let app = dev_app();
    hit_n(&app, "/api/admin/login", "10.0.0.1", 30).await;
    assert_eq!(
        hit(&app, "/api/admin/login", "10.0.0.1")
            .await
            .status
            .as_u16(),
        429
    );
    for path in [
        "/api/shop/register",
        "/api/orders/create",
        "/api/products/save-product",
    ] {
        let reply = hit(&app, path, "10.0.0.1").await;
        assert_ne!(reply.status.as_u16(), 429, "{path}");
    }
}

#[tokio::test]
async fn routes_without_limiter_are_never_limited() {
    let app = dev_app();
    for _ in 0..60 {
        let reply = hit(&app, "/api/otra-ruta", "10.0.0.1").await;
        assert_eq!(reply.status.as_u16(), 404);
        assert!(reply.headers.get("ratelimit-limit").is_none());
    }
}

#[tokio::test]
async fn with_trust_proxy_zero_x_forwarded_for_does_not_dodge_the_limit() {
    let app = dev_app();
    for i in 0..30 {
        let reply = call(
            &app,
            Rq::post("/api/admin/login")
                .ip("10.0.0.1")
                .header("x-forwarded-for", &format!("9.9.9.{i}")),
        )
        .await;
        assert_ne!(reply.status.as_u16(), 429);
    }
    let reply = call(
        &app,
        Rq::post("/api/admin/login")
            .ip("10.0.0.1")
            .header("x-forwarded-for", "8.8.8.8"),
    )
    .await;
    assert_limited(&reply, AUTH_MESSAGE);
}

#[tokio::test]
async fn with_trust_proxy_zero_x_forwarded_for_does_not_join_another_clients_counter() {
    let app = dev_app();
    hit_n(&app, "/api/admin/login", "10.0.0.1", 30).await;
    let reply = call(
        &app,
        Rq::post("/api/admin/login")
            .ip("10.0.0.2")
            .header("x-forwarded-for", "10.0.0.1"),
    )
    .await;
    assert_ne!(reply.status.as_u16(), 429);
}

#[tokio::test]
async fn with_trust_proxy_one_the_last_forwarded_ip_is_counted() {
    let app = proxied_app(1);
    for i in 0..30 {
        let reply = call(
            &app,
            Rq::post("/api/admin/login")
                .ip("10.0.0.1")
                .header("x-forwarded-for", &format!("9.9.9.{i}, 2.2.2.2")),
        )
        .await;
        assert_ne!(reply.status.as_u16(), 429);
    }
    let blocked = call(
        &app,
        Rq::post("/api/admin/login")
            .ip("10.0.0.1")
            .header("x-forwarded-for", "7.7.7.7, 2.2.2.2"),
    )
    .await;
    assert_limited(&blocked, AUTH_MESSAGE);
}

#[tokio::test]
async fn with_trust_proxy_one_another_last_ip_has_its_own_counter() {
    let app = proxied_app(1);
    for _ in 0..30 {
        call(
            &app,
            Rq::post("/api/admin/login")
                .ip("10.0.0.1")
                .header("x-forwarded-for", "9.9.9.9, 2.2.2.2"),
        )
        .await;
    }
    let other = call(
        &app,
        Rq::post("/api/admin/login")
            .ip("10.0.0.1")
            .header("x-forwarded-for", "9.9.9.9, 3.3.3.3"),
    )
    .await;
    assert_ne!(other.status.as_u16(), 429);
    assert_eq!(other.header("ratelimit-remaining"), Some("29"));
}

#[tokio::test]
async fn with_trust_proxy_one_counter_follows_the_forwarded_ip_not_the_socket() {
    let app = proxied_app(1);
    for i in 0..30 {
        call(
            &app,
            Rq::post("/api/admin/login")
                .ip(&format!("10.0.1.{i}"))
                .header("x-forwarded-for", "2.2.2.2"),
        )
        .await;
    }
    let reply = call(
        &app,
        Rq::post("/api/admin/login")
            .ip("10.0.9.9")
            .header("x-forwarded-for", "2.2.2.2"),
    )
    .await;
    assert_limited(&reply, AUTH_MESSAGE);
}

#[tokio::test]
async fn with_trust_proxy_two_the_second_ip_from_the_right_is_counted() {
    let app = proxied_app(2);
    for i in 0..30 {
        call(
            &app,
            Rq::post("/api/admin/login")
                .ip("10.0.0.1")
                .header("x-forwarded-for", &format!("9.9.9.{i}, 2.2.2.2, 3.3.3.{i}")),
        )
        .await;
    }
    let blocked = call(
        &app,
        Rq::post("/api/admin/login")
            .ip("10.0.0.1")
            .header("x-forwarded-for", "1.1.1.1, 2.2.2.2, 4.4.4.4"),
    )
    .await;
    assert_limited(&blocked, AUTH_MESSAGE);
    let free = call(
        &app,
        Rq::post("/api/admin/login")
            .ip("10.0.0.1")
            .header("x-forwarded-for", "1.1.1.1, 5.5.5.5, 3.3.3.1"),
    )
    .await;
    assert_ne!(free.status.as_u16(), 429);
}

#[tokio::test]
async fn requests_without_connect_info_share_the_unknown_bucket() {
    let app = dev_app();
    for _ in 0..30 {
        let reply = call(&app, Rq::post("/api/admin/login").no_connect_info()).await;
        assert_ne!(reply.status.as_u16(), 429);
    }
    let reply = call(&app, Rq::post("/api/admin/login").no_connect_info()).await;
    assert_limited(&reply, AUTH_MESSAGE);
    let known = hit(&app, "/api/admin/login", "10.0.0.1").await;
    assert_ne!(known.status.as_u16(), 429);
}

#[rstest]
#[case("/API/ADMIN/LOGIN")]
#[case("/api/admin/login/")]
#[case("/api/admin/login/extra")]
#[tokio::test]
async fn limiter_matches_the_route_prefix_case_insensitively(#[case] variant: &str) {
    let app = dev_app();
    hit_n(&app, variant, "10.0.0.1", 30).await;
    let reply = hit(&app, "/api/admin/login", "10.0.0.1").await;
    assert_limited(&reply, AUTH_MESSAGE);
}

#[tokio::test]
async fn similar_prefix_without_a_slash_boundary_is_not_limited() {
    let app = dev_app();
    for _ in 0..40 {
        let reply = hit(&app, "/api/admin/loginx", "10.0.0.1").await;
        assert_eq!(reply.status.as_u16(), 404);
        assert!(reply.headers.get("ratelimit-limit").is_none());
    }
}

#[tokio::test]
async fn ipv6_clients_in_the_same_56_bit_prefix_share_a_counter() {
    let app = dev_app();
    for i in 0..30 {
        let reply = call(
            &app,
            Rq::post("/api/admin/login").ip(&format!("[2001:db8:0:ab{:02x}::1]", i)),
        )
        .await;
        assert_ne!(reply.status.as_u16(), 429);
    }
    let reply = call(
        &app,
        Rq::post("/api/admin/login").ip("[2001:db8:0:abff::9]"),
    )
    .await;
    assert_limited(&reply, AUTH_MESSAGE);
    let other = call(
        &app,
        Rq::post("/api/admin/login").ip("[2001:db8:0:ac00::9]"),
    )
    .await;
    assert_ne!(other.status.as_u16(), 429);
}

#[tokio::test]
async fn ipv4_mapped_ipv6_counts_as_the_ipv4_address() {
    let app = dev_app();
    for _ in 0..30 {
        call(&app, Rq::post("/api/admin/login").ip("[::ffff:10.0.0.5]")).await;
    }
    let reply = hit(&app, "/api/admin/login", "10.0.0.5").await;
    assert_limited(&reply, AUTH_MESSAGE);
}

#[tokio::test]
async fn unparsable_forwarded_ip_falls_back_to_the_socket_ip() {
    let app = proxied_app(1);
    for _ in 0..30 {
        call(
            &app,
            Rq::post("/api/admin/login")
                .ip("10.0.0.1")
                .header("x-forwarded-for", "no-es-una-ip"),
        )
        .await;
    }
    let reply = hit(&app, "/api/admin/login", "10.0.0.1").await;
    assert_limited(&reply, AUTH_MESSAGE);
}
