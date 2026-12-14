mod common;

use cinnamon_api::storage::Storage;
use common::e1::*;
use common::e3::World;
use common::e7::*;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;

fn created_keys() -> Vec<&'static str> {
    let mut keys: Vec<&str> = PRODUCT_KEYS
        .iter()
        .copied()
        .filter(|k| *k != "category")
        .collect();
    keys.sort();
    keys
}

fn keys(value: &Value) -> Vec<&str> {
    let mut keys: Vec<&str> = value
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort();
    keys
}

fn only_key(w: &World) -> String {
    let keys = w.h.storage.keys();
    assert_eq!(keys.len(), 1, "{keys:?}");
    keys[0].clone()
}

#[sqlx::test(migrations = "./migrations")]
async fn save_product_from_a_form_uploads_the_image_and_derives_the_state(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    category(&w.h.pool, "cat1", "remeras", None, "active", 1).await;
    let mut parts = fields(" Remera lisa ", "1500.5", "0");
    parts.push(text("category_id", "cat1"));
    parts.push(text("description", "ignorada"));
    parts.push(image("productImages"));
    let reply = form(&w, "POST", &url("/save-product"), &parts).await;
    assert_eq!(reply.status.as_u16(), 201, "{}", reply.text());
    let body = reply.json();
    assert_eq!(keys(&body), vec!["ok", "product"]);
    assert_eq!(body["ok"], json!(true));
    let product = &body["product"];
    assert_eq!(keys(product), created_keys());
    let key = only_key(&w);
    assert!(key.starts_with("products/product-"), "{key}");
    assert_eq!(
        w.h.storage.get(&key).unwrap(),
        (png(), "image/png".to_string())
    );
    assert_eq!(product["title"], json!("Remera lisa"));
    assert_eq!(product["price"], json!("1500.5"));
    assert_eq!(product["stock"], json!(0));
    assert_eq!(product["state"], json!("out_stock"));
    assert_eq!(product["categoryId"], json!("cat1"));
    assert_eq!(product["images"], json!([stored(&key)]));
    assert_eq!(product["options"], json!([]));
    assert_eq!(product["is_active"], json!(true));
    assert_eq!(product["deleted_at"], Value::Null);
    assert!(is_iso_ms(&product["created_at"]));
    let saved = row(&w.h.pool, product["id"].as_str().unwrap())
        .await
        .unwrap();
    assert_eq!(saved["description"], json!(""));
    assert_eq!(saved["tags"], json!([]));
    assert_eq!(saved["options"], json!([]));
    assert_eq!(temp_files(dir.path()), Vec::<String>::new());
}

