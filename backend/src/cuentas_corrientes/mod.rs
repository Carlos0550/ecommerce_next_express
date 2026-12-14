pub mod schema;

use jiff::civil::Date;
use rust_decimal::Decimal;
use serde_json::{Map, Value, json};
use sqlx::{AssertSqlSafe, Postgres, Transaction};

use crate::egresos::schema::parse_float;
use crate::error::AppError;
use crate::sales::TIMESTAMP;
use crate::sales::{dates, money};
use crate::state::AppState;
use schema::{ClienteInput, DeudaUpdate, DeudasInput, ListQuery, PagoInput, RangeQuery};

const DEFAULT_VENCIMIENTO: i32 = 30;
const DAY_FORMAT: &str = r#"'YYYY-MM-DD"T00:00:00.000Z"'"#;

fn cliente_not_found() -> AppError {
    AppError::not_found("cliente_cc_not_found", "Cliente no encontrado")
}

fn deuda_not_found() -> AppError {
    AppError::not_found("deuda_cc_not_found", "Deuda no encontrada")
}

fn pago_not_found() -> AppError {
    AppError::not_found("pago_cc_not_found", "Pago no encontrado")
}

fn invalid_phone(message: String) -> AppError {
    AppError::bad_request("invalid_phone", message)
}

fn cliente_exists() -> AppError {
    AppError::conflict(
        "cliente_cc_exists",
        "Ya existe un cliente con ese nombre y teléfono",
    )
}

fn invalid_date(text: &str) -> AppError {
    AppError::bad_request("invalid_date", format!("Fecha inválida: {text}"))
}

pub fn normalize_phone(raw: &str) -> Result<String, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(invalid_phone("El teléfono es obligatorio".to_string()));
    }
    let candidate = if trimmed.starts_with('+') {
        trimmed.to_string()
    } else {
        format!("+54{}", trimmed.trim_start_matches('0'))
    };
    match phonenumber::parse(None, &candidate) {
        Ok(number) if phonenumber::is_valid(&number) => {
            Ok(number.format().mode(phonenumber::Mode::E164).to_string())
        }
        _ => Err(invalid_phone(format!("Teléfono inválido: {raw}"))),
    }
}

pub fn parse_ars(raw: &str) -> f64 {
    let text: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    if text.is_empty() {
        return f64::NAN;
    }
    let commas = text.matches(',').count();
    let dots = text.matches('.').count();
    let normalized = if commas > 0 && dots > 0 {
        if text.rfind(',') > text.rfind('.') {
            text.replace('.', "").replacen(',', ".", 1)
        } else {
            text.replace(',', "")
        }
    } else if commas > 0 {
        if commas > 1 {
            text.replace(',', "")
        } else {
            text.replace(',', ".")
        }
    } else if dots > 0 {
        let after = text.rsplit('.').next().unwrap_or("");
        let thousands = dots > 1 || (after.len() == 3 && after.chars().all(|c| c.is_ascii_digit()));
        if thousands {
            text.replace('.', "")
        } else {
            text
        }
    } else {
        text
    };
    parse_float(&normalized)
}

pub struct Linea {
    pub cantidad: i64,
    pub titulo: String,
    pub precio_unit: f64,
}

enum Parsed<'a> {
    Line(&'a str, &'a str, &'a str),
    EmptyTitle,
    Invalid,
}

fn split_line(line: &str) -> Parsed<'_> {
    let Some(digits) = line.find(|c: char| !c.is_ascii_digit()) else {
        return Parsed::Invalid;
    };
    if digits == 0 {
        return Parsed::Invalid;
    }
    let (cantidad, rest) = line.split_at(digits);
    if !rest.starts_with(char::is_whitespace) {
        return Parsed::Invalid;
    }
    let body = rest.trim_end();
    let run_start = body
        .char_indices()
        .rev()
        .find(|(_, c)| !(c.is_ascii_digit() || *c == '.' || *c == ','))
        .map_or(0, |(index, c)| index + c.len_utf8());
    let mut price_start = run_start;
    if body[..price_start].ends_with('-') {
        price_start -= 1;
    }
    let price = &body[price_start..];
    if run_start >= body.len() {
        return Parsed::Invalid;
    }
    let before = &body[..price_start];
    if !before.ends_with(char::is_whitespace) {
        return Parsed::Invalid;
    }
    let titulo = before.trim();
    if titulo.is_empty() {
        return if before.chars().count() >= 3 {
            Parsed::EmptyTitle
        } else {
            Parsed::Invalid
        };
    }
    Parsed::Line(cantidad, titulo, price)
}

