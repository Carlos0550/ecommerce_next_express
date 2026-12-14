mod common;

use common::e1::*;
use common::e2::*;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;

const ITEMS: &str = "/api/cart/items";
const MERGE: &str = "/api/cart/merge";
const FAQ: &str = "/api/faq";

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
    async fn raw(&self, method: &str, path: &str, token: &str, raw: &str) -> Reply {
        self.h
            .send(authed(method, path, token).json_body(raw))
            .await
    }

    async fn add(&self, body: &Value) -> Reply {
        self.h
            .authed_json("POST", ITEMS, &self.u.ana.token, body)
            .await
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn quantity_is_coerced_like_javascript_number(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 100).await;
    let cid = make_cart(&w.h.pool, w.u.ana.id, "0.00").await;
    let cases: [(&str, i32); 13] = [
        ("true", 1),
        ("false", 1),
        ("[]", 1),
        ("[5]", 5),
        (r#"["6"]"#, 6),
        ("[null]", 1),
        ("[1,2]", 1),
        ("{}", 1),
        (r#"" 7 ""#, 7),
        (r#""""#, 1),
        (r#""   ""#, 1),
        (r#""1e1""#, 10),
        (r#""abc""#, 1),
    ];
    for (raw, expected) in cases {
        sqlx::query(r#"DELETE FROM "OrderItems""#)
            .execute(&w.h.pool)
            .await
            .unwrap();
        put_line(&w.h.pool, "l1", cid, "p1", 2, false, json!([])).await;
        let body = format!(r#"{{"quantity":{raw}}}"#);
        let reply = w
            .raw("PATCH", "/api/cart/items/p1", &w.u.ana.token, &body)
            .await;
        assert_eq!(reply.status.as_u16(), 200, "{body}: {}", reply.text());
        assert_eq!(
            qty_of(&w.h.pool, w.u.ana.id).await,
            [("p1".to_string(), expected)],
            "{body}"
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn merge_quantity_uses_the_same_coercion_with_zero_and_nan_becoming_1(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 100).await;
    let cases: [(&str, i32); 8] = [
        ("true", 1),
        ("[5]", 5),
        (r#"["6"]"#, 6),
        ("[]", 1),
        ("[null]", 1),
        ("{}", 1),
        ("[1,2]", 1),
        (r#"" 3 ""#, 3),
    ];
    for (raw, expected) in cases {
        sqlx::query(r#"DELETE FROM "Cart""#)
            .execute(&w.h.pool)
            .await
            .unwrap();
        let body = format!(r#"{{"items":[{{"product_id":"p1","quantity":{raw}}}]}}"#);
        let reply = w.raw("POST", MERGE, &w.u.ana.token, &body).await;
        assert_eq!(reply.status.as_u16(), 200, "{body}: {}", reply.text());
        assert_eq!(
            qty_of(&w.h.pool, w.u.ana.id).await,
            [("p1".to_string(), expected)],
            "{body}"
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn product_id_is_stringified_like_javascript_string(pool: PgPool) {
    let w = world(pool).await;
    let cases: [(&str, &str); 8] = [
        (
            r#"[1,null,"a",[2,3],true,{},1.5]"#,
            "1,,a,2,3,true,[object Object],1.5",
        ),
        ("true", "true"),
        ("1.5", "1.5"),
        ("12345678901", "12345678901"),
        (r#"["x"]"#, "x"),
        ("{}", "[object Object]"),
        (r#"{"a":1}"#, "[object Object]"),
        (r#"[false]"#, "false"),
    ];
    for (raw, expected) in cases {
        let body = format!(r#"{{"product_id":{raw}}}"#);
        let reply = w.raw("POST", ITEMS, &w.u.ana.token, &body).await;
        assert_app_error(&reply, 400, "product_not_available", UNAVAILABLE_MESSAGE);
        assert_eq!(
            reply.json()["details"],
            json!({"productId": expected}),
            "{body}"
        );
    }
    let empty = w
        .raw("POST", ITEMS, &w.u.ana.token, r#"{"product_id":[]}"#)
        .await;
    assert_missing_fields(&empty, &["product_id"]);
}

#[sqlx::test(migrations = "./migrations")]
async fn merge_stringifies_numeric_and_missing_product_ids(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "5", "10.00", 100).await;
    product(&w.h.pool, "true", "10.00", 100).await;
    let body = r#"{"items":[{"product_id":5,"quantity":2},{"product_id":true},{"product_id":null},{"product_id":{}},7,"x"]}"#;
    let reply = w.raw("POST", MERGE, &w.u.ana.token, body).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let mut found = qty_of(&w.h.pool, w.u.ana.id).await;
    found.sort();
    assert_eq!(found, [("5".to_string(), 2), ("true".to_string(), 1)]);
    assert_eq!(reply.json()["total"], json!(30));
}

#[sqlx::test(migrations = "./migrations")]
async fn merge_with_a_null_item_fails_like_a_node_type_error(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 100).await;
    let body = r#"{"items":[{"product_id":"p1"},null]}"#;
    let reply = w.raw("POST", MERGE, &w.u.ana.token, body).await;
    assert_eq!(reply.status.as_u16(), 500, "{}", reply.text());
    assert_eq!(reply.json()["ok"], json!(false));
    assert_eq!(reply.json()["error"], json!("internal_error"));
}

#[sqlx::test(migrations = "./migrations")]
async fn identical_non_array_or_exotic_options_land_on_the_same_line(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 100).await;
    let cases = [
        json!({"color": "rojo", "talle": ["S", 1.5, null, true, {"x": [1, 2]}]}),
        json!([{"n": 1.5, "x": [1, null, "a\"b"], "name": "Color", "value": "Rojo"}]),
        json!("texto"),
        json!(5),
        json!(true),
        json!([1, 2, 3]),
        json!([{"value": "a"}, {"value": "b"}]),
        json!([{"name": "", "value": "a"}, {"name": null, "value": "b"}, {"value": "c"}]),
        json!([{"name": 0, "value": "a"}, {"name": false, "value": "b"}]),
    ];
    for options in cases {
        sqlx::query(r#"DELETE FROM "OrderItems""#)
            .execute(&w.h.pool)
            .await
            .unwrap();
        for _ in 0..2 {
            let reply = w
                .add(&json!({"product_id": "p1", "options": options}))
                .await;
            assert_eq!(reply.status.as_u16(), 200, "{options}: {}", reply.text());
        }
        let stored = lines(&w.h.pool, w.u.ana.id).await;
        assert_eq!(stored.len(), 1, "{options}");
        assert_eq!(stored[0].quantity, 2, "{options}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn options_that_differ_in_content_or_unnamed_order_are_different_lines(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 100).await;
    let pairs = [
        (json!([1, 2]), json!([2, 1])),
        (
            json!([{"value": "a"}, {"value": "b"}]),
            json!([{"value": "b"}, {"value": "a"}]),
        ),
        (json!({"a": 1}), json!({"a": 2})),
        (json!("x"), json!("y")),
        (json!({"a": [1, 2]}), json!({"a": [1, 3]})),
        (json!(5), json!([5])),
        (json!([{"name": "A"}, 3]), json!([{"name": "A"}, 4])),
    ];
    for (first, second) in pairs {
        sqlx::query(r#"DELETE FROM "OrderItems""#)
            .execute(&w.h.pool)
            .await
            .unwrap();
        w.add(&json!({"product_id": "p1", "options": first})).await;
        w.add(&json!({"product_id": "p1", "options": second})).await;
        assert_eq!(
            lines(&w.h.pool, w.u.ana.id).await.len(),
            2,
            "{first} / {second}"
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn option_names_are_ordered_with_locale_rules_so_input_order_never_matters(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 100).await;
    let names = [
        "áz", "éz", "íz", "óz", "úz", "ñz", "çz", "Az", "az", "3z", " z", "-z", "0z", "à1", "â2",
        "ä3", "ã4", "å5", "è6", "ê7", "ë8", "ì9", "î0", "ï1", "ò2", "ô3", "ö4", "õ5", "ù6", "û7",
        "ü8", "Éz", "ÑZ", "zz", "Zz", "b", "B",
    ];
    let forward: Vec<Value> = names
        .iter()
        .map(|n| json!({"name": n, "value": "v"}))
        .collect();
    let mut backward = forward.clone();
    backward.reverse();
    let mut rotated = forward.clone();
    rotated.rotate_left(7);
    for second in [backward, rotated] {
        sqlx::query(r#"DELETE FROM "OrderItems""#)
            .execute(&w.h.pool)
            .await
            .unwrap();
        w.add(&json!({"product_id": "p1", "options": forward}))
            .await;
        let reply = w.add(&json!({"product_id": "p1", "options": second})).await;
        assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
        let stored = lines(&w.h.pool, w.u.ana.id).await;
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].quantity, 2);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_line_stored_with_json_null_options_never_matches_a_new_options_array(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10.00", 100).await;
    let cid = make_cart(&w.h.pool, w.u.ana.id, "0.00").await;
    put_line(&w.h.pool, "l1", cid, "p1", 1, false, Value::Null).await;
    let reply = w.add(&json!({"product_id": "p1"})).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert_eq!(lines(&w.h.pool, w.u.ana.id).await.len(), 2);
}

#[sqlx::test(migrations = "./migrations")]
async fn bodies_that_are_not_declared_json_count_as_no_body(pool: PgPool) {
    let w = world(pool).await;
    let valid = r#"{"question":"q","answer":"a"}"#;
    for content_type in [
        "text/plain",
        "application/x-www-form-urlencoded",
        "application/jsonx",
    ] {
        let reply =
            w.h.send(
                authed("POST", FAQ, &w.u.admin.token)
                    .header("content-type", content_type)
                    .body(valid),
            )
            .await;
        assert_eq!(
            reply.status.as_u16(),
            400,
            "{content_type}: {}",
            reply.text()
        );
        assert_eq!(
            reply.json()["details"],
            json!([detail(
                "",
                "invalid_type",
                "Invalid input: expected object, received undefined"
            )]),
            "{content_type}"
        );
    }
    let charset =
        w.h.send(
            authed("POST", FAQ, &w.u.admin.token)
                .header("content-type", "Application/JSON; charset=utf-8")
                .body(valid),
        )
        .await;
    assert_eq!(charset.status.as_u16(), 201, "{}", charset.text());
}

#[sqlx::test(migrations = "./migrations")]
async fn an_empty_json_body_is_an_empty_object_only_when_a_length_is_declared(pool: PgPool) {
    let w = world(pool).await;
    let declared =
        w.h.send(
            authed("POST", FAQ, &w.u.admin.token)
                .header("content-type", "application/json")
                .header("content-length", "0"),
        )
        .await;
    assert_eq!(declared.status.as_u16(), 400);
    assert_eq!(
        declared.json()["details"],
        json!([
            detail(
                "question",
                "invalid_type",
                "Invalid input: expected string, received undefined"
            ),
            detail(
                "answer",
                "invalid_type",
                "Invalid input: expected string, received undefined"
            ),
        ])
    );
    let undeclared =
        w.h.send(authed("POST", FAQ, &w.u.admin.token).header("content-type", "application/json"))
            .await;
    assert_eq!(
        undeclared.json()["details"],
        json!([detail(
            "",
            "invalid_type",
            "Invalid input: expected object, received undefined"
        )])
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn malformed_json_is_invalid_json_and_oversized_bodies_are_413(pool: PgPool) {
    let w = world(pool).await;
    for raw in ["not json", "{bad", "   ", "\"texto\"", "5", "null", "[1,"] {
        let reply = w.raw("POST", FAQ, &w.u.admin.token, raw).await;
        assert_app_error(&reply, 400, "invalid_json", "JSON inválido");
    }
    let big = format!(
        r#"{{"question":"{}","answer":"a"}}"#,
        "x".repeat(100 * 1024)
    );
    let declared =
        w.h.send(
            authed("POST", FAQ, &w.u.admin.token)
                .json_body(big.clone())
                .header("content-length", &big.len().to_string()),
        )
        .await;
    assert_app_error(
        &declared,
        413,
        "payload_too_large",
        "El cuerpo supera el límite permitido",
    );
    let undeclared = w.raw("POST", FAQ, &w.u.admin.token, &big).await;
    assert_app_error(
        &undeclared,
        413,
        "payload_too_large",
        "El cuerpo supera el límite permitido",
    );
    let cart =
        w.h.send(
            authed("POST", ITEMS, &w.u.ana.token)
                .json_body(big.clone())
                .header("content-length", &big.len().to_string()),
        )
        .await;
    assert_app_error(
        &cart,
        413,
        "payload_too_large",
        "El cuerpo supera el límite permitido",
    );
    assert_eq!(faq_count(&w.h.pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn faq_position_above_the_safe_integer_range_is_a_too_big_issue(pool: PgPool) {
    let w = world(pool).await;
    let reply = w
        .raw(
            "POST",
            FAQ,
            &w.u.admin.token,
            r#"{"question":"q","answer":"a","position":9007199254740992}"#,
        )
        .await;
    assert_eq!(reply.status.as_u16(), 400, "{}", reply.text());
    assert_eq!(
        reply.json()["details"],
        json!([detail(
            "position",
            "too_big",
            "Too big: expected int to be <=9007199254740991"
        )])
    );
    assert_eq!(faq_count(&w.h.pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn put_and_delete_on_faq_admin_address_an_faq_with_the_id_admin(pool: PgPool) {
    let w = world(pool).await;
    let put =
        w.h.authed_json(
            "PUT",
            "/api/faq/admin",
            &w.u.admin.token,
            &json!({"answer": "z"}),
        )
        .await;
    assert_app_error(&put, 404, "faq_not_found", "FAQ no encontrada");
    let delete =
        w.h.authed("DELETE", "/api/faq/admin", &w.u.admin.token)
            .await;
    assert_app_error(&delete, 404, "faq_not_found", "FAQ no encontrada");
    faq(
        &w.h.pool,
        "admin",
        0,
        true,
        "2024-01-01T10:00:00.000Z",
        None,
    )
    .await;
    let put =
        w.h.authed_json(
            "PUT",
            "/api/faq/admin",
            &w.u.admin.token,
            &json!({"answer": "z"}),
        )
        .await;
    assert_eq!(put.status.as_u16(), 200, "{}", put.text());
    assert_eq!(put.json()["item"]["answer"], json!("z"));
    let delete =
        w.h.authed("DELETE", "/api/faq/admin", &w.u.admin.token)
            .await;
    assert_ok(&delete);
    assert!(faq_row(&w.h.pool, "admin").await.unwrap().deleted);
}