#[sqlx::test(migrations = "./migrations")]
async fn save_product_accepts_json_numbers_without_image(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    let reply = w
        .send_json(
            "POST",
            &url("/save-product"),
            &json!({"title": "Taza", "price": 99.99, "stock": 3}),
        )
        .await;
    assert_eq!(reply.status.as_u16(), 201, "{}", reply.text());
    let product = &reply.json()["product"];
    assert_eq!(product["state"], json!("active"));
    assert_eq!(product["price"], json!("99.99"));
    assert_eq!(product["stock"], json!(3));
    assert_eq!(product["images"], json!([]));
    assert_eq!(product["categoryId"], Value::Null);
    assert!(w.h.storage.keys().is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn save_product_validates_title_price_and_stock_in_order(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    let price_reason = json!({"field": "price", "reason": "must be >= 0"});
    let stock_reason = json!({"field": "stock", "reason": "must be integer >= 0"});
    let cases: Vec<(Value, Result<&str, Value>)> = vec![
        (json!({"price": 1, "stock": 1}), Ok("title")),
        (json!({"title": "   ", "price": 1, "stock": 1}), Ok("title")),
        (json!({"title": 5, "price": 1, "stock": 1}), Ok("title")),
        (json!({"title": "A", "stock": 1}), Ok("price")),
        (json!({"title": "A", "price": "", "stock": 1}), Ok("price")),
        (
            json!({"title": "A", "price": null, "stock": 1}),
            Ok("price"),
        ),
        (
            json!({"title": "A", "price": "abc", "stock": 1}),
            Err(price_reason.clone()),
        ),
        (
            json!({"title": "A", "price": -1}),
            Err(price_reason.clone()),
        ),
        (json!({"title": "A", "price": "1"}), Ok("stock")),
        (
            json!({"title": "A", "price": "1", "stock": ""}),
            Ok("stock"),
        ),
        (
            json!({"title": "A", "price": "1", "stock": 1.5}),
            Err(stock_reason.clone()),
        ),
        (
            json!({"title": "A", "price": "1", "stock": "-2"}),
            Err(stock_reason.clone()),
        ),
        (
            json!({"title": "A", "price": "1", "stock": "x"}),
            Err(stock_reason.clone()),
        ),
    ];
    for (body, expected) in cases {
        let reply = w.send_json("POST", &url("/save-product"), &body).await;
        match expected {
            Ok(field) => assert_missing(&reply, &[field]),
            Err(details) => assert_invalid_payload(&reply, details),
        }
    }
    let lenient = w
        .send_json(
            "POST",
            &url("/save-product"),
            &json!({"title": "A", "price": "12.5abc", "stock": "2.9"}),
        )
        .await;
    assert_eq!(lenient.status.as_u16(), 201, "{}", lenient.text());
    assert_eq!(lenient.json()["product"]["price"], json!("12.5"));
    assert_eq!(lenient.json()["product"]["stock"], json!(2));
    assert_eq!(count(&w.h.pool, "Products").await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn save_product_with_an_unknown_category_leaves_nothing_behind(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    let mut parts = fields("Gorra", "10", "1");
    parts.push(text("category_id", "nope"));
    parts.push(image("productImages"));
    let reply = form(&w, "POST", &url("/save-product"), &parts).await;
    assert_app_error(&reply, 404, "not_found", "Recurso no encontrado");
    assert_eq!(count(&w.h.pool, "Products").await, 0);
    assert!(w.h.storage.keys().is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn save_product_fails_with_500_when_the_storage_is_down(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_failing(pool, dir.path()).await;
    let mut parts = fields("Gorra", "10", "1");
    parts.push(image("productImages"));
    let reply = form(&w, "POST", &url("/save-product"), &parts).await;
    assert_app_error(
        &reply,
        500,
        "image_upload_failed",
        "Error al subir la imagen",
    );
    assert_eq!(count(&w.h.pool, "Products").await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn uploads_are_checked_like_multer_on_product_routes(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    product(&w.h.pool, P::new("p1", 1)).await;
    for (method, path) in [("POST", url("/save-product")), ("PUT", url("/p1"))] {
        let mut two = fields("A", "1", "1");
        two.push(image("productImages"));
        two.push(image("productImages"));
        let reply = form(&w, method, &path, &two).await;
        assert_eq!(reply.status.as_u16(), 400);
        assert_eq!(
            reply.json(),
            json!({"error": "Error al subir imagen", "message": "Unexpected field"})
        );

        let mut text_file = fields("A", "1", "1");
        text_file.push(file(
            "productImages",
            "a.txt",
            "text/plain",
            b"hola".to_vec(),
        ));
        let reply = form(&w, method, &path, &text_file).await;
        assert_eq!(reply.status.as_u16(), 400);
        assert_eq!(
            reply.json(),
            json!({"error": "Formato inválido", "message": "Solo se permiten archivos de imagen"})
        );

        let mut fake = fields("A", "1", "1");
        fake.push(file(
            "productImages",
            "a.png",
            "image/png",
            b"no es png".to_vec(),
        ));
        let reply = form(&w, method, &path, &fake).await;
        assert_eq!(reply.status.as_u16(), 400);
        assert_eq!(
            reply.json(),
            json!({"ok": false, "error": "invalid_file_type",
                   "message": "El contenido del archivo no coincide con un formato de imagen permitido"})
        );
    }
    assert_eq!(count(&w.h.pool, "Products").await, 1);
    assert!(w.h.storage.keys().is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn update_keeps_images_and_category_when_not_sent(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    category(&w.h.pool, "cat1", "remeras", None, "active", 1).await;
    let mut p = P::new("p1", 1);
    p.category = Some("cat1");
    p.images = json!([stored("products/vieja.png")]);
    p.state = "inactive";
    product(&w.h.pool, p).await;
    let mut parts = fields("Nuevo", "20", "0");
    parts.push(text("description", "no se guarda"));
    parts.push(image("productImages"));
    let reply = form(&w, "PUT", &url("/p1"), &parts).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let key = only_key(&w);
    assert_eq!(
        reply.json(),
        json!({"ok": true, "images": [stored("products/vieja.png"), stored(&key)]})
    );
    let saved = row(&w.h.pool, "p1").await.unwrap();
    assert_eq!(saved["title"], json!("Nuevo"));
    assert_eq!(saved["price"], json!("20"));
    assert_eq!(saved["stock"], json!(0));
    assert_eq!(saved["state"], json!("out_stock"));
    assert_eq!(saved["categoryId"], json!("cat1"));
    assert_eq!(saved["description"], json!("descripción guardada"));
    assert_eq!(saved["tags"], json!(["etiqueta"]));
    assert_eq!(
        saved["options"],
        json!([{"name": "Talle", "values": ["S"]}])
    );
    assert_eq!(temp_files(dir.path()), Vec::<String>::new());
}

#[sqlx::test(migrations = "./migrations")]
async fn update_with_image_lists_replaces_and_deletes_only_bucket_images(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    for key in ["products/a.png", "products/b.png"] {
        w.h.storage.put(key, png(), "image/png").await.unwrap();
    }
    let mut p = P::new("p1", 1);
    p.images = json!([stored("products/a.png"), stored("products/b.png")]);
    product(&w.h.pool, p).await;
    let mut parts = fields("A", "1", "4");
    parts.push(text(
        "existingImageUrls",
        &json!([stored("products/a.png")]).to_string(),
    ));
    parts.push(text(
        "deletedImageUrls",
        &json!([
            "http://minio.viejo:9000/images/products/b.png",
            "http://otro.host/products/a.png"
        ])
        .to_string(),
    ));
    parts.push(text("state", "draft"));
    let reply = form(&w, "PUT", &url("/p1"), &parts).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert_eq!(
        reply.json(),
        json!({"ok": true, "images": [stored("products/a.png")]})
    );
    assert_eq!(w.h.storage.keys(), vec!["products/a.png".to_string()]);
    let saved = row(&w.h.pool, "p1").await.unwrap();
    assert_eq!(saved["images"], json!([stored("products/a.png")]));
    assert_eq!(saved["state"], json!("draft"));

    let reply = w
        .send_json(
            "PUT",
            &url("/p1"),
            &json!({"title": "A", "price": 1, "stock": 4, "existing_image_urls": [], "category_id": null}),
        )
        .await;
    assert_eq!(
        reply.json(),
        json!({"ok": true, "images": []}),
        "{}",
        reply.text()
    );
    assert_eq!(
        row(&w.h.pool, "p1").await.unwrap()["state"],
        json!("active")
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn update_rejects_bad_image_json_and_bad_states(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    product(&w.h.pool, P::new("p1", 1)).await;
    for field in [
        "existingImageUrls",
        "deletedImageUrls",
        "existing_image_urls",
        "deleted_image_urls",
    ] {
        let mut parts = fields("A", "1", "1");
        parts.push(text(field, "[no es json"));
        let reply = form(&w, "PUT", &url("/p1"), &parts).await;
        assert_invalid_payload(&reply, json!({"field": field, "reason": "invalid json"}));
    }
    let reply = w
        .send_json(
            "PUT",
            &url("/p1"),
            &json!({"title": "A", "price": 1, "stock": 1, "state": "vendido"}),
        )
        .await;
    assert_app_error(
        &reply,
        400,
        "database_validation_error",
        "Datos inválidos para la base de datos",
    );
    let reply = w
        .send_json(
            "PUT",
            &url("/p1"),
            &json!({"title": "A", "price": 1, "stock": 1, "category_id": "nope"}),
        )
        .await;
    assert_app_error(&reply, 404, "not_found", "Recurso no encontrado");
    let reply = w
        .send_json("PUT", &url("/p1"), &json!({"price": 1, "stock": 1}))
        .await;
    assert_missing(&reply, &["title"]);
    let reply = w
        .send_json(
            "PUT",
            &url("/p1"),
            &json!({"title": "A", "price": -3, "stock": 1}),
        )
        .await;
    assert_invalid_payload(&reply, json!({"field": "price", "reason": "must be >= 0"}));
    assert_eq!(row(&w.h.pool, "p1").await.unwrap()["title"], json!("p1"));
}

#[sqlx::test(migrations = "./migrations")]
async fn update_category_can_be_changed_or_removed(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    category(&w.h.pool, "cat1", "remeras", None, "active", 1).await;
    category(&w.h.pool, "cat2", "tazas", None, "active", 2).await;
    let mut p = P::new("p1", 1);
    p.category = Some("cat1");
    product(&w.h.pool, p).await;
    let body = json!({"title": "A", "price": 1, "stock": 1, "category_id": "cat2"});
    assert_eq!(
        w.send_json("PUT", &url("/p1"), &body).await.status.as_u16(),
        200
    );
    assert_eq!(
        row(&w.h.pool, "p1").await.unwrap()["categoryId"],
        json!("cat2")
    );
    let body = json!({"title": "A", "price": 1, "stock": 1, "category_id": ""});
    assert_eq!(
        w.send_json("PUT", &url("/p1"), &body).await.status.as_u16(),
        200
    );
    assert_eq!(
        row(&w.h.pool, "p1").await.unwrap()["categoryId"],
        Value::Null
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn deleted_products_cannot_be_edited_or_revived(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    let mut p = P::new("p1", 1);
    p.state = "deleted";
    product(&w.h.pool, p).await;
    let body = json!({"title": "A", "price": 1, "stock": 1, "state": "active"});
    let replies = [
        w.send_json("PUT", &url("/p1"), &body).await,
        w.h.authed("PATCH", &url("/status/p1/active"), &w.admin.token)
            .await,
        w.h.authed("PATCH", &url("/stock/p1/5"), &w.admin.token)
            .await,
        w.delete(&url("/p1")).await,
    ];
    for reply in &replies {
        assert_app_error(
            reply,
            400,
            "already_deleted",
            "El producto ya fue eliminado",
        );
    }
    let saved = row(&w.h.pool, "p1").await.unwrap();
    assert_eq!(saved["state"], json!("deleted"));
    assert_eq!(saved["stock"], json!(5));
    for reply in [
        w.send_json("PUT", &url("/nope"), &body).await,
        w.h.authed("PATCH", &url("/status/nope/active"), &w.admin.token)
            .await,
        w.h.authed("PATCH", &url("/stock/nope/5"), &w.admin.token)
            .await,
        w.delete(&url("/nope")).await,
    ] {
        assert_app_error(&reply, 404, "product_not_found", "Producto no encontrado");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn delete_and_status_deleted_stamp_deleted_at(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    product(&w.h.pool, P::new("p1", 1)).await;
    product(&w.h.pool, P::new("p2", 2)).await;
    assert_ok(&w.delete(&url("/p1")).await);
    assert_ok(
        &w.h.authed("PATCH", &url("/status/p2/deleted"), &w.admin.token)
            .await,
    );
    for id in ["p1", "p2"] {
        let saved = row(&w.h.pool, id).await.unwrap();
        assert_eq!(saved["state"], json!("deleted"));
        assert_eq!(saved["deleted_recent"], json!(true), "{id}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn status_changes_only_to_known_states(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    product(&w.h.pool, P::new("p1", 1)).await;
    let reply =
        w.h.authed("PATCH", &url("/status/p1/vendido"), &w.admin.token)
            .await;
    assert_invalid_payload(&reply, json!({"field": "state", "reason": STATE_REASON}));
    for state in ["inactive", "draft", "out_stock", "active"] {
        assert_ok(
            &w.h.authed(
                "PATCH",
                &url(&format!("/status/p1/{state}")),
                &w.admin.token,
            )
            .await,
        );
        let saved = row(&w.h.pool, "p1").await.unwrap();
        assert_eq!(saved["state"], json!(state));
        assert_eq!(saved["deleted_at"], json!(false));
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn stock_is_parsed_like_parse_int_and_sets_the_state(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    let mut p = P::new("p1", 1);
    p.state = "inactive";
    product(&w.h.pool, p).await;
    for raw in ["abc", "-1", "x5"] {
        let reply =
            w.h.authed("PATCH", &url(&format!("/stock/p1/{raw}")), &w.admin.token)
                .await;
        assert_app_error(&reply, 400, "invalid_stock", "Cantidad de stock inválida");
    }
    let reply =
        w.h.authed("PATCH", &url("/stock/nope/abc"), &w.admin.token)
            .await;
    assert_app_error(&reply, 400, "invalid_stock", "Cantidad de stock inválida");
    for (raw, stock, state) in [
        ("7", 7, "active"),
        ("0", 0, "out_stock"),
        ("3.9", 3, "active"),
        ("12abc", 12, "active"),
    ] {
        let reply =
            w.h.authed("PATCH", &url(&format!("/stock/p1/{raw}")), &w.admin.token)
                .await;
        assert_eq!(reply.status.as_u16(), 200, "{raw}: {}", reply.text());
        assert_eq!(
            reply.json(),
            json!({"ok": true, "stock": stock, "state": state})
        );
        let saved = row(&w.h.pool, "p1").await.unwrap();
        assert_eq!(
            (saved["stock"].clone(), saved["state"].clone()),
            (json!(stock), json!(state))
        );
    }
}

async fn listing(w: &World, query: &str) -> Value {
    let reply = w.get(&url(&format!("/{query}"))).await;
    assert_eq!(reply.status.as_u16(), 200, "{query}: {}", reply.text());
    reply.json()
}

async fn catalog(w: &World) {
    let pool = &w.h.pool;
    category(
        pool,
        "cat1",
        "remeras",
        Some("categories/c.png"),
        "inactive",
        1,
    )
    .await;
    let mut a = P::new("a", 1);
    a.title = "Remera Roja";
    a.price = "30.00";
    a.category = Some("cat1");
    a.images = json!([
        "http://minio.viejo:9000/images/products/a.png",
        "products/b.png",
        7
    ]);
    product(pool, a).await;
    let mut b = P::new("b", 2);
    b.title = "Taza";
    b.price = "10.00";
    b.is_active = false;
    product(pool, b).await;
    let mut c = P::new("c", 3);
    c.title = "remera azul";
    c.price = "20.00";
    c.state = "deleted";
    product(pool, c).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn admin_list_includes_everything_with_rewritten_urls(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    catalog(&w).await;
    let body = listing(&w, "?page=1&limit=10").await;
    assert_eq!(keys(&body), vec!["ok", "pagination", "products"]);
    assert_eq!(ids(&body["products"]), vec!["c", "b", "a"]);
    assert_eq!(
        body["pagination"],
        json!({"total": 3, "page": 1, "limit": 10, "totalPages": 1, "hasNextPage": false, "hasPrevPage": false})
    );
    let a = &body["products"][2];
    assert_product_shape(a);
    assert_eq!(a["price"], json!("30"));
    assert_eq!(
        a["images"],
        json!([stored("products/a.png"), stored("products/b.png"), 7])
    );
    assert_eq!(a["options"], json!([{"name": "Talle", "values": ["S"]}]));
    let category = &a["category"];
    let mut category_keys = CATEGORY_KEYS.to_vec();
    category_keys.sort();
    assert_eq!(keys(category), category_keys);
    assert_eq!(category["status"], json!("inactive"));
    assert_eq!(category["image"], json!(stored("categories/c.png")));
    assert_eq!(body["products"][0]["category"], Value::Null);
}

#[sqlx::test(migrations = "./migrations")]
async fn admin_list_filters_sorts_and_pages(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    catalog(&w).await;
    let cases = [
        ("?page=1&limit=10&title=REMERA", vec!["c", "a"]),
        ("?page=1&limit=10&categoryId=cat1", vec!["a"]),
        ("?page=1&limit=10&isActive=false", vec!["b"]),
        ("?page=1&limit=10&state=deleted", vec!["c"]),
        ("?page=1&limit=10&sortBy=price", vec!["b", "c", "a"]),
        (
            "?page=1&limit=10&sortBy=price&sortOrder=desc",
            vec!["a", "c", "b"],
        ),
        (
            "?page=1&limit=10&sortBy=price&sortOrder=raro",
            vec!["b", "c", "a"],
        ),
        (
            "?page=1&limit=10&sortBy=created_at&sortOrder=asc",
            vec!["a", "b", "c"],
        ),
        ("?page=2&limit=2", vec!["a"]),
        ("?page=abc&limit=2", vec!["c", "b"]),
    ];
    for (query, expected) in cases {
        assert_eq!(
            ids(&listing(&w, query).await["products"]),
            expected,
            "{query}"
        );
    }
    let paged = listing(&w, "?page=2&limit=2").await;
    assert_eq!(
        paged["pagination"],
        json!({"total": 3, "page": 2, "limit": 2, "totalPages": 2, "hasNextPage": false, "hasPrevPage": true})
    );
    assert_eq!(
        listing(&w, "?page=1&limit=500").await["pagination"]["limit"],
        json!(100)
    );
    assert_eq!(
        listing(&w, "?page=1&limit=0").await["pagination"]["limit"],
        json!(10)
    );
    let empty = listing(&w, "?page=1&limit=5&title=zzz").await;
    assert_eq!(empty["pagination"]["totalPages"], json!(0));
}

#[sqlx::test(migrations = "./migrations")]
async fn admin_list_rejects_bad_queries(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    for query in ["", "?page=1", "?limit=1", "?page=&limit=1"] {
        assert_missing(&w.get(&url(&format!("/{query}"))).await, &["page", "limit"]);
    }
    for (query, details) in [
        (
            "?page=1&limit=1&title=",
            json!({"field": "title", "reason": "empty string"}),
        ),
        (
            "?page=1&limit=1&categoryId=",
            json!({"field": "categoryId", "reason": "empty string"}),
        ),
        (
            "?page=1&limit=1&isActive=si",
            json!({"field": "isActive", "reason": "must be true or false"}),
        ),
    ] {
        assert_invalid_payload(&w.get(&url(&format!("/{query}"))).await, details);
    }
    for query in [
        "?page=1&limit=1&state=vendido",
        "?page=1&limit=1&sortBy=nope",
        "?page=1&limit=1&sortBy=images",
        "?page=1&limit=1&sortBy=category",
    ] {
        let reply = w.get(&url(&format!("/{query}"))).await;
        assert_app_error(
            &reply,
            400,
            "database_validation_error",
            "Datos inválidos para la base de datos",
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn every_admin_route_requires_an_admin(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    let routes = [
        ("GET", "/?page=1&limit=1"),
        ("POST", "/save-product"),
        ("POST", "/bulk"),
        ("PUT", "/p1"),
        ("DELETE", "/p1"),
        ("PATCH", "/status/p1/active"),
        ("PATCH", "/stock/p1/1"),
        ("GET", "/categories"),
        ("POST", "/categories"),
        ("PUT", "/categories/c1"),
        ("PATCH", "/categories/status/c1/1"),
        ("GET", "/drafts"),
        ("GET", "/draft/t1"),
        ("GET", "/draft/t1/image"),
        ("DELETE", "/draft/t1"),
    ];
    for (method, path) in routes {
        let anonymous = w.h.send(Rq::new(method, &url(path))).await;
        assert_auth_error(&anonymous, 401, "missing_bearer_token");
        let customer = w.h.authed(method, &url(path), &w.customer.token).await;
        assert_auth_error(&customer, 403, "forbidden");
    }
    let ai =
        w.h.authed("POST", &url("/ai/enhance/p1"), &w.admin.token)
            .await;
    assert_eq!(ai.status.as_u16(), 404);
}
