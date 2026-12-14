mod common;

use common::e1::*;
use common::e2::*;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;

const MERGE: &str = "/api/cart/merge";

struct World {
    h: Harness,
    u: Cart,
}

async fn world(pool: PgPool) -> World {
    let h = Harness::new(pool);
    let u = cart_users(&h.pool).await;
    World { h, u }
}

impl World {
    async fn merge(&self, token: &str, items: Value) -> Reply {
        self.h
            .authed_json("POST", MERGE, token, &json!({ "items": items }))
            .await
    }

    async fn merge_raw(&self, token: &str, raw: &str) -> Reply {
        self.h
            .send(authed("POST", MERGE, token).json_body(raw))
            .await
    }

    async fn reset(&self) {
        sqlx::query(r#"DELETE FROM "Cart""#)
            .execute(&self.h.pool)
            .await
            .unwrap();
    }

    async fn ana_cart(&self) -> i32 {
        make_cart(&self.h.pool, self.u.ana.id, "0.00").await
    }
}

fn pq(pairs: &[(&str, i32)]) -> Vec<(String, i32)> {
    pairs.iter().map(|(p, q)| (p.to_string(), *q)).collect()
}

#[sqlx::test(migrations = "./migrations")]
async fn merge_creates_the_lines_in_a_new_cart_and_answers_the_total(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "1500.00", 10).await;
    product(&w.h.pool, "p2", "10.50", 10).await;
    let red = opts(&[("Color", "Rojo")]);
    let reply = w
        .merge(
            &w.u.ana.token,
            json!([
                {"product_id": "p1", "quantity": 2},
                {"product_id": "p2", "quantity": 3, "options": red},
            ]),
        )
        .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert_eq!(reply.json(), json!({"ok": true, "total": 3031.5}));
    let stored = lines(&w.h.pool, w.u.ana.id).await;
    assert_eq!(stored.len(), 2);
    let p1 = stored.iter().find(|l| l.product_id == "p1").unwrap();
    let p2 = stored.iter().find(|l| l.product_id == "p2").unwrap();
    assert_eq!(
        (p1.quantity, p1.price_has_changed, p1.options.clone()),
        (2, false, json!([]))
    );
    assert_eq!(
        (p2.quantity, p2.price_has_changed, p2.options.clone()),
        (3, false, red)
    );
    assert!(stored.iter().all(|l| looks_like_cuid(&json!(l.id))));
    assert_eq!(cart_total(&w.h.pool, w.u.ana.id).await.unwrap(), "3031.50");
    assert_total_consistent(&w.h.pool, w.u.ana.id).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn merge_replaces_the_quantity_of_the_matching_line_instead_of_adding(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 50).await;
    product(&w.h.pool, "p3", "1.00", 50).await;
    let cid = w.ana_cart().await;
    let ab = opts(&[("A", "1"), ("B", "2")]);
    let ba = opts(&[("B", "2"), ("A", "1")]);
    put_line(&w.h.pool, "l1", cid, "p1", 5, false, json!([])).await;
    put_line(&w.h.pool, "l2", cid, "p1", 4, false, ab.clone()).await;
    put_line(&w.h.pool, "l3", cid, "p3", 7, false, json!([])).await;
    let reply = w
        .merge(
            &w.u.ana.token,
            json!([
                {"product_id": "p1", "quantity": 2},
                {"product_id": "p1", "quantity": 9, "options": ba},
                {"product_id": "p1", "quantity": 3, "options": opts(&[("A", "1")])},
            ]),
        )
        .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let stored = lines(&w.h.pool, w.u.ana.id).await;
    assert_eq!(stored.len(), 4);
    let by_id = |id: &str| stored.iter().find(|l| l.id == id).unwrap();
    assert_eq!(by_id("l1").quantity, 2);
    assert_eq!(by_id("l2").quantity, 9);
    assert_eq!(by_id("l2").options, ab);
    assert_eq!(by_id("l3").quantity, 7);
    let created: Vec<&Line> = stored.iter().filter(|l| !l.id.starts_with('l')).collect();
    assert_eq!(created.len(), 1);
    assert_eq!(created[0].quantity, 3);
    assert_eq!(created[0].options, opts(&[("A", "1")]));
    assert_eq!(reply.json()["total"], json!(147));
    assert_eq!(cart_total(&w.h.pool, w.u.ana.id).await.unwrap(), "147.00");
    assert_total_consistent(&w.h.pool, w.u.ana.id).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn merge_skips_unavailable_products_without_error_and_keeps_going(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 10).await;
    product(&w.h.pool, "p2", "2.00", 10).await;
    product_with(&w.h.pool, "off", "10.00", 5, "active", false).await;
    product_with(&w.h.pool, "inactive", "10.00", 5, "inactive", true).await;
    product_with(&w.h.pool, "draft", "10.00", 5, "draft", true).await;
    product_with(&w.h.pool, "out", "10.00", 5, "out_stock", true).await;
    product_with(&w.h.pool, "gone", "10.00", 5, "deleted", true).await;
    let reply = w
        .merge(
            &w.u.ana.token,
            json!([
                {"product_id": "no-existe", "quantity": 1},
                {"product_id": "p1", "quantity": 1},
                {"product_id": "off", "quantity": 1},
                {"product_id": "inactive", "quantity": 1},
                {"quantity": 1},
                {"product_id": "draft", "quantity": 1},
                {"product_id": "out", "quantity": 1},
                {"product_id": "gone", "quantity": 1},
                {"product_id": "p2", "quantity": 3},
            ]),
        )
        .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert_eq!(reply.json(), json!({"ok": true, "total": 16}));
    let mut found = qty_of(&w.h.pool, w.u.ana.id).await;
    found.sort();
    assert_eq!(found, pq(&[("p1", 1), ("p2", 3)]));
}

