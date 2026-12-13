mod common;

use common::e1::*;
use common::e3::*;
use common::e6::*;
use serde_json::{Value, json};
use sqlx::PgPool;

async fn con_deuda(w: &World, precio: &str) {
    let pool = &w.h.pool;
    cliente(pool, "ana", "Ana", "+541111111111", 1).await;
    ciclo(pool, "c", "ana", "ABIERTO", "now() - interval '20 days'").await;
    deuda(pool, "d", "c", 1, precio, &day(pool, -10).await).await;
}

fn pagar(monto: Value, fecha: &str) -> Value {
    json!({"monto": monto, "payment_method": "TRANSFERENCIA", "fecha": fecha})
}

async fn post_pago(w: &World, ciclo: &str, body: &Value) -> common::Reply {
    w.send_json("POST", &url(&format!("/ciclos/{ciclo}/pagos")), body)
        .await
}

#[sqlx::test(migrations = "./migrations")]
async fn a_partial_payment_is_stored_and_keeps_the_cycle_open(pool: PgPool) {
    let w = world(pool).await;
    con_deuda(&w, "1000").await;
    let hoy = day(&w.h.pool, 0).await;
    let mut body = pagar(json!("250.5"), &hoy);
    body["notas"] = json!(" seña ");
    let reply = post_pago(&w, "c", &body).await;
    assert_eq!(reply.status.as_u16(), 201, "{}", reply.text());
    let body = reply.json();
    assert_eq!(keys_of(&body), sorted(&["ok", "item"]));
    let item = &body["item"];
    assert_eq!(keys_of(item), sorted(&PAGO_KEYS));
    assert_eq!(item["cicloId"], json!("c"));
    assert_eq!(item["monto"], json!("250.5"));
    assert_eq!(item["payment_method"], json!("TRANSFERENCIA"));
    assert_eq!(item["fecha"], json!(format!("{hoy}T00:00:00.000Z")));
    assert_eq!(item["notas"], json!("seña"));
    assert_eq!(item["is_active"], json!(true));
    assert_eq!(item["deleted_at"], Value::Null);
    assert_eq!(estado(&w.h.pool, "c").await, ("ABIERTO".to_string(), false));
}

