use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Map, Value};

use super::{Email, MailError, Mailer};

const DEFAULT_BASE_URL: &str = "https://api.resend.com";

pub struct ResendMailer {
    client: reqwest::Client,
    api_key: String,
    from: Option<String>,
    base_url: String,
}

impl ResendMailer {
    pub fn new(api_key: String, from: Option<String>) -> Result<ResendMailer, MailError> {
        crate::tls::install_crypto_provider();
        if api_key.is_empty() {
            return Err(MailError::Config("RESEND_API_KEY vacía".to_string()));
        }
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| MailError::Config(e.to_string()))?;
        Ok(ResendMailer {
            client,
            api_key,
            from,
            base_url: DEFAULT_BASE_URL.to_string(),
        })
    }

    pub fn with_base_url(mut self, base_url: impl Into<String>) -> ResendMailer {
        self.base_url = base_url.into().trim_end_matches('/').to_string();
        self
    }
}

#[async_trait]
impl Mailer for ResendMailer {
    async fn send(&self, email: Email) -> Result<(), MailError> {
        let from = email
            .from
            .clone()
            .filter(|f| !f.is_empty())
            .or_else(|| self.from.clone().filter(|f| !f.is_empty()))
            .ok_or(MailError::MissingFrom)?;

        let mut payload = Map::new();
        payload.insert("from".to_string(), Value::String(from));
        payload.insert(
            "to".to_string(),
            Value::Array(email.to.into_iter().map(Value::String).collect()),
        );
        payload.insert("subject".to_string(), Value::String(email.subject));
        if let Some(text) = email.text {
            payload.insert("text".to_string(), Value::String(text));
        }
        if let Some(html) = email.html {
            payload.insert("html".to_string(), Value::String(html));
        }

        let response = self
            .client
            .post(format!("{}/emails", self.base_url))
            .bearer_auth(&self.api_key)
            .json(&Value::Object(payload))
            .send()
            .await
            .map_err(|e| MailError::Request(e.to_string()))?;

        let status = response.status();
        if status.is_success() {
            return Ok(());
        }
        let body = response.text().await.unwrap_or_default();
        Err(MailError::Provider {
            status: status.as_u16(),
            body,
        })
    }
}
