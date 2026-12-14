mod common;

use common::e1::*;
use common::e2::{DB_VALIDATION_MESSAGE, looks_like_cuid};
use common::e3::*;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;

const BIZ: &str = "/api/business";
const NOT_CONFIGURED: &str = "Negocio no configurado";
const NOT_FOUND: &str = "Negocio no encontrado";

fn assert_all_missing(reply: &Reply) {
    assert_missing_fields(reply, &BIZ_REQUIRED);
}

fn created_body() -> Value {
    json!({
        "name": "Mi Tienda",
        "email": "mi@tienda.test",
        "phone": "1144443333",
        "address": "Calle 1",
        "city": "Rosario",
        "state": "Santa Fe",
        "type": "Moda",
        "description": "Ropa y accesorios",
        "business_image": "logo.png",
        "favicon": "https://cdn.test/f.ico",
        "hero_image": "hero/portada.jpg",
        "cc_vencimiento_dias": 15,
        "bankData": [
            {"bank_name": "Banco B", "account_number": "222", "account_holder": "Mi Tienda SRL", "alias": "mi.tienda", "cbu": "0000003100000000000001"},
            {"bank_name": "Banco A", "account_number": "111", "account_holder": "Mi Tienda SRL"},
        ],
    })
}

fn created_expected() -> Value {
    json!({
        "name": "Mi Tienda",
        "email": "mi@tienda.test",
        "phone": "1144443333",
        "address": "Calle 1",
        "city": "Rosario",
        "state": "Santa Fe",
        "type": "Moda",
        "description": "Ropa y accesorios",
        "business_image": "logo.png",
        "favicon": "https://cdn.test/f.ico",
        "hero_image": "hero/portada.jpg",
        "active_palette": "kuromi",
        "banner_config": null,
        "cc_vencimiento_dias": 15,
        "bankData": [
            {"bank_name": "Banco A", "account_number": "111", "account_holder": "Mi Tienda SRL", "alias": null, "cbu": null},
            {"bank_name": "Banco B", "account_number": "222", "account_holder": "Mi Tienda SRL", "alias": "mi.tienda", "cbu": "0000003100000000000001"},
        ],
    })
}

