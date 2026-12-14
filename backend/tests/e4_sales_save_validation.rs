mod common;

use common::e1::*;
use common::e2::product;
use common::e3::*;
use common::e4::*;
use serde_json::{Value, json};
use sqlx::PgPool;

const SAVE: &str = "/api/sales/save";
const POSITIVE: &str = "Too small: expected number to be >0";
const TITLE_MIN: &str = "Too small: expected string to have >=1 characters";
const MAX_TWO: &str = "Too big: expected array to have <=2 items";
const ARRAY_UNDEFINED: &str = "Invalid input: expected array, received undefined";
const NUMBER_UNDEFINED: &str = "Invalid input: expected number, received undefined";
const STRING_UNDEFINED: &str = "Invalid input: expected string, received undefined";

type Issue = (&'static str, &'static str, &'static str);

fn base() -> Value {
    sale_body(&[])
}

fn with_key(key: &str, value: Value) -> Value {
    let mut body = base();
    body[key] = value;
    body
}

fn manual(rows: Value) -> Value {
    with_key("manualProducts", rows)
}

fn breakdown(rows: Value) -> Value {
    with_key("payment_methods", rows)
}

fn cases() -> Vec<(Value, Vec<Issue>)> {
    vec![
        (
            json!({}),
            vec![
                ("payment_method", "invalid_value", ALL_METHODS),
                ("source", "invalid_value", ALL_SOURCES),
                ("product_ids", "invalid_type", ARRAY_UNDEFINED),
            ],
        ),
        (
            json!([]),
            vec![(
                "",
                "invalid_type",
                "Invalid input: expected object, received array",
            )],
        ),
        (
            with_key("payment_method", json!("CHEQUE")),
            vec![("payment_method", "invalid_value", ALL_METHODS)],
        ),
        (
            with_key("payment_method", json!(5)),
            vec![("payment_method", "invalid_value", ALL_METHODS)],
        ),
        (
            with_key("payment_method", json!("efectivo")),
            vec![("payment_method", "invalid_value", ALL_METHODS)],
        ),
        (
            with_key("source", json!("TIENDA")),
            vec![("source", "invalid_value", ALL_SOURCES)],
        ),
        (
            with_key("source", Value::Null),
            vec![("source", "invalid_value", ALL_SOURCES)],
        ),
        (
            with_key("product_ids", json!("a")),
            vec![(
                "product_ids",
                "invalid_type",
                "Invalid input: expected array, received string",
            )],
        ),
        (
            with_key("product_ids", json!(["a", 1])),
            vec![(
                "product_ids.1",
                "invalid_type",
                "Invalid input: expected string, received number",
            )],
        ),
        (
            with_key("user_sale", json!("3")),
            vec![(
                "user_sale",
                "invalid_type",
                "Invalid input: expected object, received string",
            )],
        ),
        (
            with_key("user_sale", json!({"user_id": 3})),
            vec![(
                "user_sale.user_id",
                "invalid_type",
                "Invalid input: expected string, received number",
            )],
        ),
        (
            with_key("tax", json!("5")),
            vec![(
                "tax",
                "invalid_type",
                "Invalid input: expected number, received string",
            )],
        ),
        (
            with_key("tax", Value::Null),
            vec![(
                "tax",
                "invalid_type",
                "Invalid input: expected number, received null",
            )],
        ),
        (
            with_key("loadedManually", json!("yes")),
            vec![(
                "loadedManually",
                "invalid_type",
                "Invalid input: expected boolean, received string",
            )],
        ),
        (
            manual(json!("x")),
            vec![(
                "manualProducts",
                "invalid_type",
                "Invalid input: expected array, received string",
            )],
        ),
        (
            manual(json!([{"quantity": 0, "title": "a", "price": 1}])),
            vec![("manualProducts.0.quantity", "too_small", POSITIVE)],
        ),
        (
            manual(json!([{"quantity": -2, "title": "a", "price": 1}])),
            vec![("manualProducts.0.quantity", "too_small", POSITIVE)],
        ),
        (
            manual(json!([{"quantity": 1.5, "title": "a", "price": 1}])),
            vec![(
                "manualProducts.0.quantity",
                "invalid_type",
                "Invalid input: expected int, received number",
            )],
        ),
        (
            manual(json!([{"quantity": "1", "title": "a", "price": 1}])),
            vec![(
                "manualProducts.0.quantity",
                "invalid_type",
                "Invalid input: expected number, received string",
            )],
        ),
        (
            manual(json!([{"quantity": 1, "title": "", "price": 1}])),
            vec![("manualProducts.0.title", "too_small", TITLE_MIN)],
        ),
        (
            manual(json!([{"quantity": 1, "price": 1}])),
            vec![("manualProducts.0.title", "invalid_type", STRING_UNDEFINED)],
        ),
        (
            manual(json!([{"quantity": 1, "title": "a", "price": 0}])),
            vec![("manualProducts.0.price", "too_small", POSITIVE)],
        ),
        (
            manual(json!([{"quantity": 1, "title": "a", "price": -3}])),
            vec![("manualProducts.0.price", "too_small", POSITIVE)],
        ),
        (
            manual(json!([{}])),
            vec![
                (
                    "manualProducts.0.quantity",
                    "invalid_type",
                    NUMBER_UNDEFINED,
                ),
                ("manualProducts.0.title", "invalid_type", STRING_UNDEFINED),
                ("manualProducts.0.price", "invalid_type", NUMBER_UNDEFINED),
            ],
        ),
        (
            manual(json!([
                {"quantity": 1, "title": "a", "price": 1},
                {"quantity": 1, "title": "b", "price": 0},
            ])),
            vec![("manualProducts.1.price", "too_small", POSITIVE)],
        ),
        (
            breakdown(json!([
                {"method": "QR", "amount": 1},
                {"method": "QR", "amount": 1},
                {"method": "QR", "amount": 1},
            ])),
            vec![("payment_methods", "too_big", MAX_TWO)],
        ),
        (
            breakdown(json!([{"method": "X", "amount": 0}])),
            vec![
                ("payment_methods.0.method", "invalid_value", ALL_METHODS),
                ("payment_methods.0.amount", "too_small", POSITIVE),
            ],
        ),
        (
            breakdown(json!([{}])),
            vec![
                ("payment_methods.0.method", "invalid_value", ALL_METHODS),
                ("payment_methods.0.amount", "invalid_type", NUMBER_UNDEFINED),
            ],
        ),
        (
            breakdown(json!("x")),
            vec![(
                "payment_methods",
                "invalid_type",
                "Invalid input: expected array, received string",
            )],
        ),
        (
            json!({"payment_method": "X", "source": "Y", "product_ids": 3, "tax": "z"}),
            vec![
                ("payment_method", "invalid_value", ALL_METHODS),
                ("source", "invalid_value", ALL_SOURCES),
                (
                    "product_ids",
                    "invalid_type",
                    "Invalid input: expected array, received number",
                ),
                (
                    "tax",
                    "invalid_type",
                    "Invalid input: expected number, received string",
                ),
            ],
        ),
    ]
}

#[sqlx::test(migrations = "./migrations")]
async fn every_validation_error_lists_its_issues_with_zod_messages(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "pa", "100.00", 5).await;
    let before = product_snapshot(&w.h.pool).await;
    for (body, issues) in cases() {
        let reply = w.send_json("POST", SAVE, &body).await;
        assert_validation(&reply, &issues);
        assert_eq!(
            keys_of(&reply.json()),
            sorted(&["details", "error", "message", "ok", "requestId"]),
            "{body}"
        );
    }
    assert_eq!(sale_count(&w.h.pool).await, 0);
    assert_eq!(product_snapshot(&w.h.pool).await, before);
    assert!(w.h.mailer.sent().is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn validation_runs_before_the_missing_fields_check_and_before_any_lookup(pool: PgPool) {
    let w = world(pool).await;
    let body = json!({"payment_method": "EFECTIVO", "source": "CAJA", "product_ids": ["ghost"], "tax": "x"});
    let reply = w.send_json("POST", SAVE, &body).await;
    assert_validation(
        &reply,
        &[(
            "tax",
            "invalid_type",
            "Invalid input: expected number, received string",
        )],
    );
    let reply = w.send_json("POST", SAVE, &base()).await;
    assert_missing_fields(&reply, &["payment_method", "source", "products"]);
}

#[sqlx::test(migrations = "./migrations")]
async fn boundary_values_that_zod_accepts_are_saved(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "big", "10.00", 1000).await;
    let bodies = vec![
        with_key("tax", json!(-5)),
        with_key("tax", json!(1000)),
        with_key("tax", json!(0)),
        with_key("loadedManually", json!(false)),
        with_key("user_sale", json!({})),
        json!({"payment_method": "QR", "source": "WEB", "product_ids": ["big"], "payment_methods": []}),
        json!({"payment_method": "QR", "source": "WEB", "product_ids": ["big", "big", "big"], "payment_methods": [{"method": "QR", "amount": 0.01}, {"method": "TARJETA", "amount": 99999}]}),
        json!({"payment_method": "QR", "source": "WEB", "product_ids": [], "loadedManually": true, "manualProducts": [{"quantity": 1, "title": "x", "price": 0.01}]}),
        json!({"payment_method": "QR", "source": "WEB", "product_ids": [], "loadedManually": true, "manualProducts": [{"quantity": 999, "title": " ", "price": 1000000}]}),
    ];
    for mut body in bodies {
        if body["product_ids"] == json!([]) && body.get("manualProducts").is_none() {
            body["product_ids"] = json!(["big"]);
        }
        let reply = w.send_json("POST", SAVE, &body).await;
        saved_id(&reply);
    }
    assert_eq!(sale_count(&w.h.pool).await, 9);
}