pub fn parse_productos(texto: &str) -> Result<Vec<Linea>, AppError> {
    let lines: Vec<&str> = texto
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line).trim())
        .filter(|line| !line.is_empty())
        .collect();
    if lines.is_empty() {
        return Err(AppError::bad_request(
            "empty_products",
            "Tenés que cargar al menos un producto",
        ));
    }
    let mut result = Vec::new();
    let mut errors = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let n = index + 1;
        let (cantidad, titulo, price) = match split_line(line) {
            Parsed::Line(cantidad, titulo, price) => (cantidad, titulo, price),
            Parsed::EmptyTitle => {
                errors.push(format!("Línea {n}: título vacío"));
                continue;
            }
            Parsed::Invalid => {
                errors.push(format!(
                    "Línea {n}: formato inválido. Usar: CANTIDAD TITULO PRECIO"
                ));
                continue;
            }
        };
        let precio = parse_ars(price);
        if !precio.is_finite() || precio < 0.0 {
            errors.push(format!("Línea {n}: precio inválido ({price})"));
            continue;
        }
        result.push(Linea {
            cantidad: cantidad.parse::<i64>().unwrap_or(i64::MAX),
            titulo: titulo.trim().to_string(),
            precio_unit: precio,
        });
    }
    if !errors.is_empty() {
        return Err(AppError::bad_request(
            "invalid_products_text",
            "Errores en el texto de productos",
        )
        .with_details(json!({ "errors": errors })));
    }
    Ok(result)
}

fn day_of(text: &str) -> Result<Date, AppError> {
    let parse = || -> Option<Date> {
        let year = text.get(0..4)?.parse::<i16>().ok()?;
        let month = text.get(5..7)?.parse::<i8>().ok()?;
        let day = text.get(8..10)?.parse::<i8>().ok()?;
        Date::new(year, month, day).ok()
    };
    parse().ok_or_else(|| invalid_date(text))
}

fn today() -> Result<Date, AppError> {
    Ok(dates::local(dates::now(), "UTC")?.date())
}

fn not_future(date: Date, message: &str) -> Result<(), AppError> {
    if date > today()? {
        Err(AppError::bad_request("future_date", message))
    } else {
        Ok(())
    }
}

fn total_of(cantidad: Decimal, precio: Decimal) -> Result<Decimal, AppError> {
    Ok(money::round_cents(money::mul(cantidad, precio)?))
}

fn cliente_fields(alias: &str, with_deleted: bool) -> String {
    let deleted = if with_deleted {
        format!("'deleted_at', to_char({alias}.deleted_at, {TIMESTAMP}),")
    } else {
        String::new()
    };
    format!(
        r#"'id', {alias}.id, 'nombre', {alias}.nombre, 'telefono', {alias}.telefono,
           'email', {alias}.email, 'direccion', {alias}.direccion, 'notas', {alias}.notas,
           'is_active', {alias}.is_active, {deleted}
           'created_at', to_char({alias}.created_at AT TIME ZONE 'UTC', {TIMESTAMP}),
           'updated_at', to_char({alias}.updated_at AT TIME ZONE 'UTC', {TIMESTAMP})"#
    )
}

fn cuenta_fields() -> String {
    format!(
        r#"'id', cu.id, 'clienteId', cu."clienteId",
           'created_at', to_char(cu.created_at AT TIME ZONE 'UTC', {TIMESTAMP})"#
    )
}

fn ciclo_fields() -> String {
    format!(
        r#"'id', ci.id, 'cuentaId', ci."cuentaId", 'estado', ci.estado::text,
           'fecha_apertura', to_char(ci.fecha_apertura AT TIME ZONE 'UTC', {TIMESTAMP}),
           'fecha_cierre', to_char(ci.fecha_cierre AT TIME ZONE 'UTC', {TIMESTAMP}),
           'created_at', to_char(ci.created_at AT TIME ZONE 'UTC', {TIMESTAMP})"#
    )
}

fn deuda_object() -> String {
    format!(
        r#"json_build_object('id', d.id, 'cicloId', d."cicloId", 'cantidad', d.cantidad,
           'titulo', d.titulo, 'precio_unit', trim_scale(d.precio_unit)::text,
           'total', trim_scale(d.total)::text, 'fecha', to_char(d.fecha, {DAY_FORMAT}),
           'notas', d.notas, 'is_active', d.is_active,
           'deleted_at', to_char(d.deleted_at, {TIMESTAMP}),
           'created_at', to_char(d.created_at AT TIME ZONE 'UTC', {TIMESTAMP}),
           'updated_at', to_char(d.updated_at AT TIME ZONE 'UTC', {TIMESTAMP}))"#
    )
}

fn pago_object() -> String {
    format!(
        r#"json_build_object('id', p.id, 'cicloId', p."cicloId",
           'monto', trim_scale(p.monto)::text, 'payment_method', p.payment_method::text,
           'fecha', to_char(p.fecha, {DAY_FORMAT}), 'notas', p.notas, 'is_active', p.is_active,
           'deleted_at', to_char(p.deleted_at, {TIMESTAMP}),
           'created_at', to_char(p.created_at AT TIME ZONE 'UTC', {TIMESTAMP}),
           'updated_at', to_char(p.updated_at AT TIME ZONE 'UTC', {TIMESTAMP}))"#
    )
}

const ACTIVE_DEUDAS: &str =
    r#""DeudaCC" d WHERE d."cicloId" = ci.id AND d.is_active AND d.deleted_at IS NULL"#;