#[sqlx::test(migrations = "./migrations")]
async fn merge_with_everything_skipped_still_answers_ok_and_leaves_other_lines_alone(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p3", "4.00", 10).await;
    let cid = w.ana_cart().await;
    put_line(&w.h.pool, "l3", cid, "p3", 2, false, json!([])).await;
    let reply = w
        .merge(
            &w.u.ana.token,
            json!([{"product_id": "no-existe", "quantity": 1}]),
        )
        .await;
    assert_eq!(reply.json(), json!({"ok": true, "total": 8}));
    assert_eq!(qty_of(&w.h.pool, w.u.ana.id).await, pq(&[("p3", 2)]));
    assert_eq!(cart_total(&w.h.pool, w.u.ana.id).await.unwrap(), "8.00");

    let empty = world_without_cart(&w).await;
    assert_eq!(empty.json(), json!({"ok": true, "total": 0}));
}

async fn world_without_cart(w: &World) -> Reply {
    w.merge(
        &w.u.beto.token,
        json!([{"product_id": "no-existe", "quantity": 1}]),
    )
    .await
}

#[sqlx::test(migrations = "./migrations")]
async fn merge_skips_items_over_stock_comparing_only_the_incoming_quantity(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 5).await;
    product(&w.h.pool, "p2", "1.00", 5).await;
    let cid = w.ana_cart().await;
    put_line(&w.h.pool, "l1", cid, "p1", 3, false, json!([])).await;
    let skipped = w
        .merge(
            &w.u.ana.token,
            json!([
                {"product_id": "p1", "quantity": 6},
                {"product_id": "p2", "quantity": 6},
            ]),
        )
        .await;
    assert_eq!(skipped.status.as_u16(), 200, "{}", skipped.text());
    assert_eq!(qty_of(&w.h.pool, w.u.ana.id).await, pq(&[("p1", 3)]));
    assert_eq!(skipped.json()["total"], json!(30));

    let replaced = w
        .merge(&w.u.ana.token, json!([{"product_id": "p1", "quantity": 4}]))
        .await;
    assert_eq!(qty_of(&w.h.pool, w.u.ana.id).await, pq(&[("p1", 4)]));
    assert_eq!(replaced.json()["total"], json!(40));

    let exact = w
        .merge(
            &w.u.ana.token,
            json!([{"product_id": "p1", "quantity": 5}, {"product_id": "p2", "quantity": 5}]),
        )
        .await;
    let mut found = qty_of(&w.h.pool, w.u.ana.id).await;
    found.sort();
    assert_eq!(found, pq(&[("p1", 5), ("p2", 5)]));
    assert_eq!(exact.json()["total"], json!(55));
    assert_eq!(cart_total(&w.h.pool, w.u.ana.id).await.unwrap(), "55.00");
}

