#![allow(dead_code)]

use serde_json::{Value, json};
use sqlx::{AssertSqlSafe, PgPool};

use super::{Reply, e1::assert_app_error};

pub const CC: &str = "/api/cuentas-corrientes";
pub const CC_METHODS: &str =
    r#"Invalid option: expected one of "EFECTIVO"|"TARJETA"|"TRANSFERENCIA"|"QR"|"NINGUNO""#;
pub const ESTADOS: &str =
    r#"Invalid option: expected one of "abierto"|"vencido"|"cerrado"|"sin_ciclos""#;
pub const CLIENTE_KEYS: [&str; 10] = [
    "id",
    "nombre",
    "telefono",
    "email",
    "direccion",
    "notas",
    "is_active",
    "deleted_at",
    "created_at",
    "updated_at",
];
pub const CICLO_KEYS: [&str; 6] = [
    "id",
    "cuentaId",
    "estado",
    "fecha_apertura",
    "fecha_cierre",
    "created_at",
];
pub const DEUDA_KEYS: [&str; 12] = [
    "id",
    "cicloId",
    "cantidad",
    "titulo",
    "precio_unit",
    "total",
    "fecha",
    "notas",
    "is_active",
    "deleted_at",
    "created_at",
    "updated_at",
];
pub const PAGO_KEYS: [&str; 10] = [
    "id",
    "cicloId",
    "monto",
    "payment_method",
    "fecha",
    "notas",
    "is_active",
    "deleted_at",
    "created_at",
    "updated_at",
];

pub fn url(path: &str) -> String {
    format!("{CC}{path}")
}

pub async fn day(pool: &PgPool, offset: i32) -> String {
    sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT to_char((now() AT TIME ZONE 'UTC')::date + ({offset}), 'YYYY-MM-DD')"
    )))
    .fetch_one(pool)
    .await
    .unwrap()
}

pub async fn cliente(pool: &PgPool, id: &str, nombre: &str, telefono: &str, minute: u32) {
    sqlx::query(
        r#"INSERT INTO "ClienteCC" (id, nombre, telefono, email, created_at, updated_at)
           VALUES ($1, $2, $3, $4, $5::text::timestamptz, $5::text::timestamptz)"#,
    )
    .bind(id)
    .bind(nombre)
    .bind(telefono)
    .bind(format!("{id}@cc.test"))
    .bind(format!("2025-01-01T10:{minute:02}:00.000Z"))
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        r#"INSERT INTO "CuentaCorriente" (id, "clienteId", created_at)
           VALUES ($1, $2, timestamptz '2025-01-01 10:00:00+00')"#,
    )
    .bind(format!("cu_{id}"))
    .bind(id)
    .execute(pool)
    .await
    .unwrap();
}

pub async fn cliente_sin_cuenta(pool: &PgPool, id: &str) {
    sqlx::query(
        r#"INSERT INTO "ClienteCC" (id, nombre, telefono, updated_at)
           VALUES ($1, $1, '+541155550000', now())"#,
    )
    .bind(id)
    .execute(pool)
    .await
    .unwrap();
}

