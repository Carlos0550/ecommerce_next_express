use sqlx::PgPool;

use super::palettes::{DEFAULT_PALETTE, is_valid_palette_name, palette};

const DEFAULT_BUSINESS_NAME: &str = "Tienda online";

#[derive(Debug, Clone, Default, sqlx::FromRow)]
pub struct Business {
    pub name: String,
    pub address: String,
    pub city: String,
    pub state: String,
    pub email: String,
    pub phone: String,
}

#[derive(Debug, Clone, Default)]
pub struct BusinessTheme {
    pub business: Option<Business>,
    pub palette: String,
}

impl BusinessTheme {
    pub fn business_name(&self) -> String {
        business_name(self.business.as_ref())
    }
}

pub fn business_name(business: Option<&Business>) -> String {
    business
        .map(|b| b.name.as_str())
        .filter(|name| !name.is_empty())
        .unwrap_or(DEFAULT_BUSINESS_NAME)
        .to_string()
}

pub async fn load_theme(db: &PgPool) -> Result<BusinessTheme, sqlx::Error> {
    let row: Option<(String, String, String, String, String, String, String)> = sqlx::query_as(
        r#"SELECT name, address, city, state, email, phone, active_palette
           FROM "BusinessData" ORDER BY id ASC LIMIT 1"#,
    )
    .fetch_optional(db)
    .await?;
    Ok(match row {
        None => BusinessTheme {
            business: None,
            palette: DEFAULT_PALETTE.to_string(),
        },
        Some((name, address, city, state, email, phone, active_palette)) => BusinessTheme {
            business: Some(Business {
                name,
                address,
                city,
                state,
                email,
                phone,
            }),
            palette: if is_valid_palette_name(&active_palette) {
                active_palette
            } else {
                DEFAULT_PALETTE.to_string()
            },
        },
    })
}

pub fn current_year(tz: &str) -> i16 {
    let now = jiff::Timestamp::now();
    now.in_tz(tz)
        .or_else(|_| now.in_tz("UTC"))
        .map(|zoned| zoned.year())
        .unwrap_or(1970)
}

pub fn apply_theme(html: &str, theme: &BusinessTheme, year: i16) -> String {
    let tokens = palette(&theme.palette);
    let business = theme.business.as_ref();
    let pick = |value: Option<&str>| value.unwrap_or("").to_string();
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
        ("{{business_name}}", business_name(business)),
        (
            "{{business_address}}",
            pick(business.map(|b| b.address.as_str())),
        ),
        ("{{business_city}}", pick(business.map(|b| b.city.as_str()))),
        (
            "{{business_state}}",
            pick(business.map(|b| b.state.as_str())),
        ),
        (
            "{{business_email}}",
            pick(business.map(|b| b.email.as_str())),
        ),
        (
            "{{business_phone}}",
            pick(business.map(|b| b.phone.as_str())),
        ),
        ("{{year}}", year.to_string()),
    ];
    let mut output = html.to_string();
    for (key, value) in replacements {
        output = output.replace(key, &value);
    }
    output
}
