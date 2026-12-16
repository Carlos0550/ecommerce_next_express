#![allow(dead_code)]

use std::time::Duration;

use cinnamon_api::mail::Email;
use serde_json::{Value, json};
use sqlx::PgPool;

use super::{Reply, e1::assert_app_error, e3::World};

pub const STORE: &str = "/api/store";
pub const STORE_ADMIN: &str = "/api/store/admin";
pub const STORE_IMAGE: &str = "/api/store/image";
pub const INVALID_STORE: &str = "Revisá los datos de la tienda";
pub const CLOSED: &str = "Tienda por el momento no disponible";
pub const UNAVAILABLE: &str = "Esa forma de entrega ya no está disponible. Elegí otra.";
pub const TOTAL_CHANGED: &str = "El total cambió. Revisá tu pedido antes de confirmar.";

pub async fn admin_store(w: &World) -> Value {
    let reply = w.get(STORE_ADMIN).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    reply.json()["store"].clone()
}

pub async fn public_store(w: &World) -> Value {
    let reply = w.anonymous(STORE).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    reply.json()["store"].clone()
}

pub async fn put(w: &World, store: &Value) -> Reply {
    w.send_json("PUT", STORE, &json!({ "store": store })).await
}

pub async fn save(w: &World, store: &Value) -> Value {
    let reply = put(w, store).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    reply.json()["store"].clone()
}

pub async fn edit(w: &World, change: impl FnOnce(&mut Value)) -> Value {
    let mut store = admin_store(w).await;
    change(&mut store);
    save(w, &store).await
}

pub fn set(store: &Value, pointer: &str, value: Value) -> Value {
    let mut store = store.clone();
    let snapshot = store.to_string();
    *store
        .pointer_mut(pointer)
        .unwrap_or_else(|| panic!("sin {pointer} en {snapshot}")) = value;
    store
}

pub fn dotted(pointer: &str) -> String {
    pointer.trim_start_matches('/').replace('/', ".")
}

pub fn assert_invalid_store(reply: &Reply, path: &str) {
    assert_app_error(reply, 400, "invalid_store", INVALID_STORE);
    let body = reply.json();
    let paths: Vec<&str> = body["details"]
        .as_array()
        .unwrap_or_else(|| panic!("sin details: {body}"))
        .iter()
        .map(|d| {
            assert!(d["message"].is_string(), "{d}");
            d["path"].as_str().unwrap()
        })
        .collect();
    assert!(paths.contains(&path), "falta {path} en {paths:?}");
}

pub fn strip_ids(store: &Value) -> Value {
    let mut store = store.clone();
    for key in ["sections", "delivery_options"] {
        for item in store[key].as_array_mut().unwrap() {
            item.as_object_mut().unwrap().remove("id");
        }
    }
    store
}

pub fn text_of(n: usize) -> String {
    "x".repeat(n)
}

pub fn grid_section() -> Value {
    json!({
        "id": "",
        "type": "image_grid",
        "hidden": false,
        "data": {
            "title": "Looks",
            "link_label": "Ver todo",
            "link_href": "/categoria",
            "items": [
                {"image": "scene:trazo", "title": "Uno", "href": "/categoria"},
                {"image": "https://cdn.test/dos.png", "title": "Dos", "href": ""},
            ],
        },
    })
}

pub fn text_section(title: &str) -> Value {
    json!({
        "id": "",
        "type": "text",
        "hidden": false,
        "data": {"title": title, "body": "Cuerpo", "cta_label": "", "cta_href": ""},
    })
}

pub async fn with_grid(w: &World) -> Value {
    let mut store = admin_store(w).await;
    store["sections"]
        .as_array_mut()
        .unwrap()
        .push(grid_section());
    save(w, &store).await
}

pub fn delivery(name: &str, kind: &str, pricing: &str, price: Value, free_from: Value) -> Value {
    json!({
        "id": "",
        "name": name,
        "detail": null,
        "kind": kind,
        "pricing": pricing,
        "price": price,
        "free_from": free_from,
        "active": true,
    })
}

pub fn fixed(name: &str, price: f64, free_from: Option<f64>) -> Value {
    delivery(name, "shipping", "fixed", json!(price), json!(free_from))
}

pub async fn set_deliveries(w: &World, list: Vec<Value>) -> Vec<String> {
    let store = edit(w, |store| store["delivery_options"] = Value::Array(list)).await;
    store["delivery_options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["id"].as_str().unwrap().to_string())
        .collect()
}

pub async fn set_visible(w: &World, visible: bool) {
    edit(w, |store| store["visible"] = json!(visible)).await;
}

pub async fn delivery_row(pool: &PgPool, id: &str) -> Value {
    sqlx::query_scalar(
        r#"SELECT json_build_object(
             'delivery_name', delivery_name, 'delivery_kind', delivery_kind,
             'delivery_pricing', delivery_pricing, 'delivery_cost', delivery_cost::text,
             'total', total::text, 'subtotal', subtotal::text,
             'buyer_street', buyer_street, 'buyer_city', buyer_city,
             'buyer_postal_code', buyer_postal_code, 'payment_method', payment_method,
             'saleId', "saleId")
           FROM "Orders" WHERE id = $1"#,
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .unwrap()
}

pub async fn delivery_rows(pool: &PgPool) -> Vec<Value> {
    sqlx::query_scalar(
        r#"SELECT json_build_object('name', name, 'detail', detail, 'kind', kind,
             'pricing', pricing, 'price', price::text, 'free_from', free_from::text,
             'active', active)
           FROM "DeliveryOptions" ORDER BY position"#,
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

pub async fn settings_config(pool: &PgPool) -> Value {
    sqlx::query_scalar(r#"SELECT config FROM "StoreSettings" WHERE id = 1"#)
        .fetch_one(pool)
        .await
        .unwrap()
}

pub fn num(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("no es un número: {value}"))
}

pub async fn purchase_mail(h: &super::e1::Harness, order: &str) -> Email {
    let subject = format!("Confirmación de compra #{order}");
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Some(mail) = h.mailer.sent().into_iter().find(|m| m.subject == subject) {
                return mail;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("sin mail {subject}; enviados: {:?}", h.mailer.sent()))
}
