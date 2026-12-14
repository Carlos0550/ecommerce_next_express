mod common;

use common::e1::*;
use common::e2::looks_like_cuid;
use common::e3::*;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;

const CATS: &str = "/api/egresos/categories";
const ACTIVE: &str = "/api/egresos/categories/active";
const TAKEN: &str = "Ya existe una categoría con ese título";
const NOT_FOUND: &str = "Categoría no encontrada";
const TOO_SMALL: &str = "Too small: expected string to have >=1 characters";
const DELETED_AT: &str = "2024-03-04T05:06:07.089";
const DELETED_AT_JSON: &str = "2024-03-04T05:06:07.089Z";

async fn four_categories(pool: &PgPool) {
    ecat(
        pool,
        "c3",
        "Viejos",
        "2024-01-03T10:00:00.000Z",
        false,
        "inactive",
        None,
    )
    .await;
    ecat_active(pool, "c1", "Servicios", "2024-01-01T10:00:00.000Z").await;
    ecat(
        pool,
        "c4",
        "Borrada",
        "2024-01-04T10:00:00.000Z",
        false,
        "deleted",
        Some(DELETED_AT),
    )
    .await;
    ecat_active(pool, "c2", "Insumos", "2024-01-02T10:00:00.000Z").await;
}

fn c1() -> Value {
    ecat_active_json("c1", "Servicios", "2024-01-01T10:00:00.000Z")
}

fn c2() -> Value {
    ecat_active_json("c2", "Insumos", "2024-01-02T10:00:00.000Z")
}

fn c3() -> Value {
    ecat_json(
        "c3",
        "Viejos",
        "2024-01-03T10:00:00.000Z",
        false,
        "inactive",
        None,
    )
}

fn c4() -> Value {
    ecat_json(
        "c4",
        "Borrada",
        "2024-01-04T10:00:00.000Z",
        false,
        "deleted",
        Some(DELETED_AT_JSON),
    )
}

fn assert_taken(reply: &Reply) {
    assert_app_error(reply, 409, "category_title_taken", TAKEN);
}

fn assert_not_found(reply: &Reply) {
    assert_app_error(reply, 404, "egreso_category_not_found", NOT_FOUND);
}

fn created(reply: &Reply) -> Value {
    assert_eq!(reply.status.as_u16(), 201, "{}", reply.text());
    let body = reply.json();
    assert_eq!(body["ok"], json!(true));
    assert!(looks_like_cuid(&body["item"]["id"]), "{body}");
    assert!(is_iso_ms(&body["item"]["created_at"]), "{body}");
    body["item"].clone()
}

