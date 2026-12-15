mod common;

use common::e1::*;
use common::e3::*;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;

const BANNER: &str = "/api/banner";

async fn put(w: &World, banner: &Value) -> Reply {
    w.send_json("PUT", BANNER, &json!({ "banner": banner }))
        .await
}

async fn saved_banner(w: &World, banner: Value) -> Value {
    let reply = put(w, &banner).await;
    assert_eq!(reply.status.as_u16(), 200, "{banner}: {}", reply.text());
    let stored = reply.json()["banner"].clone();
    assert_eq!(
        banner_rows(&w.h.pool).await,
        vec![stored.clone()],
        "{banner}"
    );
    stored
}

fn full_banner() -> Value {
    json!({
        "variant": "overlay",
        "image_source": "custom",
        "eyebrow": "Nueva temporada",
        "title_main": "Ropa",
        "title_accent": "de verano",
        "subtitle": "Hasta 30% off",
        "cta_label": "Ver más",
        "cta_href": "/productos",
        "product_ids": ["cm1abc0def1ghi2jkl3mno4pq"],
        "custom_images": ["https://cdn.test/a.png", "https://cdn.test/b.png"],
    })
}

fn text(n: usize) -> String {
    "x".repeat(n)
}

#[sqlx::test(migrations = "./migrations")]
async fn an_empty_banner_gets_every_default(pool: PgPool) {
    let w = world(pool).await;
    assert_eq!(saved_banner(&w, json!({})).await, default_banner());
}

#[sqlx::test(migrations = "./migrations")]
async fn only_the_known_keys_survive(pool: PgPool) {
    let w = world(pool).await;
    let stored = saved_banner(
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
        let stored = saved_banner(&w, json!({"variant": valid})).await;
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
        let stored = saved_banner(&w, json!({"variant": invalid.clone()})).await;
        assert_eq!(stored["variant"], json!("split-grid"), "{invalid}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn image_source_keeps_the_known_values_and_falls_back_to_auto_products(pool: PgPool) {
    let w = world(pool).await;
    for valid in ["auto-products", "products", "custom"] {
        let stored = saved_banner(&w, json!({"image_source": valid})).await;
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
        let stored = saved_banner(&w, json!({"image_source": invalid.clone()})).await;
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
            let stored = saved_banner(&w, json!({ field: text(sent) })).await;
            assert_eq!(stored[field], json!(text(expected)), "{field} {sent}");
        }
        for not_text in [
            json!(5),
            Value::Null,
            json!(true),
            json!(["a"]),
            json!({"a": 1}),
        ] {
            let stored = saved_banner(&w, json!({ field: not_text.clone() })).await;
            assert_eq!(stored[field], json!(""), "{field} {not_text}");
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn text_fields_keep_their_content_without_trimming(pool: PgPool) {
    let w = world(pool).await;
    let stored = saved_banner(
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
        let stored = saved_banner(&w, json!({"custom_images": sent})).await;
        assert_eq!(stored["custom_images"], json!(expected), "{count}");
    }
    for not_array in [
        json!("a.png"),
        json!(5),
        Value::Null,
        json!({"0": "a.png"}),
        json!(true),
    ] {
        let stored = saved_banner(&w, json!({"custom_images": not_array.clone()})).await;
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
        let stored = saved_banner(&w, json!({"product_ids": sent.clone()})).await;
        assert_eq!(stored["product_ids"], expected, "{sent}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn product_ids_keep_at_most_eight_after_dropping_invalid_ones(pool: PgPool) {
    let w = world(pool).await;
    let ten: Vec<String> = (1..=10).map(|n| format!("p{n}")).collect();
    let stored = saved_banner(&w, json!({"product_ids": ten})).await;
    assert_eq!(
        stored["product_ids"],
        json!(["p1", "p2", "p3", "p4", "p5", "p6", "p7", "p8"])
    );
    let mut mixed: Vec<Value> = vec![json!(1), json!(2), json!(null), json!("")];
    mixed.extend((1..=9).map(|n| json!(format!("s{n}"))));
    let stored = saved_banner(&w, json!({"product_ids": mixed})).await;
    assert_eq!(
        stored["product_ids"],
        json!(["s1", "s2", "s3", "s4", "s5", "s6", "s7", "s8"])
    );
    let exactly: Vec<String> = (1..=8).map(|n| format!("p{n}")).collect();
    let stored = saved_banner(&w, json!({"product_ids": exactly.clone()})).await;
    assert_eq!(stored["product_ids"], json!(exactly));
}

#[sqlx::test(migrations = "./migrations")]
async fn a_shop_without_a_banner_answers_null(pool: PgPool) {
    let w = world(pool).await;
    let reply = w.anonymous(BANNER).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert_eq!(reply.json(), json!({"banner": null}));
}

#[sqlx::test(migrations = "./migrations")]
async fn a_saved_banner_is_public_and_the_next_one_replaces_it(pool: PgPool) {
    let w = world(pool).await;
    assert_eq!(
        saved_banner(&w, json!({"variant": "none"})).await["variant"],
        json!("none")
    );
    let sent = with(full_banner(), "extra", json!(1));
    assert_eq!(saved_banner(&w, sent).await, full_banner());
    for path in [BANNER, "/api/banner/"] {
        assert_eq!(
            w.anonymous(path).await.json(),
            json!({"banner": full_banner()})
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_banner_that_is_not_an_object_is_rejected_and_changes_nothing(pool: PgPool) {
    let w = world(pool).await;
    saved_banner(&w, full_banner()).await;
    for raw in [
        json!("texto"),
        json!(5),
        json!(true),
        json!([]),
        Value::Null,
    ] {
        let reply = put(&w, &raw).await;
        assert_app_error(&reply, 400, "invalid_banner", "Banner inválido");
    }
    let without_key = w.send_json("PUT", BANNER, &json!({})).await;
    assert_app_error(&without_key, 400, "invalid_banner", "Banner inválido");
    let without_body = w.h.authed("PUT", BANNER, &w.admin.token).await;
    assert_app_error(&without_body, 400, "invalid_banner", "Banner inválido");
    assert_eq!(banner_rows(&w.h.pool).await, vec![full_banner()]);
}

#[sqlx::test(migrations = "./migrations")]
async fn only_an_active_admin_saves_the_banner(pool: PgPool) {
    let w = world(pool).await;
    let body = json!({"banner": full_banner()});
    let anonymous = w.h.send(json_rq("PUT", BANNER, &body)).await;
    assert_auth_error(&anonymous, 401, "missing_bearer_token");
    let customer =
        w.h.authed_json("PUT", BANNER, &w.customer.token, &body)
            .await;
    assert_auth_error(&customer, 403, "forbidden");
    set_active(&w.h.pool, w.admin.id, false).await;
    let inactive = w.send_json("PUT", BANNER, &body).await;
    assert_auth_error(&inactive, 403, "account_inactive");
    assert!(banner_rows(&w.h.pool).await.is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn the_business_routes_no_longer_exist(pool: PgPool) {
    let w = world(pool).await;
    for (method, path) in [
        ("GET", "/api/business"),
        ("POST", "/api/business"),
        ("PUT", "/api/business/b1"),
        ("GET", "/api/business/public"),
        ("GET", "/api/business/public/bank-info"),
        ("GET", "/api/business/theme"),
        ("PATCH", "/api/business/palette"),
        ("POST", "/api/business/upload-image"),
        ("POST", "/api/business/upload-banner-image"),
    ] {
        let reply = w.send_json(method, path, &json!({})).await;
        assert_eq!(
            reply.status.as_u16(),
            404,
            "{method} {path}: {}",
            reply.text()
        );
    }
}
