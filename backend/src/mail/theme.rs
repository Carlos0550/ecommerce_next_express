use super::palettes::KUROMI;
use crate::store;

pub fn current_year(tz: &str) -> i16 {
    let now = jiff::Timestamp::now();
    now.in_tz(tz)
        .or_else(|_| now.in_tz("UTC"))
        .map(|zoned| zoned.year())
        .unwrap_or(1970)
}

pub fn apply_theme(html: &str, year: i16) -> String {
    let tokens = &KUROMI;
    let replacements: Vec<(&str, String)> = vec![
        ("{{color_bg}}", tokens.bg.to_string()),
        ("{{color_bg_elev}}", tokens.bg_elev.to_string()),
        ("{{color_bg_card}}", tokens.bg_card.to_string()),
        ("{{color_bg_input}}", tokens.bg_input.to_string()),
        ("{{color_border}}", tokens.border.to_string()),
        ("{{color_border_strong}}", tokens.border_strong.to_string()),
        ("{{color_text}}", tokens.text.to_string()),
        ("{{color_text_dim}}", tokens.text_dim.to_string()),
        ("{{color_text_muted}}", tokens.text_muted.to_string()),
        ("{{color_accent}}", tokens.accent.to_string()),
        ("{{color_accent_strong}}", tokens.accent_strong.to_string()),
        ("{{color_pink}}", tokens.pink.to_string()),
        ("{{color_success}}", tokens.success.to_string()),
        ("{{color_warn}}", tokens.warn.to_string()),
        ("{{color_danger}}", tokens.danger.to_string()),
        ("{{color_button_bg}}", tokens.accent.to_string()),
        ("{{color_button_text}}", tokens.button_text.to_string()),
        ("{{color_header_bg}}", tokens.bg_elev.to_string()),
        ("{{color_header_text}}", tokens.text.to_string()),
        ("{{color_card_bg}}", tokens.bg_card.to_string()),
        ("{{color_inner_card_bg}}", tokens.bg_elev.to_string()),
        ("{{color_primary}}", tokens.accent.to_string()),
        ("{{color_text_main}}", tokens.text.to_string()),
        ("{{color_footer_bg}}", tokens.bg_elev.to_string()),
        ("{{color_footer_text}}", tokens.text_dim.to_string()),
        ("{{color_table_header_bg}}", tokens.bg_input.to_string()),
        ("{{business_name}}", store::NAME.to_string()),
        ("{{business_address}}", store::ADDRESS.to_string()),
        ("{{business_city}}", store::CITY.to_string()),
        ("{{business_state}}", store::STATE.to_string()),
        ("{{year}}", year.to_string()),
    ];
    let mut output = html.to_string();
    for (key, value) in replacements {
        output = output.replace(key, &value);
    }
    output
}
