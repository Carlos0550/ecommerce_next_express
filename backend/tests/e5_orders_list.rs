mod common;

use common::e1::*;
use common::e3::*;
use common::e5::*;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;

const MINE_KEYS: [&str; 10] = [
    "id",
    "items",
    "total",
    "subtotal",
    "payment_method",
    "status",
    "transfer_receipt_path",
    "created_at",
    "createdAt",
    "delivery",
];

type PageCase = (&'static str, Vec<&'static str>, Value, i64, bool, bool);

async fn three_of_mine(w: &World) {
    quick_order(&w.h.pool, "o1", Some(w.customer.id), 1).await;
    quick_order(&w.h.pool, "o2", Some(w.customer.id), 2).await;
    quick_order(&w.h.pool, "o3", Some(w.customer.id), 3).await;
    quick_order(&w.h.pool, "x1", Some(w.admin.id), 4).await;
    quick_order(&w.h.pool, "g1", None, 5).await;
}

async fn mine(w: &World, query: &str) -> Reply {
    w.h.authed("GET", &format!("{MINE}{query}"), &w.customer.token)
        .await
}

#[sqlx::test(migrations = "./migrations")]
async fn customers_list_only_their_orders_newest_first(pool: PgPool) {
    let w = world(pool).await;
    three_of_mine(&w).await;
    sqlx::query(r#"UPDATE "Orders" SET transfer_receipt_path = 'receipt-o2-1' WHERE id = 'o2'"#)
        .execute(&w.h.pool)
        .await
        .unwrap();
    for path in [MINE, "/api/orders"] {
        let reply = w.h.authed("GET", path, &w.customer.token).await;
        assert_eq!(reply.status.as_u16(), 200, "{path}: {}", reply.text());
        let body = reply.json();
        assert_eq!(
            keys_of(&body),
            sorted(&[
                "ok",
                "orders",
                "page",
                "total",
                "totalPages",
                "hasNextPage",
                "hasPrevPage"
            ])
        );
        assert_eq!(ids_of(&body["orders"]), vec!["o3", "o2", "o1"]);
        assert_eq!(body["ok"], json!(true));
        assert_eq!(body["page"], json!(1));
        assert_eq!(body["total"], json!(3));
        assert_eq!(body["totalPages"], json!(1));
        assert_eq!(body["hasNextPage"], json!(false));
        assert_eq!(body["hasPrevPage"], json!(false));
        let second = &body["orders"][1];
        assert_eq!(keys_of(second), sorted(&MINE_KEYS));
        assert_eq!(
            second,
            &json!({
                "id": "o2",
                "items": [{"id": "p1", "quantity": 2}],
                "total": "30.5",
                "subtotal": "30.5",
                "payment_method": "TRANSFERENCIA",
                "status": "PENDING",
                "transfer_receipt_path": "receipt-o2-1",
                "created_at": "2025-03-04T10:02:00.000Z",
                "createdAt": "2025-03-04T10:02:00.000Z",
                "delivery": null,
            })
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn customer_pagination_follows_node(pool: PgPool) {
    let w = world(pool).await;
    three_of_mine(&w).await;
    let cases: Vec<PageCase> = vec![
        (
            "?page=1&limit=2",
            vec!["o3", "o2"],
            json!(1),
            2,
            true,
            false,
        ),
        ("?page=2&limit=2", vec!["o1"], json!(2), 2, false, true),
        ("?limit=0", vec!["o3"], json!(1), 3, true, false),
        (
            "?page=0&limit=2",
            vec!["o3", "o2"],
            json!(0),
            2,
            true,
            false,
        ),
        (
            "?page=-1&limit=2",
            vec!["o3", "o2"],
            json!(-1),
            2,
            true,
            false,
        ),
        ("?page=5&limit=2", vec![], json!(5), 2, false, true),
        (
            "?page=1.5&limit=2",
            vec!["o2", "o1"],
            json!(1.5),
            2,
            true,
            true,
        ),
        (
            "?page=&limit=",
            vec!["o3", "o2", "o1"],
            json!(1),
            1,
            false,
            false,
        ),
        ("?limit=-4", vec!["o3"], json!(1), 3, true, false),
    ];
    for (query, ids, page, pages, next, prev) in cases {
        let reply = mine(&w, query).await;
        assert_eq!(reply.status.as_u16(), 200, "{query}: {}", reply.text());
        let body = reply.json();
        assert_eq!(ids_of(&body["orders"]), ids, "{query}");
        assert_eq!(body["page"], page, "{query}");
        assert_eq!(body["total"], json!(3), "{query}");
        assert_eq!(body["totalPages"], json!(pages), "{query}");
        assert_eq!(body["hasNextPage"], json!(next), "{query}");
        assert_eq!(body["hasPrevPage"], json!(prev), "{query}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn customer_pages_that_are_not_integers_are_database_validation_errors(pool: PgPool) {
    let w = world(pool).await;
    three_of_mine(&w).await;
    for query in [
        "?limit=abc",
        "?page=abc",
        "?limit=2.5",
        "?page=1.25&limit=2",
        "?limit=Infinity",
    ] {
        let reply = mine(&w, query).await;
        assert_db_validation(&reply);
        assert_eq!(
            reply.json()["message"],
            json!("Datos inválidos para la base de datos"),
            "{query}"
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn customers_without_orders_get_one_empty_page(pool: PgPool) {
    let w = world(pool).await;
    quick_order(&w.h.pool, "x1", Some(w.admin.id), 4).await;
    let body = mine(&w, "").await.json();
    assert_eq!(body["orders"], json!([]));
    assert_eq!(body["total"], json!(0));
    assert_eq!(body["totalPages"], json!(1));
}

#[sqlx::test(migrations = "./migrations")]
async fn listing_orders_needs_a_session(pool: PgPool) {
    let w = world(pool).await;
    assert_auth_error(&w.anonymous(MINE).await, 401, "missing_bearer_token");
    assert_auth_error(&w.anonymous(ADMIN_LIST).await, 401, "missing_bearer_token");
    let reply = w.h.authed("GET", ADMIN_LIST, &w.customer.token).await;
    assert_auth_error(&reply, 403, "forbidden");
}

async fn admin_world(pool: PgPool) -> World {
    let w = world(pool).await;
    sqlx::query(
        r#"INSERT INTO "Sales" (id, payment_method, source, total)
           VALUES ('saleABC', 'QR', 'WEB', 10)"#,
    )
    .execute(&w.h.pool)
    .await
    .unwrap();
    let mut a = OrderSeed::new("ordA", "2025-03-04T10:01:00.000Z");
    a.user_id = Some(w.customer.id);
    a.status = "PAID";
    a.sale_id = Some("saleABC");
    a.buyer_email = Some("Lucia@Correo.test");
    a.buyer_name = Some("Lucía Pérez");
    seed_order(&w.h.pool, &a).await;
    let mut b = OrderSeed::new("ordB", "2025-03-04T10:02:00.000Z");
    b.status = "SHIPPED";
    b.buyer_email = Some("marcos@correo.test");
    b.buyer_name = Some("Marcos");
    b.payment_method = "EFECTIVO";
    seed_order(&w.h.pool, &b).await;
    let mut c = OrderSeed::new("ordC", "2025-03-04T10:03:00.000Z");
    c.user_id = Some(w.admin.id);
    c.buyer_email = None;
    c.buyer_name = None;
    c.receipt = Some("receipt-ordC-9");
    seed_order(&w.h.pool, &c).await;
    w
}

#[sqlx::test(migrations = "./migrations")]
async fn admins_see_every_order_with_user_and_sale(pool: PgPool) {
    let w = admin_world(pool).await;
    let reply = w.get(ADMIN_LIST).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let body = reply.json();
    assert_eq!(keys_of(&body), sorted(&["ok", "orders", "pagination"]));
    assert_eq!(ids_of(&body["orders"]), vec!["ordC", "ordB", "ordA"]);
    assert_eq!(
        body["pagination"],
        json!({"total": 3, "page": 1, "limit": 20, "totalPages": 1, "hasNextPage": false, "hasPrevPage": false})
    );
    let mut keys: Vec<&str> = ROW_KEYS.to_vec();
    keys.extend(["user", "sale"]);
    let a = &body["orders"][2];
    assert_eq!(keys_of(a), sorted(&keys));
    assert_eq!(
        a,
        &json!({
            "id": "ordA",
            "userId": w.customer.id,
            "items": [{"id": "p1", "quantity": 2}],
            "total": "30.5",
            "payment_method": "TRANSFERENCIA",
            "created_at": "2025-03-04T10:01:00.000Z",
            "buyer_email": "Lucia@Correo.test",
            "buyer_name": "Lucía Pérez",
            "saleId": "saleABC",
            "transfer_receipt_path": null,
            "buyer_phone": null,
            "subtotal": "30.5",
            "status": "PAID",
            "buyer_street": null,
            "buyer_city": null,
            "buyer_postal_code": null,
            "buyer_province": null,
            "delivery": null,
            "user": {"id": w.customer.id, "name": "ana", "email": "ana@tienda.com"},
            "sale": {"id": "saleABC", "source": "WEB", "payment_method": "QR"},
        })
    );
    assert_eq!(body["orders"][1]["user"], Value::Null);
    assert_eq!(body["orders"][1]["sale"], Value::Null);
    assert_eq!(
        body["orders"][0]["user"],
        json!({"id": w.admin.id, "name": "jefe", "email": "jefe@tienda.com"})
    );
    assert!(!reply.text().contains("password"));
}

#[sqlx::test(migrations = "./migrations")]
async fn admins_filter_by_exact_status(pool: PgPool) {
    let w = admin_world(pool).await;
    for (query, ids) in [
        ("?status=ALL", vec!["ordC", "ordB", "ordA"]),
        ("?status=", vec!["ordC", "ordB", "ordA"]),
        ("?status=PAID", vec!["ordA"]),
        ("?status=SHIPPED", vec!["ordB"]),
        ("?status=REFUNDED", vec![]),
    ] {
        let reply = w.get(&format!("{ADMIN_LIST}{query}")).await;
        assert_eq!(reply.status.as_u16(), 200, "{query}: {}", reply.text());
        assert_eq!(ids_of(&reply.json()["orders"]), ids, "{query}");
        assert_eq!(
            reply.json()["pagination"]["total"],
            json!(ids.len()),
            "{query}"
        );
    }
    for query in ["?status=paid", "?status=NOPE", "?status=all"] {
        assert_db_validation(&w.get(&format!("{ADMIN_LIST}{query}")).await);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn admins_search_id_email_name_and_sale(pool: PgPool) {
    let w = admin_world(pool).await;
    for (q, ids) in [
        ("orda", vec!["ordA"]),
        ("ORD", vec!["ordC", "ordB", "ordA"]),
        ("lucia@", vec!["ordA"]),
        ("MARCOS", vec!["ordB"]),
        ("p%C3%A9rez", vec!["ordA"]),
        ("saleabc", vec!["ordA"]),
        ("%20%20marcos%20", vec!["ordB"]),
        ("%20%20", vec!["ordC", "ordB", "ordA"]),
        ("zzz", vec![]),
    ] {
        let reply = w.get(&format!("{ADMIN_LIST}?q={q}")).await;
        assert_eq!(reply.status.as_u16(), 200, "{q}: {}", reply.text());
        assert_eq!(ids_of(&reply.json()["orders"]), ids, "{q}");
    }
    let both = w.get(&format!("{ADMIN_LIST}?q=ord&status=SHIPPED")).await;
    assert_eq!(ids_of(&both.json()["orders"]), vec!["ordB"]);
}

#[sqlx::test(migrations = "./migrations")]
async fn admin_pagination_clamps_like_node(pool: PgPool) {
    let w = admin_world(pool).await;
    let cases: Vec<(&str, Vec<&str>, Value)> = vec![
        (
            "?limit=2",
            vec!["ordC", "ordB"],
            json!({"total": 3, "page": 1, "limit": 2, "totalPages": 2, "hasNextPage": true, "hasPrevPage": false}),
        ),
        (
            "?limit=2&page=2",
            vec!["ordA"],
            json!({"total": 3, "page": 2, "limit": 2, "totalPages": 2, "hasNextPage": false, "hasPrevPage": true}),
        ),
        (
            "?limit=500",
            vec!["ordC", "ordB", "ordA"],
            json!({"total": 3, "page": 1, "limit": 100, "totalPages": 1, "hasNextPage": false, "hasPrevPage": false}),
        ),
        (
            "?limit=0",
            vec!["ordC", "ordB", "ordA"],
            json!({"total": 3, "page": 1, "limit": 20, "totalPages": 1, "hasNextPage": false, "hasPrevPage": false}),
        ),
        (
            "?limit=-5",
            vec!["ordC"],
            json!({"total": 3, "page": 1, "limit": 1, "totalPages": 3, "hasNextPage": true, "hasPrevPage": false}),
        ),
        (
            "?limit=abc&page=abc",
            vec!["ordC", "ordB", "ordA"],
            json!({"total": 3, "page": 1, "limit": 20, "totalPages": 1, "hasNextPage": false, "hasPrevPage": false}),
        ),
        (
            "?limit=1&page=-2",
            vec!["ordC"],
            json!({"total": 3, "page": 1, "limit": 1, "totalPages": 3, "hasNextPage": true, "hasPrevPage": false}),
        ),
        (
            "?limit=1&page=9",
            vec![],
            json!({"total": 3, "page": 9, "limit": 1, "totalPages": 3, "hasNextPage": false, "hasPrevPage": true}),
        ),
    ];
    for (query, ids, pagination) in cases {
        let reply = w.get(&format!("{ADMIN_LIST}{query}")).await;
        assert_eq!(reply.status.as_u16(), 200, "{query}: {}", reply.text());
        assert_eq!(ids_of(&reply.json()["orders"]), ids, "{query}");
        assert_eq!(reply.json()["pagination"], pagination, "{query}");
    }
    for query in ["?limit=2.5", "?limit=2&page=1.25"] {
        assert_db_validation(&w.get(&format!("{ADMIN_LIST}{query}")).await);
    }
}

fn status_uri(id: &str) -> String {
    format!("/api/orders/{id}/status")
}

#[sqlx::test(migrations = "./migrations")]
async fn admins_set_any_status_in_any_case(pool: PgPool) {
    let w = admin_world(pool).await;
    for status in STATUSES.iter().rev() {
        let sent = status.to_lowercase();
        let reply = w
            .send_json("PATCH", &status_uri("ordA"), &json!({ "status": sent }))
            .await;
        assert_eq!(reply.status.as_u16(), 200, "{status}: {}", reply.text());
        let body = reply.json();
        assert_eq!(keys_of(&body), sorted(&["ok", "order"]));
        assert_eq!(keys_of(&body["order"]), sorted(&ROW_KEYS));
        assert_eq!(body["order"]["status"], json!(status));
        assert_eq!(body["order"]["id"], json!("ordA"));
        assert_eq!(body["order"]["saleId"], json!("saleABC"));
        assert_eq!(body["order"]["total"], json!("30.5"));
        assert_eq!(row(&w.h.pool, "ordA").await["status"], json!(status));
    }
    assert_eq!(row(&w.h.pool, "ordB").await["status"], json!("SHIPPED"));
}

#[sqlx::test(migrations = "./migrations")]
async fn an_unknown_status_is_rejected_before_looking_up_the_order(pool: PgPool) {
    let w = admin_world(pool).await;
    for body in [
        json!({"status": "nope"}),
        json!({"status": ""}),
        json!({}),
        json!({"status": 3}),
    ] {
        for id in ["ordA", "missing"] {
            let reply = w.send_json("PATCH", &status_uri(id), &body).await;
            assert_app_error(&reply, 400, "invalid_status", "Estado inválido");
            assert!(reply.json().get("details").is_none());
        }
    }
    let empty =
        w.h.send(authed("PATCH", &status_uri("ordA"), &w.admin.token))
            .await;
    assert_app_error(&empty, 400, "invalid_status", "Estado inválido");
    assert_eq!(row(&w.h.pool, "ordA").await["status"], json!("PAID"));
}

#[sqlx::test(migrations = "./migrations")]
async fn changing_the_status_of_a_missing_order_is_not_found(pool: PgPool) {
    let w = admin_world(pool).await;
    let reply = w
        .send_json("PATCH", &status_uri("missing"), &json!({"status": "paid"}))
        .await;
    assert_order_not_found(&reply);
}

#[sqlx::test(migrations = "./migrations")]
async fn only_admins_change_statuses(pool: PgPool) {
    let w = admin_world(pool).await;
    let body = json!({"status": "CANCELLED"});
    let anonymous = w.h.send(json_rq("PATCH", &status_uri("ordA"), &body)).await;
    assert_auth_error(&anonymous, 401, "missing_bearer_token");
    let customer =
        w.h.authed_json("PATCH", &status_uri("ordA"), &w.customer.token, &body)
            .await;
    assert_auth_error(&customer, 403, "forbidden");
    assert_eq!(row(&w.h.pool, "ordA").await["status"], json!("PAID"));
}
