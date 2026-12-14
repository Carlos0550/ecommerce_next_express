mod common;

use common::e3::*;
use serde_json::{Value, json};
use sqlx::PgPool;

async fn created_banner(w: &World, banner: Value) -> Value {
    let body = with(biz_body(), "banner_config", banner.clone());
    let reply = w.send_json("POST", "/api/business", &body).await;
    assert_eq!(reply.status.as_u16(), 201, "{banner}: {}", reply.text());
    let stored = reply.json()["banner_config"].clone();
    let id = reply.json()["id"].as_str().unwrap().to_string();
    assert_eq!(
        snapshot(&w.h.pool, &id).await.unwrap()["banner_config"],
        stored,
        "{banner}"
    );
    stored
}

fn text(n: usize) -> String {
    "x".repeat(n)
}

#[sqlx::test(migrations = "./migrations")]
async fn a_banner_that_is_not_an_object_is_stored_as_null(pool: PgPool) {
    let w = world(pool).await;
    for raw in [
        json!("texto"),
        json!(5),
        json!(true),
        json!(false),
        Value::Null,
    ] {
        assert_eq!(created_banner(&w, raw.clone()).await, Value::Null, "{raw}");
    }
    let absent = w.send_json("POST", "/api/business", &biz_body()).await;
    assert_eq!(absent.json()["banner_config"], Value::Null);
}

#[sqlx::test(migrations = "./migrations")]
async fn an_empty_banner_gets_every_default(pool: PgPool) {
    let w = world(pool).await;
    assert_eq!(created_banner(&w, json!({})).await, default_banner());
}

