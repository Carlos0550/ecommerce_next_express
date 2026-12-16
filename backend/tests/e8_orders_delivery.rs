mod common;

use common::e1::*;
use common::e2::*;
use common::e3::*;
use common::e5::*;
use common::e8::*;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;

type Variant = Box<dyn Fn(&mut Value)>;

fn body_for(items: Value, delivery: &str) -> Value {
    with(create_body(items), "delivery_option_id", json!(delivery))
}

async fn place(w: &World, body: &Value) -> Reply {
    w.h.send(create_rq(body)).await
}

async fn pickup_id(w: &World) -> String {
    delivery_id(&w.h.pool, "Retiro en Candelaria").await
}

async fn nothing_was_created(w: &World, product: &str, stock_left: i32) {
    assert!(order_ids(&w.h.pool).await.is_empty());
    assert_eq!(sale_count(&w.h.pool).await, 0);
    assert_eq!(stock(&w.h.pool, product).await.0, stock_left);
    assert!(w.h.mailer.sent().is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn the_delivery_cost_follows_the_pricing_and_the_free_from_limit(pool: PgPool) {
    let w = world(pool).await;
    type Case = (
        Value,
        &'static str,
        i64,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
    );
    let cases: Vec<Case> = vec![
        (
            fixed("Moto", 1200.0, None),
            "10.50",
            1,
            "10.50",
            "1200.00",
            "1210.50",
            "fixed",
        ),
        (
            fixed("Moto", 1200.0, Some(20000.0)),
            "19999.99",
            1,
            "19999.99",
            "1200.00",
            "21199.99",
            "fixed",
        ),
        (
            fixed("Moto", 1200.0, Some(20000.0)),
            "20000.00",
            1,
            "20000.00",
            "0.00",
            "20000.00",
            "free",
        ),
        (
            fixed("Moto", 1200.0, Some(20000.0)),
            "10000.00",
            2,
            "20000.00",
            "0.00",
            "20000.00",
            "free",
        ),
        (
            fixed("Moto", 1200.0, Some(20000.0)),
            "20000.01",
            1,
            "20000.01",
            "0.00",
            "20000.01",
            "free",
        ),
        (
            fixed("Moto", 0.3, None),
            "10.10",
            3,
            "30.30",
            "0.30",
            "30.60",
            "fixed",
        ),
        (
            fixed("Moto", 99.99, None),
            "0.01",
            3,
            "0.03",
            "99.99",
            "100.02",
            "fixed",
        ),
        (
            fixed("Moto", 1500.0, Some(100.0)),
            "100.00",
            1,
            "100.00",
            "0.00",
            "100.00",
            "free",
        ),
        (
            delivery("Retiro", "pickup", "free", Value::Null, Value::Null),
            "10.00",
            1,
            "10.00",
            "0.00",
            "10.00",
            "free",
        ),
        (
            delivery("Zona", "shipping", "arrange", Value::Null, Value::Null),
            "10.00",
            2,
            "20.00",
            "0.00",
            "20.00",
            "arrange",
        ),
    ];
    for (n, (option, price, quantity, subtotal, cost, total, pricing)) in
        cases.into_iter().enumerate()
    {
        let name = option["name"].as_str().unwrap().to_string();
        let kind = option["kind"].as_str().unwrap().to_string();
        let id = set_deliveries(&w, vec![option]).await.remove(0);
        let product_id = format!("c{n}");
        product(&w.h.pool, &product_id, price, 50).await;
        let reply = place(
            &w,
            &body_for(json!([item(&product_id, json!(quantity))]), &id),
        )
        .await;
        let order = created_id(&reply);
        let label = format!("{n} {name} {price}x{quantity}");
        let body = reply.json();
        assert_eq!(
            keys_of(&body),
            sorted(&["ok", "order_id", "subtotal", "delivery_cost", "total"]),
            "{label}"
        );
        assert_eq!(
            num(&body["subtotal"]),
            subtotal.parse::<f64>().unwrap(),
            "{label}"
        );
        assert_eq!(
            num(&body["delivery_cost"]),
            cost.parse::<f64>().unwrap(),
            "{label}"
        );
        assert_eq!(
            num(&body["total"]),
            total.parse::<f64>().unwrap(),
            "{label}"
        );
        let stored = delivery_row(&w.h.pool, &order).await;
        assert_eq!(stored["subtotal"], json!(subtotal), "{label}");
        assert_eq!(stored["delivery_cost"], json!(cost), "{label}");
        assert_eq!(stored["total"], json!(total), "{label}");
        assert_eq!(stored["delivery_pricing"], json!(pricing), "{label}");
        assert_eq!(stored["delivery_name"], json!(name), "{label}");
        assert_eq!(stored["delivery_kind"], json!(kind), "{label}");
        let sale = sale_of(&w.h.pool, stored["saleId"].as_str().unwrap()).await;
        assert_eq!(sale["total"], json!(subtotal), "{label}");
        assert_eq!(sale["items"].as_array().unwrap().len(), 1, "{label}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_closed_store_refuses_every_order_and_creates_nothing(pool: PgPool) {
    let w = world(pool).await;
    let ids = set_deliveries(&w, vec![fixed("Moto", 100.0, None)]).await;
    product(&w.h.pool, "p1", "10", 5).await;
    let ana = seed_customer(&w.h.pool, "otra@tienda.com").await;
    let cart = make_cart(&w.h.pool, ana.id, "10.00").await;
    put_line(&w.h.pool, "l1", cart, "p1", 1, false, json!([])).await;
    set_visible(&w, false).await;
    let items = json!([item("p1", json!(1))]);
    let bodies = [
        body_for(items.clone(), &ids[0]),
        body_for(items.clone(), "no-existe"),
        create_body(items),
    ];
    let tokens: [Option<&str>; 3] = [None, Some(&ana.token), Some(&w.admin.token)];
    for body in &bodies {
        for token in tokens {
            let rq = match token {
                Some(t) => create_rq_as(t, body),
                None => create_rq(body),
            };
            assert_app_error(&w.h.send(rq).await, 409, "store_closed", CLOSED);
        }
    }
    nothing_was_created(&w, "p1", 5).await;
    assert_eq!(lines(&w.h.pool, ana.id).await.len(), 1);
    set_visible(&w, true).await;
    created_id(&place(&w, &bodies[0]).await);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_closed_store_still_serves_orders_and_receipts(pool: PgPool) {
    let w = world(pool).await;
    quick_order(&w.h.pool, "mine", Some(w.customer.id), 1).await;
    set_visible(&w, false).await;
    let listed = w.h.authed("GET", MINE, &w.customer.token).await;
    assert_eq!(listed.status.as_u16(), 200, "{}", listed.text());
    assert_eq!(ids_of(&listed.json()["orders"]), ["mine"]);
    let admin = w.get(ADMIN_LIST).await;
    assert_eq!(admin.status.as_u16(), 200, "{}", admin.text());
    assert_eq!(ids_of(&admin.json()["orders"]), ["mine"]);
    let patched = w
        .send_json(
            "PATCH",
            "/api/orders/mine/status",
            &json!({"status": "paid"}),
        )
        .await;
    assert_eq!(patched.status.as_u16(), 200, "{}", patched.text());
    let receipt =
        w.h.send(receipt_rq(
            Some(&w.customer.token),
            "mine",
            &[png_part(png())],
        ))
        .await;
    assert_eq!(receipt.status.as_u16(), 200, "{}", receipt.text());
}

#[sqlx::test(migrations = "./migrations")]
async fn the_delivery_option_is_required_and_must_be_available(pool: PgPool) {
    let w = world(pool).await;
    let ids = set_deliveries(
        &w,
        vec![
            fixed("Moto", 100.0, None),
            fixed("Correo", 200.0, None),
            fixed("Flete", 300.0, None),
        ],
    )
    .await;
    product(&w.h.pool, "p1", "10", 5).await;
    let mut store = admin_store(&w).await;
    store["delivery_options"][1]["active"] = json!(false);
    store["delivery_options"].as_array_mut().unwrap().remove(2);
    save(&w, &store).await;
    let items = json!([item("p1", json!(1))]);

    let missing = place(&w, &create_body(items.clone())).await;
    assert_missing_fields(&missing, &["delivery_option_id"]);
    for unavailable in [ids[1].as_str(), ids[2].as_str(), "no-existe"] {
        let reply = place(&w, &body_for(items.clone(), unavailable)).await;
        assert_app_error(&reply, 409, "delivery_unavailable", UNAVAILABLE);
    }
    nothing_was_created(&w, "p1", 5).await;
    created_id(&place(&w, &body_for(items, &ids[0])).await);
}

#[sqlx::test(migrations = "./migrations")]
async fn without_active_deliveries_the_order_is_arranged_and_the_id_is_ignored(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10", 50).await;
    let items = json!([item("p1", json!(2))]);
    let first = set_deliveries(&w, vec![fixed("Moto", 100.0, None)]).await;
    let mut inactive = admin_store(&w).await;
    inactive["delivery_options"][0]["active"] = json!(false);
    save(&w, &inactive).await;
    let ids: Vec<Option<String>> = vec![None, Some("cualquiera".into()), Some(first[0].clone())];
    let mut placed = 0;
    for stage in 0..2 {
        if stage == 1 {
            set_deliveries(&w, vec![]).await;
        }
        for id in &ids {
            let body = match id {
                Some(id) => body_for(items.clone(), id),
                None => create_body(items.clone()),
            };
            let order = created_id(&place(&w, &body).await);
            placed += 1;
            let stored = delivery_row(&w.h.pool, &order).await;
            assert_eq!(stored["delivery_name"], json!("Entrega a coordinar"));
            assert_eq!(stored["delivery_kind"], json!("shipping"));
            assert_eq!(stored["delivery_pricing"], json!("arrange"));
            assert_eq!(stored["delivery_cost"], json!("0.00"));
            assert_eq!(stored["total"], json!("20.00"));
            assert_eq!(stored["buyer_street"], json!("Calle 123"));
        }
    }
    let listed = w.get(ADMIN_LIST).await.json();
    let orders = listed["orders"].as_array().unwrap();
    assert_eq!(orders.len(), placed);
    for order in orders {
        assert_eq!(
            order["delivery"],
            json!({"name": "Entrega a coordinar", "kind": "shipping", "pricing": "arrange", "cost": "0"})
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn without_active_deliveries_the_address_is_still_required(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10", 5).await;
    set_deliveries(&w, vec![]).await;
    for field in ["street", "city", "postal_code"] {
        let mut body = create_body(json!([item("p1", json!(1))]));
        body["customer"][field] = json!("");
        assert_app_error(
            &place(&w, &body).await,
            400,
            "invalid_customer_data",
            "Datos del cliente inválidos",
        );
    }
    nothing_was_created(&w, "p1", 5).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn a_pickup_order_needs_no_address_and_never_keeps_one(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10", 50).await;
    let pickup = pickup_id(&w).await;
    let items = json!([item("p1", json!(1))]);
    let ana = seed_customer(&w.h.pool, "otra@tienda.com").await;
    set_shipping(&w.h.pool, ana.id).await;
    let variants: Vec<Variant> = vec![
        Box::new(|_| {}),
        Box::new(|c| {
            for field in ["street", "city", "postal_code"] {
                c.as_object_mut().unwrap().remove(field);
            }
        }),
        Box::new(|c| {
            c["street"] = json!("ab");
            c["city"] = json!("");
            c["postal_code"] = json!("1");
        }),
    ];
    for variant in &variants {
        let mut body = body_for(items.clone(), &pickup);
        variant(&mut body["customer"]);
        for token in [None, Some(ana.token.as_str())] {
            let rq = match token {
                Some(t) => create_rq_as(t, &body),
                None => create_rq(&body),
            };
            let order = created_id(&w.h.send(rq).await);
            let stored = delivery_row(&w.h.pool, &order).await;
            assert_eq!(stored["buyer_street"], Value::Null);
            assert_eq!(stored["buyer_city"], Value::Null);
            assert_eq!(stored["buyer_postal_code"], Value::Null);
            assert_eq!(stored["delivery_kind"], json!("pickup"));
        }
    }
    let profile = shipping(&w.h.pool, ana.id).await;
    assert_eq!(profile["shipping_street"], json!("Vieja 1"));
    assert_eq!(profile["shipping_city"], json!("CABA"));
    assert_eq!(profile["shipping_postal_code"], json!("1000"));
    assert_eq!(profile["shipping_province"], json!("Buenos Aires"));
}

#[sqlx::test(migrations = "./migrations")]
async fn name_and_email_are_required_for_pickup_and_the_address_for_shipping(pool: PgPool) {
    let w = world(pool).await;
    product(&w.h.pool, "p1", "10", 5).await;
    let pickup = pickup_id(&w).await;
    let zone = delivery_id(&w.h.pool, "Envío en la zona").await;
    let cases = [
        (&pickup, "name", json!(" A ")),
        (&pickup, "name", Value::Null),
        (&pickup, "email", json!("ana@cliente")),
        (&pickup, "email", json!("")),
        (&zone, "street", json!("ab")),
        (&zone, "city", json!("")),
        (&zone, "postal_code", json!("12")),
        (&zone, "name", json!(" A ")),
        (&zone, "email", json!("ana@cliente")),
    ];
    for (delivery, field, value) in cases {
        let mut body = body_for(json!([item("p1", json!(1))]), delivery);
        body["customer"][field] = value.clone();
        assert_app_error(
            &place(&w, &body).await,
            400,
            "invalid_customer_data",
            "Datos del cliente inválidos",
        );
    }
    nothing_was_created(&w, "p1", 5).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn a_changed_total_is_refused_without_touching_anything(pool: PgPool) {
    let w = world(pool).await;
    let ids = set_deliveries(&w, vec![fixed("Moto", 1200.0, None)]).await;
    product(&w.h.pool, "p1", "10.50", 5).await;
    let ana = seed_customer(&w.h.pool, "otra@tienda.com").await;
    set_shipping(&w.h.pool, ana.id).await;
    let cart = make_cart(&w.h.pool, ana.id, "10.50").await;
    put_line(&w.h.pool, "l1", cart, "p1", 1, false, json!([])).await;
    let profile = shipping(&w.h.pool, ana.id).await;
    for expected in [
        json!(1210.49),
        json!(1210.51),
        json!(10.5),
        json!(0),
        json!(1200),
    ] {
        let body = with(
            body_for(json!([item("p1", json!(1))]), &ids[0]),
            "expected_total",
            expected.clone(),
        );
        for token in [None, Some(ana.token.as_str())] {
            let rq = match token {
                Some(t) => create_rq_as(t, &body),
                None => create_rq(&body),
            };
            let reply = w.h.send(rq).await;
            assert_app_error(&reply, 409, "total_changed", TOTAL_CHANGED);
            let json = reply.json();
            let details = &json["details"];
            assert_eq!(
                keys_of(details),
                sorted(&["subtotal", "delivery_cost", "total"]),
                "{expected}"
            );
            assert_eq!(num(&details["subtotal"]), 10.5);
            assert_eq!(num(&details["delivery_cost"]), 1200.0);
            assert_eq!(num(&details["total"]), 1210.5);
        }
    }
    nothing_was_created(&w, "p1", 5).await;
    assert_eq!(lines(&w.h.pool, ana.id).await.len(), 1);
    assert_eq!(shipping(&w.h.pool, ana.id).await, profile);
    assert_eq!(
        cart_total(&w.h.pool, ana.id).await.as_deref(),
        Some("10.50")
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn an_expected_total_that_matches_or_is_absent_places_the_order(pool: PgPool) {
    let w = world(pool).await;
    let ids = set_deliveries(&w, vec![fixed("Moto", 1200.0, None)]).await;
    product(&w.h.pool, "p1", "10.50", 5).await;
    for expected in [Some(json!(1210.5)), Some(json!(1210.50)), None] {
        let mut body = body_for(json!([item("p1", json!(1))]), &ids[0]);
        if let Some(expected) = expected {
            body["expected_total"] = expected;
        }
        let order = created_id(&place(&w, &body).await);
        assert_eq!(
            delivery_row(&w.h.pool, &order).await["total"],
            json!("1210.50")
        );
    }
    assert_eq!(stock(&w.h.pool, "p1").await.0, 2);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_stock_is_checked_before_the_expected_total(pool: PgPool) {
    let w = world(pool).await;
    let ids = set_deliveries(&w, vec![fixed("Moto", 1200.0, None)]).await;
    product(&w.h.pool, "p1", "10.50", 1).await;
    let body = with(
        body_for(json!([item("p1", json!(2))]), &ids[0]),
        "expected_total",
        json!(1.0),
    );
    let reply = place(&w, &body).await;
    assert_app_error(&reply, 409, "insufficient_stock", "Stock insuficiente");
    nothing_was_created(&w, "p1", 1).await;
}

async fn read_all(w: &World, order: &str) -> (Value, Value, Value, Value, Value) {
    let mine = w.h.authed("GET", MINE, &w.customer.token).await.json();
    let admin = w.get(ADMIN_LIST).await.json();
    let patch = w
        .send_json(
            "PATCH",
            &format!("/api/orders/{order}/status"),
            &json!({"status": "PAID"}),
        )
        .await
        .json();
    let pick = |list: &Value, id: &str| {
        list["orders"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["id"] == json!(id))
            .unwrap()["delivery"]
            .clone()
    };
    (
        pick(&mine, order),
        pick(&mine, "viejo"),
        pick(&admin, order),
        pick(&admin, "viejo"),
        patch["order"]["delivery"].clone(),
    )
}

#[sqlx::test(migrations = "./migrations")]
async fn the_order_keeps_a_copy_of_the_delivery_it_was_made_with(pool: PgPool) {
    let w = world(pool).await;
    let ids = set_deliveries(&w, vec![fixed("Moto", 1500.0, None)]).await;
    product(&w.h.pool, "p1", "10", 50).await;
    quick_order(&w.h.pool, "viejo", Some(w.customer.id), 1).await;
    let body = body_for(json!([item("p1", json!(1))]), &ids[0]);
    let order = created_id(&create_as(&w.h, &w.customer.token, &body).await);
    let expected = json!({"name": "Moto", "kind": "shipping", "pricing": "fixed", "cost": "1500"});
    let before = read_all(&w, &order).await;
    assert_eq!(
        before,
        (
            expected.clone(),
            Value::Null,
            expected.clone(),
            Value::Null,
            expected.clone()
        )
    );

    edit(&w, |store| {
        store["delivery_options"][0]["price"] = json!(2500);
        store["delivery_options"][0]["name"] = json!("Otra cosa");
    })
    .await;
    assert_eq!(read_all(&w, &order).await, before);
    set_deliveries(&w, vec![]).await;
    assert_eq!(read_all(&w, &order).await, before);
    let stored = delivery_row(&w.h.pool, &order).await;
    assert_eq!(stored["delivery_name"], json!("Moto"));
    assert_eq!(stored["delivery_cost"], json!("1500.00"));
    assert_eq!(stored["total"], json!("1510.00"));
}

#[sqlx::test(migrations = "./migrations")]
async fn the_purchase_mail_shows_the_subtotal_the_delivery_and_the_total(pool: PgPool) {
    let w = world(pool).await;
    let ids = set_deliveries(
        &w,
        vec![
            fixed("Moto <b>x</b>", 50.0, None),
            delivery("Retiro", "pickup", "free", Value::Null, Value::Null),
            delivery("Zona", "shipping", "arrange", Value::Null, Value::Null),
            fixed("Gratis desde 20", 50.0, Some(20.0)),
        ],
    )
    .await;
    product(&w.h.pool, "p1", "24", 50).await;
    let cases = [
        (0, "Moto &lt;b&gt;x&lt;/b&gt;", "50,00", "74,00"),
        (1, "Retiro", "Gratis", "24,00"),
        (2, "Zona", "A coordinar", "24,00"),
        (3, "Gratis desde 20", "Gratis", "24,00"),
    ];
    for (n, (index, name, phrase, total)) in cases.into_iter().enumerate() {
        let order =
            created_id(&place(&w, &body_for(json!([item("p1", json!(1))]), &ids[index])).await);
        let html = mail_html(&purchase_mail(&w.h, &order).await);
        for needle in [
            "Subtotal".to_string(),
            "24,00".to_string(),
            format!("Entrega: {name}"),
            phrase.to_string(),
            "Total".to_string(),
            total.to_string(),
        ] {
            assert!(html.contains(&needle), "{n}: falta {needle}: {html}");
        }
        assert!(!html.contains("<b>x</b>"), "{html}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_payment_method_does_not_depend_on_the_delivery(pool: PgPool) {
    let w = world(pool).await;
    let ids = set_deliveries(
        &w,
        vec![
            delivery("Retiro", "pickup", "free", Value::Null, Value::Null),
            fixed("Moto", 100.0, None),
            delivery("Zona", "shipping", "arrange", Value::Null, Value::Null),
        ],
    )
    .await;
    product(&w.h.pool, "p1", "10", 50).await;
    for id in &ids {
        for (sent, stored) in [
            ("efectivo", "EFECTIVO"),
            ("transferencia", "TRANSFERENCIA"),
            ("qr", "QR"),
        ] {
            let mut body = body_for(json!([item("p1", json!(1))]), id);
            body["payment_method"] = json!(sent);
            let order = created_id(&place(&w, &body).await);
            let row = delivery_row(&w.h.pool, &order).await;
            assert_eq!(row["payment_method"], json!(stored), "{id} {sent}");
            let sale = sale_of(&w.h.pool, row["saleId"].as_str().unwrap()).await;
            assert_eq!(sale["payment_method"], json!(stored), "{id} {sent}");
        }
    }
}
