mod common;

use common::e1::*;
use common::e2::looks_like_cuid;
use common::e3::*;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;

const EG: &str = "/api/egresos";
const NOT_FOUND: &str = "Egreso no encontrado";
const UNAVAILABLE: &str = "La categoría seleccionada no existe o está inactiva";
const TOO_SMALL: &str = "Too small: expected string to have >=1 characters";
const POSITIVE: &str = "El monto debe ser mayor a 0";
const ALL_FIVE: [&str; 5] = ["d", "b", "a", "c", "e"];

fn pagination(total: i64, page: i64, limit: i64, pages: i64, next: bool, prev: bool) -> Value {
    json!({
        "total": total,
        "page": page,
        "limit": limit,
        "totalPages": pages,
        "hasNextPage": next,
        "hasPrevPage": prev,
    })
}

fn assert_invalid_date(reply: &Reply) {
    assert_app_error(reply, 400, "invalid_date", INVALID_DATE);
}

fn assert_unavailable(reply: &Reply) {
    assert_app_error(reply, 400, "category_unavailable", UNAVAILABLE);
}

fn assert_not_found(reply: &Reply) {
    assert_app_error(reply, 404, "egreso_not_found", NOT_FOUND);
}

async fn three_categories(pool: &PgPool) {
    ecat_active(pool, "cs", "Servicios", "2024-01-01T00:00:00.000Z").await;
    ecat(
        pool,
        "ci",
        "Inactiva",
        "2024-01-02T00:00:00.000Z",
        false,
        "inactive",
        None,
    )
    .await;
    ecat(
        pool,
        "cd",
        "Borrada",
        "2024-01-03T00:00:00.000Z",
        false,
        "deleted",
        Some("2024-03-04T05:06:07.089"),
    )
    .await;
}

fn settle(mut item: Value) -> Value {
    assert!(is_iso_ms(&item["created_at"]), "{item}");
    assert!(is_iso_ms(&item["updated_at"]), "{item}");
    item["created_at"] = Value::Null;
    item["updated_at"] = Value::Null;
    item
}

