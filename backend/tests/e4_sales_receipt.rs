mod common;

use common::e1::*;
use common::e3::*;
use common::e4::*;
use common::*;
use serde_json::json;
use sqlx::PgPool;

const NOT_FOUND: &str = "Comprobante no encontrado";

fn receipt_uri(sale: &str) -> String {
    format!("/api/sales/{sale}/receipt")
}

#[sqlx::test(migrations = "./migrations")]
async fn the_receipt_of_the_sale_order_comes_as_a_signed_url_valid_for_an_hour(pool: PgPool) {
    let w = world(pool).await;
    day_sale(&w.h.pool, "s1", 0, "10:00:00.000", "WEB", "10").await;
    day_sale(&w.h.pool, "s2", 0, "11:00:00.000", "WEB", "10").await;
    order(
        &w.h.pool,
        "o1",
        Some("s1"),
        None,
        Some("o1/comprobante.png"),
    )
    .await;
    order(
        &w.h.pool,
        "o2",
        Some("s2"),
        None,
        Some("o2/otro recibo.pdf"),
    )
    .await;
    for (sale, path) in [("s1", "o1/comprobante.png"), ("s2", "o2/otro recibo.pdf")] {
        let reply = w.get(&receipt_uri(sale)).await;
        assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
        let body = reply.json();
        assert_eq!(keys_of(&body), sorted(&["success", "url"]));
        assert_eq!(body["success"], json!(true));
        let url = body["url"].as_str().unwrap();
        assert!(url.starts_with("http://storage.test/signed/"), "{url}");
        assert!(url.contains(path), "{url}");
        assert!(url.ends_with("expires=3600"), "{url}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_sale_without_a_receipt_is_not_found(pool: PgPool) {
    let w = world(pool).await;
    day_sale(&w.h.pool, "bare", 0, "09:00:00.000", "WEB", "10").await;
    day_sale(&w.h.pool, "nopath", 0, "10:00:00.000", "WEB", "10").await;
    day_sale(&w.h.pool, "empty", 0, "11:00:00.000", "WEB", "10").await;
    day_sale(&w.h.pool, "other", 0, "12:00:00.000", "WEB", "10").await;
    order(&w.h.pool, "o1", Some("nopath"), None, None).await;
    order(&w.h.pool, "o2", Some("empty"), None, Some("")).await;
    order(&w.h.pool, "o3", None, None, Some("suelto/recibo.png")).await;
    order(&w.h.pool, "o4", Some("other"), None, Some("o4/recibo.png")).await;
    for sale in ["bare", "nopath", "empty", "ghost", "o4"] {
        let reply = w.get(&receipt_uri(sale)).await;
        assert_app_error(&reply, 404, "receipt_not_found", NOT_FOUND);
    }
    let reply = w.get(&receipt_uri("other")).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
}

#[sqlx::test(migrations = "./migrations")]
async fn a_failing_storage_answers_500_signed_url_failed(pool: PgPool) {
    let h = Harness::with_storage(dev_config(), pool, MemStorage::failing());
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    day_sale(&h.pool, "s1", 0, "10:00:00.000", "WEB", "10").await;
    order(&h.pool, "o1", Some("s1"), None, Some("o1/comprobante.png")).await;
    let reply = h.authed("GET", &receipt_uri("s1"), &admin.token).await;
    assert_app_error(
        &reply,
        500,
        "signed_url_failed",
        "Error al generar la URL firmada",
    );
    assert!(reply.json().get("url").is_none());
}

#[sqlx::test(migrations = "./migrations")]
async fn in_production_the_signing_failure_message_is_hidden(pool: PgPool) {
    let h = Harness::with_storage(prod_config(), pool, MemStorage::failing());
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    day_sale(&h.pool, "s1", 0, "10:00:00.000", "WEB", "10").await;
    order(&h.pool, "o1", Some("s1"), None, Some("o1/comprobante.png")).await;
    let reply = h.authed("GET", &receipt_uri("s1"), &admin.token).await;
    assert_app_error(
        &reply,
        500,
        "signed_url_failed",
        "Error en el procesamiento",
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn the_receipt_route_only_reads(pool: PgPool) {
    let w = world(pool).await;
    day_sale(&w.h.pool, "s1", 0, "10:00:00.000", "WEB", "10").await;
    order(
        &w.h.pool,
        "o1",
        Some("s1"),
        None,
        Some("o1/comprobante.png"),
    )
    .await;
    let before = sale_row(&w.h.pool, "s1").await;
    w.get(&receipt_uri("s1")).await;
    assert_eq!(sale_row(&w.h.pool, "s1").await, before);
    assert_eq!(order_sale_id(&w.h.pool, "o1").await, Some("s1".to_string()));
    assert!(w.h.storage.keys().is_empty());
}