#[sqlx::test(migrations = "./migrations")]
async fn only_the_known_keys_survive(pool: PgPool) {
    let w = world(pool).await;
    let stored = created_banner(
        &w,
        json!({"variant": "none", "foo": "bar", "background": "#fff", "nested": {"a": 1}}),
    )
    .await;
    assert_eq!(stored, banner_with(json!({"variant": "none"})));
    assert_eq!(
        keys_of(&stored),
        sorted(&[
            "variant",
            "image_source",
            "eyebrow",
            "title_main",
            "title_accent",
            "subtitle",
            "cta_label",
            "cta_href",
            "product_ids",
            "custom_images",
        ])
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn variant_keeps_the_known_values_and_falls_back_to_split_grid(pool: PgPool) {
    let w = world(pool).await;
    for valid in ["none", "split-grid", "split-single", "centered", "overlay"] {
        let stored = created_banner(&w, json!({"variant": valid})).await;
        assert_eq!(stored["variant"], json!(valid));
    }
    for invalid in [
        json!("wide"),
        json!(""),
        json!(5),
        Value::Null,
        json!("Overlay"),
        json!("none "),
        json!(["none"]),
    ] {
        let stored = created_banner(&w, json!({"variant": invalid.clone()})).await;
        assert_eq!(stored["variant"], json!("split-grid"), "{invalid}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn image_source_keeps_the_known_values_and_falls_back_to_auto_products(pool: PgPool) {
    let w = world(pool).await;
    for valid in ["auto-products", "products", "custom"] {
        let stored = created_banner(&w, json!({"image_source": valid})).await;
        assert_eq!(stored["image_source"], json!(valid));
    }
    for invalid in [
        json!("manual"),
        json!(""),
        json!(1),
        Value::Null,
        json!("Custom"),
        json!("auto_products"),
    ] {
        let stored = created_banner(&w, json!({"image_source": invalid.clone()})).await;
        assert_eq!(stored["image_source"], json!("auto-products"), "{invalid}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn text_fields_are_cut_to_their_limit_and_non_strings_become_empty(pool: PgPool) {
    let w = world(pool).await;
    let limits = [
        ("eyebrow", 80),
        ("title_main", 80),
        ("title_accent", 80),
        ("subtitle", 280),
        ("cta_label", 40),
        ("cta_href", 240),
    ];
    for (field, limit) in limits {
        for (sent, expected) in [
            (0, 0),
            (1, 1),
            (limit - 1, limit - 1),
            (limit, limit),
            (limit + 1, limit),
            (limit * 2, limit),
        ] {
            let stored = created_banner(&w, json!({ field: text(sent) })).await;
            assert_eq!(stored[field], json!(text(expected)), "{field} {sent}");
        }
        for not_text in [
            json!(5),
            Value::Null,
            json!(true),
            json!(["a"]),
            json!({"a": 1}),
        ] {
            let stored = created_banner(&w, json!({ field: not_text.clone() })).await;
            assert_eq!(stored[field], json!(""), "{field} {not_text}");
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn text_fields_keep_their_content_without_trimming(pool: PgPool) {
    let w = world(pool).await;
    let stored = created_banner(
        &w,
        json!({"eyebrow": "  Nuevo ", "title_main": "Hola", "cta_href": "/productos?x=1"}),
    )
    .await;
    assert_eq!(
        stored,
        banner_with(
            json!({"eyebrow": "  Nuevo ", "title_main": "Hola", "cta_href": "/productos?x=1"})
        )
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn custom_images_keeps_at_most_eight_and_non_arrays_become_empty(pool: PgPool) {
    let w = world(pool).await;
    let many: Vec<String> = (1..=10).map(|n| format!("img{n}.png")).collect();
    for count in [0usize, 1, 7, 8, 9, 10] {
        let sent: Vec<String> = many.iter().take(count).cloned().collect();
        let expected: Vec<String> = sent.iter().take(8).cloned().collect();
        let stored = created_banner(&w, json!({"custom_images": sent})).await;
        assert_eq!(stored["custom_images"], json!(expected), "{count}");
    }
    for not_array in [
        json!("a.png"),
        json!(5),
        Value::Null,
        json!({"0": "a.png"}),
        json!(true),
    ] {
        let stored = created_banner(&w, json!({"custom_images": not_array.clone()})).await;
        assert_eq!(stored["custom_images"], json!([]), "{not_array}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn product_ids_keep_non_empty_strings_trimmed_and_drop_everything_else(pool: PgPool) {
    let w = world(pool).await;
    let cuid_a = "cm1abc0def1ghi2jkl3mno4pq";
    let cuid_b = "cm5rst6uvw7xyz8abc9def0gh";
    let cases: Vec<(Value, Value)> = vec![
        (json!([]), json!([])),
        (json!([cuid_a, cuid_b]), json!([cuid_a, cuid_b])),
        (json!(["p1"]), json!(["p1"])),
        (json!(["  p1 ", "p2\n"]), json!(["p1", "p2"])),
        (
            json!(["a", "", "   ", 5, null, true, {"x": 1}, ["z"], 1.5, "b"]),
            json!(["a", "b"]),
        ),
        (json!([1, 2, 3]), json!([])),
        (json!(["1", "2"]), json!(["1", "2"])),
        (json!("p1"), json!([])),
        (json!(5), json!([])),
        (Value::Null, json!([])),
        (json!({"0": "p1"}), json!([])),
    ];
    for (sent, expected) in cases {
        let stored = created_banner(&w, json!({"product_ids": sent.clone()})).await;
        assert_eq!(stored["product_ids"], expected, "{sent}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn product_ids_keep_at_most_eight_after_dropping_invalid_ones(pool: PgPool) {
    let w = world(pool).await;
    let ten: Vec<String> = (1..=10).map(|n| format!("p{n}")).collect();
    let stored = created_banner(&w, json!({"product_ids": ten})).await;
    assert_eq!(
        stored["product_ids"],
        json!(["p1", "p2", "p3", "p4", "p5", "p6", "p7", "p8"])
    );
    let mut mixed: Vec<Value> = vec![json!(1), json!(2), json!(null), json!("")];
    mixed.extend((1..=9).map(|n| json!(format!("s{n}"))));
    let stored = created_banner(&w, json!({"product_ids": mixed})).await;
    assert_eq!(
        stored["product_ids"],
        json!(["s1", "s2", "s3", "s4", "s5", "s6", "s7", "s8"])
    );
    let exactly: Vec<String> = (1..=8).map(|n| format!("p{n}")).collect();
    let stored = created_banner(&w, json!({"product_ids": exactly.clone()})).await;
    assert_eq!(stored["product_ids"], json!(exactly));
}

#[sqlx::test(migrations = "./migrations")]
async fn a_full_banner_is_kept_whole_on_create_and_on_update(pool: PgPool) {
    let w = world(pool).await;
    let full = json!({
        "variant": "overlay",
        "image_source": "custom",
        "eyebrow": "Nueva temporada",
        "title_main": "Ropa",
        "title_accent": "de verano",
        "subtitle": "Hasta 30% off",
        "cta_label": "Ver más",
        "cta_href": "/productos",
        "product_ids": ["cm1abc0def1ghi2jkl3mno4pq"],
        "custom_images": ["https://cdn.test/a.png", "banner/b.png"],
    });
    assert_eq!(created_banner(&w, full.clone()).await, full);
    insert_business(&w.h.pool, "b1").await;
    let put_body = with(
        biz_body(),
        "banner_config",
        with(full.clone(), "extra", json!(1)),
    );
    let reply = w.send_json("PUT", "/api/business/b1", &put_body).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert_eq!(reply.json()["banner_config"], full);
    assert_eq!(
        snapshot(&w.h.pool, "b1").await.unwrap()["banner_config"],
        full
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn update_sanitizes_defaults_and_limits_like_create(pool: PgPool) {
    let w = world(pool).await;
    insert_business(&w.h.pool, "b1").await;
    let sent = json!({
        "variant": "wide",
        "image_source": "x",
        "title_main": text(100),
        "product_ids": [1, "p1", " p2 "],
        "custom_images": (1..=9).map(|n| format!("i{n}")).collect::<Vec<_>>(),
    });
    let reply = w
        .send_json(
            "PUT",
            "/api/business/b1",
            &with(biz_body(), "banner_config", sent),
        )
        .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert_eq!(
        reply.json()["banner_config"],
        banner_with(json!({
            "title_main": text(80),
            "product_ids": ["p1", "p2"],
            "custom_images": ["i1", "i2", "i3", "i4", "i5", "i6", "i7", "i8"],
        }))
    );
    let not_object = w
        .send_json(
            "PUT",
            "/api/business/b1",
            &with(biz_body(), "banner_config", json!("texto")),
        )
        .await;
    assert_eq!(not_object.json()["banner_config"], Value::Null);
}
