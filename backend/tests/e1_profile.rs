mod common;

use common::e1::*;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;

const ME: &str = "/api/profile/me";

async fn fill(pool: &PgPool, id: i32) {
    sqlx::query(
        r#"UPDATE "User" SET profile_image = 'http://storage.test/images/avatars/yo.png',
           phone = '1155550000', shipping_street = 'Calle 1', shipping_postal_code = '2000',
           shipping_city = 'Rosario', shipping_province = 'Santa Fe' WHERE id = $1"#,
    )
    .bind(id)
    .execute(pool)
    .await
    .unwrap();
}

fn profile(id: i32, email: &str, name: &str) -> Value {
    json!({
        "id": id,
        "email": email,
        "name": name,
        "profile_image": "http://storage.test/images/avatars/yo.png",
        "phone": "1155550000",
        "shipping_street": "Calle 1",
        "shipping_postal_code": "2000",
        "shipping_city": "Rosario",
        "shipping_province": "Santa Fe"
    })
}

fn too_small(min: usize) -> (&'static str, String) {
    (
        "too_small",
        format!("Too small: expected string to have >={min} characters"),
    )
}

fn too_big(max: usize) -> (&'static str, String) {
    (
        "too_big",
        format!("Too big: expected string to have <={max} characters"),
    )
}

fn invalid_type(received: &str) -> (&'static str, String) {
    (
        "invalid_type",
        format!("Invalid input: expected string, received {received}"),
    )
}

fn assert_validation(reply: &Reply, expected: &[(&str, &str, String)]) {
    assert_eq!(reply.status.as_u16(), 400, "{}", reply.text());
    let body = reply.json();
    assert_eq!(body["ok"], json!(false));
    assert_eq!(body["error"], json!("validation_error"));
    assert_eq!(body["message"], json!("Datos de entrada inválidos"));
    let details: Vec<Value> = expected
        .iter()
        .map(|(path, code, message)| json!({"path": path, "message": message, "code": code}))
        .collect();
    assert_eq!(body["details"], Value::Array(details), "{}", reply.text());
    assert_request_id_matches(reply);
}

#[sqlx::test(migrations = "./migrations")]
async fn get_me_returns_the_profile_of_the_token_user(pool: PgPool) {
    let h = Harness::new(pool);
    let customer = seed_customer(&h.pool, "cliente@tienda.com").await;
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    fill(&h.pool, customer.id).await;
    let reply = h.authed("GET", ME, &customer.token).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert_eq!(
        reply.json(),
        json!({"ok": true, "user": profile(customer.id, "cliente@tienda.com", "cliente")})
    );
    assert!(reply.json()["user"]["id"].is_number());
    let reply = h.authed("GET", ME, &admin.token).await;
    assert_eq!(reply.json()["user"]["id"], json!(admin.id));
    assert_eq!(reply.json()["user"]["email"], json!("jefe@tienda.com"));
}

