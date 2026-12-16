mod common;

use common::e3::*;
use common::e4::{SaleSeed, seed_sale};
use common::e5::{OrderSeed, seed_order};
use common::e7::{P, assert_product_shape, ids, set_deleted, stored};
use serde_json::{Value, json};
use sqlx::PgPool;

const BEST: &str = "/api/products/public/best-sellers";
const SELECTION: &str = "/api/products/public/selection";

async fn add(pool: &PgPool, id: &str, minute: i32) {
    let mut p = P::new(id, minute);
    p.images = json!(["products/x.png"]);
    common::e7::product(pool, p).await;
}

async fn add_with(pool: &PgPool, id: &str, minute: i32, state: &str, stock: i32, active: bool) {
    let mut p = P::new(id, minute);
    p.state = state;
    p.stock = stock;
    p.is_active = active;
    common::e7::product(pool, p).await;
}

async fn sell(pool: &PgPool, sale: &str, source: &str, days_ago: i32, lines: Value) {
    let created = format!("now() - interval '{days_ago} days'");
    seed_sale(
        pool,
        &SaleSeed {
            source,
            created_at: &created,
            items: lines,
            ..SaleSeed::new(sale, &created)
        },
    )
    .await;
}

fn line(product: &str, quantity: i64) -> Value {
    json!({"id": product, "quantity": quantity})
}

async fn best(w: &World, query: &str) -> Vec<String> {
    let reply = w.anonymous(&format!("{BEST}{query}")).await;
    assert_eq!(reply.status.as_u16(), 200, "{query}: {}", reply.text());
    let body = reply.json();
    assert_eq!(keys_of(&body), sorted(&["ok", "products"]));
    assert_eq!(body["ok"], json!(true));
    ids(&body["products"])
}

