mod common;

use common::e2::{category, product};
use common::e3::*;
use common::e4::*;
use serde_json::{Value, json};
use sqlx::PgPool;

const ANALYTICS: &str = "/api/sales/analytics";

struct S<'a> {
    id: &'a str,
    offset: i32,
    time: &'a str,
    method: &'a str,
    source: &'a str,
    total: &'a str,
    tax: &'a str,
    manual: bool,
    items: Value,
    products: Vec<&'a str>,
}

impl<'a> S<'a> {
    fn at(id: &'a str, offset: i32, time: &'a str, total: &'a str, items: Value) -> Self {
        Self {
            id,
            offset,
            time,
            method: "EFECTIVO",
            source: "CAJA",
            total,
            tax: "0",
            manual: false,
            items,
            products: Vec::new(),
        }
    }
}

async fn put(pool: &PgPool, s: &S<'_>) {
    let created = local_at(s.offset, s.time);
    seed_sale(
        pool,
        &SaleSeed {
            method: s.method,
            source: s.source,
            total: s.total,
            tax: s.tax,
            manual: s.manual,
            items: s.items.clone(),
            ..SaleSeed::new(s.id, &created)
        },
    )
    .await;
    for product in &s.products {
        link(pool, s.id, product).await;
    }
}

fn line(id: &str, price: Value, quantity: Option<i64>) -> Value {
    let mut item = json!({"id": id, "title": format!("Producto {id}"), "price": price});
    if let Some(quantity) = quantity {
        item["quantity"] = json!(quantity);
    }
    item
}

fn hours(filled: &[(usize, i64, Value)]) -> Value {
    Value::Array(
        (0..24)
            .map(|hour| {
                let (count, revenue) = filled
                    .iter()
                    .find(|(h, _, _)| *h == hour)
                    .map(|(_, c, r)| (*c, r.clone()))
                    .unwrap_or((0, json!(0)));
                json!({"hour": hour, "count": count, "revenue": revenue})
            })
            .collect(),
    )
}

fn by_day(days: &[String], filled: &[(usize, i64, Value)]) -> Value {
    Value::Array(
        days.iter()
            .enumerate()
            .map(|(n, date)| {
                let (count, revenue) = filled
                    .iter()
                    .find(|(i, _, _)| *i == n)
                    .map(|(_, c, r)| (*c, r.clone()))
                    .unwrap_or((0, json!(0)));
                json!({"date": date, "count": count, "revenue": revenue})
            })
            .collect(),
    )
}

fn no_day() -> Value {
    json!({"date": "", "revenue": 0, "count": 0})
}

async fn range_days(pool: &PgPool, from: i32, to: i32) -> Vec<String> {
    let mut out = Vec::new();
    for offset in from..=to {
        out.push(local_day(pool, offset).await);
    }
    out
}

async fn analytics(w: &World, query: &str) -> Value {
    let reply = w.get(&format!("{ANALYTICS}{query}")).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let body = reply.json();
    assert_eq!(keys_of(&body), sorted(&["analytics", "success"]));
    assert_eq!(body["success"], json!(true));
    body["analytics"].clone()
}

