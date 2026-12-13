mod common;

use common::e1::*;
use common::e3::*;
use serde_json::{Value, json};
use sqlx::PgPool;

const POSITIVE: &str = "El monto debe ser mayor a 0";

async fn titled(w: &World, id: &str, title: &str) {
    egreso(
        &w.h.pool,
        &EgresoSeed {
            id,
            title,
            description: None,
            amount: "1.00",
            method: "QR",
            category: "cs",
            date: "2026-01-01",
            created_at: "2026-01-01T00:00:00.000Z",
            is_active: true,
            deleted_at: None,
            user_id: None,
        },
    )
    .await;
}

#[sqlx::test(migrations = "./migrations")]
async fn search_treats_percent_underscore_and_backslash_literally(pool: PgPool) {
    let w = world(pool).await;
    ecat_active(&w.h.pool, "cs", "Servicios", "2024-01-01T00:00:00.000Z").await;
    for (id, title) in [
        ("p1", "Descuento 100%"),
        ("p2", "Descuento 1000"),
        ("u1", "a_b"),
        ("u2", "axb"),
        ("s1", "a\\b"),
        ("s2", "ab"),
    ] {
        titled(&w, id, title).await;
    }
    let cases: Vec<(&str, Vec<&str>)> = vec![
        ("100%25", vec!["p1"]),
        ("a_b", vec!["u1"]),
        ("a%5Cb", vec!["s1"]),
        ("%25", vec!["p1"]),
    ];
    for (search, expected) in cases {
        let reply = w.get(&format!("/api/egresos?search={search}")).await;
        let mut ids = item_ids(&reply);
        ids.sort();
        assert_eq!(ids, expected, "{search}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn page_and_limit_are_read_with_number_semantics(pool: PgPool) {
    let w = world(pool).await;
    ecat_active(&w.h.pool, "cs", "Servicios", "2024-01-01T00:00:00.000Z").await;
    titled(&w, "a", "A").await;
    for (query, page, limit) in [
        ("?page=0x10", 16, 20),
        ("?page=0b11", 3, 20),
        ("?page=0o7", 7, 20),
        ("?page=%20%205%20", 5, 20),
        ("?limit=1e1", 1, 10),
        ("?page=1e1&limit=0x32", 10, 50),
    ] {
        let reply = w.get(&format!("/api/egresos{query}")).await;
        assert_eq!(reply.status.as_u16(), 200, "{query}: {}", reply.text());
        let pagination = reply.json()["data"]["pagination"].clone();
        assert_eq!(pagination["page"], json!(page), "{query}");
        assert_eq!(pagination["limit"], json!(limit), "{query}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn odd_query_values_get_the_zod_messages(pool: PgPool) {
    let w = world(pool).await;
    let infinite = "Invalid input: expected number, received number";
    let cases: Vec<(&str, Value)> = vec![
        ("?page=Infinity", json!({"page": [infinite]})),
        ("?page=-Infinity", json!({"page": [infinite]})),
        ("?limit=%2BInfinity", json!({"limit": [infinite]})),
        (
            "?page=9007199254740993",
            json!({"page": ["Too big: expected int to be <=9007199254740991"]}),
        ),
        ("?page=1&page=2", json!({"page": ["Invalid input"]})),
        ("?limit=1&limit=2", json!({"limit": ["Invalid input"]})),
        (
            "?search=a&search=b",
            json!({"search": ["Invalid input: expected string, received array"]}),
        ),
        (
            "?category_id=a&category_id=b",
            json!({"category_id": ["Invalid input: expected string, received array"]}),
        ),
        (
            "?start_date=2026-01-01&start_date=2026-01-02",
            json!({"start_date": ["Invalid input: expected string, received array"]}),
        ),
    ];
    for (query, field_errors) in cases {
        let reply = w.get(&format!("/api/egresos{query}")).await;
        assert_invalid_payload(&reply, field_errors);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn save_reads_amounts_like_parse_float(pool: PgPool) {
    let w = world(pool).await;
    ecat_active(&w.h.pool, "cs", "Servicios", "2024-01-01T00:00:00.000Z").await;
    for (amount, shown) in [
        ("+5", "5"),
        ("5.", "5"),
        ("1e", "1"),
        ("1.5.5", "1.5"),
        ("\n 3", "3"),
        ("1e+2", "100"),
        ("1E2", "100"),
        ("2.50kg", "2.5"),
    ] {
        let body = with(egreso_body(), "amount", json!(amount));
        let reply = w.send_json("POST", "/api/egresos/save", &body).await;
        assert_eq!(reply.status.as_u16(), 201, "{amount}: {}", reply.text());
        assert_eq!(reply.json()["item"]["amount"], json!(shown), "{amount}");
    }
    for amount in [
        "Infinity",
        "-Infinity",
        "+Infinity",
        ".",
        "-",
        "e5",
        "-5",
        "x1",
    ] {
        let body = with(egreso_body(), "amount", json!(amount));
        let reply = w.send_json("POST", "/api/egresos/save", &body).await;
        assert_invalid_payload(&reply, json!({"amount": [POSITIVE]}));
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn static_paths_with_other_methods_fall_into_the_id_routes_like_express(pool: PgPool) {
    let w = world(pool).await;
    let egreso_routes = [
        ("PUT", "/api/egresos/total"),
        ("PUT", "/api/egresos/save"),
        ("PUT", "/api/egresos/categories"),
        ("GET", "/api/egresos/save"),
        ("DELETE", "/api/egresos/total"),
        ("DELETE", "/api/egresos/save"),
        ("DELETE", "/api/egresos/categories"),
    ];
    for (method, path) in egreso_routes {
        let reply = w.send_json(method, path, &json!({"title": "X"})).await;
        assert_app_error(&reply, 404, "egreso_not_found", "Egreso no encontrado");
    }
    for (method, path) in [
        ("PUT", "/api/egresos/categories/active"),
        ("DELETE", "/api/egresos/categories/active"),
    ] {
        let reply = w.send_json(method, path, &json!({"title": "X"})).await;
        assert_app_error(
            &reply,
            404,
            "egreso_category_not_found",
            "Categoría no encontrada",
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn trailing_slashes_reach_the_same_routes(pool: PgPool) {
    let w = world(pool).await;
    for path in [
        "/api/egresos/",
        "/api/egresos/total/",
        "/api/egresos/categories/",
        "/api/egresos/categories/active/",
    ] {
        let reply = w.get(path).await;
        assert_eq!(reply.status.as_u16(), 200, "{path}: {}", reply.text());
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn an_active_egreso_with_deleted_at_set_is_hidden_from_list_and_total(pool: PgPool) {
    let w = world(pool).await;
    seed_dataset(&w.h.pool, w.admin.id).await;
    for (id, amount) in [("z1", "1000.00"), ("z2", "2000.00")] {
        egreso(
            &w.h.pool,
            &EgresoSeed {
                id,
                title: "Zombi",
                description: Some("zombi"),
                amount,
                method: "QR",
                category: "cs",
                date: "2026-03-10",
                created_at: "2026-03-15T10:00:00.000Z",
                is_active: true,
                deleted_at: Some("2026-03-20T00:00:00"),
                user_id: Some(w.admin.id),
            },
        )
        .await;
    }
    let list = w.get("/api/egresos").await;
    assert_eq!(item_ids(&list), vec!["d", "b", "a", "c", "e"]);
    assert_eq!(list.json()["data"]["pagination"]["total"], json!(5));
    let searched = w.get("/api/egresos?search=zombi").await;
    assert!(item_ids(&searched).is_empty());
    let total = w.get("/api/egresos/total").await;
    assert_eq!(
        total.json(),
        json!({"ok": true, "data": {"total": 3910.74, "count": 5}})
    );
    let filtered = w.get("/api/egresos/total?category_id=cs").await;
    assert_eq!(
        filtered.json(),
        json!({"ok": true, "data": {"total": 1610.49, "count": 3}})
    );
}
