mod common;

use common::e1::*;
use common::e2::product;
use common::e3::*;
use common::e4::*;
use serde_json::{Value, json};
use sqlx::PgPool;

fn routes() -> Vec<(&'static str, &'static str, Value)> {
    vec![
        ("POST", "/api/sales/save", sale_body(&["pa"])),
        ("GET", "/api/sales", json!({})),
        ("GET", "/api/sales/analytics", json!({})),
        ("GET", "/api/sales/s1/receipt", json!({})),
        ("PUT", "/api/sales/s1", put_body(&["pa"])),
        ("DELETE", "/api/sales/s1", json!({})),
    ]
}

async fn seeded(pool: PgPool) -> World {
    let w = world(pool).await;
    product(&w.h.pool, "pa", "100.00", 5).await;
    day_sale(&w.h.pool, "s1", 0, "10:00:00.000", "CAJA", "100").await;
    link(&w.h.pool, "s1", "pa").await;
    order(&w.h.pool, "o1", Some("s1"), None, Some("recibo.png")).await;
    w
}

async fn assert_untouched(w: &World) {
    assert_eq!(sale_ids(&w.h.pool).await, strs(&["s1"]));
    assert_eq!(stock_of(&w.h.pool, "pa").await, 5);
    assert_eq!(links_of(&w.h.pool, "s1").await, strs(&["pa"]));
    assert_eq!(order_sale_id(&w.h.pool, "o1").await, Some("s1".to_string()));
    let row = sale_row(&w.h.pool, "s1").await.unwrap();
    assert_eq!(row["payment_method"], json!("EFECTIVO"));
    assert_eq!(row["total_text"], json!("100.00"));
}

#[sqlx::test(migrations = "./migrations")]
async fn every_sales_route_rejects_anonymous_garbage_and_customers(pool: PgPool) {
    let w = seeded(pool).await;
    for (method, path, body) in routes() {
        let anonymous = w.h.send(json_rq(method, path, &body)).await;
        assert_auth_error(&anonymous, 401, "missing_bearer_token");
        let garbage = w.h.authed_json(method, path, "basura", &body).await;
        assert_auth_error(&garbage, 401, "invalid_token");
        let customer =
            w.h.authed_json(method, path, &w.customer.token, &body)
                .await;
        assert_auth_error(&customer, 403, "forbidden");
    }
    assert_untouched(&w).await;
    assert!(w.h.mailer.sent().is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn an_inactive_admin_is_rejected_on_every_sales_route(pool: PgPool) {
    let w = seeded(pool).await;
    set_active(&w.h.pool, w.admin.id, false).await;
    for (method, path, body) in routes() {
        let reply = w.h.authed_json(method, path, &w.admin.token, &body).await;
        assert_auth_error(&reply, 403, "account_inactive");
    }
    assert_untouched(&w).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn a_token_for_a_deleted_user_is_rejected_on_every_sales_route(pool: PgPool) {
    let w = seeded(pool).await;
    let ghost = node_token(987_654, "fantasma@tienda.com", "fantasma", "ADMIN");
    for (method, path, body) in routes() {
        let reply = w.h.authed_json(method, path, &ghost, &body).await;
        assert_auth_error(&reply, 401, "user_not_found");
    }
    assert_untouched(&w).await;
}
