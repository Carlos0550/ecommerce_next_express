use jiff::civil::{Date, DateTime};
use jiff::{Span, Timestamp};

use crate::error::AppError;

const MS_PER_DAY: i64 = 86_400_000;

pub fn internal(error: impl std::fmt::Display) -> AppError {
    AppError::internal(error.to_string())
}

pub fn invalid_time_value() -> AppError {
    AppError::internal("Invalid time value")
}

pub fn now() -> Timestamp {
    Timestamp::from_millisecond(Timestamp::now().as_millisecond()).unwrap_or(Timestamp::UNIX_EPOCH)
}

pub fn local(ts: Timestamp, tz: &str) -> Result<DateTime, AppError> {
    ts.in_tz(tz).map(|zoned| zoned.datetime()).map_err(internal)
}

pub fn instant(dt: DateTime, tz: &str) -> Result<Timestamp, AppError> {
    dt.in_tz(tz)
        .map(|zoned| zoned.timestamp())
        .map_err(internal)
}

pub fn start_of(date: Date, tz: &str) -> Result<Timestamp, AppError> {
    instant(date.at(0, 0, 0, 0), tz)
}

pub fn end_of(date: Date, tz: &str) -> Result<Timestamp, AppError> {
    instant(date.at(23, 59, 59, 999_000_000), tz)
}

pub fn add_days(date: Date, days: i64) -> Result<Date, AppError> {
    date.checked_add(Span::new().days(days)).map_err(internal)
}

pub fn day_number(date: Date) -> i64 {
    let year = i64::from(date.year());
    let month = i64::from(date.month());
    let day = i64::from(date.day());
    let shifted = if month <= 2 { year - 1 } else { year };
    let era = shifted.div_euclid(400);
    let year_of_era = shifted - era * 400;
    let month_index = (month + 9) % 12;
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

pub fn wall_ms(dt: DateTime) -> i64 {
    day_number(dt.date()) * MS_PER_DAY
        + i64::from(dt.hour()) * 3_600_000
        + i64::from(dt.minute()) * 60_000
        + i64::from(dt.second()) * 1_000
        + i64::from(dt.millisecond())
}

pub fn days_between(start: DateTime, end: DateTime) -> i64 {
    (wall_ms(end) - wall_ms(start)) / MS_PER_DAY
}

pub fn format_day(date: Date) -> String {
    format!("{:04}-{:02}-{:02}", date.year(), date.month(), date.day())
}

pub fn iso(ts: Timestamp) -> String {
    match ts.in_tz("UTC") {
        Ok(z) => format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
            z.year(),
            z.month(),
            z.day(),
            z.hour(),
            z.minute(),
            z.second(),
            z.millisecond()
        ),
        Err(_) => String::new(),
    }
}

fn digits(bytes: &[u8]) -> Option<i64> {
    if bytes.iter().all(u8::is_ascii_digit) {
        std::str::from_utf8(bytes).ok()?.parse().ok()
    } else {
        None
    }
}

pub fn parse_day(text: &str) -> Option<Date> {
    let trimmed = text.trim_start();
    let bytes = trimmed.as_bytes();
    if bytes.len() < 10 {
        return None;
    }
    if bytes[4].is_ascii_digit() || bytes[7].is_ascii_digit() {
        return None;
    }
    let year = digits(&bytes[0..4])?;
    let month = digits(&bytes[5..7])?;
    let day = digits(&bytes[8..10])?;
    if year == 0 {
        return None;
    }
    let first = Date::new(i16::try_from(year).ok()?, 1, 1).ok()?;
    let shifted = first.checked_add(Span::new().months(month - 1)).ok()?;
    shifted.checked_add(Span::new().days(day - 1)).ok()
}

pub fn month_abbreviation(month: i8) -> &'static str {
    match month {
        1 => "ene",
        2 => "feb",
        3 => "mar",
        4 => "abr",
        5 => "may",
        6 => "jun",
        7 => "jul",
        8 => "ago",
        9 => "sept",
        10 => "oct",
        11 => "nov",
        _ => "dic",
    }
}

pub fn format_long(ts: Timestamp, tz: &str) -> String {
    let Ok(zoned) = ts.in_tz(tz).or_else(|_| ts.in_tz("UTC")) else {
        return String::new();
    };
    let hour = zoned.hour();
    let (twelve, suffix) = match hour {
        0 => (12, "a. m."),
        1..=11 => (hour, "a. m."),
        12 => (12, "p. m."),
        _ => (hour - 12, "p. m."),
    };
    format!(
        "{} {} {}, {}:{:02} {}",
        zoned.day(),
        month_abbreviation(zoned.month()),
        zoned.year(),
        twelve,
        zoned.minute(),
        suffix
    )
}