async fn link_order(pool: &PgPool, order: &str, sale: &str, status: &str) {
    let mut seed = OrderSeed::new(order, "2025-03-04T10:00:00.000Z");
    seed.sale_id = Some(sale);
    seed.status = status;
    seed_order(pool, &seed).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn products_are_ranked_by_units_summing_web_and_caja_sales(pool: PgPool) {
    let w = world(pool).await;
    for (n, id) in ["p1", "p2", "p3", "p4"].into_iter().enumerate() {
        add(&w.h.pool, id, n as i32).await;
    }
    sell(
        &w.h.pool,
        "s1",
        "WEB",
        1,
        json!([line("p1", 3), line("p2", 1)]),
    )
    .await;
    sell(&w.h.pool, "s2", "CAJA", 2, json!([line("p1", 4)])).await;
    sell(&w.h.pool, "s3", "CAJA", 3, json!([line("p3", 6)])).await;
    sell(
        &w.h.pool,
        "s4",
        "WEB",
        4,
        json!([line("p2", 2), line("p2", 1)]),
    )
    .await;
    assert_eq!(best(&w, "").await, ["p1", "p3", "p2"]);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_tie_goes_to_the_newest_product_and_then_to_the_lowest_id(pool: PgPool) {
    let w = world(pool).await;
    for (id, minute) in [("a", 1), ("b", 2), ("d", 3), ("c", 3)] {
        add(&w.h.pool, id, minute).await;
        sell(&w.h.pool, &format!("s{id}"), "WEB", 1, json!([line(id, 2)])).await;
    }
    assert_eq!(best(&w, "").await, ["c", "d", "b", "a"]);
}

#[sqlx::test(migrations = "./migrations")]
async fn only_the_last_90_days_count(pool: PgPool) {
    let w = world(pool).await;
    for (n, id) in ["p1", "p2", "p3"].into_iter().enumerate() {
        add(&w.h.pool, id, n as i32).await;
    }
    sell(
        &w.h.pool,
        "old1",
        "WEB",
        91,
        json!([line("p1", 100), line("p3", 100)]),
    )
    .await;
    sell(&w.h.pool, "new1", "WEB", 1, json!([line("p1", 1)])).await;
    sell(&w.h.pool, "edge", "CAJA", 89, json!([line("p2", 5)])).await;
    assert_eq!(best(&w, "").await, ["p2", "p1"]);
}

#[sqlx::test(migrations = "./migrations")]
async fn lines_without_id_and_unknown_products_are_ignored(pool: PgPool) {
    let w = world(pool).await;
    add(&w.h.pool, "p1", 1).await;
    add(&w.h.pool, "p2", 2).await;
    sell(
        &w.h.pool,
        "s1",
        "WEB",
        1,
        json!([{"quantity": 50}, {"id": null, "quantity": 40}, line("fantasma", 30), line("p1", 2)]),
    )
    .await;
    sell(&w.h.pool, "s2", "CAJA", 1, json!([line("p2", 1)])).await;
    assert_eq!(best(&w, "").await, ["p1", "p2"]);
}

#[sqlx::test(migrations = "./migrations")]
async fn sales_of_cancelled_or_refunded_orders_do_not_count(pool: PgPool) {
    let w = world(pool).await;
    for (n, id) in ["p1", "p2", "p3", "p4", "p5", "p6"].into_iter().enumerate() {
        add(&w.h.pool, id, n as i32).await;
    }
    let cases = [
        ("s1", "p1", 10, Some(("o1", "CANCELLED"))),
        ("s2", "p2", 10, Some(("o2", "REFUNDED"))),
        ("s3", "p3", 4, Some(("o3", "PAID"))),
        ("s4", "p4", 3, Some(("o4", "PENDING"))),
        ("s5", "p5", 2, Some(("o5", "DELIVERED"))),
        ("s6", "p6", 1, None),
    ];
    for (sale, product, quantity, order) in cases {
        sell(&w.h.pool, sale, "WEB", 1, json!([line(product, quantity)])).await;
        if let Some((order, status)) = order {
            link_order(&w.h.pool, order, sale, status).await;
        }
    }
    assert_eq!(best(&w, "").await, ["p3", "p4", "p5", "p6"]);
}

#[sqlx::test(migrations = "./migrations")]
async fn only_products_visible_to_the_public_are_listed(pool: PgPool) {
    let w = world(pool).await;
    add_with(&w.h.pool, "ok", 1, "active", 3, true).await;
    add_with(&w.h.pool, "draft", 2, "draft", 3, true).await;
    add_with(&w.h.pool, "inactive", 3, "inactive", 3, true).await;
    add_with(&w.h.pool, "nostock", 4, "active", 0, true).await;
    add_with(&w.h.pool, "off", 5, "active", 3, false).await;
    add_with(&w.h.pool, "gone", 6, "active", 3, true).await;
    set_deleted(&w.h.pool, "gone", 1).await;
    for id in ["ok", "draft", "inactive", "nostock", "off", "gone"] {
        let quantity = if id == "ok" { 1 } else { 9 };
        sell(
            &w.h.pool,
            &format!("s{id}"),
            "WEB",
            1,
            json!([line(id, quantity)]),
        )
        .await;
    }
    assert_eq!(best(&w, "").await, ["ok"]);
}

#[sqlx::test(migrations = "./migrations")]
async fn limit_defaults_to_8_and_is_clamped_between_1_and_8(pool: PgPool) {
    let w = world(pool).await;
    for n in 1..=10 {
        let id = format!("p{n:02}");
        add(&w.h.pool, &id, n).await;
        sell(
            &w.h.pool,
            &format!("s{n}"),
            "WEB",
            1,
            json!([line(&id, 20 - i64::from(n))]),
        )
        .await;
    }
    let all: Vec<String> = (1..=10).map(|n| format!("p{n:02}")).collect();
    for (query, count) in [
        ("", 8),
        ("?limit=8", 8),
        ("?limit=3", 3),
        ("?limit=1", 1),
        ("?limit=0", 1),
        ("?limit=-4", 1),
        ("?limit=99", 8),
        ("?limit=abc", 8),
        ("?limit=", 8),
    ] {
        assert_eq!(best(&w, query).await, all[..count], "{query}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn products_have_the_public_shape_and_no_sales_means_an_empty_list(pool: PgPool) {
    let w = world(pool).await;
    add(&w.h.pool, "p1", 1).await;
    assert!(best(&w, "").await.is_empty());
    sell(&w.h.pool, "s1", "WEB", 1, json!([line("p1", 1)])).await;
    let reply = w.anonymous(BEST).await;
    let product = &reply.json()["products"][0];
    assert_product_shape(product);
    assert_eq!(product["images"], json!([stored("products/x.png")]));
    assert_eq!(product["id"], json!("p1"));
}

#[sqlx::test(migrations = "./migrations")]
async fn the_selection_keeps_the_order_asked_and_skips_what_is_not_visible(pool: PgPool) {
    let w = world(pool).await;
    for (n, id) in ["a", "b", "c", "d"].into_iter().enumerate() {
        add(&w.h.pool, id, n as i32).await;
    }
    add_with(&w.h.pool, "draft", 9, "draft", 3, true).await;
    add_with(&w.h.pool, "nostock", 9, "active", 0, true).await;
    let cases: [(&str, Vec<&str>); 7] = [
        ("?ids=c,a,d", vec!["c", "a", "d"]),
        ("?ids=d,c,b,a", vec!["d", "c", "b", "a"]),
        ("?ids=c,zz,draft,a,nostock", vec!["c", "a"]),
        ("?ids=b", vec!["b"]),
        ("?ids=", vec![]),
        ("", vec![]),
        ("?ids=zz,yy", vec![]),
    ];
    for (query, expected) in cases {
        let reply = w.anonymous(&format!("{SELECTION}{query}")).await;
        assert_eq!(reply.status.as_u16(), 200, "{query}: {}", reply.text());
        let body = reply.json();
        assert_eq!(keys_of(&body), sorted(&["ok", "products"]), "{query}");
        assert_eq!(ids(&body["products"]), expected, "{query}");
    }
    let reply = w.anonymous(&format!("{SELECTION}?ids=a")).await;
    assert_product_shape(&reply.json()["products"][0]);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_selection_accepts_up_to_8_ids(pool: PgPool) {
    let w = world(pool).await;
    let all: Vec<String> = (1..=8).map(|n| format!("p{n}")).collect();
    for (n, id) in all.iter().enumerate() {
        add(&w.h.pool, id, n as i32).await;
    }
    let reply = w
        .anonymous(&format!("{SELECTION}?ids={}", all.join(",")))
        .await;
    assert_eq!(ids(&reply.json()["products"]), all);
}
