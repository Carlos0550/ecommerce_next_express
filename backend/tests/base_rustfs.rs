mod common;

use cinnamon_api::{
    config::Config,
    storage::{RustfsStorage, Storage, StorageError},
};
use common::*;
use rstest::rstest;

fn rustfs_config(port: u16) -> Config {
    let mut config = dev_config();
    config.rustfs_endpoint = "127.0.0.1".to_string();
    config.rustfs_port = port;
    config.rustfs_use_ssl = false;
    config.rustfs_bucket = "images".to_string();
    config.rustfs_access_key = "ak-test".to_string();
    config.rustfs_secret_key = "sk-test".to_string();
    config
}

fn public_config(endpoint: &str, port: u16, ssl: bool, bucket: &str) -> Config {
    let mut config = dev_config();
    config.rustfs_endpoint = endpoint.to_string();
    config.rustfs_port = port;
    config.rustfs_use_ssl = ssl;
    config.rustfs_bucket = bucket.to_string();
    config
}

#[rstest]
#[case("files.test", 9000, false, "http://files.test:9000/images/a/b.png")]
#[case("files.test", 80, false, "http://files.test/images/a/b.png")]
#[case("files.test", 443, false, "http://files.test:443/images/a/b.png")]
#[case("files.test", 443, true, "https://files.test/images/a/b.png")]
#[case("files.test", 80, true, "https://files.test:80/images/a/b.png")]
#[case("files.test", 9443, true, "https://files.test:9443/images/a/b.png")]
fn public_url_follows_protocol_and_port_rules(
    #[case] endpoint: &str,
    #[case] port: u16,
    #[case] ssl: bool,
    #[case] expected: &str,
) {
    let storage = RustfsStorage::new(&public_config(endpoint, port, ssl, "images")).unwrap();
    assert_eq!(storage.public_url("a/b.png"), expected);
}

#[test]
fn public_url_uses_the_configured_bucket() {
    let storage =
        RustfsStorage::new(&public_config("files.test", 9000, false, "archivos")).unwrap();
    assert_eq!(
        storage.public_url("avatars/u1.png"),
        "http://files.test:9000/archivos/avatars/u1.png"
    );
}

#[rstest]
#[case("http://files.test:9000/images/avatars/u1.png", Some("avatars/u1.png"))]
#[case("http://files.test:9000/images/u1.png?v=2#frag", Some("u1.png"))]
#[case("http://files.test:9000/images/", None)]
#[case("http://files.test:9000/otro/u1.png", None)]
#[case("http://otro.test:9000/images/u1.png", None)]
#[case("avatars/u1.png", None)]
fn key_from_url_inverts_public_url(#[case] url: &str, #[case] expected: Option<&str>) {
    let storage = RustfsStorage::new(&public_config("files.test", 9000, false, "images")).unwrap();
    assert_eq!(storage.key_from_url(url).as_deref(), expected);
}

#[test]
fn key_from_url_roundtrips_with_public_url() {
    let storage = RustfsStorage::new(&public_config("files.test", 443, true, "images")).unwrap();
    let url = storage.public_url("products/9/foto.webp");
    assert_eq!(
        storage.key_from_url(&url).as_deref(),
        Some("products/9/foto.webp")
    );
}

#[test]
fn invalid_endpoint_is_a_config_error() {
    let result = RustfsStorage::new(&public_config("host con espacios", 9000, false, "images"));
    assert!(matches!(result, Err(StorageError::Config(_))));
}

#[tokio::test]
async fn first_put_creates_bucket_with_public_read_policy_then_uploads() {
    let server = fake_http(&[(404, ""), (200, ""), (200, ""), (200, "")]).await;
    let storage = RustfsStorage::new(&rustfs_config(server.port)).unwrap();
    let url = storage
        .put("avatars/u1.png", b"png-bytes".to_vec(), "image/png")
        .await
        .unwrap();
    assert_eq!(
        url,
        format!("http://127.0.0.1:{}/images/avatars/u1.png", server.port)
    );

    let seen = server.seen();
    assert_eq!(seen.len(), 4);
    assert_eq!(
        (
            seen[0].method.as_str(),
            seen[0].path().trim_end_matches('/')
        ),
        ("HEAD", "/images")
    );
    assert_eq!(
        (
            seen[1].method.as_str(),
            seen[1].path().trim_end_matches('/')
        ),
        ("PUT", "/images")
    );
    assert!(!seen[1].target.contains("policy"));
    assert_eq!(
        (
            seen[2].method.as_str(),
            seen[2].path().trim_end_matches('/')
        ),
        ("PUT", "/images")
    );
    assert!(seen[2].target.contains("policy"));
    let policy: serde_json::Value = serde_json::from_slice(&seen[2].body).unwrap();
    assert_eq!(policy["Statement"][0]["Effect"], "Allow");
    assert_eq!(policy["Statement"][0]["Principal"], "*");
    assert_eq!(policy["Statement"][0]["Action"][0], "s3:GetObject");
    assert_eq!(
        policy["Statement"][0]["Resource"][0],
        "arn:aws:s3:::images/*"
    );
    assert_eq!(
        (seen[3].method.as_str(), seen[3].path()),
        ("PUT", "/images/avatars/u1.png")
    );
    assert_eq!(seen[3].body, b"png-bytes");
    assert_eq!(
        seen[3].headers.get("content-type").map(String::as_str),
        Some("image/png")
    );
    assert!(seen[3].target.contains("X-Amz-Signature="));
    assert!(seen[3].target.contains("ak-test"));
    assert!(!seen[3].target.contains("sk-test"));
}

