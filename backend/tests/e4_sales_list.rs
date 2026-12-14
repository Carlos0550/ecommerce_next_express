mod common;

use common::e2::{category, product, product_json};
use common::e3::*;
use common::e4::*;
use serde_json::{Value, json};
use sqlx::PgPool;

const LIST: &str = "/api/sales";

type RangeCase<'a> = (Option<i32>, Option<i32>, Vec<&'a str>, Value);
type PageCase<'a> = (&'a str, Vec<&'a str>, i64, i64, i64, bool, bool);

fn pagination(
    total: i64,
    page: i64,
    limit: i64,
    pages: i64,
    flags: (bool, bool),
    range: (&str, &str),
) -> Value {
    let (next, prev) = flags;
    let (start, end) = range;
    json!({
        "total": total,
        "page": page,
        "limit": limit,
        "totalPages": pages,
        "hasNextPage": next,
        "hasPrevPage": prev,
        "start_date": start,
        "end_date": end,
    })
}

async fn days(pool: &PgPool, from: i32, to: i32) -> Vec<String> {
    let mut out = Vec::new();
    for offset in from..=to {
        out.push(local_day(pool, offset).await);
    }
    out
}

#[sqlx::test(migrations = "./migrations")]
async fn default_range_is_today_in_the_app_timezone(pool: PgPool) {
    let w = world(pool).await;
    day_sale(&w.h.pool, "y_late", -1, "23:59:59.999", "CAJA", "1").await;
    day_sale(&w.h.pool, "t_early", 0, "00:00:00.000", "CAJA", "100").await;
    day_sale(&w.h.pool, "t_late", 0, "23:59:59.999", "WEB", "250.5").await;
    day_sale(&w.h.pool, "tm_early", 1, "00:00:00.000", "CAJA", "7").await;
    let reply = w.get(LIST).await;
    assert_eq!(sale_ids_of(&reply), strs(&["t_late", "t_early"]));
    let today = local_day(&w.h.pool, 0).await;
    let body = reply.json();
    assert_eq!(
        body["pagination"],
        pagination(
            2,
            1,
            10,
            1,
            (false, false),
            (today.as_str(), today.as_str())
        )
    );
    assert_eq!(body["totalSalesByDate"], json!("350.5"));
}

