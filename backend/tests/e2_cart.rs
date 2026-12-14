mod common;

use common::e1::*;
use common::e2::*;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;

const CART: &str = "/api/cart";
const ITEMS: &str = "/api/cart/items";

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
    async fn add(&self, token: &str, body: &Value) -> Reply {
        self.h.authed_json("POST", ITEMS, token, body).await
    }

    async fn patch(&self, token: &str, product: &str, body: &Value) -> Reply {
        self.h
            .authed_json("PATCH", &format!("{ITEMS}/{product}"), token, body)
            .await
    }

    async fn remove(&self, token: &str, product: &str, body: &Value) -> Reply {
        self.h
            .authed_json("DELETE", &format!("{ITEMS}/{product}"), token, body)
            .await
    }

    async fn clear_lines(&self) {
        sqlx::query(r#"DELETE FROM "OrderItems""#)
            .execute(&self.h.pool)
            .await
            .unwrap();
    }

    async fn ana_cart(&self, total: &str) -> i32 {
        make_cart(&self.h.pool, self.u.ana.id, total).await
    }
}

async fn ensure_cart(w: &World, total: &str) -> i32 {
    match cart_id(&w.h.pool, w.u.ana.id).await {
        Some(id) => {
            set_cart_total(&w.h.pool, id, total).await;
            id
        }
        None => w.ana_cart(total).await,
    }
}

fn assert_db_validation(reply: &Reply) {
    assert_app_error(
        reply,
        400,
        "database_validation_error",
        DB_VALIDATION_MESSAGE,
    );
}

fn assert_unavailable(reply: &Reply, product_id: &str) {
    assert_app_error(reply, 400, "product_not_available", UNAVAILABLE_MESSAGE);
    assert_eq!(reply.json()["details"], json!({"productId": product_id}));
}

fn assert_not_in_cart(reply: &Reply) {
    assert_app_error(reply, 404, "cart_item_not_found", NOT_IN_CART_MESSAGE);
}

fn assert_admin_forbidden(reply: &Reply) {
    assert_app_error(reply, 403, "forbidden", ADMIN_CART_MESSAGE);
    let body = reply.json();
    let mut keys: Vec<&String> = body.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["error", "message", "ok", "requestId"]);
}

#[sqlx::test(migrations = "./migrations")]
async fn get_creates_an_empty_cart_once_and_reuses_it(pool: PgPool) {
    let w = world(pool).await;
    assert_eq!(cart_id(&w.h.pool, w.u.ana.id).await, None);
    let first = w.h.authed("GET", CART, &w.u.ana.token).await;
    assert_eq!(first.status.as_u16(), 200, "{}", first.text());
    let id = cart_id(&w.h.pool, w.u.ana.id).await.expect("cart creado");
    assert_eq!(
        first.json(),
        json!({"ok": true, "cart": {"id": id, "total": 0, "userId": w.u.ana.id, "items": []}})
    );
    let second = w.h.authed("GET", CART, &w.u.ana.token).await;
    assert_eq!(second.json(), first.json());
    assert_eq!(cart_count(&w.h.pool).await, 1);
    assert_eq!(cart_total(&w.h.pool, w.u.ana.id).await.unwrap(), "0.00");
}

