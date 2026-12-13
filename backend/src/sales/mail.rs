use jiff::Timestamp;
use rust_decimal::Decimal;
use serde_json::Value;

use super::{dates, money};
use crate::auth::input::js_truthy;
use crate::cart::js::to_string;
use crate::mail::Email;
use crate::mail::templates::SALE_EMAIL;
use crate::mail::theme::{apply_theme, current_year, load_theme};
use crate::state::AppState;

pub struct MailLine {
    pub title: String,
    pub quantity: i64,
    pub options: Option<Value>,
    pub price: Decimal,
}

pub struct SaleMail {
    pub sale_id: String,
    pub source: String,
    pub payment_method: String,
    pub lines: Vec<MailLine>,
    pub subtotal: Decimal,
    pub tax_percent: f64,
    pub tax_amount: Decimal,
    pub final_total: Decimal,
    pub created_at: Timestamp,
    pub user_id: Option<i32>,
}

pub(crate) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '{' => out.push_str("&#123;"),
            '}' => out.push_str("&#125;"),
            other => out.push(other),
        }
    }
    out
}

fn options_text(options: &Option<Value>) -> String {
    let Some(Value::Array(items)) = options else {
        return String::new();
    };
    items
        .iter()
        .map(|option| {
            let get = |key: &str| option.as_object().and_then(|map| map.get(key));
            let value = match get("value") {
                Some(value) if js_truthy(value) => to_string(Some(value)),
                _ => to_string(get("values")),
            };
            format!("{}: {}", to_string(get("name")), value)
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn line_title(line: &MailLine) -> String {
    let options = options_text(&line.options);
    if options.is_empty() {
        format!("{} x{}", line.title, line.quantity)
    } else {
        format!("{} x{} ({options})", line.title, line.quantity)
    }
}

fn or_na(value: Option<String>) -> String {
    match value {
        Some(text) if !text.trim().is_empty() => text,
        _ => "N/A".to_string(),
    }
}

async fn recipients(state: &AppState) -> Result<Vec<String>, sqlx::Error> {
    let admins: Vec<String> = sqlx::query_scalar(
        r#"SELECT email FROM "User" WHERE role = 'ADMIN'::"UserRole" AND is_active = true ORDER BY id"#,
    )
    .fetch_all(&state.db)
    .await?;
    let admins: Vec<String> = admins
        .into_iter()
        .filter(|email| !email.is_empty())
        .collect();
    if !admins.is_empty() {
        return Ok(admins);
    }
    let fallback = state
        .config
        .sales_email_to
        .clone()
        .filter(|value| !value.is_empty())
        .or_else(|| {
            state
                .config
                .resend_from
                .clone()
                .filter(|value| !value.is_empty())
        });
    Ok(fallback.into_iter().collect())
}

async fn build(state: &AppState, sale: &SaleMail) -> Result<Option<Email>, sqlx::Error> {
    let buyer: Option<(String, String)> = match sale.user_id {
        Some(id) => {
            sqlx::query_as(r#"SELECT name, email FROM "User" WHERE id = $1"#)
                .bind(id)
                .fetch_optional(&state.db)
                .await?
        }
        None => None,
    };
    let theme = load_theme(&state.db).await?;
    let tz = state.config.app_tz.as_str();
    let rows: String = sale
        .lines
        .iter()
        .map(|line| {
            format!(
                "\n      <tr style=\"border-top:1px solid {{{{color_text_muted}}}};\">\n        <td style=\"padding:10px 12px; font-size:14px; color:{{{{color_text_main}}}};\">{}</td>\n        <td style=\"padding:10px 12px; font-size:14px; color:{{{{color_text_main}}}}; text-align:right;\">{}</td>\n      </tr>\n    ",
                escape(&line_title(line)),
                money::ars(line.price)
            )
        })
        .collect();
    let rows = if rows.is_empty() {
        "<tr><td style=\"padding:10px 12px; color:{{color_text_muted}};\" colspan=\"2\">Sin productos</td></tr>".to_string()
    } else {
        rows
    };
    let (buyer_name, buyer_email) = match buyer {
        Some((name, email)) => (Some(name), Some(email)),
        None => (None, None),
    };
    let html = SALE_EMAIL
        .replace("{{sale_id}}", &escape(&sale.sale_id))
        .replace("{{sale_date}}", &dates::format_long(sale.created_at, tz))
        .replace("{{buyer_name}}", &escape(&or_na(buyer_name)))
        .replace("{{buyer_email}}", &escape(&or_na(buyer_email)))
        .replace("{{source}}", &escape(&sale.source))
        .replace("{{payment_method}}", &escape(&sale.payment_method))
        .replace("{{products_list}}", &rows)
        .replace("{{subtotal}}", &money::ars(sale.subtotal))
        .replace(
            "{{tax_percent}}",
            &money::js_number_string(sale.tax_percent),
        )
        .replace("{{tax}}", &money::ars(sale.tax_amount))
        .replace("{{final_total}}", &money::ars(sale.final_total));
    let html = apply_theme(&html, &theme, current_year(tz));
    let to = recipients(state).await?;
    if to.is_empty() {
        tracing::warn!("No recipient configured for sale email");
        return Ok(None);
    }
    Ok(Some(Email {
        to,
        subject: "Nueva venta realizada".to_string(),
        text: Some(format!(
            "Nueva venta realizada - {} productos - Total: {}",
            sale.lines.len(),
            money::plain(sale.final_total)
        )),
        html: Some(html),
        from: None,
    }))
}

pub async fn send(state: &AppState, sale: SaleMail) {
    let email = match build(state, &sale).await {
        Ok(Some(email)) => email,
        Ok(None) => return,
        Err(error) => {
            tracing::error!(saleId = %sale.sale_id, error = %error, "sale_email_send_failed");
            return;
        }
    };
    if let Err(error) = state.mailer.send(email).await {
        tracing::error!(saleId = %sale.sale_id, error = %error, "sale_email_send_failed");
    }
}
