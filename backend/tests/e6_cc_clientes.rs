mod common;

use common::e1::*;
use common::e2::looks_like_cuid;
use common::e3::*;
use common::e6::*;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;

async fn listado(w: &World, query: &str) -> Value {
    let reply = w.get(&url(&format!("/clientes{query}"))).await;
    assert_eq!(reply.status.as_u16(), 200, "{query}: {}", reply.text());
    reply.json()
}

async fn cuatro_estados(w: &World) {
    let pool = &w.h.pool;
    let hoy = day(pool, 0).await;
    cliente(pool, "abierto", "Ana", "+541111111111", 1).await;
    ciclo(
        pool,
        "c_ab",
        "abierto",
        "ABIERTO",
        "now() - interval '2 days'",
    )
    .await;
    deuda(pool, "d_ab", "c_ab", 2, "1500.25", &hoy).await;
    pago(pool, "p_ab", "c_ab", "1000.5", &hoy).await;
    cliente(pool, "vencido", "Beto", "+541122222222", 2).await;
    ciclo(
        pool,
        "c_ve",
        "vencido",
        "ABIERTO",
        "now() - interval '60 days'",
    )
    .await;
    let viejo = day(pool, -50).await;
    deuda(pool, "d_ve", "c_ve", 1, "10", &viejo).await;
    pago(pool, "p_ve", "c_ve", "1", &day(pool, -40).await).await;
    cliente(pool, "cerrado", "Carla", "+541133333333", 3).await;
    ciclo(
        pool,
        "c_ce",
        "cerrado",
        "CERRADO",
        "now() - interval '90 days'",
    )
    .await;
    cliente(pool, "nuevo", "Dani", "+541144444444", 4).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn clients_list_with_their_current_cycle(pool: PgPool) {
    let w = world(pool).await;
    cuatro_estados(&w).await;
    cliente(&w.h.pool, "borrado", "Eva", "+541155555555", 5).await;
    borrar_cliente(&w.h.pool, "borrado").await;
    let body = listado(&w, "").await;
    assert_eq!(keys_of(&body), sorted(&["ok", "data"]));
    assert_eq!(body["ok"], json!(true));
    let items = &body["data"]["items"];
    assert_eq!(ids(items), vec!["nuevo", "cerrado", "vencido", "abierto"]);
    assert_eq!(
        body["data"]["pagination"],
        json!({"total": 4, "page": 1, "limit": 20, "totalPages": 1, "hasNextPage": false, "hasPrevPage": false})
    );
    let abierto = &items[3];
    let mut keys: Vec<&str> = CLIENTE_KEYS
        .iter()
        .copied()
        .filter(|k| *k != "deleted_at")
        .collect();
    keys.extend([
        "total_adeudado",
        "total_entregado",
        "estado_ciclo_actual",
        "ciclo_abierto_id",
    ]);
    assert_eq!(keys_of(abierto), sorted(&keys));
    assert_eq!(
        abierto,
        &json!({
            "id": "abierto",
            "nombre": "Ana",
            "telefono": "+541111111111",
            "email": "abierto@cc.test",
            "direccion": null,
            "notas": null,
            "is_active": true,
            "created_at": "2025-01-01T10:01:00.000Z",
            "updated_at": "2025-01-01T10:01:00.000Z",
            "total_adeudado": 3000.5,
            "total_entregado": 1000.5,
            "estado_ciclo_actual": "abierto",
            "ciclo_abierto_id": "c_ab",
        })
    );
    for (index, estado, abierto_id) in [
        (2, "vencido", json!("c_ve")),
        (1, "cerrado", Value::Null),
        (0, "sin_ciclos", Value::Null),
    ] {
        assert_eq!(items[index]["estado_ciclo_actual"], json!(estado));
        assert_eq!(items[index]["ciclo_abierto_id"], abierto_id);
    }
    assert_eq!(items[1]["total_adeudado"], json!(0));
    assert_eq!(items[2]["total_adeudado"], json!(10));
    assert_eq!(items[2]["total_entregado"], json!(1));
}

#[sqlx::test(migrations = "./migrations")]
async fn the_state_filter_applies_before_paginating(pool: PgPool) {
    let w = world(pool).await;
    cuatro_estados(&w).await;
    for n in 0..3 {
        cliente(
            &w.h.pool,
            &format!("extra{n}"),
            "Extra",
            &format!("+54113000000{n}"),
            10 + n,
        )
        .await;
    }
    for (query, expected, total, pages) in [
        ("?estado=abierto", vec!["abierto"], 1, 1),
        ("?estado=vencido", vec!["vencido"], 1, 1),
        ("?estado=cerrado", vec!["cerrado"], 1, 1),
        ("?estado=sin_ciclos&limit=2", vec!["extra2", "extra1"], 4, 2),
        (
            "?estado=sin_ciclos&limit=2&page=2",
            vec!["extra0", "nuevo"],
            4,
            2,
        ),
        ("?estado=abierto&limit=1&page=2", vec![], 1, 1),
        ("?limit=2&page=2", vec!["extra0", "nuevo"], 7, 4),
    ] {
        let body = listado(&w, query).await;
        assert_eq!(ids(&body["data"]["items"]), expected, "{query}");
        assert_eq!(body["data"]["pagination"]["total"], json!(total), "{query}");
        assert_eq!(
            body["data"]["pagination"]["totalPages"],
            json!(pages),
            "{query}"
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn clients_are_searched_by_name_phone_or_email(pool: PgPool) {
    let w = world(pool).await;
    cuatro_estados(&w).await;
    for (q, expected) in [
        ("ana", vec!["abierto"]),
        ("%20%20BETO%20", vec!["vencido"]),
        ("3333", vec!["cerrado"]),
        ("NUEVO@CC", vec!["nuevo"]),
        ("%20", vec!["nuevo", "cerrado", "vencido", "abierto"]),
        ("zzz", vec![]),
    ] {
        let body = listado(&w, &format!("?search={q}")).await;
        assert_eq!(ids(&body["data"]["items"]), expected, "{q}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_cycle_is_overdue_after_thirty_days_without_a_payment(pool: PgPool) {
    let w = world(pool).await;
    for (n, (id, abierto_hace)) in [("justo", "29 days 23 hours"), ("pasado", "30 days 1 hour")]
        .into_iter()
        .enumerate()
    {
        let n = n as u32;
        cliente(&w.h.pool, id, id, &format!("+54112222000{n}"), n + 1).await;
        ciclo(
            &w.h.pool,
            &format!("c_{id}"),
            id,
            "ABIERTO",
            &format!("now() - interval '{abierto_hace}'"),
        )
        .await;
    }
    let abiertos = listado(&w, "?estado=abierto").await;
    assert_eq!(ids(&abiertos["data"]["items"]), vec!["justo"]);
    let vencidos = listado(&w, "?estado=vencido").await;
    assert_eq!(ids(&vencidos["data"]["items"]), vec!["pasado"]);
}

#[sqlx::test(migrations = "./migrations")]
async fn list_queries_are_validated_like_zod(pool: PgPool) {
    let w = world(pool).await;
    for (query, fields) in [
        (
            "?page=abc&limit=0",
            json!({"page": ["Invalid input: expected number, received NaN"], "limit": ["Too small: expected number to be >=1"]}),
        ),
        (
            "?page=1.5&limit=201",
            json!({"page": ["Invalid input: expected int, received number"], "limit": ["Too big: expected number to be <=200"]}),
        ),
        (
            "?page=&limit=",
            json!({"page": ["Too small: expected number to be >=1"], "limit": ["Too small: expected number to be >=1"]}),
        ),
        (
            "?page=Infinity",
            json!({"page": ["Invalid input: expected number, received number"]}),
        ),
        (
            "?page=-2",
            json!({"page": ["Too small: expected number to be >=1"]}),
        ),
        ("?estado=otro", json!({"estado": [ESTADOS]})),
    ] {
        assert_invalid(
            &w.get(&url(&format!("/clientes{query}"))).await,
            flat(fields),
        );
    }
    let ok = listado(&w, "?page=1e3&limit=0x10").await;
    assert_eq!(ok["data"]["pagination"]["page"], json!(1000));
    assert_eq!(ok["data"]["pagination"]["limit"], json!(16));
}

#[sqlx::test(migrations = "./migrations")]
async fn every_route_is_for_admins_only(pool: PgPool) {
    let w = world(pool).await;
    for (method, path) in [
        ("GET", "/clientes"),
        ("POST", "/clientes"),
        ("GET", "/clientes/x"),
        ("PUT", "/clientes/x"),
        ("DELETE", "/clientes/x"),
        ("GET", "/clientes/x/ciclos"),
        ("POST", "/clientes/x/deudas"),
        ("PUT", "/deudas/x"),
        ("DELETE", "/deudas/x"),
        ("POST", "/ciclos/x/pagos"),
        ("PUT", "/pagos/x"),
        ("DELETE", "/pagos/x"),
    ] {
        let anonymous = w.h.send(Rq::new(method, &url(path))).await;
        assert_auth_error(&anonymous, 401, "missing_bearer_token");
        let customer = w.h.authed(method, &url(path), &w.customer.token).await;
        assert_auth_error(&customer, 403, "forbidden");
    }
}

fn alta(nombre: &str, telefono: &str) -> Value {
    json!({"nombre": nombre, "telefono": telefono})
}

#[sqlx::test(migrations = "./migrations")]
async fn a_client_is_created_with_an_e164_phone_and_an_account(pool: PgPool) {
    let w = world(pool).await;
    let reply = w
        .send_json(
            "POST",
            &url("/clientes"),
            &json!({
                "nombre": "  Ana Pérez ",
                "telefono": " 0341155551234 ",
                "email": "ana@cliente.test",
                "direccion": "  ",
                "notas": " buena clienta ",
            }),
        )
        .await;
    assert_eq!(reply.status.as_u16(), 201, "{}", reply.text());
    let body = reply.json();
    assert_eq!(keys_of(&body), sorted(&["ok", "item"]));
    let item = &body["item"];
    let mut keys = CLIENTE_KEYS.to_vec();
    keys.push("cuenta");
    assert_eq!(keys_of(item), sorted(&keys));
    assert!(looks_like_cuid(&item["id"]));
    assert_eq!(item["nombre"], json!("Ana Pérez"));
    assert_eq!(item["telefono"], json!("+5493415551234"));
    assert_eq!(item["email"], json!("ana@cliente.test"));
    assert_eq!(item["direccion"], Value::Null);
    assert_eq!(item["notas"], json!("buena clienta"));
    assert_eq!(item["is_active"], json!(true));
    assert_eq!(item["deleted_at"], Value::Null);
    assert!(is_iso_ms(&item["created_at"]));
    assert!(is_iso_ms(&item["updated_at"]));
    assert_eq!(
        keys_of(&item["cuenta"]),
        sorted(&["id", "clienteId", "created_at"])
    );
    assert_eq!(item["cuenta"]["clienteId"], item["id"]);
    assert!(looks_like_cuid(&item["cuenta"]["id"]));
    assert_eq!(count(&w.h.pool, "CuentaCorriente").await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn phones_are_normalized_like_libphonenumber(pool: PgPool) {
    let w = world(pool).await;
    for (n, (raw, e164)) in [
        ("1155550000", "+541155550000"),
        ("01155550000", "+541155550000"),
        ("91155550000", "+5491155550000"),
        ("+1 202-555-0123", "+12025550123"),
        ("11 5555-0001", "+541155550001"),
        ("(011) 4555-0000", "+541145550000"),
        ("1155550002x", "+541155550002"),
    ]
    .into_iter()
    .enumerate()
    {
        let reply = w
            .send_json("POST", &url("/clientes"), &alta(&format!("C{n}"), raw))
            .await;
        assert_eq!(reply.status.as_u16(), 201, "{raw}: {}", reply.text());
        assert_eq!(reply.json()["item"]["telefono"], json!(e164), "{raw}");
    }
    for raw in ["123", "+5411", "abc", "+999123456789", "543415550000"] {
        let reply = w
            .send_json("POST", &url("/clientes"), &alta("X", raw))
            .await;
        assert_app_error(
            &reply,
            400,
            "invalid_phone",
            &format!("Teléfono inválido: {raw}"),
        );
    }
    let blank = w
        .send_json("POST", &url("/clientes"), &alta("X", "   "))
        .await;
    assert_app_error(&blank, 400, "invalid_phone", "El teléfono es obligatorio");
}

#[sqlx::test(migrations = "./migrations")]
async fn duplicate_clients_are_conflicts(pool: PgPool) {
    let w = world(pool).await;
    let first = w
        .send_json("POST", &url("/clientes"), &alta("Ana", "1155550000"))
        .await;
    assert_eq!(first.status.as_u16(), 201);
    let again = w
        .send_json("POST", &url("/clientes"), &alta(" Ana ", "+541155550000"))
        .await;
    assert_app_error(
        &again,
        409,
        "cliente_cc_exists",
        "Ya existe un cliente con ese nombre y teléfono",
    );
    let id = first.json()["item"]["id"].as_str().unwrap().to_string();
    borrar_cliente(&w.h.pool, &id).await;
    let ghost = w
        .send_json("POST", &url("/clientes"), &alta("Ana", "1155550000"))
        .await;
    assert_app_error(&ghost, 409, "unique_violation", "Recurso duplicado");
    assert_eq!(count(&w.h.pool, "ClienteCC").await, 1);
    assert_eq!(count(&w.h.pool, "CuentaCorriente").await, 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn client_bodies_are_validated_like_zod(pool: PgPool) {
    let w = world(pool).await;
    for (body, details) in [
        (
            json!({}),
            flat(
                json!({"nombre": ["Invalid input: expected string, received undefined"], "telefono": ["Invalid input: expected string, received undefined"]}),
            ),
        ),
        (
            json!({"nombre": "", "telefono": ""}),
            flat(
                json!({"nombre": ["El nombre es obligatorio"], "telefono": ["El teléfono es obligatorio"]}),
            ),
        ),
        (
            json!({"nombre": 5, "telefono": null, "email": "abc", "direccion": 3, "notas": false}),
            flat(
                json!({"nombre": ["Invalid input: expected string, received number"], "telefono": ["Invalid input: expected string, received null"], "email": ["Email inválido"], "direccion": ["Invalid input: expected string, received number"], "notas": ["Invalid input: expected string, received boolean"]}),
            ),
        ),
        (
            json!({"nombre": "Ana", "telefono": "1", "email": " ana@x.com "}),
            flat(json!({"email": ["Email inválido"]})),
        ),
        (
            json!({"nombre": "Ana", "telefono": "1", "email": null}),
            flat(json!({"email": ["Invalid input"]})),
        ),
        (
            json!({"nombre": "Ana", "telefono": "1", "email": 7}),
            flat(json!({"email": ["Invalid input"]})),
        ),
        (
            json!({"nombre": "Ana", "telefono": "1", "email": "a@b"}),
            flat(json!({"email": ["Email inválido"]})),
        ),
        (
            json!([1]),
            json!({"formErrors": ["Invalid input: expected object, received array"], "fieldErrors": {}}),
        ),
    ] {
        let reply = w.send_json("POST", &url("/clientes"), &body).await;
        assert_invalid(&reply, details);
    }
    let empty = w.h.authed("POST", &url("/clientes"), &w.admin.token).await;
    assert_invalid(
        &empty,
        json!({"formErrors": ["Invalid input: expected object, received undefined"], "fieldErrors": {}}),
    );
    let blank_name = w
        .send_json(
            "POST",
            &url("/clientes"),
            &json!({"nombre": "   ", "telefono": "1155550000", "email": ""}),
        )
        .await;
    assert_eq!(blank_name.status.as_u16(), 201, "{}", blank_name.text());
    assert_eq!(blank_name.json()["item"]["nombre"], json!(""));
    assert_eq!(blank_name.json()["item"]["email"], Value::Null);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_client_detail_has_every_cycle_with_totals(pool: PgPool) {
    let w = world(pool).await;
    let pool = &w.h.pool;
    cliente(pool, "ana", "Ana", "+541111111111", 1).await;
    ciclo(
        pool,
        "viejo",
        "ana",
        "CERRADO",
        "timestamptz '2025-03-01 09:00:00+00'",
    )
    .await;
    deuda(pool, "dv", "viejo", 1, "100", "2025-03-01").await;
    pago(pool, "pv", "viejo", "100", "2025-03-02").await;
    ciclo(pool, "actual", "ana", "ABIERTO", "now() - interval '1 day'").await;
    let hoy = day(pool, 0).await;
    let ayer = day(pool, -1).await;
    deuda(pool, "d2", "actual", 1, "50.10", &hoy).await;
    deuda(pool, "d1", "actual", 3, "10.5", &ayer).await;
    deuda(pool, "dx", "actual", 1, "999", &ayer).await;
    borrar(pool, "DeudaCC", "dx").await;
    pago(pool, "p1", "actual", "20", &ayer).await;
    pago(pool, "p2", "actual", "5.05", &hoy).await;
    let reply = w.get(&url("/clientes/ana")).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let item = &reply.json()["item"];
    let mut keys = CLIENTE_KEYS.to_vec();
    keys.extend(["cuenta", "ciclo_actual"]);
    assert_eq!(keys_of(item), sorted(&keys));
    let cuenta = &item["cuenta"];
    assert_eq!(
        keys_of(cuenta),
        sorted(&["id", "clienteId", "created_at", "ciclos"])
    );
    assert_eq!(ids(&cuenta["ciclos"]), vec!["actual", "viejo"]);
    let actual = &item["ciclo_actual"];
    let mut ciclo_keys = CICLO_KEYS.to_vec();
    ciclo_keys.extend([
        "deudas",
        "pagos",
        "total_adeudado",
        "total_pagado",
        "saldo_pendiente",
        "vencido",
    ]);
    assert_eq!(keys_of(actual), sorted(&ciclo_keys));
    assert_eq!(actual, &cuenta["ciclos"][0]);
    assert_eq!(ids(&actual["deudas"]), vec!["d1", "d2"]);
    assert_eq!(ids(&actual["pagos"]), vec!["p2", "p1"]);
    assert_eq!(actual["total_adeudado"], json!(81.6));
    assert_eq!(actual["total_pagado"], json!(25.05));
    assert_eq!(actual["saldo_pendiente"], json!(56.55));
    assert_eq!(actual["vencido"], json!(false));
    assert_eq!(actual["estado"], json!("ABIERTO"));
    assert_eq!(actual["fecha_cierre"], Value::Null);
    let d1 = &actual["deudas"][0];
    assert_eq!(keys_of(d1), sorted(&DEUDA_KEYS));
    assert_eq!(d1["cantidad"], json!(3));
    assert_eq!(d1["precio_unit"], json!("10.5"));
    assert_eq!(d1["total"], json!("31.5"));
    assert_eq!(d1["fecha"], json!(format!("{ayer}T00:00:00.000Z")));
    let p2 = &actual["pagos"][0];
    assert_eq!(keys_of(p2), sorted(&PAGO_KEYS));
    assert_eq!(p2["monto"], json!("5.05"));
    assert_eq!(p2["payment_method"], json!("EFECTIVO"));
    let viejo = &cuenta["ciclos"][1];
    assert_eq!(viejo["saldo_pendiente"], json!(0));
    assert_eq!(viejo["vencido"], json!(false));
    assert_eq!(viejo["fecha_cierre"], json!("2025-03-01T09:00:00.000Z"));
}

#[sqlx::test(migrations = "./migrations")]
async fn overpaid_cycles_show_no_pending_balance(pool: PgPool) {
    let w = world(pool).await;
    let pool = &w.h.pool;
    cliente(pool, "ana", "Ana", "+541111111111", 1).await;
    ciclo(pool, "c", "ana", "ABIERTO", "now()").await;
    let hoy = day(pool, 0).await;
    deuda(pool, "d", "c", 1, "10", &hoy).await;
    pago(pool, "p", "c", "15", &hoy).await;
    let item = w.get(&url("/clientes/ana")).await.json()["item"].clone();
    assert_eq!(item["ciclo_actual"]["saldo_pendiente"], json!(0));
    assert_eq!(item["ciclo_actual"]["total_pagado"], json!(15));
}

#[sqlx::test(migrations = "./migrations")]
async fn a_client_without_cycles_or_account(pool: PgPool) {
    let w = world(pool).await;
    cliente(&w.h.pool, "ana", "Ana", "+541111111111", 1).await;
    let item = w.get(&url("/clientes/ana")).await.json()["item"].clone();
    assert_eq!(item["cuenta"]["ciclos"], json!([]));
    assert_eq!(item["ciclo_actual"], Value::Null);
    cliente_sin_cuenta(&w.h.pool, "suelto").await;
    let item = w.get(&url("/clientes/suelto")).await.json()["item"].clone();
    assert_eq!(item["cuenta"], Value::Null);
    assert_eq!(item["ciclo_actual"], Value::Null);
    let ciclos = w.get(&url("/clientes/suelto/ciclos")).await;
    assert_eq!(ciclos.json(), json!({"ok": true, "items": []}));
}

#[sqlx::test(migrations = "./migrations")]
async fn missing_or_deleted_clients_are_not_found(pool: PgPool) {
    let w = world(pool).await;
    cliente(&w.h.pool, "ido", "Ido", "+541111111111", 1).await;
    borrar_cliente(&w.h.pool, "ido").await;
    for id in ["nada", "ido"] {
        assert_cliente_not_found(&w.get(&url(&format!("/clientes/{id}"))).await);
        assert_cliente_not_found(&w.get(&url(&format!("/clientes/{id}/ciclos"))).await);
        assert_cliente_not_found(&w.delete(&url(&format!("/clientes/{id}"))).await);
        assert_cliente_not_found(
            &w.send_json(
                "PUT",
                &url(&format!("/clientes/{id}")),
                &json!({"notas": "x"}),
            )
            .await,
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn clients_are_edited_field_by_field(pool: PgPool) {
    let w = world(pool).await;
    cliente(&w.h.pool, "ana", "Ana", "+541111111111", 1).await;
    cliente(&w.h.pool, "beto", "Beto", "+541122222222", 2).await;
    let reply = w
        .send_json(
            "PUT",
            &url("/clientes/ana"),
            &json!({"email": "", "direccion": " Calle 1 ", "notas": "  "}),
        )
        .await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let item = &reply.json()["item"];
    assert_eq!(item["nombre"], json!("Ana"));
    assert_eq!(item["telefono"], json!("+541111111111"));
    assert_eq!(item["email"], Value::Null);
    assert_eq!(item["direccion"], json!("Calle 1"));
    assert_eq!(item["notas"], Value::Null);
    assert_eq!(item["cuenta"]["id"], json!("cu_ana"));
    assert_ne!(item["updated_at"], json!("2025-01-01T10:01:00.000Z"));
    let phone = w
        .send_json(
            "PUT",
            &url("/clientes/ana"),
            &json!({"telefono": "1133334444", "nombre": " Ana B "}),
        )
        .await;
    assert_eq!(phone.json()["item"]["telefono"], json!("+541133334444"));
    assert_eq!(phone.json()["item"]["nombre"], json!("Ana B"));
    let dup = w
        .send_json(
            "PUT",
            &url("/clientes/ana"),
            &json!({"nombre": "Beto", "telefono": "1122222222"}),
        )
        .await;
    assert_app_error(
        &dup,
        409,
        "cliente_cc_exists",
        "Ya existe un cliente con ese nombre y teléfono",
    );
    let same = w
        .send_json("PUT", &url("/clientes/beto"), &json!({"nombre": "Beto"}))
        .await;
    assert_eq!(same.status.as_u16(), 200, "{}", same.text());
    let bad = w
        .send_json("PUT", &url("/clientes/ana"), &json!({"telefono": "12"}))
        .await;
    assert_app_error(&bad, 400, "invalid_phone", "Teléfono inválido: 12");
    let invalid = w
        .send_json(
            "PUT",
            &url("/clientes/ana"),
            &json!({"nombre": "", "telefono": "", "email": "nope"}),
        )
        .await;
    assert_invalid(
        &invalid,
        flat(json!({
            "nombre": ["Too small: expected string to have >=1 characters"],
            "telefono": ["Too small: expected string to have >=1 characters"],
            "email": ["Email inválido"],
        })),
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn deleting_a_client_is_logical(pool: PgPool) {
    let w = world(pool).await;
    cliente(&w.h.pool, "ana", "Ana", "+541111111111", 1).await;
    ciclo(&w.h.pool, "c", "ana", "ABIERTO", "now()").await;
    let reply = w.delete(&url("/clientes/ana")).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert_eq!(
        reply.json(),
        json!({"ok": true, "message": "Cliente eliminado"})
    );
    let (active, deleted): (bool, bool) = sqlx::query_as(
        r#"SELECT is_active, deleted_at IS NOT NULL FROM "ClienteCC" WHERE id = 'ana'"#,
    )
    .fetch_one(&w.h.pool)
    .await
    .unwrap();
    assert!(!active && deleted);
    assert_eq!(count(&w.h.pool, "Ciclo").await, 1);
    assert_cliente_not_found(&w.delete(&url("/clientes/ana")).await);
    assert!(ids(&listado(&w, "").await["data"]["items"]).is_empty());
}

#[sqlx::test(migrations = "./migrations")]
async fn cycle_history_filters_by_movement_dates(pool: PgPool) {
    let w = world(pool).await;
    let pool = &w.h.pool;
    cliente(pool, "ana", "Ana", "+541111111111", 1).await;
    ciclo(
        pool,
        "enero",
        "ana",
        "CERRADO",
        "timestamptz '2025-01-01 09:00:00+00'",
    )
    .await;
    deuda(pool, "de", "enero", 1, "10", "2025-01-10").await;
    ciclo(
        pool,
        "marzo",
        "ana",
        "CERRADO",
        "timestamptz '2025-03-01 09:00:00+00'",
    )
    .await;
    deuda(pool, "dm", "marzo", 1, "10", "2025-03-05").await;
    pago(pool, "pm", "marzo", "10", "2025-04-02").await;
    ciclo(
        pool,
        "junio",
        "ana",
        "ABIERTO",
        "timestamptz '2025-06-01 09:00:00+00'",
    )
    .await;
    deuda(pool, "dj", "junio", 1, "10", "2025-06-03").await;
    borrar(pool, "DeudaCC", "dj").await;
    for (query, expected) in [
        ("", vec!["junio", "marzo", "enero"]),
        ("?from=2025-03-01", vec!["marzo"]),
        ("?to=2025-01-10", vec!["enero"]),
        ("?from=2025-04-02&to=2025-04-02", vec!["marzo"]),
        ("?from=2025-01-11&to=2025-03-04", vec![]),
        ("?from=2025-06-01", vec![]),
    ] {
        let reply = w.get(&url(&format!("/clientes/ana/ciclos{query}"))).await;
        assert_eq!(reply.status.as_u16(), 200, "{query}: {}", reply.text());
        assert_eq!(ids(&reply.json()["items"]), expected, "{query}");
    }
    let bad = w
        .get(&url("/clientes/ana/ciclos?from=2025-1-01&to=x"))
        .await;
    let pattern = r"Invalid string: must match pattern /^\d{4}-\d{2}-\d{2}$/";
    assert_invalid(&bad, flat(json!({"from": [pattern], "to": [pattern]})));
    let item = w
        .get(&url("/clientes/ana/ciclos?to=2025-01-31"))
        .await
        .json()["items"][0]
        .clone();
    assert_eq!(item["total_adeudado"], json!(10));
    assert_eq!(item["deudas"][0]["id"], json!("de"));
}

#[sqlx::test(migrations = "./migrations")]
async fn emails_follow_the_zod_pattern(pool: PgPool) {
    let w = world(pool).await;
    let cases = [
        ("a@b.co", true),
        ("a.b@c.d", false),
        ("a..b@c.co", false),
        (".a@b.co", false),
        ("a.@b.co", false),
        ("a@b", false),
        ("a@-b.co", false),
        ("a@b-.co", true),
        ("a@b.c", false),
        ("A_B+c-d'e@x-y.example.COM", true),
        ("a@b.c0", false),
        ("ñ@b.co", false),
        ("a@b..co", false),
        ("a b@c.co", false),
        ("a@b_c.co", false),
        ("\"a\"@b.co", false),
        ("a@[1.2.3.4]", false),
        ("a@b.co.", false),
        ("-a@b.co", true),
        ("a-@b.co", true),
        ("a+@b.co", true),
        ("a@1b.co", true),
    ];
    for (n, (email, valid)) in cases.into_iter().enumerate() {
        let body = json!({"nombre": format!("E{n}"), "telefono": "1155550000", "email": email});
        let reply = w.send_json("POST", &url("/clientes"), &body).await;
        if valid {
            assert_eq!(reply.status.as_u16(), 201, "{email}: {}", reply.text());
            assert_eq!(reply.json()["item"]["email"], json!(email));
        } else {
            assert_invalid(&reply, flat(json!({"email": ["Email inválido"]})));
        }
    }
}