#[sqlx::test(migrations = "./migrations")]
async fn create_without_every_required_field_lists_all_five(pool: PgPool) {
    let w = world(pool).await;
    let mut bodies: Vec<Value> = vec![json!({}), json!({"address": "x"})];
    for field in BIZ_REQUIRED {
        bodies.push(without(biz_body(), field));
        bodies.push(with(biz_body(), field, json!("")));
        bodies.push(with(biz_body(), field, Value::Null));
        bodies.push(with(biz_body(), field, json!(false)));
        bodies.push(with(biz_body(), field, json!(0)));
    }
    for body in bodies {
        let reply = w.send_json("POST", BIZ, &body).await;
        assert_all_missing(&reply);
    }
    assert_eq!(business_count(&w.h.pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn create_accepts_any_truthy_value_for_the_required_fields(pool: PgPool) {
    let w = world(pool).await;
    let body = with(biz_body(), "name", json!(" "));
    let reply = w.send_json("POST", BIZ, &body).await;
    assert_eq!(reply.status.as_u16(), 201, "{}", reply.text());
    assert_eq!(reply.json()["name"], json!(" "));
    let body = with(biz_body(), "email", json!("sin-formato"));
    let reply = w.send_json("POST", BIZ, &body).await;
    assert_eq!(reply.status.as_u16(), 201, "{}", reply.text());
    assert_eq!(reply.json()["email"], json!("sin-formato"));
}

#[sqlx::test(migrations = "./migrations")]
async fn create_with_the_minimum_fills_the_defaults(pool: PgPool) {
    let w = world(pool).await;
    let reply = w.send_json("POST", BIZ, &biz_body()).await;
    assert_eq!(reply.status.as_u16(), 201, "{}", reply.text());
    let body = reply.json();
    assert!(looks_like_cuid(&body["id"]), "{body}");
    assert_eq!(keys_of(&body), sorted(&BIZ_KEYS));
    assert_eq!(
        strip_ids(body.clone()),
        json!({
            "name": "Mi Tienda",
            "email": "mi@tienda.test",
            "phone": "1144443333",
            "address": "",
            "city": "Rosario",
            "state": "Santa Fe",
            "description": "",
            "business_image": "",
            "favicon": "",
            "type": null,
            "hero_image": "",
            "active_palette": "kuromi",
            "banner_config": null,
            "cc_vencimiento_dias": 30,
            "bankData": [],
        })
    );
    let stored = snapshot(&w.h.pool, body["id"].as_str().unwrap())
        .await
        .unwrap();
    assert_eq!(stored["type"], Value::Null);
    assert_eq!(stored["banner_config"], Value::Null);
    assert_eq!(stored["address"], json!(""));
    assert_eq!(stored["whatsapp_connected"], json!(false));
    assert_eq!(stored["whatsapp_enabled"], json!(false));
    for column in [
        "whatsapp_access_token",
        "whatsapp_api_key",
        "whatsapp_phone_number",
        "whatsapp_session_id",
        "whatsapp_webhook_secret",
        "whatsapp_allowed_remitents",
    ] {
        assert_eq!(stored[column], Value::Null, "{column}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn create_stores_and_echoes_every_field_as_sent(pool: PgPool) {
    let w = world(pool).await;
    let reply = w.send_json("POST", BIZ, &created_body()).await;
    assert_eq!(reply.status.as_u16(), 201, "{}", reply.text());
    let body = reply.json();
    let id = body["id"].as_str().unwrap().to_string();
    assert!(looks_like_cuid(&body["id"]));
    assert_eq!(strip_ids(body.clone()), created_expected());
    assert_no_whatsapp(&reply);
    for bank in body["bankData"].as_array().unwrap() {
        assert!(looks_like_cuid(&bank["id"]), "{bank}");
        assert_eq!(bank["businessId"], json!(id));
    }
    let rows = bank_rows(&w.h.pool, &id).await;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["bank_name"], json!("Banco A"));
    assert_eq!(rows[0]["alias"], Value::Null);
    assert_eq!(rows[0]["cbu"], Value::Null);
    assert_eq!(rows[1]["alias"], json!("mi.tienda"));
    assert_eq!(rows[1]["cbu"], json!("0000003100000000000001"));
    let stored = snapshot(&w.h.pool, &id).await.unwrap();
    assert_eq!(stored["business_image"], json!("logo.png"));
    assert_eq!(stored["hero_image"], json!("hero/portada.jpg"));
}

#[sqlx::test(migrations = "./migrations")]
async fn create_ignores_whatsapp_palette_and_id_from_the_body(pool: PgPool) {
    let w = world(pool).await;
    let mut body = biz_body();
    for (key, value) in [
        ("whatsapp_api_key", json!("wa-key-secreta")),
        ("whatsapp_access_token", json!("wa-token-secreto")),
        ("whatsapp_webhook_secret", json!("wa-webhook-secreto")),
        ("whatsapp_enabled", json!(true)),
        ("whatsapp_connected", json!(true)),
        ("whatsapp_session_id", json!(9)),
        ("active_palette", json!("sunset")),
        ("id", json!("mio")),
    ] {
        body = with(body, key, value);
    }
    let reply = w.send_json("POST", BIZ, &body).await;
    assert_eq!(reply.status.as_u16(), 201, "{}", reply.text());
    assert_no_whatsapp(&reply);
    let json_body = reply.json();
    assert_eq!(keys_of(&json_body), sorted(&BIZ_KEYS));
    assert_eq!(json_body["active_palette"], json!("kuromi"));
    assert_ne!(json_body["id"], json!("mio"));
    let stored = snapshot(&w.h.pool, json_body["id"].as_str().unwrap())
        .await
        .unwrap();
    assert_eq!(stored["whatsapp_enabled"], json!(false));
    assert_eq!(stored["whatsapp_connected"], json!(false));
    assert_eq!(stored["whatsapp_api_key"], Value::Null);
    assert_eq!(stored["whatsapp_access_token"], Value::Null);
    assert_eq!(stored["whatsapp_webhook_secret"], Value::Null);
    assert_eq!(stored["whatsapp_session_id"], Value::Null);
}

#[sqlx::test(migrations = "./migrations")]
async fn create_cc_vencimiento_dias_defaults_and_floors(pool: PgPool) {
    let w = world(pool).await;
    let cases: Vec<(Option<Value>, i64)> = vec![
        (None, 30),
        (Some(Value::Null), 30),
        (Some(json!(0)), 30),
        (Some(json!(-5)), 30),
        (Some(json!(-0.5)), 30),
        (Some(json!(1)), 1),
        (Some(json!(30)), 30),
        (Some(json!(45)), 45),
        (Some(json!(10.9)), 10),
        (Some(json!(365.99)), 365),
    ];
    for (sent, expected) in cases {
        let body = match &sent {
            Some(value) => with(biz_body(), "cc_vencimiento_dias", value.clone()),
            None => biz_body(),
        };
        let reply = w.send_json("POST", BIZ, &body).await;
        assert_eq!(reply.status.as_u16(), 201, "{sent:?}: {}", reply.text());
        assert_eq!(
            reply.json()["cc_vencimiento_dias"],
            json!(expected),
            "{sent:?}"
        );
        let stored = snapshot(&w.h.pool, reply.json()["id"].as_str().unwrap())
            .await
            .unwrap();
        assert_eq!(stored["cc_vencimiento_dias"], json!(expected), "{sent:?}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn create_without_a_usable_bank_list_creates_no_banks(pool: PgPool) {
    let w = world(pool).await;
    let cases = vec![
        json!([]),
        json!("Banco"),
        json!({"bank_name": "x"}),
        Value::Null,
        json!(5),
    ];
    for bank_data in cases {
        let body = with(biz_body(), "bankData", bank_data.clone());
        let reply = w.send_json("POST", BIZ, &body).await;
        assert_eq!(reply.status.as_u16(), 201, "{bank_data}: {}", reply.text());
        assert_eq!(reply.json()["bankData"], json!([]), "{bank_data}");
    }
    assert_eq!(bank_count(&w.h.pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn create_with_an_incomplete_bank_is_a_database_validation_error_and_saves_nothing(
    pool: PgPool,
) {
    let w = world(pool).await;
    let valid = json!({"bank_name": "Banco A", "account_number": "1", "account_holder": "x"});
    for broken in [
        json!({"account_number": "1", "account_holder": "x"}),
        json!({"bank_name": "Banco A", "account_holder": "x"}),
        json!({"bank_name": "Banco A", "account_number": "1"}),
    ] {
        let body = with(biz_body(), "bankData", json!([valid.clone(), broken]));
        let reply = w.send_json("POST", BIZ, &body).await;
        assert_app_error(
            &reply,
            400,
            "database_validation_error",
            DB_VALIDATION_MESSAGE,
        );
    }
    assert_eq!(business_count(&w.h.pool).await, 0);
    assert_eq!(bank_count(&w.h.pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn create_does_not_enforce_a_single_business_and_reads_use_the_lowest_id(pool: PgPool) {
    let w = world(pool).await;
    let first = w
        .send_json("POST", BIZ, &with(biz_body(), "name", json!("Primera")))
        .await;
    let second = w
        .send_json("POST", BIZ, &with(biz_body(), "name", json!("Segunda")))
        .await;
    assert_eq!(first.status.as_u16(), 201);
    assert_eq!(second.status.as_u16(), 201);
    assert_ne!(first.json()["id"], second.json()["id"]);
    assert_eq!(business_count(&w.h.pool).await, 2);
    let mut ids = [
        first.json()["id"].as_str().unwrap().to_string(),
        second.json()["id"].as_str().unwrap().to_string(),
    ];
    ids.sort();
    let lowest = ids[0].clone();
    let read = w.get(BIZ).await;
    assert_eq!(read.json()["id"], json!(lowest));
    let public = w.anonymous("/api/business/public").await;
    assert_eq!(public.json()["id"], json!(lowest));
}

#[sqlx::test(migrations = "./migrations")]
async fn update_without_every_required_field_lists_all_five_and_changes_nothing(pool: PgPool) {
    let w = world(pool).await;
    insert_business(&w.h.pool, "b1").await;
    let before = snapshot(&w.h.pool, "b1").await;
    let mut bodies: Vec<Value> = vec![json!({})];
    for field in BIZ_REQUIRED {
        bodies.push(without(biz_body(), field));
        bodies.push(with(biz_body(), field, json!("")));
        bodies.push(with(biz_body(), field, Value::Null));
    }
    for body in bodies {
        let reply = w.send_json("PUT", "/api/business/b1", &body).await;
        assert_all_missing(&reply);
    }
    let reply = w.send_json("PUT", "/api/business/nope", &json!({})).await;
    assert_all_missing(&reply);
    assert_eq!(snapshot(&w.h.pool, "b1").await, before);
}

#[sqlx::test(migrations = "./migrations")]
async fn update_of_an_unknown_business_is_not_found(pool: PgPool) {
    let w = world(pool).await;
    insert_business(&w.h.pool, "b1").await;
    let before = snapshot(&w.h.pool, "b1").await;
    let reply = w.send_json("PUT", "/api/business/otro", &biz_body()).await;
    assert_app_error(&reply, 404, "business_not_found", NOT_FOUND);
    assert_eq!(snapshot(&w.h.pool, "b1").await, before);
}

#[sqlx::test(migrations = "./migrations")]
async fn update_rewrites_the_fields_and_leaves_palette_banner_and_whatsapp_alone(pool: PgPool) {
    let w = world(pool).await;
    insert_business(&w.h.pool, "b1").await;
    set_banner(
        &w.h.pool,
        "b1",
        Some(json!({"variant": "none", "extra": "queda"})),
    )
    .await;
    let before = snapshot(&w.h.pool, "b1").await.unwrap();
    let body = json!({
        "name": "Nuevo nombre",
        "email": "nuevo@tienda.test",
        "phone": "1100000000",
        "address": "Otra calle 5",
        "city": "Córdoba",
        "state": "Córdoba",
        "type": "Calzado",
        "description": "Otra descripción",
        "business_image": "images/logo.png",
        "favicon": "http://cdn.test/f.ico",
        "hero_image": "hero.png",
        "cc_vencimiento_dias": 12.7,
        "active_palette": "sunset",
        "whatsapp_enabled": false,
        "whatsapp_api_key": "otra",
    });
    let reply = w.send_json("PUT", "/api/business/b1", &body).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert_no_whatsapp(&reply);
    let json_body = reply.json();
    assert_eq!(keys_of(&json_body), sorted(&BIZ_KEYS));
    assert_eq!(
        json_body,
        json!({
            "id": "b1",
            "name": "Nuevo nombre",
            "email": "nuevo@tienda.test",
            "phone": "1100000000",
            "address": "Otra calle 5",
            "city": "Córdoba",
            "state": "Córdoba",
            "type": "Calzado",
            "description": "Otra descripción",
            "business_image": "images/logo.png",
            "favicon": "http://cdn.test/f.ico",
            "hero_image": "hero.png",
            "active_palette": "mono",
            "banner_config": {"variant": "none", "extra": "queda"},
            "cc_vencimiento_dias": 12,
            "bankData": [],
        })
    );
    let after = snapshot(&w.h.pool, "b1").await.unwrap();
    for column in [
        "whatsapp_access_token",
        "whatsapp_api_key",
        "whatsapp_connected",
        "whatsapp_enabled",
        "whatsapp_phone_number",
        "whatsapp_session_id",
        "whatsapp_webhook_secret",
        "whatsapp_allowed_remitents",
        "active_palette",
        "banner_config",
    ] {
        assert_eq!(after[column], before[column], "{column}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn update_with_the_minimum_clears_optional_strings_but_keeps_the_type(pool: PgPool) {
    let w = world(pool).await;
    insert_business(&w.h.pool, "b1").await;
    set_text(&w.h.pool, "b1", "business_image", Some("a.png")).await;
    set_text(&w.h.pool, "b1", "favicon", Some("b.ico")).await;
    set_text(&w.h.pool, "b1", "hero_image", Some("c.png")).await;
    let reply = w.send_json("PUT", "/api/business/b1", &biz_body()).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert_eq!(
        reply.json(),
        json!({
            "id": "b1",
            "name": "Mi Tienda",
            "email": "mi@tienda.test",
            "phone": "1144443333",
            "address": "",
            "city": "Rosario",
            "state": "Santa Fe",
            "type": "Indumentaria",
            "description": "",
            "business_image": "",
            "favicon": "",
            "hero_image": "",
            "active_palette": "mono",
            "banner_config": null,
            "cc_vencimiento_dias": 30,
            "bankData": [],
        })
    );
    let stored = snapshot(&w.h.pool, "b1").await.unwrap();
    for column in ["description", "business_image", "favicon", "hero_image"] {
        assert_eq!(stored[column], json!(""), "{column}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn update_type_only_changes_with_a_non_empty_value(pool: PgPool) {
    let w = world(pool).await;
    insert_business(&w.h.pool, "b1").await;
    for (sent, expected) in [
        (Some(json!("")), "Indumentaria"),
        (Some(Value::Null), "Indumentaria"),
        (None, "Indumentaria"),
        (Some(json!("Cafetería")), "Cafetería"),
        (Some(json!("")), "Cafetería"),
    ] {
        let body = match &sent {
            Some(value) => with(biz_body(), "type", value.clone()),
            None => biz_body(),
        };
        let reply = w.send_json("PUT", "/api/business/b1", &body).await;
        assert_eq!(reply.status.as_u16(), 200, "{sent:?}: {}", reply.text());
        assert_eq!(reply.json()["type"], json!(expected), "{sent:?}");
        let stored = snapshot(&w.h.pool, "b1").await.unwrap();
        assert_eq!(stored["type"], json!(expected), "{sent:?}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn update_resets_cc_vencimiento_dias_to_30_when_it_is_missing_or_invalid(pool: PgPool) {
    let w = world(pool).await;
    insert_business(&w.h.pool, "b1").await;
    let cases: Vec<(Option<Value>, i64)> = vec![
        (None, 30),
        (Some(json!(60)), 60),
        (Some(Value::Null), 30),
        (Some(json!(60)), 60),
        (Some(json!(0)), 30),
        (Some(json!(60)), 60),
        (Some(json!(-3)), 30),
        (Some(json!(7.99)), 7),
    ];
    for (sent, expected) in cases {
        let body = match &sent {
            Some(value) => with(biz_body(), "cc_vencimiento_dias", value.clone()),
            None => biz_body(),
        };
        let reply = w.send_json("PUT", "/api/business/b1", &body).await;
        assert_eq!(reply.status.as_u16(), 200, "{sent:?}: {}", reply.text());
        assert_eq!(
            reply.json()["cc_vencimiento_dias"],
            json!(expected),
            "{sent:?}"
        );
        let stored = snapshot(&w.h.pool, "b1").await.unwrap();
        assert_eq!(stored["cc_vencimiento_dias"], json!(expected), "{sent:?}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn update_banner_config_absent_keeps_null_removes_and_object_is_sanitized(pool: PgPool) {
    let w = world(pool).await;
    insert_business(&w.h.pool, "b1").await;
    let original = json!({"variant": "overlay", "title_main": "Hola"});
    set_banner(&w.h.pool, "b1", Some(original.clone())).await;
    let kept = w.send_json("PUT", "/api/business/b1", &biz_body()).await;
    assert_eq!(kept.json()["banner_config"], original);
    assert_eq!(
        snapshot(&w.h.pool, "b1").await.unwrap()["banner_config"],
        original
    );
    let cleared = w
        .send_json(
            "PUT",
            "/api/business/b1",
            &with(biz_body(), "banner_config", Value::Null),
        )
        .await;
    assert_eq!(cleared.status.as_u16(), 200, "{}", cleared.text());
    assert_eq!(cleared.json()["banner_config"], Value::Null);
    let is_sql_null: bool =
        sqlx::query_scalar(r#"SELECT banner_config IS NULL FROM "BusinessData" WHERE id = 'b1'"#)
            .fetch_one(&w.h.pool)
            .await
            .unwrap();
    assert!(is_sql_null);
    let object = w
        .send_json(
            "PUT",
            "/api/business/b1",
            &with(
                biz_body(),
                "banner_config",
                json!({"variant": "centered", "title_main": "Nuevo", "otro": 1}),
            ),
        )
        .await;
    let expected = banner_with(json!({"variant": "centered", "title_main": "Nuevo"}));
    assert_eq!(object.json()["banner_config"], expected);
    assert_eq!(
        snapshot(&w.h.pool, "b1").await.unwrap()["banner_config"],
        expected
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn update_bank_data_replaces_every_bank_or_removes_them_all(pool: PgPool) {
    let w = world(pool).await;
    insert_business(&w.h.pool, "b1").await;
    insert_business(&w.h.pool, "b2").await;
    insert_bank(&w.h.pool, "k1", "b1", "Viejo 1", Some("v1"), None).await;
    insert_bank(&w.h.pool, "k2", "b1", "Viejo 2", None, Some("123")).await;
    insert_bank(&w.h.pool, "k3", "b2", "Ajeno", None, None).await;
    let new_banks = json!([
        {"bank_name": "Nuevo B", "account_number": "9", "account_holder": "Yo", "alias": "nuevo.b"},
        {"bank_name": "Nuevo A", "account_number": "8", "account_holder": "Yo", "cbu": "55"},
    ]);
    let reply = w
        .send_json(
            "PUT",
            "/api/business/b1",
            &with(biz_body(), "bankData", new_banks),
        )
        .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let banks = normalized(reply.json())["bankData"].clone();
    let banks = banks.as_array().unwrap().clone();
    assert_eq!(banks.len(), 2);
    assert_eq!(banks[0]["bank_name"], json!("Nuevo A"));
    assert_eq!(banks[0]["cbu"], json!("55"));
    assert_eq!(banks[0]["alias"], Value::Null);
    assert_eq!(banks[1]["bank_name"], json!("Nuevo B"));
    assert_eq!(banks[1]["alias"], json!("nuevo.b"));
    assert_eq!(banks[1]["businessId"], json!("b1"));
    let ids: Vec<&str> = banks.iter().map(|b| b["id"].as_str().unwrap()).collect();
    assert!(!ids.contains(&"k1") && !ids.contains(&"k2"));
    let rows = bank_rows(&w.h.pool, "b1").await;
    let names: Vec<&str> = rows
        .iter()
        .map(|r| r["bank_name"].as_str().unwrap())
        .collect();
    assert_eq!(names, vec!["Nuevo A", "Nuevo B"]);
    assert_eq!(bank_rows(&w.h.pool, "b2").await.len(), 1);
    for removing in [json!([]), Value::Null, json!("x")] {
        let again = w
            .send_json(
                "PUT",
                "/api/business/b1",
                &with(biz_body(), "bankData", removing.clone()),
            )
            .await;
        assert_eq!(again.status.as_u16(), 200, "{removing}: {}", again.text());
        assert_eq!(again.json()["bankData"], json!([]), "{removing}");
        assert!(bank_rows(&w.h.pool, "b1").await.is_empty(), "{removing}");
        let restore = w
            .send_json(
                "PUT",
                "/api/business/b1",
                &with(
                    biz_body(),
                    "bankData",
                    json!([{"bank_name": "Otra", "account_number": "1", "account_holder": "Yo"}]),
                ),
            )
            .await;
        assert_eq!(restore.json()["bankData"].as_array().unwrap().len(), 1);
    }
    let without_key = w.send_json("PUT", "/api/business/b1", &biz_body()).await;
    assert_eq!(without_key.json()["bankData"], json!([]));
    assert!(bank_rows(&w.h.pool, "b1").await.is_empty());
    assert_eq!(bank_rows(&w.h.pool, "b2").await.len(), 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn update_with_an_incomplete_bank_changes_nothing(pool: PgPool) {
    let w = world(pool).await;
    insert_business(&w.h.pool, "b1").await;
    insert_bank(&w.h.pool, "k1", "b1", "Viejo", None, None).await;
    let before = snapshot(&w.h.pool, "b1").await;
    let body = json!({"name": "Cambiado", "email": "c@c.test", "phone": "1", "city": "c", "state": "s",
        "bankData": [{"account_number": "1", "account_holder": "x"}]});
    let reply = w.send_json("PUT", "/api/business/b1", &body).await;
    assert_app_error(
        &reply,
        400,
        "database_validation_error",
        DB_VALIDATION_MESSAGE,
    );
    assert_eq!(snapshot(&w.h.pool, "b1").await, before);
    assert_eq!(bank_rows(&w.h.pool, "b1").await.len(), 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn admin_get_returns_the_first_business_with_resolved_urls_and_no_whatsapp(pool: PgPool) {
    let w = world(pool).await;
    insert_business(&w.h.pool, "b2").await;
    insert_business(&w.h.pool, "b1").await;
    set_text(&w.h.pool, "b2", "name", Some("Segundo")).await;
    set_text(&w.h.pool, "b1", "business_image", Some("images/logo.png")).await;
    set_text(&w.h.pool, "b1", "favicon", Some("https://cdn.test/f.ico")).await;
    set_text(&w.h.pool, "b1", "hero_image", Some("")).await;
    insert_bank(&w.h.pool, "k2", "b1", "Banco B", None, None).await;
    insert_bank(&w.h.pool, "k1", "b1", "Banco A", Some("a.a"), Some("0001")).await;
    insert_bank(&w.h.pool, "k3", "b2", "Otro", None, None).await;
    let reply = w.get(BIZ).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert_no_whatsapp(&reply);
    let mut expected = seeded_business("b1");
    expected = with(
        expected,
        "business_image",
        json!("http://storage.test/images/business/images/logo.png"),
    );
    expected = with(expected, "favicon", json!("https://cdn.test/f.ico"));
    expected = with(
        expected,
        "bankData",
        json!([
            bank_json("k1", "b1", "Banco A", Some("a.a"), Some("0001")),
            bank_json("k2", "b1", "Banco B", None, None),
        ]),
    );
    assert_eq!(normalized(reply.json()), expected);
    assert!(reply.json().get("hero_image").is_none());
}

#[sqlx::test(migrations = "./migrations")]
async fn image_urls_are_resolved_only_when_they_are_relative(pool: PgPool) {
    let w = world(pool).await;
    insert_business(&w.h.pool, "b1").await;
    let cases: Vec<(Option<&str>, Option<&str>)> = vec![
        (None, None),
        (Some(""), None),
        (Some("http://x.test/a.png"), Some("http://x.test/a.png")),
        (Some("https://x.test/a.png"), Some("https://x.test/a.png")),
        (
            Some("a.png"),
            Some("http://storage.test/images/business/a.png"),
        ),
        (
            Some("images/a.png"),
            Some("http://storage.test/images/business/images/a.png"),
        ),
    ];
    for column in ["business_image", "favicon", "hero_image"] {
        for (stored, expected) in &cases {
            set_text(&w.h.pool, "b1", column, *stored).await;
            let reply = w.get(BIZ).await;
            let body = reply.json();
            match expected {
                Some(url) => assert_eq!(body[column], json!(url), "{column} {stored:?}"),
                None => assert!(body.get(column).is_none(), "{column} {stored:?}: {body}"),
            }
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn banner_custom_images_are_resolved_on_read_only(pool: PgPool) {
    let w = world(pool).await;
    insert_business(&w.h.pool, "b1").await;
    let stored = json!({
        "variant": "split-single",
        "image_source": "custom",
        "title_main": "Hola",
        "product_ids": ["p1", "p2"],
        "custom_images": ["http://x.test/a.png", "https://x.test/b.png", "images/c.png", "", "banner/d.png"],
    });
    set_banner(&w.h.pool, "b1", Some(stored.clone())).await;
    let reply = w.get(BIZ).await;
    assert_eq!(
        reply.json()["banner_config"],
        json!({
            "variant": "split-single",
            "image_source": "custom",
            "title_main": "Hola",
            "product_ids": ["p1", "p2"],
            "custom_images": [
                "http://x.test/a.png",
                "https://x.test/b.png",
                "http://storage.test/images/business/images/c.png",
                "",
                "http://storage.test/images/business/banner/d.png",
            ],
        })
    );
    assert_eq!(
        snapshot(&w.h.pool, "b1").await.unwrap()["banner_config"],
        stored
    );
    set_banner(&w.h.pool, "b1", None).await;
    let none = w.get(BIZ).await;
    assert_eq!(none.json()["banner_config"], Value::Null);
}

#[sqlx::test(migrations = "./migrations")]
async fn reads_without_a_business_are_not_configured(pool: PgPool) {
    let w = world(pool).await;
    for path in [
        BIZ,
        "/api/business/public",
        "/api/business/public/bank-info",
    ] {
        let reply = if path == BIZ {
            w.get(path).await
        } else {
            w.anonymous(path).await
        };
        assert_app_error(&reply, 404, "business_not_configured", NOT_CONFIGURED);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn public_reads_match_the_admin_read_and_never_expose_whatsapp(pool: PgPool) {
    let w = world(pool).await;
    insert_business(&w.h.pool, "b1").await;
    set_text(&w.h.pool, "b1", "business_image", Some("logo.png")).await;
    set_banner(
        &w.h.pool,
        "b1",
        Some(json!({"variant": "none", "custom_images": ["x.png"]})),
    )
    .await;
    insert_bank(&w.h.pool, "k1", "b1", "Banco A", Some("a.a"), Some("0001")).await;
    let admin = w.get(BIZ).await;
    assert_eq!(admin.status.as_u16(), 200, "{}", admin.text());
    assert_no_whatsapp(&admin);
    for path in ["/api/business/public", "/api/business/public/bank-info"] {
        let reply = w.anonymous(path).await;
        assert_eq!(reply.status.as_u16(), 200, "{path}: {}", reply.text());
        assert_no_whatsapp(&reply);
        assert_eq!(keys_of(&reply.json()), keys_of(&admin.json()), "{path}");
        assert_eq!(reply.json(), admin.json(), "{path}");
    }
    assert_eq!(
        admin.json()["bankData"],
        json!([bank_json("k1", "b1", "Banco A", Some("a.a"), Some("0001"))])
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn no_business_response_ever_carries_whatsapp_data(pool: PgPool) {
    let w = world(pool).await;
    insert_business(&w.h.pool, "b1").await;
    let create = w.send_json("POST", BIZ, &biz_body()).await;
    let update = w.send_json("PUT", "/api/business/b1", &biz_body()).await;
    let admin = w.get(BIZ).await;
    let public = w.anonymous("/api/business/public").await;
    let bank_info = w.anonymous("/api/business/public/bank-info").await;
    for reply in [&create, &update, &admin, &public, &bank_info] {
        assert!(reply.status.is_success(), "{}", reply.text());
        assert_no_whatsapp(reply);
        let body = reply.json();
        assert!(
            body.as_object()
                .unwrap()
                .keys()
                .all(|k| !k.starts_with("whatsapp")),
            "{body}"
        );
    }
    let stored = snapshot(&w.h.pool, "b1").await.unwrap();
    assert_eq!(stored["whatsapp_api_key"], json!("wa-key-secreta"));
    assert_eq!(stored["whatsapp_session_id"], json!(7));
    assert_eq!(stored["whatsapp_connected"], json!(true));
}

#[sqlx::test(migrations = "./migrations")]
async fn theme_is_the_active_palette_or_kuromi(pool: PgPool) {
    let w = world(pool).await;
    let none = w.anonymous("/api/business/theme").await;
    assert_eq!(none.status.as_u16(), 200);
    assert_eq!(none.json(), json!({"palette": "kuromi"}));
    insert_business(&w.h.pool, "b2").await;
    insert_business(&w.h.pool, "b1").await;
    set_palette(&w.h.pool, "b2", "sunset").await;
    for palette in PALETTES {
        set_palette(&w.h.pool, "b1", palette).await;
        let reply = w.anonymous("/api/business/theme").await;
        assert_eq!(reply.status.as_u16(), 200, "{palette}");
        assert_eq!(reply.json(), json!({"palette": palette}), "{palette}");
    }
    for invalid in ["rosa", "", "Kuromi", "KUROMI", "mono "] {
        set_palette(&w.h.pool, "b1", invalid).await;
        let reply = w.anonymous("/api/business/theme").await;
        assert_eq!(reply.status.as_u16(), 200, "{invalid:?}");
        assert_eq!(reply.json(), json!({"palette": "kuromi"}), "{invalid:?}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn theme_is_public_and_keeps_working_with_any_token(pool: PgPool) {
    let w = world(pool).await;
    insert_business(&w.h.pool, "b1").await;
    let with_garbage =
        w.h.send(Rq::get("/api/business/theme").header("authorization", "Bearer basura"))
            .await;
    assert_eq!(with_garbage.json(), json!({"palette": "mono"}));
    let customer =
        w.h.authed("GET", "/api/business/theme", &w.customer.token)
            .await;
    assert_eq!(customer.json(), json!({"palette": "mono"}));
}

#[sqlx::test(migrations = "./migrations")]
async fn palette_patch_sets_every_valid_palette_on_the_first_business_only(pool: PgPool) {
    let w = world(pool).await;
    insert_business(&w.h.pool, "b2").await;
    insert_business(&w.h.pool, "b1").await;
    for palette in PALETTES {
        let reply = w
            .send_json(
                "PATCH",
                "/api/business/palette",
                &json!({"palette": palette}),
            )
            .await;
        assert_eq!(reply.status.as_u16(), 200, "{palette}: {}", reply.text());
        assert_eq!(reply.json(), json!({"palette": palette}));
        let stored = snapshot(&w.h.pool, "b1").await.unwrap();
        assert_eq!(stored["active_palette"], json!(palette));
    }
    let other = snapshot(&w.h.pool, "b2").await.unwrap();
    assert_eq!(other["active_palette"], json!("mono"));
    let theme = w.anonymous("/api/business/theme").await;
    assert_eq!(theme.json(), json!({"palette": "argentina"}));
}

#[sqlx::test(migrations = "./migrations")]
async fn palette_patch_rejects_invalid_values_listing_the_allowed_ones(pool: PgPool) {
    let w = world(pool).await;
    insert_business(&w.h.pool, "b1").await;
    let bodies = vec![
        json!({}),
        json!({"palette": null}),
        json!({"palette": ""}),
        json!({"palette": "rosa"}),
        json!({"palette": "Kuromi"}),
        json!({"palette": " mono"}),
        json!({"palette": 5}),
        json!({"palette": ["mono"]}),
        json!({"palette": true}),
        json!({"nombre": "mono"}),
    ];
    for body in bodies {
        let reply = w.send_json("PATCH", "/api/business/palette", &body).await;
        assert_app_error(&reply, 400, "invalid_palette", PALETTE_MESSAGE);
        assert_eq!(
            reply.json()["details"],
            json!({"allowed": PALETTES}),
            "{body}"
        );
    }
    let stored = snapshot(&w.h.pool, "b1").await.unwrap();
    assert_eq!(stored["active_palette"], json!("mono"));
}

#[sqlx::test(migrations = "./migrations")]
async fn palette_patch_without_a_business_is_not_found_after_validating(pool: PgPool) {
    let w = world(pool).await;
    let valid = w
        .send_json(
            "PATCH",
            "/api/business/palette",
            &json!({"palette": "sage"}),
        )
        .await;
    assert_app_error(&valid, 404, "business_not_found", NOT_FOUND);
    let invalid = w
        .send_json("PATCH", "/api/business/palette", &json!({"palette": "x"}))
        .await;
    assert_app_error(&invalid, 400, "invalid_palette", PALETTE_MESSAGE);
}

#[sqlx::test(migrations = "./migrations")]
async fn admin_routes_require_an_admin(pool: PgPool) {
    let w = world(pool).await;
    insert_business(&w.h.pool, "b1").await;
    let before = snapshot(&w.h.pool, "b1").await;
    let routes: Vec<(&str, &str, Value)> = vec![
        ("POST", BIZ, biz_body()),
        ("PUT", "/api/business/b1", biz_body()),
        ("GET", BIZ, json!({})),
        ("PATCH", "/api/business/palette", json!({"palette": "sage"})),
    ];
    for (method, path, body) in routes {
        let anonymous = w.h.send(common::e1::json_rq(method, path, &body)).await;
        assert_auth_error(&anonymous, 401, "missing_bearer_token");
        let garbage = w.h.authed_json(method, path, "basura", &body).await;
        assert_auth_error(&garbage, 401, "invalid_token");
        let customer =
            w.h.authed_json(method, path, &w.customer.token, &body)
                .await;
        assert_auth_error(&customer, 403, "forbidden");
    }
    assert_eq!(snapshot(&w.h.pool, "b1").await, before);
    assert_eq!(business_count(&w.h.pool).await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn inactive_admin_is_locked_out_of_the_admin_routes(pool: PgPool) {
    let w = world(pool).await;
    set_active(&w.h.pool, w.admin.id, false).await;
    let reply = w.send_json("POST", BIZ, &biz_body()).await;
    assert_auth_error(&reply, 403, "account_inactive");
    assert_eq!(business_count(&w.h.pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn generate_description_no_longer_exists(pool: PgPool) {
    let w = world(pool).await;
    let body = json!({"name": "Tienda", "city": "Rosario"});
    let admin = w
        .send_json("POST", "/api/business/generate-description", &body)
        .await;
    assert_error(
        &admin,
        404,
        "not_found",
        "Ruta no encontrada: POST /api/business/generate-description",
    );
    let anonymous =
        w.h.send(common::e1::json_rq(
            "POST",
            "/api/business/generate-description",
            &body,
        ))
        .await;
    assert_error(
        &anonymous,
        404,
        "not_found",
        "Ruta no encontrada: POST /api/business/generate-description",
    );
}
