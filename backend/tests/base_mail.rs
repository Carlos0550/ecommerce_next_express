mod common;

use cinnamon_api::mail::{Email, LogMailer, MailError, Mailer, ResendMailer};
use common::*;
use rstest::rstest;
use serde_json::json;

fn email() -> Email {
    Email {
        to: vec![
            "ana@example.com".to_string(),
            "luis@example.com".to_string(),
        ],
        subject: "Asunto de prueba".to_string(),
        text: Some("hola".to_string()),
        html: Some("<b>hola</b>".to_string()),
        from: None,
    }
}

fn mailer(port: u16, from: Option<&str>) -> ResendMailer {
    ResendMailer::new("re_key_123".to_string(), from.map(str::to_string))
        .unwrap()
        .with_base_url(format!("http://127.0.0.1:{port}"))
}

#[test]
fn empty_api_key_is_a_config_error() {
    let result = ResendMailer::new(String::new(), Some("a@b.c".to_string()));
    assert!(matches!(result, Err(MailError::Config(_))));
}

#[tokio::test]
async fn send_posts_the_email_to_resend_with_bearer_key() {
    let server = fake_http(&[(200, r#"{"id":"abc"}"#)]).await;
    mailer(server.port, Some("Tienda <no-reply@tienda.test>"))
        .send(email())
        .await
        .unwrap();
    let seen = server.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(
        (seen[0].method.as_str(), seen[0].path()),
        ("POST", "/emails")
    );
    assert_eq!(
        seen[0].headers.get("authorization").map(String::as_str),
        Some("Bearer re_key_123")
    );
    assert_eq!(
        seen[0].headers.get("content-type").map(String::as_str),
        Some("application/json")
    );
    let body: serde_json::Value = serde_json::from_slice(&seen[0].body).unwrap();
    assert_eq!(
        body,
        json!({
            "from": "Tienda <no-reply@tienda.test>",
            "to": ["ana@example.com", "luis@example.com"],
            "subject": "Asunto de prueba",
            "text": "hola",
            "html": "<b>hola</b>",
        })
    );
}

#[tokio::test]
async fn email_from_overrides_the_default_sender() {
    let server = fake_http(&[(200, "")]).await;
    let mut message = email();
    message.from = Some("Otra <otra@tienda.test>".to_string());
    mailer(server.port, Some("Tienda <no-reply@tienda.test>"))
        .send(message)
        .await
        .unwrap();
    let body: serde_json::Value = serde_json::from_slice(&server.seen()[0].body).unwrap();
    assert_eq!(body["from"], "Otra <otra@tienda.test>");
}

#[tokio::test]
async fn empty_email_from_falls_back_to_the_default_sender() {
    let server = fake_http(&[(200, "")]).await;
    let mut message = email();
    message.from = Some(String::new());
    mailer(server.port, Some("Tienda <no-reply@tienda.test>"))
        .send(message)
        .await
        .unwrap();
    let body: serde_json::Value = serde_json::from_slice(&server.seen()[0].body).unwrap();
    assert_eq!(body["from"], "Tienda <no-reply@tienda.test>");
}

#[tokio::test]
async fn text_only_and_html_only_omit_the_other_field() {
    let server = fake_http(&[(200, "")]).await;
    let sender = mailer(server.port, Some("a@b.c"));
    let mut only_text = email();
    only_text.html = None;
    sender.send(only_text).await.unwrap();
    let mut only_html = email();
    only_html.text = None;
    sender.send(only_html).await.unwrap();
    let seen = server.seen();
    let first: serde_json::Value = serde_json::from_slice(&seen[0].body).unwrap();
    let second: serde_json::Value = serde_json::from_slice(&seen[1].body).unwrap();
    assert!(first.get("html").is_none() && first["text"] == "hola");
    assert!(second.get("text").is_none() && second["html"] == "<b>hola</b>");
}

#[rstest]
#[case(None)]
#[case(Some(""))]
#[tokio::test]
async fn missing_sender_fails_without_calling_resend(#[case] default_from: Option<&str>) {
    let server = fake_http(&[(200, "")]).await;
    let error = mailer(server.port, default_from)
        .send(email())
        .await
        .unwrap_err();
    assert!(matches!(error, MailError::MissingFrom), "{error:?}");
    assert!(server.seen().is_empty());
}

#[tokio::test]
async fn provider_error_carries_status_and_body() {
    let server = fake_http(&[(422, r#"{"message":"invalid"}"#)]).await;
    let error = mailer(server.port, Some("a@b.c"))
        .send(email())
        .await
        .unwrap_err();
    match error {
        MailError::Provider { status, body } => {
            assert_eq!(status, 422);
            assert_eq!(body, r#"{"message":"invalid"}"#);
        }
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn unreachable_provider_is_a_request_error() {
    let server = fake_http(&[(0, "")]).await;
    let error = mailer(server.port, Some("a@b.c"))
        .send(email())
        .await
        .unwrap_err();
    assert!(matches!(error, MailError::Request(_)), "{error:?}");
}

#[tokio::test]
async fn trailing_slash_in_base_url_is_ignored() {
    let server = fake_http(&[(200, "")]).await;
    let sender = ResendMailer::new("k".to_string(), Some("a@b.c".to_string()))
        .unwrap()
        .with_base_url(format!("http://127.0.0.1:{}/", server.port));
    sender.send(email()).await.unwrap();
    assert_eq!(server.seen()[0].path(), "/emails");
}

#[tokio::test]
async fn log_mailer_logs_recipient_and_subject_without_sending() {
    let (log, _guard) = capture();
    LogMailer.send(email()).await.unwrap();
    let raw = log.raw();
    assert!(raw.contains("ana@example.com, luis@example.com"), "{raw}");
    assert!(raw.contains("Asunto de prueba"), "{raw}");
    assert!(!raw.contains("<b>hola</b>"));
}