pub async fn borrar_cliente(pool: &PgPool, id: &str) {
    sqlx::query(r#"UPDATE "ClienteCC" SET deleted_at = now(), is_active = false WHERE id = $1"#)
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
}

pub async fn ciclo(pool: &PgPool, id: &str, cliente: &str, estado: &str, apertura: &str) {
    sqlx::query(AssertSqlSafe(format!(
        r#"INSERT INTO "Ciclo" (id, "cuentaId", estado, fecha_apertura, fecha_cierre, created_at)
           VALUES ($1, $2, $3::text::"CicloEstado", {apertura},
                   CASE WHEN $3 = 'CERRADO' THEN {apertura} END, {apertura})"#
    )))
    .bind(id)
    .bind(format!("cu_{cliente}"))
    .bind(estado)
    .execute(pool)
    .await
    .unwrap();
}

pub async fn deuda(pool: &PgPool, id: &str, ciclo: &str, cantidad: i32, precio: &str, fecha: &str) {
    sqlx::query(
        r#"INSERT INTO "DeudaCC" (id, "cicloId", cantidad, titulo, precio_unit, total, fecha, created_at, updated_at)
           VALUES ($1, $2, $3, $4, $5::text::numeric, $3 * $5::text::numeric, $6::text::date,
                   timestamptz '2025-02-01 10:00:00+00', timestamptz '2025-02-01 10:00:00+00')"#,
    )
    .bind(id)
    .bind(ciclo)
    .bind(cantidad)
    .bind(format!("Producto {id}"))
    .bind(precio)
    .bind(fecha)
    .execute(pool)
    .await
    .unwrap();
}

pub async fn pago(pool: &PgPool, id: &str, ciclo: &str, monto: &str, fecha: &str) {
    sqlx::query(
        r#"INSERT INTO "PagoCC" (id, "cicloId", monto, payment_method, fecha, created_at, updated_at)
           VALUES ($1, $2, $3::text::numeric, 'EFECTIVO', $4::text::date,
                   timestamptz '2025-02-02 10:00:00+00', timestamptz '2025-02-02 10:00:00+00')"#,
    )
    .bind(id)
    .bind(ciclo)
    .bind(monto)
    .bind(fecha)
    .execute(pool)
    .await
    .unwrap();
}

pub async fn borrar(pool: &PgPool, table: &str, id: &str) {
    sqlx::query(AssertSqlSafe(format!(
        r#"UPDATE "{table}" SET deleted_at = now(), is_active = false WHERE id = $1"#
    )))
    .bind(id)
    .execute(pool)
    .await
    .unwrap();
}

pub async fn vencimiento(pool: &PgPool, dias: i32) {
    sqlx::query(
        r#"INSERT INTO "BusinessData" (id, name, email, phone, address, city, state, cc_vencimiento_dias)
           VALUES ('biz1', 'Tienda', 't@t.test', '1', 'Calle', 'Rosario', 'SF', $1)"#,
    )
    .bind(dias)
    .execute(pool)
    .await
    .unwrap();
}

pub async fn estado(pool: &PgPool, ciclo: &str) -> (String, bool) {
    sqlx::query_as(r#"SELECT estado::text, fecha_cierre IS NOT NULL FROM "Ciclo" WHERE id = $1"#)
        .bind(ciclo)
        .fetch_one(pool)
        .await
        .unwrap()
}

pub async fn ciclos_de(pool: &PgPool, cliente: &str) -> Vec<(String, String)> {
    sqlx::query_as(
        r#"SELECT id, estado::text FROM "Ciclo" WHERE "cuentaId" = $1 ORDER BY fecha_apertura, id"#,
    )
    .bind(format!("cu_{cliente}"))
    .fetch_all(pool)
    .await
    .unwrap()
}

pub async fn deudas_de(pool: &PgPool, ciclo: &str) -> Vec<Value> {
    sqlx::query_scalar(
        r#"SELECT json_build_object('cantidad', cantidad, 'titulo', titulo,
             'precio_unit', precio_unit::text, 'total', total::text, 'fecha', fecha::text,
             'activa', is_active AND deleted_at IS NULL)
           FROM "DeudaCC" WHERE "cicloId" = $1 ORDER BY created_at, titulo"#,
    )
    .bind(ciclo)
    .fetch_all(pool)
    .await
    .unwrap()
}

pub async fn pagos_de(pool: &PgPool, ciclo: &str) -> Vec<Value> {
    sqlx::query_scalar(
        r#"SELECT json_build_object('monto', monto::text, 'payment_method', payment_method::text,
             'fecha', fecha::text, 'notas', notas, 'activo', is_active AND deleted_at IS NULL)
           FROM "PagoCC" WHERE "cicloId" = $1 ORDER BY created_at, id"#,
    )
    .bind(ciclo)
    .fetch_all(pool)
    .await
    .unwrap()
}

pub async fn count(pool: &PgPool, table: &str) -> i64 {
    sqlx::query_scalar(AssertSqlSafe(format!(r#"SELECT count(*) FROM "{table}""#)))
        .fetch_one(pool)
        .await
        .unwrap()
}

pub fn flat(fields: Value) -> Value {
    json!({ "formErrors": [], "fieldErrors": fields })
}

pub fn assert_invalid(reply: &Reply, details: Value) {
    assert_app_error(reply, 400, "invalid_payload", "Datos inválidos");
    assert_eq!(reply.json()["details"], details, "{}", reply.text());
}

pub fn assert_cliente_not_found(reply: &Reply) {
    assert_app_error(reply, 404, "cliente_cc_not_found", "Cliente no encontrado");
}

pub fn ids(list: &Value) -> Vec<String> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap().to_string())
        .collect()
}
