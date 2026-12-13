use std::collections::HashMap;

use rust_decimal::Decimal;
use serde_json::{Value, json};
use sqlx::FromRow;

use super::money::{self, decimal_number, number};
use super::{dates, query};
use crate::auth::input::js_truthy;
use crate::cart::js::{to_number, to_string};
use crate::error::AppError;
use crate::state::AppState;

const UNCATEGORIZED: &str = "sin_categoria";

struct JsMap<T> {
    keys: Vec<String>,
    index: HashMap<String, usize>,
    values: Vec<T>,
}

fn is_array_index(key: &str) -> Option<u32> {
    if key.is_empty() || (key.len() > 1 && key.starts_with('0')) {
        return None;
    }
    if !key.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    key.parse::<u32>().ok().filter(|n| *n < u32::MAX)
}

impl<T> JsMap<T> {
    fn new() -> JsMap<T> {
        JsMap {
            keys: Vec::new(),
            index: HashMap::new(),
            values: Vec::new(),
        }
    }

    fn get_mut(&mut self, key: &str) -> Option<&mut T> {
        let position = *self.index.get(key)?;
        self.values.get_mut(position)
    }

    fn insert(&mut self, key: &str, value: T) {
        self.index.insert(key.to_string(), self.values.len());
        self.keys.push(key.to_string());
        self.values.push(value);
    }

    fn entry(&mut self, key: &str, make: impl FnOnce() -> T) -> &mut T {
        if !self.index.contains_key(key) {
            self.insert(key, make());
        }
        let position = self.index[key];
        &mut self.values[position]
    }

    fn ordered(self) -> Vec<(String, T)> {
        let mut numeric: Vec<(u32, String, T)> = Vec::new();
        let mut named: Vec<(String, T)> = Vec::new();
        for (key, value) in self.keys.into_iter().zip(self.values) {
            match is_array_index(&key) {
                Some(n) => numeric.push((n, key, value)),
                None => named.push((key, value)),
            }
        }
        numeric.sort_by_key(|(n, _, _)| *n);
        numeric
            .into_iter()
            .map(|(_, key, value)| (key, value))
            .chain(named)
            .collect()
    }
}

#[derive(FromRow)]
struct CurrentRow {
    total: String,
    tax: String,
    payment_method: String,
    source: String,
    ms: i64,
    items: Value,
    loaded_manually: bool,
    products: Value,
}

#[derive(FromRow)]
struct PreviousRow {
    total: String,
    items: Value,
}

struct ProductStat {
    product_id: String,
    title: String,
    quantity_sold: f64,
    revenue: Decimal,
}

struct CategoryStat {
    category_id: String,
    name: String,
    count: i64,
    revenue: Decimal,
}

struct Counter {
    count: i64,
    revenue: Decimal,
}

fn items_of(value: &Value) -> &[Value] {
    match value {
        Value::Array(items) => items,
        _ => &[],
    }
}

fn field<'a>(item: &'a Value, key: &str) -> Option<&'a Value> {
    item.as_object().and_then(|map| map.get(key))
}

fn quantity_of(item: &Value) -> f64 {
    let quantity = field(item, "quantity").map_or(f64::NAN, to_number);
    if quantity.is_nan() || quantity == 0.0 {
        1.0
    } else {
        quantity
    }
}

fn text_or(item: &Value, key: &str, fallback: &str) -> String {
    match field(item, key) {
        Some(value) if js_truthy(value) => to_string(Some(value)),
        _ => fallback.to_string(),
    }
}

fn percent_change(current: f64, previous: f64) -> f64 {
    if previous > 0.0 {
        ((current - previous) / previous) * 100.0
    } else if current > 0.0 {
        100.0
    } else {
        0.0
    }
}

fn category_of(products: &Value) -> Vec<String> {
    items_of(products)
        .iter()
        .map(|product| match field(product, "categoryId") {
            Some(Value::String(id)) if !id.is_empty() => id.clone(),
            _ => UNCATEGORIZED.to_string(),
        })
        .collect()
}

fn amount(text: &str) -> Result<Decimal, AppError> {
    money::from_text(text)
}

