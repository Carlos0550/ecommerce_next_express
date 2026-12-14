mod common;

use axum::Router;
use common::e1::*;
use common::*;
use rstest::rstest;
use serde_json::json;
use sqlx::PgPool;

const AUTH_SHARED: [&str; 5] = [
    "/api/login",
    "/api/admin/password/reset/confirm",
    "/api/shop/password/reset/confirm",
    "/api/admin/password/reset",
    "/api/shop/password/reset",
];

async fn hit(app: &Router, path: &str, ip: &str) -> Reply {
    call(app, json_rq("POST", path, &json!({})).ip(ip)).await
}

async fn hit_n(app: &Router, path: &str, ip: &str, n: usize) {
    for i in 0..n {
        let reply = hit(app, path, ip).await;
        assert_ne!(
            reply.status.as_u16(),
            429,
            "{path}: pedido {} ya limitado",
            i + 1
        );
    }
}

#[rstest]
#[case("/api/login")]
#[case("/api/admin/password/reset/confirm")]
#[case("/api/shop/password/reset/confirm")]
#[tokio::test]
async fn new_auth_routes_block_the_31st_request(#[case] path: &str) {
    let app = app_with_dead_db();
    hit_n(&app, path, "10.0.0.1", 30).await;
    let reply = hit(&app, path, "10.0.0.1").await;
    assert_limited(&reply, AUTH_LIMIT_MESSAGE);
}

#[tokio::test]
async fn auth_counter_is_shared_by_login_reset_and_confirm() {
    let app = app_with_dead_db();
    for path in AUTH_SHARED {
        hit_n(&app, path, "10.0.0.1", 6).await;
    }
    for path in AUTH_SHARED {
        let reply = hit(&app, path, "10.0.0.1").await;
        assert_limited(&reply, AUTH_LIMIT_MESSAGE);
    }
}

#[tokio::test]
async fn auth_limit_is_per_ip() {
    let app = app_with_dead_db();
    hit_n(&app, "/api/login", "10.0.0.1", 30).await;
    assert_limited(
        &hit(&app, "/api/login", "10.0.0.1").await,
        AUTH_LIMIT_MESSAGE,
    );
    let other = hit(&app, "/api/login", "10.0.0.2").await;
    assert_ne!(other.status.as_u16(), 429);
}

#[rstest]
#[case("/api/register")]
#[case("/api/shop/register")]
#[tokio::test]
async fn register_routes_block_the_4th_request(#[case] path: &str) {
    let app = app_with_dead_db();
    hit_n(&app, path, "10.0.0.1", 3).await;
    let reply = hit(&app, path, "10.0.0.1").await;
    assert_limited(&reply, REGISTER_LIMIT_MESSAGE);
}

#[tokio::test]
async fn register_counter_is_shared_between_api_register_and_shop_register() {
    let app = app_with_dead_db();
    hit_n(&app, "/api/register", "10.0.0.1", 2).await;
    hit_n(&app, "/api/shop/register", "10.0.0.1", 1).await;
    assert_limited(
        &hit(&app, "/api/register", "10.0.0.1").await,
        REGISTER_LIMIT_MESSAGE,
    );
    assert_limited(
        &hit(&app, "/api/shop/register", "10.0.0.1").await,
        REGISTER_LIMIT_MESSAGE,
    );
}

#[tokio::test]
async fn register_and_auth_counters_are_independent() {
    let app = app_with_dead_db();
    hit_n(&app, "/api/register", "10.0.0.1", 3).await;
    assert_limited(
        &hit(&app, "/api/register", "10.0.0.1").await,
        REGISTER_LIMIT_MESSAGE,
    );
    let reply = hit(&app, "/api/login", "10.0.0.1").await;
    assert_ne!(reply.status.as_u16(), 429);
    hit_n(&app, "/api/login", "10.0.0.1", 29).await;
    assert_limited(
        &hit(&app, "/api/login", "10.0.0.1").await,
        AUTH_LIMIT_MESSAGE,
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn api_register_cannot_bypass_the_three_per_hour_limit(pool: PgPool) {
    let h = Harness::new(pool);
    for n in 1..=3 {
        let body = json!({"email": format!("nuevo{n}@tienda.com"), "name": "Nuevo", "password": "Clave123"});
        let reply = h.send(json_rq("POST", "/api/register", &body)).await;
        assert_eq!(reply.status.as_u16(), 200, "{n}: {}", reply.text());
    }
    let body = json!({"email": "nuevo4@tienda.com", "name": "Nuevo", "password": "Clave123"});
    let reply = h.send(json_rq("POST", "/api/register", &body)).await;
    assert_limited(&reply, REGISTER_LIMIT_MESSAGE);
    assert_eq!(user_count(&h.pool).await, 3);
    assert!(id_of(&h.pool, "nuevo4@tienda.com").await.is_none());
}

#[sqlx::test(migrations = "./migrations")]
async fn api_login_cannot_be_brute_forced_past_30_attempts(pool: PgPool) {
    let h = Harness::new(pool);
    seed_admin(&h.pool, "admin@tienda.com").await;
    for n in 0..30 {
        let reply = h
            .post(
                "/api/login",
                &json!({"email": "admin@tienda.com", "password": format!("mala{n}")}),
            )
            .await;
        assert_invalid_credentials(&reply);
    }
    let reply = h
        .post(
            "/api/login",
            &json!({"email": "admin@tienda.com", "password": ADMIN_PW}),
        )
        .await;
    assert_limited(&reply, AUTH_LIMIT_MESSAGE);
}