#[sqlx::test(migrations = "./migrations")]
async fn paying_the_whole_balance_closes_the_cycle(pool: PgPool) {
    let w = world(pool).await;
    con_deuda(&w, "1000.10").await;
    let hoy = day(&w.h.pool, 0).await;
    let first = post_pago(&w, "c", &pagar(json!(0.1), &hoy)).await;
    assert_eq!(first.status.as_u16(), 201, "{}", first.text());
    let last = post_pago(&w, "c", &pagar(json!(1000), &hoy)).await;
    assert_eq!(last.status.as_u16(), 201, "{}", last.text());
    assert_eq!(estado(&w.h.pool, "c").await, ("CERRADO".to_string(), true));
    let closed = post_pago(&w, "c", &pagar(json!(1), &hoy)).await;
    assert_app_error(
        &closed,
        400,
        "ciclo_closed",
        "El ciclo está cerrado, no se pueden añadir pagos",
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn payments_above_the_balance_are_rejected_exactly(pool: PgPool) {
    let w = world(pool).await;
    con_deuda(&w, "100.3").await;
    pago(&w.h.pool, "p0", "c", "0.1", &day(&w.h.pool, -5).await).await;
    pago(&w.h.pool, "p1", "c", "0.2", &day(&w.h.pool, -4).await).await;
    let hoy = day(&w.h.pool, 0).await;
    for monto in [json!(100.01), json!("100.001")] {
        let reply = post_pago(&w, "c", &pagar(monto, &hoy)).await;
        assert_app_error(
            &reply,
            400,
            "overpayment",
            "El monto excede el saldo pendiente (saldo: 100.00)",
        );
        assert_eq!(reply.json()["details"], json!({"saldo_pendiente": 100}));
    }
    assert_eq!(pagos_de(&w.h.pool, "c").await.len(), 2);
    let exact = post_pago(&w, "c", &pagar(json!(100), &hoy)).await;
    assert_eq!(exact.status.as_u16(), 201, "{}", exact.text());
    assert_eq!(estado(&w.h.pool, "c").await, ("CERRADO".to_string(), true));
}

#[sqlx::test(migrations = "./migrations")]
async fn an_overpaid_open_cycle_reports_a_zero_balance(pool: PgPool) {
    let w = world(pool).await;
    con_deuda(&w, "10").await;
    deuda(&w.h.pool, "d2", "c", 1, "5.5", &day(&w.h.pool, -9).await).await;
    pago(&w.h.pool, "p", "c", "20", &day(&w.h.pool, -3).await).await;
    let reply = post_pago(&w, "c", &pagar(json!(0.01), &day(&w.h.pool, 0).await)).await;
    assert_app_error(
        &reply,
        400,
        "overpayment",
        "El monto excede el saldo pendiente (saldo: 0.00)",
    );
    assert_eq!(reply.json()["details"], json!({"saldo_pendiente": 0}));
}

#[sqlx::test(migrations = "./migrations")]
async fn payment_checks_run_in_node_order(pool: PgPool) {
    let w = world(pool).await;
    con_deuda(&w, "100").await;
    ciclo(
        &w.h.pool,
        "cerrado",
        "ana",
        "CERRADO",
        "now() - interval '90 days'",
    )
    .await;
    let manana = day(&w.h.pool, 1).await;
    let antes = day(&w.h.pool, -11).await;
    assert_app_error(
        &post_pago(&w, "nada", &pagar(json!(1), &manana)).await,
        404,
        "ciclo_not_found",
        "Ciclo no encontrado",
    );
    assert_app_error(
        &post_pago(&w, "cerrado", &pagar(json!(1), &manana)).await,
        400,
        "ciclo_closed",
        "El ciclo está cerrado, no se pueden añadir pagos",
    );
    assert_app_error(
        &post_pago(&w, "c", &pagar(json!(1), "2026-02-31")).await,
        400,
        "invalid_date",
        "Fecha inválida: 2026-02-31",
    );
    assert_app_error(
        &post_pago(&w, "c", &pagar(json!(1000), &manana)).await,
        400,
        "future_date",
        "La fecha de pago no puede ser futura",
    );
    assert_app_error(
        &post_pago(&w, "c", &pagar(json!(1000), &antes)).await,
        400,
        "date_before_oldest",
        "La fecha de pago no puede ser anterior a la deuda más antigua del ciclo",
    );
    assert!(pagos_de(&w.h.pool, "c").await.is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn a_cycle_without_debts_takes_no_payment(pool: PgPool) {
    let w = world(pool).await;
    cliente(&w.h.pool, "ana", "Ana", "+541111111111", 1).await;
    ciclo(&w.h.pool, "vacio", "ana", "ABIERTO", "now()").await;
    let reply = post_pago(&w, "vacio", &pagar(json!(1), &day(&w.h.pool, -100).await)).await;
    assert_app_error(
        &reply,
        400,
        "overpayment",
        "El monto excede el saldo pendiente (saldo: 0.00)",
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn concurrent_payments_never_overpay(pool: PgPool) {
    let w = world(pool).await;
    con_deuda(&w, "100").await;
    let hoy = day(&w.h.pool, 0).await;
    let body = pagar(json!(60), &hoy);
    let rq = || authed_json("POST", &url("/ciclos/c/pagos"), &w.admin.token, &body);
    let (a, b, c) = tokio::join!(w.h.send(rq()), w.h.send(rq()), w.h.send(rq()));
    let created = [&a, &b, &c]
        .iter()
        .filter(|r| r.status.as_u16() == 201)
        .count();
    assert_eq!(created, 1, "{} {} {}", a.text(), b.text(), c.text());
    assert_eq!(pagos_de(&w.h.pool, "c").await.len(), 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn editing_a_payment_excludes_its_own_amount(pool: PgPool) {
    let w = world(pool).await;
    con_deuda(&w, "100").await;
    pago(&w.h.pool, "p1", "c", "30", &day(&w.h.pool, -5).await).await;
    pago(&w.h.pool, "p2", "c", "20", &day(&w.h.pool, -4).await).await;
    let over = w
        .send_json("PUT", &url("/pagos/p1"), &json!({"monto": "80.01"}))
        .await;
    assert_app_error(
        &over,
        400,
        "overpayment",
        "El monto excede el saldo pendiente (saldo: 80.00)",
    );
    assert_eq!(over.json()["details"], json!({"saldo_pendiente": 80}));
    let fecha = day(&w.h.pool, -100).await;
    let reply = w
        .send_json(
            "PUT",
            &url("/pagos/p1"),
            &json!({"monto": "79.99", "payment_method": "QR", "notas": "  ", "fecha": fecha}),
        )
        .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let item = &reply.json()["item"];
    assert_eq!(keys_of(item), sorted(&PAGO_KEYS));
    assert_eq!(item["monto"], json!("79.99"));
    assert_eq!(item["payment_method"], json!("QR"));
    assert_eq!(item["notas"], Value::Null);
    assert_eq!(item["fecha"], json!(format!("{fecha}T00:00:00.000Z")));
    assert_eq!(estado(&w.h.pool, "c").await, ("ABIERTO".to_string(), false));
    let close = w
        .send_json("PUT", &url("/pagos/p1"), &json!({"monto": 80}))
        .await;
    assert_eq!(close.status.as_u16(), 200, "{}", close.text());
    assert_eq!(estado(&w.h.pool, "c").await, ("CERRADO".to_string(), true));
    let reopen = w
        .send_json("PUT", &url("/pagos/p2"), &json!({"monto": 1}))
        .await;
    assert_eq!(reopen.status.as_u16(), 200, "{}", reopen.text());
    assert_eq!(estado(&w.h.pool, "c").await, ("ABIERTO".to_string(), false));
}

#[sqlx::test(migrations = "./migrations")]
async fn payment_edits_check_the_future_before_the_balance(pool: PgPool) {
    let w = world(pool).await;
    con_deuda(&w, "100").await;
    pago(&w.h.pool, "p1", "c", "30", &day(&w.h.pool, -5).await).await;
    let manana = day(&w.h.pool, 1).await;
    let reply = w
        .send_json(
            "PUT",
            &url("/pagos/p1"),
            &json!({"monto": 500, "fecha": manana}),
        )
        .await;
    assert_app_error(
        &reply,
        400,
        "future_date",
        "La fecha de pago no puede ser futura",
    );
    let impossible = w
        .send_json("PUT", &url("/pagos/p1"), &json!({"fecha": "2025-04-31"}))
        .await;
    assert_app_error(
        &impossible,
        400,
        "invalid_date",
        "Fecha inválida: 2025-04-31",
    );
    assert_eq!(pagos_de(&w.h.pool, "c").await[0]["monto"], json!("30.00"));
}

#[sqlx::test(migrations = "./migrations")]
async fn deleting_a_payment_reopens_a_closed_cycle(pool: PgPool) {
    let w = world(pool).await;
    con_deuda(&w, "100").await;
    pago(&w.h.pool, "p1", "c", "100", &day(&w.h.pool, -5).await).await;
    sqlx::query(r#"UPDATE "Ciclo" SET estado = 'CERRADO', fecha_cierre = now() WHERE id = 'c'"#)
        .execute(&w.h.pool)
        .await
        .unwrap();
    let reply = w.delete(&url("/pagos/p1")).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert_eq!(
        reply.json(),
        json!({"ok": true, "message": "Pago eliminado"})
    );
    assert_eq!(estado(&w.h.pool, "c").await, ("ABIERTO".to_string(), false));
    assert_eq!(pagos_de(&w.h.pool, "c").await[0]["activo"], json!(false));
    for path in ["/pagos/p1", "/pagos/nada"] {
        assert_app_error(
            &w.delete(&url(path)).await,
            404,
            "pago_cc_not_found",
            "Pago no encontrado",
        );
        assert_app_error(
            &w.send_json("PUT", &url(path), &json!({"notas": "x"})).await,
            404,
            "pago_cc_not_found",
            "Pago no encontrado",
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn payment_bodies_are_validated_like_zod(pool: PgPool) {
    let w = world(pool).await;
    con_deuda(&w, "100").await;
    pago(&w.h.pool, "p1", "c", "30", &day(&w.h.pool, -5).await).await;
    for (body, fields) in [
        (
            json!({}),
            json!({"monto": ["Invalid input"], "payment_method": [CC_METHODS], "fecha": ["Invalid input: expected string, received undefined"]}),
        ),
        (
            json!({"monto": "0", "payment_method": "efectivo", "fecha": "hoy"}),
            json!({"monto": ["El monto debe ser mayor a 0"], "payment_method": [CC_METHODS], "fecha": ["Fecha inválida (YYYY-MM-DD)"]}),
        ),
        (
            json!({"monto": [], "payment_method": 1, "fecha": null, "notas": 1}),
            json!({"monto": ["Invalid input"], "payment_method": [CC_METHODS], "fecha": ["Invalid input: expected string, received null"], "notas": ["Invalid input: expected string, received number"]}),
        ),
    ] {
        assert_invalid(&post_pago(&w, "c", &body).await, flat(fields));
    }
    for (body, fields) in [
        (
            json!({"monto": "abc", "payment_method": "CHEQUE"}),
            json!({"monto": ["El monto debe ser mayor a 0"], "payment_method": [CC_METHODS]}),
        ),
        (
            json!({"monto": "Infinity"}),
            json!({"monto": ["El monto debe ser mayor a 0"]}),
        ),
    ] {
        assert_invalid(
            &w.send_json("PUT", &url("/pagos/p1"), &body).await,
            flat(fields),
        );
    }
}
