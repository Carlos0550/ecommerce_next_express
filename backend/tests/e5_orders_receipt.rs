mod common;

use common::e1::*;
use common::e3::*;
use common::e5::*;
use common::*;
use serde_json::json;
use sqlx::PgPool;

async fn receipts_world(h: Harness) -> World {
    let w = world_with(h).await;
    quick_order(&w.h.pool, "guest", None, 1).await;
    quick_order(&w.h.pool, "mine", Some(w.customer.id), 2).await;
    quick_order(&w.h.pool, "boss", Some(w.admin.id), 3).await;
    let mut cash = OrderSeed::new("cash", "2025-03-04T10:04:00.000Z");
    cash.payment_method = "EFECTIVO";
    seed_order(&w.h.pool, &cash).await;
    let mut lower = OrderSeed::new("lower", "2025-03-04T10:05:00.000Z");
    lower.payment_method = "transferencia";
    seed_order(&w.h.pool, &lower).await;
    w
}

fn assert_stored_receipt(w: &World, reply: &Reply, order: &str, data: &[u8], content_type: &str) {
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let body = reply.json();
    assert_eq!(keys_of(&body), sorted(&["ok", "path"]));
    assert_eq!(body["ok"], json!(true));
    let path = body["path"].as_str().unwrap();
    let millis = path
        .strip_prefix(&format!("receipt-{order}-"))
        .unwrap_or_else(|| panic!("{path}"));
    assert_eq!(millis.len(), 13, "{path}");
    assert!(millis.chars().all(|c| c.is_ascii_digit()), "{path}");
    let stored =
        w.h.storage
            .get(&format!("comprobantes/{path}"))
            .unwrap_or_else(|| panic!("no está en comprobantes: {:?}", w.h.storage.keys()));
    assert_eq!(stored, (data.to_vec(), content_type.to_string()));
}

async fn receipt_path(w: &World, order: &str) -> serde_json::Value {
    row(&w.h.pool, order).await["transfer_receipt_path"].clone()
}

#[sqlx::test(migrations = "./migrations")]
async fn anyone_with_the_id_uploads_a_guest_receipt(pool: PgPool) {
    let w = receipts_world(Harness::new(pool)).await;
    let reply =
        w.h.send(receipt_rq(None, "guest", &[png_part(png())]))
            .await;
    assert_stored_receipt(&w, &reply, "guest", &png(), "image/png");
    assert_eq!(receipt_path(&w, "guest").await, reply.json()["path"]);
    let bad_token =
        w.h.send(receipt_rq(
            Some("no-es-jwt"),
            "lower",
            &[file_part("file", "r.JPG", "image/jpeg", jpeg())],
        ))
        .await;
    assert_stored_receipt(&w, &bad_token, "lower", &jpeg(), "image/jpeg");
}

#[sqlx::test(migrations = "./migrations")]
async fn owners_and_admins_upload_receipts_of_user_orders(pool: PgPool) {
    let w = receipts_world(Harness::new(pool)).await;
    let own =
        w.h.send(receipt_rq(
            Some(&w.customer.token),
            "mine",
            &[png_part(png())],
        ))
        .await;
    assert_stored_receipt(&w, &own, "mine", &png(), "image/png");
    let admin =
        w.h.send(receipt_rq(Some(&w.admin.token), "mine", &[png_part(gif())]))
            .await;
    assert_stored_receipt(&w, &admin, "mine", &gif(), "image/png");
    assert_eq!(receipt_path(&w, "mine").await, admin.json()["path"]);
    let admin_guest =
        w.h.send(receipt_rq(
            Some(&w.admin.token),
            "guest",
            &[png_part(png())],
        ))
        .await;
    assert_stored_receipt(&w, &admin_guest, "guest", &png(), "image/png");
}