const ACTIVE_PAGOS: &str =
    r#""PagoCC" p WHERE p."cicloId" = ci.id AND p.is_active AND p.deleted_at IS NULL"#;

fn vencido_sql(dias: i32) -> String {
    format!(
        r#"(ci.estado = 'ABIERTO' AND now() > (coalesce(
             (SELECT max(p.fecha) FROM {ACTIVE_PAGOS})::timestamp AT TIME ZONE 'UTC',
             ci.fecha_apertura) + make_interval(days => {dias})))"#
    )
}

fn ciclo_object(dias: i32) -> String {
    format!(
        r#"json_build_object({},
             'deudas', coalesce((SELECT json_agg({} ORDER BY d.fecha, d.created_at, d.id) FROM {ACTIVE_DEUDAS}), '[]'::json),
             'pagos', coalesce((SELECT json_agg({} ORDER BY p.fecha DESC, p.created_at DESC, p.id DESC) FROM {ACTIVE_PAGOS}), '[]'::json),
             '_d', (SELECT coalesce(sum(d.total), 0) FROM {ACTIVE_DEUDAS})::text,
             '_p', (SELECT coalesce(sum(p.monto), 0) FROM {ACTIVE_PAGOS})::text,
             'vencido', {})"#,
        ciclo_fields(),
        deuda_object(),
        pago_object(),
        vencido_sql(dias)
    )
}

fn take_decimal(map: &mut Map<String, Value>, key: &str) -> Result<Decimal, AppError> {
    match map.remove(key) {
        Some(Value::String(text)) => money::from_text(&text),
        _ => Ok(Decimal::ZERO),
    }
}

fn finish_ciclo(value: Value) -> Result<Value, AppError> {
    let Value::Object(mut map) = value else {
        return Ok(value);
    };
    let deudas = take_decimal(&mut map, "_d")?;
    let pagos = take_decimal(&mut map, "_p")?;
    let vencido = map.remove("vencido").unwrap_or(Value::Bool(false));
    let saldo = (deudas - pagos).max(Decimal::ZERO);
    map.insert("total_adeudado".into(), money::decimal_number(deudas));
    map.insert("total_pagado".into(), money::decimal_number(pagos));
    map.insert("saldo_pendiente".into(), money::decimal_number(saldo));
    map.insert(
        "vencido".into(),
        Value::Bool(vencido.as_bool().unwrap_or(false)),
    );
    Ok(Value::Object(map))
}

async fn vencimiento_dias(state: &AppState) -> Result<i32, AppError> {
    let dias: Option<i32> = sqlx::query_scalar(
        r#"SELECT cc_vencimiento_dias FROM "BusinessData" ORDER BY id ASC LIMIT 1"#,
    )
    .fetch_optional(&state.db)
    .await?;
    Ok(dias.filter(|d| *d > 0).unwrap_or(DEFAULT_VENCIMIENTO))
}

fn search_term(search: Option<String>) -> Option<String> {
    search
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub async fn list_clientes(state: &AppState, query: ListQuery) -> Result<Value, AppError> {
    let dias = vencimiento_dias(state).await?;
    let page = query.page.max(1);
    let limit = query.limit.clamp(1, 200);
    let term = search_term(query.search);
    let cte = format!(
        r#"WITH base AS (
             SELECT c.*,
               (SELECT ci.id FROM "Ciclo" ci WHERE ci."cuentaId" = cu.id AND ci.estado = 'ABIERTO'
                ORDER BY ci.fecha_apertura DESC, ci.id DESC LIMIT 1) AS abierto,
               EXISTS (SELECT 1 FROM "Ciclo" ci WHERE ci."cuentaId" = cu.id) AS tiene
             FROM "ClienteCC" c LEFT JOIN "CuentaCorriente" cu ON cu."clienteId" = c.id
             WHERE c.is_active AND c.deleted_at IS NULL
               AND ($1::text IS NULL OR strpos(lower(c.nombre), lower($1)) > 0
                    OR strpos(lower(c.telefono), lower($1)) > 0
                    OR strpos(lower(coalesce(c.email, '')), lower($1)) > 0)
           ), estados AS (
             SELECT b.*, CASE
               WHEN b.abierto IS NOT NULL THEN
                 CASE WHEN (SELECT {} FROM "Ciclo" ci WHERE ci.id = b.abierto) THEN 'vencido' ELSE 'abierto' END
               WHEN b.tiene THEN 'cerrado'
               ELSE 'sin_ciclos' END AS estado
             FROM base b
           )"#,
        vencido_sql(dias)
    );
    let sql = format!(
        r#"{cte}
           SELECT json_build_object({},
             '_d', (SELECT coalesce(sum(d.total), 0) FROM "DeudaCC" d
                    WHERE d."cicloId" = e.abierto AND d.is_active AND d.deleted_at IS NULL)::text,
             '_p', (SELECT coalesce(sum(p.monto), 0) FROM "PagoCC" p
                    WHERE p."cicloId" = e.abierto AND p.is_active AND p.deleted_at IS NULL)::text,
             'estado_ciclo_actual', e.estado, 'ciclo_abierto_id', e.abierto)
           FROM estados e WHERE ($2::text IS NULL OR e.estado = $2)
           ORDER BY e.created_at DESC, e.id DESC LIMIT $3 OFFSET $4"#,
        cliente_fields("e", false)
    );
    let rows: Vec<Value> = sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(&term)
        .bind(&query.estado)
        .bind(limit)
        .bind((page - 1) * limit)
        .fetch_all(&state.db)
        .await?;
    let total: i64 = sqlx::query_scalar(AssertSqlSafe(format!(
        "{cte} SELECT count(*) FROM estados e WHERE ($2::text IS NULL OR e.estado = $2)"
    )))
    .bind(&term)
    .bind(&query.estado)
    .fetch_one(&state.db)
    .await?;
    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        let Value::Object(mut map) = row else {
            continue;
        };
        let deudas = take_decimal(&mut map, "_d")?;
        let pagos = take_decimal(&mut map, "_p")?;
        let estado = map.remove("estado_ciclo_actual").unwrap_or(Value::Null);
        let abierto = map.remove("ciclo_abierto_id").unwrap_or(Value::Null);
        map.insert("total_adeudado".into(), money::decimal_number(deudas));
        map.insert("total_entregado".into(), money::decimal_number(pagos));
        map.insert("estado_ciclo_actual".into(), estado);
        map.insert("ciclo_abierto_id".into(), abierto);
        items.push(Value::Object(map));
    }
    let pages = ((total + limit - 1) / limit).max(1);
    Ok(json!({
        "ok": true,
        "data": {
            "items": items,
            "pagination": {
                "total": total,
                "page": page,
                "limit": limit,
                "totalPages": pages,
                "hasNextPage": page < pages,
                "hasPrevPage": page > 1,
            },
        },
    }))
}