#[tokio::test]
async fn existing_bucket_is_only_checked_once() {
    let server = fake_http(&[(200, "")]).await;
    let storage = RustfsStorage::new(&rustfs_config(server.port)).unwrap();
    storage
        .put("a.png", b"1".to_vec(), "image/png")
        .await
        .unwrap();
    storage
        .put("b.png", b"2".to_vec(), "image/png")
        .await
        .unwrap();
    let methods: Vec<String> = server.seen().iter().map(|s| s.method.clone()).collect();
    assert_eq!(methods, vec!["HEAD", "PUT", "PUT"]);
}

#[tokio::test]
async fn empty_content_type_is_stored_as_octet_stream() {
    let server = fake_http(&[(200, "")]).await;
    let storage = RustfsStorage::new(&rustfs_config(server.port)).unwrap();
    storage.put("x.bin", b"1".to_vec(), "").await.unwrap();
    let upload = server.seen().pop().unwrap();
    assert_eq!(
        upload.headers.get("content-type").map(String::as_str),
        Some("application/octet-stream")
    );
}

#[rstest]
#[case(vec![(403, ""), (200, "")])]
#[case(vec![(404, ""), (500, "boom"), (200, "")])]
#[case(vec![(404, ""), (200, ""), (500, "boom"), (200, "")])]
#[tokio::test]
async fn bucket_setup_failure_does_not_stop_the_upload(#[case] script: Vec<(u16, &'static str)>) {
    let server = fake_http(&script).await;
    let storage = RustfsStorage::new(&rustfs_config(server.port)).unwrap();
    let url = storage
        .put("k.png", b"1".to_vec(), "image/png")
        .await
        .unwrap();
    assert!(url.ends_with("/images/k.png"));
    let last = server.seen().pop().unwrap();
    assert_eq!(last.path(), "/images/k.png");
}