#[sqlx::test(migrations = "./migrations")]
async fn explicit_ranges_cut_at_local_midnight_on_both_ends(pool: PgPool) {
    let w = world(pool).await;
    for (id, offset, time, total) in [
        ("a", -4, "23:59:59.999", "1"),
        ("b", -3, "00:00:00.000", "2"),
        ("c", -2, "12:00:00.000", "4"),
        ("c2", -2, "22:30:00.000", "32"),
        ("d", -1, "23:59:59.999", "8"),
        ("e", 0, "00:00:00.000", "16"),
    ] {
        day_sale(&w.h.pool, id, offset, time, "CAJA", total).await;
    }
    let day = days(&w.h.pool, -4, 0).await;
    let at = |offset: i32| day[(offset + 4) as usize].as_str();
    let today = at(0);
    let cases: Vec<RangeCase> = vec![
        (Some(-3), Some(-1), vec!["d", "c2", "c", "b"], json!("46")),
        (Some(-3), Some(-3), vec!["b"], json!("2")),
        (Some(-2), Some(-2), vec!["c2", "c"], json!("36")),
        (Some(-1), Some(-1), vec!["d"], json!("8")),
        (Some(-4), Some(-4), vec!["a"], json!("1")),
        (Some(0), Some(0), vec!["e"], json!("16")),
        (Some(-3), None, vec!["e", "d", "c2", "c", "b"], json!("62")),
        (
            Some(-4),
            Some(0),
            vec!["e", "d", "c2", "c", "b", "a"],
            json!("63"),
        ),
        (None, Some(-1), vec![], json!(0)),
        (Some(0), Some(-3), vec![], json!(0)),
    ];
    for (start, end, ids, sum) in cases {
        let mut query = Vec::new();
        if let Some(start) = start {
            query.push(format!("start_date={}", at(start)));
        }
        if let Some(end) = end {
            query.push(format!("end_date={}", at(end)));
        }
        let uri = format!("{LIST}?{}", query.join("&"));
        let reply = w.get(&uri).await;
        assert_eq!(sale_ids_of(&reply), strs(&ids), "{uri}");
        let body = reply.json();
        let first = start.map(at).unwrap_or(today);
        let last = end.map(at).unwrap_or(today);
        assert_eq!(
            body["pagination"],
            pagination(ids.len() as i64, 1, 10, 1, (false, false), (first, last)),
            "{uri}"
        );
        assert_eq!(body["totalSalesByDate"], sum, "{uri}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn pending_true_keeps_only_web_sales_and_their_total(pool: PgPool) {
    let w = world(pool).await;
    day_sale(&w.h.pool, "s1", 0, "01:00:00.000", "WEB", "10").await;
    day_sale(&w.h.pool, "s2", 0, "02:00:00.000", "CAJA", "20").await;
    day_sale(&w.h.pool, "s3", 0, "03:00:00.000", "WEB", "30").await;
    let on = ["true", "TRUE", "%20true%20", "True", "tRuE", "%09true"];
    for value in on {
        let reply = w.get(&format!("{LIST}?pending={value}")).await;
        assert_eq!(sale_ids_of(&reply), strs(&["s3", "s1"]), "{value}");
        let body = reply.json();
        assert_eq!(body["pagination"]["total"], json!(2), "{value}");
        assert_eq!(body["totalSalesByDate"], json!("40"), "{value}");
    }
    let off = ["false", "1", "yes", "", "truee", "t%20rue", "0"];
    for value in off {
        let reply = w.get(&format!("{LIST}?pending={value}")).await;
        assert_eq!(sale_ids_of(&reply), strs(&["s3", "s2", "s1"]), "{value}");
        assert_eq!(reply.json()["totalSalesByDate"], json!("60"), "{value}");
    }
    let reply = w.get(LIST).await;
    assert_eq!(sale_ids_of(&reply), strs(&["s3", "s2", "s1"]));
}

#[sqlx::test(migrations = "./migrations")]
async fn pagination_follows_page_per_page_and_limit_rules(pool: PgPool) {
    let w = world(pool).await;
    for (n, time) in ["01:00:00", "02:00:00", "03:00:00", "04:00:00", "05:00:00"]
        .iter()
        .enumerate()
    {
        let id = format!("p{}", n + 1);
        day_sale(&w.h.pool, &id, 0, time, "CAJA", &(n + 1).to_string()).await;
    }
    let today = local_day(&w.h.pool, 0).await;
    let all = vec!["p5", "p4", "p3", "p2", "p1"];
    let cases: Vec<PageCase> = vec![
        ("", all.clone(), 1, 10, 1, false, false),
        ("?per_page=2", vec!["p5", "p4"], 1, 2, 3, true, false),
        ("?per_page=2&page=2", vec!["p3", "p2"], 2, 2, 3, true, true),
        ("?per_page=2&page=3", vec!["p1"], 3, 2, 3, false, true),
        ("?per_page=2&page=9", vec![], 9, 2, 3, false, true),
        ("?limit=2&page=2", vec!["p3", "p2"], 2, 2, 3, true, true),
        (
            "?per_page=3&limit=1",
            vec!["p5", "p4", "p3"],
            1,
            3,
            2,
            true,
            false,
        ),
        ("?per_page=abc", all.clone(), 1, 10, 1, false, false),
        ("?per_page=abc&limit=2", all.clone(), 1, 10, 1, false, false),
        ("?per_page=0", all.clone(), 1, 10, 1, false, false),
        ("?per_page=", all.clone(), 1, 10, 1, false, false),
        ("?limit=abc", all.clone(), 1, 10, 1, false, false),
        ("?page=0", all.clone(), 1, 10, 1, false, false),
        ("?page=abc", all.clone(), 1, 10, 1, false, false),
        ("?page=-3", all.clone(), 1, 10, 1, false, false),
        ("?page=2&per_page=5", vec![], 2, 5, 1, false, true),
        ("?per_page=-5", vec!["p5"], 1, 1, 5, true, false),
        ("?per_page=1&page=5", vec!["p1"], 5, 1, 5, false, true),
    ];
    for (query, ids, page, limit, pages, next, prev) in cases {
        let reply = w.get(&format!("{LIST}{query}")).await;
        assert_eq!(sale_ids_of(&reply), strs(&ids), "{query}");
        let body = reply.json();
        assert_eq!(
            body["pagination"],
            pagination(
                5,
                page,
                limit,
                pages,
                (next, prev),
                (today.as_str(), today.as_str())
            ),
            "{query}"
        );
        assert_eq!(body["totalSalesByDate"], json!("15"), "{query}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn an_empty_range_answers_zero_as_a_number_and_a_single_page(pool: PgPool) {
    let w = world(pool).await;
    day_sale(&w.h.pool, "old", -3, "12:00:00.000", "CAJA", "9").await;
    let reply = w.get(LIST).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let today = local_day(&w.h.pool, 0).await;
    assert_eq!(
        reply.json(),
        json!({
            "success": true,
            "sales": [],
            "pagination": pagination(0, 1, 10, 1, (false, false), (today.as_str(), today.as_str())),
            "totalSalesByDate": 0,
        })
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn listing_is_never_cached(pool: PgPool) {
    let w = world(pool).await;
    let empty = w.get(LIST).await;
    assert_eq!(empty.header("cache-control"), Some("no-store"));
    day_sale(&w.h.pool, "s1", 0, "01:00:00.000", "CAJA", "9").await;
    let full = w.get(LIST).await;
    assert_eq!(full.header("cache-control"), Some("no-store"));
    assert_eq!(
        keys_of(&full.json()),
        sorted(&["pagination", "sales", "success", "totalSalesByDate"])
    );
    assert_eq!(full.json()["success"], json!(true));
}

#[sqlx::test(migrations = "./migrations")]
async fn a_listed_sale_carries_products_user_and_orders_without_sensitive_data(pool: PgPool) {
    let w = world(pool).await;
    fill_user(&w.h.pool, w.customer.id).await;
    category(&w.h.pool, "c1", "Ropa").await;
    product(&w.h.pool, "pa", "100.00", 3).await;
    product(&w.h.pool, "pb", "50.50", 1).await;
    set_category(&w.h.pool, "pb", "c1").await;
    let items = json!([
        {"id": "pa", "title": "Producto pa", "price": 1000, "quantity": 10, "options": []},
        {"id": "pb", "title": "Producto pb", "price": 500, "quantity": 1},
    ]);
    seed_sale(
        &w.h.pool,
        &SaleSeed {
            method: "TARJETA",
            source: "WEB",
            total: "1500.5",
            tax: "21",
            user_id: Some(w.customer.id),
            items: items.clone(),
            payment_methods: json!([{"method": "TARJETA", "amount": 1500}]),
            ..SaleSeed::new("s1", &local_at(-1, "10:00:00.123"))
        },
    )
    .await;
    link(&w.h.pool, "s1", "pa").await;
    link(&w.h.pool, "s1", "pb").await;
    order(
        &w.h.pool,
        "o1",
        Some("s1"),
        Some(w.customer.id),
        Some("recibo.png"),
    )
    .await;
    order(&w.h.pool, "o2", Some("s1"), None, None).await;
    order(&w.h.pool, "o3", None, None, None).await;
    let day = local_day(&w.h.pool, -1).await;
    let reply = w
        .get(&format!("{LIST}?start_date={day}&end_date={day}"))
        .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert_no_sensitive(&reply);
    let text = reply.text();
    assert!(!text.contains("Descripcion"), "{text}");
    assert!(!text.contains("\"tags\""), "{text}");
    assert!(!text.contains("\"description\""), "{text}");
    let sales = reply.json()["sales"].as_array().unwrap().clone();
    assert_eq!(sales.len(), 1, "{text}");
    let mut sale = settle_sale(sales[0].clone());
    assert_eq!(keys_of(&sale), sorted(&SALE_KEYS));
    for product in sale["products"].as_array().unwrap() {
        assert_eq!(keys_of(product), sorted(&PRODUCT_KEYS));
    }
    for order in sale["orders"].as_array().unwrap() {
        assert_eq!(keys_of(order), sorted(&ORDER_KEYS));
    }
    sale["products"] = Value::Array(by_id(sale["products"].as_array().unwrap().clone()));
    sale["orders"] = Value::Array(by_id(sale["orders"].as_array().unwrap().clone()));
    let mut pb = product_json("pb", "50.5", 1);
    pb["categoryId"] = json!("c1");
    assert_eq!(
        sale,
        json!({
            "id": "s1",
            "payment_method": "TARJETA",
            "source": "WEB",
            "created_at": null,
            "userId": w.customer.id,
            "total": "1500.5",
            "tax": "21",
            "loadedManually": false,
            "manualProducts": [],
            "paymentMethods": [{"method": "TARJETA", "amount": 1500}],
            "items": items,
            "products": [product_json("pa", "100", 3), pb],
            "user": {"id": w.customer.id, "name": w.customer.name, "email": w.customer.email},
            "orders": [
                order_json("o1", Some("s1"), Some(w.customer.id), Some("recibo.png")),
                order_json("o2", Some("s1"), None, None),
            ],
        })
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_sale_without_user_products_or_orders_lists_null_and_empty_relations(pool: PgPool) {
    let w = world(pool).await;
    seed_sale(
        &w.h.pool,
        &SaleSeed {
            manual: true,
            total: "20",
            items: json!([{"id": "", "title": "Servicio", "price": 20, "quantity": 1}]),
            manual_products: json!([{"quantity": 1, "title": "Servicio", "price": 20}]),
            ..SaleSeed::new("m1", &local_at(0, "01:00:00.000"))
        },
    )
    .await;
    let reply = w.get(LIST).await;
    let sales = reply.json()["sales"].as_array().unwrap().clone();
    assert_eq!(sales.len(), 1);
    let sale = settle_sale(sales[0].clone());
    assert_eq!(
        sale,
        json!({
            "id": "m1",
            "payment_method": "EFECTIVO",
            "source": "CAJA",
            "created_at": null,
            "userId": null,
            "total": "20",
            "tax": "0",
            "loadedManually": true,
            "manualProducts": [{"quantity": 1, "title": "Servicio", "price": 20}],
            "paymentMethods": [],
            "items": [{"id": "", "title": "Servicio", "price": 20, "quantity": 1}],
            "products": [],
            "user": null,
            "orders": [],
        })
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn sale_users_never_expose_anything_beyond_id_name_and_email(pool: PgPool) {
    let w = world(pool).await;
    fill_user(&w.h.pool, w.customer.id).await;
    fill_user(&w.h.pool, w.admin.id).await;
    for (id, user) in [("u1", w.customer.id), ("u2", w.admin.id)] {
        seed_sale(
            &w.h.pool,
            &SaleSeed {
                user_id: Some(user),
                ..SaleSeed::new(id, &local_at(0, "01:00:00.000"))
            },
        )
        .await;
    }
    let reply = w.get(LIST).await;
    assert_no_sensitive(&reply);
    for sale in reply.json()["sales"].as_array().unwrap() {
        assert_eq!(keys_of(&sale["user"]), sorted(&["email", "id", "name"]));
    }
}
