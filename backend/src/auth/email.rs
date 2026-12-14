use crate::mail::Email;
use crate::mail::templates::{new_user_html, welcome_kuromi_html};
use crate::mail::theme::{BusinessTheme, current_year, load_theme};
use crate::state::AppState;

struct Message {
    subject: String,
    text: String,
    html: String,
}

async fn deliver(
    state: &AppState,
    event: &'static str,
    user_id: i32,
    to: &str,
    build: impl FnOnce(&BusinessTheme, i16) -> Message,
) {
    let theme = match load_theme(&state.db).await {
        Ok(theme) => theme,
        Err(error) => {
            tracing::warn!(userId = user_id, error = %error, "{event}");
            return;
        }
    };
    let message = build(&theme, current_year(&state.config.app_tz));
    let email = Email {
        to: vec![to.to_string()],
        subject: message.subject,
        text: Some(message.text),
        html: Some(message.html),
        from: None,
    };
    if let Err(error) = state.mailer.send(email).await {
        tracing::warn!(userId = user_id, error = %error, "{event}");
    }
}

pub async fn send_welcome(
    state: &AppState,
    event: &'static str,
    user_id: i32,
    to: &str,
    display_name: &str,
    password: &str,
) {
    deliver(state, event, user_id, to, |theme, year| {
        let message = format!(
            "\n        <p style=\"margin:0 0 18px; font-size:15px; line-height:1.6; color:{{{{color_text_muted}}}};\">\n        Tu contraseña de acceso es: <strong>{password}</strong>\n        </p>"
        );
        Message {
            subject: format!("Bienvenido/a a {}", theme.business_name()),
            text: format!("Hola {display_name}, tu contraseña es: {password}"),
            html: welcome_kuromi_html(display_name, &message, theme, year),
        }
    })
    .await;
}

pub async fn send_new_user(
    state: &AppState,
    user_id: i32,
    to: &str,
    display_name: &str,
    is_admin: bool,
    password: &str,
) {
    deliver(state, "new_user_email_failed", user_id, to, |theme, year| {
        let message = if is_admin {
            format!(
                "<p style=\"margin:0 0 18px; font-size:15px; line-height:1.6; color:{{{{color_text_main}}}};\">\n            Fuiste invitado para administrar y gestionar todo nuestro catálogo.\n            Tu contraseña temporal es: {password}\n           </p>"
            )
        } else {
            "<p style=\"margin:0 0 18px; font-size:15px; line-height:1.6; color:{{color_text_main}};\">\n            Desde hoy, estás listo/a para explorar todo nuestro catálogo de productos.\n           </p>".to_string()
        };
        let business_name = theme.business_name();
        Message {
            subject: format!("Bienvenido/a a {business_name}"),
            text: format!("Hola {display_name}, bienvenido/a a {business_name}"),
            html: new_user_html(display_name, &message, theme, year),
        }
    })
    .await;
}