struct ClienteRow {
    cliente: Value,
    cuenta: Option<Value>,
}

async fn find_cliente(state: &AppState, id: &str) -> Result<ClienteRow, AppError> {
    let sql = format!(
        r#"SELECT json_build_object({}),
             (SELECT json_build_object({}) FROM "CuentaCorriente" cu WHERE cu."clienteId" = c.id)
           FROM "ClienteCC" c WHERE c.id = $1 AND c.deleted_at IS NULL"#,
        cliente_fields("c", true),
        cuenta_fields()
    );
    let row: Option<(Value, Option<Value>)> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(&state.db)
        .await?;
    let (cliente, cuenta) = row.ok_or_else(cliente_not_found)?;
    Ok(ClienteRow { cliente, cuenta })
}

async fn ciclos(
    state: &AppState,
    cuenta_id: &str,
    range: Option<(Option<Date>, Option<Date>)>,
) -> Result<Vec<Value>, AppError> {
    let dias = vencimiento_dias(state).await?;
    let (from, to, filtered) = match range {
        Some((from, to)) => (from, to, true),
        None => (None, None, false),
    };
    let movement = |table: &str, alias: &str| {
        format!(
            r#"EXISTS (SELECT 1 FROM "{table}" {alias} WHERE {alias}."cicloId" = ci.id
                 AND {alias}.is_active AND {alias}.deleted_at IS NULL
                 AND ($2::date IS NULL OR {alias}.fecha >= $2::date)
                 AND ($3::date IS NULL OR {alias}.fecha <= $3::date))"#
        )
    };
    let sql = format!(
        r#"SELECT {} FROM "Ciclo" ci WHERE ci."cuentaId" = $1
             AND (NOT $4 OR {} OR {})
           ORDER BY ci.fecha_apertura DESC, ci.id DESC"#,
        ciclo_object(dias),
        movement("DeudaCC", "d"),
        movement("PagoCC", "p")
    );
    let rows: Vec<Value> = sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(cuenta_id)
        .bind(from.map(|d| d.to_string()))
        .bind(to.map(|d| d.to_string()))
        .bind(filtered)
        .fetch_all(&state.db)
        .await?;
    rows.into_iter().map(finish_ciclo).collect()
}

fn merge(mut base: Value, extra: Vec<(&str, Value)>) -> Value {
    if let Value::Object(map) = &mut base {
        for (key, value) in extra {
            map.insert(key.to_string(), value);
        }
    }
    base
}

pub async fn get_cliente(state: &AppState, id: &str) -> Result<Value, AppError> {
    let row = find_cliente(state, id).await?;
    let (cuenta, actual) = match row.cuenta {
        Some(cuenta) => {
            let cuenta_id = cuenta["id"].as_str().unwrap_or_default().to_string();
            let list = ciclos(state, &cuenta_id, None).await?;
            let actual = list
                .iter()
                .find(|c| c["estado"] == "ABIERTO")
                .cloned()
                .unwrap_or(Value::Null);
            (merge(cuenta, vec![("ciclos", Value::Array(list))]), actual)
        }
        None => (Value::Null, Value::Null),
    };
    Ok(json!({
        "ok": true,
        "item": merge(row.cliente, vec![("cuenta", cuenta), ("ciclo_actual", actual)]),
    }))
}

