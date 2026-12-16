mod common;

use common::e1::*;
use common::e3::*;
use common::e8::*;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;

const BAD_LINKS: [&str; 10] = [
    "javascript:alert(1)",
    "JavaScript:alert(1)",
    " javascript:alert(1)",
    "data:text/html;base64,AAAA",
    "//evil.test",
    "/\\evil.test",
    "ftp://a.test/x",
    "mailto:a@b.test",
    "evil.test",
    "https:evil.test",
];

const LINK_POINTERS: [&str; 6] = [
    "/announcement/link",
    "/banner/cta_href",
    "/sections/5/data/cta_href",
    "/sections/2/data/panels/0/cta_href",
    "/sections/6/data/link_href",
    "/sections/6/data/items/0/href",
];

fn long_link() -> String {
    format!("/{}", "a".repeat(239))
}

fn emojis(n: usize) -> String {
    "😀".repeat(n)
}

fn one_delivery(price: Value, free_from: Value) -> Value {
    delivery("Moto", "shipping", "fixed", price, free_from)
}

async fn with_one_delivery(w: &World) -> Value {
    let mut store = with_grid(w).await;
    store["delivery_options"] = json!([fixed("Moto", 100.0, None)]);
    save(w, &store).await
}

async fn rejects_each(w: &World, base: &Value, cases: &[(&str, Value)]) {
    for (pointer, value) in cases {
        let reply = put(w, &set(base, pointer, value.clone())).await;
        assert_eq!(
            reply.status.as_u16(),
            400,
            "{pointer}={value}: {}",
            reply.text()
        );
        assert_invalid_store(&reply, &dotted(pointer));
    }
    assert_eq!(&admin_store(w).await, base);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_fresh_database_holds_the_documented_initial_store(pool: PgPool) {
    let w = world(pool).await;
    let store = admin_store(&w).await;
    assert_eq!(store["visible"], json!(true));
    assert_eq!(store["palette"], json!("rosa"));
    assert_eq!(store["announcement"]["enabled"], json!(true));
    assert_eq!(
        store["announcement"]["text"],
        json!("Retiro gratis en Candelaria. Envíos a todo el país.")
    );
    let banner = &store["banner"];
    for (key, expected) in [
        ("eyebrow", "Nueva colección"),
        ("title_main", "Tu color,"),
        ("title_accent", "a tu manera."),
        (
            "subtitle",
            "Labiales, bases, skincare y accesorios elegidos uno por uno.",
        ),
        ("cta_label", "Ver novedades"),
        ("cta_href", "/categoria"),
        ("image", ""),
    ] {
        assert_eq!(banner[key], json!(expected), "{key}");
    }
    assert_eq!(banner["enabled"], json!(true));
    let sections = store["sections"].as_array().unwrap();
    let types: Vec<&str> = sections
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
    assert!(sections.iter().all(|s| s["hidden"] == json!(false)));
    assert!(
        sections
            .iter()
            .all(|s| !s["id"].as_str().unwrap().is_empty())
    );
    assert_eq!(
        sections[0]["data"],
        json!({"items": [
            {"icon": "store", "title": "Retiro en Candelaria", "detail": "Coordinás y pasás por tu pedido"},
            {"icon": "truck", "title": "Envíos en la zona", "detail": "Llegamos hasta tu puerta"},
            {"icon": "globe", "title": "Envíos a todo el país", "detail": "Despachamos a donde estés"},
        ]})
    );
    assert_eq!(
        sections[1]["data"],
        json!({"title": "Más vendidos", "mode": "best_sellers", "count": 4, "product_ids": []})
    );
    let panels = &sections[2]["data"]["panels"];
    for (n, (title, body, image)) in [
        (
            "Labios que hablan",
            "Colores con carácter para todos los días.",
            "scene:labial-grande",
        ),
        (
            "Piel que brilla",
            "Bases y cuidado para una piel luminosa.",
            "scene:serum-grande",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(panels[n]["title"], json!(title));
        assert_eq!(panels[n]["body"], json!(body));
        assert_eq!(panels[n]["cta_label"], json!("Ver productos"));
        assert_eq!(panels[n]["cta_href"], json!("/categoria"));
        assert_eq!(panels[n]["image"], json!(image));
    }
    assert_eq!(sections[3]["data"], json!({"title": "Categorías"}));
    assert_eq!(
        sections[4]["data"],
        json!({"title": "Novedades", "mode": "newest", "count": 4, "product_ids": []})
    );
    assert_eq!(sections[5]["data"]["title"], json!("Bienvenida a Cinnamon"));
    assert_eq!(
        sections[5]["data"]["body"],
        json!(
            "Somos una tienda de Candelaria, Misiones, con maquillaje y accesorios elegidos uno por uno. Pasá a conocernos o pedí desde acá."
        )
    );
    let deliveries: Vec<(&str, &str, &str, Value)> = store["delivery_options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            (
                d["name"].as_str().unwrap(),
                d["kind"].as_str().unwrap(),
                d["pricing"].as_str().unwrap(),
                d["detail"].clone(),
            )
        })
        .collect();
    assert_eq!(
        deliveries,
        vec![
            (
                "Retiro en Candelaria",
                "pickup",
                "free",
                json!("Coordinamos el horario por mensaje")
            ),
            (
                "Envío en la zona",
                "shipping",
                "arrange",
                json!("Candelaria y alrededores")
            ),
            (
                "Envío a todo el país",
                "shipping",
                "arrange",
                json!("Se acuerda el costo con la tienda")
            ),
        ]
    );
    for d in store["delivery_options"].as_array().unwrap() {
        assert_eq!(d["active"], json!(true));
        assert_eq!(d["price"], Value::Null);
        assert_eq!(d["free_from"], Value::Null);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_public_store_leaves_out_hidden_sections_and_inactive_deliveries(pool: PgPool) {
    let w = world(pool).await;
    let mut store = admin_store(&w).await;
    store["sections"][5]["data"]["body"] = json!("SECRETO-OCULTO");
    store["sections"][5]["hidden"] = json!(true);
    store["sections"][2]["hidden"] = json!(true);
    store["delivery_options"][1]["active"] = json!(false);
    store["delivery_options"][1]["detail"] = json!("DETALLE-INACTIVO");
    let saved = save(&w, &store).await;

    let reply = w.anonymous(STORE).await;
    assert_eq!(reply.status.as_u16(), 200);
    assert!(!reply.text().contains("SECRETO-OCULTO"), "{}", reply.text());
    assert!(
        !reply.text().contains("DETALLE-INACTIVO"),
        "{}",
        reply.text()
    );
    let public = reply.json()["store"].clone();
    assert_eq!(
        keys_of(&public),
        sorted(&[
            "visible",
            "palette",
            "announcement",
            "banner",
            "sections",
            "delivery_options"
        ])
    );
    let ids: Vec<&Value> = public["sections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| &s["id"])
        .collect();
    let expected: Vec<&Value> = [0, 1, 3, 4]
        .iter()
        .map(|n| &saved["sections"][*n]["id"])
        .collect();
    assert_eq!(ids, expected);
    let names: Vec<&Value> = public["delivery_options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| &d["name"])
        .collect();
    assert_eq!(
        names,
        vec![
            &json!("Retiro en Candelaria"),
            &json!("Envío a todo el país")
        ]
    );

    assert_eq!(admin_store(&w).await, saved);
    assert_eq!(saved["sections"].as_array().unwrap().len(), 6);
    assert_eq!(saved["delivery_options"].as_array().unwrap().len(), 3);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_closed_store_is_still_served_to_everyone_with_visible_false(pool: PgPool) {
    let w = world(pool).await;
    set_visible(&w, false).await;
    for token in [
        None,
        Some(w.customer.token.as_str()),
        Some(w.admin.token.as_str()),
    ] {
        let rq = match token {
            Some(t) => authed("GET", STORE, t),
            None => Rq::get(STORE),
        };
        let reply = w.h.send(rq).await;
        assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
        assert_eq!(reply.json()["store"]["visible"], json!(false));
    }
    assert_eq!(
        public_store(&w).await["sections"].as_array().unwrap().len(),
        6
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn only_an_active_admin_reads_the_full_store_and_saves_it(pool: PgPool) {
    let w = world(pool).await;
    let before = admin_store(&w).await;
    let body = json!({"store": before});
    for (method, uri) in [("GET", STORE_ADMIN), ("PUT", STORE)] {
        let send = |token: Option<&str>| {
            let rq = match token {
                Some(t) => authed_json(method, uri, t, &body),
                None => json_rq(method, uri, &body),
            };
            w.h.send(rq)
        };
        assert_auth_error(&send(None).await, 401, "missing_bearer_token");
        assert_auth_error(&send(Some("basura")).await, 401, "invalid_token");
        assert_auth_error(&send(Some(&w.customer.token)).await, 403, "forbidden");
    }
    set_active(&w.h.pool, w.admin.id, false).await;
    for (method, uri) in [("GET", STORE_ADMIN), ("PUT", STORE)] {
        let reply =
            w.h.send(authed_json(method, uri, &w.admin.token, &body))
                .await;
        assert_auth_error(&reply, 403, "account_inactive");
    }
    set_active(&w.h.pool, w.admin.id, true).await;
    assert_eq!(admin_store(&w).await, before);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_saved_store_is_trimmed_returned_whole_and_read_back_the_same(pool: PgPool) {
    let w = world(pool).await;
    let mut store = admin_store(&w).await;
    store["palette"] = json!("dorado");
    store["announcement"] = json!({"enabled": true, "text": "  Hola  ", "link": " /ofertas "});
    store["banner"]["title_main"] = json!("  Nuevo  ");
    store["sections"][5]["data"]["title"] = json!("  Título  ");
    store["delivery_options"][0]["name"] = json!("  Retiro  ");
    let saved = save(&w, &store).await;
    assert_eq!(saved["palette"], json!("dorado"));
    assert_eq!(saved["announcement"]["text"], json!("Hola"));
    assert_eq!(saved["announcement"]["link"], json!("/ofertas"));
    assert_eq!(saved["banner"]["title_main"], json!("Nuevo"));
    assert_eq!(saved["sections"][5]["data"]["title"], json!("Título"));
    assert_eq!(saved["delivery_options"][0]["name"], json!("Retiro"));
    assert_eq!(admin_store(&w).await, saved);
    assert_eq!(settings_config(&w.h.pool).await["palette"], json!("dorado"));
    assert!(
        settings_config(&w.h.pool)
            .await
            .get("delivery_options")
            .is_none()
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn sections_and_deliveries_keep_the_order_of_the_array(pool: PgPool) {
    let w = world(pool).await;
    let mut store = admin_store(&w).await;
    let section_ids: Vec<Value> = store["sections"]
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .map(|s| s["id"].clone())
        .collect();
    store["sections"].as_array_mut().unwrap().reverse();
    store["delivery_options"].as_array_mut().unwrap().reverse();
    let saved = save(&w, &store).await;
    let got: Vec<Value> = saved["sections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].clone())
        .collect();
    assert_eq!(got, section_ids);
    let names: Vec<&str> = saved["delivery_options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "Envío a todo el país",
            "Envío en la zona",
            "Retiro en Candelaria"
        ]
    );
    assert_eq!(admin_store(&w).await, saved);
    let rows: Vec<String> = delivery_rows(&w.h.pool)
        .await
        .iter()
        .map(|r| r["name"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(rows, names);
}

#[sqlx::test(migrations = "./migrations")]
async fn delivery_ids_survive_when_known_and_are_new_otherwise(pool: PgPool) {
    let w = world(pool).await;
    let before = admin_store(&w).await;
    let known = before["delivery_options"][1]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let mut store = before.clone();
    let mut kept = store["delivery_options"][1].clone();
    kept["name"] = json!("Zona renombrada");
    let mut ghost = store["delivery_options"][0].clone();
    ghost["id"] = json!("no-existe");
    let mut empty = store["delivery_options"][2].clone();
    empty["id"] = json!("");
    store["delivery_options"] = json!([kept, ghost, empty]);
    let saved = save(&w, &store).await;
    let ids: Vec<&str> = saved["delivery_options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids[0], known);
    assert_ne!(ids[1], "no-existe");
    assert!(!ids[1].is_empty() && !ids[2].is_empty());
    assert_ne!(ids[1], ids[2]);
    assert!(
        !before["delivery_options"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["id"] == json!(ids[1]) || d["id"] == json!(ids[2]))
    );
    assert_eq!(
        saved["delivery_options"][0]["name"],
        json!("Zona renombrada")
    );
    assert_eq!(delivery_rows(&w.h.pool).await.len(), 3);
}

#[sqlx::test(migrations = "./migrations")]
async fn delivery_prices_are_normalised_by_pricing(pool: PgPool) {
    let w = world(pool).await;
    let cases: Vec<(&str, &str, Value, Value, Value, Value)> = vec![
        (
            "free",
            "pickup",
            json!(5),
            json!(7),
            Value::Null,
            Value::Null,
        ),
        (
            "arrange",
            "shipping",
            json!(5),
            json!(7),
            Value::Null,
            Value::Null,
        ),
        (
            "free",
            "shipping",
            Value::Null,
            Value::Null,
            Value::Null,
            Value::Null,
        ),
        (
            "fixed",
            "shipping",
            json!(10.5),
            Value::Null,
            json!("10.50"),
            Value::Null,
        ),
        (
            "fixed",
            "shipping",
            json!(10.5),
            json!(100),
            json!("10.50"),
            json!("100.00"),
        ),
        (
            "fixed",
            "shipping",
            json!(0.01),
            json!(0.01),
            json!("0.01"),
            json!("0.01"),
        ),
        (
            "fixed",
            "shipping",
            json!(9999999999.99),
            Value::Null,
            json!("9999999999.99"),
            Value::Null,
        ),
    ];
    for (pricing, kind, price, free_from, stored_price, stored_free) in cases {
        let item = delivery("Una", kind, pricing, price.clone(), free_from.clone());
        set_deliveries(&w, vec![item]).await;
        let rows = delivery_rows(&w.h.pool).await;
        assert_eq!(rows.len(), 1, "{pricing} {price} {free_from}");
        assert_eq!(
            rows[0]["price"], stored_price,
            "{pricing} {price} {free_from}"
        );
        assert_eq!(
            rows[0]["free_from"], stored_free,
            "{pricing} {price} {free_from}"
        );
        assert_eq!(rows[0]["pricing"], json!(pricing));
        let current = admin_store(&w).await;
        assert_eq!(
            current["delivery_options"][0]["price"].is_null(),
            stored_price.is_null()
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn an_empty_delivery_list_is_valid_and_a_disabled_announcement_needs_no_text(pool: PgPool) {
    let w = world(pool).await;
    let mut store = admin_store(&w).await;
    store["delivery_options"] = json!([]);
    store["announcement"] = json!({"enabled": false, "text": "", "link": null});
    let saved = save(&w, &store).await;
    assert_eq!(saved["delivery_options"], json!([]));
    assert_eq!(saved["announcement"]["enabled"], json!(false));
    assert!(delivery_rows(&w.h.pool).await.is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn only_manual_product_sections_keep_their_product_ids(pool: PgPool) {
    let w = world(pool).await;
    let mut store = admin_store(&w).await;
    let ids: Vec<String> = (1..=8).map(|n| format!("p{n}")).collect();
    store["sections"][1]["data"]["product_ids"] = json!(["a", "b"]);
    store["sections"][4]["data"]["mode"] = json!("manual");
    store["sections"][4]["data"]["count"] = json!(8);
    store["sections"][4]["data"]["product_ids"] = json!(ids);
    let saved = save(&w, &store).await;
    assert_eq!(saved["sections"][1]["data"]["product_ids"], json!([]));
    assert_eq!(saved["sections"][4]["data"]["product_ids"], json!(ids));
    assert_eq!(saved["sections"][4]["data"]["count"], json!(8));
    assert_eq!(admin_store(&w).await, saved);
}

#[sqlx::test(migrations = "./migrations")]
async fn required_fields_enums_and_image_sources_are_validated(pool: PgPool) {
    let w = world(pool).await;
    let base = with_grid(&w).await;
    let cases: Vec<(&str, Value)> = vec![
        ("/palette", json!("verde")),
        ("/palette", json!("")),
        ("/banner/title_main", json!("")),
        ("/banner/title_main", json!("   ")),
        ("/banner/enabled", json!("si")),
        ("/banner/image", json!("scene:banner")),
        ("/banner/image", json!("scene:crema")),
        ("/banner/image", json!("scene:nada")),
        ("/banner/image", json!("ftp://x.test/y.png")),
        ("/banner/image", json!("javascript:alert(1)")),
        ("/banner/image", json!("data:image/png;base64,AAAA")),
        ("/sections/5/type", json!("video")),
        ("/sections/5/data/title", json!("")),
        ("/sections/3/data/title", json!("  ")),
        ("/sections/1/data/title", json!("")),
        ("/sections/1/data/count", json!(5)),
        ("/sections/1/data/count", json!(0)),
        ("/sections/1/data/mode", json!("random")),
        ("/sections/0/data/items/0/title", json!("")),
        ("/sections/0/data/items/0/icon", json!("rocket")),
        ("/sections/2/data/panels/0/title", json!("")),
        ("/sections/2/data/panels/0/image", json!("")),
        ("/sections/2/data/panels/1/image", json!("scene:no-existe")),
        ("/sections/6/data/title", json!("")),
        ("/sections/6/data/items/0/image", json!("")),
        ("/sections/6/data/items/1/title", json!("")),
    ];
    rejects_each(&w, &base, &cases).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn the_banner_photo_is_optional(pool: PgPool) {
    let w = world(pool).await;
    let base = admin_store(&w).await;
    for image in ["https://cdn.test/foto.png", ""] {
        let saved = save(&w, &set(&base, "/banner/image", json!(image))).await;
        assert_eq!(saved["banner"]["image"], json!(image));
        assert_eq!(admin_store(&w).await, saved);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_banner_can_be_turned_off_keeping_its_texts(pool: PgPool) {
    let w = world(pool).await;
    let base = admin_store(&w).await;
    let off = save(&w, &set(&base, "/banner/enabled", json!(false))).await;
    assert_eq!(off["banner"]["enabled"], json!(false));
    assert_eq!(off["banner"]["title_main"], base["banner"]["title_main"]);
    assert_eq!(off["banner"]["subtitle"], base["banner"]["subtitle"]);
    let untitled = save(&w, &set(&off, "/banner/title_main", json!(""))).await;
    assert_eq!(untitled["banner"]["title_main"], json!(""));
    let reply = put(&w, &set(&untitled, "/banner/enabled", json!(true))).await;
    assert_eq!(reply.status.as_u16(), 400, "{}", reply.text());
    assert_invalid_store(&reply, "banner.title_main");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_banner_without_the_switch_counts_as_on(pool: PgPool) {
    let w = world(pool).await;
    let mut store = admin_store(&w).await;
    store["banner"].as_object_mut().unwrap().remove("enabled");
    assert_eq!(save(&w, &store).await["banner"]["enabled"], json!(true));
}

#[sqlx::test(migrations = "./migrations")]
async fn every_enabled_announcement_needs_its_text_and_every_name_is_required(pool: PgPool) {
    let w = world(pool).await;
    let base = with_one_delivery(&w).await;
    assert_eq!(base["announcement"]["enabled"], json!(true));
    let cases: Vec<(&str, Value)> = vec![
        ("/announcement/text", json!("")),
        ("/announcement/text", json!("   ")),
    ];
    rejects_each(&w, &base, &cases).await;
    let named: Vec<(&str, Value)> = vec![
        ("/delivery_options/0/name", json!("")),
        ("/delivery_options/0/name", json!("   ")),
    ];
    rejects_each(&w, &base, &named).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn a_button_label_without_a_link_is_rejected(pool: PgPool) {
    let w = world(pool).await;
    let base = admin_store(&w).await;
    let mut store = set(&base, "/sections/5/data/cta_label", json!("Ver"));
    store = set(&store, "/sections/5/data/cta_href", json!(""));
    let reply = put(&w, &store).await;
    assert_eq!(reply.status.as_u16(), 400, "{}", reply.text());
    assert_invalid_store(&reply, "sections.5.data.cta_href");
    assert_eq!(admin_store(&w).await, base);
}

#[sqlx::test(migrations = "./migrations")]
async fn text_limits_count_utf16_units_after_trimming(pool: PgPool) {
    let w = world(pool).await;
    let base = with_one_delivery(&w).await;
    let base = set(&base, "/sections/5/data/cta_href", json!("/x"));
    let base = save(&w, &base).await;
    let limits: [(&str, usize); 8] = [
        ("/sections/5/data/title", 80),
        ("/sections/5/data/body", 600),
        ("/sections/5/data/cta_label", 40),
        ("/banner/subtitle", 600),
        ("/announcement/text", 140),
        ("/sections/0/data/items/0/detail", 120),
        ("/delivery_options/0/name", 60),
        ("/delivery_options/0/detail", 120),
    ];
    for (pointer, limit) in limits {
        let padded = format!("  {}  ", text_of(limit));
        let saved = save(&w, &set(&base, pointer, json!(padded))).await;
        assert_eq!(
            saved.pointer(pointer),
            Some(&json!(text_of(limit))),
            "{pointer}"
        );
        let over = put(&w, &set(&base, pointer, json!(text_of(limit + 1)))).await;
        assert_eq!(over.status.as_u16(), 400, "{pointer}: {}", over.text());
        assert_invalid_store(&over, &dotted(pointer));
        let fits = save(&w, &set(&base, pointer, json!(emojis(limit / 2)))).await;
        assert_eq!(
            fits.pointer(pointer),
            Some(&json!(emojis(limit / 2))),
            "{pointer}"
        );
        let wide = put(&w, &set(&base, pointer, json!(emojis(limit / 2 + 1)))).await;
        assert_eq!(
            wide.status.as_u16(),
            400,
            "{pointer} emojis: {}",
            wide.text()
        );
        assert_invalid_store(&wide, &dotted(pointer));
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn links_must_be_empty_internal_or_http(pool: PgPool) {
    let w = world(pool).await;
    let base = with_grid(&w).await;
    let base = set(&base, "/sections/5/data/cta_label", json!("Ver"));
    let base = set(&base, "/sections/5/data/cta_href", json!("/x"));
    let base = save(&w, &base).await;
    let good: Vec<String> = vec![
        "".into(),
        "/".into(),
        "/categoria".into(),
        "/categoria?x=1#y".into(),
        "https://a.test/p".into(),
        "http://a.test".into(),
        long_link(),
    ];
    let mut last = base.clone();
    for pointer in LINK_POINTERS {
        for link in &good {
            if link.is_empty()
                && !["/announcement/link", "/sections/6/data/items/0/href"].contains(&pointer)
            {
                continue;
            }
            let saved = save(&w, &set(&base, pointer, json!(link))).await;
            last = saved.clone();
            let kept = saved.pointer(pointer).unwrap();
            assert!(
                kept == &json!(link) || (link.is_empty() && kept.is_null()),
                "{pointer} {link}: {kept}"
            );
        }
        let mut bad: Vec<String> = BAD_LINKS.iter().map(|b| b.to_string()).collect();
        bad.push(format!("/{}", "a".repeat(240)));
        for link in bad {
            let reply = put(&w, &set(&base, pointer, json!(link))).await;
            assert_eq!(
                reply.status.as_u16(),
                400,
                "{pointer} {link}: {}",
                reply.text()
            );
            assert_invalid_store(&reply, &dotted(pointer));
        }
    }
    assert_eq!(admin_store(&w).await, last);
}

#[sqlx::test(migrations = "./migrations")]
async fn item_counts_are_bounded(pool: PgPool) {
    let w = world(pool).await;
    let base = with_grid(&w).await;
    let benefit = base["sections"][0]["data"]["items"][0].clone();
    let panel = base["sections"][2]["data"]["panels"][0].clone();
    let grid_item = base["sections"][6]["data"]["items"][0].clone();
    let section = text_section("Otra");
    let delivery = fixed("Otra", 10.0, None);
    let ids: Vec<String> = (1..=9).map(|n| format!("p{n}")).collect();
    let manual = set(&base, "/sections/1/data/mode", json!("manual"));

    let bad: Vec<(Value, &str, Value)> = vec![
        (base.clone(), "/sections/0/data/items", json!([])),
        (
            base.clone(),
            "/sections/0/data/items",
            json!(vec![benefit.clone(); 5]),
        ),
        (base.clone(), "/sections/2/data/panels", json!([])),
        (
            base.clone(),
            "/sections/2/data/panels",
            json!(vec![panel.clone(); 3]),
        ),
        (
            base.clone(),
            "/sections/6/data/items",
            json!(vec![grid_item.clone(); 1]),
        ),
        (
            base.clone(),
            "/sections/6/data/items",
            json!(vec![grid_item.clone(); 5]),
        ),
        (manual.clone(), "/sections/1/data/product_ids", json!([])),
        (
            manual.clone(),
            "/sections/1/data/product_ids",
            json!(ids.clone()),
        ),
        (base.clone(), "/sections", json!(vec![section.clone(); 21])),
        (
            base.clone(),
            "/delivery_options",
            json!(vec![delivery.clone(); 11]),
        ),
    ];
    for (store, pointer, value) in bad {
        let reply = put(&w, &set(&store, pointer, value.clone())).await;
        assert_eq!(reply.status.as_u16(), 400, "{pointer}: {}", reply.text());
        assert_invalid_store(&reply, &dotted(pointer));
    }
    assert_eq!(admin_store(&w).await, base);

    let good: Vec<(Value, &str, Value)> = vec![
        (
            base.clone(),
            "/sections/0/data/items",
            json!(vec![benefit; 4]),
        ),
        (
            base.clone(),
            "/sections/2/data/panels",
            json!(vec![panel; 1]),
        ),
        (
            base.clone(),
            "/sections/6/data/items",
            json!(vec![grid_item.clone(); 4]),
        ),
        (
            base.clone(),
            "/sections/6/data/items",
            json!(vec![grid_item; 2]),
        ),
        (
            manual.clone(),
            "/sections/1/data/product_ids",
            json!(["p1"]),
        ),
        (
            manual.clone(),
            "/sections/1/data/product_ids",
            json!(&ids[..8]),
        ),
        (base.clone(), "/sections", json!(vec![section; 20])),
        (base.clone(), "/delivery_options", json!(vec![delivery; 10])),
    ];
    for (store, pointer, value) in good {
        let saved = save(&w, &set(&store, pointer, value.clone())).await;
        assert_eq!(
            saved.pointer(pointer).unwrap().as_array().unwrap().len(),
            value.as_array().unwrap().len(),
            "{pointer}"
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn delivery_options_are_validated_field_by_field(pool: PgPool) {
    let w = world(pool).await;
    let mut base = with_grid(&w).await;
    base["delivery_options"] = json!([fixed("Moto", 100.0, Some(5000.0))]);
    let base = save(&w, &base).await;
    let cases: Vec<(&str, Value)> = vec![
        ("/delivery_options/0/price", Value::Null),
        ("/delivery_options/0/price", json!(0)),
        ("/delivery_options/0/price", json!(-1)),
        ("/delivery_options/0/price", json!(10.005)),
        ("/delivery_options/0/price", json!(10000000000.0)),
        ("/delivery_options/0/free_from", json!(0)),
        ("/delivery_options/0/free_from", json!(-5)),
        ("/delivery_options/0/free_from", json!(1.234)),
        ("/delivery_options/0/free_from", json!(10000000000.0)),
        ("/delivery_options/0/kind", json!("drone")),
        ("/delivery_options/0/pricing", json!("gratis")),
    ];
    rejects_each(&w, &base, &cases).await;
    let one = one_delivery(json!(0.01), Value::Null);
    assert_eq!(
        save(&w, &set(&base, "/delivery_options", json!([one]))).await["delivery_options"][0]["price"],
        json!(0.01)
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_failed_save_changes_nothing_not_even_the_valid_parts(pool: PgPool) {
    let w = world(pool).await;
    let base = admin_store(&w).await;
    let config_before = settings_config(&w.h.pool).await;
    let rows_before = delivery_rows(&w.h.pool).await;
    let mut store = base.clone();
    store["palette"] = json!("bordo");
    store["sections"][5]["data"]["title"] = json!("Cambiado");
    store["delivery_options"][0]["name"] = json!("Cambiada");
    store["delivery_options"][2]["pricing"] = json!("fixed");
    store["delivery_options"][2]["price"] = json!(0);
    let reply = put(&w, &store).await;
    assert_invalid_store(&reply, "delivery_options.2.price");
    assert_eq!(admin_store(&w).await, base);
    assert_eq!(settings_config(&w.h.pool).await, config_before);
    assert_eq!(delivery_rows(&w.h.pool).await, rows_before);
    let settings: i64 = sqlx::query_scalar(r#"SELECT count(*) FROM "StoreSettings""#)
        .fetch_one(&w.h.pool)
        .await
        .unwrap();
    assert_eq!(settings, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn several_errors_are_reported_together(pool: PgPool) {
    let w = world(pool).await;
    let mut store = admin_store(&w).await;
    store["banner"]["title_main"] = json!("");
    store["sections"][5]["data"]["title"] = json!("");
    store["palette"] = json!("verde");
    let reply = put(&w, &store).await;
    for path in ["banner.title_main", "sections.5.data.title", "palette"] {
        assert_invalid_store(&reply, path);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_old_banner_routes_are_gone(pool: PgPool) {
    let w = world(pool).await;
    for (method, uri) in [
        ("GET", "/api/banner"),
        ("PUT", "/api/banner"),
        ("POST", "/api/banner/image"),
    ] {
        let reply = w.send_json(method, uri, &json!({"banner": {}})).await;
        assert_eq!(
            reply.status.as_u16(),
            404,
            "{method} {uri}: {}",
            reply.text()
        );
        let anonymous = w.h.send(Rq::new(method, uri)).await;
        assert_eq!(anonymous.status.as_u16(), 404, "{method} {uri}");
    }
}
