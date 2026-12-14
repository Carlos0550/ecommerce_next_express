mod common;

use common::e1::*;
use common::e2::product;
use common::e3::*;
use common::e4::*;
use serde_json::json;
use sqlx::PgPool;

const LIST: &str = "/api/sales";
const ANALYTICS: &str = "/api/sales/analytics";

async fn march_sales(pool: &PgPool) {
    for (id, instant) in [
        ("r0", "2026-03-03 02:59:59.999+00"),
        ("r1", "2026-03-03 15:00:00+00"),
        ("r2", "2026-03-04 03:00:00+00"),
    ] {
        quick_sale(pool, id, &at(instant), "CAJA", "10").await;
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn unparseable_range_dates_are_ignored_in_the_listing(pool: PgPool) {
    let w = world(pool).await;
    day_sale(&w.h.pool, "t1", 0, "10:00:00.000", "CAJA", "5").await;
    day_sale(&w.h.pool, "y1", -1, "10:00:00.000", "CAJA", "5").await;
    let today = local_day(&w.h.pool, 0).await;
    for query in [
        "start_date=abc",
        "end_date=abc",
        "start_date=abc&end_date=abc",
        "start_date=2024-1-5&end_date=20240105",
        "start_date=&end_date=",
        "start_date=hoy",
    ] {
        let reply = w.get(&format!("{LIST}?{query}")).await;
        assert_eq!(sale_ids_of(&reply), strs(&["t1"]), "{query}");
        let pagination = reply.json()["pagination"].clone();
        assert_eq!(pagination["start_date"], json!(today), "{query}");
        assert_eq!(pagination["end_date"], json!(today), "{query}");
    }
    let reply = w
        .get(&format!("{LIST}?start_date=abc&end_date={today}"))
        .await;
    assert_eq!(sale_ids_of(&reply), strs(&["t1"]));
}

#[sqlx::test(migrations = "./migrations")]
async fn impossible_calendar_dates_roll_over_like_dayjs(pool: PgPool) {
    let w = world(pool).await;
    march_sales(&w.h.pool).await;
    let cases = [
        ("2026-02-31", "2026-03-03", vec!["r1"]),
        ("2026-02-30", "2026-03-02", vec!["r0"]),
        ("2026-03-03", "2026-03-03", vec!["r1"]),
        ("2026-02-29", "2026-03-01", vec![]),
        ("2026-13-45", "2027-02-14", vec![]),
    ];
    for (given, shown, ids) in cases {
        let uri = format!("{LIST}?start_date={given}&end_date={given}");
        let reply = w.get(&uri).await;
        assert_eq!(sale_ids_of(&reply), strs(&ids), "{given}");
        let pagination = reply.json()["pagination"].clone();
        assert_eq!(pagination["start_date"], json!(shown), "{given}");
        assert_eq!(pagination["end_date"], json!(shown), "{given}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn analytics_ignores_bad_dates_and_rolls_over_impossible_ones(pool: PgPool) {
    let w = world(pool).await;
    let today = local_day(&w.h.pool, 0).await;
    let reply = w
        .get(&format!("{ANALYTICS}?start_date=abc&end_date=abc"))
        .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let range = reply.json()["analytics"]["range"].clone();
    assert_eq!(range["end_date"], json!(today));
    assert_eq!(range["days"], json!(31));
    let reply = w
        .get(&format!(
            "{ANALYTICS}?start_date=2026-02-31&end_date=2026-02-31"
        ))
        .await;
    let range = reply.json()["analytics"]["range"].clone();
    assert_eq!(
        range,
        json!({"start_date": "2026-03-03", "end_date": "2026-03-03", "days": 1})
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn an_unparseable_sale_date_in_an_edit_is_an_internal_error(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "pa", "100.00", 5).await;
    day_sale(&w.h.pool, "e1", -3, "10:00:00.000", "CAJA", "7").await;
    let before = sale_row(&w.h.pool, "e1").await;
    for text in ["garbage", "2024-1-5", "20240105", "hoy"] {
        let mut body = put_body(&["pa"]);
        body["sale_date"] = json!(text);
        let reply = w.send_json("PUT", "/api/sales/e1", &body).await;
        assert_app_error(&reply, 500, "internal_error", "Invalid time value");
        assert_eq!(sale_row(&w.h.pool, "e1").await, before, "{text}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn an_edit_sale_date_that_does_not_exist_rolls_over(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "pa", "100.00", 5).await;
    day_sale(&w.h.pool, "e1", -3, "10:00:00.000", "CAJA", "7").await;
    for (given, stored) in [
        ("2024-02-31", "2024-03-02"),
        ("2024-03-05 10:00", "2024-03-05"),
    ] {
        let mut body = put_body(&["pa"]);
        body["sale_date"] = json!(given);
        let reply = w.send_json("PUT", "/api/sales/e1", &body).await;
        assert_eq!(reply.status.as_u16(), 200, "{given}: {}", reply.text());
        assert_eq!(created_local_date(&w.h.pool, "e1").await, stored, "{given}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn an_edit_with_an_unknown_product_is_a_not_found_and_changes_nothing(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "pa", "100.00", 5).await;
    day_sale(&w.h.pool, "e1", -3, "10:00:00.000", "CAJA", "7").await;
    link(&w.h.pool, "e1", "pa").await;
    let before = sale_row(&w.h.pool, "e1").await;
    let reply = w
        .send_json("PUT", "/api/sales/e1", &put_body(&["pa", "fantasma"]))
        .await;
    assert_app_error(&reply, 404, "not_found", "Recurso no encontrado");
    assert_eq!(sale_row(&w.h.pool, "e1").await, before);
    assert_eq!(links_of(&w.h.pool, "e1").await, strs(&["pa"]));
}

#[sqlx::test(migrations = "./migrations")]
async fn amounts_beyond_the_column_range_are_rejected_over_http(pool: PgPool) {
    let w = world(pool).await;
    let bodies = [
        manual_body(json!([{"quantity": 1, "title": "X", "price": 1e30}])),
        manual_body(json!([{"quantity": 1, "title": "X", "price": 1e11}])),
        manual_body(json!([{"quantity": 4000000000i64, "title": "X", "price": 4e9}])),
    ];
    for body in bodies {
        let reply = w.send_json("POST", "/api/sales/save", &body).await;
        assert_app_error(&reply, 400, "database_error", "Error de base de datos");
    }
    assert_eq!(sale_count(&w.h.pool).await, 0);
    day_sale(&w.h.pool, "e1", -3, "10:00:00.000", "CAJA", "7").await;
    let before = sale_row(&w.h.pool, "e1").await;
    let huge = json!({
        "payment_method": "QR",
        "loadedManually": true,
        "manualProducts": [{"quantity": 1, "title": "X", "price": 1e11}],
    });
    let reply = w.send_json("PUT", "/api/sales/e1", &huge).await;
    assert_app_error(&reply, 400, "database_error", "Error de base de datos");
    assert_eq!(sale_row(&w.h.pool, "e1").await, before);
}