#[tokio::test]
async fn upload_rejected_by_storage_is_a_status_error() {
    let server = fake_http(&[(200, ""), (403, "AccessDenied")]).await;
    let storage = RustfsStorage::new(&rustfs_config(server.port)).unwrap();
    let error = storage
        .put("k.png", b"1".to_vec(), "image/png")
        .await
        .unwrap_err();
    match error {
        StorageError::Status { status, body } => {
            assert_eq!(status, 403);
            assert_eq!(body, "AccessDenied");
        }
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn unreachable_storage_is_a_request_error() {
    let server = fake_http(&[(0, "")]).await;
    let storage = RustfsStorage::new(&rustfs_config(server.port)).unwrap();
    let error = storage
        .put("k.png", b"1".to_vec(), "image/png")
        .await
        .unwrap_err();
    assert!(matches!(error, StorageError::Request(_)), "{error:?}");
    let error = storage.delete("k.png").await.unwrap_err();
    assert!(matches!(error, StorageError::Request(_)), "{error:?}");
}

#[rstest]
#[case(204)]
#[case(200)]
#[case(404)]
#[tokio::test]
async fn delete_succeeds_for_ok_and_missing_objects(#[case] status: u16) {
    let server = fake_http(&[(status, "")]).await;
    let storage = RustfsStorage::new(&rustfs_config(server.port)).unwrap();
    storage.delete("avatars/u1.png").await.unwrap();
    let seen = server.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(
        (seen[0].method.as_str(), seen[0].path()),
        ("DELETE", "/images/avatars/u1.png")
    );
    assert!(seen[0].target.contains("X-Amz-Signature="));
}

#[tokio::test]
async fn delete_failure_is_a_status_error() {
    let server = fake_http(&[(500, "fallo")]).await;
    let storage = RustfsStorage::new(&rustfs_config(server.port)).unwrap();
    let error = storage.delete("k.png").await.unwrap_err();
    assert!(
        matches!(error, StorageError::Status { status: 500, .. }),
        "{error:?}"
    );
}

#[tokio::test]
async fn first_receipt_creates_a_private_receipts_bucket_then_uploads() {
    let server = fake_http(&[(404, ""), (200, ""), (200, "")]).await;
    let storage = RustfsStorage::new(&rustfs_config(server.port)).unwrap();
    storage
        .put_receipt("receipt-o1-1700000000000", b"img".to_vec(), "image/png")
        .await
        .unwrap();
    let seen = server.seen();
    let calls: Vec<(String, String)> = seen
        .iter()
        .map(|s| (s.method.clone(), s.path().trim_end_matches('/').to_string()))
        .collect();
    assert_eq!(
        calls,
        vec![
            ("HEAD".to_string(), "/comprobantes".to_string()),
            ("PUT".to_string(), "/comprobantes".to_string()),
            (
                "PUT".to_string(),
                "/comprobantes/receipt-o1-1700000000000".to_string()
            ),
        ]
    );
    assert!(seen.iter().all(|s| !s.target.contains("policy")));
    assert_eq!(seen[2].body, b"img");
    assert_eq!(
        seen[2].headers.get("content-type").map(String::as_str),
        Some("image/png")
    );
    assert!(seen[2].target.contains("X-Amz-Signature="));
}

#[tokio::test]
async fn receipts_bucket_is_checked_once_and_apart_from_images() {
    let server = fake_http(&[(200, "")]).await;
    let storage = RustfsStorage::new(&rustfs_config(server.port)).unwrap();
    storage
        .put_receipt("r1", b"1".to_vec(), "image/jpeg")
        .await
        .unwrap();
    storage.put_receipt("r2", b"2".to_vec(), "").await.unwrap();
    storage
        .put("a.png", b"3".to_vec(), "image/png")
        .await
        .unwrap();
    let seen = server.seen();
    let calls: Vec<(String, String)> = seen
        .iter()
        .map(|s| (s.method.clone(), s.path().trim_end_matches('/').to_string()))
        .collect();
    assert_eq!(
        calls,
        vec![
            ("HEAD".to_string(), "/comprobantes".to_string()),
            ("PUT".to_string(), "/comprobantes/r1".to_string()),
            ("PUT".to_string(), "/comprobantes/r2".to_string()),
            ("HEAD".to_string(), "/images".to_string()),
            ("PUT".to_string(), "/images/a.png".to_string()),
        ]
    );
    assert_eq!(
        seen[2].headers.get("content-type").map(String::as_str),
        Some("application/octet-stream")
    );
}

#[tokio::test]
async fn a_rejected_receipt_is_a_status_error() {
    let server = fake_http(&[(200, ""), (403, "denegado")]).await;
    let storage = RustfsStorage::new(&rustfs_config(server.port)).unwrap();
    let error = storage
        .put_receipt("r1", b"1".to_vec(), "image/png")
        .await
        .unwrap_err();
    assert!(
        matches!(error, StorageError::Status { status: 403, ref body } if body == "denegado"),
        "{error:?}"
    );
}

#[tokio::test]
async fn an_unreachable_storage_fails_the_receipt_upload() {
    let server = fake_http(&[(0, "")]).await;
    let storage = RustfsStorage::new(&rustfs_config(server.port)).unwrap();
    let error = storage
        .put_receipt("r1", b"1".to_vec(), "image/png")
        .await
        .unwrap_err();
    assert!(matches!(error, StorageError::Request(_)), "{error:?}");
}

#[rstest]
#[case(3600)]
#[case(60)]
#[tokio::test]
async fn signed_receipt_urls_point_to_the_receipts_bucket(#[case] seconds: u64) {
    let storage = RustfsStorage::new(&public_config("files.test", 9000, false, "images")).unwrap();
    let url = storage
        .signed_url("receipt-o1-17", std::time::Duration::from_secs(seconds))
        .await
        .unwrap();
    assert!(
        url.starts_with("http://files.test:9000/comprobantes/receipt-o1-17?"),
        "{url}"
    );
    assert!(url.contains(&format!("X-Amz-Expires={seconds}")), "{url}");
    assert!(url.contains("X-Amz-Signature="), "{url}");
}

#[test]
fn public_url_prefers_the_public_override_over_the_endpoint() {
    let mut config = public_config("rustfs", 9000, false, "images");
    config.rustfs_public_url = Some("http://localhost:9000".to_string());
    let storage = RustfsStorage::new(&config).unwrap();
    assert_eq!(storage.public_base(), "http://localhost:9000");
    let url = storage.public_url("a/b.png");
    assert_eq!(url, "http://localhost:9000/images/a/b.png");
    assert_eq!(storage.key_from_url(&url).as_deref(), Some("a/b.png"));
}
