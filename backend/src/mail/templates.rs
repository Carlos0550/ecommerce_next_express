use super::theme::apply_theme;

const WELCOME_KUROMI: &str = include_str!("../../templates/welcome_kuromi.hbs");
const NEW_USER: &str = include_str!("../../templates/new_user.hbs");
pub const PURCHASE_EMAIL: &str = include_str!("../../templates/purchase_email.hbs");
pub const SALE_EMAIL: &str = include_str!("../../templates/sale_email.hbs");

fn render(template: &str, name: &str, text: &str, year: i16) -> String {
    let safe_name = if name.trim().is_empty() {
        "Usuario"
    } else {
        name
    };
    let html = template
        .replace("{{name}}", safe_name)
        .replace("{{text_message}}", text);
    apply_theme(&html, year)
}

pub fn welcome_kuromi_html(name: &str, text: &str, year: i16) -> String {
    render(WELCOME_KUROMI, name, text, year)
}

pub fn new_user_html(name: &str, text: &str, year: i16) -> String {
    render(NEW_USER, name, text, year)
}
