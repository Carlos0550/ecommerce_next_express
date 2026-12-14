mod common;

use common::e1::*;
use common::e2::*;
use common::e3::*;
use common::e4::{wait_for_log, wait_for_mails, wait_for_warn};
use common::e5::*;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;

async fn two_products(pool: &PgPool) {
    product(pool, "p1", "10.50", 5).await;
    product(pool, "p2", "3.00", 1).await;
}

fn snapshot(id: &str, price: Value, quantity: i64, options: Value, stock: i64) -> Value {
    json!({
        "id": id,
        "title": format!("Producto {id}"),
        "price": price,
        "quantity": quantity,
        "options": options,
        "stock": stock,
    })
}

#[sqlx::test(migrations = "./migrations")]
async fn a_guest_order_is_stored_with_a_snapshot_and_discounts_stock(pool: PgPool) {
    let h = Harness::new(pool);
    two_products(&h.pool).await;
    let reply = create(
        &h,
        &create_body(json!([item("p1", json!(2)), item("p2", json!(1))])),
    )
    .await;
    let id = created_id(&reply);
    let body = reply.json();
    assert_eq!(keys_of(&body), sorted(&["ok", "order_id", "total"]));
    assert_eq!(body["ok"], json!(true));
    assert!(looks_like_cuid(&body["order_id"]), "{body}");
    assert!(reply.text().contains(r#""total":24"#), "{}", reply.text());
    assert!(!reply.text().contains(r#""total":24."#), "{}", reply.text());

    let stored = row(&h.pool, &id).await;
    let sale_id = stored["saleId"].as_str().expect("saleId").to_string();
    assert_eq!(
        stored,
        json!({
            "userId": null,
            "items": [
                snapshot("p1", json!(10.5), 2, json!([]), 5),
                snapshot("p2", json!(3), 1, json!([]), 1),
            ],
            "total": "24.00",
            "subtotal": "24.00",
            "payment_method": "TRANSFERENCIA",
            "buyer_email": "ana@cliente.test",
            "buyer_name": "Ana Gómez",
            "buyer_phone": "1155550000",
            "buyer_street": "Calle 123",
            "buyer_city": "Rosario",
            "buyer_postal_code": "2000",
            "buyer_province": "Santa Fe",
            "saleId": sale_id,
            "transfer_receipt_path": null,
            "status": "PENDING",
        })
    );
    assert_eq!(stock(&h.pool, "p1").await, (3, "active".to_string()));
    assert_eq!(stock(&h.pool, "p2").await, (0, "out_stock".to_string()));

    let sale = sale_of(&h.pool, &sale_id).await;
    assert_eq!(sale["source"], json!("WEB"));
    assert_eq!(sale["payment_method"], json!("TRANSFERENCIA"));
    assert_eq!(sale["userId"], Value::Null);
    assert_eq!(sale["total"], json!("24.00"));
    let quantities: Vec<(String, i64)> = sale["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| {
            (
                i["id"].as_str().unwrap().to_string(),
                i["quantity"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        quantities,
        vec![("p1".to_string(), 2), ("p2".to_string(), 1)]
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn the_payment_method_is_trimmed_and_upper_cased(pool: PgPool) {
    let h = Harness::new(pool);
    product(&h.pool, "p1", "10", 50).await;
    for (sent, stored) in [
        ("en_local", "EFECTIVO"),
        (" En_Local ", "EFECTIVO"),
        ("efectivo", "EFECTIVO"),
        (" qr ", "QR"),
        ("Tarjeta", "TARJETA"),
    ] {
        let mut body = create_body(json!([item("p1", json!(1))]));
        body["payment_method"] = json!(sent);
        let id = created_id(&create(&h, &body).await);
        let stored_row = row(&h.pool, &id).await;
        assert_eq!(stored_row["payment_method"], json!(stored), "{sent}");
        let sale = sale_of(&h.pool, stored_row["saleId"].as_str().unwrap()).await;
        assert_eq!(sale["payment_method"], json!(stored), "{sent}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn an_unknown_payment_method_keeps_the_order_without_a_sale(pool: PgPool) {
    let (logs, _guard) = capture();
    let h = Harness::new(pool);
    product(&h.pool, "p1", "10", 5).await;
    let mut body = create_body(json!([item("p1", json!(2))]));
    body["payment_method"] = json!("mercadopago");
    let id = created_id(&create(&h, &body).await);
    let warn = wait_for_warn(&logs).await;
    assert_eq!(warn["fields"]["message"], json!("order_sale_link_failed"));
    assert_eq!(warn["fields"]["orderId"], json!(id));
    let stored = row(&h.pool, &id).await;
    assert_eq!(stored["payment_method"], json!("MERCADOPAGO"));
    assert_eq!(stored["saleId"], Value::Null);
    assert_eq!(sale_count(&h.pool).await, 0);
    assert_eq!(stock(&h.pool, "p1").await.0, 3);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_signed_in_customer_gets_the_order_shipping_and_an_empty_cart(pool: PgPool) {
    let h = Harness::new(pool);
    let ana = seed_customer(&h.pool, "ana@tienda.com").await;
    let other = seed_customer(&h.pool, "otra@tienda.com").await;
    two_products(&h.pool).await;
    let cart = make_cart(&h.pool, ana.id, "31.50").await;
    put_line(&h.pool, "l1", cart, "p1", 3, false, json!([])).await;
    let other_cart = make_cart(&h.pool, other.id, "3.00").await;
    put_line(&h.pool, "l2", other_cart, "p2", 1, false, json!([])).await;

    let reply = h
        .send(create_rq_as(
            &ana.token,
            &create_body(json!([item("p1", json!(1))])),
        ))
        .await;
    let id = created_id(&reply);
    let stored = row(&h.pool, &id).await;
    assert_eq!(stored["userId"], json!(ana.id));
    assert_eq!(
        shipping(&h.pool, ana.id).await,
        json!({
            "phone": "1155550000",
            "shipping_street": "Calle 123",
            "shipping_postal_code": "2000",
            "shipping_city": "Rosario",
            "shipping_province": "Santa Fe",
        })
    );
    assert!(lines(&h.pool, ana.id).await.is_empty());
    assert_eq!(cart_total(&h.pool, ana.id).await.as_deref(), Some("0.00"));
    assert_eq!(lines(&h.pool, other.id).await.len(), 1);
    assert_eq!(cart_total(&h.pool, other.id).await.as_deref(), Some("3.00"));
    let sale = sale_of(&h.pool, stored["saleId"].as_str().unwrap()).await;
    assert_eq!(sale["userId"], json!(ana.id));
}

#[sqlx::test(migrations = "./migrations")]
async fn empty_optional_customer_fields_keep_the_saved_shipping(pool: PgPool) {
    let h = Harness::new(pool);
    let ana = seed_customer(&h.pool, "ana@tienda.com").await;
    set_shipping(&h.pool, ana.id).await;
    product(&h.pool, "p1", "10", 5).await;
    let mut body = create_body(json!([item("p1", json!(1))]));
    body["customer"]["phone"] = json!("");
    body["customer"].as_object_mut().unwrap().remove("province");
    let id = created_id(&h.send(create_rq_as(&ana.token, &body)).await);
    assert_eq!(
        shipping(&h.pool, ana.id).await,
        json!({
            "phone": "1100000000",
            "shipping_street": "Calle 123",
            "shipping_postal_code": "2000",
            "shipping_city": "Rosario",
            "shipping_province": "Buenos Aires",
        })
    );
    let stored = row(&h.pool, &id).await;
    assert_eq!(stored["buyer_phone"], Value::Null);
    assert_eq!(stored["buyer_province"], Value::Null);
    assert_eq!(cart_count(&h.pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_bad_token_places_a_guest_order(pool: PgPool) {
    let h = Harness::new(pool);
    product(&h.pool, "p1", "10", 5).await;
    for header in ["Bearer no-es-un-jwt", "Basic abc"] {
        let reply = h
            .send(
                create_rq(&create_body(json!([item("p1", json!(1))])))
                    .header("authorization", header),
            )
            .await;
        let id = created_id(&reply);
        assert_eq!(row(&h.pool, &id).await["userId"], Value::Null, "{header}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn inactive_or_missing_users_order_as_guests(pool: PgPool) {
    let h = Harness::new(pool);
    let off = seed_customer(&h.pool, "off@tienda.com").await;
    set_shipping(&h.pool, off.id).await;
    set_active(&h.pool, off.id, false).await;
    product(&h.pool, "p1", "10", 5).await;
    let body = create_body(json!([item("p1", json!(1))]));
    let first = created_id(&h.send(create_rq_as(&off.token, &body)).await);
    let ghost = node_token(9999, "ghost@tienda.com", "ghost", "CUSTOMER");
    let second = created_id(&h.send(create_rq_as(&ghost, &body)).await);
    for id in [first, second] {
        assert_eq!(row(&h.pool, &id).await["userId"], Value::Null);
    }
    assert_eq!(
        shipping(&h.pool, off.id).await["shipping_city"],
        json!("CABA")
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn missing_items_or_payment_method_are_reported_in_order(pool: PgPool) {
    let h = Harness::new(pool);
    product(&h.pool, "p1", "10", 5).await;
    let cases: Vec<(Value, &[&str])> = vec![
        (
            json!({"payment_method": "qr", "customer": customer()}),
            &["items"],
        ),
        (
            json!({"items": [], "payment_method": "qr", "customer": customer()}),
            &["items"],
        ),
        (
            json!({"items": {"product_id": "p1"}, "payment_method": "qr", "customer": customer()}),
            &["items"],
        ),
        (json!({}), &["items"]),
        (
            json!({"items": [{"product_id": "p1"}], "customer": customer()}),
            &["payment_method"],
        ),
        (
            json!({"items": [{"product_id": "p1"}], "payment_method": "   ", "customer": customer()}),
            &["payment_method"],
        ),
        (
            json!({"items": [{"product_id": "p1"}], "payment_method": 0, "customer": customer()}),
            &["payment_method"],
        ),
    ];
    for (body, fields) in cases {
        let reply = create(&h, &body).await;
        assert_missing_fields(&reply, fields);
    }
    assert!(order_ids(&h.pool).await.is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn invalid_customer_data_is_rejected_without_details(pool: PgPool) {
    let h = Harness::new(pool);
    product(&h.pool, "p1", "10", 5).await;
    for (field, value) in [
        ("name", json!(" A ")),
        ("name", Value::Null),
        ("email", json!("ana@cliente")),
        ("email", json!("an a@cliente.test")),
        ("email", json!("ana@@cliente.test")),
        ("street", json!("ab")),
        ("city", json!("R")),
        ("postal_code", json!("12")),
        ("postal_code", json!(0)),
    ] {
        let mut body = create_body(json!([item("p1", json!(1))]));
        body["customer"][field] = value.clone();
        let reply = create(&h, &body).await;
        assert_app_error(
            &reply,
            400,
            "invalid_customer_data",
            "Datos del cliente inválidos",
        );
        assert!(
            reply.json().get("details").is_none(),
            "{field} {value}: {}",
            reply.text()
        );
    }
    assert!(order_ids(&h.pool).await.is_empty());
    assert_eq!(stock(&h.pool, "p1").await.0, 5);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_missing_customer_is_invalid_customer_data(pool: PgPool) {
    let h = Harness::new(pool);
    product(&h.pool, "p1", "10", 5).await;
    for customer in [None, Some(json!("ana")), Some(Value::Null)] {
        let mut body = json!({"items": [item("p1", json!(1))], "payment_method": "qr"});
        if let Some(customer) = customer {
            body["customer"] = customer;
        }
        let reply = create(&h, &body).await;
        assert_app_error(
            &reply,
            400,
            "invalid_customer_data",
            "Datos del cliente inválidos",
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn customer_numbers_are_read_as_text(pool: PgPool) {
    let h = Harness::new(pool);
    product(&h.pool, "p1", "10", 5).await;
    let mut body = create_body(json!([item("p1", json!(1))]));
    body["customer"]["postal_code"] = json!(2000);
    body["customer"]["phone"] = json!(1155);
    body["customer"]["name"] = json!(42);
    let id = created_id(&create(&h, &body).await);
    let stored = row(&h.pool, &id).await;
    assert_eq!(stored["buyer_postal_code"], json!("2000"));
    assert_eq!(stored["buyer_phone"], json!("1155"));
    assert_eq!(stored["buyer_name"], json!("42"));
}

#[sqlx::test(migrations = "./migrations")]
async fn unknown_products_are_listed(pool: PgPool) {
    let h = Harness::new(pool);
    product(&h.pool, "p1", "10", 5).await;
    for (items, missing) in [
        (
            json!([item("x1", json!(1)), item("x2", json!(1))]),
            json!(["x1", "x2"]),
        ),
        (
            json!([item("p1", json!(1)), item("x2", json!(1))]),
            json!(["x2"]),
        ),
        (
            json!([
                item("x2", json!(1)),
                item("p1", json!(1)),
                item("x2", json!(3))
            ]),
            json!(["x2", "x2"]),
        ),
        (
            json!([item("p1", json!(1)), {"product_id": 7, "quantity": 1}]),
            json!(["7"]),
        ),
    ] {
        let reply = create(&h, &create_body(items)).await;
        assert_app_error(&reply, 400, "invalid_products", "Productos inválidos");
        assert_eq!(
            reply.json()["details"],
            json!({ "missing_product_ids": missing })
        );
    }
    assert!(order_ids(&h.pool).await.is_empty());
    assert_eq!(stock(&h.pool, "p1").await.0, 5);
}

#[sqlx::test(migrations = "./migrations")]
async fn any_existing_product_can_be_ordered(pool: PgPool) {
    let h = Harness::new(pool);
    product_with(&h.pool, "draft", "1", 2, "draft", true).await;
    product_with(&h.pool, "off", "1", 2, "active", false).await;
    product(&h.pool, "gone", "1", 2).await;
    soft_delete_product(&h.pool, "gone").await;
    let reply = create(
        &h,
        &create_body(json!([
            item("draft", json!(1)),
            item("off", json!(1)),
            item("gone", json!(2)),
        ])),
    )
    .await;
    created_id(&reply);
    assert_eq!(stock(&h.pool, "draft").await, (1, "draft".to_string()));
    assert_eq!(stock(&h.pool, "off").await, (1, "active".to_string()));
    assert_eq!(stock(&h.pool, "gone").await, (0, "out_stock".to_string()));
}

#[sqlx::test(migrations = "./migrations")]
async fn a_line_above_its_stock_is_rejected_before_writing(pool: PgPool) {
    let h = Harness::new(pool);
    two_products(&h.pool).await;
    product(&h.pool, "p3", "1", 0).await;
    let reply = create(
        &h,
        &create_body(json!([
            item("p2", json!(2)),
            item("p1", json!(1)),
            item("p3", json!(1)),
        ])),
    )
    .await;
    assert_app_error(&reply, 409, "insufficient_stock", "Stock insuficiente");
    assert_eq!(
        reply.json()["details"],
        json!({"out_of_stock": [
            {"product_id": "p2", "title": "Producto p2", "available": 1, "requested": 2},
            {"product_id": "p3", "title": "Producto p3", "available": 0, "requested": 1},
        ]})
    );
    assert!(order_ids(&h.pool).await.is_empty());
    assert_eq!(stock(&h.pool, "p1").await.0, 5);
    assert_eq!(stock(&h.pool, "p2").await.0, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn repeated_lines_are_summed_and_roll_back_everything_when_short(pool: PgPool) {
    let h = Harness::new(pool);
    let ana = seed_customer(&h.pool, "ana@tienda.com").await;
    set_shipping(&h.pool, ana.id).await;
    product(&h.pool, "p1", "10", 3).await;
    product(&h.pool, "p2", "5", 4).await;
    let cart = make_cart(&h.pool, ana.id, "10.00").await;
    put_line(&h.pool, "l1", cart, "p1", 1, false, json!([])).await;
    let reply = h
        .send(create_rq_as(
            &ana.token,
            &create_body(json!([
                item("p2", json!(1)),
                item("p1", json!(2)),
                item("p1", json!(2)),
            ])),
        ))
        .await;
    assert_app_error(&reply, 409, "conflict", "insufficient_stock");
    assert_eq!(
        reply.json()["details"],
        json!({"product_id": "p1", "requested": 4})
    );
    assert!(order_ids(&h.pool).await.is_empty());
    assert_eq!(stock(&h.pool, "p1").await, (3, "active".to_string()));
    assert_eq!(stock(&h.pool, "p2").await, (4, "active".to_string()));
    assert_eq!(lines(&h.pool, ana.id).await.len(), 1);
    assert_eq!(
        shipping(&h.pool, ana.id).await["shipping_city"],
        json!("CABA")
    );
    assert_eq!(sale_count(&h.pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn repeated_lines_within_stock_discount_the_sum(pool: PgPool) {
    let h = Harness::new(pool);
    product(&h.pool, "p1", "2.25", 4).await;
    let reply = create(
        &h,
        &create_body(json!([item("p1", json!(1)), item("p1", json!(3))])),
    )
    .await;
    let id = created_id(&reply);
    assert!(reply.text().contains(r#""total":9"#), "{}", reply.text());
    assert_eq!(stock(&h.pool, "p1").await, (0, "out_stock".to_string()));
    let stored = row(&h.pool, &id).await;
    assert_eq!(stored["total"], json!("9.00"));
    assert_eq!(stored["items"].as_array().unwrap().len(), 2);
}

#[sqlx::test(migrations = "./migrations")]
async fn quantities_default_to_one(pool: PgPool) {
    let h = Harness::new(pool);
    for (n, (quantity, expected)) in [
        (json!(0), 1),
        (json!("abc"), 1),
        (json!(-3), 1),
        (Value::Null, 1),
        (json!("2"), 2),
        (json!(3), 3),
    ]
    .into_iter()
    .enumerate()
    {
        let id = format!("q{n}");
        product(&h.pool, &id, "10", 5).await;
        let order =
            created_id(&create(&h, &create_body(json!([item(&id, quantity.clone())]))).await);
        let stored = row(&h.pool, &order).await;
        assert_eq!(
            stored["items"][0]["quantity"],
            json!(expected),
            "{quantity}"
        );
        assert_eq!(stock(&h.pool, &id).await.0, 5 - expected, "{quantity}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_missing_quantity_counts_as_one(pool: PgPool) {
    let h = Harness::new(pool);
    product(&h.pool, "p1", "10", 5).await;
    let id = created_id(&create(&h, &create_body(json!([{"product_id": "p1"}]))).await);
    assert_eq!(row(&h.pool, &id).await["items"][0]["quantity"], json!(1));
    assert_eq!(stock(&h.pool, "p1").await.0, 4);
}

#[sqlx::test(migrations = "./migrations")]
async fn quantities_that_are_not_stock_integers_write_nothing(pool: PgPool) {
    let h = Harness::new(pool);
    product(&h.pool, "p1", "10", 2_000_000_000).await;
    let reply = create(&h, &create_body(json!([item("p1", json!(2.5))]))).await;
    assert_db_validation(&reply);
    let huge = create(
        &h,
        &create_body(json!([item("p1", json!(10_000_000_000_i64))])),
    )
    .await;
    assert_app_error(&huge, 409, "insufficient_stock", "Stock insuficiente");
    assert_eq!(
        huge.json()["details"]["out_of_stock"][0]["requested"],
        json!(10_000_000_000_i64)
    );
    assert!(order_ids(&h.pool).await.is_empty());
    assert_eq!(stock(&h.pool, "p1").await.0, 2_000_000_000);
    assert_eq!(sale_count(&h.pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn options_travel_to_the_snapshot_and_the_sale(pool: PgPool) {
    let h = Harness::new(pool);
    product(&h.pool, "p1", "10", 5).await;
    let options = json!([{"name": "Talle", "value": "M"}]);
    let id = created_id(
        &create(
            &h,
            &create_body(json!([{"product_id": "p1", "quantity": 1, "options": options}])),
        )
        .await,
    );
    let stored = row(&h.pool, &id).await;
    assert_eq!(stored["items"][0]["options"], options);
    let sale = sale_of(&h.pool, stored["saleId"].as_str().unwrap()).await;
    assert_eq!(sale["items"][0]["options"], options);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_null_item_is_an_internal_error(pool: PgPool) {
    let h = Harness::new(pool);
    product(&h.pool, "p1", "10", 5).await;
    let reply = create(
        &h,
        &json!({"items": [null], "payment_method": "qr", "customer": customer()}),
    )
    .await;
    assert_eq!(reply.status.as_u16(), 500, "{}", reply.text());
    assert_eq!(reply.json()["error"], json!("internal_error"));
    assert!(order_ids(&h.pool).await.is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn the_buyer_gets_a_purchase_mail(pool: PgPool) {
    let h = Harness::new(pool);
    seed_business(&h.pool, "Cinnamon Store", "kuromi").await;
    two_products(&h.pool).await;
    let reply = create(
        &h,
        &create_body(json!([item("p1", json!(2)), item("p2", json!(1))])),
    )
    .await;
    let id = created_id(&reply);
    let mails = wait_for_mails(&h, 1).await;
    assert_eq!(mails.len(), 1);
    let mail = &mails[0];
    assert_eq!(mail.to, vec!["ana@cliente.test".to_string()]);
    assert_eq!(mail.subject, format!("Confirmación de compra #{id}"));
    let html = mail_html(mail);
    for needle in [
        id.as_str(),
        "Producto p1 x2",
        "Producto p2 x1",
        "21,00",
        "24,00",
        "transferencia",
        "Ana Gómez",
        "ana@cliente.test",
        "Cinnamon Store",
    ] {
        assert!(html.contains(needle), "falta {needle}: {html}");
    }
    assert!(!html.contains("{{"), "{html}");
}

#[sqlx::test(migrations = "./migrations")]
async fn titles_in_the_purchase_mail_are_escaped(pool: PgPool) {
    let h = Harness::new(pool);
    product(&h.pool, "p1", "10", 5).await;
    set_product(&h.pool, "p1", "title", "'<b>Remera</b>'").await;
    created_id(&create(&h, &create_body(json!([item("p1", json!(1))]))).await);
    let html = mail_html(&wait_for_mails(&h, 1).await[0]);
    assert!(html.contains("&lt;b&gt;Remera&lt;/b&gt; x1"), "{html}");
    assert!(!html.contains("<b>Remera"), "{html}");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_failing_mailer_does_not_change_the_answer(pool: PgPool) {
    let (logs, _guard) = capture();
    let h = Harness::with_mailer(pool, MemMailer::failing());
    product(&h.pool, "p1", "10", 5).await;
    let id = created_id(&create(&h, &create_body(json!([item("p1", json!(1))]))).await);
    wait_for_log(&logs, "order_notify_failed").await;
    assert!(row(&h.pool, &id).await["saleId"].is_string());
}
