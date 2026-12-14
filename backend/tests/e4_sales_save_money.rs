mod common;

use common::e1::*;
use common::e2::product;
use common::e3::*;
use common::e4::*;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;

const SAVE: &str = "/api/sales/save";

async fn save(w: &World, body: &Value) -> Reply {
    w.send_json("POST", SAVE, body).await
}

#[sqlx::test(migrations = "./migrations")]
async fn catalog_totals_use_exact_decimals_rounded_half_up_to_cents(pool: PgPool) {
    let w = world(pool).await;
    let cases: Vec<(&str, usize, f64, &str)> = vec![
        ("100.00", 1, 21.0, "121.00"),
        ("100.00", 1, 0.0, "100.00"),
        ("0.50", 1, 1.0, "0.51"),
        ("0.10", 1, 5.0, "0.11"),
        ("10.05", 1, 5.0, "10.55"),
        ("33.33", 3, 10.0, "109.99"),
        ("19.99", 1, 0.0, "19.99"),
        ("100.00", 1, -10.0, "90.00"),
        ("100.00", 1, 150.0, "250.00"),
        ("0.05", 1, -10.0, "0.05"),
        ("1234.56", 2, 7.5, "2654.30"),
        ("0.01", 1, 50.0, "0.02"),
        ("0.01", 3, 50.0, "0.05"),
        ("0.01", 1, 0.0, "0.01"),
        ("999999999.99", 1, 0.0, "999999999.99"),
        ("0.15", 7, 0.0, "1.05"),
        ("0.07", 1, 3.0, "0.07"),
        ("0.07", 1, 8.0, "0.08"),
        ("2.50", 1, 10.0, "2.75"),
        ("1.10", 3, 0.0, "3.30"),
        ("8.25", 1, 10.0, "9.08"),
    ];
    for (n, (price, count, tax, expected)) in cases.into_iter().enumerate() {
        let id = format!("m{n}");
        product(&w.h.pool, &id, price, 100).await;
        let ids: Vec<&str> = std::iter::repeat_n(id.as_str(), count).collect();
        let mut body = sale_body(&ids);
        body["tax"] = json!(tax);
        let sale = saved_id(&save(&w, &body).await);
        let row = sale_row(&w.h.pool, &sale).await.unwrap();
        assert_eq!(
            row["total_text"],
            json!(expected),
            "{price} x{count} tax {tax}"
        );
        assert_eq!(stock_of(&w.h.pool, &id).await, 100 - count as i32);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn manual_totals_use_exact_decimals_rounded_half_up_to_cents(pool: PgPool) {
    let w = world(pool).await;
    let cases: Vec<(i64, f64, f64, &str)> = vec![
        (1, 1.005, 0.0, "1.01"),
        (1, 2.675, 0.0, "2.68"),
        (3, 0.1, 0.0, "0.30"),
        (1, 8.325, 0.0, "8.33"),
        (1, 0.285, 0.0, "0.29"),
        (2, 0.005, 0.0, "0.01"),
        (3, 19.99, 21.0, "72.56"),
        (1, 0.5, 1.0, "0.51"),
        (7, 0.15, 0.0, "1.05"),
        (1, 12345.675, 0.0, "12345.68"),
        (10, 0.1, 0.0, "1.00"),
        (3, 33.33, 10.0, "109.99"),
        (1, 100.0, 21.0, "121.00"),
        (1, 0.01, 0.0, "0.01"),
    ];
    for (quantity, price, tax, expected) in cases {
        let mut body =
            manual_body(json!([{"quantity": quantity, "title": "Linea", "price": price}]));
        body["tax"] = json!(tax);
        let sale = saved_id(&save(&w, &body).await);
        let row = sale_row(&w.h.pool, &sale).await.unwrap();
        assert_eq!(
            row["total_text"],
            json!(expected),
            "{quantity} x {price} tax {tax}"
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn stored_tax_is_the_percentage_with_two_decimals(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "pa", "100.00", 100).await;
    let cases: Vec<(Option<f64>, &str)> = vec![
        (Some(21.0), "21.00"),
        (Some(5.5), "5.50"),
        (Some(0.0), "0.00"),
        (Some(-10.0), "-10.00"),
        (Some(0.005), "0.01"),
        (Some(2.345), "2.35"),
        (Some(150.0), "150.00"),
        (Some(99999.99), "99999.99"),
        (None, "0.00"),
    ];
    for (tax, expected) in cases {
        let mut body = sale_body(&["pa"]);
        if let Some(tax) = tax {
            body["tax"] = json!(tax);
        }
        let sale = saved_id(&save(&w, &body).await);
        let row = sale_row(&w.h.pool, &sale).await.unwrap();
        assert_eq!(row["tax_text"], json!(expected), "{tax:?}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn item_prices_are_line_totals_with_current_catalog_price(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "pa", "100.00", 10).await;
    product(&w.h.pool, "pb", "33.33", 10).await;
    let first = saved_id(&save(&w, &sale_body(&["pa", "pb", "pb", "pb"])).await);
    set_price(&w.h.pool, "pa", "200.00").await;
    let second = saved_id(&save(&w, &sale_body(&["pa"])).await);
    let row = sale_row(&w.h.pool, &first).await.unwrap();
    assert_eq!(row["total_text"], json!("199.99"));
    assert_json_loose(
        &row["items"],
        &json!([
            {"id": "pa", "title": "Producto pa", "price": 100.0, "quantity": 1, "options": []},
            {"id": "pb", "title": "Producto pb", "price": 33.33, "quantity": 1, "options": []},
            {"id": "pb", "title": "Producto pb", "price": 33.33, "quantity": 1, "options": []},
            {"id": "pb", "title": "Producto pb", "price": 33.33, "quantity": 1, "options": []},
        ]),
    );
    let later = sale_row(&w.h.pool, &second).await.unwrap();
    assert_eq!(later["total_text"], json!("200.00"));
    let untouched = sale_row(&w.h.pool, &first).await.unwrap();
    assert_eq!(untouched["total_text"], json!("199.99"));
}

#[sqlx::test(migrations = "./migrations")]
async fn payments_are_stored_without_being_checked_against_the_total(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "pa", "100.00", 10).await;
    let mut body = sale_body(&["pa"]);
    body["payment_methods"] = json!([
        {"method": "EFECTIVO", "amount": 7},
        {"method": "QR", "amount": 12345.67},
    ]);
    let sale = saved_id(&save(&w, &body).await);
    let row = sale_row(&w.h.pool, &sale).await.unwrap();
    assert_eq!(row["total_text"], json!("100.00"));
    assert_json_loose(
        &row["paymentMethods"],
        &json!([
            {"method": "EFECTIVO", "amount": 7},
            {"method": "QR", "amount": 12345.67},
        ]),
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn whole_numbers_written_with_a_decimal_point_are_valid_integers(pool: PgPool) {
    let w = world(pool).await;
    let raw = r#"{"payment_method":"EFECTIVO","source":"CAJA","product_ids":[],"loadedManually":true,"manualProducts":[{"quantity":2.0,"title":"Linea","price":10.0}],"tax":0.0}"#;
    let reply =
        w.h.send(authed("POST", SAVE, &w.admin.token).json_body(raw))
            .await;
    let sale = saved_id(&reply);
    let row = sale_row(&w.h.pool, &sale).await.unwrap();
    assert_eq!(row["total_text"], json!("20.00"));
    assert_json_loose(
        &row["items"],
        &json!([{"id": "", "title": "Linea", "price": 20, "quantity": 2}]),
    );
}
