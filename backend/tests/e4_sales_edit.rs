mod common;

use common::e1::*;
use common::e2::{product, product_json};
use common::e3::*;
use common::e4::*;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;

async fn put(w: &World, id: &str, body: &Value) -> Reply {
    w.send_json("PUT", &format!("/api/sales/{id}"), body).await
}

async fn remove(w: &World, id: &str) -> Reply {
    w.delete(&format!("/api/sales/{id}")).await
}

fn edited_keys() -> Vec<String> {
    let keys: Vec<&str> = SALE_KEYS
        .iter()
        .copied()
        .filter(|k| *k != "orders")
        .collect();
    sorted(&keys)
}

fn stale_items() -> Value {
    json!([{"id": "pz", "title": "Viejo", "price": 1, "quantity": 1}])
}

async fn editable(w: &World) {
    product(&w.h.pool, "pa", "100.00", 5).await;
    product(&w.h.pool, "pb", "50.50", 2).await;
    product(&w.h.pool, "pz", "7.00", 9).await;
    fill_user(&w.h.pool, w.customer.id).await;
    seed_sale(
        &w.h.pool,
        &SaleSeed {
            total: "1",
            tax: "5",
            user_id: Some(w.customer.id),
            items: stale_items(),
            manual_products: json!([{"quantity": 1, "title": "Viejo", "price": 1}]),
            payment_methods: json!([{"method": "EFECTIVO", "amount": 1}]),
            ..SaleSeed::new("e1", &local_at(-10, "12:00:00.000"))
        },
    )
    .await;
    link(&w.h.pool, "e1", "pz").await;
    order(&w.h.pool, "o1", Some("e1"), None, None).await;
}

async fn total_of(w: &World, id: &str) -> String {
    sale_row(&w.h.pool, id).await.unwrap()["total_text"]
        .as_str()
        .unwrap()
        .to_string()
}

