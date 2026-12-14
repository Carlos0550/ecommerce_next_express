use std::str::FromStr;

use rust_decimal::prelude::ToPrimitive;
use rust_decimal::{Decimal, RoundingStrategy};
use serde_json::{Number, Value};

use crate::error::AppError;

pub fn overflow() -> AppError {
    AppError::bad_request("database_error", "Error de base de datos")
}

pub fn from_f64(value: f64) -> Result<Decimal, AppError> {
    if !value.is_finite() {
        return Err(AppError::database_validation());
    }
    Decimal::from_str(&value.to_string()).map_err(|_| overflow())
}

pub fn from_text(text: &str) -> Result<Decimal, AppError> {
    Decimal::from_str(text).map_err(|_| overflow())
}

pub fn add(left: Decimal, right: Decimal) -> Result<Decimal, AppError> {
    left.checked_add(right).ok_or_else(overflow)
}

pub fn sub(left: Decimal, right: Decimal) -> Result<Decimal, AppError> {
    left.checked_sub(right).ok_or_else(overflow)
}

pub fn mul(left: Decimal, right: Decimal) -> Result<Decimal, AppError> {
    left.checked_mul(right).ok_or_else(overflow)
}

pub fn div(left: Decimal, right: Decimal) -> Result<Decimal, AppError> {
    left.checked_div(right).ok_or_else(overflow)
}

pub fn round_cents(value: Decimal) -> Decimal {
    value.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
}

pub fn plain(value: Decimal) -> String {
    value.normalize().to_string()
}

pub fn to_f64(value: Decimal) -> f64 {
    value.to_f64().unwrap_or(0.0)
}

pub fn number(value: f64) -> Value {
    if !value.is_finite() {
        return Value::Null;
    }
    if value.fract() == 0.0 && value.abs() < 9_007_199_254_740_992.0 {
        return Value::Number(Number::from(value as i64));
    }
    Number::from_f64(value).map_or(Value::Null, Value::Number)
}

pub fn decimal_number(value: Decimal) -> Value {
    number(to_f64(value))
}

pub fn js_number_string(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e21 {
        format!("{value:.0}")
    } else {
        value.to_string()
    }
}

pub fn ars(value: Decimal) -> String {
    let rounded = round_cents(value);
    let negative = rounded.is_sign_negative() && !rounded.is_zero();
    let text = rounded.abs().to_string();
    let (whole, fraction) = text.split_once('.').unwrap_or((text.as_str(), ""));
    let fraction = format!("{fraction:0<2}");
    let mut grouped = String::new();
    let digits: Vec<char> = whole.chars().collect();
    for (index, digit) in digits.iter().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(*digit);
    }
    let sign = if negative { "-" } else { "" };
    format!("{sign}$\u{a0}{grouped},{fraction}")
}