#[sqlx::test(migrations = "./migrations")]
async fn every_egresos_route_requires_an_active_admin(pool: PgPool) {
    let w = world(pool).await;
    seed_dataset(&w.h.pool, w.admin.id).await;
    let routes: Vec<(&str, &str, Value)> = vec![
        ("GET", EG, json!({})),
        ("GET", "/api/egresos/total", json!({})),
        ("GET", "/api/egresos/a", json!({})),
        ("POST", "/api/egresos/save", egreso_body()),
        ("PUT", "/api/egresos/a", json!({"title": "X"})),
        ("DELETE", "/api/egresos/a", json!({})),
        ("GET", "/api/egresos/categories", json!({})),
        ("GET", "/api/egresos/categories/active", json!({})),
        ("POST", "/api/egresos/categories", json!({"title": "Nueva"})),
        (
            "PUT",
            "/api/egresos/categories/cs",
            json!({"title": "Otra"}),
        ),
        ("DELETE", "/api/egresos/categories/ci", json!({})),
    ];
    for (method, path, body) in &routes {
        let anonymous = w.h.send(json_rq(method, path, body)).await;
        assert_auth_error(&anonymous, 401, "missing_bearer_token");
        let garbage = w.h.authed_json(method, path, "basura", body).await;
        assert_auth_error(&garbage, 401, "invalid_token");
        let customer = w.h.authed_json(method, path, &w.customer.token, body).await;
        assert_auth_error(&customer, 403, "forbidden");
    }
    assert_eq!(egreso_count(&w.h.pool).await, 7);
    assert_eq!(ecat_count(&w.h.pool).await, 2);
    assert!(egreso_row(&w.h.pool, "a").await.unwrap()["deleted_at"].is_null());
    set_active(&w.h.pool, w.admin.id, false).await;
    for (method, path, body) in &routes {
        let inactive = w.h.authed_json(method, path, &w.admin.token, body).await;
        assert_auth_error(&inactive, 403, "account_inactive");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn list_has_only_active_undeleted_egresos_with_category_by_date_then_creation(pool: PgPool) {
    let w = world(pool).await;
    seed_dataset(&w.h.pool, w.admin.id).await;
    let reply = w.get(EG).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert_eq!(
        reply.json(),
        json!({"ok": true, "data": {
            "items": expected_items(&ALL_FIVE, w.admin.id),
            "pagination": pagination(5, 1, 20, 1, false, false),
        }})
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn list_of_nothing_has_zero_pages(pool: PgPool) {
    let w = world(pool).await;
    let reply = w.get(EG).await;
    assert_eq!(
        reply.json(),
        json!({"ok": true, "data": {"items": [], "pagination": pagination(0, 1, 20, 0, false, false)}})
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn list_filters_by_search_category_and_inclusive_dates(pool: PgPool) {
    let w = world(pool).await;
    seed_dataset(&w.h.pool, w.admin.id).await;
    let cases: Vec<(&str, Vec<&str>)> = vec![
        ("", ALL_FIVE.to_vec()),
        ("?foo=bar", ALL_FIVE.to_vec()),
        ("?search=luz", vec!["d", "a"]),
        ("?search=LUZ", vec!["d", "a"]),
        ("?search=%20luz%20", vec!["d", "a"]),
        ("?search=electricidad", vec!["a"]),
        ("?search=ELECTRICIDAD", vec!["a"]),
        ("?search=oficina", vec!["c"]),
        ("?search=INTERNET", vec!["b"]),
        ("?search=caf%C3%A9", vec!["d"]),
        ("?search=zzz", vec![]),
        ("?search=", ALL_FIVE.to_vec()),
        ("?search=%20%20", ALL_FIVE.to_vec()),
        ("?category_id=cs", vec!["b", "a", "e"]),
        ("?category_id=ci", vec!["d", "c"]),
        ("?category_id=nope", vec![]),
        ("?category_id=", ALL_FIVE.to_vec()),
        ("?start_date=2026-03-10", vec!["d", "b", "a"]),
        ("?end_date=2026-03-10", vec!["b", "a", "c", "e"]),
        ("?start_date=2026-03-10&end_date=2026-03-10", vec!["b", "a"]),
        (
            "?start_date=2026-02-28&end_date=2026-03-31",
            vec!["d", "b", "a", "c"],
        ),
        ("?start_date=2026-03-31", vec!["d"]),
        ("?start_date=2026-04-01", vec![]),
        ("?end_date=2026-01-14", vec![]),
        ("?end_date=2026-01-15", vec!["e"]),
        ("?start_date=2026-03-31&end_date=2026-02-28", vec![]),
        ("?search=luz&category_id=cs", vec!["a"]),
        ("?search=luz&start_date=2026-03-11", vec!["d"]),
        (
            "?category_id=cs&start_date=2026-03-01&end_date=2026-03-31",
            vec!["b", "a"],
        ),
    ];
    for (query, expected) in cases {
        let reply = w.get(&format!("{EG}{query}")).await;
        let ids = item_ids(&reply);
        assert_eq!(ids, expected, "{query}");
        assert_eq!(
            reply.json()["data"]["pagination"]["total"],
            json!(expected.len()),
            "{query}"
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn list_paginates_with_the_documented_limits(pool: PgPool) {
    let w = world(pool).await;
    ecat_active(&w.h.pool, "cs", "Servicios", "2024-01-01T00:00:00.000Z").await;
    for n in 1..=25 {
        quick_egreso(
            &w.h.pool,
            &format!("p{n:02}"),
            "cs",
            "1.00",
            &format!("2026-05-{n:02}"),
        )
        .await;
    }
    let ids = |from: i32, to: i32| -> Vec<String> {
        (to..=from).rev().map(|n| format!("p{n:02}")).collect()
    };
    let cases: Vec<(&str, Vec<String>, Value)> = vec![
        ("", ids(25, 6), pagination(25, 1, 20, 2, true, false)),
        ("?page=1", ids(25, 6), pagination(25, 1, 20, 2, true, false)),
        ("?page=2", ids(5, 1), pagination(25, 2, 20, 2, false, true)),
        ("?page=3", vec![], pagination(25, 3, 20, 2, false, true)),
        (
            "?limit=10&page=2",
            ids(15, 6),
            pagination(25, 2, 10, 3, true, true),
        ),
        (
            "?limit=10&page=3",
            ids(5, 1),
            pagination(25, 3, 10, 3, false, true),
        ),
        (
            "?limit=100",
            ids(25, 1),
            pagination(25, 1, 100, 1, false, false),
        ),
        (
            "?limit=25",
            ids(25, 1),
            pagination(25, 1, 25, 1, false, false),
        ),
        (
            "?limit=24",
            ids(25, 2),
            pagination(25, 1, 24, 2, true, false),
        ),
        (
            "?limit=1",
            ids(25, 25),
            pagination(25, 1, 1, 25, true, false),
        ),
        (
            "?limit=1&page=25",
            ids(1, 1),
            pagination(25, 25, 1, 25, false, true),
        ),
        (
            "?page=2&limit=24",
            ids(1, 1),
            pagination(25, 2, 24, 2, false, true),
        ),
    ];
    for (query, expected, page) in cases {
        let reply = w.get(&format!("{EG}{query}")).await;
        assert_eq!(item_ids(&reply), expected, "{query}");
        assert_eq!(reply.json()["data"]["pagination"], page, "{query}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn list_and_total_reject_a_bad_query_with_the_field_errors(pool: PgPool) {
    let w = world(pool).await;
    seed_dataset(&w.h.pool, w.admin.id).await;
    let bad_page = ["Invalid input: expected number, received NaN"];
    let small = ["Too small: expected number to be >=1"];
    let not_int = ["Invalid input: expected int, received number"];
    let cases: Vec<(&str, Value)> = vec![
        ("?page=abc", json!({"page": bad_page})),
        ("?page=0", json!({"page": small})),
        ("?page=", json!({"page": small})),
        ("?page=-1", json!({"page": small})),
        ("?page=1.5", json!({"page": not_int})),
        ("?limit=abc", json!({"limit": bad_page})),
        ("?limit=0", json!({"limit": small})),
        ("?limit=", json!({"limit": small})),
        ("?limit=-5", json!({"limit": small})),
        (
            "?limit=101",
            json!({"limit": ["Too big: expected number to be <=100"]}),
        ),
        ("?limit=2.5", json!({"limit": not_int})),
        (
            "?start_date=2026-1-1",
            json!({"start_date": [date_pattern_message()]}),
        ),
        (
            "?end_date=hoy",
            json!({"end_date": [date_pattern_message()]}),
        ),
        (
            "?start_date=2026-03-10T00:00:00Z",
            json!({"start_date": [date_pattern_message()]}),
        ),
        (
            "?page=0&limit=abc&start_date=x&end_date=y",
            json!({
                "page": small,
                "limit": bad_page,
                "start_date": [date_pattern_message()],
                "end_date": [date_pattern_message()],
            }),
        ),
    ];
    for path in [EG, "/api/egresos/total"] {
        for (query, field_errors) in &cases {
            let reply = w.get(&format!("{path}{query}")).await;
            assert_invalid_payload(&reply, field_errors.clone());
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn list_and_total_reject_dates_that_do_not_exist(pool: PgPool) {
    let w = world(pool).await;
    seed_dataset(&w.h.pool, w.admin.id).await;
    for path in [EG, "/api/egresos/total"] {
        for query in [
            "?start_date=2026-02-31",
            "?end_date=2026-02-31",
            "?start_date=2026-13-01",
            "?end_date=2026-13-01",
            "?start_date=2026-00-10",
            "?end_date=2026-04-31",
            "?start_date=2025-02-29",
            "?start_date=2026-01-01&end_date=2026-06-31",
        ] {
            let reply = w.get(&format!("{path}{query}")).await;
            assert_invalid_date(&reply);
        }
        let leap = w.get(&format!("{path}?start_date=2024-02-29")).await;
        assert_eq!(leap.status.as_u16(), 200, "{path}: {}", leap.text());
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn total_sums_the_filtered_egresos_ignoring_search_and_pagination(pool: PgPool) {
    let w = world(pool).await;
    seed_dataset(&w.h.pool, w.admin.id).await;
    let cases: Vec<(&str, Value)> = vec![
        ("", json!({"total": 3910.74, "count": 5})),
        ("?search=luz", json!({"total": 3910.74, "count": 5})),
        ("?page=2&limit=1", json!({"total": 3910.74, "count": 5})),
        ("?category_id=cs", json!({"total": 1610.49, "count": 3})),
        ("?category_id=ci", json!({"total": 2300.25, "count": 2})),
        (
            "?start_date=2026-03-10",
            json!({"total": 1810.75, "count": 3}),
        ),
        (
            "?end_date=2026-02-28",
            json!({"total": 2099.99, "count": 2}),
        ),
        (
            "?category_id=cs&start_date=2026-03-10&end_date=2026-03-10",
            json!({"total": 1510.5, "count": 2}),
        ),
        ("?category_id=nope", json!({"total": 0, "count": 0})),
        ("?start_date=2027-01-01", json!({"total": 0, "count": 0})),
    ];
    for (query, data) in cases {
        let reply = w.get(&format!("/api/egresos/total{query}")).await;
        assert_eq!(reply.status.as_u16(), 200, "{query}: {}", reply.text());
        assert_eq!(reply.json(), json!({"ok": true, "data": data}), "{query}");
    }
}

fn raw_total(reply: &Reply) -> String {
    let text = reply.text();
    let rest = text
        .split(r#""total":"#)
        .nth(1)
        .unwrap_or_else(|| panic!("sin total: {text}"));
    rest.split([',', '}']).next().unwrap().to_string()
}

#[sqlx::test(migrations = "./migrations")]
async fn total_is_a_json_number_summed_exactly(pool: PgPool) {
    let w = world(pool).await;
    ecat_active(&w.h.pool, "cs", "Servicios", "2024-01-01T00:00:00.000Z").await;
    assert_eq!(raw_total(&w.get("/api/egresos/total").await), "0");
    quick_egreso(&w.h.pool, "e1", "cs", "0.10", "2026-01-01").await;
    quick_egreso(&w.h.pool, "e2", "cs", "0.20", "2026-01-01").await;
    assert_eq!(raw_total(&w.get("/api/egresos/total").await), "0.3");
    quick_egreso(&w.h.pool, "e3", "cs", "1499.70", "2026-01-01").await;
    assert_eq!(raw_total(&w.get("/api/egresos/total").await), "1500");
    quick_egreso(&w.h.pool, "e4", "cs", "0.01", "2026-01-01").await;
    assert_eq!(raw_total(&w.get("/api/egresos/total").await), "1500.01");
}

#[sqlx::test(migrations = "./migrations")]
async fn get_by_id_returns_the_egreso_with_its_category(pool: PgPool) {
    let w = world(pool).await;
    seed_dataset(&w.h.pool, w.admin.id).await;
    for e in DATASET.iter() {
        let reply = w.get(&format!("{EG}/{}", e.id)).await;
        assert_eq!(reply.status.as_u16(), 200, "{}: {}", e.id, reply.text());
        assert_eq!(
            reply.json(),
            json!({"ok": true, "item": expected_egreso(e.id, w.admin.id)}),
            "{}",
            e.id
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn get_by_id_of_a_deleted_or_unknown_egreso_is_not_found(pool: PgPool) {
    let w = world(pool).await;
    seed_dataset(&w.h.pool, w.admin.id).await;
    for id in ["x1", "nope"] {
        let reply = w.get(&format!("{EG}/{id}")).await;
        assert_not_found(&reply);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn save_creates_the_egreso_for_the_admin_ignoring_unknown_fields(pool: PgPool) {
    let w = world(pool).await;
    ecat_active(&w.h.pool, "cs", "Servicios", "2024-01-01T00:00:00.000Z").await;
    let mut body = egreso_body();
    for (key, value) in [
        ("userId", json!(999)),
        ("is_active", json!(false)),
        ("id", json!("mio")),
        ("deleted_at", json!("2020-01-01T00:00:00.000Z")),
    ] {
        body = with(body, key, value);
    }
    let reply = w.send_json("POST", "/api/egresos/save", &body).await;
    assert_eq!(reply.status.as_u16(), 201, "{}", reply.text());
    let json_body = reply.json();
    assert_eq!(json_body["ok"], json!(true));
    let item = json_body["item"].clone();
    assert!(looks_like_cuid(&item["id"]), "{item}");
    let id = item["id"].as_str().unwrap().to_string();
    assert_eq!(
        settle(item),
        json!({
            "id": id,
            "title": "Alquiler",
            "description": "Local de la calle",
            "amount": "1200",
            "payment_method": "TRANSFERENCIA",
            "categoryId": "cs",
            "egreso_date": "2026-03-10T00:00:00.000Z",
            "created_at": null,
            "updated_at": null,
            "is_active": true,
            "deleted_at": null,
            "userId": w.admin.id,
            "category": ecat_active_json("cs", "Servicios", "2024-01-01T00:00:00.000Z"),
        })
    );
    let row = egreso_row(&w.h.pool, &id).await.unwrap();
    assert_eq!(row["amount_text"], json!("1200.00"));
    assert_eq!(row["egreso_date_text"], json!("2026-03-10"));
    assert_eq!(row["userId"], json!(w.admin.id));
    assert_eq!(row["is_active"], json!(true));
    assert_eq!(row["deleted_at"], Value::Null);
    assert_eq!(row["payment_method"], json!("TRANSFERENCIA"));
    assert_eq!(egreso_count(&w.h.pool).await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn save_accepts_every_payment_method(pool: PgPool) {
    let w = world(pool).await;
    ecat_active(&w.h.pool, "cs", "Servicios", "2024-01-01T00:00:00.000Z").await;
    for method in EGRESO_METHODS {
        let body = with(egreso_body(), "payment_method", json!(method));
        let reply = w.send_json("POST", "/api/egresos/save", &body).await;
        assert_eq!(reply.status.as_u16(), 201, "{method}: {}", reply.text());
        assert_eq!(reply.json()["item"]["payment_method"], json!(method));
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn save_reads_the_amount_as_a_number_or_with_parse_float(pool: PgPool) {
    let w = world(pool).await;
    ecat_active(&w.h.pool, "cs", "Servicios", "2024-01-01T00:00:00.000Z").await;
    let cases: Vec<(Value, &str, &str)> = vec![
        (json!(1500), "1500", "1500.00"),
        (json!("1500"), "1500", "1500.00"),
        (json!("10.50"), "10.5", "10.50"),
        (json!(10.5), "10.5", "10.50"),
        (json!("12abc"), "12", "12.00"),
        (json!(" 7 "), "7", "7.00"),
        (json!("1e2"), "100", "100.00"),
        (json!("0.01"), "0.01", "0.01"),
        (json!(".5"), "0.5", "0.50"),
        (json!(0.1), "0.1", "0.10"),
        (json!("99.99"), "99.99", "99.99"),
        (json!("007"), "7", "7.00"),
    ];
    for (amount, shown, stored) in cases {
        let body = with(egreso_body(), "amount", amount.clone());
        let reply = w.send_json("POST", "/api/egresos/save", &body).await;
        assert_eq!(reply.status.as_u16(), 201, "{amount}: {}", reply.text());
        let item = reply.json()["item"].clone();
        assert_eq!(item["amount"], json!(shown), "{amount}");
        let row = egreso_row(&w.h.pool, item["id"].as_str().unwrap())
            .await
            .unwrap();
        assert_eq!(row["amount_text"], json!(stored), "{amount}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn save_trims_the_title_and_turns_a_blank_description_into_null(pool: PgPool) {
    let w = world(pool).await;
    ecat_active(&w.h.pool, "cs", "Servicios", "2024-01-01T00:00:00.000Z").await;
    let cases: Vec<(Value, Option<Value>, &str, Value)> = vec![
        (json!("  Alquiler  "), None, "Alquiler", Value::Null),
        (json!("Alquiler"), Some(json!("")), "Alquiler", Value::Null),
        (
            json!("Alquiler"),
            Some(json!("   ")),
            "Alquiler",
            Value::Null,
        ),
        (
            json!("Alquiler"),
            Some(json!("  nota  ")),
            "Alquiler",
            json!("nota"),
        ),
        (json!("   "), None, "", Value::Null),
        (json!("Luz\t"), Some(json!("a  b")), "Luz", json!("a  b")),
    ];
    for (title, description, expected_title, expected_description) in cases {
        let mut body = with(egreso_body(), "title", title.clone());
        body = match description {
            Some(value) => with(body, "description", value),
            None => without(body, "description"),
        };
        let reply = w.send_json("POST", "/api/egresos/save", &body).await;
        assert_eq!(reply.status.as_u16(), 201, "{title}: {}", reply.text());
        let item = reply.json()["item"].clone();
        assert_eq!(item["title"], json!(expected_title), "{title}");
        assert_eq!(item["description"], expected_description, "{title}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn save_with_an_invalid_body_lists_the_field_errors_and_saves_nothing(pool: PgPool) {
    let w = world(pool).await;
    ecat_active(&w.h.pool, "cs", "Servicios", "2024-01-01T00:00:00.000Z").await;
    let required = json!({
        "title": [expected_string("undefined")],
        "amount": ["Invalid input"],
        "payment_method": [enum_message()],
        "category_id": [expected_string("undefined")],
        "egreso_date": [expected_string("undefined")],
    });
    let cases: Vec<(Value, Value)> = vec![
        (json!({}), required),
        (
            with(egreso_body(), "title", json!("")),
            json!({"title": ["El título es obligatorio"]}),
        ),
        (
            without(egreso_body(), "title"),
            json!({"title": [expected_string("undefined")]}),
        ),
        (
            with(egreso_body(), "title", Value::Null),
            json!({"title": [expected_string("null")]}),
        ),
        (
            with(egreso_body(), "title", json!(5)),
            json!({"title": [expected_string("number")]}),
        ),
        (
            with(egreso_body(), "description", json!(5)),
            json!({"description": [expected_string("number")]}),
        ),
        (
            with(egreso_body(), "description", Value::Null),
            json!({"description": [expected_string("null")]}),
        ),
        (
            without(egreso_body(), "amount"),
            json!({"amount": ["Invalid input"]}),
        ),
        (
            with(egreso_body(), "amount", Value::Null),
            json!({"amount": ["Invalid input"]}),
        ),
        (
            with(egreso_body(), "amount", json!(true)),
            json!({"amount": ["Invalid input"]}),
        ),
        (
            with(egreso_body(), "amount", json!([5])),
            json!({"amount": ["Invalid input"]}),
        ),
        (
            with(egreso_body(), "amount", json!(0)),
            json!({"amount": [POSITIVE]}),
        ),
        (
            with(egreso_body(), "amount", json!(-5)),
            json!({"amount": [POSITIVE]}),
        ),
        (
            with(egreso_body(), "amount", json!("0")),
            json!({"amount": [POSITIVE]}),
        ),
        (
            with(egreso_body(), "amount", json!("-3.5")),
            json!({"amount": [POSITIVE]}),
        ),
        (
            with(egreso_body(), "amount", json!("abc")),
            json!({"amount": [POSITIVE]}),
        ),
        (
            with(egreso_body(), "amount", json!("")),
            json!({"amount": [POSITIVE]}),
        ),
        (
            without(egreso_body(), "payment_method"),
            json!({"payment_method": [enum_message()]}),
        ),
        (
            with(egreso_body(), "payment_method", json!("CHEQUE")),
            json!({"payment_method": [enum_message()]}),
        ),
        (
            with(egreso_body(), "payment_method", json!("tarjeta")),
            json!({"payment_method": [enum_message()]}),
        ),
        (
            with(egreso_body(), "payment_method", json!(5)),
            json!({"payment_method": [enum_message()]}),
        ),
        (
            with(egreso_body(), "category_id", json!("")),
            json!({"category_id": ["La categoría es obligatoria"]}),
        ),
        (
            without(egreso_body(), "category_id"),
            json!({"category_id": [expected_string("undefined")]}),
        ),
        (
            with(egreso_body(), "category_id", json!(5)),
            json!({"category_id": [expected_string("number")]}),
        ),
        (
            without(egreso_body(), "egreso_date"),
            json!({"egreso_date": [expected_string("undefined")]}),
        ),
        (
            with(egreso_body(), "egreso_date", json!(20260310)),
            json!({"egreso_date": [expected_string("number")]}),
        ),
        (
            with(egreso_body(), "egreso_date", json!("")),
            json!({"egreso_date": [DATE_PATTERN]}),
        ),
        (
            with(egreso_body(), "egreso_date", json!("2026/03/10")),
            json!({"egreso_date": [DATE_PATTERN]}),
        ),
        (
            with(egreso_body(), "egreso_date", json!("10-03-2026")),
            json!({"egreso_date": [DATE_PATTERN]}),
        ),
        (
            with(egreso_body(), "egreso_date", json!("2026-3-10")),
            json!({"egreso_date": [DATE_PATTERN]}),
        ),
        (
            with(egreso_body(), "egreso_date", json!("2026-03-10T00:00:00Z")),
            json!({"egreso_date": [DATE_PATTERN]}),
        ),
        (
            with(egreso_body(), "egreso_date", json!(" 2026-03-10")),
            json!({"egreso_date": [DATE_PATTERN]}),
        ),
        (
            json!({"title": "", "amount": 0, "payment_method": "X", "category_id": "", "egreso_date": "x"}),
            json!({
                "title": ["El título es obligatorio"],
                "amount": [POSITIVE],
                "payment_method": [enum_message()],
                "category_id": ["La categoría es obligatoria"],
                "egreso_date": [DATE_PATTERN],
            }),
        ),
    ];
    for (body, field_errors) in cases {
        let reply = w.send_json("POST", "/api/egresos/save", &body).await;
        assert_invalid_payload(&reply, field_errors);
    }
    assert_eq!(egreso_count(&w.h.pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn save_without_an_object_body_is_a_form_error(pool: PgPool) {
    let w = world(pool).await;
    let no_body =
        w.h.authed("POST", "/api/egresos/save", &w.admin.token)
            .await;
    assert_form_error(
        &no_body,
        "Invalid input: expected object, received undefined",
    );
    let array = w.send_json("POST", "/api/egresos/save", &json!([])).await;
    assert_form_error(&array, "Invalid input: expected object, received array");
    assert_eq!(egreso_count(&w.h.pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn save_with_an_unavailable_category_is_a_domain_error(pool: PgPool) {
    let w = world(pool).await;
    three_categories(&w.h.pool).await;
    for category in ["ci", "cd", "nope", "CS"] {
        let body = with(egreso_body(), "category_id", json!(category));
        let reply = w.send_json("POST", "/api/egresos/save", &body).await;
        assert_unavailable(&reply);
    }
    let invalid_first = w
        .send_json("POST", "/api/egresos/save", &json!({"category_id": "nope"}))
        .await;
    assert_eq!(invalid_first.json()["error"], json!("invalid_payload"));
    assert_eq!(egreso_count(&w.h.pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn save_with_a_date_that_does_not_exist_is_invalid_date(pool: PgPool) {
    let w = world(pool).await;
    ecat_active(&w.h.pool, "cs", "Servicios", "2024-01-01T00:00:00.000Z").await;
    for date in [
        "2026-02-31",
        "2026-13-01",
        "2026-00-10",
        "2026-04-31",
        "2025-02-29",
        "2026-01-32",
        "2026-01-00",
    ] {
        let body = with(egreso_body(), "egreso_date", json!(date));
        let reply = w.send_json("POST", "/api/egresos/save", &body).await;
        assert_invalid_date(&reply);
    }
    assert_eq!(egreso_count(&w.h.pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn save_keeps_valid_boundary_dates_as_the_same_day(pool: PgPool) {
    let w = world(pool).await;
    ecat_active(&w.h.pool, "cs", "Servicios", "2024-01-01T00:00:00.000Z").await;
    for date in ["2024-02-29", "2026-12-31", "2026-01-01", "2026-04-30"] {
        let body = with(egreso_body(), "egreso_date", json!(date));
        let reply = w.send_json("POST", "/api/egresos/save", &body).await;
        assert_eq!(reply.status.as_u16(), 201, "{date}: {}", reply.text());
        let item = reply.json()["item"].clone();
        assert_eq!(
            item["egreso_date"],
            json!(format!("{date}T00:00:00.000Z")),
            "{date}"
        );
        let row = egreso_row(&w.h.pool, item["id"].as_str().unwrap())
            .await
            .unwrap();
        assert_eq!(row["egreso_date_text"], json!(date));
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_saved_egreso_shows_up_in_the_list_and_the_total(pool: PgPool) {
    let w = world(pool).await;
    ecat_active(&w.h.pool, "cs", "Servicios", "2024-01-01T00:00:00.000Z").await;
    let saved = w
        .send_json(
            "POST",
            "/api/egresos/save",
            &with(egreso_body(), "amount", json!("10.25")),
        )
        .await;
    let id = saved.json()["item"]["id"].as_str().unwrap().to_string();
    let list = w.get(EG).await;
    assert_eq!(item_ids(&list), vec![id.clone()]);
    let total = w.get("/api/egresos/total").await;
    assert_eq!(
        total.json(),
        json!({"ok": true, "data": {"total": 10.25, "count": 1}})
    );
    let one = w.get(&format!("{EG}/{id}")).await;
    assert_eq!(one.json()["item"]["amount"], json!("10.25"));
}

#[sqlx::test(migrations = "./migrations")]
async fn update_changes_only_the_fields_that_were_sent(pool: PgPool) {
    let w = world(pool).await;
    seed_dataset(&w.h.pool, w.admin.id).await;
    let mut expected = expected_egreso("a", w.admin.id);
    let ci = ecat_active_json("ci", "Insumos", "2024-01-02T00:00:00.000Z");
    let steps: Vec<(Value, Vec<(&str, Value)>)> = vec![
        (json!({}), vec![]),
        (
            json!({"title": "  Nuevo título "}),
            vec![("title", json!("Nuevo título"))],
        ),
        (
            json!({"description": "  otra nota "}),
            vec![("description", json!("otra nota"))],
        ),
        (
            json!({"description": ""}),
            vec![("description", Value::Null)],
        ),
        (
            json!({"description": "vuelve"}),
            vec![("description", json!("vuelve"))],
        ),
        (
            json!({"description": "   "}),
            vec![("description", Value::Null)],
        ),
        (json!({"amount": "250.5"}), vec![("amount", json!("250.5"))]),
        (json!({"amount": 99}), vec![("amount", json!("99"))]),
        (json!({"amount": "7abc"}), vec![("amount", json!("7"))]),
        (
            json!({"payment_method": "QR"}),
            vec![("payment_method", json!("QR"))],
        ),
        (
            json!({"category_id": "ci"}),
            vec![("categoryId", json!("ci")), ("category", ci)],
        ),
        (
            json!({"egreso_date": "2026-04-02"}),
            vec![("egreso_date", json!("2026-04-02T00:00:00.000Z"))],
        ),
        (
            json!({"userId": 999, "is_active": false, "id": "otro", "created_at": "2020-01-01T00:00:00.000Z"}),
            vec![],
        ),
    ];
    for (body, changes) in steps {
        for (key, value) in changes {
            expected[key] = value;
        }
        let reply = w.send_json("PUT", "/api/egresos/a", &body).await;
        assert_eq!(reply.status.as_u16(), 200, "{body}: {}", reply.text());
        let json_body = reply.json();
        assert_eq!(json_body["ok"], json!(true), "{body}");
        let item = json_body["item"].clone();
        if body.as_object().is_some_and(|o| o.contains_key("title")) {
            assert_ne!(item["updated_at"], json!(EGRESO_UPDATED_AT), "{body}");
            assert!(is_iso_ms(&item["updated_at"]), "{body}");
        }
        let mut shown = item.clone();
        shown["updated_at"] = json!(EGRESO_UPDATED_AT);
        assert_eq!(shown, expected, "{body}");
    }
    let row = egreso_row(&w.h.pool, "a").await.unwrap();
    assert_eq!(row["touched"], json!(true));
    assert_eq!(row["egreso_date_text"], json!("2026-04-02"));
    assert_eq!(row["amount_text"], json!("7.00"));
    assert_eq!(row["userId"], json!(w.admin.id));
    assert_eq!(row["is_active"], json!(true));
    assert_eq!(row["deleted_at"], Value::Null);
}

#[sqlx::test(migrations = "./migrations")]
async fn update_can_change_everything_at_once_and_leaves_other_egresos_alone(pool: PgPool) {
    let w = world(pool).await;
    seed_dataset(&w.h.pool, w.admin.id).await;
    let before_b = egreso_row(&w.h.pool, "b").await;
    let body = json!({
        "title": "Todo nuevo",
        "description": "desc",
        "amount": "5",
        "payment_method": "NINGUNO",
        "category_id": "ci",
        "egreso_date": "2026-06-01",
    });
    let reply = w.send_json("PUT", "/api/egresos/a", &body).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let item = settle_update(reply.json()["item"].clone());
    assert_eq!(
        item,
        json!({
            "id": "a",
            "title": "Todo nuevo",
            "description": "desc",
            "amount": "5",
            "payment_method": "NINGUNO",
            "categoryId": "ci",
            "egreso_date": "2026-06-01T00:00:00.000Z",
            "created_at": "2026-03-11T10:00:00.000Z",
            "updated_at": null,
            "is_active": true,
            "deleted_at": null,
            "userId": w.admin.id,
            "category": ecat_active_json("ci", "Insumos", "2024-01-02T00:00:00.000Z"),
        })
    );
    assert_eq!(egreso_row(&w.h.pool, "b").await, before_b);
}

fn settle_update(mut item: Value) -> Value {
    assert!(is_iso_ms(&item["updated_at"]), "{item}");
    assert_ne!(item["updated_at"], json!(EGRESO_UPDATED_AT), "{item}");
    item["updated_at"] = Value::Null;
    item
}

#[sqlx::test(migrations = "./migrations")]
async fn update_of_a_missing_or_deleted_egreso_is_not_found(pool: PgPool) {
    let w = world(pool).await;
    seed_dataset(&w.h.pool, w.admin.id).await;
    let before = egreso_row(&w.h.pool, "x1").await;
    for id in ["x1", "nope"] {
        let reply = w
            .send_json("PUT", &format!("{EG}/{id}"), &json!({"title": "Nuevo"}))
            .await;
        assert_not_found(&reply);
    }
    assert_eq!(egreso_row(&w.h.pool, "x1").await, before);
}

#[sqlx::test(migrations = "./migrations")]
async fn update_validates_the_body_before_looking_for_the_egreso(pool: PgPool) {
    let w = world(pool).await;
    seed_dataset(&w.h.pool, w.admin.id).await;
    let before = egreso_row(&w.h.pool, "a").await;
    let cases: Vec<(Value, Value)> = vec![
        (json!({"title": ""}), json!({"title": [TOO_SMALL]})),
        (
            json!({"title": 5}),
            json!({"title": [expected_string("number")]}),
        ),
        (
            json!({"title": null}),
            json!({"title": [expected_string("null")]}),
        ),
        (
            json!({"category_id": ""}),
            json!({"category_id": [TOO_SMALL]}),
        ),
        (
            json!({"category_id": 5}),
            json!({"category_id": [expected_string("number")]}),
        ),
        (
            json!({"description": 5}),
            json!({"description": [expected_string("number")]}),
        ),
        (json!({"amount": 0}), json!({"amount": [POSITIVE]})),
        (json!({"amount": "abc"}), json!({"amount": [POSITIVE]})),
        (json!({"amount": -1}), json!({"amount": [POSITIVE]})),
        (
            json!({"amount": null}),
            json!({"amount": ["Invalid input"]}),
        ),
        (
            json!({"amount": true}),
            json!({"amount": ["Invalid input"]}),
        ),
        (
            json!({"payment_method": "CHEQUE"}),
            json!({"payment_method": [enum_message()]}),
        ),
        (
            json!({"payment_method": null}),
            json!({"payment_method": [enum_message()]}),
        ),
        (
            json!({"egreso_date": "2026/01/01"}),
            json!({"egreso_date": [DATE_PATTERN]}),
        ),
        (
            json!({"egreso_date": 5}),
            json!({"egreso_date": [expected_string("number")]}),
        ),
        (
            json!({"title": "", "amount": 0, "egreso_date": "x"}),
            json!({"title": [TOO_SMALL], "amount": [POSITIVE], "egreso_date": [DATE_PATTERN]}),
        ),
    ];
    for id in ["a", "nope"] {
        for (body, field_errors) in &cases {
            let reply = w.send_json("PUT", &format!("{EG}/{id}"), body).await;
            assert_invalid_payload(&reply, field_errors.clone());
        }
    }
    assert_eq!(egreso_row(&w.h.pool, "a").await, before);
    let array = w.send_json("PUT", &format!("{EG}/a"), &json!([])).await;
    assert_form_error(&array, "Invalid input: expected object, received array");
}

#[sqlx::test(migrations = "./migrations")]
async fn update_with_an_unavailable_category_or_a_bad_date_changes_nothing(pool: PgPool) {
    let w = world(pool).await;
    seed_dataset(&w.h.pool, w.admin.id).await;
    ecat(
        &w.h.pool,
        "cx",
        "Inactiva",
        "2024-01-05T00:00:00.000Z",
        false,
        "inactive",
        None,
    )
    .await;
    ecat(
        &w.h.pool,
        "cd",
        "Borrada",
        "2024-01-06T00:00:00.000Z",
        false,
        "deleted",
        Some("2024-03-04T05:06:07.089"),
    )
    .await;
    let before = egreso_row(&w.h.pool, "a").await;
    for category in ["cx", "cd", "nope", "CS"] {
        let reply = w
            .send_json(
                "PUT",
                &format!("{EG}/a"),
                &json!({"title": "Cambio", "category_id": category}),
            )
            .await;
        assert_unavailable(&reply);
    }
    for date in ["2026-02-31", "2026-13-01", "2025-02-29", "2026-04-31"] {
        let reply = w
            .send_json(
                "PUT",
                &format!("{EG}/a"),
                &json!({"title": "Cambio", "egreso_date": date}),
            )
            .await;
        assert_invalid_date(&reply);
    }
    assert_eq!(egreso_row(&w.h.pool, "a").await, before);
    let same = w
        .send_json("PUT", &format!("{EG}/a"), &json!({"category_id": "cs"}))
        .await;
    assert_eq!(same.status.as_u16(), 200, "{}", same.text());
}

#[sqlx::test(migrations = "./migrations")]
async fn delete_is_logical_and_a_second_delete_is_not_found(pool: PgPool) {
    let w = world(pool).await;
    seed_dataset(&w.h.pool, w.admin.id).await;
    let before = egreso_row(&w.h.pool, "a").await.unwrap();
    let reply = w.delete(&format!("{EG}/a")).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert_eq!(
        reply.json(),
        json!({"ok": true, "message": "Egreso eliminado"})
    );
    let row = egreso_row(&w.h.pool, "a").await.unwrap();
    assert_eq!(row["is_active"], json!(false));
    assert!(row["deleted_at"].is_string(), "{row}");
    assert!(deleted_at_is_now(&w.h.pool, "Egresos", "a").await);
    for key in [
        "title",
        "amount_text",
        "egreso_date_text",
        "categoryId",
        "userId",
    ] {
        assert_eq!(row[key], before[key], "{key}");
    }
    assert_eq!(egreso_count(&w.h.pool).await, 7);
    assert_eq!(item_ids(&w.get(EG).await), vec!["d", "b", "c", "e"]);
    assert_not_found(&w.get(&format!("{EG}/a")).await);
    let total = w.get("/api/egresos/total").await;
    assert_eq!(
        total.json(),
        json!({"ok": true, "data": {"total": 2410.74, "count": 4}})
    );
    assert_not_found(&w.delete(&format!("{EG}/a")).await);
    assert_not_found(&w.delete(&format!("{EG}/x1")).await);
    assert_not_found(&w.delete(&format!("{EG}/nope")).await);
}