pub async fn analytics(
    state: &AppState,
    start_date: Option<&str>,
    end_date: Option<&str>,
) -> Result<Value, AppError> {
    let tz = state.config.app_tz.as_str();
    let range = query::day_range(start_date, end_date, tz, 30)?;
    let start_dt = range.start_day.at(0, 0, 0, 0);
    let end_dt = range.end_day.at(23, 59, 59, 999_000_000);
    let range_days = dates::days_between(start_dt, end_dt) + 1;
    let prev_end_day = dates::add_days(range.start_day, -1)?;
    let prev_start_day = dates::add_days(prev_end_day, -(range_days - 1))?;
    let prev_start = dates::start_of(prev_start_day, tz)?;
    let prev_end = dates::end_of(prev_end_day, tz)?;

    let current: Vec<CurrentRow> = sqlx::query_as(
        r#"SELECT trim_scale(s.total)::text AS total,
                  trim_scale(s.tax)::text AS tax,
                  s.payment_method::text AS payment_method,
                  s.source::text AS source,
                  (extract(epoch FROM s.created_at) * 1000)::bigint AS ms,
                  s.items AS items,
                  s."loadedManually" AS loaded_manually,
                  COALESCE(
                    (SELECT json_agg(json_build_object('id', p.id, 'categoryId', p."categoryId"))
                       FROM "_ProductsToSales" l JOIN "Products" p ON p.id = l."A"
                      WHERE l."B" = s.id),
                    '[]'::json) AS products
           FROM "Sales" s
           WHERE s.created_at >= $1::timestamptz AND s.created_at <= $2::timestamptz
           ORDER BY s.created_at ASC"#,
    )
    .bind(dates::iso(range.start))
    .bind(dates::iso(range.end))
    .fetch_all(&state.db)
    .await?;
    let previous: Vec<PreviousRow> = sqlx::query_as(
        r#"SELECT trim_scale(total)::text AS total, items
           FROM "Sales"
           WHERE created_at >= $1::timestamptz AND created_at <= $2::timestamptz"#,
    )
    .bind(dates::iso(prev_start))
    .bind(dates::iso(prev_end))
    .fetch_all(&state.db)
    .await?;
    let categories: Vec<(String, String)> = sqlx::query_as(
        r#"SELECT id, title FROM "Categories" WHERE status = 'active'::"CategoryStatus""#,
    )
    .fetch_all(&state.db)
    .await?;

    let mut revenue_total = Decimal::ZERO;
    let mut units_sold = 0.0_f64;
    let mut tax_collected = Decimal::ZERO;
    let mut product_map: JsMap<ProductStat> = JsMap::new();
    let mut category_map: JsMap<CategoryStat> = JsMap::new();
    let mut hours: Vec<Counter> = (0..24)
        .map(|_| Counter {
            count: 0,
            revenue: Decimal::ZERO,
        })
        .collect();
    for (id, title) in categories {
        let key = id.clone();
        category_map.insert(
            &key,
            CategoryStat {
                category_id: id,
                name: title,
                count: 0,
                revenue: Decimal::ZERO,
            },
        );
    }
    category_map.insert(
        UNCATEGORIZED,
        CategoryStat {
            category_id: UNCATEGORIZED.to_string(),
            name: "Sin categoría".to_string(),
            count: 0,
            revenue: Decimal::ZERO,
        },
    );

    let mut totals: Vec<Decimal> = Vec::with_capacity(current.len());
    let mut sale_categories: Vec<Vec<String>> = Vec::with_capacity(current.len());
    for row in &current {
        let total = amount(&row.total)?;
        totals.push(total);
        revenue_total = money::add(revenue_total, total)?;
        let tax_percent = amount(&row.tax)?;
        if tax_percent > Decimal::ZERO {
            let divisor = money::add(Decimal::ONE, money::div(tax_percent, Decimal::ONE_HUNDRED)?)?;
            let net = money::div(total, divisor)?;
            tax_collected = money::add(tax_collected, money::sub(total, net)?)?;
        }
        let created = jiff::Timestamp::from_millisecond(row.ms).map_err(dates::internal)?;
        let local = dates::local(created, tz)?;
        let bucket = &mut hours[usize::try_from(local.hour()).unwrap_or(0).min(23)];
        bucket.count += 1;
        bucket.revenue = money::add(bucket.revenue, total)?;

        let items = items_of(&row.items);
        for item in items {
            let quantity = quantity_of(item);
            units_sold += quantity;
            let product_id = text_or(item, "id", "manual");
            let title = text_or(item, "title", "Producto");
            let price = field(item, "price")
                .map(to_number)
                .filter(|n| !n.is_nan() && *n != 0.0)
                .unwrap_or(0.0);
            let revenue = money::from_f64(price).unwrap_or(Decimal::ZERO);
            let stat = product_map.entry(&product_id, || ProductStat {
                product_id: product_id.clone(),
                title,
                quantity_sold: 0.0,
                revenue: Decimal::ZERO,
            });
            stat.quantity_sold += quantity;
            stat.revenue = money::add(stat.revenue, revenue)?;
        }
        let categories_of_sale = category_of(&row.products);
        for category_id in &categories_of_sale {
            if let Some(stat) = category_map.get_mut(category_id) {
                stat.count += 1;
            }
        }
        if row.loaded_manually
            && let Some(stat) = category_map.get_mut(UNCATEGORIZED)
        {
            stat.count += i64::try_from(items.len()).unwrap_or(0);
        }
        sale_categories.push(categories_of_sale);
    }
    let keys: Vec<String> = category_map.keys.clone();
    for key in keys {
        let mut revenue = Decimal::ZERO;
        for (index, row) in current.iter().enumerate() {
            let matches = sale_categories[index].contains(&key)
                || (key == UNCATEGORIZED && row.loaded_manually);
            if matches {
                revenue = money::add(revenue, totals[index])?;
            }
        }
        if let Some(stat) = category_map.get_mut(&key) {
            stat.revenue = revenue;
        }
    }

    let mut previous_revenue = Decimal::ZERO;
    let mut previous_units = 0.0_f64;
    for row in &previous {
        previous_revenue = money::add(previous_revenue, amount(&row.total)?)?;
        for item in items_of(&row.items) {
            previous_units += quantity_of(item);
        }
    }

    let sales_count = current.len() as f64;
    let previous_count = previous.len() as f64;
    let revenue_f = money::to_f64(revenue_total);
    let previous_revenue_f = money::to_f64(previous_revenue);
    let average = if current.is_empty() {
        0.0
    } else {
        revenue_f / sales_count
    };

    let mut by_day: JsMap<(String, i64, Decimal)> = JsMap::new();
    for offset in 0..range_days.max(0) {
        let key = dates::format_day(dates::add_days(range.start_day, offset)?);
        by_day.insert(&key, (key.clone(), 0, Decimal::ZERO));
    }
    let mut methods: JsMap<(String, Counter)> = JsMap::new();
    let mut sources: JsMap<(String, Counter)> = JsMap::new();
    for (index, row) in current.iter().enumerate() {
        let created = jiff::Timestamp::from_millisecond(row.ms).map_err(dates::internal)?;
        let key = dates::format_day(dates::local(created, tz)?.date());
        let day = by_day.entry(&key, || (key.clone(), 0, Decimal::ZERO));
        day.1 += 1;
        day.2 = money::add(day.2, totals[index])?;
        let method = methods.entry(&row.payment_method, || {
            (
                row.payment_method.clone(),
                Counter {
                    count: 0,
                    revenue: Decimal::ZERO,
                },
            )
        });
        method.1.count += 1;
        method.1.revenue = money::add(method.1.revenue, totals[index])?;
        let source = sources.entry(&row.source, || {
            (
                row.source.clone(),
                Counter {
                    count: 0,
                    revenue: Decimal::ZERO,
                },
            )
        });
        source.1.count += 1;
        source.1.revenue = money::add(source.1.revenue, totals[index])?;
    }
    let timeseries: Vec<(String, i64, Decimal)> =
        by_day.ordered().into_iter().map(|(_, day)| day).collect();
    let mut best: (String, Decimal, i64) = (String::new(), Decimal::ZERO, 0);
    let mut worst: Option<(String, Decimal, i64)> = None;
    for (date, count, revenue) in timeseries.iter().filter(|(_, count, _)| *count > 0) {
        if *revenue > best.1 {
            best = (date.clone(), *revenue, *count);
        }
        if worst.as_ref().is_none_or(|current| *revenue < current.1) {
            worst = Some((date.clone(), *revenue, *count));
        }
    }
    let worst = worst.unwrap_or((String::new(), Decimal::ZERO, 0));

    let mut top: Vec<ProductStat> = product_map.ordered().into_iter().map(|(_, s)| s).collect();
    top.sort_by(|a, b| {
        b.quantity_sold
            .partial_cmp(&a.quantity_sold)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    top.truncate(5);
    let mut by_category: Vec<CategoryStat> = category_map
        .ordered()
        .into_iter()
        .map(|(_, s)| s)
        .filter(|s| s.count > 0 || s.revenue > Decimal::ZERO)
        .collect();
    by_category.sort_by_key(|stat| std::cmp::Reverse(stat.revenue));

    let growth_units = percent_change(units_sold, previous_units);
    Ok(json!({
        "success": true,
        "analytics": {
            "range": {
                "start_date": dates::format_day(range.start_day),
                "end_date": dates::format_day(range.end_day),
                "days": range_days,
            },
            "totals": {
                "sales_count": current.len(),
                "revenue_total": decimal_number(revenue_total),
                "avg_order_value": number(average),
                "total_units_sold": number(units_sold),
                "total_tax_collected": decimal_number(tax_collected),
                "best_day": {
                    "date": best.0,
                    "revenue": decimal_number(best.1),
                    "count": best.2,
                },
                "worst_day": {
                    "date": worst.0,
                    "revenue": decimal_number(worst.1),
                    "count": worst.2,
                },
            },
            "previous": {
                "sales_count": previous.len(),
                "revenue_total": decimal_number(previous_revenue),
                "total_units_sold": number(previous_units),
            },
            "growth": {
                "revenue_percent": number(percent_change(revenue_f, previous_revenue_f)),
                "count_percent": number(percent_change(sales_count, previous_count)),
                "units_percent": number(growth_units),
            },
            "timeseries": {
                "by_day": timeseries
                    .iter()
                    .map(|(date, count, revenue)| json!({
                        "date": date,
                        "count": count,
                        "revenue": decimal_number(*revenue),
                    }))
                    .collect::<Vec<_>>(),
            },
            "breakdowns": {
                "payment_methods": methods
                    .ordered()
                    .into_iter()
                    .map(|(_, (method, counter))| json!({
                        "method": method,
                        "count": counter.count,
                        "revenue": decimal_number(counter.revenue),
                    }))
                    .collect::<Vec<_>>(),
                "sources": sources
                    .ordered()
                    .into_iter()
                    .map(|(_, (source, counter))| json!({
                        "source": source,
                        "count": counter.count,
                        "revenue": decimal_number(counter.revenue),
                    }))
                    .collect::<Vec<_>>(),
                "by_category": by_category
                    .iter()
                    .map(|stat| json!({
                        "category_id": stat.category_id,
                        "name": stat.name,
                        "count": stat.count,
                        "revenue": decimal_number(stat.revenue),
                    }))
                    .collect::<Vec<_>>(),
                "by_hour": hours
                    .iter()
                    .enumerate()
                    .map(|(hour, counter)| json!({
                        "hour": hour,
                        "count": counter.count,
                        "revenue": decimal_number(counter.revenue),
                    }))
                    .collect::<Vec<_>>(),
            },
            "top_products": top
                .iter()
                .map(|stat| json!({
                    "product_id": stat.product_id,
                    "title": stat.title,
                    "quantity_sold": number(stat.quantity_sold),
                    "revenue": decimal_number(stat.revenue),
                }))
                .collect::<Vec<_>>(),
        },
    }))
}
