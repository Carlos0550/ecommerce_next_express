mod log;
pub mod palettes;
mod resend;
pub mod templates;
pub mod theme;

use async_trait::async_trait;

pub use log::LogMailer;
pub use resend::ResendMailer;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Email {
    pub to: Vec<String>,
    pub subject: String,
    pub text: Option<String>,
    pub html: Option<String>,
    pub from: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum MailError {
    #[error("configuración de correo inválida: {0}")]
    Config(String),
    #[error("falta el remitente del correo (RESEND_FROM)")]
    MissingFrom,
    #[error("error de red al enviar el correo: {0}")]
    Request(String),
    #[error("el proveedor de correo respondió {status}: {body}")]
    Provider { status: u16, body: String },
}

#[async_trait]
pub trait Mailer: Send + Sync {
    async fn send(&self, email: Email) -> Result<(), MailError>;
}