#[sqlx::test(migrations = "./migrations")]
async fn get_lists_lines_by_id_with_the_product_row_without_description_and_tags(pool: PgPool) {
    let w = world(pool).await;
    category(&w.h.pool, "cat1", "Remeras").await;
    product(&w.h.pool, "p1", "1500.00", 10).await;
    product(&w.h.pool, "p2", "10.50", 4).await;
    sqlx::query(r#"UPDATE "Products" SET "categoryId" = 'cat1' WHERE id = 'p1'"#)
        .execute(&w.h.pool)
        .await
        .unwrap();
    let cid = w.ana_cart("0.00").await;
    let red = opts(&[("Color", "Rojo")]);
    put_line(&w.h.pool, "l2", cid, "p2", 3, true, red.clone()).await;
    put_line(&w.h.pool, "l1", cid, "p1", 2, false, json!([])).await;
    let reply = w.h.authed("GET", CART, &w.u.ana.token).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let mut p1 = product_json("p1", "1500", 10);
    p1["categoryId"] = json!("cat1");
    let p2 = product_json("p2", "10.5", 4);
    assert_eq!(
        reply.json(),
        json!({"ok": true, "cart": {
            "id": cid,
            "total": 3031.5,
            "userId": w.u.ana.id,
            "items": [
                {"id": "l1", "productId": "p1", "quantity": 2, "price_has_changed": false,
                 "cartId": cid, "selected_options": [], "product": p1},
                {"id": "l2", "productId": "p2", "quantity": 3, "price_has_changed": true,
                 "cartId": cid, "selected_options": red, "product": p2},
            ]
        }})
    );
    let text = reply.text();
    assert!(!text.contains("Descripcion"), "{text}");
}

#[sqlx::test(migrations = "./migrations")]
async fn get_total_is_a_json_number_computed_exactly_from_price_times_quantity(pool: PgPool) {
    let w = world(pool).await;
    let cid = w.ana_cart("0.00").await;
    let cases: Vec<(Vec<(&str, i32)>, Value)> = vec![
        (vec![], json!(0)),
        (vec![("1500.00", 1)], json!(1500)),
        (vec![("10.50", 1)], json!(10.5)),
        (vec![("0.10", 3)], json!(0.3)),
        (vec![("0.10", 1), ("0.20", 1)], json!(0.3)),
        (vec![("19.99", 3)], json!(59.97)),
        (vec![("1500.00", 2), ("10.50", 3)], json!(3031.5)),
        (vec![("99999999.99", 1)], json!(99999999.99)),
        (vec![("0.00", 5)], json!(0)),
        (vec![("33.33", 3)], json!(99.99)),
    ];
    for (n, (items, expected)) in cases.into_iter().enumerate() {
        w.clear_lines().await;
        for (i, (price, qty)) in items.iter().enumerate() {
            let pid = format!("t{n}_{i}");
            product(&w.h.pool, &pid, price, 1000).await;
            put_line(
                &w.h.pool,
                &format!("l{n}_{i}"),
                cid,
                &pid,
                *qty,
                false,
                json!([]),
            )
            .await;
        }
        let reply = w.h.authed("GET", CART, &w.u.ana.token).await;
        assert_eq!(reply.status.as_u16(), 200, "{items:?}: {}", reply.text());
        let total = &reply.json()["cart"]["total"];
        assert!(total.is_number(), "{items:?}: {total}");
        assert_eq!(total, &expected, "{items:?}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn get_keeps_lines_of_products_that_are_no_longer_sellable(pool: PgPool) {
    let w = world(pool).await;
    product_with(&w.h.pool, "p1", "100.00", 0, "out_stock", false).await;
    let cid = w.ana_cart("100.00").await;
    put_line(&w.h.pool, "l1", cid, "p1", 1, false, json!([])).await;
    let reply = w.h.authed("GET", CART, &w.u.ana.token).await;
    let cart = &reply.json()["cart"];
    assert_eq!(cart["items"].as_array().unwrap().len(), 1);
    assert_eq!(cart["items"][0]["product"]["state"], json!("out_stock"));
    assert_eq!(cart["items"][0]["product"]["is_active"], json!(false));
    assert_eq!(cart["total"], json!(100));
}

#[sqlx::test(migrations = "./migrations")]
async fn get_shows_only_the_cart_of_the_token_user(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "100.00", 10).await;
    product(&w.h.pool, "p2", "5.00", 10).await;
    let ana = w.ana_cart("100.00").await;
    let beto = make_cart(&w.h.pool, w.u.beto.id, "10.00").await;
    put_line(&w.h.pool, "la", ana, "p1", 1, false, json!([])).await;
    put_line(&w.h.pool, "lb", beto, "p2", 2, false, json!([])).await;
    let ana_cart = w.h.authed("GET", CART, &w.u.ana.token).await.json();
    let beto_cart = w.h.authed("GET", CART, &w.u.beto.token).await.json();
    assert_eq!(ana_cart["cart"]["items"][0]["productId"], json!("p1"));
    assert_eq!(ana_cart["cart"]["items"].as_array().unwrap().len(), 1);
    assert_eq!(ana_cart["cart"]["total"], json!(100));
    assert_eq!(beto_cart["cart"]["items"][0]["productId"], json!("p2"));
    assert_eq!(beto_cart["cart"]["items"].as_array().unwrap().len(), 1);
    assert_eq!(beto_cart["cart"]["total"], json!(10));
}

#[sqlx::test(migrations = "./migrations")]
async fn get_for_an_admin_is_a_fixed_answer_that_never_touches_the_database(pool: PgPool) {
    let w = world(pool).await;
    for path in [CART, "/api/cart/"] {
        let reply = w.h.authed("GET", path, &w.u.admin.token).await;
        assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
        assert_eq!(
            reply.json(),
            json!({"ok": true, "cart": {"items": [], "total": 0, "is_admin": true}})
        );
    }
    assert_eq!(cart_count(&w.h.pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn get_without_token_is_401_and_creates_nothing(pool: PgPool) {
    let w = world(pool).await;
    let reply = w.h.send(Rq::get(CART)).await;
    assert_auth_error(&reply, 401, "missing_bearer_token");
    assert_eq!(cart_count(&w.h.pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn cart_routes_answer_with_and_without_trailing_slash(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "100.00", 10).await;
    let got = w.h.authed("GET", "/api/cart/", &w.u.ana.token).await;
    assert_eq!(got.status.as_u16(), 200, "{}", got.text());
    let added =
        w.h.authed_json(
            "POST",
            "/api/cart/items",
            &w.u.ana.token,
            &json!({"product_id": "p1"}),
        )
        .await;
    assert_eq!(added.status.as_u16(), 200, "{}", added.text());
    let cleared = w.h.authed("DELETE", "/api/cart/", &w.u.ana.token).await;
    assert_ok(&cleared);
    assert_eq!(line_count(&w.h.pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn post_creates_the_cart_and_a_line_and_answers_item_and_total(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "1500.00", 10).await;
    let options = opts(&[("Talle", "M")]);
    let reply = w
        .add(
            &w.u.ana.token,
            &json!({"product_id": "p1", "quantity": 2, "options": options}),
        )
        .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let cid = cart_id(&w.h.pool, w.u.ana.id).await.expect("cart creado");
    let body = reply.json();
    assert_eq!(body["ok"], json!(true));
    assert_eq!(body["total"], json!(3000));
    let item = &body["item"];
    assert!(looks_like_cuid(&item["id"]), "{item}");
    assert_eq!(item["productId"], json!("p1"));
    assert_eq!(item["quantity"], json!(2));
    assert_eq!(item["price_has_changed"], json!(false));
    assert_eq!(item["cartId"], json!(cid));
    assert_eq!(item["selected_options"], options);
    let mut keys: Vec<&String> = item.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "cartId",
            "id",
            "price_has_changed",
            "productId",
            "quantity",
            "selected_options"
        ]
    );
    let stored = lines(&w.h.pool, w.u.ana.id).await;
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].id, item["id"].as_str().unwrap());
    assert_eq!(stored[0].options, options);
    assert_eq!(cart_total(&w.h.pool, w.u.ana.id).await.unwrap(), "3000.00");
}

#[sqlx::test(migrations = "./migrations")]
async fn post_quantity_defaults_to_1_and_never_goes_below_1(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 100).await;
    let cases: [(&str, i32); 14] = [
        (r#"{"product_id":"p1"}"#, 1),
        (r#"{"product_id":"p1","quantity":null}"#, 1),
        (r#"{"product_id":"p1","quantity":0}"#, 1),
        (r#"{"product_id":"p1","quantity":-3}"#, 1),
        (r#"{"product_id":"p1","quantity":-0.5}"#, 1),
        (r#"{"product_id":"p1","quantity":0.5}"#, 1),
        (r#"{"product_id":"p1","quantity":"abc"}"#, 1),
        (r#"{"product_id":"p1","quantity":""}"#, 1),
        (r#"{"product_id":"p1","quantity":1}"#, 1),
        (r#"{"product_id":"p1","quantity":4}"#, 4),
        (r#"{"product_id":"p1","quantity":"3"}"#, 3),
        (r#"{"product_id":"p1","quantity":2.0}"#, 2),
        (r#"{"product_id":"p1","quantity":1e1}"#, 10),
        (r#"{"product_id":"p1","quantity":100}"#, 100),
    ];
    for (raw, expected) in cases {
        w.clear_lines().await;
        let reply =
            w.h.send(authed("POST", ITEMS, &w.u.ana.token).json_body(raw))
                .await;
        assert_eq!(reply.status.as_u16(), 200, "{raw}: {}", reply.text());
        assert_eq!(reply.json()["item"]["quantity"], json!(expected), "{raw}");
        assert_eq!(
            qty_of(&w.h.pool, w.u.ana.id).await,
            [("p1".to_string(), expected)],
            "{raw}"
        );
        assert_total_consistent(&w.h.pool, w.u.ana.id).await;
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn post_stores_options_as_sent_and_defaults_to_an_empty_array(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 100).await;
    let cases: [(&str, Value); 9] = [
        (r#"{"product_id":"p1"}"#, json!([])),
        (r#"{"product_id":"p1","options":null}"#, json!([])),
        (r#"{"product_id":"p1","options":[]}"#, json!([])),
        (r#"{"product_id":"p1","options":false}"#, json!([])),
        (r#"{"product_id":"p1","options":0}"#, json!([])),
        (r#"{"product_id":"p1","options":""}"#, json!([])),
        (
            r#"{"product_id":"p1","options":{"color":"rojo"}}"#,
            json!({"color": "rojo"}),
        ),
        (r#"{"product_id":"p1","options":"x"}"#, json!("x")),
        (
            r#"{"product_id":"p1","options":[{"name":"Color","value":"Verde","extra":[1,{"a":null}]}]}"#,
            json!([{"name": "Color", "value": "Verde", "extra": [1, {"a": null}]}]),
        ),
    ];
    for (raw, expected) in cases {
        w.clear_lines().await;
        let reply =
            w.h.send(authed("POST", ITEMS, &w.u.ana.token).json_body(raw))
                .await;
        assert_eq!(reply.status.as_u16(), 200, "{raw}: {}", reply.text());
        assert_eq!(reply.json()["item"]["selected_options"], expected, "{raw}");
        let stored = lines(&w.h.pool, w.u.ana.id).await;
        assert_eq!(stored[0].options, expected, "{raw}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn post_adds_to_the_line_with_the_same_options_instead_of_creating_another(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "100.00", 20).await;
    let body =
        |q: i32| json!({"product_id": "p1", "quantity": q, "options": opts(&[("Talle", "M")])});
    let first = w.add(&w.u.ana.token, &body(2)).await.json();
    let second = w.add(&w.u.ana.token, &body(3)).await;
    assert_eq!(second.status.as_u16(), 200, "{}", second.text());
    let second = second.json();
    assert_eq!(second["item"]["id"], first["item"]["id"]);
    assert_eq!(second["item"]["quantity"], json!(5));
    assert_eq!(second["item"]["price_has_changed"], json!(false));
    assert_eq!(second["total"], json!(500));
    assert_eq!(lines(&w.h.pool, w.u.ana.id).await.len(), 1);
    assert_eq!(qty_of(&w.h.pool, w.u.ana.id).await, [("p1".to_string(), 5)]);
    assert_eq!(cart_total(&w.h.pool, w.u.ana.id).await.unwrap(), "500.00");
}

#[sqlx::test(migrations = "./migrations")]
async fn post_treats_option_lists_with_the_same_names_in_another_order_as_equal(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "100.00", 50).await;
    let ab = opts(&[("A", "1"), ("B", "2")]);
    let ba = opts(&[("B", "2"), ("A", "1")]);
    let cases: Vec<(Value, Value, usize, i32)> = vec![
        (ab.clone(), ba.clone(), 1, 2),
        (ba.clone(), ab.clone(), 1, 2),
        (ab.clone(), opts(&[("A", "1"), ("B", "3")]), 2, 1),
        (ab.clone(), opts(&[("A", "1")]), 2, 1),
        (ab.clone(), opts(&[("A", "1"), ("C", "2")]), 2, 1),
        (ab.clone(), json!([]), 2, 1),
    ];
    for (first, second, line_count, first_qty) in cases {
        w.clear_lines().await;
        w.add(
            &w.u.ana.token,
            &json!({"product_id": "p1", "options": &first}),
        )
        .await;
        let reply = w
            .add(
                &w.u.ana.token,
                &json!({"product_id": "p1", "options": &second}),
            )
            .await;
        assert_eq!(
            reply.status.as_u16(),
            200,
            "{first} / {second}: {}",
            reply.text()
        );
        let stored = lines(&w.h.pool, w.u.ana.id).await;
        assert_eq!(stored.len(), line_count, "{first} / {second}");
        assert_eq!(stored[0].quantity, first_qty, "{first} / {second}");
        assert_eq!(stored[0].options, first, "{first} / {second}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn post_with_different_options_keeps_one_line_per_combination(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "100.00", 50).await;
    product(&w.h.pool, "p2", "1.50", 50).await;
    w.add(&w.u.ana.token, &json!({"product_id": "p1", "quantity": 1}))
        .await;
    w.add(
        &w.u.ana.token,
        &json!({"product_id": "p1", "quantity": 2, "options": opts(&[("Talle", "S")])}),
    )
    .await;
    w.add(
        &w.u.ana.token,
        &json!({"product_id": "p1", "quantity": 3, "options": opts(&[("Talle", "L")])}),
    )
    .await;
    let last = w
        .add(&w.u.ana.token, &json!({"product_id": "p2", "quantity": 4}))
        .await;
    assert_eq!(last.json()["total"], json!(606));
    let stored = lines(&w.h.pool, w.u.ana.id).await;
    let mut pairs: Vec<(String, i32)> = stored
        .iter()
        .map(|l| (l.product_id.clone(), l.quantity))
        .collect();
    pairs.sort();
    assert_eq!(
        pairs,
        [
            ("p1".to_string(), 1),
            ("p1".to_string(), 2),
            ("p1".to_string(), 3),
            ("p2".to_string(), 4)
        ]
    );
    assert_eq!(cart_total(&w.h.pool, w.u.ana.id).await.unwrap(), "606.00");
    assert_total_consistent(&w.h.pool, w.u.ana.id).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn post_of_an_unavailable_product_is_product_not_available_and_adds_nothing(pool: PgPool) {
    let w = world(pool).await;
    product_with(&w.h.pool, "off", "10.00", 5, "active", false).await;
    product_with(&w.h.pool, "inactive", "10.00", 5, "inactive", true).await;
    product_with(&w.h.pool, "draft", "10.00", 5, "draft", true).await;
    product_with(&w.h.pool, "out", "10.00", 5, "out_stock", true).await;
    product_with(&w.h.pool, "gone", "10.00", 5, "deleted", true).await;
    for id in ["off", "inactive", "draft", "out", "gone", "no-existe"] {
        let reply = w
            .add(&w.u.ana.token, &json!({"product_id": id, "quantity": 1}))
            .await;
        assert_unavailable(&reply, id);
    }
    assert_eq!(line_count(&w.h.pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn post_ignores_deleted_at_when_the_product_is_active(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 5).await;
    soft_delete_product(&w.h.pool, "p1").await;
    let reply = w.add(&w.u.ana.token, &json!({"product_id": "p1"})).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert_eq!(line_count(&w.h.pool).await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn post_over_the_stock_is_insufficient_stock_counting_what_the_line_already_has(
    pool: PgPool,
) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 5).await;
    product(&w.h.pool, "none", "10.00", 0).await;
    let over = w
        .add(&w.u.ana.token, &json!({"product_id": "p1", "quantity": 6}))
        .await;
    assert_app_error(
        &over,
        409,
        "insufficient_stock",
        "Stock insuficiente (disponible: 5)",
    );
    assert_eq!(over.json()["details"], json!({"available": 5}));
    assert_eq!(line_count(&w.h.pool).await, 0);

    let exact = w
        .add(&w.u.ana.token, &json!({"product_id": "p1", "quantity": 3}))
        .await;
    assert_eq!(exact.status.as_u16(), 200, "{}", exact.text());
    let more = w
        .add(&w.u.ana.token, &json!({"product_id": "p1", "quantity": 3}))
        .await;
    assert_app_error(
        &more,
        409,
        "insufficient_stock",
        "Stock insuficiente (disponible: 5)",
    );
    assert_eq!(qty_of(&w.h.pool, w.u.ana.id).await, [("p1".to_string(), 3)]);
    assert_eq!(cart_total(&w.h.pool, w.u.ana.id).await.unwrap(), "30.00");

    let fill = w
        .add(&w.u.ana.token, &json!({"product_id": "p1", "quantity": 2}))
        .await;
    assert_eq!(fill.status.as_u16(), 200, "{}", fill.text());
    assert_eq!(fill.json()["item"]["quantity"], json!(5));
    let one_more = w.add(&w.u.ana.token, &json!({"product_id": "p1"})).await;
    assert_app_error(
        &one_more,
        409,
        "insufficient_stock",
        "Stock insuficiente (disponible: 5)",
    );

    let zero = w.add(&w.u.ana.token, &json!({"product_id": "none"})).await;
    assert_app_error(
        &zero,
        409,
        "insufficient_stock",
        "Stock insuficiente (disponible: 0)",
    );
    assert_eq!(zero.json()["details"], json!({"available": 0}));
    assert_eq!(qty_of(&w.h.pool, w.u.ana.id).await, [("p1".to_string(), 5)]);
}

#[sqlx::test(migrations = "./migrations")]
async fn post_counts_stock_only_against_the_line_with_the_same_options(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 5).await;
    let m = opts(&[("Talle", "M")]);
    let l = opts(&[("Talle", "L")]);
    w.add(
        &w.u.ana.token,
        &json!({"product_id": "p1", "quantity": 4, "options": m}),
    )
    .await;
    let other = w
        .add(
            &w.u.ana.token,
            &json!({"product_id": "p1", "quantity": 4, "options": l}),
        )
        .await;
    assert_eq!(other.status.as_u16(), 200, "{}", other.text());
    let again = w
        .add(
            &w.u.ana.token,
            &json!({"product_id": "p1", "quantity": 2, "options": m}),
        )
        .await;
    assert_app_error(
        &again,
        409,
        "insufficient_stock",
        "Stock insuficiente (disponible: 5)",
    );
    assert_eq!(cart_total(&w.h.pool, w.u.ana.id).await.unwrap(), "80.00");
}

#[sqlx::test(migrations = "./migrations")]
async fn post_with_a_fractional_quantity_is_a_database_validation_error_and_changes_nothing(
    pool: PgPool,
) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 100).await;
    product(&w.h.pool, "p2", "3.00", 100).await;
    let cid = w.ana_cart("20.00").await;
    put_line(&w.h.pool, "l1", cid, "p1", 2, false, json!([])).await;
    for (product, quantity) in [
        ("p1", json!(1.5)),
        ("p2", json!(1.5)),
        ("p2", json!(2.25)),
        ("p1", json!("1.5")),
    ] {
        let reply = w
            .add(
                &w.u.ana.token,
                &json!({"product_id": product, "quantity": quantity}),
            )
            .await;
        assert_db_validation(&reply);
        assert_eq!(
            qty_of(&w.h.pool, w.u.ana.id).await,
            [("p1".to_string(), 2)],
            "{product} {quantity}"
        );
        assert_eq!(cart_total(&w.h.pool, w.u.ana.id).await.unwrap(), "20.00");
    }
    assert_eq!(line_count(&w.h.pool).await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn post_without_a_usable_product_id_is_missing_fields(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 5).await;
    let bodies = [
        r#"{}"#,
        r#"{"quantity":2}"#,
        r#"{"product_id":""}"#,
        r#"{"product_id":"   "}"#,
        r#"{"product_id":null}"#,
        r#"{"product_id":0}"#,
        r#"{"product_id":false}"#,
    ];
    for raw in bodies {
        let reply =
            w.h.send(authed("POST", ITEMS, &w.u.ana.token).json_body(raw))
                .await;
        assert_missing_fields(&reply, &["product_id"]);
    }
    let bare = w.h.authed("POST", ITEMS, &w.u.ana.token).await;
    assert_missing_fields(&bare, &["product_id"]);
    assert_eq!(line_count(&w.h.pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn post_trims_the_product_id_and_stringifies_numbers(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 5).await;
    let trimmed = w.add(&w.u.ana.token, &json!({"product_id": "  p1 "})).await;
    assert_eq!(trimmed.status.as_u16(), 200, "{}", trimmed.text());
    assert_eq!(trimmed.json()["item"]["productId"], json!("p1"));
    let number = w.add(&w.u.ana.token, &json!({"product_id": 5})).await;
    assert_unavailable(&number, "5");
    let padded = w
        .add(&w.u.ana.token, &json!({"product_id": "  nada "}))
        .await;
    assert_unavailable(&padded, "nada");
}

#[sqlx::test(migrations = "./migrations")]
async fn post_keeps_each_users_lines_apart_even_for_the_same_product(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 5).await;
    w.add(&w.u.ana.token, &json!({"product_id": "p1", "quantity": 2}))
        .await;
    w.add(&w.u.beto.token, &json!({"product_id": "p1", "quantity": 3}))
        .await;
    assert_eq!(qty_of(&w.h.pool, w.u.ana.id).await, [("p1".to_string(), 2)]);
    assert_eq!(
        qty_of(&w.h.pool, w.u.beto.id).await,
        [("p1".to_string(), 3)]
    );
    assert_eq!(cart_total(&w.h.pool, w.u.ana.id).await.unwrap(), "20.00");
    assert_eq!(cart_total(&w.h.pool, w.u.beto.id).await.unwrap(), "30.00");
}

#[sqlx::test(migrations = "./migrations")]
async fn patch_sets_the_quantity_without_adding_and_without_checking_stock_or_state(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "1500.00", 3).await;
    product_with(&w.h.pool, "p2", "10.50", 0, "inactive", false).await;
    let cid = w.ana_cart("0.00").await;
    put_line(&w.h.pool, "l1", cid, "p1", 2, false, json!([])).await;
    put_line(&w.h.pool, "l2", cid, "p2", 1, false, json!([])).await;
    let reply = w.patch(&w.u.ana.token, "p1", &json!({"quantity": 7})).await;
    assert_eq!(ok_total(&reply), json!(10510.5));
    assert_eq!(reply.json(), json!({"ok": true, "total": 10510.5}));
    assert_eq!(
        qty_of(&w.h.pool, w.u.ana.id).await,
        [("p1".to_string(), 7), ("p2".to_string(), 1)]
    );
    let reply = w.patch(&w.u.ana.token, "p2", &json!({"quantity": 4})).await;
    assert_eq!(ok_total(&reply), json!(10542));
    assert_eq!(cart_total(&w.h.pool, w.u.ana.id).await.unwrap(), "10542.00");
    assert_total_consistent(&w.h.pool, w.u.ana.id).await;
    let lower = w.patch(&w.u.ana.token, "p1", &json!({"quantity": 1})).await;
    assert_eq!(ok_total(&lower), json!(1542));
}

#[sqlx::test(migrations = "./migrations")]
async fn patch_quantity_defaults_to_1_and_never_goes_below_1(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 100).await;
    let cases: [(&str, i32); 10] = [
        (r#"{}"#, 1),
        (r#"{"quantity":null}"#, 1),
        (r#"{"quantity":0}"#, 1),
        (r#"{"quantity":-4}"#, 1),
        (r#"{"quantity":0.5}"#, 1),
        (r#"{"quantity":"abc"}"#, 1),
        (r#"{"quantity":"6"}"#, 6),
        (r#"{"quantity":3.0}"#, 3),
        (r#"{"quantity":9}"#, 9),
        (r#"{"quantity":500}"#, 500),
    ];
    for (raw, expected) in cases {
        w.clear_lines().await;
        sqlx::query(r#"DELETE FROM "Cart""#)
            .execute(&w.h.pool)
            .await
            .unwrap();
        let cid = w.ana_cart("0.00").await;
        put_line(&w.h.pool, "l1", cid, "p1", 2, false, json!([])).await;
        let reply =
            w.h.send(authed("PATCH", "/api/cart/items/p1", &w.u.ana.token).json_body(raw))
                .await;
        assert_eq!(reply.status.as_u16(), 200, "{raw}: {}", reply.text());
        assert_eq!(
            qty_of(&w.h.pool, w.u.ana.id).await,
            [("p1".to_string(), expected)],
            "{raw}"
        );
        assert_eq!(reply.json()["total"], json!(expected * 10), "{raw}");
        assert_total_consistent(&w.h.pool, w.u.ana.id).await;
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn patch_with_a_fractional_quantity_is_a_database_validation_error(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 100).await;
    let cid = w.ana_cart("20.00").await;
    put_line(&w.h.pool, "l1", cid, "p1", 2, false, json!([])).await;
    for quantity in [json!(1.5), json!(2.75), json!("1.5")] {
        let reply = w
            .patch(&w.u.ana.token, "p1", &json!({"quantity": quantity}))
            .await;
        assert_db_validation(&reply);
        assert_eq!(
            qty_of(&w.h.pool, w.u.ana.id).await,
            [("p1".to_string(), 2)],
            "{quantity}"
        );
        assert_eq!(cart_total(&w.h.pool, w.u.ana.id).await.unwrap(), "20.00");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn patch_picks_the_line_by_options_and_falls_back_to_the_first_one(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 100).await;
    let m = opts(&[("Talle", "M")]);
    let l = opts(&[("Talle", "L")]);
    let xl = opts(&[("Talle", "XL")]);
    let cases: [(Value, [i32; 2]); 7] = [
        (json!({"quantity": 9, "options": l}), [1, 9]),
        (json!({"quantity": 9, "options": m}), [9, 1]),
        (json!({"quantity": 9, "options": xl}), [9, 1]),
        (json!({"quantity": 9, "options": []}), [9, 1]),
        (json!({"quantity": 9}), [9, 1]),
        (json!({"quantity": 9, "options": "L"}), [9, 1]),
        (json!({"quantity": 9, "options": {"Talle": "L"}}), [9, 1]),
    ];
    for (body, expected) in cases {
        w.clear_lines().await;
        sqlx::query(r#"DELETE FROM "Cart""#)
            .execute(&w.h.pool)
            .await
            .unwrap();
        let cid = w.ana_cart("0.00").await;
        put_line(&w.h.pool, "l1", cid, "p1", 1, false, m.clone()).await;
        put_line(&w.h.pool, "l2", cid, "p1", 1, false, l.clone()).await;
        let reply = w.patch(&w.u.ana.token, "p1", &body).await;
        assert_eq!(reply.status.as_u16(), 200, "{body}: {}", reply.text());
        let found: Vec<i32> = lines(&w.h.pool, w.u.ana.id)
            .await
            .iter()
            .map(|x| x.quantity)
            .collect();
        assert_eq!(found, expected, "{body}");
        assert_total_consistent(&w.h.pool, w.u.ana.id).await;
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn patch_of_a_product_that_is_not_in_the_cart_is_404(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 100).await;
    product(&w.h.pool, "p2", "10.00", 100).await;
    let missing_cart = w.patch(&w.u.ana.token, "p1", &json!({"quantity": 2})).await;
    assert_not_in_cart(&missing_cart);
    let cid = ensure_cart(&w, "10.00").await;
    put_line(&w.h.pool, "l1", cid, "p1", 1, false, json!([])).await;
    let other = w.patch(&w.u.ana.token, "p2", &json!({"quantity": 2})).await;
    assert_not_in_cart(&other);
    let unknown = w
        .patch(&w.u.ana.token, "no-existe", &json!({"quantity": 2}))
        .await;
    assert_not_in_cart(&unknown);
    assert_eq!(qty_of(&w.h.pool, w.u.ana.id).await, [("p1".to_string(), 1)]);
    assert_eq!(line_count(&w.h.pool).await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn patch_and_delete_never_reach_another_users_line(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 100).await;
    let beto = make_cart(&w.h.pool, w.u.beto.id, "10.00").await;
    put_line(&w.h.pool, "lb", beto, "p1", 1, false, json!([])).await;
    w.ana_cart("0.00").await;
    let patched = w.patch(&w.u.ana.token, "p1", &json!({"quantity": 9})).await;
    assert_not_in_cart(&patched);
    let removed = w.remove(&w.u.ana.token, "p1", &json!({})).await;
    assert_not_in_cart(&removed);
    assert_eq!(
        qty_of(&w.h.pool, w.u.beto.id).await,
        [("p1".to_string(), 1)]
    );
    assert_eq!(cart_total(&w.h.pool, w.u.beto.id).await.unwrap(), "10.00");
}

#[sqlx::test(migrations = "./migrations")]
async fn patch_and_delete_take_the_product_id_from_the_body_over_the_url(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 100).await;
    product(&w.h.pool, "p2", "1.00", 100).await;
    let cid = w.ana_cart("12.00").await;
    put_line(&w.h.pool, "l1", cid, "p1", 1, false, json!([])).await;
    put_line(&w.h.pool, "l2", cid, "p2", 2, false, json!([])).await;
    let patched = w
        .patch(
            &w.u.ana.token,
            "p1",
            &json!({"product_id": "p2", "quantity": 5}),
        )
        .await;
    assert_eq!(ok_total(&patched), json!(15));
    assert_eq!(
        qty_of(&w.h.pool, w.u.ana.id).await,
        [("p1".to_string(), 1), ("p2".to_string(), 5)]
    );
    let gone = w
        .patch(
            &w.u.ana.token,
            "p1",
            &json!({"product_id": "nada", "quantity": 5}),
        )
        .await;
    assert_not_in_cart(&gone);
    let removed = w
        .remove(&w.u.ana.token, "p1", &json!({"product_id": "p2"}))
        .await;
    assert_eq!(ok_total(&removed), json!(10));
    assert_eq!(qty_of(&w.h.pool, w.u.ana.id).await, [("p1".to_string(), 1)]);
}

#[sqlx::test(migrations = "./migrations")]
async fn delete_item_removes_one_line_and_answers_the_new_total(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 100).await;
    product(&w.h.pool, "p2", "2.50", 100).await;
    let cid = w.ana_cart("0.00").await;
    put_line(&w.h.pool, "l1", cid, "p1", 1, false, json!([])).await;
    put_line(&w.h.pool, "l2", cid, "p2", 2, false, json!([])).await;
    let reply = w.remove(&w.u.ana.token, "p1", &json!({})).await;
    assert_eq!(reply.json(), json!({"ok": true, "total": 5}));
    assert_eq!(qty_of(&w.h.pool, w.u.ana.id).await, [("p2".to_string(), 2)]);
    assert_eq!(cart_total(&w.h.pool, w.u.ana.id).await.unwrap(), "5.00");
    let last =
        w.h.authed("DELETE", "/api/cart/items/p2", &w.u.ana.token)
            .await;
    assert_eq!(last.json(), json!({"ok": true, "total": 0}));
    assert_eq!(line_count(&w.h.pool).await, 0);
    assert_eq!(cart_total(&w.h.pool, w.u.ana.id).await.unwrap(), "0.00");
}

#[sqlx::test(migrations = "./migrations")]
async fn delete_item_picks_the_line_by_options_or_the_first_one(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 100).await;
    let m = opts(&[("Talle", "M")]);
    let l = opts(&[("Talle", "L")]);
    let cases: [(Value, &str); 4] = [
        (json!({"options": l}), "l1"),
        (json!({"options": m}), "l2"),
        (json!({"options": opts(&[("Talle", "XL")])}), "l2"),
        (json!({}), "l2"),
    ];
    for (body, survivor) in cases {
        w.clear_lines().await;
        sqlx::query(r#"DELETE FROM "Cart""#)
            .execute(&w.h.pool)
            .await
            .unwrap();
        let cid = w.ana_cart("0.00").await;
        put_line(&w.h.pool, "l1", cid, "p1", 1, false, m.clone()).await;
        put_line(&w.h.pool, "l2", cid, "p1", 2, false, l.clone()).await;
        let reply = w.remove(&w.u.ana.token, "p1", &body).await;
        assert_eq!(reply.status.as_u16(), 200, "{body}: {}", reply.text());
        let left: Vec<String> = lines(&w.h.pool, w.u.ana.id)
            .await
            .into_iter()
            .map(|x| x.id)
            .collect();
        assert_eq!(left, [survivor], "{body}");
        assert_total_consistent(&w.h.pool, w.u.ana.id).await;
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn delete_item_of_a_product_not_in_the_cart_is_404(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 100).await;
    let no_cart = w.remove(&w.u.ana.token, "p1", &json!({})).await;
    assert_not_in_cart(&no_cart);
    let cid = ensure_cart(&w, "10.00").await;
    put_line(&w.h.pool, "l1", cid, "p1", 1, false, json!([])).await;
    let other =
        w.h.authed("DELETE", "/api/cart/items/nada", &w.u.ana.token)
            .await;
    assert_not_in_cart(&other);
    assert_eq!(line_count(&w.h.pool).await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn delete_cart_empties_only_my_lines_and_zeroes_the_total(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 100).await;
    let ana = w.ana_cart("30.00").await;
    let beto = make_cart(&w.h.pool, w.u.beto.id, "10.00").await;
    put_line(&w.h.pool, "l1", ana, "p1", 1, false, json!([])).await;
    put_line(
        &w.h.pool,
        "l2",
        ana,
        "p1",
        2,
        false,
        opts(&[("Talle", "M")]),
    )
    .await;
    put_line(&w.h.pool, "lb", beto, "p1", 1, false, json!([])).await;
    let reply = w.h.authed("DELETE", CART, &w.u.ana.token).await;
    assert_ok(&reply);
    assert_eq!(lines(&w.h.pool, w.u.ana.id).await.len(), 0);
    assert_eq!(cart_total(&w.h.pool, w.u.ana.id).await.unwrap(), "0.00");
    assert_eq!(
        qty_of(&w.h.pool, w.u.beto.id).await,
        [("p1".to_string(), 1)]
    );
    assert_eq!(cart_total(&w.h.pool, w.u.beto.id).await.unwrap(), "10.00");
    assert_eq!(cart_id(&w.h.pool, w.u.ana.id).await, Some(ana));
}

#[sqlx::test(migrations = "./migrations")]
async fn delete_cart_without_a_cart_is_ok_and_leaves_a_zero_total(pool: PgPool) {
    let w = world(pool).await;
    let reply = w.h.authed("DELETE", CART, &w.u.ana.token).await;
    assert_ok(&reply);
    assert_eq!(line_count(&w.h.pool).await, 0);
    if let Some(total) = cart_total(&w.h.pool, w.u.ana.id).await {
        assert_eq!(total, "0.00");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_stored_total_follows_the_lines_after_every_kind_of_operation(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "19.99", 100).await;
    product(&w.h.pool, "p2", "0.10", 100).await;
    let t = &w.u.ana.token;
    w.add(t, &json!({"product_id": "p1", "quantity": 3})).await;
    assert_total_consistent(&w.h.pool, w.u.ana.id).await;
    assert_eq!(cart_total(&w.h.pool, w.u.ana.id).await.unwrap(), "59.97");
    w.add(t, &json!({"product_id": "p2", "quantity": 3})).await;
    assert_eq!(cart_total(&w.h.pool, w.u.ana.id).await.unwrap(), "60.27");
    w.add(
        t,
        &json!({"product_id": "p1", "quantity": 1, "options": opts(&[("Color", "Azul")])}),
    )
    .await;
    assert_eq!(cart_total(&w.h.pool, w.u.ana.id).await.unwrap(), "80.26");
    w.patch(t, "p2", &json!({"quantity": 7})).await;
    assert_eq!(cart_total(&w.h.pool, w.u.ana.id).await.unwrap(), "80.66");
    w.remove(t, "p1", &json!({"options": opts(&[("Color", "Azul")])}))
        .await;
    assert_eq!(cart_total(&w.h.pool, w.u.ana.id).await.unwrap(), "60.67");
    w.h.authed_json(
        "POST",
        "/api/cart/merge",
        t,
        &json!({"items": [{"product_id": "p1", "quantity": 2}]}),
    )
    .await;
    assert_eq!(cart_total(&w.h.pool, w.u.ana.id).await.unwrap(), "40.68");
    assert_total_consistent(&w.h.pool, w.u.ana.id).await;
    w.h.authed("DELETE", CART, t).await;
    assert_eq!(cart_total(&w.h.pool, w.u.ana.id).await.unwrap(), "0.00");
}

#[sqlx::test(migrations = "./migrations")]
async fn every_cart_write_for_an_admin_is_403_with_the_exact_body_and_no_effect(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 5).await;
    let t = &w.u.admin.token;
    let valid = json!({"product_id": "p1", "quantity": 1});
    let merge = json!({"items": [{"product_id": "p1", "quantity": 1}]});
    let cases: Vec<(&str, &str, Option<&Value>)> = vec![
        ("POST", "/api/cart/items", Some(&valid)),
        ("POST", "/api/cart/items", None),
        ("PATCH", "/api/cart/items/p1", Some(&valid)),
        ("PATCH", "/api/cart/items/p1", None),
        ("DELETE", "/api/cart/items/p1", None),
        ("DELETE", "/api/cart", None),
        ("POST", "/api/cart/merge", Some(&merge)),
        ("POST", "/api/cart/merge", None),
    ];
    for (method, path, body) in cases {
        let reply = match body {
            Some(b) => w.h.authed_json(method, path, t, b).await,
            None => w.h.authed(method, path, t).await,
        };
        assert_admin_forbidden(&reply);
    }
    assert_eq!(line_count(&w.h.pool).await, 0);
    assert_eq!(cart_count(&w.h.pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn every_cart_route_without_token_is_401(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 5).await;
    let valid = json!({"product_id": "p1"});
    let merge = json!({"items": [{"product_id": "p1"}]});
    let cases: Vec<(&str, &str, &Value)> = vec![
        ("POST", "/api/cart/items", &valid),
        ("PATCH", "/api/cart/items/p1", &valid),
        ("DELETE", "/api/cart/items/p1", &valid),
        ("DELETE", "/api/cart", &valid),
        ("POST", "/api/cart/merge", &merge),
    ];
    for (method, path, body) in cases {
        let reply = w.h.send(json_rq(method, path, body)).await;
        assert_auth_error(&reply, 401, "missing_bearer_token");
    }
    assert_eq!(line_count(&w.h.pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn being_an_admin_is_decided_by_the_token_subject_type_not_by_the_role(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 5).await;
    let customer_as_admin = sign_value(&json!({
        "sub": w.u.ana.id.to_string(), "email": w.u.ana.email, "name": w.u.ana.name,
        "role": "CUSTOMER", "subjectType": "admin", "iat": IAT, "exp": EXP,
    }));
    let blocked = w
        .add(&customer_as_admin, &json!({"product_id": "p1"}))
        .await;
    assert_admin_forbidden(&blocked);
    let stub = w.h.authed("GET", CART, &customer_as_admin).await;
    assert_eq!(
        stub.json(),
        json!({"ok": true, "cart": {"items": [], "total": 0, "is_admin": true}})
    );
    let admin_as_user = sign_value(&json!({
        "sub": w.u.admin.id.to_string(), "email": w.u.admin.email, "name": w.u.admin.name,
        "role": "ADMIN", "subjectType": "user", "iat": IAT, "exp": EXP,
    }));
    let allowed = w.add(&admin_as_user, &json!({"product_id": "p1"})).await;
    assert_eq!(allowed.status.as_u16(), 200, "{}", allowed.text());
    let no_subject = sign_value(&json!({
        "sub": w.u.beto.id.to_string(), "email": w.u.beto.email, "name": w.u.beto.name,
        "role": "CUSTOMER", "iat": IAT, "exp": EXP,
    }));
    let plain = w.add(&no_subject, &json!({"product_id": "p1"})).await;
    assert_eq!(plain.status.as_u16(), 200, "{}", plain.text());
    assert_eq!(
        qty_of(&w.h.pool, w.u.beto.id).await,
        [("p1".to_string(), 1)]
    );
}
