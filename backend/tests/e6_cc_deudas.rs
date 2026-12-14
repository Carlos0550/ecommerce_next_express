mod common;

use common::e1::*;
use common::e3::*;
use common::e6::*;
use serde_json::{Value, json};
use sqlx::PgPool;

fn cargar(productos: &str, fecha: &str) -> Value {
    json!({"productos": productos, "fecha_default": fecha})
}

async fn post_deudas(w: &World, cliente: &str, body: &Value) -> common::Reply {
    w.send_json("POST", &url(&format!("/clientes/{cliente}/deudas")), body)
        .await
}

#[sqlx::test(migrations = "./migrations")]
async fn the_first_debts_open_a_cycle(pool: PgPool) {
    let w = world(pool).await;
    cliente(&w.h.pool, "ana", "Ana", "+541111111111", 1).await;
    let hoy = day(&w.h.pool, 0).await;
    let reply = post_deudas(
        &w,
        "ana",
        &cargar(
            "2 Remera negra 1.500,50\r\n\n   \n1 Gorra 800\n3  Medias  de algodón   10.5555 ",
            &hoy,
        ),
    )
    .await;
    assert_eq!(reply.status.as_u16(), 201, "{}", reply.text());
    let body = reply.json();
    assert_eq!(keys_of(&body), sorted(&["ok", "data"]));
    assert_eq!(keys_of(&body["data"]), sorted(&["ciclo_id", "ciclo"]));
    let ciclo = &body["data"]["ciclo"];
    assert_eq!(keys_of(ciclo), sorted(&CICLO_KEYS));
    assert_eq!(ciclo["id"], body["data"]["ciclo_id"]);
    assert_eq!(ciclo["cuentaId"], json!("cu_ana"));
    assert_eq!(ciclo["estado"], json!("ABIERTO"));
    assert_eq!(ciclo["fecha_cierre"], Value::Null);
    let id = ciclo["id"].as_str().unwrap();
    assert_eq!(
        deudas_de(&w.h.pool, id).await,
        vec![
            json!({"cantidad": 1, "titulo": "Gorra", "precio_unit": "800.00", "total": "800.00", "fecha": hoy, "activa": true}),
            json!({"cantidad": 3, "titulo": "Medias  de algodón", "precio_unit": "10.56", "total": "31.67", "fecha": hoy, "activa": true}),
            json!({"cantidad": 2, "titulo": "Remera negra", "precio_unit": "1500.50", "total": "3001.00", "fecha": hoy, "activa": true}),
        ]
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn prices_are_read_as_argentine_amounts(pool: PgPool) {
    let w = world(pool).await;
    cliente(&w.h.pool, "ana", "Ana", "+541111111111", 1).await;
    let hoy = day(&w.h.pool, 0).await;
    let cases = [
        ("1.500", "1500.00"),
        ("12.345.678", "12345678.00"),
        ("1.5", "1.50"),
        ("1.50", "1.50"),
        ("1.5000", "1.50"),
        ("1,500,000", "1500000.00"),
        ("1,5", "1.50"),
        ("1,500", "1.50"),
        ("10,50", "10.50"),
        ("1.234,56", "1234.56"),
        ("1,234.56", "1234.56"),
        ("2500", "2500.00"),
        ("0", "0.00"),
    ];
    let text: Vec<String> = cases
        .iter()
        .enumerate()
        .map(|(n, (raw, _))| format!("1 P{n:02} {raw}"))
        .collect();
    let reply = post_deudas(&w, "ana", &cargar(&text.join("\n"), &hoy)).await;
    assert_eq!(reply.status.as_u16(), 201, "{}", reply.text());
    let ciclo = reply.json()["data"]["ciclo_id"]
        .as_str()
        .unwrap()
        .to_string();
    let mut rows = deudas_de(&w.h.pool, &ciclo).await;
    rows.sort_by_key(|r| r["titulo"].as_str().unwrap().to_string());
    for (n, (raw, stored)) in cases.iter().enumerate() {
        assert_eq!(rows[n]["titulo"], json!(format!("P{n:02}")));
        assert_eq!(rows[n]["precio_unit"], json!(stored), "{raw}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn every_bad_line_is_reported_with_its_position(pool: PgPool) {
    let w = world(pool).await;
    cliente(&w.h.pool, "ana", "Ana", "+541111111111", 1).await;
    let hoy = day(&w.h.pool, 0).await;
    let text = "1 Bien 10\n\nRemera 10\n2 Gorra -5\n\n3 Algo .\n4 Mal ,\n5 Ok 1,2,3\nx y z";
    let reply = post_deudas(&w, "ana", &cargar(text, &hoy)).await;
    assert_app_error(
        &reply,
        400,
        "invalid_products_text",
        "Errores en el texto de productos",
    );
    assert_eq!(
        reply.json()["details"],
        json!({"errors": [
            "Línea 2: formato inválido. Usar: CANTIDAD TITULO PRECIO",
            "Línea 3: precio inválido (-5)",
            "Línea 4: precio inválido (.)",
            "Línea 5: precio inválido (,)",
            "Línea 7: formato inválido. Usar: CANTIDAD TITULO PRECIO",
        ]})
    );
    assert_eq!(count(&w.h.pool, "DeudaCC").await, 0);
    assert_eq!(count(&w.h.pool, "Ciclo").await, 0);
    let blank = post_deudas(&w, "ana", &cargar(" \n\r\n  ", &hoy)).await;
    assert_app_error(
        &blank,
        400,
        "empty_products",
        "Tenés que cargar al menos un producto",
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn debt_checks_run_in_node_order(pool: PgPool) {
    let w = world(pool).await;
    cliente(&w.h.pool, "ana", "Ana", "+541111111111", 1).await;
    cliente_sin_cuenta(&w.h.pool, "suelto").await;
    cliente(&w.h.pool, "ido", "Ido", "+541122222222", 2).await;
    borrar_cliente(&w.h.pool, "ido").await;
    let manana = day(&w.h.pool, 1).await;
    let hoy = day(&w.h.pool, 0).await;
    for id in ["nadie", "ido"] {
        assert_cliente_not_found(&post_deudas(&w, id, &cargar("x", "2020-13-45")).await);
    }
    assert_app_error(
        &post_deudas(&w, "suelto", &cargar("x", "2020-13-45")).await,
        400,
        "no_cuenta",
        "El cliente no tiene cuenta corriente",
    );
    assert_app_error(
        &post_deudas(&w, "ana", &cargar("x", "2020-13-45")).await,
        400,
        "invalid_products_text",
        "Errores en el texto de productos",
    );
    for fecha in ["2026-02-31", "2025-13-01", "2025-00-10"] {
        assert_app_error(
            &post_deudas(&w, "ana", &cargar("1 A 1", fecha)).await,
            400,
            "invalid_date",
            &format!("Fecha inválida: {fecha}"),
        );
    }
    assert_app_error(
        &post_deudas(&w, "ana", &cargar("1 A 1", &manana)).await,
        400,
        "future_date",
        "La fecha no puede ser futura",
    );
    assert_eq!(count(&w.h.pool, "Ciclo").await, 0);
    let ok = post_deudas(&w, "ana", &cargar("1 A 1", &hoy)).await;
    assert_eq!(ok.status.as_u16(), 201, "{}", ok.text());
}

#[sqlx::test(migrations = "./migrations")]
async fn new_debts_join_the_open_cycle_and_respect_its_oldest_date(pool: PgPool) {
    let w = world(pool).await;
    let pool = &w.h.pool;
    cliente(pool, "ana", "Ana", "+541111111111", 1).await;
    ciclo(
        pool,
        "viejo",
        "ana",
        "CERRADO",
        "now() - interval '90 days'",
    )
    .await;
    ciclo(
        pool,
        "abierto",
        "ana",
        "ABIERTO",
        "now() - interval '10 days'",
    )
    .await;
    let hace5 = day(pool, -5).await;
    let hace6 = day(pool, -6).await;
    let hace9 = day(pool, -9).await;
    deuda(pool, "d", "abierto", 1, "10", &hace5).await;
    deuda(pool, "borrada", "abierto", 1, "10", &hace9).await;
    borrar(pool, "DeudaCC", "borrada").await;
    let antes = post_deudas(&w, "ana", &cargar("1 B 5", &hace6)).await;
    assert_app_error(
        &antes,
        400,
        "date_before_oldest",
        &format!(
            "La fecha ({hace6}) no puede ser anterior a la deuda más antigua del ciclo actual ({hace5})"
        ),
    );
    let mismo = post_deudas(&w, "ana", &cargar("1 B 5", &hace5)).await;
    assert_eq!(mismo.status.as_u16(), 201, "{}", mismo.text());
    assert_eq!(mismo.json()["data"]["ciclo_id"], json!("abierto"));
    assert_eq!(deudas_de(pool, "abierto").await.len(), 3);
    assert_eq!(ciclos_de(pool, "ana").await.len(), 2);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_cycle_with_only_deleted_debts_takes_any_past_date(pool: PgPool) {
    let w = world(pool).await;
    let pool = &w.h.pool;
    cliente(pool, "ana", "Ana", "+541111111111", 1).await;
    ciclo(
        pool,
        "abierto",
        "ana",
        "ABIERTO",
        "now() - interval '10 days'",
    )
    .await;
    deuda(pool, "borrada", "abierto", 1, "10", &day(pool, -2).await).await;
    borrar(pool, "DeudaCC", "borrada").await;
    let reply = post_deudas(&w, "ana", &cargar("1 B 5", &day(pool, -30).await)).await;
    assert_eq!(reply.status.as_u16(), 201, "{}", reply.text());
}

#[sqlx::test(migrations = "./migrations")]
async fn zero_priced_debts_leave_an_empty_open_cycle(pool: PgPool) {
    let w = world(pool).await;
    cliente(&w.h.pool, "ana", "Ana", "+541111111111", 1).await;
    let hoy = day(&w.h.pool, 0).await;
    let reply = post_deudas(&w, "ana", &cargar("1 Regalo 0", &hoy)).await;
    assert_eq!(reply.json()["data"]["ciclo"]["estado"], json!("ABIERTO"));
}

#[sqlx::test(migrations = "./migrations")]
async fn debts_that_overflow_the_column_write_nothing(pool: PgPool) {
    let w = world(pool).await;
    cliente(&w.h.pool, "ana", "Ana", "+541111111111", 1).await;
    let hoy = day(&w.h.pool, 0).await;
    let reply = post_deudas(&w, "ana", &cargar("1 Ok 10\n2 Caro 9999999999", &hoy)).await;
    assert_eq!(reply.status.as_u16(), 400, "{}", reply.text());
    assert_eq!(reply.json()["error"], json!("database_error"));
    assert_eq!(count(&w.h.pool, "DeudaCC").await, 0);
    assert_eq!(count(&w.h.pool, "Ciclo").await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn debt_bodies_are_validated_like_zod(pool: PgPool) {
    let w = world(pool).await;
    cliente(&w.h.pool, "ana", "Ana", "+541111111111", 1).await;
    for (body, fields) in [
        (
            json!({}),
            json!({"productos": ["Invalid input: expected string, received undefined"], "fecha_default": ["Invalid input: expected string, received undefined"]}),
        ),
        (
            json!({"productos": "", "fecha_default": "13/01/2026"}),
            json!({"productos": ["Tenés que cargar al menos un producto"], "fecha_default": ["Fecha inválida (YYYY-MM-DD)"]}),
        ),
        (
            json!({"productos": 5, "fecha_default": 20260101}),
            json!({"productos": ["Invalid input: expected string, received number"], "fecha_default": ["Invalid input: expected string, received number"]}),
        ),
    ] {
        assert_invalid(&post_deudas(&w, "ana", &body).await, flat(fields));
    }
}

async fn una_deuda(w: &World) -> String {
    let pool = &w.h.pool;
    cliente(pool, "ana", "Ana", "+541111111111", 1).await;
    ciclo(pool, "c", "ana", "ABIERTO", "now() - interval '20 days'").await;
    deuda(pool, "d", "c", 2, "100", &day(pool, -3).await).await;
    "d".to_string()
}

#[sqlx::test(migrations = "./migrations")]
async fn editing_a_debt_recomputes_its_total(pool: PgPool) {
    let w = world(pool).await;
    una_deuda(&w).await;
    let ayer = day(&w.h.pool, -1).await;
    for (body, cantidad, precio, total) in [
        (json!({"cantidad": "3"}), 3, "100", "300"),
        (json!({"precio_unit": "10.555"}), 3, "10.56", "31.67"),
        (json!({"cantidad": 4, "precio_unit": 2.5}), 4, "2.5", "10"),
        (
            json!({"cantidad": "3abc", "precio_unit": "1e2"}),
            3,
            "100",
            "300",
        ),
        (json!({"precio_unit": "10,5"}), 3, "10", "30"),
    ] {
        let reply = w.send_json("PUT", &url("/deudas/d"), &body).await;
        assert_eq!(reply.status.as_u16(), 200, "{body}: {}", reply.text());
        let item = &reply.json()["item"];
        assert_eq!(keys_of(item), sorted(&DEUDA_KEYS));
        assert_eq!(item["cantidad"], json!(cantidad), "{body}");
        assert_eq!(item["precio_unit"], json!(precio), "{body}");
        assert_eq!(item["total"], json!(total), "{body}");
    }
    let reply = w
        .send_json(
            "PUT",
            &url("/deudas/d"),
            &json!({"titulo": " Nuevo ", "notas": " nota ", "fecha": ayer}),
        )
        .await;
    let item = &reply.json()["item"];
    assert_eq!(item["titulo"], json!("Nuevo"));
    assert_eq!(item["notas"], json!("nota"));
    assert_eq!(item["fecha"], json!(format!("{ayer}T00:00:00.000Z")));
    let blank = w
        .send_json("PUT", &url("/deudas/d"), &json!({"notas": "  "}))
        .await;
    assert_eq!(blank.json()["item"]["notas"], Value::Null);
}

#[sqlx::test(migrations = "./migrations")]
async fn debt_edits_skip_the_cycle_rules_but_not_the_future(pool: PgPool) {
    let w = world(pool).await;
    una_deuda(&w).await;
    let muy_viejo = day(&w.h.pool, -400).await;
    let ok = w
        .send_json("PUT", &url("/deudas/d"), &json!({"fecha": muy_viejo}))
        .await;
    assert_eq!(ok.status.as_u16(), 200, "{}", ok.text());
    let manana = day(&w.h.pool, 1).await;
    let future = w
        .send_json(
            "PUT",
            &url("/deudas/d"),
            &json!({"fecha": manana, "titulo": "X"}),
        )
        .await;
    assert_app_error(&future, 400, "future_date", "La fecha no puede ser futura");
    let impossible = w
        .send_json("PUT", &url("/deudas/d"), &json!({"fecha": "2026-02-30"}))
        .await;
    assert_app_error(
        &impossible,
        400,
        "invalid_date",
        "Fecha inválida: 2026-02-30",
    );
    assert_eq!(
        deudas_de(&w.h.pool, "c").await[0]["titulo"],
        json!("Producto d")
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn debt_edits_close_or_reopen_the_cycle(pool: PgPool) {
    let w = world(pool).await;
    una_deuda(&w).await;
    pago(&w.h.pool, "p", "c", "150", &day(&w.h.pool, -1).await).await;
    let reply = w
        .send_json("PUT", &url("/deudas/d"), &json!({"cantidad": 1}))
        .await;
    assert_eq!(reply.status.as_u16(), 200);
    assert_eq!(estado(&w.h.pool, "c").await, ("CERRADO".to_string(), true));
    let reply = w
        .send_json("PUT", &url("/deudas/d"), &json!({"cantidad": 2}))
        .await;
    assert_eq!(reply.status.as_u16(), 200);
    assert_eq!(estado(&w.h.pool, "c").await, ("ABIERTO".to_string(), false));
    let gone = w.delete(&url("/deudas/d")).await;
    assert_eq!(
        gone.json(),
        json!({"ok": true, "message": "Deuda eliminada"})
    );
    assert_eq!(estado(&w.h.pool, "c").await, ("ABIERTO".to_string(), false));
    assert_eq!(deudas_de(&w.h.pool, "c").await[0]["activa"], json!(false));
}

#[sqlx::test(migrations = "./migrations")]
async fn deleting_a_debt_can_close_the_cycle(pool: PgPool) {
    let w = world(pool).await;
    una_deuda(&w).await;
    deuda(&w.h.pool, "extra", "c", 1, "50", &day(&w.h.pool, -2).await).await;
    pago(&w.h.pool, "p", "c", "200", &day(&w.h.pool, -1).await).await;
    assert_eq!(w.delete(&url("/deudas/extra")).await.status.as_u16(), 200);
    assert_eq!(estado(&w.h.pool, "c").await, ("CERRADO".to_string(), true));
}

#[sqlx::test(migrations = "./migrations")]
async fn missing_or_deleted_debts_are_not_found(pool: PgPool) {
    let w = world(pool).await;
    una_deuda(&w).await;
    borrar(&w.h.pool, "DeudaCC", "d").await;
    for id in ["d", "nada"] {
        let path = url(&format!("/deudas/{id}"));
        assert_app_error(
            &w.delete(&path).await,
            404,
            "deuda_cc_not_found",
            "Deuda no encontrada",
        );
        assert_app_error(
            &w.send_json("PUT", &path, &json!({"titulo": "x"})).await,
            404,
            "deuda_cc_not_found",
            "Deuda no encontrada",
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn debt_edits_are_validated_like_zod(pool: PgPool) {
    let w = world(pool).await;
    una_deuda(&w).await;
    for (body, fields) in [
        (
            json!({"cantidad": "abc", "titulo": "", "precio_unit": "0", "fecha": "2026-1-1", "notas": 3}),
            json!({"cantidad": ["Cantidad inválida"], "titulo": ["Too small: expected string to have >=1 characters"], "precio_unit": ["El monto debe ser mayor a 0"], "fecha": ["Fecha inválida (YYYY-MM-DD)"], "notas": ["Invalid input: expected string, received number"]}),
        ),
        (
            json!({"cantidad": 1.5, "precio_unit": -1}),
            json!({"cantidad": ["Cantidad inválida"], "precio_unit": ["El monto debe ser mayor a 0"]}),
        ),
        (
            json!({"cantidad": true, "precio_unit": null}),
            json!({"cantidad": ["Invalid input"], "precio_unit": ["Invalid input"]}),
        ),
        (
            json!({"cantidad": 0}),
            json!({"cantidad": ["Cantidad inválida"]}),
        ),
        (
            json!({"precio_unit": "Infinity"}),
            json!({"precio_unit": ["El monto debe ser mayor a 0"]}),
        ),
    ] {
        assert_invalid(
            &w.send_json("PUT", &url("/deudas/d"), &body).await,
            flat(fields),
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn lines_follow_the_node_pattern_at_the_edges(pool: PgPool) {
    let w = world(pool).await;
    cliente(&w.h.pool, "ana", "Ana", "+541111111111", 1).await;
    let hoy = day(&w.h.pool, 0).await;
    let text = "1   5\n1  5\n2 3 4\n1 A--5\n1 A 5-5\n2  x  10";
    let reply = post_deudas(&w, "ana", &cargar(text, &hoy)).await;
    assert_app_error(
        &reply,
        400,
        "invalid_products_text",
        "Errores en el texto de productos",
    );
    assert_eq!(
        reply.json()["details"],
        json!({"errors": [
            "Línea 1: título vacío",
            "Línea 2: formato inválido. Usar: CANTIDAD TITULO PRECIO",
            "Línea 4: formato inválido. Usar: CANTIDAD TITULO PRECIO",
            "Línea 5: formato inválido. Usar: CANTIDAD TITULO PRECIO",
        ]})
    );
    let ok = post_deudas(&w, "ana", &cargar("2 3 4\n2  x  10", &hoy)).await;
    assert_eq!(ok.status.as_u16(), 201, "{}", ok.text());
    let ciclo = ok.json()["data"]["ciclo_id"].as_str().unwrap().to_string();
    let titulos: Vec<Value> = deudas_de(&w.h.pool, &ciclo)
        .await
        .into_iter()
        .map(|d| json!([d["cantidad"], d["titulo"], d["total"]]))
        .collect();
    assert_eq!(
        titulos,
        vec![json!([2, "3", "8.00"]), json!([2, "x", "20.00"])]
    );
}
