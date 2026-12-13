use jiff::Timestamp;
use jiff::civil::Date;

use super::dates;
use crate::auth::input::js_number;
use crate::error::AppError;
use crate::routes::users::{param, query_params};

const MAX_WINDOW: f64 = 9_007_199_254_740_991.0;

#[derive(Debug, Clone, Default)]
pub struct ListParams {
    pub page: Option<String>,
    pub per_page: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub pending: bool,
}

impl ListParams {
    pub fn from_raw(raw: Option<String>) -> ListParams {
        let params = query_params(raw);
        let per_page = param(&params, "per_page").or_else(|| param(&params, "limit"));
        let pending = param(&params, "pending")
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("true"));
        ListParams {
            page: param(&params, "page"),
            per_page,
            start_date: param(&params, "start_date"),
            end_date: param(&params, "end_date"),
            pending,
        }
    }
}

pub struct Window {
    pub start: Timestamp,
    pub end: Timestamp,
    pub start_day: Date,
    pub end_day: Date,
    pub take: i64,
    pub skip: i64,
    pub page: f64,
}

pub fn number_or(raw: Option<&str>, fallback: f64) -> f64 {
    match raw.and_then(js_number) {
        Some(value) if value != 0.0 => value,
        _ => fallback,
    }
}

pub fn day_param(raw: Option<&str>) -> Option<Date> {
    raw.filter(|text| !text.is_empty())
        .and_then(dates::parse_day)
}

pub struct Range {
    pub start: Timestamp,
    pub end: Timestamp,
    pub start_day: Date,
    pub end_day: Date,
}

pub fn day_range(
    start_date: Option<&str>,
    end_date: Option<&str>,
    tz: &str,
    default_start_days_back: i64,
) -> Result<Range, AppError> {
    let now = dates::local(dates::now(), tz)?;
    let today = now.date();
    let start_day = match day_param(start_date) {
        Some(day) => day,
        None => dates::add_days(today, -default_start_days_back)?,
    };
    let end_day = day_param(end_date).unwrap_or(today);
    Ok(Range {
        start: dates::start_of(start_day, tz)?,
        end: dates::end_of(end_day, tz)?,
        start_day,
        end_day,
    })
}

pub fn window(params: &ListParams, tz: &str) -> Result<Window, AppError> {
    let page = number_or(params.page.as_deref(), 1.0).max(1.0);
    let take = number_or(params.per_page.as_deref(), 10.0).max(1.0);
    let skip = (page - 1.0) * take;
    if take.fract() != 0.0 || skip.fract() != 0.0 || take > MAX_WINDOW || skip > MAX_WINDOW {
        return Err(AppError::database_validation());
    }
    let range = day_range(
        params.start_date.as_deref(),
        params.end_date.as_deref(),
        tz,
        0,
    )?;
    Ok(Window {
        start: range.start,
        end: range.end,
        start_day: range.start_day,
        end_day: range.end_day,
        take: take as i64,
        skip: skip as i64,
        page,
    })
}