#[sqlx::test(migrations = "./migrations")]
async fn merge_flags_price_has_changed_when_the_sent_price_differs_and_never_clears_it(
    pool: PgPool,
) {
    let w = world(pool).await;
    product(&w.h.pool, "big", "1500.00", 10).await;
    product(&w.h.pool, "small", "10.50", 10).await;
    let cases: [(&str, Option<bool>, &str, bool); 20] = [
        ("big", None, "", false),
        ("big", None, r#","price":1500"#, false),
        ("big", None, r#","price":1500.0"#, false),
        ("big", None, r#","price":1000"#, true),
        ("big", None, r#","price":1500.01"#, true),
        ("big", None, r#","price":1499.99"#, true),
        ("big", None, r#","price":0"#, true),
        ("big", None, r#","price":"1000""#, false),
        ("big", None, r#","price":null"#, false),
        ("big", Some(false), r#","price":1000"#, true),
        ("big", Some(false), r#","price":1500"#, false),
        ("big", Some(false), "", false),
        ("big", Some(true), r#","price":1500"#, true),
        ("big", Some(true), "", true),
        ("big", Some(true), r#","price":1000"#, true),
        ("big", Some(true), r#","price":"x""#, true),
        ("small", None, r#","price":10.5"#, false),
        ("small", None, r#","price":10.50"#, false),
        ("small", None, r#","price":10.51"#, true),
        ("small", Some(true), r#","price":10.5"#, true),
    ];
    for (product_id, existing, price, expected) in cases {
        w.reset().await;
        let cid = w.ana_cart().await;
        if let Some(flag) = existing {
            put_line(&w.h.pool, "l1", cid, product_id, 1, flag, json!([])).await;
        }
        let raw = format!(r#"{{"items":[{{"product_id":"{product_id}","quantity":2{price}}}]}}"#);
        let reply = w.merge_raw(&w.u.ana.token, &raw).await;
        assert_eq!(reply.status.as_u16(), 200, "{raw}: {}", reply.text());
        let stored = lines(&w.h.pool, w.u.ana.id).await;
        assert_eq!(stored.len(), 1, "{raw}");
        assert_eq!(stored[0].quantity, 2, "{raw}");
        assert_eq!(
            stored[0].price_has_changed, expected,
            "{product_id} {existing:?} {raw}"
        );
        assert_total_consistent(&w.h.pool, w.u.ana.id).await;
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn merge_prices_the_cart_with_the_database_price_not_the_one_sent(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "big", "1500.00", 10).await;
    let reply = w
        .merge(
            &w.u.ana.token,
            json!([{"product_id": "big", "quantity": 2, "price": 1}]),
        )
        .await;
    assert_eq!(reply.json(), json!({"ok": true, "total": 3000}));
    assert_eq!(cart_total(&w.h.pool, w.u.ana.id).await.unwrap(), "3000.00");
}

#[sqlx::test(migrations = "./migrations")]
async fn merge_quantity_defaults_to_1_when_missing_zero_or_not_a_number(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 100).await;
    let cases: [(&str, i32); 10] = [
        (r#"{"product_id":"p1"}"#, 1),
        (r#"{"product_id":"p1","quantity":null}"#, 1),
        (r#"{"product_id":"p1","quantity":0}"#, 1),
        (r#"{"product_id":"p1","quantity":"abc"}"#, 1),
        (r#"{"product_id":"p1","quantity":""}"#, 1),
        (r#"{"product_id":"p1","quantity":1}"#, 1),
        (r#"{"product_id":"p1","quantity":"4"}"#, 4),
        (r#"{"product_id":"p1","quantity":6.0}"#, 6),
        (r#"{"product_id":"p1","quantity":8}"#, 8),
        (r#"{"product_id":"p1","quantity":100}"#, 100),
    ];
    for (item, expected) in cases {
        w.reset().await;
        let raw = format!(r#"{{"items":[{item}]}}"#);
        let reply = w.merge_raw(&w.u.ana.token, &raw).await;
        assert_eq!(reply.status.as_u16(), 200, "{raw}: {}", reply.text());
        assert_eq!(
            qty_of(&w.h.pool, w.u.ana.id).await,
            pq(&[("p1", expected)]),
            "{raw}"
        );
        assert_eq!(reply.json()["total"], json!(expected * 10), "{raw}");
        assert_total_consistent(&w.h.pool, w.u.ana.id).await;
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn merge_with_a_negative_quantity_removes_the_existing_line_and_creates_nothing_new(
    pool: PgPool,
) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 100).await;
    product(&w.h.pool, "p2", "5.00", 100).await;
    let cid = w.ana_cart().await;
    put_line(&w.h.pool, "l1", cid, "p1", 3, false, json!([])).await;
    put_line(&w.h.pool, "l2", cid, "p2", 2, false, json!([])).await;
    let reply = w
        .merge(
            &w.u.ana.token,
            json!([
                {"product_id": "p1", "quantity": -2},
                {"product_id": "p1", "quantity": -1, "options": opts(&[("Talle", "M")])},
            ]),
        )
        .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert_eq!(qty_of(&w.h.pool, w.u.ana.id).await, pq(&[("p2", 2)]));
    assert_eq!(reply.json()["total"], json!(10));
    assert_eq!(cart_total(&w.h.pool, w.u.ana.id).await.unwrap(), "10.00");
}

#[sqlx::test(migrations = "./migrations")]
async fn merge_with_a_fractional_quantity_is_a_database_validation_error_and_changes_nothing(
    pool: PgPool,
) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 100).await;
    product(&w.h.pool, "p2", "5.00", 100).await;
    let cid = w.ana_cart().await;
    put_line(&w.h.pool, "l1", cid, "p1", 3, false, json!([])).await;
    set_cart_total(&w.h.pool, cid, "30.00").await;
    for raw in [
        r#"{"items":[{"product_id":"p1","quantity":1.5}]}"#,
        r#"{"items":[{"product_id":"p2","quantity":1.5}]}"#,
        r#"{"items":[{"product_id":"p2","quantity":"2.5"}]}"#,
        r#"{"items":[{"product_id":"p1","quantity":0.25}]}"#,
    ] {
        let reply = w.merge_raw(&w.u.ana.token, raw).await;
        assert_app_error(
            &reply,
            400,
            "database_validation_error",
            DB_VALIDATION_MESSAGE,
        );
        assert_eq!(
            qty_of(&w.h.pool, w.u.ana.id).await,
            pq(&[("p1", 3)]),
            "{raw}"
        );
        assert_eq!(cart_total(&w.h.pool, w.u.ana.id).await.unwrap(), "30.00");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn merge_without_a_non_empty_items_array_is_missing_fields(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 100).await;
    let bodies = [
        r#"{}"#,
        r#"{"items":[]}"#,
        r#"{"items":"p1"}"#,
        r#"{"items":{}}"#,
        r#"{"items":{"product_id":"p1"}}"#,
        r#"{"items":null}"#,
        r#"{"items":5}"#,
        r#"{"item":[{"product_id":"p1"}]}"#,
        r#"[]"#,
    ];
    for raw in bodies {
        let reply = w.merge_raw(&w.u.ana.token, raw).await;
        assert_missing_fields(&reply, &["items"]);
    }
    let bare = w.h.authed("POST", MERGE, &w.u.ana.token).await;
    assert_missing_fields(&bare, &["items"]);
    assert_eq!(line_count(&w.h.pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn merge_applies_repeated_items_in_order_so_the_last_quantity_wins(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 100).await;
    let reply = w
        .merge(
            &w.u.ana.token,
            json!([
                {"product_id": "p1", "quantity": 2},
                {"product_id": "p1", "quantity": 4},
                {"product_id": "p1", "quantity": 1, "options": opts(&[("Talle", "S")])},
                {"product_id": "p1", "quantity": 6, "options": opts(&[("Talle", "S")])},
            ]),
        )
        .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let stored = lines(&w.h.pool, w.u.ana.id).await;
    assert_eq!(stored.len(), 2);
    let mut found: Vec<i32> = stored.iter().map(|l| l.quantity).collect();
    found.sort();
    assert_eq!(found, [4, 6]);
    assert_eq!(reply.json()["total"], json!(100));
}

#[sqlx::test(migrations = "./migrations")]
async fn merge_stores_options_as_sent_and_defaults_to_an_empty_array(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 100).await;
    let cases: [(&str, Value); 6] = [
        (r#"{"product_id":"p1"}"#, json!([])),
        (r#"{"product_id":"p1","options":null}"#, json!([])),
        (r#"{"product_id":"p1","options":""}"#, json!([])),
        (r#"{"product_id":"p1","options":false}"#, json!([])),
        (
            r#"{"product_id":"p1","options":{"k":"v"}}"#,
            json!({"k": "v"}),
        ),
        (
            r#"{"product_id":"p1","options":[{"name":"Color","value":"Verde"}]}"#,
            opts(&[("Color", "Verde")]),
        ),
    ];
    for (item, expected) in cases {
        w.reset().await;
        let raw = format!(r#"{{"items":[{item}]}}"#);
        let reply = w.merge_raw(&w.u.ana.token, &raw).await;
        assert_eq!(reply.status.as_u16(), 200, "{raw}: {}", reply.text());
        let stored = lines(&w.h.pool, w.u.ana.id).await;
        assert_eq!(stored[0].options, expected, "{raw}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn merge_only_touches_the_cart_of_the_token_user(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 100).await;
    let beto = make_cart(&w.h.pool, w.u.beto.id, "50.00").await;
    put_line(&w.h.pool, "lb", beto, "p1", 5, false, json!([])).await;
    let reply = w
        .merge(&w.u.ana.token, json!([{"product_id": "p1", "quantity": 1}]))
        .await;
    assert_eq!(reply.json()["total"], json!(10));
    assert_eq!(qty_of(&w.h.pool, w.u.beto.id).await, pq(&[("p1", 5)]));
    assert_eq!(cart_total(&w.h.pool, w.u.beto.id).await.unwrap(), "50.00");
    assert_eq!(qty_of(&w.h.pool, w.u.ana.id).await, pq(&[("p1", 1)]));
}

#[sqlx::test(migrations = "./migrations")]
async fn merge_after_login_flow_is_idempotent_for_the_same_items(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 100).await;
    let items = json!([{"product_id": "p1", "quantity": 3, "price": 10}]);
    for _ in 0..3 {
        let reply = w.merge(&w.u.ana.token, items.clone()).await;
        assert_eq!(reply.json(), json!({"ok": true, "total": 30}));
    }
    let stored = lines(&w.h.pool, w.u.ana.id).await;
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].quantity, 3);
    assert!(!stored[0].price_has_changed);
}