#[sqlx::test(migrations = "./migrations")]
async fn editing_checks_existence_then_channel_then_payload(pool: PgPool) {
    let w = world(pool).await;
    editable(&w).await;
    day_sale(&w.h.pool, "w1", -2, "10:00:00.000", "WEB", "30").await;
    let before = (
        sale_row(&w.h.pool, "e1").await,
        sale_row(&w.h.pool, "w1").await,
    );
    for body in [put_body(&["pa"]), json!({})] {
        let reply = put(&w, "ghost", &body).await;
        assert_sale_not_found(&reply);
        let reply = put(&w, "w1", &body).await;
        assert_app_error(
            &reply,
            400,
            "edit_not_allowed_for_web",
            "No se puede editar una venta del canal web",
        );
    }
    assert_eq!(
        (
            sale_row(&w.h.pool, "e1").await,
            sale_row(&w.h.pool, "w1").await
        ),
        before
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn payloads_without_method_or_products_are_invalid(pool: PgPool) {
    let w = world(pool).await;
    editable(&w).await;
    let before = sale_row(&w.h.pool, "e1").await;
    let manual = json!([{"quantity": 1, "title": "A", "price": 1}]);
    let bodies = [
        json!({}),
        json!({"product_ids": ["pa"]}),
        json!({"payment_method": "QR"}),
        json!({"payment_method": "QR", "product_ids": []}),
        json!({"payment_method": "QR", "product_ids": "pa"}),
        json!({"payment_method": "QR", "loadedManually": true, "manualProducts": []}),
        json!({"payment_method": "QR", "manualProducts": manual}),
        json!({"payment_method": "QR", "loadedManually": false, "manualProducts": manual}),
        json!({"payment_method": "", "product_ids": ["pa"]}),
        json!({"payment_method": null, "product_ids": ["pa"]}),
    ];
    for body in bodies {
        let reply = put(&w, "e1", &body).await;
        assert_app_error(&reply, 400, "invalid_payload", "Datos inválidos");
        assert!(reply.json().get("details").is_none(), "{body}");
        assert_eq!(sale_row(&w.h.pool, "e1").await, before, "{body}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn an_edit_recalculates_with_current_prices_and_touches_neither_stock_nor_items(
    pool: PgPool,
) {
    let w = world(pool).await;
    editable(&w).await;
    let stock_before = product_snapshot(&w.h.pool).await;
    let mut body = put_body(&["pa", "pb", "pa"]);
    body["tax"] = json!(10);
    let reply = put(&w, "e1", &body).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert_no_sensitive(&reply);
    let parsed = reply.json();
    assert_eq!(keys_of(&parsed), sorted(&["sale", "success"]));
    assert_eq!(parsed["success"], json!(true));
    let sale = settle_sale(parsed["sale"].clone());
    assert_eq!(keys_of(&sale), edited_keys());
    let products = by_id(sale["products"].as_array().unwrap().clone());
    assert_eq!(
        products,
        vec![product_json("pa", "100", 5), product_json("pb", "50.5", 2)]
    );
    assert_eq!(
        sale,
        json!({
            "id": "e1",
            "payment_method": "TARJETA",
            "source": "CAJA",
            "created_at": null,
            "userId": w.customer.id,
            "total": "275.55",
            "tax": "10",
            "loadedManually": false,
            "manualProducts": [{"quantity": 1, "title": "Viejo", "price": 1}],
            "paymentMethods": [],
            "items": stale_items(),
            "products": sale["products"],
            "user": {"id": w.customer.id, "name": w.customer.name, "email": w.customer.email},
        })
    );
    let row = sale_row(&w.h.pool, "e1").await.unwrap();
    assert_eq!(row["total_text"], json!("275.55"));
    assert_eq!(row["tax_text"], json!("10.00"));
    assert_eq!(row["items"], stale_items());
    assert_eq!(links_of(&w.h.pool, "e1").await, strs(&["pa", "pb"]));
    assert_eq!(product_snapshot(&w.h.pool).await, stock_before);
    assert_eq!(order_sale_id(&w.h.pool, "o1").await, Some("e1".to_string()));
    assert!(w.h.mailer.sent().is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn an_edit_uses_today_prices_not_the_ones_of_the_original_sale(pool: PgPool) {
    let w = world(pool).await;
    editable(&w).await;
    let first = put(&w, "e1", &put_body(&["pa"])).await;
    assert_eq!(first.status.as_u16(), 200, "{}", first.text());
    assert_eq!(total_of(&w, "e1").await, "100.00");
    set_price(&w.h.pool, "pa", "120.25").await;
    let second = put(&w, "e1", &put_body(&["pa"])).await;
    assert_eq!(second.status.as_u16(), 200, "{}", second.text());
    assert_eq!(total_of(&w, "e1").await, "120.25");
    assert_eq!(second.json()["sale"]["total"], json!("120.25"));
}

#[sqlx::test(migrations = "./migrations")]
async fn items_in_the_body_set_the_quantities_and_the_linked_products(pool: PgPool) {
    let w = world(pool).await;
    editable(&w).await;
    let cases: Vec<(Value, Vec<&str>, &str)> = vec![
        (
            json!([{"product_id": "pa", "quantity": 3}, {"product_id": "pb", "quantity": 2}]),
            vec!["pa", "pb"],
            "401.00",
        ),
        (
            json!([{"product_id": "pa", "quantity": 0}, {"product_id": "pb", "quantity": "2"}]),
            vec!["pa", "pb"],
            "201.00",
        ),
        (
            json!([{"product_id": "pa", "quantity": -4}]),
            vec!["pa"],
            "100.00",
        ),
        (json!([{"product_id": "pb"}]), vec!["pb"], "50.50"),
        (json!([]), vec!["pa"], "200.00"),
    ];
    for (items, links, total) in cases {
        let mut body = put_body(&["pa", "pa"]);
        body["items"] = items.clone();
        let reply = put(&w, "e1", &body).await;
        assert_eq!(reply.status.as_u16(), 200, "{items}: {}", reply.text());
        assert_eq!(total_of(&w, "e1").await, total, "{items}");
        assert_eq!(links_of(&w.h.pool, "e1").await, strs(&links), "{items}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_tax_is_read_loosely_and_defaults_to_zero(pool: PgPool) {
    let w = world(pool).await;
    editable(&w).await;
    let cases: Vec<(Option<Value>, &str, &str)> = vec![
        (None, "100.00", "0.00"),
        (Some(json!(21)), "121.00", "21.00"),
        (Some(json!("10")), "110.00", "10.00"),
        (Some(json!("abc")), "100.00", "0.00"),
        (Some(Value::Null), "100.00", "0.00"),
        (Some(json!(-10)), "90.00", "-10.00"),
        (Some(json!(150)), "250.00", "150.00"),
    ];
    for (tax, total, stored) in cases {
        let mut body = put_body(&["pa"]);
        if let Some(tax) = &tax {
            body["tax"] = tax.clone();
        }
        let reply = put(&w, "e1", &body).await;
        assert_eq!(reply.status.as_u16(), 200, "{tax:?}: {}", reply.text());
        let row = sale_row(&w.h.pool, "e1").await.unwrap();
        assert_eq!(row["total_text"], json!(total), "{tax:?}");
        assert_eq!(row["tax_text"], json!(stored), "{tax:?}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn edited_totals_are_exact_decimals_rounded_half_up(pool: PgPool) {
    let w = world(pool).await;
    editable(&w).await;
    let cases: Vec<(&str, f64, &str)> = vec![
        ("0.50", 1.0, "0.51"),
        ("0.10", 5.0, "0.11"),
        ("10.05", 5.0, "10.55"),
        ("0.05", -10.0, "0.05"),
        ("0.01", 50.0, "0.02"),
        ("8.25", 10.0, "9.08"),
    ];
    for (n, (price, tax, expected)) in cases.into_iter().enumerate() {
        let id = format!("r{n}");
        product(&w.h.pool, &id, price, 1).await;
        let mut body = put_body(&[id.as_str()]);
        body["tax"] = json!(tax);
        let reply = put(&w, "e1", &body).await;
        assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
        assert_eq!(total_of(&w, "e1").await, expected, "{price} tax {tax}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn manual_edits_replace_the_manual_products_and_unlink_the_catalog(pool: PgPool) {
    let w = world(pool).await;
    editable(&w).await;
    let manual = json!([
        {"quantity": 2, "title": "Corte", "price": 150.5},
        {"quantity": 1, "title": "Peinado", "price": 99.99},
    ]);
    let body = json!({
        "payment_method": "QR",
        "loadedManually": true,
        "manualProducts": manual,
        "tax": 0,
    });
    let reply = put(&w, "e1", &body).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let row = sale_row(&w.h.pool, "e1").await.unwrap();
    assert_eq!(row["total_text"], json!("400.99"));
    assert_eq!(row["loadedManually"], json!(true));
    assert_eq!(row["payment_method"], json!("QR"));
    assert_json_loose(&row["manualProducts"], &manual);
    assert_eq!(row["items"], stale_items());
    assert!(links_of(&w.h.pool, "e1").await.is_empty());
    assert_eq!(reply.json()["sale"]["products"], json!([]));
    assert_eq!(stock_of(&w.h.pool, "pz").await, 9);
}

#[sqlx::test(migrations = "./migrations")]
async fn manual_flag_with_product_ids_and_no_manual_products_zeroes_the_sale(pool: PgPool) {
    let w = world(pool).await;
    editable(&w).await;
    let body = json!({"payment_method": "QR", "product_ids": ["pa"], "loadedManually": true});
    let reply = put(&w, "e1", &body).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let row = sale_row(&w.h.pool, "e1").await.unwrap();
    assert_eq!(row["total_text"], json!("0.00"));
    assert_eq!(row["loadedManually"], json!(true));
    assert_eq!(row["manualProducts"], json!([]));
    assert!(links_of(&w.h.pool, "e1").await.is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn a_catalog_edit_keeps_the_stored_manual_products_and_clears_the_flag(pool: PgPool) {
    let w = world(pool).await;
    editable(&w).await;
    sqlx::query(r#"UPDATE "Sales" SET "loadedManually" = true WHERE id = 'e1'"#)
        .execute(&w.h.pool)
        .await
        .unwrap();
    let reply = put(&w, "e1", &put_body(&["pb"])).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let row = sale_row(&w.h.pool, "e1").await.unwrap();
    assert_eq!(row["loadedManually"], json!(false));
    assert_eq!(
        row["manualProducts"],
        json!([{"quantity": 1, "title": "Viejo", "price": 1}])
    );
    assert_eq!(links_of(&w.h.pool, "e1").await, strs(&["pb"]));
}

#[sqlx::test(migrations = "./migrations")]
async fn the_first_payment_method_wins_and_the_breakdown_is_replaced_or_cleared(pool: PgPool) {
    let w = world(pool).await;
    editable(&w).await;
    let breakdown = json!([{"method": "QR", "amount": 10}, {"method": "EFECTIVO", "amount": 5}]);
    let mut body = put_body(&["pa"]);
    body["payment_methods"] = breakdown.clone();
    let reply = put(&w, "e1", &body).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let row = sale_row(&w.h.pool, "e1").await.unwrap();
    assert_eq!(row["payment_method"], json!("QR"));
    assert_json_loose(&row["paymentMethods"], &breakdown);
    let reply = put(&w, "e1", &put_body(&["pa"])).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let row = sale_row(&w.h.pool, "e1").await.unwrap();
    assert_eq!(row["payment_method"], json!("TARJETA"));
    assert_eq!(row["paymentMethods"], json!([]));
    let mut body = put_body(&["pa"]);
    body["payment_methods"] = json!([]);
    body["payment_method"] = json!("NINGUNO");
    put(&w, "e1", &body).await;
    let row = sale_row(&w.h.pool, "e1").await.unwrap();
    assert_eq!(row["payment_method"], json!("NINGUNO"));
}

#[sqlx::test(migrations = "./migrations")]
async fn the_source_in_the_body_replaces_the_stored_one_otherwise_it_is_kept(pool: PgPool) {
    let w = world(pool).await;
    editable(&w).await;
    day_sale(&w.h.pool, "e2", -3, "10:00:00.000", "CAJA", "5").await;
    let reply = put(&w, "e1", &put_body(&["pa"])).await;
    assert_eq!(reply.json()["sale"]["source"], json!("CAJA"));
    let mut body = put_body(&["pa"]);
    body["source"] = json!("CAJA");
    let reply = put(&w, "e1", &body).await;
    assert_eq!(reply.json()["sale"]["source"], json!("CAJA"));
    let mut body = put_body(&["pa"]);
    body["source"] = json!("WEB");
    let reply = put(&w, "e2", &body).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert_eq!(
        sale_row(&w.h.pool, "e2").await.unwrap()["source"],
        json!("WEB")
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn created_at_becomes_now_without_a_sale_date(pool: PgPool) {
    let w = world(pool).await;
    editable(&w).await;
    assert!(!created_within_a_minute_of_now(&w.h.pool, "e1").await);
    for body in [put_body(&["pa"]), {
        let mut body = put_body(&["pa"]);
        body["sale_date"] = json!("");
        body
    }] {
        sqlx::query(
            r#"UPDATE "Sales" SET created_at = now() - interval '10 days' WHERE id = 'e1'"#,
        )
        .execute(&w.h.pool)
        .await
        .unwrap();
        let reply = put(&w, "e1", &body).await;
        assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
        assert!(
            created_within_a_minute_of_now(&w.h.pool, "e1").await,
            "{body}"
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_sale_date_moves_the_day_in_the_zone_and_keeps_the_current_time_of_day(pool: PgPool) {
    let w = world(pool).await;
    editable(&w).await;
    for date in ["2024-03-05", "2020-12-31", "2099-01-01", "2024-02-29"] {
        let mut body = put_body(&["pa"]);
        body["sale_date"] = json!(date);
        let reply = put(&w, "e1", &body).await;
        assert_eq!(reply.status.as_u16(), 200, "{date}: {}", reply.text());
        assert_eq!(created_local_date(&w.h.pool, "e1").await, date);
        let gap = created_time_gap_secs(&w.h.pool, "e1").await;
        assert!(gap < 120.0, "{date}: la hora se corrió {gap} s");
        let echoed = reply.json()["sale"]["created_at"].clone();
        assert!(is_iso_ms(&echoed), "{echoed}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_edited_sale_never_exposes_sensitive_user_data(pool: PgPool) {
    let w = world(pool).await;
    editable(&w).await;
    let reply = put(&w, "e1", &put_body(&["pa"])).await;
    assert_no_sensitive(&reply);
    let sale = reply.json()["sale"].clone();
    assert_eq!(keys_of(&sale["user"]), sorted(&["email", "id", "name"]));
    for product in sale["products"].as_array().unwrap() {
        assert_eq!(keys_of(product), sorted(&PRODUCT_KEYS));
    }
    sqlx::query(r#"UPDATE "Sales" SET "userId" = NULL WHERE id = 'e1'"#)
        .execute(&w.h.pool)
        .await
        .unwrap();
    let reply = put(&w, "e1", &put_body(&["pa"])).await;
    assert_eq!(reply.json()["sale"]["user"], Value::Null);
    assert_eq!(reply.json()["sale"]["userId"], Value::Null);
}

#[sqlx::test(migrations = "./migrations")]
async fn deleting_a_missing_sale_is_not_found(pool: PgPool) {
    let w = world(pool).await;
    editable(&w).await;
    let reply = remove(&w, "ghost").await;
    assert_sale_not_found(&reply);
    assert_eq!(sale_ids(&w.h.pool).await, strs(&["e1"]));
}

#[sqlx::test(migrations = "./migrations")]
async fn deleting_a_sale_unlinks_its_orders_and_gives_the_stock_back_to_nobody(pool: PgPool) {
    let w = world(pool).await;
    editable(&w).await;
    for (id, source) in [("d_caja", "CAJA"), ("d_web", "WEB")] {
        day_sale(&w.h.pool, id, -1, "10:00:00.000", source, "30").await;
        link(&w.h.pool, id, "pa").await;
        link(&w.h.pool, id, "pb").await;
        order(
            &w.h.pool,
            &format!("o_{id}_a"),
            Some(id),
            None,
            Some("r.png"),
        )
        .await;
        order(
            &w.h.pool,
            &format!("o_{id}_b"),
            Some(id),
            Some(w.customer.id),
            None,
        )
        .await;
    }
    order(&w.h.pool, "o_free", None, None, None).await;
    let stock = product_snapshot(&w.h.pool).await;
    let orders = order_count(&w.h.pool).await;
    for (id, source) in [("d_caja", "CAJA"), ("d_web", "WEB")] {
        let reply = remove(&w, id).await;
        assert_eq!(reply.status.as_u16(), 200, "{source}: {}", reply.text());
        assert_eq!(reply.json(), json!({"success": true}), "{source}");
        assert!(sale_row(&w.h.pool, id).await.is_none(), "{source}");
        assert!(links_of(&w.h.pool, id).await.is_empty(), "{source}");
        for suffix in ["a", "b"] {
            let order_id = format!("o_{id}_{suffix}");
            assert_eq!(
                order_sale_id(&w.h.pool, &order_id).await,
                None,
                "{order_id}"
            );
        }
        let again = remove(&w, id).await;
        assert_sale_not_found(&again);
    }
    assert_eq!(order_count(&w.h.pool).await, orders);
    assert_eq!(product_snapshot(&w.h.pool).await, stock);
    assert_eq!(sale_ids(&w.h.pool).await, strs(&["e1"]));
    assert_eq!(order_sale_id(&w.h.pool, "o1").await, Some("e1".to_string()));
    assert_eq!(links_of(&w.h.pool, "e1").await, strs(&["pz"]));
    assert!(w.h.mailer.sent().is_empty());
}
