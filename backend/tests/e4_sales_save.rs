mod common;

use common::e1::*;
use common::e2::{product, product_with};
use common::e3::*;
use common::e4::*;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;

const SAVE: &str = "/api/sales/save";

async fn save(w: &World, body: &Value) -> Reply {
    w.send_json("POST", SAVE, body).await
}

async fn shop(pool: PgPool) -> World {
    let w = world(pool).await;
    product(&w.h.pool, "pa", "100.00", 5).await;
    product(&w.h.pool, "pb", "50.50", 2).await;
    w
}

fn item(id: &str, price: f64, quantity: i64) -> Value {
    json!({
        "id": id,
        "title": format!("Producto {id}"),
        "price": price,
        "quantity": quantity,
        "options": [],
    })
}

#[sqlx::test(migrations = "./migrations")]
async fn catalog_sale_groups_repeated_ids_for_stock_and_keeps_one_item_per_occurrence(
    pool: PgPool,
) {
    let w = shop(pool).await;
    let reply = save(&w, &sale_body(&["pa", "pb", "pa"])).await;
    let id = saved_id(&reply);
    assert_eq!(stock_of(&w.h.pool, "pa").await, 3);
    assert_eq!(stock_of(&w.h.pool, "pb").await, 1);
    assert_eq!(state_of(&w.h.pool, "pa").await, "active");
    assert_eq!(state_of(&w.h.pool, "pb").await, "active");
    let row = sale_row(&w.h.pool, &id).await.unwrap();
    assert_eq!(row["payment_method"], json!("EFECTIVO"));
    assert_eq!(row["source"], json!("CAJA"));
    assert_eq!(row["loadedManually"], json!(false));
    assert_eq!(row["userId"], Value::Null);
    assert_eq!(row["total_text"], json!("250.50"));
    assert_eq!(row["tax_text"], json!("0.00"));
    assert_eq!(row["manualProducts"], json!([]));
    assert_eq!(row["paymentMethods"], json!([]));
    assert_json_loose(
        &row["items"],
        &json!([
            item("pa", 100.0, 1),
            item("pb", 50.5, 1),
            item("pa", 100.0, 1)
        ]),
    );
    assert_eq!(links_of(&w.h.pool, &id).await, strs(&["pa", "pb"]));
    assert!(created_within_a_minute_of_now(&w.h.pool, &id).await);
    assert_eq!(sale_count(&w.h.pool).await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn sale_ids_are_cuids_and_distinct(pool: PgPool) {
    let w = shop(pool).await;
    let first = saved_id(&save(&w, &sale_body(&["pa"])).await);
    let second = saved_id(&save(&w, &sale_body(&["pa"])).await);
    assert_ne!(first, second);
    assert_eq!(stock_of(&w.h.pool, "pa").await, 3);
    assert_eq!(sale_count(&w.h.pool).await, 2);
}

#[sqlx::test(migrations = "./migrations")]
async fn buying_exactly_the_stock_is_allowed(pool: PgPool) {
    let w = shop(pool).await;
    let reply = save(&w, &sale_body(&["pb", "pb"])).await;
    saved_id(&reply);
    assert_eq!(stock_of(&w.h.pool, "pb").await, 0);
    assert_eq!(state_of(&w.h.pool, "pb").await, "out_stock");
}

#[sqlx::test(migrations = "./migrations")]
async fn reaching_zero_stock_sets_out_stock_whatever_the_previous_state(pool: PgPool) {
    let w = world(pool).await;
    for (n, state) in ["active", "inactive", "draft"].iter().enumerate() {
        let id = format!("z{n}");
        let other = format!("k{n}");
        product_with(&w.h.pool, &id, "10.00", 2, state, true).await;
        product_with(&w.h.pool, &other, "10.00", 3, state, true).await;
        let reply = save(&w, &sale_body(&[id.as_str(), id.as_str(), other.as_str()])).await;
        saved_id(&reply);
        assert_eq!(stock_of(&w.h.pool, &id).await, 0, "{state}");
        assert_eq!(state_of(&w.h.pool, &id).await, "out_stock", "{state}");
        assert_eq!(stock_of(&w.h.pool, &other).await, 2, "{state}");
        assert_eq!(state_of(&w.h.pool, &other).await, *state, "{state}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn insufficient_stock_rolls_everything_back(pool: PgPool) {
    let w = shop(pool).await;
    product(&w.h.pool, "pz", "9.00", 0).await;
    let before = product_snapshot(&w.h.pool).await;
    let cases: Vec<(Vec<&str>, &str, i64)> = vec![
        (vec!["pa", "pb", "pb", "pb"], "pb", 3),
        (vec!["pa", "pa", "pa", "pa", "pa", "pa"], "pa", 6),
        (vec!["pa", "pz"], "pz", 1),
        (
            vec!["pb", "pz", "pa", "pa", "pa", "pa", "pa", "pa"],
            "pz",
            1,
        ),
        (vec!["pz", "pb", "pb", "pb"], "pz", 1),
    ];
    for (ids, product_id, requested) in cases {
        let reply = save(&w, &sale_body(&ids)).await;
        assert_insufficient(&reply, product_id, requested);
        assert_eq!(sale_count(&w.h.pool).await, 0, "{ids:?}");
        assert_eq!(product_snapshot(&w.h.pool).await, before, "{ids:?}");
    }
    assert!(w.h.mailer.sent().is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn the_first_short_product_in_request_order_is_the_one_reported(pool: PgPool) {
    let w = world(pool).await;
    for id in ["q1", "q2", "q3"] {
        product(&w.h.pool, id, "5.00", 0).await;
    }
    for ids in [["q1", "q2", "q3"], ["q3", "q1", "q2"], ["q2", "q3", "q1"]] {
        let reply = save(&w, &sale_body(&ids)).await;
        assert_insufficient(&reply, ids[0], 1);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn unknown_products_are_rejected_before_touching_anything(pool: PgPool) {
    let w = shop(pool).await;
    product(&w.h.pool, "pz", "9.00", 0).await;
    let before = product_snapshot(&w.h.pool).await;
    let cases: Vec<(Vec<&str>, &str)> = vec![
        (vec!["pa", "ghost"], "ghost"),
        (vec!["ghost2", "ghost1"], "ghost2"),
        (vec!["pz", "ghost"], "ghost"),
        (vec!["pa", "pa", "pa", "pa", "pa", "pa", "nada"], "nada"),
        (vec![""], ""),
        (vec!["PA"], "PA"),
    ];
    for (ids, missing) in cases {
        let reply = save(&w, &sale_body(&ids)).await;
        assert_app_error(
            &reply,
            400,
            "product_not_found",
            &format!("Producto no encontrado: {missing}"),
        );
        assert_eq!(
            reply.json()["details"],
            json!({"productId": missing}),
            "{ids:?}"
        );
        assert_eq!(sale_count(&w.h.pool).await, 0, "{ids:?}");
        assert_eq!(product_snapshot(&w.h.pool).await, before, "{ids:?}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn manual_sale_never_touches_stock_or_links_products(pool: PgPool) {
    let w = shop(pool).await;
    let before = product_snapshot(&w.h.pool).await;
    let mut body = manual_body(json!([
        {"quantity": 2, "title": "Alfajor", "price": 150.5, "options": [{"name": "Sabor", "value": "dulce"}]},
        {"quantity": 1, "title": "Cafe", "price": 99.99},
    ]));
    body["product_ids"] = json!(["pa", "pb"]);
    let id = saved_id(&save(&w, &body).await);
    assert_eq!(product_snapshot(&w.h.pool).await, before);
    assert!(links_of(&w.h.pool, &id).await.is_empty());
    let row = sale_row(&w.h.pool, &id).await.unwrap();
    assert_eq!(row["loadedManually"], json!(true));
    assert_eq!(row["total_text"], json!("400.99"));
    assert_json_loose(
        &row["items"],
        &json!([
            {"id": "", "title": "Alfajor", "price": 301.0, "quantity": 2},
            {"id": "", "title": "Cafe", "price": 99.99, "quantity": 1},
        ]),
    );
    assert_json_loose(
        &row["manualProducts"],
        &json!([
            {"quantity": 2, "title": "Alfajor", "price": 150.5},
            {"quantity": 1, "title": "Cafe", "price": 99.99},
        ]),
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn manual_flag_with_product_ids_and_no_manual_products_makes_a_zero_sale(pool: PgPool) {
    let w = shop(pool).await;
    let before = product_snapshot(&w.h.pool).await;
    let bodies = [
        json!({"payment_method": "EFECTIVO", "source": "CAJA", "product_ids": ["pa"], "loadedManually": true}),
        json!({"payment_method": "EFECTIVO", "source": "CAJA", "product_ids": ["pa", "pb"], "loadedManually": true, "manualProducts": []}),
        json!({"payment_method": "EFECTIVO", "source": "CAJA", "product_ids": ["ghost"], "loadedManually": true, "tax": 21}),
    ];
    for body in bodies {
        let id = saved_id(&save(&w, &body).await);
        let row = sale_row(&w.h.pool, &id).await.unwrap();
        assert_eq!(row["loadedManually"], json!(true), "{body}");
        assert_eq!(row["total_text"], json!("0.00"), "{body}");
        assert_eq!(row["items"], json!([]), "{body}");
        assert_eq!(row["manualProducts"], json!([]), "{body}");
        assert!(links_of(&w.h.pool, &id).await.is_empty(), "{body}");
        assert_eq!(product_snapshot(&w.h.pool).await, before, "{body}");
    }
    assert_eq!(sale_count(&w.h.pool).await, 3);
}

#[sqlx::test(migrations = "./migrations")]
async fn manual_products_without_the_flag_are_ignored_by_a_catalog_sale(pool: PgPool) {
    let w = shop(pool).await;
    let mut body = sale_body(&["pa"]);
    body["manualProducts"] = json!([{"quantity": 3, "title": "Extra", "price": 10}]);
    let id = saved_id(&save(&w, &body).await);
    let row = sale_row(&w.h.pool, &id).await.unwrap();
    assert_eq!(row["loadedManually"], json!(false));
    assert_eq!(row["total_text"], json!("100.00"));
    assert_eq!(row["manualProducts"], json!([]));
    assert_eq!(stock_of(&w.h.pool, "pa").await, 4);
}

#[sqlx::test(migrations = "./migrations")]
async fn empty_sales_are_rejected_with_missing_fields(pool: PgPool) {
    let w = shop(pool).await;
    let bodies = [
        sale_body(&[]),
        json!({"payment_method": "QR", "source": "WEB", "product_ids": [], "manualProducts": [{"quantity": 1, "title": "A", "price": 1}]}),
        json!({"payment_method": "QR", "source": "WEB", "product_ids": [], "loadedManually": false, "manualProducts": [{"quantity": 1, "title": "A", "price": 1}]}),
        json!({"payment_method": "QR", "source": "WEB", "product_ids": [], "loadedManually": true, "manualProducts": []}),
        json!({"payment_method": "QR", "source": "WEB", "product_ids": [], "loadedManually": true}),
    ];
    for body in bodies {
        let reply = save(&w, &body).await;
        assert_missing_fields(&reply, &["payment_method", "source", "products"]);
        assert_eq!(
            reply.json()["message"],
            json!(MISSING_PRODUCTS_MESSAGE),
            "{body}"
        );
    }
    assert_eq!(sale_count(&w.h.pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn items_sale_date_and_skip_stock_decrement_are_dropped_over_http(pool: PgPool) {
    let w = shop(pool).await;
    let mut body = sale_body(&["pa"]);
    body["items"] =
        json!([{"product_id": "pb", "quantity": 2, "options": [{"name": "x", "value": "y"}]}]);
    body["sale_date"] = json!("2020-01-01");
    body["skipStockDecrement"] = json!(true);
    body["unknown"] = json!({"a": 1});
    let id = saved_id(&save(&w, &body).await);
    assert_eq!(stock_of(&w.h.pool, "pa").await, 4);
    assert_eq!(stock_of(&w.h.pool, "pb").await, 2);
    let row = sale_row(&w.h.pool, &id).await.unwrap();
    assert_json_loose(&row["items"], &json!([item("pa", 100.0, 1)]));
    assert_eq!(row["total_text"], json!("100.00"));
    assert_eq!(links_of(&w.h.pool, &id).await, strs(&["pa"]));
    assert!(created_within_a_minute_of_now(&w.h.pool, &id).await);
    assert_ne!(created_local_date(&w.h.pool, &id).await, "2020-01-01");
}

#[sqlx::test(migrations = "./migrations")]
async fn payment_methods_first_entry_decides_the_stored_method(pool: PgPool) {
    let w = shop(pool).await;
    let cases: Vec<(Option<Value>, &str, &str)> = vec![
        (
            Some(json!([{"method": "QR", "amount": 100}, {"method": "EFECTIVO", "amount": 50}])),
            "TARJETA",
            "QR",
        ),
        (
            Some(json!([{"method": "TRANSFERENCIA", "amount": 10}])),
            "EFECTIVO",
            "TRANSFERENCIA",
        ),
        (
            Some(
                json!([{"method": "NINGUNO", "amount": 0.01}, {"method": "NINGUNO", "amount": 3}]),
            ),
            "QR",
            "NINGUNO",
        ),
        (Some(json!([])), "TARJETA", "TARJETA"),
        (None, "NINGUNO", "NINGUNO"),
    ];
    for (breakdown, method, expected) in cases {
        let mut body = sale_body(&["pa"]);
        body["payment_method"] = json!(method);
        if let Some(breakdown) = &breakdown {
            body["payment_methods"] = breakdown.clone();
        }
        let id = saved_id(&save(&w, &body).await);
        let row = sale_row(&w.h.pool, &id).await.unwrap();
        assert_eq!(row["payment_method"], json!(expected), "{body}");
        assert_json_loose(
            &row["paymentMethods"],
            &breakdown.clone().unwrap_or(json!([])),
        );
        assert_eq!(row["total_text"], json!("100.00"), "{body}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn every_payment_method_and_source_is_accepted(pool: PgPool) {
    let w = shop(pool).await;
    product(&w.h.pool, "big", "1.00", 1000).await;
    for method in ["TARJETA", "EFECTIVO", "QR", "NINGUNO", "TRANSFERENCIA"] {
        for source in ["WEB", "CAJA"] {
            let body = json!({"payment_method": method, "source": source, "product_ids": ["big"]});
            let id = saved_id(&save(&w, &body).await);
            let row = sale_row(&w.h.pool, &id).await.unwrap();
            assert_eq!(row["payment_method"], json!(method));
            assert_eq!(row["source"], json!(source));
        }
    }
    assert_eq!(stock_of(&w.h.pool, "big").await, 990);
}

#[sqlx::test(migrations = "./migrations")]
async fn user_sale_links_only_existing_users_and_never_fails_the_sale(pool: PgPool) {
    let w = shop(pool).await;
    product(&w.h.pool, "big", "1.00", 1000).await;
    let real = w.customer.id.to_string();
    let cases: Vec<(Value, Option<i32>)> = vec![
        (json!({"user_id": real}), Some(w.customer.id)),
        (json!({"user_id": w.admin.id.to_string()}), Some(w.admin.id)),
        (json!({"user_id": "999999"}), None),
        (json!({"user_id": "-1"}), None),
        (json!({"user_id": "0"}), None),
        (json!({"user_id": ""}), None),
        (json!({"user_id": "abc"}), None),
        (json!({"user_id": "1.5"}), None),
        (json!({"user_id": "NaN"}), None),
        (json!({}), None),
        (json!({"otro": "x"}), None),
    ];
    for (user_sale, expected) in cases {
        let mut body = sale_body(&["big"]);
        body["user_sale"] = user_sale.clone();
        let id = saved_id(&save(&w, &body).await);
        let row = sale_row(&w.h.pool, &id).await.unwrap();
        assert_eq!(row["userId"], json!(expected), "{user_sale}");
    }
    assert_eq!(sale_count(&w.h.pool).await, 11);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_failed_sale_leaves_no_trace_even_with_a_user_and_payments(pool: PgPool) {
    let w = shop(pool).await;
    let before = product_snapshot(&w.h.pool).await;
    let mut body = sale_body(&["pa", "pb", "pb", "pb"]);
    body["user_sale"] = json!({"user_id": w.customer.id.to_string()});
    body["payment_methods"] = json!([{"method": "QR", "amount": 5}]);
    body["tax"] = json!(21);
    let reply = save(&w, &body).await;
    assert_insufficient(&reply, "pb", 3);
    assert_eq!(sale_count(&w.h.pool).await, 0);
    assert_eq!(product_snapshot(&w.h.pool).await, before);
    assert_eq!(order_count(&w.h.pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn concurrent_sales_cannot_oversell(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "one", "10.00", 3).await;
    let body = sale_body(&["one", "one"]);
    let (a, b, c) = tokio::join!(save(&w, &body), save(&w, &body), save(&w, &body));
    let statuses: Vec<u16> = [a, b, c].iter().map(|r| r.status.as_u16()).collect();
    assert_eq!(
        statuses.iter().filter(|s| **s == 200).count(),
        1,
        "{statuses:?}"
    );
    assert_eq!(
        statuses.iter().filter(|s| **s == 409).count(),
        2,
        "{statuses:?}"
    );
    assert_eq!(stock_of(&w.h.pool, "one").await, 1);
    assert_eq!(sale_count(&w.h.pool).await, 1);
}
