mod common;

use std::borrow::Cow;

use cinnamon_api::db::migrate;
use common::e5::{OrderSeed, seed_order};
use common::e8::{delivery_rows, settings_config};
use serde_json::{Value, json};
use sqlx::PgPool;

async fn migrate_until(pool: &PgPool, version: i64) {
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.migrations = Cow::Owned(
        migrator
            .migrations
            .iter()
            .filter(|m| m.version <= version)
            .cloned()
            .collect(),
    );
    migrator.run(pool).await.unwrap();
}

async fn set_banner(pool: &PgPool, config: Value) {
    sqlx::query(r#"INSERT INTO "Banner" (config) VALUES ($1)"#)
        .bind(config)
        .execute(pool)
        .await
        .unwrap();
}

async fn banner_after_migrating(pool: &PgPool, old: Option<Value>) -> Value {
    migrate_until(pool, 2).await;
    if let Some(config) = old {
        set_banner(pool, config).await;
    }
    migrate(pool).await.unwrap();
    settings_config(pool).await["banner"].clone()
}

fn default_banner() -> Value {
    json!({
        "eyebrow": "Nueva colección",
        "title_main": "Tu color,",
        "title_accent": "a tu manera.",
        "subtitle": "Labiales, bases, skincare y accesorios elegidos uno por uno.",
        "cta_label": "Ver novedades",
        "cta_href": "/categoria",
        "image": "",
        "enabled": true,
    })
}

fn old_banner(overrides: Value) -> Value {
    let mut base = json!({
        "variant": "split-grid",
        "image_source": "auto-products",
        "eyebrow": "Verano",
        "title_main": "Ropa",
        "title_accent": "de verano",
        "subtitle": "Hasta 30% off",
        "cta_label": "Ver más",
        "cta_href": "/productos",
        "product_ids": [],
        "custom_images": [],
    });
    for (key, value) in overrides.as_object().unwrap() {
        base[key] = value.clone();
    }
    base
}

async fn column(
    pool: &PgPool,
    table: &str,
    name: &str,
) -> Option<(String, String, Option<i32>, Option<i32>)> {
    sqlx::query_as(
        "SELECT data_type::text, is_nullable::text, numeric_precision, numeric_scale \
         FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = $1 AND column_name = $2",
    )
    .bind(table)
    .bind(name)
    .fetch_optional(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_database_without_banner_gets_the_initial_store(pool: PgPool) {
    assert_eq!(banner_after_migrating(&pool, None).await, default_banner());
    let config = settings_config(&pool).await;
    let mut keys: Vec<&str> = config
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort();
    assert_eq!(
        keys,
        ["announcement", "banner", "palette", "sections", "visible"]
    );
    assert_eq!(config["visible"], json!(true));
    assert_eq!(config["palette"], json!("rosa"));
    let types: Vec<&str> = config["sections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["type"].as_str().unwrap())
        .collect();
    assert_eq!(
        types,
        [
            "benefits",
            "products",
            "image_text",
            "categories",
            "products",
            "text"
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn the_texts_and_the_first_custom_image_of_the_old_banner_are_kept(pool: PgPool) {
    let old = old_banner(json!({
        "image_source": "custom",
        "custom_images": ["https://cdn.test/a.png", "https://cdn.test/b.png"],
    }));
    let banner = banner_after_migrating(&pool, Some(old.clone())).await;
    assert_eq!(
        banner,
        json!({
            "eyebrow": "Verano",
            "title_main": "Ropa",
            "title_accent": "de verano",
            "subtitle": "Hasta 30% off",
            "cta_label": "Ver más",
            "cta_href": "/productos",
            "image": "https://cdn.test/a.png",
            "enabled": true,
        })
    );
    let kept: Vec<Value> = sqlx::query_scalar(r#"SELECT config FROM "Banner""#)
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(kept, vec![old]);
}

#[sqlx::test(migrations = false)]
async fn an_old_banner_without_custom_images_becomes_text_only(pool: PgPool) {
    let old = old_banner(json!({"custom_images": ["https://cdn.test/a.png"]}));
    let banner = banner_after_migrating(&pool, Some(old)).await;
    assert_eq!(banner["image"], json!(""));
    assert_eq!(banner["title_main"], json!("Ropa"));
}

#[sqlx::test(migrations = false)]
async fn dangerous_old_links_become_the_catalog(pool: PgPool) {
    let old = old_banner(json!({"cta_href": "javascript:alert(1)"}));
    let banner = banner_after_migrating(&pool, Some(old)).await;
    assert_eq!(banner["cta_href"], json!("/categoria"));
    assert_eq!(banner["cta_label"], json!("Ver más"));
}

#[sqlx::test(migrations = false)]
async fn protocol_relative_old_links_become_the_catalog(pool: PgPool) {
    let old = old_banner(json!({"cta_href": "//evil.test/x"}));
    assert_eq!(
        banner_after_migrating(&pool, Some(old)).await["cta_href"],
        json!("/categoria")
    );
}

#[sqlx::test(migrations = false)]
async fn external_old_links_are_kept(pool: PgPool) {
    let old = old_banner(json!({"cta_href": "https://tienda.test/ofertas"}));
    assert_eq!(
        banner_after_migrating(&pool, Some(old)).await["cta_href"],
        json!("https://tienda.test/ofertas")
    );
}

#[sqlx::test(migrations = false)]
async fn old_texts_are_cut_to_the_maximums(pool: PgPool) {
    let old = old_banner(json!({
        "title_main": "t".repeat(100),
        "subtitle": "s".repeat(700),
        "cta_label": "c".repeat(60),
    }));
    let banner = banner_after_migrating(&pool, Some(old)).await;
    assert_eq!(banner["title_main"], json!("t".repeat(80)));
    assert_eq!(banner["subtitle"], json!("s".repeat(600)));
    assert_eq!(banner["cta_label"], json!("c".repeat(40)));
}

#[sqlx::test(migrations = false)]
async fn an_old_banner_without_main_title_is_replaced_by_the_initial_one(pool: PgPool) {
    let old = old_banner(json!({"title_main": "", "subtitle": "Otro"}));
    assert_eq!(
        banner_after_migrating(&pool, Some(old)).await,
        default_banner()
    );
}

#[sqlx::test(migrations = false)]
async fn an_empty_old_banner_is_replaced_by_the_initial_one(pool: PgPool) {
    assert_eq!(
        banner_after_migrating(&pool, Some(json!({}))).await,
        default_banner()
    );
}

#[sqlx::test(migrations = false)]
async fn the_initial_deliveries_are_active_and_in_order(pool: PgPool) {
    migrate(&pool).await.unwrap();
    assert_eq!(
        delivery_rows(&pool).await,
        vec![
            json!({"name": "Retiro en Candelaria", "detail": "Coordinamos el horario por mensaje", "kind": "pickup", "pricing": "free", "price": null, "free_from": null, "active": true}),
            json!({"name": "Envío en la zona", "detail": "Candelaria y alrededores", "kind": "shipping", "pricing": "arrange", "price": null, "free_from": null, "active": true}),
            json!({"name": "Envío a todo el país", "detail": "Se acuerda el costo con la tienda", "kind": "shipping", "pricing": "arrange", "price": null, "free_from": null, "active": true}),
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn migrating_twice_keeps_one_settings_row_and_three_deliveries(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let before = settings_config(&pool).await;
    migrate(&pool).await.unwrap();
    let settings: i64 = sqlx::query_scalar(r#"SELECT count(*) FROM "StoreSettings""#)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(settings, 1);
    assert_eq!(delivery_rows(&pool).await.len(), 3);
    assert_eq!(settings_config(&pool).await, before);
}

#[sqlx::test(migrations = false)]
async fn settings_hold_a_single_row_with_id_one(pool: PgPool) {
    migrate(&pool).await.unwrap();
    for sql in [
        r#"INSERT INTO "StoreSettings" (id, config) VALUES (2, '{}')"#,
        r#"INSERT INTO "StoreSettings" (id, config) VALUES (1, '{}')"#,
    ] {
        assert!(sqlx::query(sql).execute(&pool).await.is_err(), "{sql}");
    }
}

#[sqlx::test(migrations = false)]
async fn money_columns_have_two_decimals_and_ten_integer_digits(pool: PgPool) {
    migrate(&pool).await.unwrap();
    for (table, name) in [
        ("DeliveryOptions", "price"),
        ("DeliveryOptions", "free_from"),
        ("Orders", "delivery_cost"),
    ] {
        let (kind, nullable, precision, scale) = column(&pool, table, name).await.unwrap();
        assert_eq!(kind, "numeric", "{table}.{name}");
        assert_eq!(nullable, "YES", "{table}.{name}");
        assert_eq!((precision, scale), (Some(12), Some(2)), "{table}.{name}");
    }
}

#[sqlx::test(migrations = false)]
async fn orders_get_nullable_text_delivery_columns_and_old_orders_stay_null(pool: PgPool) {
    migrate_until(&pool, 2).await;
    seed_order(&pool, &OrderSeed::new("viejo", "2025-03-04T10:00:00.000Z")).await;
    migrate(&pool).await.unwrap();
    for name in ["delivery_name", "delivery_kind", "delivery_pricing"] {
        let (kind, nullable, _, _) = column(&pool, "Orders", name).await.unwrap();
        assert_eq!(
            (kind.as_str(), nullable.as_str()),
            ("text", "YES"),
            "{name}"
        );
    }
    let row: Value = sqlx::query_scalar(
        r#"SELECT json_build_object('n', delivery_name, 'k', delivery_kind, 'p', delivery_pricing,
                                    'c', delivery_cost) FROM "Orders" WHERE id = 'viejo'"#,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(row, json!({"n": null, "k": null, "p": null, "c": null}));
}

#[sqlx::test(migrations = false)]
async fn delivery_options_have_their_columns_and_the_old_banner_table_stays(pool: PgPool) {
    migrate(&pool).await.unwrap();
    for name in [
        "id",
        "name",
        "detail",
        "kind",
        "pricing",
        "price",
        "free_from",
        "active",
        "position",
    ] {
        assert!(
            column(&pool, "DeliveryOptions", name).await.is_some(),
            "{name}"
        );
    }
    assert!(column(&pool, "Banner", "config").await.is_some());
}

async fn banner_saved_before_0004(pool: &PgPool, image: &str) -> Value {
    migrate_until(pool, 3).await;
    sqlx::query(
        r#"UPDATE "StoreSettings" SET config = jsonb_set(jsonb_set(config, '{banner,image}', to_jsonb($1::text)), '{banner,title_main}', '"Propio"')"#,
    )
    .bind(image)
    .execute(pool)
    .await
    .unwrap();
    let before = settings_config(pool).await;
    migrate(pool).await.unwrap();
    let after = settings_config(pool).await;
    for key in ["visible", "palette", "announcement", "sections"] {
        assert_eq!(after[key], before[key], "{key}");
    }
    after["banner"].clone()
}

#[sqlx::test(migrations = false)]
async fn a_saved_banner_with_an_illustration_becomes_text_only(pool: PgPool) {
    let banner = banner_saved_before_0004(&pool, "scene:crema").await;
    assert_eq!(banner["image"], json!(""));
    assert_eq!(banner["enabled"], json!(true));
    assert_eq!(banner["title_main"], json!("Propio"));
    assert_eq!(banner["cta_href"], json!("/categoria"));
}

#[sqlx::test(migrations = false)]
async fn a_saved_banner_with_an_uploaded_photo_keeps_it(pool: PgPool) {
    let banner = banner_saved_before_0004(&pool, "https://cdn.test/foto.png").await;
    assert_eq!(banner["image"], json!("https://cdn.test/foto.png"));
    assert_eq!(banner["enabled"], json!(true));
}
