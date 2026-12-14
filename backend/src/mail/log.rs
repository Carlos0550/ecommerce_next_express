use async_trait::async_trait;

use super::{Email, MailError, Mailer};

#[derive(Debug, Default, Clone, Copy)]
pub struct LogMailer;

#[async_trait]
impl Mailer for LogMailer {
    async fn send(&self, email: Email) -> Result<(), MailError> {
        tracing::info!(
            to = %email.to.join(", "),
            subject = %email.subject,
            "correo no enviado (modo desarrollo)"
        );
        Ok(())
    }
}
