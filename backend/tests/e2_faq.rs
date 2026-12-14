mod common;

use common::e1::*;
use common::e2::*;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;

const FAQ: &str = "/api/faq";
const NOT_FOUND: &str = "FAQ no encontrada";
const VALIDATION: &str = "Datos de entrada inválidos";

struct World {
    h: Harness,
    admin: Seed,
    customer: Seed,
}

async fn world(pool: PgPool) -> World {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    let customer = seed_customer(&h.pool, "ana@tienda.com").await;
    World { h, admin, customer }
}

fn assert_validation(reply: &Reply, details: Vec<Value>) {
    assert_app_error(reply, 400, "validation_error", VALIDATION);
    assert_eq!(
        reply.json()["details"],
        Value::Array(details),
        "{}",
        reply.text()
    );
}

fn ids(body: &Value) -> Vec<String> {
    body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap().to_string())
        .collect()
}

async fn seed_mixed(pool: &PgPool) {
    faq(pool, "a", 1, true, "2024-01-01T10:00:00.000Z", None).await;
    faq(pool, "b", 0, true, "2024-01-01T10:00:00.000Z", None).await;
    faq(pool, "c", 0, true, "2024-01-01T11:30:15.456Z", None).await;
    faq(pool, "d", 0, false, "2024-01-01T12:00:00.000Z", None).await;
    faq(
        pool,
        "e",
        0,
        true,
        "2024-01-01T13:00:00.000Z",
        Some("2024-03-04T05:06:07.089"),
    )
    .await;
    faq(
        pool,
        "f",
        2,
        false,
        "2024-01-01T14:00:00.000Z",
        Some("2024-03-04T05:06:07.089"),
    )
    .await;
}