#[sqlx::test(migrations = "./migrations")]
async fn get_me_exposes_only_the_profile_fields_with_nulls(pool: PgPool) {
    let h = Harness::new(pool);
    let customer = seed_customer(&h.pool, "cliente@tienda.com").await;
    let reply = h.authed("GET", ME, &customer.token).await;
    assert_eq!(
        reply.json(),
        json!({"ok": true, "user": {
            "id": customer.id,
            "email": "cliente@tienda.com",
            "name": "cliente",
            "profile_image": null,
            "phone": null,
            "shipping_street": null,
            "shipping_postal_code": null,
            "shipping_city": null,
            "shipping_province": null
        }})
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn put_me_updates_every_field_without_normalizing(pool: PgPool) {
    let h = Harness::new(pool);
    let customer = seed_customer(&h.pool, "cliente@tienda.com").await;
    let hash = db_hash(&h.pool, customer.id).await;
    let reply = h
        .authed_json(
            "PUT",
            ME,
            &customer.token,
            &json!({
                "name": "  María López  ",
                "phone": "+54 341 555 0000",
                "shipping_street": "Av. Pellegrini 1234",
                "shipping_postal_code": "S2000",
                "shipping_city": "Rosario",
                "shipping_province": "Santa Fe"
            }),
        )
        .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let expected = json!({
        "id": customer.id,
        "email": "cliente@tienda.com",
        "name": "  María López  ",
        "profile_image": null,
        "phone": "+54 341 555 0000",
        "shipping_street": "Av. Pellegrini 1234",
        "shipping_postal_code": "S2000",
        "shipping_city": "Rosario",
        "shipping_province": "Santa Fe"
    });
    assert_eq!(reply.json(), json!({"ok": true, "user": expected}));
    assert_eq!(
        text_col(&h.pool, customer.id, "name").await.as_deref(),
        Some("  María López  ")
    );
    assert_eq!(
        text_col(&h.pool, customer.id, "role").await.as_deref(),
        Some("CUSTOMER")
    );
    assert_eq!(db_hash(&h.pool, customer.id).await, hash);
    assert!(touched_since_seed(&h.pool, customer.id).await);
    let again = h.authed("GET", ME, &customer.token).await;
    assert_eq!(again.json(), json!({"ok": true, "user": expected}));
}

#[sqlx::test(migrations = "./migrations")]
async fn put_me_with_a_subset_keeps_the_rest(pool: PgPool) {
    let h = Harness::new(pool);
    let customer = seed_customer(&h.pool, "cliente@tienda.com").await;
    fill(&h.pool, customer.id).await;
    let reply = h
        .authed_json("PUT", ME, &customer.token, &json!({"phone": "99999"}))
        .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let mut expected = profile(customer.id, "cliente@tienda.com", "cliente");
    expected["phone"] = json!("99999");
    assert_eq!(reply.json(), json!({"ok": true, "user": expected}));
}

#[sqlx::test(migrations = "./migrations")]
async fn put_me_with_an_empty_object_changes_nothing(pool: PgPool) {
    let h = Harness::new(pool);
    let customer = seed_customer(&h.pool, "cliente@tienda.com").await;
    fill(&h.pool, customer.id).await;
    let reply = h.authed_json("PUT", ME, &customer.token, &json!({})).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert_eq!(
        reply.json(),
        json!({"ok": true, "user": profile(customer.id, "cliente@tienda.com", "cliente")})
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn put_me_ignores_unknown_keys(pool: PgPool) {
    let h = Harness::new(pool);
    let customer = seed_customer(&h.pool, "cliente@tienda.com").await;
    let hash = db_hash(&h.pool, customer.id).await;
    let reply = h
        .authed_json(
            "PUT",
            ME,
            &customer.token,
            &json!({
                "name": "Nuevo Nombre",
                "email": "otro@tienda.com",
                "role": "ADMIN",
                "is_active": false,
                "password": "Hack12345",
                "id": 999,
                "profile_image": "http://evil.test/x.png",
                "created_at": "2000-01-01T00:00:00.000Z",
                "zzz": {"a": 1}
            }),
        )
        .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let user = reply.json()["user"].clone();
    assert_eq!(user["name"], json!("Nuevo Nombre"));
    assert_eq!(user["email"], json!("cliente@tienda.com"));
    assert_eq!(user["id"], json!(customer.id));
    assert_eq!(user["profile_image"], Value::Null);
    assert_eq!(
        text_col(&h.pool, customer.id, "role").await.as_deref(),
        Some("CUSTOMER")
    );
    assert_eq!(
        text_col(&h.pool, customer.id, "is_active").await.as_deref(),
        Some("true")
    );
    assert_eq!(
        text_col(&h.pool, customer.id, "email").await.as_deref(),
        Some("cliente@tienda.com")
    );
    assert_eq!(db_hash(&h.pool, customer.id).await, hash);
    assert_eq!(text_col(&h.pool, customer.id, "profile_image").await, None);
    assert!(id_of(&h.pool, "otro@tienda.com").await.is_none());
}

#[sqlx::test(migrations = "./migrations")]
async fn put_me_length_borders(pool: PgPool) {
    let h = Harness::new(pool);
    let customer = seed_customer(&h.pool, "cliente@tienda.com").await;
    type Border = (&'static str, String, Option<(&'static str, String)>);
    let cases: Vec<Border> = vec![
        ("name", "".into(), Some(too_small(1))),
        ("name", "a".into(), None),
        ("name", "x".repeat(300), None),
        ("phone", "1234".into(), Some(too_small(5))),
        ("phone", "12345".into(), None),
        ("phone", "1".repeat(20), None),
        ("phone", "1".repeat(21), Some(too_big(20))),
        ("phone", "ñññ".into(), Some(too_small(5))),
        ("phone", "ññññ".into(), Some(too_small(5))),
        ("phone", "ñññññ".into(), None),
        ("phone", "ñ".repeat(20), None),
        ("phone", "ñ".repeat(21), Some(too_big(20))),
        ("phone", "     ".into(), None),
        ("shipping_street", "".into(), Some(too_small(1))),
        ("shipping_street", "x".into(), None),
        ("shipping_street", "x".repeat(300), None),
        ("shipping_postal_code", "12".into(), Some(too_small(3))),
        ("shipping_postal_code", "123".into(), None),
        ("shipping_postal_code", "1".repeat(12), None),
        ("shipping_postal_code", "1".repeat(13), Some(too_big(12))),
        ("shipping_city", "".into(), Some(too_small(1))),
        ("shipping_city", "x".into(), None),
        ("shipping_province", "".into(), Some(too_small(1))),
        ("shipping_province", "x".into(), None),
    ];
    for (field, value, expected) in cases {
        let reply = h
            .authed_json("PUT", ME, &customer.token, &json!({ field: value }))
            .await;
        match expected {
            None => {
                assert_eq!(
                    reply.status.as_u16(),
                    200,
                    "{field}={value:?}: {}",
                    reply.text()
                );
                assert_eq!(reply.json()["user"][field], json!(value), "{field}");
            }
            Some((code, message)) => {
                assert_validation(&reply, &[(field, code, message)]);
            }
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn put_me_rejects_null_and_wrong_types(pool: PgPool) {
    let h = Harness::new(pool);
    let customer = seed_customer(&h.pool, "cliente@tienda.com").await;
    let fields = [
        "name",
        "phone",
        "shipping_street",
        "shipping_postal_code",
        "shipping_city",
        "shipping_province",
    ];
    let values = [
        (json!(null), "null"),
        (json!(12345678), "number"),
        (json!(true), "boolean"),
        (json!(["a"]), "array"),
        (json!({"a": 1}), "object"),
    ];
    for field in fields {
        for (value, received) in &values {
            let reply = h
                .authed_json("PUT", ME, &customer.token, &json!({ field: value }))
                .await;
            let (code, message) = invalid_type(received);
            assert_validation(&reply, &[(field, code, message)]);
        }
    }
    assert_eq!(text_col(&h.pool, customer.id, "phone").await, None);
}

#[sqlx::test(migrations = "./migrations")]
async fn put_me_reports_every_invalid_field_in_schema_order_and_saves_nothing(pool: PgPool) {
    let h = Harness::new(pool);
    let customer = seed_customer(&h.pool, "cliente@tienda.com").await;
    let reply = h
        .authed_json(
            "PUT",
            ME,
            &customer.token,
            &json!({
                "shipping_province": "",
                "phone": "1",
                "name": "",
                "shipping_city": "Rosario",
                "shipping_postal_code": "1".repeat(13)
            }),
        )
        .await;
    let (c1, m1) = too_small(1);
    let (c2, m2) = too_small(5);
    let (c3, m3) = too_big(12);
    let (c4, m4) = too_small(1);
    assert_validation(
        &reply,
        &[
            ("name", c1, m1),
            ("phone", c2, m2),
            ("shipping_postal_code", c3, m3),
            ("shipping_province", c4, m4),
        ],
    );
    assert_eq!(text_col(&h.pool, customer.id, "shipping_city").await, None);
    assert_eq!(
        text_col(&h.pool, customer.id, "name").await.as_deref(),
        Some("cliente")
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn profile_routes_need_a_token(pool: PgPool) {
    let h = Harness::new(pool);
    let reply = h.send(Rq::get(ME)).await;
    assert_auth_error(&reply, 401, "missing_bearer_token");
    let reply = h.send(json_rq("PUT", ME, &json!({"name": ""}))).await;
    assert_auth_error(&reply, 401, "missing_bearer_token");
}