#[sqlx::test(migrations = "./migrations")]
async fn the_full_list_has_every_category_oldest_first(pool: PgPool) {
    let w = world(pool).await;
    four_categories(&w.h.pool).await;
    let reply = w.get(CATS).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert_eq!(
        reply.json(),
        json!({"ok": true, "items": [c1(), c2(), c3(), c4()]})
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn the_active_list_leaves_out_inactive_and_deleted_ones(pool: PgPool) {
    let w = world(pool).await;
    four_categories(&w.h.pool).await;
    let reply = w.get(ACTIVE).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert_eq!(reply.json(), json!({"ok": true, "items": [c1(), c2()]}));
}

#[sqlx::test(migrations = "./migrations")]
async fn both_lists_are_empty_without_categories(pool: PgPool) {
    let w = world(pool).await;
    for path in [CATS, ACTIVE] {
        let reply = w.get(path).await;
        assert_eq!(reply.json(), json!({"ok": true, "items": []}), "{path}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn create_stores_an_active_category_with_null_optionals(pool: PgPool) {
    let w = world(pool).await;
    let reply = w.send_json("POST", CATS, &json!({"title": "Nueva"})).await;
    let item = created(&reply);
    let id = item["id"].as_str().unwrap().to_string();
    assert_eq!(
        keys_of(&item),
        sorted(&[
            "id",
            "title",
            "description",
            "color",
            "created_at",
            "is_active",
            "status",
            "deleted_at",
        ])
    );
    assert_eq!(item["title"], json!("Nueva"));
    assert_eq!(item["description"], Value::Null);
    assert_eq!(item["color"], Value::Null);
    assert_eq!(item["is_active"], json!(true));
    assert_eq!(item["status"], json!("active"));
    assert_eq!(item["deleted_at"], Value::Null);
    let row = ecat_row(&w.h.pool, &id).await.unwrap();
    assert_eq!(row["title"], json!("Nueva"));
    assert_eq!(row["status"], json!("active"));
    assert_eq!(row["is_active"], json!(true));
    assert_eq!(row["description"], Value::Null);
    assert_eq!(row["color"], Value::Null);
    let listed = w.get(ACTIVE).await;
    assert_eq!(category_ids(&listed), vec![id]);
}

#[sqlx::test(migrations = "./migrations")]
async fn create_trims_the_title_and_the_description_and_keeps_the_color(pool: PgPool) {
    let w = world(pool).await;
    let cases: Vec<(Value, &str, Value, Value)> = vec![
        (
            json!({"title": "  Con espacios  "}),
            "Con espacios",
            Value::Null,
            Value::Null,
        ),
        (
            json!({"title": "A", "description": "  desc  ", "color": "#fff"}),
            "A",
            json!("desc"),
            json!("#fff"),
        ),
        (
            json!({"title": "B", "description": ""}),
            "B",
            Value::Null,
            Value::Null,
        ),
        (
            json!({"title": "C", "description": "   "}),
            "C",
            Value::Null,
            Value::Null,
        ),
        (
            json!({"title": "D", "color": "#FFF"}),
            "D",
            Value::Null,
            json!("#FFF"),
        ),
        (
            json!({"title": "E", "color": "#a1B2c3"}),
            "E",
            Value::Null,
            json!("#a1B2c3"),
        ),
        (
            json!({"title": "F", "color": "#000000"}),
            "F",
            Value::Null,
            json!("#000000"),
        ),
        (
            json!({"title": "G", "color": "#ABCDEF"}),
            "G",
            Value::Null,
            json!("#ABCDEF"),
        ),
        (
            json!({"title": "H", "id": "mio", "is_active": false, "status": "deleted"}),
            "H",
            Value::Null,
            Value::Null,
        ),
    ];
    for (body, title, description, color) in cases {
        let reply = w.send_json("POST", CATS, &body).await;
        let item = created(&reply);
        assert_ne!(item["id"], json!("mio"));
        assert_eq!(item["title"], json!(title), "{body}");
        assert_eq!(item["description"], description, "{body}");
        assert_eq!(item["color"], color, "{body}");
        assert_eq!(item["is_active"], json!(true), "{body}");
        assert_eq!(item["status"], json!("active"), "{body}");
        assert_eq!(item["deleted_at"], Value::Null, "{body}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_title_of_only_spaces_is_stored_empty_and_then_it_is_taken(pool: PgPool) {
    let w = world(pool).await;
    let first = w.send_json("POST", CATS, &json!({"title": "   "})).await;
    assert_eq!(created(&first)["title"], json!(""));
    let again = w.send_json("POST", CATS, &json!({"title": " "})).await;
    assert_taken(&again);
    assert_eq!(ecat_count(&w.h.pool).await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn create_rejects_bad_colors_and_missing_titles_with_field_errors(pool: PgPool) {
    let w = world(pool).await;
    let color = || json!({"color": ["Color inválido"]});
    let cases: Vec<(Value, Value)> = vec![
        (json!({}), json!({"title": [expected_string("undefined")]})),
        (
            json!({"title": ""}),
            json!({"title": ["El título es obligatorio"]}),
        ),
        (
            json!({"title": 5}),
            json!({"title": [expected_string("number")]}),
        ),
        (
            json!({"title": null}),
            json!({"title": [expected_string("null")]}),
        ),
        (
            json!({"title": "x", "description": 5}),
            json!({"description": [expected_string("number")]}),
        ),
        (
            json!({"title": "x", "description": null}),
            json!({"description": [expected_string("null")]}),
        ),
        (json!({"title": "x", "color": "fff"}), color()),
        (json!({"title": "x", "color": "#ffff"}), color()),
        (json!({"title": "x", "color": "#ggg"}), color()),
        (json!({"title": "x", "color": "red"}), color()),
        (json!({"title": "x", "color": "#12"}), color()),
        (json!({"title": "x", "color": "#1234567"}), color()),
        (json!({"title": "x", "color": ""}), color()),
        (json!({"title": "x", "color": " #fff"}), color()),
        (
            json!({"title": "x", "color": 5}),
            json!({"color": [expected_string("number")]}),
        ),
        (
            json!({"title": "x", "color": null}),
            json!({"color": [expected_string("null")]}),
        ),
        (
            json!({"title": "", "color": "x", "description": 1}),
            json!({
                "title": ["El título es obligatorio"],
                "color": ["Color inválido"],
                "description": [expected_string("number")],
            }),
        ),
    ];
    for (body, field_errors) in cases {
        let reply = w.send_json("POST", CATS, &body).await;
        assert_invalid_payload(&reply, field_errors);
    }
    let no_body = w.h.authed("POST", CATS, &w.admin.token).await;
    assert_form_error(
        &no_body,
        "Invalid input: expected object, received undefined",
    );
    let array = w.send_json("POST", CATS, &json!([])).await;
    assert_form_error(&array, "Invalid input: expected object, received array");
    assert_eq!(ecat_count(&w.h.pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn create_rejects_a_duplicate_title_ignoring_case_spaces_and_deleted_ones(pool: PgPool) {
    let w = world(pool).await;
    four_categories(&w.h.pool).await;
    for title in [
        "Servicios",
        "servicios",
        "SERVICIOS",
        "  Servicios  ",
        "sErViCiOs",
        "Borrada",
        "borrada",
        "BORRADA ",
        "viejos",
    ] {
        let reply = w.send_json("POST", CATS, &json!({"title": title})).await;
        assert_taken(&reply);
    }
    assert_eq!(ecat_count(&w.h.pool).await, 4);
    for title in ["Servicio", "Servicios 2", "Ser vicios"] {
        let reply = w.send_json("POST", CATS, &json!({"title": title})).await;
        created(&reply);
    }
    assert_eq!(ecat_count(&w.h.pool).await, 7);
}

#[sqlx::test(migrations = "./migrations")]
async fn update_changes_only_the_fields_that_were_sent(pool: PgPool) {
    let w = world(pool).await;
    four_categories(&w.h.pool).await;
    let mut expected = c1();
    let steps: Vec<(Value, Vec<(&str, Value)>)> = vec![
        (json!({}), vec![]),
        (
            json!({"title": "  Nuevo  "}),
            vec![("title", json!("Nuevo"))],
        ),
        (
            json!({"description": "  otra  "}),
            vec![("description", json!("otra"))],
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
        (json!({"color": "#abc"}), vec![("color", json!("#abc"))]),
        (
            json!({"title": "Final", "description": "d", "color": "#FFFFFF"}),
            vec![
                ("title", json!("Final")),
                ("description", json!("d")),
                ("color", json!("#FFFFFF")),
            ],
        ),
        (
            json!({"id": "otro", "is_active": false, "status": "deleted", "created_at": "2020-01-01T00:00:00.000Z"}),
            vec![],
        ),
    ];
    for (body, changes) in steps {
        for (key, value) in changes {
            expected[key] = value;
        }
        let reply = w.send_json("PUT", &format!("{CATS}/c1"), &body).await;
        assert_eq!(reply.status.as_u16(), 200, "{body}: {}", reply.text());
        assert_eq!(
            reply.json(),
            json!({"ok": true, "item": expected}),
            "{body}"
        );
        let row = ecat_row(&w.h.pool, "c1").await.unwrap();
        assert_eq!(row["title"], expected["title"], "{body}");
        assert_eq!(row["description"], expected["description"], "{body}");
        assert_eq!(row["color"], expected["color"], "{body}");
    }
    let other = w.get(CATS).await;
    assert_eq!(other.json()["items"][1], c2());
    assert_eq!(other.json()["items"][3], c4());
}

#[sqlx::test(migrations = "./migrations")]
async fn update_of_a_missing_or_deleted_category_is_not_found(pool: PgPool) {
    let w = world(pool).await;
    four_categories(&w.h.pool).await;
    for id in ["c4", "nope"] {
        let reply = w
            .send_json("PUT", &format!("{CATS}/{id}"), &json!({"title": "Nuevo"}))
            .await;
        assert_not_found(&reply);
    }
    let row = ecat_row(&w.h.pool, "c4").await.unwrap();
    assert_eq!(row["title"], json!("Borrada"));
}

#[sqlx::test(migrations = "./migrations")]
async fn update_validates_the_body_before_looking_for_the_category(pool: PgPool) {
    let w = world(pool).await;
    four_categories(&w.h.pool).await;
    let color = json!({"color": ["Color inválido"]});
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
            json!({"description": 5}),
            json!({"description": [expected_string("number")]}),
        ),
        (json!({"color": "rojo"}), color.clone()),
        (json!({"color": ""}), color),
        (
            json!({"title": "", "color": "x"}),
            json!({"title": [TOO_SMALL], "color": ["Color inválido"]}),
        ),
    ];
    for id in ["c1", "nope", "c4"] {
        for (body, field_errors) in &cases {
            let reply = w.send_json("PUT", &format!("{CATS}/{id}"), body).await;
            assert_invalid_payload(&reply, field_errors.clone());
        }
    }
    let array = w.send_json("PUT", &format!("{CATS}/c1"), &json!([])).await;
    assert_form_error(&array, "Invalid input: expected object, received array");
    let row = ecat_row(&w.h.pool, "c1").await.unwrap();
    assert_eq!(row["title"], json!("Servicios"));
}

#[sqlx::test(migrations = "./migrations")]
async fn update_rejects_a_title_taken_by_another_category_even_a_deleted_one(pool: PgPool) {
    let w = world(pool).await;
    four_categories(&w.h.pool).await;
    for title in [
        "Insumos",
        "insumos",
        "  INSUMOS ",
        "Borrada",
        "borrada",
        "Viejos",
    ] {
        let reply = w
            .send_json("PUT", &format!("{CATS}/c1"), &json!({"title": title}))
            .await;
        assert_taken(&reply);
    }
    let row = ecat_row(&w.h.pool, "c1").await.unwrap();
    assert_eq!(row["title"], json!("Servicios"));
}

#[sqlx::test(migrations = "./migrations")]
async fn update_lets_a_category_keep_or_recase_its_own_title(pool: PgPool) {
    let w = world(pool).await;
    four_categories(&w.h.pool).await;
    for (sent, stored) in [
        ("Servicios", "Servicios"),
        ("servicios", "servicios"),
        ("  SERVICIOS ", "SERVICIOS"),
    ] {
        let reply = w
            .send_json("PUT", &format!("{CATS}/c1"), &json!({"title": sent}))
            .await;
        assert_eq!(reply.status.as_u16(), 200, "{sent}: {}", reply.text());
        assert_eq!(reply.json()["item"]["title"], json!(stored));
    }
    let free = w
        .send_json(
            "PUT",
            &format!("{CATS}/c1"),
            &json!({"title": "Nombre libre"}),
        )
        .await;
    assert_eq!(free.status.as_u16(), 200);
    let now_free = w
        .send_json("PUT", &format!("{CATS}/c2"), &json!({"title": "servicios"}))
        .await;
    assert_eq!(now_free.status.as_u16(), 200, "{}", now_free.text());
}

#[sqlx::test(migrations = "./migrations")]
async fn delete_of_a_missing_or_already_deleted_category_is_not_found(pool: PgPool) {
    let w = world(pool).await;
    four_categories(&w.h.pool).await;
    for id in ["c4", "nope"] {
        let reply = w.delete(&format!("{CATS}/{id}")).await;
        assert_not_found(&reply);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn delete_is_blocked_while_the_category_has_active_egresos(pool: PgPool) {
    let w = world(pool).await;
    four_categories(&w.h.pool).await;
    for (n, id) in ["g1", "g2", "g3"].iter().enumerate() {
        quick_egreso(&w.h.pool, id, "c1", "10.00", &format!("2026-01-0{}", n + 1)).await;
    }
    for id in ["h1", "h2"] {
        egreso(
            &w.h.pool,
            &EgresoSeed {
                id,
                title: id,
                description: None,
                amount: "1.00",
                method: "QR",
                category: "c1",
                date: "2026-01-01",
                created_at: "2026-01-01T00:00:00.000Z",
                is_active: false,
                deleted_at: Some("2026-02-01T00:00:00"),
                user_id: None,
            },
        )
        .await;
    }
    let reply = w.delete(&format!("{CATS}/c1")).await;
    assert_app_error(
        &reply,
        409,
        "category_has_active_egresos",
        "No se puede eliminar: la categoría tiene 3 egreso(s) activo(s)",
    );
    assert_eq!(reply.json()["details"], json!({"activeEgresos": 3}));
    let removed = w.delete("/api/egresos/g1").await;
    assert_eq!(removed.status.as_u16(), 200, "{}", removed.text());
    let w2 = w.delete("/api/egresos/g2").await;
    assert_eq!(w2.status.as_u16(), 200);
    let one_left = w.delete(&format!("{CATS}/c1")).await;
    assert_app_error(
        &one_left,
        409,
        "category_has_active_egresos",
        "No se puede eliminar: la categoría tiene 1 egreso(s) activo(s)",
    );
    assert_eq!(one_left.json()["details"], json!({"activeEgresos": 1}));
    let row = ecat_row(&w.h.pool, "c1").await.unwrap();
    assert_eq!(row["status"], json!("active"));
    assert_eq!(row["is_active"], json!(true));
    assert_eq!(row["deleted_at"], Value::Null);
    let last = w.delete("/api/egresos/g3").await;
    assert_eq!(last.status.as_u16(), 200);
    let done = w.delete(&format!("{CATS}/c1")).await;
    assert_eq!(done.status.as_u16(), 200, "{}", done.text());
}

#[sqlx::test(migrations = "./migrations")]
async fn only_the_egresos_of_that_category_block_its_deletion(pool: PgPool) {
    let w = world(pool).await;
    four_categories(&w.h.pool).await;
    quick_egreso(&w.h.pool, "g1", "c2", "10.00", "2026-01-01").await;
    let reply = w.delete(&format!("{CATS}/c1")).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let blocked = w.delete(&format!("{CATS}/c2")).await;
    assert_eq!(blocked.status.as_u16(), 409);
}

#[sqlx::test(migrations = "./migrations")]
async fn delete_is_logical_and_the_category_leaves_the_active_list(pool: PgPool) {
    let w = world(pool).await;
    four_categories(&w.h.pool).await;
    let reply = w.delete(&format!("{CATS}/c1")).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert_eq!(
        reply.json(),
        json!({"ok": true, "message": "Categoría eliminada"})
    );
    let row = ecat_row(&w.h.pool, "c1").await.unwrap();
    assert_eq!(row["is_active"], json!(false));
    assert_eq!(row["status"], json!("deleted"));
    assert!(row["deleted_at"].is_string(), "{row}");
    assert!(deleted_at_is_now(&w.h.pool, "EgresosCategories", "c1").await);
    assert_eq!(row["title"], json!("Servicios"));
    assert_eq!(ecat_count(&w.h.pool).await, 4);
    assert_eq!(category_ids(&w.get(ACTIVE).await), vec!["c2"]);
    let all = w.get(CATS).await;
    assert_eq!(category_ids(&all), vec!["c1", "c2", "c3", "c4"]);
    let deleted = all.json()["items"][0].clone();
    assert_eq!(deleted["status"], json!("deleted"));
    assert_eq!(deleted["is_active"], json!(false));
    assert!(is_iso_ms(&deleted["deleted_at"]), "{deleted}");
    assert_not_found(&w.delete(&format!("{CATS}/c1")).await);
    let reuse = w
        .send_json("POST", CATS, &json!({"title": "servicios"}))
        .await;
    assert_taken(&reuse);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_deleted_category_cannot_be_chosen_for_a_new_egreso(pool: PgPool) {
    let w = world(pool).await;
    four_categories(&w.h.pool).await;
    let deleted = w.delete(&format!("{CATS}/c1")).await;
    assert_eq!(deleted.status.as_u16(), 200);
    let body = with(egreso_body(), "category_id", json!("c1"));
    let reply = w.send_json("POST", "/api/egresos/save", &body).await;
    assert_app_error(
        &reply,
        400,
        "category_unavailable",
        "La categoría seleccionada no existe o está inactiva",
    );
    let ok = with(egreso_body(), "category_id", json!("c2"));
    let saved = w.send_json("POST", "/api/egresos/save", &ok).await;
    assert_eq!(saved.status.as_u16(), 201, "{}", saved.text());
}
