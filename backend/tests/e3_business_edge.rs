mod common;

use common::e1::*;
use common::e2::DB_VALIDATION_MESSAGE;
use common::e3::*;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;

fn assert_db_validation(reply: &Reply) {
    assert_app_error(
        reply,
        400,
        "database_validation_error",
        DB_VALIDATION_MESSAGE,
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn fields_of_the_wrong_type_are_a_database_validation_error_on_create_and_update(
    pool: PgPool,
) {
    let w = world(pool).await;
    insert_business(&w.h.pool, "b1").await;
    let before = snapshot(&w.h.pool, "b1").await;
    let cases: Vec<(&str, Value)> = vec![
        ("name", json!(5)),
        ("email", json!({"a": 1})),
        ("phone", json!(5)),
        ("city", json!([1])),
        ("state", json!(true)),
        ("address", json!(5)),
        ("type", json!(5)),
        ("description", json!(5)),
        ("business_image", json!(5)),
        ("favicon", json!(true)),
        ("hero_image", json!(5)),
        ("cc_vencimiento_dias", json!(1e10)),
        ("bankData", json!([5])),
        ("bankData", json!(["x"])),
        (
            "bankData",
            json!([{"bank_name": 1, "account_number": "1", "account_holder": "x"}]),
        ),
        (
            "bankData",
            json!([{"bank_name": "b", "account_number": "1", "account_holder": "x", "alias": 5}]),
        ),
        (
            "bankData",
            json!([{"bank_name": "b", "account_number": "1", "account_holder": "x", "cbu": 5}]),
        ),
    ];
    for (key, value) in cases {
        let body = with(biz_body(), key, value.clone());
        let create = w.send_json("POST", "/api/business", &body).await;
        assert_db_validation(&create);
        let update = w.send_json("PUT", "/api/business/b1", &body).await;
        assert_db_validation(&update);
    }
    assert_eq!(business_count(&w.h.pool).await, 1);
    assert_eq!(snapshot(&w.h.pool, "b1").await, before);
}

#[sqlx::test(migrations = "./migrations")]
async fn update_with_a_banner_that_is_neither_an_object_nor_null_is_rejected(pool: PgPool) {
    let w = world(pool).await;
    insert_business(&w.h.pool, "b1").await;
    for banner in [json!(5), json!("x"), json!(true)] {
        let body = with(biz_body(), "banner_config", banner);
        let reply = w.send_json("PUT", "/api/business/b1", &body).await;
        assert_db_validation(&reply);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn an_array_banner_is_treated_like_an_empty_object(pool: PgPool) {
    let w = world(pool).await;
    let body = with(biz_body(), "banner_config", json!([1, 2]));
    let reply = w.send_json("POST", "/api/business", &body).await;
    assert_eq!(reply.status.as_u16(), 201, "{}", reply.text());
    assert_eq!(reply.json()["banner_config"], default_banner());
}

#[sqlx::test(migrations = "./migrations")]
async fn a_null_bank_entry_is_an_internal_error_and_saves_nothing(pool: PgPool) {
    let w = world(pool).await;
    let body = with(biz_body(), "bankData", json!([null]));
    let reply = w.send_json("POST", "/api/business", &body).await;
    assert_eq!(reply.status.as_u16(), 500, "{}", reply.text());
    assert_eq!(reply.json()["error"], json!("internal_error"));
    assert_eq!(business_count(&w.h.pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_request_without_a_json_body_is_a_server_error_like_node(pool: PgPool) {
    let w = world(pool).await;
    insert_business(&w.h.pool, "b1").await;
    for (method, path) in [
        ("POST", "/api/business"),
        ("PUT", "/api/business/b1"),
        ("PATCH", "/api/business/palette"),
    ] {
        let reply = w.h.authed(method, path, &w.admin.token).await;
        assert_eq!(reply.status.as_u16(), 500, "{method} {path}");
        assert_eq!(reply.json()["error"], json!("internal_error"));
    }
    assert_eq!(business_count(&w.h.pool).await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn put_on_the_static_paths_is_an_update_of_a_business_with_that_id(pool: PgPool) {
    let w = world(pool).await;
    for path in [
        "public",
        "theme",
        "palette",
        "upload-image",
        "upload-banner-image",
    ] {
        let reply = w
            .send_json("PUT", &format!("/api/business/{path}"), &biz_body())
            .await;
        assert_app_error(&reply, 404, "business_not_found", "Negocio no encontrado");
    }
    insert_business(&w.h.pool, "theme").await;
    let reply = w.send_json("PUT", "/api/business/theme", &biz_body()).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert_eq!(reply.json()["id"], json!("theme"));
}

#[sqlx::test(migrations = "./migrations")]
async fn banner_without_custom_images_reads_back_with_an_empty_list(pool: PgPool) {
    let w = world(pool).await;
    insert_business(&w.h.pool, "b1").await;
    set_banner(&w.h.pool, "b1", Some(json!({"variant": "none"}))).await;
    let reply = w.get("/api/business").await;
    assert_eq!(
        reply.json()["banner_config"],
        json!({"variant": "none", "custom_images": []})
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn repeated_or_empty_query_values_on_upload_image(pool: PgPool) {
    let w = world(pool).await;
    insert_business(&w.h.pool, "a1").await;
    insert_business(&w.h.pool, "a2").await;
    let upload = |uri: String, name: &'static str| {
        let w = &w;
        async move {
            w.h.send(image_rq(&w.admin.token, &uri, name, "image/png", png()))
                .await
        }
    };
    let many_ids = upload("/api/business/upload-image?id=a1&id=a2".into(), "uno.png").await;
    assert_db_validation(&many_ids);
    let empty_id = upload("/api/business/upload-image?id=".into(), "dos.png").await;
    assert_eq!(empty_id.status.as_u16(), 200, "{}", empty_id.text());
    assert_eq!(empty_id.json()["id"], json!("a1"));
    let many_fields = upload(
        "/api/business/upload-image?field=favicon&field=hero_image".into(),
        "tres.png",
    )
    .await;
    assert_eq!(many_fields.json()["field"], json!("business_image"));
    let empty_field = upload("/api/business/upload-image?field=".into(), "cuatro.png").await;
    assert_eq!(empty_field.json()["field"], json!("business_image"));
}

#[sqlx::test(migrations = "./migrations")]
async fn a_huge_text_field_or_an_unnamed_file_part_are_handled_like_multer(pool: PgPool) {
    let w = world(pool).await;
    insert_business(&w.h.pool, "b1").await;
    let before = all_businesses(&w.h.pool).await;
    let huge = "x".repeat(1024 * 1024 + 1);
    let reply =
        w.h.send(upload_rq(
            &w.admin.token,
            "/api/business/upload-image",
            &[
                text_part("id", &huge),
                file_part("file", "foto.png", "image/png", png()),
            ],
        ))
        .await;
    assert_plain_error(&reply, "Error al subir imagen", "Field value too long");
    let unnamed =
        w.h.send(upload_rq(
            &w.admin.token,
            "/api/business/upload-image",
            &[file_part("file", "", "application/octet-stream", vec![])],
        ))
        .await;
    assert_app_error(
        &unnamed,
        400,
        "missing_file",
        "No se proporcionó ningún archivo",
    );
    assert!(w.h.storage.keys().is_empty());
    assert_eq!(all_businesses(&w.h.pool).await, before);
}
