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
        "La cantidad de imágenes (1) no coincide con la esperada (2)",
    );
    let reply = w
        .send_json("POST", &url("/bulk"), &json!({"slots": one}))
        .await;
    assert_app_error(
        &reply,
        400,
        "files_mismatch",
        "La cantidad de imágenes (0) no coincide con la esperada (1)",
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

fn tagged(tag: u8) -> common::e1::Part<'static> {
    let mut data = png();
    data.push(tag);
    common::e1::Part {
        name: "productImages",
        filename: Some("foto.png"),
        content_type: Some("image/png"),
        data,
    }
}

fn slot(title: &str, images: Option<Value>) -> Value {
    let mut s = json!({"title": title, "price": 1, "stock": 1});
    if let Some(images) = images {
        s["images"] = images;
    }
    s
}

fn key_of(url: &str) -> String {
    url.strip_prefix(&format!("{BASE}/")).unwrap().to_string()
}

fn tag_at(w: &common::e3::World, url: &str) -> u8 {
    *w.h.storage.get(&key_of(url)).unwrap().0.last().unwrap()
}

async fn saved_images(w: &common::e3::World, body: &Value, index: usize) -> Vec<String> {
    let id = body["results"][index]["productId"].as_str().unwrap();
    row(&w.h.pool, id).await.unwrap()["images"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u.as_str().unwrap().to_string())
        .collect()
}