async fn cliente_with_cuenta(state: &AppState, id: &str) -> Result<Value, AppError> {
    let row = find_cliente(state, id).await?;
    Ok(merge(
        row.cliente,
        vec![("cuenta", row.cuenta.unwrap_or(Value::Null))],
    ))
}

fn blank_to_null(value: Option<String>) -> Option<String> {
    value.filter(|v| !v.is_empty())
}

async fn duplicate(
    state: &AppState,
    nombre: &str,
    telefono: &str,
    except: Option<&str>,
) -> Result<bool, AppError> {
    let found: Option<String> = sqlx::query_scalar(
        r#"SELECT id FROM "ClienteCC"
           WHERE nombre = $1 AND telefono = $2 AND deleted_at IS NULL
             AND ($3::text IS NULL OR id <> $3) LIMIT 1"#,
    )
    .bind(nombre)
    .bind(telefono)
    .bind(except)
    .fetch_optional(&state.db)
    .await?;
    Ok(found.is_some())
}

pub async fn create_cliente(state: &AppState, input: ClienteInput) -> Result<Value, AppError> {
    let telefono = normalize_phone(input.telefono.as_deref().unwrap_or(""))?;
    let nombre = input.nombre.unwrap_or_default();
    if duplicate(state, &nombre, &telefono, None).await? {
        return Err(cliente_exists());
    }
    let id = cuid::cuid1();
    let mut tx = state.db.begin().await?;
    sqlx::query(
        r#"INSERT INTO "ClienteCC" (id, nombre, telefono, email, direccion, notas, updated_at)
           VALUES ($1, $2, $3, $4, $5, $6, now())"#,
    )
    .bind(&id)
    .bind(&nombre)
    .bind(&telefono)
    .bind(blank_to_null(input.email))
    .bind(blank_to_null(input.direccion))
    .bind(blank_to_null(input.notas))
    .execute(&mut *tx)
    .await?;
    sqlx::query(r#"INSERT INTO "CuentaCorriente" (id, "clienteId") VALUES ($1, $2)"#)
        .bind(cuid::cuid1())
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(json!({ "ok": true, "item": cliente_with_cuenta(state, &id).await? }))
}

type ClienteActual = (String, String, Option<String>, Option<String>, Option<String>);

pub async fn update_cliente(
    state: &AppState,
    id: &str,
    input: ClienteInput,
) -> Result<Value, AppError> {
    let existing: Option<ClienteActual> = sqlx::query_as(
        r#"SELECT nombre, telefono, email, direccion, notas FROM "ClienteCC"
               WHERE id = $1 AND deleted_at IS NULL"#,
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?;
    let (nombre, telefono, email, direccion, notas) = existing.ok_or_else(cliente_not_found)?;
    let touched = input.nombre.is_some() || input.telefono.is_some();
    let new_phone = match &input.telefono {
        Some(raw) => normalize_phone(raw)?,
        None => telefono,
    };
    let new_name = input.nombre.unwrap_or(nombre);
    if touched && duplicate(state, &new_name, &new_phone, Some(id)).await? {
        return Err(cliente_exists());
    }
    let pick = |incoming: Option<String>, current: Option<String>| match incoming {
        Some(value) => blank_to_null(Some(value)),
        None => current,
    };
    sqlx::query(
        r#"UPDATE "ClienteCC" SET nombre = $2, telefono = $3, email = $4, direccion = $5,
             notas = $6, updated_at = now() WHERE id = $1"#,
    )
    .bind(id)
    .bind(&new_name)
    .bind(&new_phone)
    .bind(pick(input.email, email))
    .bind(pick(input.direccion, direccion))
    .bind(pick(input.notas, notas))
    .execute(&state.db)
    .await?;
    Ok(json!({ "ok": true, "item": cliente_with_cuenta(state, id).await? }))
}

pub async fn delete_cliente(state: &AppState, id: &str) -> Result<(), AppError> {
    let done = sqlx::query(
        r#"UPDATE "ClienteCC" SET deleted_at = now() AT TIME ZONE 'UTC', is_active = false,
             updated_at = now() WHERE id = $1 AND deleted_at IS NULL"#,
    )
    .bind(id)
    .execute(&state.db)
    .await?;
    if done.rows_affected() == 0 {
        return Err(cliente_not_found());
    }
    Ok(())
}

fn range_day(text: Option<String>) -> Result<Option<Date>, AppError> {
    match text {
        None => Ok(None),
        Some(text) => day_of(&text)
            .map(Some)
            .map_err(|_| AppError::database_validation()),
    }
}

pub async fn list_ciclos(
    state: &AppState,
    cliente_id: &str,
    range: RangeQuery,
) -> Result<Value, AppError> {
    let row = find_cliente(state, cliente_id).await?;
    let Some(cuenta) = row.cuenta else {
        return Ok(json!({ "ok": true, "items": [] }));
    };
    let from = range_day(range.from)?;
    let to = range_day(range.to)?;
    let filter = (from.is_some() || to.is_some()).then_some((from, to));
    let cuenta_id = cuenta["id"].as_str().unwrap_or_default().to_string();
    let items = ciclos(state, &cuenta_id, filter).await?;
    Ok(json!({ "ok": true, "items": items }))
}

async fn sums(
    tx: &mut Transaction<'_, Postgres>,
    ciclo: &str,
) -> Result<(Decimal, Decimal), AppError> {
    let (deudas, pagos): (String, String) = sqlx::query_as(
        r#"SELECT
             (SELECT coalesce(sum(total), 0) FROM "DeudaCC"
              WHERE "cicloId" = $1 AND is_active AND deleted_at IS NULL)::text,
             (SELECT coalesce(sum(monto), 0) FROM "PagoCC"
              WHERE "cicloId" = $1 AND is_active AND deleted_at IS NULL)::text"#,
    )
    .bind(ciclo)
    .fetch_one(&mut **tx)
    .await?;
    Ok((money::from_text(&deudas)?, money::from_text(&pagos)?))
}

async fn oldest_deuda(
    tx: &mut Transaction<'_, Postgres>,
    ciclo: &str,
) -> Result<Option<Date>, AppError> {
    let oldest: Option<String> = sqlx::query_scalar(
        r#"SELECT min(fecha)::text FROM "DeudaCC"
           WHERE "cicloId" = $1 AND is_active AND deleted_at IS NULL"#,
    )
    .bind(ciclo)
    .fetch_one(&mut **tx)
    .await?;
    oldest.map(|text| day_of(&text)).transpose()
}

async fn recalcular(tx: &mut Transaction<'_, Postgres>, ciclo: &str) -> Result<(), AppError> {
    let (deudas, pagos) = sums(tx, ciclo).await?;
    let estado: Option<String> =
        sqlx::query_scalar(r#"SELECT estado::text FROM "Ciclo" WHERE id = $1"#)
            .bind(ciclo)
            .fetch_optional(&mut **tx)
            .await?;
    let sql = match estado.as_deref() {
        Some("ABIERTO") if pagos >= deudas && deudas > Decimal::ZERO => {
            r#"UPDATE "Ciclo" SET estado = 'CERRADO', fecha_cierre = now() WHERE id = $1"#
        }
        Some("CERRADO") if pagos < deudas => {
            r#"UPDATE "Ciclo" SET estado = 'ABIERTO', fecha_cierre = NULL WHERE id = $1"#
        }
        _ => return Ok(()),
    };
    sqlx::query(sql).bind(ciclo).execute(&mut **tx).await?;
    Ok(())
}

pub async fn add_deudas(
    state: &AppState,
    cliente_id: &str,
    input: DeudasInput,
) -> Result<Value, AppError> {
    let row = find_cliente(state, cliente_id).await?;
    let Some(cuenta) = row.cuenta else {
        return Err(AppError::bad_request(
            "no_cuenta",
            "El cliente no tiene cuenta corriente",
        ));
    };
    let cuenta_id = cuenta["id"].as_str().unwrap_or_default().to_string();
    let lineas = parse_productos(&input.productos)?;
    let fecha = day_of(&input.fecha_default)?;
    not_future(fecha, "La fecha no puede ser futura")?;
    let mut rows = Vec::with_capacity(lineas.len());
    for linea in &lineas {
        let precio = money::from_f64(linea.precio_unit)?;
        let cantidad = Decimal::from(linea.cantidad);
        rows.push((linea, precio, total_of(cantidad, precio)?));
    }

    let mut tx = state.db.begin().await?;
    sqlx::query(r#"SELECT id FROM "CuentaCorriente" WHERE id = $1 FOR UPDATE"#)
        .bind(&cuenta_id)
        .execute(&mut *tx)
        .await?;
    let open: Option<String> = sqlx::query_scalar(
        r#"SELECT id FROM "Ciclo" WHERE "cuentaId" = $1 AND estado = 'ABIERTO'
           ORDER BY fecha_apertura DESC, id DESC LIMIT 1"#,
    )
    .bind(&cuenta_id)
    .fetch_optional(&mut *tx)
    .await?;
    let ciclo_id = match open {
        Some(id) => {
            if let Some(oldest) = oldest_deuda(&mut tx, &id).await?
                && fecha < oldest
            {
                return Err(AppError::bad_request(
                    "date_before_oldest",
                    format!(
                        "La fecha ({}) no puede ser anterior a la deuda más antigua del ciclo actual ({oldest})",
                        input.fecha_default
                    ),
                ));
            }
            id
        }
        None => {
            let id = cuid::cuid1();
            sqlx::query(r#"INSERT INTO "Ciclo" (id, "cuentaId") VALUES ($1, $2)"#)
                .bind(&id)
                .bind(&cuenta_id)
                .execute(&mut *tx)
                .await?;
            id
        }
    };
    for (linea, precio, total) in rows {
        sqlx::query(
            r#"INSERT INTO "DeudaCC" (id, "cicloId", cantidad, titulo, precio_unit, total, fecha, updated_at)
               VALUES ($1, $2, $3, $4, $5::numeric, $6::numeric, $7::date, now())"#,
        )
        .bind(cuid::cuid1())
        .bind(&ciclo_id)
        .bind(i32::try_from(linea.cantidad).map_err(|_| AppError::database_validation())?)
        .bind(&linea.titulo)
        .bind(precio.to_string())
        .bind(total.to_string())
        .bind(fecha.to_string())
        .execute(&mut *tx)
        .await?;
    }
    recalcular(&mut tx, &ciclo_id).await?;
    tx.commit().await?;

    let sql = format!(
        r#"SELECT json_build_object({}) FROM "Ciclo" ci WHERE ci.id = $1"#,
        ciclo_fields()
    );
    let ciclo: Value = sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(&ciclo_id)
        .fetch_one(&state.db)
        .await?;
    Ok(json!({ "ok": true, "data": { "ciclo_id": ciclo_id, "ciclo": ciclo } }))
}

async fn deuda_json(state: &AppState, id: &str) -> Result<Value, AppError> {
    let sql = format!(
        r#"SELECT {} FROM "DeudaCC" d WHERE d.id = $1"#,
        deuda_object()
    );
    Ok(sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(id)
        .fetch_one(&state.db)
        .await?)
}

async fn pago_json(state: &AppState, id: &str) -> Result<Value, AppError> {
    let sql = format!(
        r#"SELECT {} FROM "PagoCC" p WHERE p.id = $1"#,
        pago_object()
    );
    Ok(sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(id)
        .fetch_one(&state.db)
        .await?)
}

pub async fn update_deuda(
    state: &AppState,
    id: &str,
    input: DeudaUpdate,
) -> Result<Value, AppError> {
    let existing: Option<(String, i32, String)> = sqlx::query_as(
        r#"SELECT "cicloId", cantidad, precio_unit::text FROM "DeudaCC"
           WHERE id = $1 AND deleted_at IS NULL"#,
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?;
    let (ciclo, cantidad, precio) = existing.ok_or_else(deuda_not_found)?;
    let mut new_cantidad: Option<i32> = None;
    let mut new_precio: Option<Decimal> = None;
    let mut new_total: Option<Decimal> = None;
    if let Some(cantidad) = input.cantidad {
        let precio = match input.precio_unit {
            Some(value) => money::from_f64(value)?,
            None => money::from_text(&precio)?,
        };
        let cantidad = money::from_f64(cantidad)?;
        new_total = Some(total_of(cantidad, precio)?);
        new_cantidad = Some(
            cantidad
                .to_string()
                .parse::<i32>()
                .map_err(|_| AppError::database_validation())?,
        );
        new_precio = Some(precio);
    } else if let Some(value) = input.precio_unit {
        let precio = money::from_f64(value)?;
        new_total = Some(total_of(Decimal::from(cantidad), precio)?);
        new_precio = Some(precio);
    }
    let fecha = match &input.fecha {
        Some(text) => {
            let day = day_of(text)?;
            not_future(day, "La fecha no puede ser futura")?;
            Some(day)
        }
        None => None,
    };
    let notas_set = input.notas.is_some();
    let mut tx = state.db.begin().await?;
    sqlx::query(
        r#"UPDATE "DeudaCC" SET
             cantidad = coalesce($2, cantidad),
             precio_unit = coalesce($3::numeric, precio_unit),
             total = coalesce($4::numeric, total),
             titulo = coalesce($5, titulo),
             notas = CASE WHEN $6 THEN $7 ELSE notas END,
             fecha = coalesce($8::date, fecha),
             updated_at = now()
           WHERE id = $1"#,
    )
    .bind(id)
    .bind(new_cantidad)
    .bind(new_precio.map(|p| p.to_string()))
    .bind(new_total.map(|t| t.to_string()))
    .bind(&input.titulo)
    .bind(notas_set)
    .bind(blank_to_null(input.notas))
    .bind(fecha.map(|d| d.to_string()))
    .execute(&mut *tx)
    .await?;
    recalcular(&mut tx, &ciclo).await?;
    tx.commit().await?;
    Ok(json!({ "ok": true, "item": deuda_json(state, id).await? }))
}

async fn soft_delete(
    state: &AppState,
    table: &str,
    id: &str,
    missing: AppError,
) -> Result<(), AppError> {
    let mut tx = state.db.begin().await?;
    let ciclo: Option<String> = sqlx::query_scalar(AssertSqlSafe(format!(
        r#"UPDATE "{table}" SET deleted_at = now() AT TIME ZONE 'UTC', is_active = false,
             updated_at = now() WHERE id = $1 AND deleted_at IS NULL RETURNING "cicloId""#
    )))
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(ciclo) = ciclo else {
        return Err(missing);
    };
    recalcular(&mut tx, &ciclo).await?;
    tx.commit().await?;
    Ok(())
}

pub async fn delete_deuda(state: &AppState, id: &str) -> Result<(), AppError> {
    soft_delete(state, "DeudaCC", id, deuda_not_found()).await
}

pub async fn delete_pago(state: &AppState, id: &str) -> Result<(), AppError> {
    soft_delete(state, "PagoCC", id, pago_not_found()).await
}

fn overpayment(saldo: Decimal) -> AppError {
    AppError::bad_request(
        "overpayment",
        format!("El monto excede el saldo pendiente (saldo: {saldo:.2})"),
    )
    .with_details(json!({ "saldo_pendiente": money::decimal_number(saldo) }))
}

pub async fn add_pago(
    state: &AppState,
    ciclo_id: &str,
    input: PagoInput,
) -> Result<Value, AppError> {
    let mut tx = state.db.begin().await?;
    let estado: Option<String> =
        sqlx::query_scalar(r#"SELECT estado::text FROM "Ciclo" WHERE id = $1 FOR UPDATE"#)
            .bind(ciclo_id)
            .fetch_optional(&mut *tx)
            .await?;
    match estado.as_deref() {
        None => {
            return Err(AppError::not_found(
                "ciclo_not_found",
                "Ciclo no encontrado",
            ));
        }
        Some("ABIERTO") => {}
        Some(_) => {
            return Err(AppError::bad_request(
                "ciclo_closed",
                "El ciclo está cerrado, no se pueden añadir pagos",
            ));
        }
    }
    let fecha = day_of(input.fecha.as_deref().unwrap_or(""))?;
    not_future(fecha, "La fecha de pago no puede ser futura")?;
    if let Some(oldest) = oldest_deuda(&mut tx, ciclo_id).await?
        && fecha < oldest
    {
        return Err(AppError::bad_request(
            "date_before_oldest",
            "La fecha de pago no puede ser anterior a la deuda más antigua del ciclo",
        ));
    }
    let monto = money::from_f64(input.monto.unwrap_or(0.0))?;
    let (deudas, pagos) = sums(&mut tx, ciclo_id).await?;
    let saldo = (deudas - pagos).max(Decimal::ZERO);
    if monto > saldo {
        return Err(overpayment(saldo));
    }
    let id = cuid::cuid1();
    sqlx::query(
        r#"INSERT INTO "PagoCC" (id, "cicloId", monto, payment_method, fecha, notas, updated_at)
           VALUES ($1, $2, $3::numeric, $4::"PaymentMethod", $5::date, $6, now())"#,
    )
    .bind(&id)
    .bind(ciclo_id)
    .bind(monto.to_string())
    .bind(input.payment_method.unwrap_or_default())
    .bind(fecha.to_string())
    .bind(blank_to_null(input.notas))
    .execute(&mut *tx)
    .await?;
    recalcular(&mut tx, ciclo_id).await?;
    tx.commit().await?;
    Ok(json!({ "ok": true, "item": pago_json(state, &id).await? }))
}

pub async fn update_pago(state: &AppState, id: &str, input: PagoInput) -> Result<Value, AppError> {
    let ciclo: Option<String> = sqlx::query_scalar(
        r#"SELECT "cicloId" FROM "PagoCC" WHERE id = $1 AND deleted_at IS NULL"#,
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?;
    let ciclo = ciclo.ok_or_else(pago_not_found)?;
    let fecha = match &input.fecha {
        Some(text) => {
            let day = day_of(text)?;
            not_future(day, "La fecha de pago no puede ser futura")?;
            Some(day)
        }
        None => None,
    };
    let mut tx = state.db.begin().await?;
    sqlx::query(r#"SELECT id FROM "Ciclo" WHERE id = $1 FOR UPDATE"#)
        .bind(&ciclo)
        .execute(&mut *tx)
        .await?;
    let monto = match input.monto {
        Some(value) => {
            let monto = money::from_f64(value)?;
            let actual: String =
                sqlx::query_scalar(r#"SELECT monto::text FROM "PagoCC" WHERE id = $1"#)
                    .bind(id)
                    .fetch_one(&mut *tx)
                    .await?;
            let (deudas, pagos) = sums(&mut tx, &ciclo).await?;
            let otros = pagos - money::from_text(&actual)?;
            let saldo = (deudas - otros).max(Decimal::ZERO);
            if monto > saldo {
                return Err(overpayment(saldo));
            }
            Some(monto)
        }
        None => None,
    };
    let notas_set = input.notas.is_some();
    sqlx::query(
        r#"UPDATE "PagoCC" SET
             monto = coalesce($2::numeric, monto),
             payment_method = coalesce($3::"PaymentMethod", payment_method),
             notas = CASE WHEN $4 THEN $5 ELSE notas END,
             fecha = coalesce($6::date, fecha),
             updated_at = now()
           WHERE id = $1"#,
    )
    .bind(id)
    .bind(monto.map(|m| m.to_string()))
    .bind(&input.payment_method)
    .bind(notas_set)
    .bind(blank_to_null(input.notas))
    .bind(fecha.map(|d| d.to_string()))
    .execute(&mut *tx)
    .await?;
    recalcular(&mut tx, &ciclo).await?;
    tx.commit().await?;
    Ok(json!({ "ok": true, "item": pago_json(state, id).await? }))
}