async fn week_data(pool: &PgPool) {
    category(pool, "c1", "Ropa").await;
    category(pool, "c2", "Hogar").await;
    category(pool, "c3", "Vieja").await;
    set_category_status(pool, "c3", "inactive").await;
    for (id, cat) in [
        ("pa", Some("c1")),
        ("pb", Some("c2")),
        ("pc", None),
        ("pd", Some("c3")),
    ] {
        product(pool, id, "10.00", 5).await;
        if let Some(cat) = cat {
            set_category(pool, id, cat).await;
        }
    }
    let rows = vec![
        S {
            products: vec!["pa", "pb"],
            ..S::at(
                "s1",
                -6,
                "00:00:00.000",
                "1000",
                json!([
                    line("pa", json!(600), Some(4)),
                    line("pb", json!(400), Some(5))
                ]),
            )
        },
        S {
            method: "TARJETA",
            source: "WEB",
            tax: "21",
            products: vec!["pa", "pc"],
            ..S::at(
                "s2",
                -6,
                "23:30:00.000",
                "1210",
                json!([
                    line("pa", json!(900), Some(2)),
                    line("pc", json!(100), Some(3))
                ]),
            )
        },
        S {
            method: "QR",
            manual: true,
            ..S::at(
                "s3",
                -3,
                "14:00:00.000",
                "500",
                json!([
                    {"id": "", "title": "Servicio", "price": 300, "quantity": 1},
                    {"id": "", "title": "Otro", "price": 200, "quantity": 3},
                ]),
            )
        },
        S {
            tax: "5",
            products: vec!["pd"],
            ..S::at(
                "s4",
                0,
                "23:59:59.999",
                "250.5",
                json!([
                    line("pd", json!(150.5), Some(2)),
                    {"id": "pe", "title": "Extra", "price": 100, "quantity": 1},
                ]),
            )
        },
        S::at(
            "p1",
            -8,
            "12:00:00.000",
            "400",
            json!([line("pa", json!(400), Some(1))]),
        ),
        S::at(
            "p2",
            -13,
            "00:00:00.000",
            "600",
            json!([
                line("pa", json!(300), Some(3)),
                line("pb", json!(300), Some(0)),
                line("pb", json!(0), None),
            ]),
        ),
        S::at(
            "p3",
            -7,
            "23:59:59.999",
            "100",
            json!([line("pb", json!(100), Some(2))]),
        ),
        S::at(
            "x1",
            -14,
            "23:59:59.999",
            "99999",
            json!([line("pa", json!(99999), Some(50))]),
        ),
        S::at(
            "x2",
            1,
            "00:00:00.000",
            "77777",
            json!([line("pa", json!(77777), Some(50))]),
        ),
    ];
    for row in &rows {
        put(pool, row).await;
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_week_report_matches_the_hand_computed_figures(pool: PgPool) {
    let w = world(pool).await;
    week_data(&w.h.pool).await;
    let days = range_days(&w.h.pool, -6, 0).await;
    let query = format!("?start_date={}&end_date={}", days[0], days[6]);
    let actual = analytics(&w, &query).await;
    let expected = json!({
        "range": {"start_date": days[0], "end_date": days[6], "days": 7},
        "totals": {
            "sales_count": 4,
            "revenue_total": 2960.5,
            "avg_order_value": 740.125,
            "total_units_sold": 21,
            "total_tax_collected": 221.92857142857144,
            "best_day": {"date": days[0], "revenue": 2210, "count": 2},
            "worst_day": {"date": days[6], "revenue": 250.5, "count": 1},
        },
        "previous": {"sales_count": 3, "revenue_total": 1100, "total_units_sold": 8},
        "growth": {
            "revenue_percent": 169.13636363636363,
            "count_percent": 33.33333333333333,
            "units_percent": 162.5,
        },
        "timeseries": {"by_day": by_day(&days, &[
            (0, 2, json!(2210)),
            (3, 1, json!(500)),
            (6, 1, json!(250.5)),
        ])},
        "breakdowns": {
            "payment_methods": [
                {"method": "EFECTIVO", "count": 2, "revenue": 1250.5},
                {"method": "TARJETA", "count": 1, "revenue": 1210},
                {"method": "QR", "count": 1, "revenue": 500},
            ],
            "sources": [
                {"source": "CAJA", "count": 3, "revenue": 1750.5},
                {"source": "WEB", "count": 1, "revenue": 1210},
            ],
            "by_category": [
                {"category_id": "c1", "name": "Ropa", "count": 2, "revenue": 2210},
                {"category_id": "sin_categoria", "name": "Sin categoría", "count": 3, "revenue": 1710},
                {"category_id": "c2", "name": "Hogar", "count": 1, "revenue": 1000},
            ],
            "by_hour": hours(&[
                (0, 1, json!(1000)),
                (14, 1, json!(500)),
                (23, 2, json!(1460.5)),
            ]),
        },
        "top_products": [
            {"product_id": "pa", "title": "Producto pa", "quantity_sold": 6, "revenue": 1500},
            {"product_id": "pb", "title": "Producto pb", "quantity_sold": 5, "revenue": 400},
            {"product_id": "manual", "title": "Servicio", "quantity_sold": 4, "revenue": 500},
            {"product_id": "pc", "title": "Producto pc", "quantity_sold": 3, "revenue": 100},
            {"product_id": "pd", "title": "Producto pd", "quantity_sold": 2, "revenue": 150.5},
        ],
    });
    assert_numbers(&actual, &expected, "analytics");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_default_range_is_the_last_31_days_with_the_matching_previous_period(pool: PgPool) {
    let w = world(pool).await;
    let one = |id: &str, qty: i64| json!([line(id, json!(10), Some(qty))]);
    for row in [
        S::at("cur_a", -30, "00:00:00.000", "10", one("x", 2)),
        S::at("cur_b", 0, "12:00:00.000", "20", one("x", 1)),
        S::at("prev_a", -31, "23:59:59.999", "5", one("x", 1)),
        S::at("prev_b", -61, "00:00:00.000", "15", one("x", 3)),
        S::at("out_old", -62, "23:59:59.999", "1000", one("x", 9)),
        S::at("out_new", 1, "00:00:00.000", "2000", one("x", 9)),
    ] {
        put(&w.h.pool, &row).await;
    }
    let days = range_days(&w.h.pool, -30, 0).await;
    let actual = analytics(&w, "").await;
    let expected = json!({
        "range": {"start_date": days[0], "end_date": days[30], "days": 31},
        "totals": {
            "sales_count": 2,
            "revenue_total": 30,
            "avg_order_value": 15,
            "total_units_sold": 3,
            "total_tax_collected": 0,
            "best_day": {"date": days[30], "revenue": 20, "count": 1},
            "worst_day": {"date": days[0], "revenue": 10, "count": 1},
        },
        "previous": {"sales_count": 2, "revenue_total": 20, "total_units_sold": 4},
        "growth": {"revenue_percent": 50, "count_percent": 0, "units_percent": -25},
        "timeseries": {"by_day": by_day(&days, &[(0, 1, json!(10)), (30, 1, json!(20))])},
        "breakdowns": {
            "payment_methods": [{"method": "EFECTIVO", "count": 2, "revenue": 30}],
            "sources": [{"source": "CAJA", "count": 2, "revenue": 30}],
            "by_category": [],
            "by_hour": hours(&[(0, 1, json!(10)), (12, 1, json!(20))]),
        },
        "top_products": [
            {"product_id": "x", "title": "Producto x", "quantity_sold": 3, "revenue": 20},
        ],
    });
    assert_numbers(&actual, &expected, "analytics");
}

#[sqlx::test(migrations = "./migrations")]
async fn partial_ranges_fill_the_missing_end_with_the_defaults(pool: PgPool) {
    let w = world(pool).await;
    let days = range_days(&w.h.pool, -30, 0).await;
    let cases: Vec<(String, usize, usize)> = vec![
        (format!("?start_date={}", days[27]), 27, 30),
        (format!("?end_date={}", days[25]), 0, 25),
        (format!("?start_date={0}&end_date={0}", days[10]), 10, 10),
        (String::new(), 0, 30),
    ];
    for (query, first, last) in cases {
        let actual = analytics(&w, &query).await;
        assert_eq!(
            actual["range"],
            json!({"start_date": days[first], "end_date": days[last], "days": last - first + 1}),
            "{query}"
        );
        let series = actual["timeseries"]["by_day"].as_array().unwrap();
        assert_eq!(series.len(), last - first + 1, "{query}");
        assert_eq!(series[0]["date"], json!(days[first]), "{query}");
        assert_eq!(
            series[series.len() - 1]["date"],
            json!(days[last]),
            "{query}"
        );
        assert_eq!(
            actual["breakdowns"]["by_hour"].as_array().unwrap().len(),
            24
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn with_no_sales_anywhere_every_figure_is_zero_and_the_lists_are_empty(pool: PgPool) {
    let w = world(pool).await;
    let days = range_days(&w.h.pool, -2, 0).await;
    let query = format!("?start_date={}&end_date={}", days[0], days[2]);
    let actual = analytics(&w, &query).await;
    let expected = json!({
        "range": {"start_date": days[0], "end_date": days[2], "days": 3},
        "totals": {
            "sales_count": 0,
            "revenue_total": 0,
            "avg_order_value": 0,
            "total_units_sold": 0,
            "total_tax_collected": 0,
            "best_day": no_day(),
            "worst_day": no_day(),
        },
        "previous": {"sales_count": 0, "revenue_total": 0, "total_units_sold": 0},
        "growth": {"revenue_percent": 0, "count_percent": 0, "units_percent": 0},
        "timeseries": {"by_day": by_day(&days, &[])},
        "breakdowns": {
            "payment_methods": [],
            "sources": [],
            "by_category": [],
            "by_hour": hours(&[]),
        },
        "top_products": [],
    });
    assert_numbers(&actual, &expected, "analytics");
}

#[sqlx::test(migrations = "./migrations")]
async fn growth_is_100_when_only_the_current_period_has_sales(pool: PgPool) {
    let w = world(pool).await;
    put(
        &w.h.pool,
        &S::at(
            "now",
            0,
            "10:00:00.000",
            "40",
            json!([line("x", json!(40), Some(2))]),
        ),
    )
    .await;
    let days = range_days(&w.h.pool, -2, 0).await;
    let query = format!("?start_date={}&end_date={}", days[0], days[2]);
    let actual = analytics(&w, &query).await;
    assert_numbers(
        &actual["growth"],
        &json!({"revenue_percent": 100, "count_percent": 100, "units_percent": 100}),
        "growth",
    );
    assert_numbers(
        &actual["previous"],
        &json!({"sales_count": 0, "revenue_total": 0, "total_units_sold": 0}),
        "previous",
    );
    assert_numbers(
        &actual["totals"]["best_day"],
        &json!({"date": days[2], "revenue": 40, "count": 1}),
        "best",
    );
    assert_numbers(
        &actual["totals"]["worst_day"],
        &actual["totals"]["best_day"],
        "worst",
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn growth_is_minus_100_when_only_the_previous_period_has_sales(pool: PgPool) {
    let w = world(pool).await;
    put(
        &w.h.pool,
        &S::at(
            "before",
            -4,
            "10:00:00.000",
            "50",
            json!([line("x", json!(50), Some(1))]),
        ),
    )
    .await;
    let days = range_days(&w.h.pool, -2, 0).await;
    let query = format!("?start_date={}&end_date={}", days[0], days[2]);
    let actual = analytics(&w, &query).await;
    assert_numbers(
        &actual["growth"],
        &json!({"revenue_percent": -100, "count_percent": -100, "units_percent": -100}),
        "growth",
    );
    assert_numbers(
        &actual["previous"],
        &json!({"sales_count": 1, "revenue_total": 50, "total_units_sold": 1}),
        "previous",
    );
    assert_eq!(actual["totals"]["sales_count"], json!(0));
    assert_eq!(actual["totals"]["best_day"], no_day());
    assert_eq!(actual["totals"]["worst_day"], no_day());
}

#[sqlx::test(migrations = "./migrations")]
async fn tax_collected_only_counts_sales_with_a_positive_percentage(pool: PgPool) {
    let w = world(pool).await;
    for row in [
        S {
            tax: "21",
            ..S::at(
                "t1",
                0,
                "09:00:00.000",
                "121",
                json!([line("x", json!(121), Some(1))]),
            )
        },
        S {
            tax: "0",
            ..S::at(
                "t2",
                0,
                "10:00:00.000",
                "500",
                json!([line("x", json!(500), Some(1))]),
            )
        },
        S {
            tax: "-10",
            ..S::at(
                "t3",
                0,
                "11:00:00.000",
                "900",
                json!([line("x", json!(900), Some(1))]),
            )
        },
        S {
            tax: "5",
            ..S::at(
                "t4",
                0,
                "12:00:00.000",
                "105",
                json!([line("x", json!(105), Some(1))]),
            )
        },
    ] {
        put(&w.h.pool, &row).await;
    }
    let today = local_day(&w.h.pool, 0).await;
    let actual = analytics(&w, &format!("?start_date={today}&end_date={today}")).await;
    assert_numbers(&actual["totals"]["total_tax_collected"], &json!(26), "tax");
    assert_numbers(&actual["totals"]["revenue_total"], &json!(1626), "revenue");
    assert_numbers(&actual["totals"]["avg_order_value"], &json!(406.5), "avg");
}

#[sqlx::test(migrations = "./migrations")]
async fn hours_and_days_follow_the_local_clock_not_utc(pool: PgPool) {
    let w = world(pool).await;
    let items = json!([line("x", json!(1), Some(1))]);
    for row in [
        S::at("h0", -1, "00:00:00.000", "1", items.clone()),
        S::at("h2", -1, "02:59:59.999", "2", items.clone()),
        S::at("h3", -1, "03:00:00.000", "4", items.clone()),
        S::at("h21", -1, "21:00:00.000", "8", items.clone()),
        S::at("h23", -1, "23:59:59.999", "16", items),
    ] {
        put(&w.h.pool, &row).await;
    }
    let days = range_days(&w.h.pool, -1, -1).await;
    let query = format!("?start_date={0}&end_date={0}", days[0]);
    let actual = analytics(&w, &query).await;
    assert_numbers(
        &actual["breakdowns"]["by_hour"],
        &hours(&[
            (0, 1, json!(1)),
            (2, 1, json!(2)),
            (3, 1, json!(4)),
            (21, 1, json!(8)),
            (23, 1, json!(16)),
        ]),
        "by_hour",
    );
    assert_numbers(
        &actual["timeseries"]["by_day"],
        &by_day(&days, &[(0, 5, json!(31))]),
        "by_day",
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn manual_items_group_under_a_single_product_and_fall_back_to_titles_and_quantity_one(
    pool: PgPool,
) {
    let w = world(pool).await;
    put(
        &w.h.pool,
        &S {
            manual: true,
            ..S::at(
                "m1",
                0,
                "10:00:00.000",
                "70",
                json!([
                    {"id": "", "title": "Corte", "price": 30, "quantity": 2},
                    {"id": "", "title": "Tinte", "price": 40},
                    {"id": "pz", "price": 5, "quantity": 0},
                ]),
            )
        },
    )
    .await;
    let today = local_day(&w.h.pool, 0).await;
    let actual = analytics(&w, &format!("?start_date={today}&end_date={today}")).await;
    assert_numbers(
        &actual["top_products"],
        &json!([
            {"product_id": "manual", "title": "Corte", "quantity_sold": 3, "revenue": 70},
            {"product_id": "pz", "title": "Producto", "quantity_sold": 1, "revenue": 5},
        ]),
        "top",
    );
    assert_numbers(&actual["totals"]["total_units_sold"], &json!(4), "units");
    assert_numbers(
        &actual["breakdowns"]["by_category"],
        &json!([
            {"category_id": "sin_categoria", "name": "Sin categoría", "count": 3, "revenue": 70},
        ]),
        "by_category",
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn only_active_categories_are_reported(pool: PgPool) {
    let w = world(pool).await;
    category(&w.h.pool, "ca", "Activa").await;
    category(&w.h.pool, "cb", "Borrada").await;
    set_category_status(&w.h.pool, "cb", "deleted").await;
    for (id, cat) in [("pa", "ca"), ("pb", "cb")] {
        product(&w.h.pool, id, "10.00", 5).await;
        set_category(&w.h.pool, id, cat).await;
    }
    put(
        &w.h.pool,
        &S {
            products: vec!["pa", "pb"],
            ..S::at(
                "v1",
                0,
                "10:00:00.000",
                "300",
                json!([line("pa", json!(300), Some(1))]),
            )
        },
    )
    .await;
    put(
        &w.h.pool,
        &S {
            products: vec!["pb"],
            ..S::at(
                "v2",
                0,
                "11:00:00.000",
                "700",
                json!([line("pb", json!(700), Some(1))]),
            )
        },
    )
    .await;
    let today = local_day(&w.h.pool, 0).await;
    let actual = analytics(&w, &format!("?start_date={today}&end_date={today}")).await;
    assert_numbers(
        &actual["breakdowns"]["by_category"],
        &json!([{"category_id": "ca", "name": "Activa", "count": 1, "revenue": 300}]),
        "by_category",
    );
}
