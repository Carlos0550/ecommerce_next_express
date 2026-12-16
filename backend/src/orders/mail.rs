use rust_decimal::Decimal;

use crate::mail::Email;
use crate::mail::templates::PURCHASE_EMAIL;
use crate::mail::theme::{apply_theme, current_year};
use crate::sales::dates;
use crate::sales::mail::escape;
use crate::sales::money;
use crate::state::AppState;

pub struct Line {
    pub title: String,
    pub amount: Decimal,
}

pub struct Purchase {
    pub order_id: String,
    pub lines: Vec<Line>,
    pub subtotal: Decimal,
    pub delivery_name: String,
    pub delivery_pricing: String,
    pub delivery_cost: Decimal,
    pub total: Decimal,
    pub payment_method: String,
    pub buyer_name: String,
    pub buyer_email: String,
}

fn or_na(text: &str) -> &str {
    if text.trim().is_empty() { "N/A" } else { text }
}

fn delivery_cost_label(purchase: &Purchase) -> String {
    match purchase.delivery_pricing.as_str() {
        "arrange" => "A coordinar".to_string(),
        _ if purchase.delivery_cost.is_zero() => "Gratis".to_string(),
        _ => money::ars(purchase.delivery_cost),
    }
}

fn build(state: &AppState, purchase: &Purchase) -> Email {
    let tz = state.config.app_tz.as_str();
    let rows: String = purchase
        .lines
        .iter()
        .map(|line| {
            format!(
                "\n      <tr style=\"border-top:1px solid {{{{color_text_muted}}}};\">\n        <td style=\"padding:10px 12px; font-size:14px; color:{{{{color_text_main}}}};\">{}</td>\n        <td style=\"padding:10px 12px; font-size:14px; color:{{{{color_text_main}}}}; text-align:right;\">{}</td>\n      </tr>\n    ",
                escape(&line.title),
                money::ars(line.amount)
            )
        })
        .collect();
    let rows = if rows.is_empty() {
        "<tr><td style=\"padding:10px 12px; color:{{color_text_muted}};\" colspan=\"2\">Sin productos</td></tr>".to_string()
    } else {
        rows
    };
    let html = PURCHASE_EMAIL
        .replace("{{sale_id}}", &escape(&purchase.order_id))
        .replace("{{sale_date}}", &dates::format_long(dates::now(), tz))
        .replace("{{buyer_name}}", &escape(or_na(&purchase.buyer_name)))
        .replace("{{buyer_email}}", &escape(or_na(&purchase.buyer_email)))
        .replace("{{payment_method}}", &escape(&purchase.payment_method))
        .replace("{{products_list}}", &rows)
        .replace("{{subtotal}}", &money::ars(purchase.subtotal))
        .replace("{{delivery_name}}", &escape(&purchase.delivery_name))
        .replace("{{delivery_cost}}", &delivery_cost_label(purchase))
        .replace("{{final_total}}", &money::ars(purchase.total));
    let html = apply_theme(&html, current_year(tz));
    Email {
        to: vec![purchase.buyer_email.clone()],
        subject: format!("Confirmación de compra #{}", purchase.order_id),
        text: None,
        html: Some(html),
        from: None,
    }
}

pub async fn send(state: &AppState, purchase: Purchase) {
    if purchase.buyer_email.trim().is_empty() {
        return;
    }
    if let Err(error) = state.mailer.send(build(state, &purchase)).await {
        tracing::error!(orderId = %purchase.order_id, err = %error, "order_notify_failed");
    }
}