#[sqlx::test(migrations = "./migrations")]
async fn strangers_cannot_upload_receipts_of_user_orders(pool: PgPool) {
    let w = receipts_world(Harness::new(pool)).await;
    let other = seed_customer(&w.h.pool, "otra@tienda.com").await;
    for (token, order) in [
        (None, "mine"),
        (Some(other.token.as_str()), "mine"),
        (Some(w.customer.token.as_str()), "boss"),
        (Some(w.customer.token.as_str()), "guest"),
    ] {
        let reply = w.h.send(receipt_rq(token, order, &[png_part(png())])).await;
        assert_forbidden(&reply);
        assert_eq!(receipt_path(&w, order).await, serde_json::Value::Null);
    }
    assert!(w.h.storage.keys().is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn only_transfer_orders_take_a_receipt(pool: PgPool) {
    let w = receipts_world(Harness::new(pool)).await;
    let reply = w.h.send(receipt_rq(None, "cash", &[png_part(png())])).await;
    assert_app_error(
        &reply,
        400,
        "invalid_payment_method",
        "Método de pago inválido",
    );
    assert!(w.h.storage.keys().is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn order_checks_come_in_node_order(pool: PgPool) {
    let w = receipts_world(Harness::new(pool)).await;
    assert_order_not_found(
        &w.h.send(receipt_rq(None, "missing", &[png_part(png())]))
            .await,
    );
    assert_forbidden(&w.h.send(receipt_rq(None, "mine", &[])).await);
    assert_app_error(
        &w.h.send(receipt_rq(None, "cash", &[])).await,
        400,
        "invalid_payment_method",
        "Método de pago inválido",
    );
    assert_missing_fields(
        &w.h.send(receipt_rq(None, "guest", &[text_part("nota", "hola")]))
            .await,
        &["file"],
    );
    let plain =
        w.h.send(json_rq(
            "POST",
            &receipt_uri("guest"),
            &json!({"file": "x"}),
        ))
        .await;
    assert_missing_fields(&plain, &["file"]);
}

#[sqlx::test(migrations = "./migrations")]
async fn file_errors_come_before_the_order(pool: PgPool) {
    let w = receipts_world(Harness::new(pool)).await;
    let not_an_image =
        w.h.send(receipt_rq(
            None,
            "missing",
            &[png_part(b"hola mundo".to_vec())],
        ))
        .await;
    assert_eq!(not_an_image.status.as_u16(), 400, "{}", not_an_image.text());
    assert_eq!(
        not_an_image.json(),
        json!({"ok": false, "error": "invalid_file_type", "message": "El contenido del archivo no coincide con un formato de imagen permitido"})
    );
    let wrong_field =
        w.h.send(receipt_rq(
            None,
            "missing",
            &[file_part("image", "c.png", "image/png", png())],
        ))
        .await;
    assert_plain_error(&wrong_field, "Error al subir imagen", "Unexpected field");
    let pdf =
        w.h.send(receipt_rq(
            None,
            "mine",
            &[file_part("file", "c.pdf", "image/png", png())],
        ))
        .await;
    assert_plain_error(
        &pdf,
        "Formato inválido",
        "Formato de imagen no permitido. Use: .jpg, .jpeg, .png, .gif, .webp",
    );
    let text =
        w.h.send(receipt_rq(
            None,
            "cash",
            &[file_part("file", "c.png", "text/plain", png())],
        ))
        .await;
    assert_plain_error(
        &text,
        "Formato inválido",
        "Solo se permiten archivos de imagen",
    );
    let huge =
        w.h.send(receipt_rq(
            None,
            "missing",
            &[png_part(padded(png(), 30 * 1024 * 1024 + 1))],
        ))
        .await;
    assert_plain_error(
        &huge,
        "Imagen demasiado grande",
        "El tamaño de la imagen excede el límite de 30MB",
    );
    assert!(w.h.storage.keys().is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn a_failing_storage_keeps_the_order_untouched(pool: PgPool) {
    let w = receipts_world(Harness::with_storage(
        dev_config(),
        pool,
        MemStorage::failing(),
    ))
    .await;
    let reply =
        w.h.send(receipt_rq(None, "guest", &[png_part(png())]))
            .await;
    assert_app_error(
        &reply,
        500,
        "receipt_upload_failed",
        "Error al subir el comprobante",
    );
    assert_eq!(receipt_path(&w, "guest").await, serde_json::Value::Null);
}

#[sqlx::test(migrations = "./migrations")]
async fn in_production_the_upload_failure_message_is_hidden(pool: PgPool) {
    let w = receipts_world(Harness::with_storage(
        prod_config(),
        pool,
        MemStorage::failing(),
    ))
    .await;
    let reply =
        w.h.send(receipt_rq(None, "guest", &[png_part(png())]))
            .await;
    assert_app_error(
        &reply,
        500,
        "receipt_upload_failed",
        "Error en el procesamiento",
    );
}

async fn with_paths(w: &World) {
    sqlx::query(
        r#"UPDATE "Orders" SET transfer_receipt_path = CASE id
             WHEN 'mine' THEN 'receipt-mine-1700000000000'
             WHEN 'boss' THEN 'receipt-boss-1700000000001'
             WHEN 'guest' THEN 'receipt-guest-1700000000002'
             WHEN 'cash' THEN 'receipt-cash-1700000000003'
             WHEN 'lower' THEN '' END"#,
    )
    .execute(&w.h.pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn owners_and_admins_get_a_signed_receipt_url(pool: PgPool) {
    let w = receipts_world(Harness::new(pool)).await;
    with_paths(&w).await;
    for (token, order, path) in [
        (&w.customer.token, "mine", "receipt-mine-1700000000000"),
        (&w.admin.token, "mine", "receipt-mine-1700000000000"),
        (&w.admin.token, "guest", "receipt-guest-1700000000002"),
        (&w.admin.token, "cash", "receipt-cash-1700000000003"),
    ] {
        let reply = w.h.authed("GET", &receipt_uri(order), token).await;
        assert_eq!(reply.status.as_u16(), 200, "{order}: {}", reply.text());
        assert_eq!(
            reply.json(),
            json!({"ok": true, "url": format!("http://storage.test/signed/{path}?expires=3600")})
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn reading_a_receipt_checks_session_order_owner_and_path(pool: PgPool) {
    let w = receipts_world(Harness::new(pool)).await;
    with_paths(&w).await;
    assert_auth_error(
        &w.anonymous(&receipt_uri("guest")).await,
        401,
        "missing_bearer_token",
    );
    assert_order_not_found(
        &w.h.authed("GET", &receipt_uri("missing"), &w.admin.token)
            .await,
    );
    for order in ["guest", "boss"] {
        assert_forbidden(
            &w.h.authed("GET", &receipt_uri(order), &w.customer.token)
                .await,
        );
    }
    assert_app_error(
        &w.h.authed("GET", &receipt_uri("lower"), &w.admin.token)
            .await,
        404,
        "receipt_not_found",
        "Comprobante no encontrado",
    );
    sqlx::query(r#"UPDATE "Orders" SET transfer_receipt_path = NULL WHERE id = 'mine'"#)
        .execute(&w.h.pool)
        .await
        .unwrap();
    assert_app_error(
        &w.h.authed("GET", &receipt_uri("mine"), &w.customer.token)
            .await,
        404,
        "receipt_not_found",
        "Comprobante no encontrado",
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_failing_signer_is_a_server_error(pool: PgPool) {
    let w = receipts_world(Harness::with_storage(
        dev_config(),
        pool,
        MemStorage::failing(),
    ))
    .await;
    with_paths(&w).await;
    let reply =
        w.h.authed("GET", &receipt_uri("mine"), &w.customer.token)
            .await;
    assert_app_error(
        &reply,
        500,
        "signed_url_failed",
        "Error al generar la URL firmada",
    );
}