#[sqlx::test(migrations = "./migrations")]
async fn public_list_has_only_active_undeleted_ordered_by_position_then_newest(pool: PgPool) {
    let w = world(pool).await;
    seed_mixed(&w.h.pool).await;
    let reply = w.h.send(Rq::get(FAQ)).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert_eq!(
        reply.json(),
        json!({"ok": true, "items": [
            faq_json("c", 0, true, "2024-01-01T11:30:15.456Z", None),
            faq_json("b", 0, true, "2024-01-01T10:00:00.000Z", None),
            faq_json("a", 1, true, "2024-01-01T10:00:00.000Z", None),
        ]})
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn public_list_is_open_to_anyone_and_empty_is_an_empty_array(pool: PgPool) {
    let w = world(pool).await;
    let anonymous = w.h.send(Rq::get(FAQ)).await;
    assert_eq!(anonymous.status.as_u16(), 200);
    assert_eq!(anonymous.json(), json!({"ok": true, "items": []}));
    let customer = w.h.authed("GET", FAQ, &w.customer.token).await;
    assert_eq!(customer.status.as_u16(), 200);
    assert_eq!(customer.json(), json!({"ok": true, "items": []}));
}

#[sqlx::test(migrations = "./migrations")]
async fn public_list_hides_a_faq_as_soon_as_it_is_deleted_or_switched_off(pool: PgPool) {
    let w = world(pool).await;
    faq(&w.h.pool, "a", 0, true, "2024-01-01T10:00:00.000Z", None).await;
    faq(&w.h.pool, "b", 1, true, "2024-01-01T10:00:00.000Z", None).await;
    let deleted =
        w.h.authed("DELETE", &format!("{FAQ}/a"), &w.admin.token)
            .await;
    assert_ok(&deleted);
    let off =
        w.h.authed_json(
            "PUT",
            &format!("{FAQ}/b"),
            &w.admin.token,
            &json!({"is_active": false}),
        )
        .await;
    assert_eq!(off.status.as_u16(), 200, "{}", off.text());
    let reply = w.h.send(Rq::get(FAQ)).await;
    assert_eq!(reply.json(), json!({"ok": true, "items": []}));
}

#[sqlx::test(migrations = "./migrations")]
async fn admin_list_includes_deleted_and_inactive_and_total_ignores_filters(pool: PgPool) {
    let w = world(pool).await;
    seed_mixed(&w.h.pool).await;
    let reply = w.h.authed("GET", "/api/faq/admin", &w.admin.token).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert_eq!(
        reply.json(),
        json!({"ok": true, "page": 1, "total": 6, "items": [
            faq_json("e", 0, true, "2024-01-01T13:00:00.000Z", Some("2024-03-04T05:06:07.089Z")),
            faq_json("d", 0, false, "2024-01-01T12:00:00.000Z", None),
            faq_json("c", 0, true, "2024-01-01T11:30:15.456Z", None),
            faq_json("b", 0, true, "2024-01-01T10:00:00.000Z", None),
            faq_json("a", 1, true, "2024-01-01T10:00:00.000Z", None),
            faq_json("f", 2, false, "2024-01-01T14:00:00.000Z", Some("2024-03-04T05:06:07.089Z")),
        ]})
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn admin_list_pages_and_falls_back_to_page_1_limit_50_when_the_query_is_unusable(
    pool: PgPool,
) {
    let w = world(pool).await;
    sqlx::query(
        r#"INSERT INTO "FAQ" (id, question, answer, "position", is_active, created_at, updated_at)
           SELECT 'f' || lpad(g::text, 3, '0'), 'q', 'a', 0, true,
                  timestamptz '2024-01-01 00:00:00+00' + make_interval(mins => g), now()
           FROM generate_series(1, 120) g"#,
    )
    .execute(&w.h.pool)
    .await
    .unwrap();
    let cases: [(&str, u64, &str, &str, usize); 17] = [
        ("", 1, "f120", "f071", 50),
        ("?page=1&limit=50", 1, "f120", "f071", 50),
        ("?page=2", 2, "f070", "f021", 50),
        ("?page=3", 3, "f020", "f001", 20),
        ("?page=2&limit=10", 2, "f110", "f101", 10),
        ("?page=12&limit=10", 12, "f010", "f001", 10),
        ("?limit=5", 1, "f120", "f116", 5),
        ("?limit=1000", 1, "f120", "f001", 120),
        ("?limit=1", 1, "f120", "f120", 1),
        ("?page=0", 1, "f120", "f071", 50),
        ("?page=0&limit=10", 1, "f120", "f071", 50),
        ("?limit=abc", 1, "f120", "f071", 50),
        ("?page=1.5", 1, "f120", "f071", 50),
        ("?page=3&limit=abc", 1, "f120", "f071", 50),
        ("?page=3&limit=0", 1, "f120", "f071", 50),
        ("?page=-1&limit=10", 1, "f120", "f071", 50),
        ("?page=&limit=", 1, "f120", "f071", 50),
    ];
    for (query, page, first, last, count) in cases {
        let reply =
            w.h.authed("GET", &format!("/api/faq/admin{query}"), &w.admin.token)
                .await;
        assert_eq!(reply.status.as_u16(), 200, "{query}: {}", reply.text());
        let body = reply.json();
        let found = ids(&body);
        assert_eq!(found.len(), count, "{query}: cantidad");
        assert_eq!(found.first().unwrap(), first, "{query}: primero");
        assert_eq!(found.last().unwrap(), last, "{query}: último");
        assert_eq!(body["page"], json!(page), "{query}: page");
        assert_eq!(body["total"], json!(120), "{query}: total");
        let mut keys: Vec<&String> = body.as_object().unwrap().keys().collect();
        keys.sort();
        assert_eq!(keys, ["items", "ok", "page", "total"], "{query}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn admin_list_past_the_last_page_is_empty_but_keeps_page_and_total(pool: PgPool) {
    let w = world(pool).await;
    seed_mixed(&w.h.pool).await;
    let reply =
        w.h.authed("GET", "/api/faq/admin?page=4&limit=2", &w.admin.token)
            .await;
    assert_eq!(
        reply.json(),
        json!({"ok": true, "items": [], "page": 4, "total": 6})
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn create_applies_defaults_and_answers_201_with_the_stored_row(pool: PgPool) {
    let w = world(pool).await;
    let reply =
        w.h.authed_json(
            "POST",
            FAQ,
            &w.admin.token,
            &json!({"question": "¿Hacen envíos?", "answer": "Sí, a todo el país"}),
        )
        .await;
    assert_eq!(reply.status.as_u16(), 201, "{}", reply.text());
    let body = reply.json();
    assert_eq!(body["ok"], json!(true));
    let item = &body["item"];
    assert!(looks_like_cuid(&item["id"]), "id: {item}");
    assert_eq!(item["question"], json!("¿Hacen envíos?"));
    assert_eq!(item["answer"], json!("Sí, a todo el país"));
    assert_eq!(item["position"], json!(0));
    assert_eq!(item["is_active"], json!(true));
    assert_eq!(item["deleted_at"], Value::Null);
    assert!(is_iso_ms(&item["created_at"]), "{item}");
    assert!(is_iso_ms(&item["updated_at"]), "{item}");
    let mut keys: Vec<&String> = item.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "answer",
            "created_at",
            "deleted_at",
            "id",
            "is_active",
            "position",
            "question",
            "updated_at"
        ]
    );
    let id = item["id"].as_str().unwrap();
    let row = faq_row(&w.h.pool, id).await.unwrap();
    assert_eq!(row.question, "¿Hacen envíos?");
    assert_eq!(row.position, 0);
    assert!(row.is_active);
    assert!(!row.deleted);
    assert_eq!(faq_count(&w.h.pool).await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn create_keeps_explicit_values_and_the_new_faq_shows_in_the_public_list(pool: PgPool) {
    let w = world(pool).await;
    let cases: [(Value, i32, bool); 4] = [
        (json!({"position": 7, "is_active": false}), 7, false),
        (json!({"position": 0, "is_active": true}), 0, true),
        (json!({"position": 12}), 12, true),
        (json!({"is_active": false}), 0, false),
    ];
    for (extra, position, active) in cases {
        let mut body = json!({"question": "q", "answer": "a"});
        body.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let reply = w.h.authed_json("POST", FAQ, &w.admin.token, &body).await;
        assert_eq!(reply.status.as_u16(), 201, "{body}: {}", reply.text());
        let item = &reply.json()["item"];
        assert_eq!(item["position"], json!(position), "{body}");
        assert_eq!(item["is_active"], json!(active), "{body}");
        let row = faq_row(&w.h.pool, item["id"].as_str().unwrap())
            .await
            .unwrap();
        assert_eq!((row.position, row.is_active), (position, active), "{body}");
    }
    let public = w.h.send(Rq::get(FAQ)).await.json();
    assert_eq!(public["items"].as_array().unwrap().len(), 2);
}

#[sqlx::test(migrations = "./migrations")]
async fn create_accepts_whitespace_text_whole_floats_and_unicode_as_sent(pool: PgPool) {
    let w = world(pool).await;
    let raw = r#"{"question":"   ","answer":"ñandú 🦤","position":2.0}"#;
    let reply =
        w.h.send(authed("POST", FAQ, &w.admin.token).json_body(raw))
            .await;
    assert_eq!(reply.status.as_u16(), 201, "{}", reply.text());
    let item = &reply.json()["item"];
    assert_eq!(item["question"], json!("   "));
    assert_eq!(item["answer"], json!("ñandú 🦤"));
    assert_eq!(item["position"], json!(2));
}

#[sqlx::test(migrations = "./migrations")]
async fn create_discards_unknown_keys_and_never_trusts_server_fields(pool: PgPool) {
    let w = world(pool).await;
    let reply =
        w.h.authed_json(
            "POST",
            FAQ,
            &w.admin.token,
            &json!({
                "question": "q", "answer": "a",
                "id": "mio", "deleted_at": "2020-01-01T00:00:00.000Z",
                "created_at": "2020-01-01T00:00:00.000Z", "updated_at": "2020-01-01T00:00:00.000Z",
                "extra": [1, 2], "admin": true
            }),
        )
        .await;
    assert_eq!(reply.status.as_u16(), 201, "{}", reply.text());
    let item = &reply.json()["item"];
    assert_ne!(item["id"], json!("mio"));
    assert_eq!(item["deleted_at"], Value::Null);
    assert_ne!(item["created_at"], json!("2020-01-01T00:00:00.000Z"));
    assert!(item.get("extra").is_none());
    assert!(item.get("admin").is_none());
    assert!(faq_row(&w.h.pool, "mio").await.is_none());
    assert_eq!(faq_count(&w.h.pool).await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn create_reports_each_validation_error_with_zod_details_and_writes_nothing(pool: PgPool) {
    let w = world(pool).await;
    let too_small =
        |path: &str, what: &str| detail(path, "too_small", &format!("Too small: expected {what}"));
    let invalid = |path: &str, message: &str| detail(path, "invalid_type", message);
    let cases: Vec<(Value, Vec<Value>)> = vec![
        (
            json!({"question": "", "answer": "a"}),
            vec![too_small("question", "string to have >=1 characters")],
        ),
        (
            json!({"question": "q", "answer": ""}),
            vec![too_small("answer", "string to have >=1 characters")],
        ),
        (
            json!({"question": "q"}),
            vec![invalid(
                "answer",
                "Invalid input: expected string, received undefined",
            )],
        ),
        (
            json!({"answer": "a"}),
            vec![invalid(
                "question",
                "Invalid input: expected string, received undefined",
            )],
        ),
        (
            json!({}),
            vec![
                invalid(
                    "question",
                    "Invalid input: expected string, received undefined",
                ),
                invalid(
                    "answer",
                    "Invalid input: expected string, received undefined",
                ),
            ],
        ),
        (
            json!({"question": 5, "answer": null}),
            vec![
                invalid(
                    "question",
                    "Invalid input: expected string, received number",
                ),
                invalid("answer", "Invalid input: expected string, received null"),
            ],
        ),
        (
            json!({"question": "q", "answer": "a", "position": -1}),
            vec![too_small("position", "number to be >=0")],
        ),
        (
            json!({"question": "q", "answer": "a", "position": 1.5}),
            vec![invalid(
                "position",
                "Invalid input: expected int, received number",
            )],
        ),
        (
            json!({"question": "q", "answer": "a", "position": -1.5}),
            vec![invalid(
                "position",
                "Invalid input: expected int, received number",
            )],
        ),
        (
            json!({"question": "q", "answer": "a", "position": "1"}),
            vec![invalid(
                "position",
                "Invalid input: expected number, received string",
            )],
        ),
        (
            json!({"question": "q", "answer": "a", "position": null}),
            vec![invalid(
                "position",
                "Invalid input: expected number, received null",
            )],
        ),
        (
            json!({"question": "q", "answer": "a", "is_active": "yes"}),
            vec![invalid(
                "is_active",
                "Invalid input: expected boolean, received string",
            )],
        ),
        (
            json!({"question": "q", "answer": "a", "is_active": 1}),
            vec![invalid(
                "is_active",
                "Invalid input: expected boolean, received number",
            )],
        ),
        (
            json!({"question": "", "answer": "", "position": -3, "is_active": "no"}),
            vec![
                too_small("question", "string to have >=1 characters"),
                too_small("answer", "string to have >=1 characters"),
                too_small("position", "number to be >=0"),
                invalid(
                    "is_active",
                    "Invalid input: expected boolean, received string",
                ),
            ],
        ),
        (
            json!([]),
            vec![invalid(
                "",
                "Invalid input: expected object, received array",
            )],
        ),
    ];
    for (body, details) in cases {
        let reply = w.h.authed_json("POST", FAQ, &w.admin.token, &body).await;
        assert_validation(&reply, details);
    }
    assert_eq!(faq_count(&w.h.pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn create_without_a_body_is_a_validation_error_expecting_an_object(pool: PgPool) {
    let w = world(pool).await;
    let reply = w.h.authed("POST", FAQ, &w.admin.token).await;
    assert_validation(
        &reply,
        vec![detail(
            "",
            "invalid_type",
            "Invalid input: expected object, received undefined",
        )],
    );
    assert_eq!(faq_count(&w.h.pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn update_changes_only_the_sent_fields_and_touches_updated_at(pool: PgPool) {
    let w = world(pool).await;
    let cases: [(Value, &str, &str, i32, bool); 5] = [
        (
            json!({"question": "Nueva"}),
            "Nueva",
            "Respuesta x",
            3,
            true,
        ),
        (json!({"answer": "Otra"}), "Pregunta x", "Otra", 3, true),
        (json!({"position": 0}), "Pregunta x", "Respuesta x", 0, true),
        (
            json!({"is_active": false}),
            "Pregunta x",
            "Respuesta x",
            3,
            false,
        ),
        (
            json!({"question": "Q", "answer": "A", "position": 9, "is_active": false}),
            "Q",
            "A",
            9,
            false,
        ),
    ];
    for (body, question, answer, position, active) in cases {
        sqlx::query(r#"DELETE FROM "FAQ""#)
            .execute(&w.h.pool)
            .await
            .unwrap();
        faq(&w.h.pool, "x", 3, true, "2024-01-01T10:00:00.000Z", None).await;
        let reply =
            w.h.authed_json("PUT", &format!("{FAQ}/x"), &w.admin.token, &body)
                .await;
        assert_eq!(reply.status.as_u16(), 200, "{body}: {}", reply.text());
        let json = reply.json();
        assert_eq!(json["ok"], json!(true));
        let item = &json["item"];
        assert_eq!(item["id"], json!("x"), "{body}");
        assert_eq!(item["question"], json!(question), "{body}");
        assert_eq!(item["answer"], json!(answer), "{body}");
        assert_eq!(item["position"], json!(position), "{body}");
        assert_eq!(item["is_active"], json!(active), "{body}");
        assert_eq!(
            item["created_at"],
            json!("2024-01-01T10:00:00.000Z"),
            "{body}"
        );
        assert_eq!(item["deleted_at"], Value::Null, "{body}");
        assert_ne!(item["updated_at"], json!(FAQ_UPDATED_AT), "{body}");
        assert!(is_iso_ms(&item["updated_at"]));
        let row = faq_row(&w.h.pool, "x").await.unwrap();
        assert_eq!(
            (
                row.question.as_str(),
                row.answer.as_str(),
                row.position,
                row.is_active
            ),
            (question, answer, position, active),
            "{body}"
        );
        assert!(row.touched, "{body}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn update_with_an_empty_object_is_valid_and_changes_no_field(pool: PgPool) {
    let w = world(pool).await;
    faq(&w.h.pool, "x", 3, true, "2024-01-01T10:00:00.000Z", None).await;
    let reply =
        w.h.authed_json("PUT", &format!("{FAQ}/x"), &w.admin.token, &json!({}))
            .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let item = &reply.json()["item"];
    assert_eq!(item["question"], json!("Pregunta x"));
    assert_eq!(item["answer"], json!("Respuesta x"));
    assert_eq!(item["position"], json!(3));
    assert_eq!(item["is_active"], json!(true));
}

#[sqlx::test(migrations = "./migrations")]
async fn update_ignores_unknown_keys_and_cannot_rewrite_the_id(pool: PgPool) {
    let w = world(pool).await;
    faq(&w.h.pool, "x", 3, true, "2024-01-01T10:00:00.000Z", None).await;
    let reply =
        w.h.authed_json(
            "PUT",
            &format!("{FAQ}/x"),
            &w.admin.token,
            &json!({"id": "otro", "deleted_at": "2020-01-01T00:00:00.000Z", "answer": "Z"}),
        )
        .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let item = &reply.json()["item"];
    assert_eq!(item["id"], json!("x"));
    assert_eq!(item["deleted_at"], Value::Null);
    assert_eq!(item["answer"], json!("Z"));
    assert!(faq_row(&w.h.pool, "otro").await.is_none());
}

#[sqlx::test(migrations = "./migrations")]
async fn update_validation_errors_use_the_same_details_and_come_before_the_lookup(pool: PgPool) {
    let w = world(pool).await;
    faq(&w.h.pool, "x", 3, true, "2024-01-01T10:00:00.000Z", None).await;
    let too_small =
        |path: &str, what: &str| detail(path, "too_small", &format!("Too small: expected {what}"));
    let cases: Vec<(Value, Vec<Value>)> = vec![
        (
            json!({"question": ""}),
            vec![too_small("question", "string to have >=1 characters")],
        ),
        (
            json!({"answer": ""}),
            vec![too_small("answer", "string to have >=1 characters")],
        ),
        (
            json!({"position": -1}),
            vec![too_small("position", "number to be >=0")],
        ),
        (
            json!({"position": 2.5}),
            vec![detail(
                "position",
                "invalid_type",
                "Invalid input: expected int, received number",
            )],
        ),
        (
            json!({"is_active": "false"}),
            vec![detail(
                "is_active",
                "invalid_type",
                "Invalid input: expected boolean, received string",
            )],
        ),
        (
            json!({"question": 3}),
            vec![detail(
                "question",
                "invalid_type",
                "Invalid input: expected string, received number",
            )],
        ),
        (
            json!([]),
            vec![detail(
                "",
                "invalid_type",
                "Invalid input: expected object, received array",
            )],
        ),
    ];
    for id in ["x", "no-existe"] {
        for (body, details) in &cases {
            let reply =
                w.h.authed_json("PUT", &format!("{FAQ}/{id}"), &w.admin.token, body)
                    .await;
            assert_validation(&reply, details.clone());
        }
    }
    let row = faq_row(&w.h.pool, "x").await.unwrap();
    assert_eq!(
        (row.question.as_str(), row.position, row.touched),
        ("Pregunta x", 3, false)
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn update_and_delete_of_a_missing_faq_are_404_faq_not_found(pool: PgPool) {
    let w = world(pool).await;
    faq(&w.h.pool, "x", 3, true, "2024-01-01T10:00:00.000Z", None).await;
    let put =
        w.h.authed_json(
            "PUT",
            &format!("{FAQ}/nada"),
            &w.admin.token,
            &json!({"answer": "z"}),
        )
        .await;
    assert_app_error(&put, 404, "faq_not_found", NOT_FOUND);
    let empty =
        w.h.authed_json("PUT", &format!("{FAQ}/nada"), &w.admin.token, &json!({}))
            .await;
    assert_app_error(&empty, 404, "faq_not_found", NOT_FOUND);
    let delete =
        w.h.authed("DELETE", &format!("{FAQ}/nada"), &w.admin.token)
            .await;
    assert_app_error(&delete, 404, "faq_not_found", NOT_FOUND);
    assert_eq!(faq_count(&w.h.pool).await, 1);
    assert!(!faq_row(&w.h.pool, "x").await.unwrap().touched);
}

#[sqlx::test(migrations = "./migrations")]
async fn update_works_on_a_deleted_faq_and_keeps_it_deleted(pool: PgPool) {
    let w = world(pool).await;
    faq(
        &w.h.pool,
        "x",
        3,
        false,
        "2024-01-01T10:00:00.000Z",
        Some("2024-03-04T05:06:07.089"),
    )
    .await;
    let reply =
        w.h.authed_json(
            "PUT",
            &format!("{FAQ}/x"),
            &w.admin.token,
            &json!({"answer": "Revivida?"}),
        )
        .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let item = &reply.json()["item"];
    assert_eq!(item["answer"], json!("Revivida?"));
    assert_eq!(item["deleted_at"], json!("2024-03-04T05:06:07.089Z"));
    assert_eq!(item["is_active"], json!(false));
    let public = w.h.send(Rq::get(FAQ)).await.json();
    assert_eq!(public["items"], json!([]));
}

#[sqlx::test(migrations = "./migrations")]
async fn delete_is_logical_sets_deleted_at_in_utc_and_switches_the_faq_off(pool: PgPool) {
    let w = world(pool).await;
    faq(&w.h.pool, "x", 3, true, "2024-01-01T10:00:00.000Z", None).await;
    faq(&w.h.pool, "y", 4, true, "2024-01-01T10:00:00.000Z", None).await;
    let reply =
        w.h.authed("DELETE", &format!("{FAQ}/x"), &w.admin.token)
            .await;
    assert_ok(&reply);
    let row = faq_row(&w.h.pool, "x").await.unwrap();
    assert!(row.deleted);
    assert!(!row.is_active);
    assert_eq!((row.question.as_str(), row.position), ("Pregunta x", 3));
    assert!(deleted_at_is_utc_now(&w.h.pool, "x").await);
    let other = faq_row(&w.h.pool, "y").await.unwrap();
    assert!(other.is_active && !other.deleted);
    assert_eq!(faq_count(&w.h.pool).await, 2);
    let admin =
        w.h.authed("GET", "/api/faq/admin", &w.admin.token)
            .await
            .json();
    assert_eq!(admin["total"], json!(2));
    let listed = admin["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == json!("x"))
        .unwrap();
    assert!(is_iso_ms(&listed["deleted_at"]), "{listed}");
    assert_eq!(listed["is_active"], json!(false));
}

#[sqlx::test(migrations = "./migrations")]
async fn delete_twice_is_not_an_error_and_an_inactive_faq_can_be_deleted(pool: PgPool) {
    let w = world(pool).await;
    faq(&w.h.pool, "x", 3, true, "2024-01-01T10:00:00.000Z", None).await;
    faq(&w.h.pool, "y", 3, false, "2024-01-01T10:00:00.000Z", None).await;
    for id in ["x", "x", "y"] {
        let reply =
            w.h.authed("DELETE", &format!("{FAQ}/{id}"), &w.admin.token)
                .await;
        assert_ok(&reply);
    }
    for id in ["x", "y"] {
        let row = faq_row(&w.h.pool, id).await.unwrap();
        assert!(row.deleted && !row.is_active, "{id}");
    }
    assert_eq!(faq_count(&w.h.pool).await, 2);
}

#[sqlx::test(migrations = "./migrations")]
async fn every_admin_route_rejects_missing_token_and_customers_without_touching_data(pool: PgPool) {
    let w = world(pool).await;
    faq(&w.h.pool, "x", 3, true, "2024-01-01T10:00:00.000Z", None).await;
    let body = json!({"question": "q", "answer": "a"});
    let hack = json!({"answer": "hack"});
    let routes: [(&str, &str, Option<&Value>); 4] = [
        ("GET", "/api/faq/admin", None),
        ("POST", FAQ, Some(&body)),
        ("PUT", "/api/faq/x", Some(&hack)),
        ("DELETE", "/api/faq/x", None),
    ];
    for (method, path, payload) in routes {
        let anonymous = match payload {
            Some(p) => w.h.send(json_rq(method, path, p)).await,
            None => w.h.send(Rq::new(method, path)).await,
        };
        assert_auth_error(&anonymous, 401, "missing_bearer_token");
        let customer = match payload {
            Some(p) => w.h.authed_json(method, path, &w.customer.token, p).await,
            None => w.h.authed(method, path, &w.customer.token).await,
        };
        assert_auth_error(&customer, 403, "forbidden");
    }
    assert_eq!(faq_count(&w.h.pool).await, 1);
    let row = faq_row(&w.h.pool, "x").await.unwrap();
    assert_eq!(row.answer, "Respuesta x");
    assert!(row.is_active && !row.deleted && !row.touched);
}

#[sqlx::test(migrations = "./migrations")]
async fn permission_check_runs_before_validation_and_lookup(pool: PgPool) {
    let w = world(pool).await;
    let create =
        w.h.authed_json("POST", FAQ, &w.customer.token, &json!({}))
            .await;
    assert_auth_error(&create, 403, "forbidden");
    let update =
        w.h.authed_json(
            "PUT",
            "/api/faq/nada",
            &w.customer.token,
            &json!({"question": ""}),
        )
        .await;
    assert_auth_error(&update, 403, "forbidden");
    let delete =
        w.h.authed("DELETE", "/api/faq/nada", &w.customer.token)
            .await;
    assert_auth_error(&delete, 403, "forbidden");
}

#[sqlx::test(migrations = "./migrations")]
async fn routes_answer_with_and_without_trailing_slash(pool: PgPool) {
    let w = world(pool).await;
    faq(&w.h.pool, "x", 3, true, "2024-01-01T10:00:00.000Z", None).await;
    let public = w.h.send(Rq::get("/api/faq/")).await;
    assert_eq!(public.status.as_u16(), 200, "{}", public.text());
    assert_eq!(ids(&public.json()), ["x"]);
    let created =
        w.h.authed_json(
            "POST",
            "/api/faq/",
            &w.admin.token,
            &json!({"question": "q", "answer": "a"}),
        )
        .await;
    assert_eq!(created.status.as_u16(), 201, "{}", created.text());
    let admin = w.h.authed("GET", "/api/faq/admin", &w.admin.token).await;
    assert_eq!(admin.status.as_u16(), 200, "{}", admin.text());
    assert_eq!(admin.json()["total"], json!(2));
}
