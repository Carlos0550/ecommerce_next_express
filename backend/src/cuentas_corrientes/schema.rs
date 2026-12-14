use serde_json::{Map, Value};

use crate::egresos::schema::{
    DATE_PATTERN, Flat, expected_string, is_date_shape, object_of, page_number, parse_float,
    string_param,
};
use crate::error::AppError;

pub const CC_METHODS: [&str; 5] = ["EFECTIVO", "TARJETA", "TRANSFERENCIA", "QR", "NINGUNO"];
pub const ESTADOS: [&str; 4] = ["abierto", "vencido", "cerrado", "sin_ciclos"];
const TOO_SHORT: &str = "Too small: expected string to have >=1 characters";
const DATE_MESSAGE: &str = "Fecha inválida (YYYY-MM-DD)";
const AMOUNT_MESSAGE: &str = "El monto debe ser mayor a 0";

fn options_message(options: &[&str]) -> String {
    let listed: Vec<String> = options.iter().map(|m| format!("\"{m}\"")).collect();
    format!("Invalid option: expected one of {}", listed.join("|"))
}

fn local_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '_' | '\'' | '+' | '-' | '.')
}

fn label_ok(label: &str) -> bool {
    let mut chars = label.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '-')
}

pub fn is_zod_email(email: &str) -> bool {
    if email.starts_with('.') || email.contains("..") {
        return false;
    }
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    let Some(last) = local.chars().last() else {
        return false;
    };
    if !local.chars().all(local_char)
        || !(last.is_ascii_alphanumeric() || matches!(last, '_' | '+' | '-'))
    {
        return false;
    }
    let labels: Vec<&str> = domain.split('.').collect();
    let Some((tld, rest)) = labels.split_last() else {
        return false;
    };
    !rest.is_empty()
        && tld.len() >= 2
        && tld.chars().all(|c| c.is_ascii_alphabetic())
        && rest.iter().all(|label| label_ok(label))
}

fn text(
    map: &Map<String, Value>,
    key: &str,
    required: bool,
    min_message: Option<&str>,
    flat: &mut Flat,
) -> Option<String> {
    match map.get(key) {
        None if !required => None,
        Some(Value::String(value)) => match min_message {
            Some(message) if value.is_empty() => {
                flat.field(key, message);
                None
            }
            _ => Some(value.trim().to_string()),
        },
        other => {
            flat.field(key, expected_string(other));
            None
        }
    }
}

fn date(map: &Map<String, Value>, key: &str, required: bool, flat: &mut Flat) -> Option<String> {
    match map.get(key) {
        None if !required => None,
        Some(Value::String(value)) if is_date_shape(value) => Some(value.clone()),
        Some(Value::String(_)) => {
            flat.field(key, DATE_MESSAGE);
            None
        }
        other => {
            flat.field(key, expected_string(other));
            None
        }
    }
}

fn mixed_number(
    map: &Map<String, Value>,
    key: &str,
    required: bool,
    flat: &mut Flat,
) -> Option<f64> {
    match map.get(key) {
        None if !required => None,
        Some(Value::Number(number)) => Some(number.as_f64().unwrap_or(f64::NAN)),
        Some(Value::String(value)) => Some(parse_float(value)),
        _ => {
            flat.field(key, "Invalid input");
            None
        }
    }
}

fn positive(map: &Map<String, Value>, key: &str, required: bool, flat: &mut Flat) -> Option<f64> {
    let number = mixed_number(map, key, required, flat)?;
    if number.is_finite() && number > 0.0 {
        Some(number)
    } else {
        flat.field(key, AMOUNT_MESSAGE);
        None
    }
}

fn method(map: &Map<String, Value>, required: bool, flat: &mut Flat) -> Option<String> {
    match map.get("payment_method") {
        None if !required => None,
        Some(Value::String(value)) if CC_METHODS.contains(&value.as_str()) => Some(value.clone()),
        _ => {
            flat.field("payment_method", options_message(&CC_METHODS));
            None
        }
    }
}

#[derive(Default)]
pub struct ClienteInput {
    pub nombre: Option<String>,
    pub telefono: Option<String>,
    pub email: Option<String>,
    pub direccion: Option<String>,
    pub notas: Option<String>,
}

pub fn parse_cliente(body: Option<&Value>, create: bool) -> Result<ClienteInput, AppError> {
    let mut flat = Flat::default();
    let mut input = ClienteInput::default();
    if let Some(map) = object_of(body, &mut flat) {
        let (nombre_message, telefono_message) = if create {
            ("El nombre es obligatorio", "El teléfono es obligatorio")
        } else {
            (TOO_SHORT, TOO_SHORT)
        };
        input.nombre = text(map, "nombre", create, Some(nombre_message), &mut flat);
        input.telefono = text(map, "telefono", create, Some(telefono_message), &mut flat);
        input.email = match map.get("email") {
            None => None,
            Some(Value::String(value)) if value.is_empty() => Some(String::new()),
            Some(Value::String(value)) if is_zod_email(value) => Some(value.trim().to_string()),
            Some(Value::String(_)) => {
                flat.field("email", "Email inválido");
                None
            }
            Some(_) => {
                flat.field("email", "Invalid input");
                None
            }
        };
        input.direccion = text(map, "direccion", false, None, &mut flat);
        input.notas = text(map, "notas", false, None, &mut flat);
    }
    flat.finish()?;
    Ok(input)
}

