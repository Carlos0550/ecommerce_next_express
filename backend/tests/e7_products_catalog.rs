mod common;

use cinnamon_api::storage::Storage;
use common::e1::*;
use common::e3::World;
use common::e7::*;
use serde_json::{Value, json};
use sqlx::PgPool;

async fn public(w: &World, query: &str) -> Value {
    let reply = w.anonymous(&url(&format!("/public{query}"))).await;
    assert_eq!(reply.status.as_u16(), 200, "{query}: {}", reply.text());
    reply.json()
}

type Row = (
    &'static str,
    &'static str,
    &'static str,
    i32,
    &'static str,
    bool,
    Option<&'static str>,
);

async fn shop(w: &World) {
    let pool = &w.h.pool;
    category(
        pool,
        "cat1",
        "remeras",
        Some("/images/categories/c.png"),
        "active",
        1,
    )
    .await;
    category(pool, "cat2", "tazas", None, "inactive", 2).await;
    category(pool, "cat3", "viejas", Some(""), "deleted", 3).await;
    let rows: [Row; 7] = [
        ("a", "Remera Roja", "30.00", 5, "active", true, Some("cat1")),
        (
            "b",
            "Remeras Lisas",
            "10.00",
            2,
            "active",
            true,
            Some("cat1"),
        ),
        ("c", "Taza", "20.00", 1, "active", true, None),
        ("d", "Sin stock", "5.00", 0, "active", true, None),
        ("e", "Inactiva", "5.00", 3, "active", false, None),
        ("f", "Borrador", "5.00", 3, "draft", true, None),
        ("g", "Remer", "15.00", 4, "active", true, None),
    ];
    for (n, (id, title, price, stock, state, active, cat)) in rows.into_iter().enumerate() {
        let mut p = P::new(id, n as i32);
        p.title = title;
        p.price = price;
        p.stock = stock;
        p.state = state;
        p.is_active = active;
        p.category = cat;
        p.images = json!(["products/x.png"]);
        product(pool, p).await;
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn public_list_shows_only_sellable_products(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    shop(&w).await;
    let body = public(&w, "").await;
    assert_eq!(ids(&body["products"]), vec!["g", "c", "b", "a"]);
    assert_eq!(
        body["pagination"],
        json!({"total": 4, "page": 1, "limit": 12, "totalPages": 1, "hasNextPage": false, "hasPrevPage": false})
    );
    let a = &body["products"][3];
    assert_product_shape(a);
    assert_eq!(a["images"], json!([stored("products/x.png")]));
    assert_eq!(a["category"]["image"], json!(stored("categories/c.png")));
    assert_eq!(a["category"]["status"], json!("active"));
}

#[sqlx::test(migrations = "./migrations")]
async fn public_list_searches_sorts_and_pages(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    shop(&w).await;
    let cases = [
        ("?title=%20remeras%20", vec!["b", "a"]),
        ("?title=Rem", vec!["g", "b", "a"]),
        ("?title=ta", vec!["c"]),
        ("?title=%20%20", vec!["g", "c", "b", "a"]),
        ("?categoryId=cat1", vec!["b", "a"]),
        ("?sortBy=price", vec!["b", "g", "c", "a"]),
        ("?sortBy=price&sortOrder=desc", vec!["a", "c", "g", "b"]),
        ("?sortBy=price&sortOrder=nada", vec!["b", "g", "c", "a"]),
        ("?limit=3&page=2", vec!["a"]),
        ("?limit=x&page=x", vec!["g", "c", "b", "a"]),
    ];
    for (query, expected) in cases {
        assert_eq!(
            ids(&public(&w, query).await["products"]),
            expected,
            "{query}"
        );
    }
    let paged = public(&w, "?limit=3&page=2").await;
    assert_eq!(
        paged["pagination"],
        json!({"total": 4, "page": 2, "limit": 3, "totalPages": 2, "hasNextPage": false, "hasPrevPage": true})
    );
    assert_eq!(
        public(&w, "?limit=80").await["pagination"]["limit"],
        json!(50)
    );
    let none = public(&w, "?title=zzzz").await;
    assert_eq!(none["pagination"]["totalPages"], json!(1));
    assert_eq!(none["products"], json!([]));
    let reply = w.anonymous(&url("/public?sortBy=tags")).await;
    assert_app_error(
        &reply,
        400,
        "database_validation_error",
        "Datos inválidos para la base de datos",
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn public_product_by_id_hides_what_is_not_for_sale(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    shop(&w).await;
    let reply = w.anonymous(&url("/public/a")).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let body = reply.json();
    assert_eq!(body["ok"], json!(true));
    assert_product_shape(&body["product"]);
    assert_eq!(body["product"]["id"], json!("a"));
    assert_eq!(body["product"]["category"]["id"], json!("cat1"));
    for id in ["d", "e", "f", "nope"] {
        let reply = w.anonymous(&url(&format!("/public/{id}"))).await;
        assert_app_error(&reply, 404, "product_not_found", "Producto no encontrado");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn public_categories_are_the_active_ones(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    shop(&w).await;
    let body = public(&w, "/categories").await;
    assert_eq!(body["ok"], json!(true));
    let list = body["categories"].as_array().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["id"], json!("cat1"));
    assert_eq!(list[0]["status"], json!("active"));
    assert_eq!(list[0]["image"], json!(stored("categories/c.png")));
    assert!(is_iso_ms(&list[0]["created_at"]));
}

#[sqlx::test(migrations = "./migrations")]
async fn admin_categories_carry_numeric_status_and_their_products(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    shop(&w).await;
    let reply = w.get(&url("/categories")).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let list = reply.json()["categories"].clone();
    assert_eq!(ids(&list), vec!["cat1", "cat2", "cat3"]);
    let statuses: Vec<Value> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["status"].clone())
        .collect();
    assert_eq!(statuses, vec![json!(1), json!(2), json!(3)]);
    assert_eq!(list[1]["image"], Value::Null);
    assert_eq!(list[2]["image"], json!(""));
    let products = &list[0]["products"];
    assert_eq!(ids(products), vec!["a", "b"]);
    let mut keys: Vec<&str> = products[0]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort();
    let mut expected: Vec<&str> = PRODUCT_KEYS
        .iter()
        .copied()
        .filter(|k| *k != "category")
        .collect();
    expected.sort();
    assert_eq!(keys, expected);
    assert_eq!(products[0]["images"], json!(["products/x.png"]));
    assert_eq!(list[1]["products"], json!([]));
}

#[sqlx::test(migrations = "./migrations")]
async fn create_category_normalizes_the_title_and_stores_the_image(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    let reply = form(
        &w,
        "POST",
        &url("/categories"),
        &[text("title", "  Remeras "), image("image")],
    )
    .await;
    assert_eq!(reply.status.as_u16(), 201, "{}", reply.text());
    assert_eq!(reply.json(), json!({"ok": true}));
    let id = category_id(&w.h.pool, "remeras").await;
    let keys = w.h.storage.keys();
    assert_eq!(keys.len(), 1);
    assert!(keys[0].starts_with("categories/category-"), "{keys:?}");
    assert_eq!(
        category_row(&w.h.pool, &id).await.unwrap(),
        json!({"title": "remeras", "image": stored(&keys[0]), "status": "active", "deleted": false})
    );
    let again = w
        .send_json("POST", &url("/categories"), &json!({"title": "REMERAS"}))
        .await;
    assert_app_error(&again, 409, "category_exists", "Esta categoría ya existe");
    let plain = w
        .send_json("POST", &url("/categories"), &json!({"title": "Tazas"}))
        .await;
    assert_eq!(plain.status.as_u16(), 201);
    let tazas = category_id(&w.h.pool, "tazas").await;
    assert_eq!(
        category_row(&w.h.pool, &tazas).await.unwrap()["image"],
        json!("")
    );
    for body in [json!({}), json!({"title": ""})] {
        assert_missing(
            &w.send_json("POST", &url("/categories"), &body).await,
            &["title"],
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn create_category_survives_a_storage_failure_without_image(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_failing(pool, dir.path()).await;
    let reply = form(
        &w,
        "POST",
        &url("/categories"),
        &[text("title", "Gorras"), image("image")],
    )
    .await;
    assert_eq!(reply.status.as_u16(), 201, "{}", reply.text());
    let id = category_id(&w.h.pool, "gorras").await;
    assert_eq!(
        category_row(&w.h.pool, &id).await.unwrap()["image"],
        json!("")
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn category_uploads_get_the_multer_errors(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    category(&w.h.pool, "cat1", "remeras", None, "active", 1).await;
    for (method, path) in [
        ("POST", url("/categories")),
        ("PUT", url("/categories/cat1")),
    ] {
        let reply = form(
            &w,
            method,
            &path,
            &[
                text("title", "x"),
                file("image", "a.txt", "text/plain", b"x".to_vec()),
            ],
        )
        .await;
        assert_eq!(reply.status.as_u16(), 400, "{}", reply.text());
        assert_eq!(
            reply.json(),
            json!({"error": "Formato inválido", "message": "Solo se permiten archivos de imagen"})
        );
        let reply = form(
            &w,
            method,
            &path,
            &[text("title", "x"), image("image"), image("image")],
        )
        .await;
        assert_eq!(
            reply.json(),
            json!({"error": "Error al subir imagen", "message": "Unexpected field"})
        );
        let reply = form(
            &w,
            method,
            &path,
            &[
                text("title", "x"),
                file("image", "a.png", "image/png", b"nada".to_vec()),
            ],
        )
        .await;
        assert_eq!(reply.status.as_u16(), 400);
        assert_eq!(reply.json()["error"], json!("invalid_file_type"));
    }
    assert_eq!(count(&w.h.pool, "Categories").await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn update_category_replaces_the_image_after_saving(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    w.h.storage
        .put("categories/vieja.png", png(), "image/png")
        .await
        .unwrap();
    category(
        &w.h.pool,
        "cat1",
        "remeras",
        Some(&stored("categories/vieja.png")),
        "active",
        1,
    )
    .await;
    category(&w.h.pool, "cat2", "tazas", None, "active", 2).await;
    let reply = form(
        &w,
        "PUT",
        &url("/categories/cat1"),
        &[text("title", " Camisas "), image("image")],
    )
    .await;
    assert_ok(&reply);
    let keys = w.h.storage.keys();
    assert_eq!(keys.len(), 1);
    assert!(keys[0].starts_with("categories/category-"), "{keys:?}");
    assert_eq!(
        category_row(&w.h.pool, "cat1").await.unwrap(),
        json!({"title": "camisas", "image": stored(&keys[0]), "status": "active", "deleted": false})
    );
    assert_ok(
        &w.send_json(
            "PUT",
            &url("/categories/cat1"),
            &json!({"title": "Remeras"}),
        )
        .await,
    );
    assert_eq!(
        category_row(&w.h.pool, "cat1").await.unwrap()["image"],
        json!(stored(&keys[0]))
    );
    let taken = w
        .send_json("PUT", &url("/categories/cat1"), &json!({"title": "TAZAS"}))
        .await;
    assert_app_error(
        &taken,
        409,
        "category_title_taken",
        "Ya existe una categoría con este título",
    );
    let missing = w
        .send_json("PUT", &url("/categories/nope"), &json!({"title": "x"}))
        .await;
    assert_app_error(
        &missing,
        404,
        "category_not_found",
        "Categoría no encontrada",
    );
    assert_missing(
        &w.send_json("PUT", &url("/categories/cat1"), &json!({}))
            .await,
        &["title"],
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn update_category_keeps_the_old_image_when_the_upload_fails(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_failing(pool, dir.path()).await;
    category(
        &w.h.pool,
        "cat1",
        "remeras",
        Some(&stored("categories/vieja.png")),
        "active",
        1,
    )
    .await;
    let reply = form(
        &w,
        "PUT",
        &url("/categories/cat1"),
        &[text("title", "nueva"), image("image")],
    )
    .await;
    assert_app_error(
        &reply,
        500,
        "image_upload_failed",
        "Error al subir la imagen",
    );
    assert_eq!(
        category_row(&w.h.pool, "cat1").await.unwrap(),
        json!({"title": "remeras", "image": stored("categories/vieja.png"), "status": "active", "deleted": false})
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn category_status_maps_numbers_to_states(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    category(&w.h.pool, "cat1", "remeras", None, "active", 1).await;
    for (raw, status, deleted) in [
        ("3", "deleted", true),
        ("2", "inactive", false),
        ("1abc", "active", false),
    ] {
        assert_ok(
            &w.h.authed(
                "PATCH",
                &url(&format!("/categories/status/cat1/{raw}")),
                &w.admin.token,
            )
            .await,
        );
        let saved = category_row(&w.h.pool, "cat1").await.unwrap();
        assert_eq!(
            (saved["status"].clone(), saved["deleted"].clone()),
            (json!(status), json!(deleted)),
            "{raw}"
        );
    }
    for raw in ["0", "4", "x"] {
        let reply =
            w.h.authed(
                "PATCH",
                &url(&format!("/categories/status/cat1/{raw}")),
                &w.admin.token,
            )
            .await;
        assert_invalid_payload(
            &reply,
            json!({"field": "status", "reason": "must be 1, 2 or 3"}),
        );
    }
    let reply =
        w.h.authed("PATCH", &url("/categories/status/nope/1"), &w.admin.token)
            .await;
    assert_app_error(&reply, 404, "not_found", "Recurso no encontrado");
}