#[sqlx::test(migrations = "./migrations")]
async fn bulk_accepts_images_counts_from_one_to_ten(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    let cases: [(Option<Value>, usize); 6] = [
        (None, 1),
        (Some(Value::Null), 1),
        (Some(json!(1)), 1),
        (Some(json!(2)), 2),
        (Some(json!("3")), 3),
        (Some(json!(10)), 10),
    ];
    let mut total = 0;
    for (value, n) in cases {
        let reply = form(
            &w,
            "POST",
            &url("/bulk"),
            &with_images(slots(json!([slot("p", value.clone())])), n),
        )
        .await;
        assert_eq!(reply.status.as_u16(), 201, "{value:?}: {}", reply.text());
        let body = reply.json();
        assert_eq!(body["created"], json!(1), "{value:?}");
        assert_eq!(saved_images(&w, &body, 0).await.len(), n, "{value:?}");
        total += n;
        assert_eq!(w.h.storage.keys().len(), total, "{value:?}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn bulk_rejects_invalid_images_counts_without_side_effects(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    let invalid = [
        json!(0),
        json!(-1),
        json!(11),
        json!(1.5),
        json!("x"),
        json!(""),
        json!("99999999999999999999"),
        json!("-1"),
        json!("2.0"),
        json!(true),
        json!([]),
        json!({}),
    ];
    for value in invalid {
        let reply = form(
            &w,
            "POST",
            &url("/bulk"),
            &with_images(
                slots(json!([slot("ok", Some(json!(1))), slot("mal", Some(value.clone()))])),
                1,
            ),
        )
        .await;
        assert_app_error(
            &reply,
            400,
            "invalid_images",
            "Cada producto lleva entre 1 y 10 imágenes",
        );
        assert_eq!(count(&w.h.pool, "Products").await, 0, "{value}");
        assert!(w.h.storage.keys().is_empty(), "{value}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn bulk_checks_images_before_the_files_total(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    let reply = form(
        &w,
        "POST",
        &url("/bulk"),
        &with_images(slots(json!([slot("a", Some(json!(11)))])), 5),
    )
    .await;
    assert_app_error(
        &reply,
        400,
        "invalid_images",
        "Cada producto lleva entre 1 y 10 imágenes",
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn bulk_rejects_a_files_total_different_from_the_images_sum(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    let cases: [(Value, usize, usize); 5] = [
        (json!([slot("a", Some(json!(2))), slot("b", Some(json!(3)))]), 6, 5),
        (json!([slot("a", Some(json!(2))), slot("b", Some(json!(3)))]), 4, 5),
        (json!([slot("a", Some(json!("4")))]), 3, 4),
        (json!([slot("a", None), slot("b", Some(Value::Null))]), 3, 2),
        (json!([slot("a", Some(json!(10)))]), 1, 10),
    ];
    for (raw, files, expected) in cases {
        let reply = form(&w, "POST", &url("/bulk"), &with_images(slots(raw), files)).await;
        assert_app_error(
            &reply,
            400,
            "files_mismatch",
            &format!("La cantidad de imágenes ({files}) no coincide con la esperada ({expected})"),
        );
        assert_eq!(count(&w.h.pool, "Products").await, 0);
        assert!(w.h.storage.keys().is_empty());
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn bulk_distributes_files_in_order_and_the_first_is_the_main_one(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    let raw = json!([slot("a", Some(json!(2))), slot("b", Some(json!("3")))]);
    let parts = vec![
        slots(raw),
        tagged(1),
        tagged(2),
        tagged(3),
        tagged(4),
        tagged(5),
    ];
    let reply = form(&w, "POST", &url("/bulk"), &parts).await;
    assert_eq!(reply.status.as_u16(), 201, "{}", reply.text());
    let body = reply.json();
    let first = saved_images(&w, &body, 0).await;
    let second = saved_images(&w, &body, 1).await;
    let tags = |urls: &[String]| urls.iter().map(|u| tag_at(&w, u)).collect::<Vec<_>>();
    assert_eq!(tags(&first), vec![1, 2]);
    assert_eq!(tags(&second), vec![3, 4, 5]);
    assert_eq!(w.h.storage.keys().len(), 5);
}

#[sqlx::test(migrations = "./migrations")]
async fn bulk_skips_the_files_of_an_invalid_slot_without_shifting_the_rest(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    let bad: [Value; 3] = [
        json!({"title": " ", "price": 1, "stock": 1, "images": 2}),
        json!({"title": "x", "price": "abc", "stock": 1, "images": 2}),
        json!({"title": "x", "price": 1, "stock": -1, "images": 2}),
    ];
    for bad_slot in bad {
        let before = count(&w.h.pool, "Products").await;
        let before_keys = w.h.storage.keys().len();
        let raw = json!([slot("a", Some(json!(1))), bad_slot, slot("c", Some(json!(2)))]);
        let parts = vec![slots(raw), tagged(1), tagged(2), tagged(3), tagged(4), tagged(5)];
        let reply = form(&w, "POST", &url("/bulk"), &parts).await;
        assert_eq!(reply.status.as_u16(), 207, "{}", reply.text());
        let body = reply.json();
        assert_eq!((body["created"].clone(), body["failed"].clone()), (json!(2), json!(1)));
        assert_eq!(body["results"][1]["status"], json!("error"));
        assert_eq!(body["results"][1]["index"], json!(1));
        let first = saved_images(&w, &body, 0).await;
        let third = saved_images(&w, &body, 2).await;
        assert_eq!(first.iter().map(|u| tag_at(&w, u)).collect::<Vec<_>>(), vec![1]);
        assert_eq!(third.iter().map(|u| tag_at(&w, u)).collect::<Vec<_>>(), vec![4, 5]);
        assert_eq!(count(&w.h.pool, "Products").await, before + 2);
        assert_eq!(w.h.storage.keys().len(), before_keys + 3);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn bulk_deletes_all_the_images_of_a_slot_that_fails_after_uploading(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    let raw = json!([
        slot("a", Some(json!(1))),
        {"title": "x", "price": 1, "stock": 1, "images": 3, "category_id": "nope"},
        slot("c", Some(json!(2)))
    ]);
    let parts = vec![slots(raw), tagged(1), tagged(2), tagged(3), tagged(4), tagged(5), tagged(6)];
    let reply = form(&w, "POST", &url("/bulk"), &parts).await;
    assert_eq!(reply.status.as_u16(), 207, "{}", reply.text());
    let body = reply.json();
    assert_eq!(
        body["results"][1],
        json!({"index": 1, "status": "error", "message": "Categoría no encontrada"})
    );
    assert_eq!(count(&w.h.pool, "Products").await, 2);
    assert_eq!(w.h.storage.keys().len(), 3);
    let mut left: Vec<u8> = Vec::new();
    for index in [0, 2] {
        for url in saved_images(&w, &body, index).await {
            left.push(tag_at(&w, &url));
        }
    }
    assert_eq!(left, vec![1, 5, 6]);
}

#[sqlx::test(migrations = "./migrations")]
async fn bulk_fails_every_slot_with_many_images_when_the_storage_is_down(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_failing(pool, dir.path()).await;
    let raw = json!([slot("a", Some(json!(3))), slot("b", Some(json!(2)))]);
    let reply = form(&w, "POST", &url("/bulk"), &with_images(slots(raw), 5)).await;
    assert_eq!(reply.status.as_u16(), 207);
    assert_eq!(
        reply.json(),
        json!({"ok": true, "created": 0, "failed": 2, "results": [
            {"index": 0, "status": "error", "message": "Error al subir la imagen"},
            {"index": 1, "status": "error", "message": "Error al subir la imagen"},
        ]})
    );
    assert_eq!(count(&w.h.pool, "Products").await, 0);
    assert!(w.h.storage.keys().is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn bulk_accepts_a_full_batch_of_ten_products_with_ten_images(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    let raw: Vec<Value> = (0..10).map(|i| slot(&format!("p{i}"), Some(json!(10)))).collect();
    let reply = form(&w, "POST", &url("/bulk"), &with_images(slots(json!(raw)), 100)).await;
    assert_eq!(reply.status.as_u16(), 201, "{}", reply.text());
    assert_eq!(reply.json()["created"], json!(10));
    assert_eq!(w.h.storage.keys().len(), 100);
}

#[sqlx::test(migrations = "./migrations")]
async fn bulk_deletes_the_uploaded_images_when_a_later_one_fails(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let mut config = common::dev_config();
    config.temp_uploads_dir = dir.path().to_string_lossy().to_string();
    let h = common::e1::Harness::with_storage(config, pool, common::MemStorage::failing_from(4));
    let admin = common::e1::seed_admin(&h.pool, "jefe@tienda.com").await;
    let customer = common::e1::seed_customer(&h.pool, "ana@tienda.com").await;
    let w = common::e3::World { h, admin, customer };
    let raw = json!([slot("a", Some(json!(3))), slot("b", Some(json!(3))), slot("c", Some(json!(1)))]);
    let parts = vec![
        slots(raw),
        tagged(1),
        tagged(2),
        tagged(3),
        tagged(4),
        tagged(5),
        tagged(6),
        tagged(7),
    ];
    let reply = form(&w, "POST", &url("/bulk"), &parts).await;
    assert_eq!(reply.status.as_u16(), 207, "{}", reply.text());
    let body = reply.json();
    assert_eq!(body["results"][1]["status"], json!("error"));
    assert_eq!(body["results"][1]["message"], json!("Error al subir la imagen"));
    assert_eq!(body["results"][2]["status"], json!("error"));
    assert_eq!(count(&w.h.pool, "Products").await, 1);
    let kept = saved_images(&w, &body, 0).await;
    assert_eq!(kept.iter().map(|u| tag_at(&w, u)).collect::<Vec<_>>(), vec![1, 2, 3]);
    assert_eq!(w.h.storage.keys().len(), 3);
}