pub struct ListQuery {
    pub page: i64,
    pub limit: i64,
    pub search: Option<String>,
    pub estado: Option<String>,
}

fn values<'a>(params: &'a [(String, String)], key: &str) -> Vec<&'a str> {
    params
        .iter()
        .filter(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
        .collect()
}

pub fn parse_list(params: &[(String, String)]) -> Result<ListQuery, AppError> {
    let mut flat = Flat::default();
    let page = page_number(&values(params, "page"), "page", None, &mut flat);
    let limit = page_number(&values(params, "limit"), "limit", Some(200.0), &mut flat);
    let search = string_param(&values(params, "search"), "search", None, &mut flat);
    let estado = match values(params, "estado").as_slice() {
        [] => None,
        [one] if ESTADOS.contains(one) => Some((*one).to_string()),
        _ => {
            flat.field("estado", options_message(&ESTADOS));
            None
        }
    };
    flat.finish()?;
    Ok(ListQuery {
        page: page.unwrap_or(1),
        limit: limit.unwrap_or(20),
        search,
        estado,
    })
}

pub struct RangeQuery {
    pub from: Option<String>,
    pub to: Option<String>,
}

pub fn parse_range(params: &[(String, String)]) -> Result<RangeQuery, AppError> {
    let mut flat = Flat::default();
    let from = string_param(
        &values(params, "from"),
        "from",
        Some(DATE_PATTERN),
        &mut flat,
    );
    let to = string_param(&values(params, "to"), "to", Some(DATE_PATTERN), &mut flat);
    flat.finish()?;
    Ok(RangeQuery { from, to })
}

pub struct DeudasInput {
    pub productos: String,
    pub fecha_default: String,
}

pub fn parse_deudas(body: Option<&Value>) -> Result<DeudasInput, AppError> {
    let mut flat = Flat::default();
    let mut productos = None;
    let mut fecha = None;
    if let Some(map) = object_of(body, &mut flat) {
        productos = match map.get("productos") {
            Some(Value::String(value)) if value.is_empty() => {
                flat.field("productos", "Tenés que cargar al menos un producto");
                None
            }
            Some(Value::String(value)) => Some(value.clone()),
            other => {
                flat.field("productos", expected_string(other));
                None
            }
        };
        fecha = date(map, "fecha_default", true, &mut flat);
    }
    flat.finish()?;
    Ok(DeudasInput {
        productos: productos.unwrap_or_default(),
        fecha_default: fecha.unwrap_or_default(),
    })
}

#[derive(Default)]
pub struct DeudaUpdate {
    pub cantidad: Option<f64>,
    pub titulo: Option<String>,
    pub precio_unit: Option<f64>,
    pub fecha: Option<String>,
    pub notas: Option<String>,
}

pub fn parse_deuda_update(body: Option<&Value>) -> Result<DeudaUpdate, AppError> {
    let mut flat = Flat::default();
    let mut input = DeudaUpdate::default();
    if let Some(map) = object_of(body, &mut flat) {
        input.cantidad = mixed_number(map, "cantidad", false, &mut flat).and_then(|n| {
            if n.is_finite() && n.fract() == 0.0 && n > 0.0 {
                Some(n)
            } else {
                flat.field("cantidad", "Cantidad inválida");
                None
            }
        });
        input.titulo = text(map, "titulo", false, Some(TOO_SHORT), &mut flat);
        input.precio_unit = positive(map, "precio_unit", false, &mut flat);
        input.fecha = date(map, "fecha", false, &mut flat);
        input.notas = text(map, "notas", false, None, &mut flat);
    }
    flat.finish()?;
    Ok(input)
}

#[derive(Default)]
pub struct PagoInput {
    pub monto: Option<f64>,
    pub payment_method: Option<String>,
    pub fecha: Option<String>,
    pub notas: Option<String>,
}

pub fn parse_pago(body: Option<&Value>, create: bool) -> Result<PagoInput, AppError> {
    let mut flat = Flat::default();
    let mut input = PagoInput::default();
    if let Some(map) = object_of(body, &mut flat) {
        input.monto = positive(map, "monto", create, &mut flat);
        input.payment_method = method(map, create, &mut flat);
        input.fecha = date(map, "fecha", create, &mut flat);
        input.notas = text(map, "notas", false, None, &mut flat);
    }
    flat.finish()?;
    Ok(input)
}
