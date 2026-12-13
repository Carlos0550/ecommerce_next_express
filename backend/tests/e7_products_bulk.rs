mod common;

use common::e1::*;
use common::e7::*;
use serde_json::{Value, json};
use sqlx::PgPool;

fn slots(value: Value) -> common::e1::Part<'static> {
    let data = value.to_string();
    common::e1::Part {
        name: "slots",
        filename: None,
        content_type: None,
        data: data.into_bytes(),
    }
}

fn with_images(first: common::e1::Part<'static>, n: usize) -> Vec<common::e1::Part<'static>> {
    let mut parts = vec![first];
    for _ in 0..n {
        parts.push(image("productImages"));
    }
    parts
}

fn product_ids(body: &Value) -> Vec<String> {
    body["results"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["productId"].as_str().map(str::to_string))
        .collect()
}

#[sqlx::test(migrations = "./migrations")]
async fn bulk_creates_one_active_product_per_slot(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    category(&w.h.pool, "cat1", "remeras", None, "active", 1).await;
    let raw = json!([
        {"title": "A", "price": "10", "stock": "2", "category_id": " cat1 ", "description": "ignorada"},
        {"title": " B ", "price": 5.5, "stock": 0},
        {"title": "C", "price": "1e1", "stock": "3.7"}
    ]);
    let reply = form(
        &w,
        "POST",
        &url("/bulk"),
        &with_images(text("slots", &raw.to_string()), 3),
    )
    .await;
    assert_eq!(reply.status.as_u16(), 201, "{}", reply.text());
    let body = reply.json();
    let ids = product_ids(&body);
    assert_eq!(ids.len(), 3);
    assert_eq!(
        body,
        json!({"ok": true, "created": 3, "failed": 0, "results": [
            {"index": 0, "status": "ok", "productId": ids[0]},
            {"index": 1, "status": "ok", "productId": ids[1]},
            {"index": 2, "status": "ok", "productId": ids[2]},
        ]})
    );
    let keys = w.h.storage.keys();
    assert_eq!(keys.len(), 3);
    let expected = [
        ("A", "10", 2, Some("cat1")),
        ("B", "5.5", 0, None),
        ("C", "10", 3, None),
    ];
    for (id, (title, price, stock, category)) in ids.iter().zip(expected) {
        let saved = row(&w.h.pool, id).await.unwrap();
        assert_eq!(saved["title"], json!(title));
        assert_eq!(saved["price"], json!(price));
        assert_eq!(saved["stock"], json!(stock));
        assert_eq!(saved["state"], json!("active"));
        assert_eq!(saved["categoryId"], json!(category));
        assert_eq!(saved["description"], json!(""));
        assert_eq!(saved["tags"], json!([]));
        assert_eq!(saved["options"], json!([]));
        let images = saved["images"].as_array().unwrap();
        assert_eq!(images.len(), 1);
        let key = images[0]
            .as_str()
            .unwrap()
            .strip_prefix(&format!("{BASE}/"))
            .unwrap();
        assert!(key.starts_with("products/product-"), "{key}");
        assert!(keys.contains(&key.to_string()));
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn bulk_reports_each_bad_slot_and_keeps_going(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    let raw = json!([
        {"price": 1, "stock": 1},
        {"title": "   ", "price": 1, "stock": 1},
        {"title": "x", "price": "abc", "stock": 1},
        {"title": "x", "price": "", "stock": 1},
        {"title": "x", "price": -1, "stock": 1},
        {"title": "x", "price": true, "stock": 1},
        {"title": "x", "price": 1},
        {"title": "x", "price": 1, "stock": -1},
        {"title": "x", "price": 1, "stock": 1, "category_id": "nope"},
        {"title": "bien", "price": 1, "stock": 1},
        5
    ]);
    let reply = form(&w, "POST", &url("/bulk"), &with_images(slots(raw), 11)).await;
    assert_eq!(reply.status.as_u16(), 207, "{}", reply.text());
    let body = reply.json();
    let messages: Vec<Value> = body["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            r.get("message")
                .cloned()
                .unwrap_or_else(|| r["status"].clone())
        })
        .collect();
    assert_eq!(
        messages,
        vec![
            json!("Título requerido"),
            json!("Título requerido"),
            json!("Precio inválido"),
            json!("Precio inválido"),
            json!("Precio inválido"),
            json!("Precio inválido"),
            json!("Stock inválido"),
            json!("Stock inválido"),
            json!("Categoría no encontrada"),
            json!("ok"),
            json!("Título requerido"),
        ]
    );
    assert_eq!(body["ok"], json!(true));
    assert_eq!(
        (body["created"].clone(), body["failed"].clone()),
        (json!(1), json!(10))
    );
    assert_eq!(
        body["results"][8],
        json!({"index": 8, "status": "error", "message": "Categoría no encontrada"})
    );
    assert_eq!(count(&w.h.pool, "Products").await, 1);
    assert_eq!(w.h.storage.keys().len(), 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn bulk_slots_fail_alone_when_the_storage_is_down(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_failing(pool, dir.path()).await;
    let raw =
        json!([{"title": "a", "price": 1, "stock": 1}, {"title": "b", "price": 1, "stock": 1}]);
    let reply = form(&w, "POST", &url("/bulk"), &with_images(slots(raw), 2)).await;
    assert_eq!(reply.status.as_u16(), 207);
    assert_eq!(
        reply.json(),
        json!({"ok": true, "created": 0, "failed": 2, "results": [
            {"index": 0, "status": "error", "message": "Error al subir la imagen"},
            {"index": 1, "status": "error", "message": "Error al subir la imagen"},
        ]})
    );
    assert_eq!(count(&w.h.pool, "Products").await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn bulk_rejects_requests_it_cannot_split(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    let one = json!([{"title": "a", "price": 1, "stock": 1}]);
    let reply = form(
        &w,
        "POST",
        &url("/bulk"),
        &with_images(text("slots", "[no json"), 1),
    )
    .await;
    assert_app_error(&reply, 400, "invalid_slots", "slots debe ser JSON válido");
    for parts in [
        with_images(text("slots", "[]"), 1),
        with_images(text("slots", "{\"a\":1}"), 1),
        with_images(text("slots", "  "), 1),
        with_images(text("otro", "x"), 1),
    ] {
        let reply = form(&w, "POST", &url("/bulk"), &parts).await;
        assert_app_error(
            &reply,
            400,
            "empty_slots",
            "No se recibieron productos para crear",
        );
    }
    let two = json!([{"title": "a"}, {"title": "b"}]);
    let reply = form(&w, "POST", &url("/bulk"), &with_images(slots(two), 1)).await;
    assert_app_error(
        &reply,
        400,
        "files_mismatch",
        "La cantidad de imágenes (1) no coincide con la cantidad de productos (2)",
    );
    let reply = w
        .send_json("POST", &url("/bulk"), &json!({"slots": one}))
        .await;
    assert_app_error(
        &reply,
        400,
        "files_mismatch",
        "La cantidad de imágenes (0) no coincide con la cantidad de productos (1)",
    );
    let reply = form(
        &w,
        "POST",
        &url("/bulk"),
        &[slots(one.clone()), image("imagenes")],
    )
    .await;
    assert_eq!(
        reply.json(),
        json!({"error": "Error al subir imagen", "message": "Unexpected field"})
    );
    let many: Vec<Value> = (0..101)
        .map(|i| json!({"title": format!("p{i}"), "price": 1, "stock": 1}))
        .collect();
    let reply = form(
        &w,
        "POST",
        &url("/bulk"),
        &with_images(slots(json!(many)), 101),
    )
    .await;
    assert_eq!(reply.status.as_u16(), 400);
    assert_eq!(
        reply.json(),
        json!({"error": "Error al subir imagen", "message": "Unexpected field"})
    );
    let reply = form(
        &w,
        "POST",
        &url("/bulk"),
        &[
            slots(one),
            file("productImages", "a.png", "image/png", b"falso".to_vec()),
        ],
    )
    .await;
    assert_eq!(reply.json()["error"], json!("invalid_file_type"));
    assert_eq!(count(&w.h.pool, "Products").await, 0);
    assert!(w.h.storage.keys().is_empty());
}
