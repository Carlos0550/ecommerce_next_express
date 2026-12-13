mod common;

use std::fs;

use axum::Router;
use common::*;
use rstest::rstest;
use tempfile::TempDir;

fn uploads_with(files: &[(&str, &[u8])]) -> (TempDir, Router) {
    let dir = tempfile::tempdir().unwrap();
    for (rel, bytes) in files {
        let path = dir.path().join("storage").join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    let app = app(with_uploads_dir(dev_config(), dir.path()));
    (dir, app)
}

#[rstest]
#[case("foto.jpg", "image/jpeg")]
#[case("foto.jpeg", "image/jpeg")]
#[case("logo.png", "image/png")]
#[case("anim.gif", "image/gif")]
#[case("moderna.webp", "image/webp")]
#[case("manual.pdf", "application/pdf")]
#[case("notas.txt", "text/plain")]
#[case("datos.bin", "application/octet-stream")]
#[case("sinextension", "application/octet-stream")]
#[tokio::test]
async fn serves_file_with_content_type_by_extension(
    #[case] name: &str,
    #[case] content_type: &str,
) {
    let (_dir, app) = uploads_with(&[(&format!("images/{name}"), b"contenido-123")]);
    let reply = get(&app, &format!("/api/storage/images/{name}")).await;
    assert_eq!(reply.status.as_u16(), 200);
    assert_eq!(reply.header("content-type"), Some(content_type));
    assert_eq!(
        reply.header("cache-control"),
        Some("public, max-age=31536000")
    );
    assert_eq!(reply.body.as_ref(), b"contenido-123");
}

#[tokio::test]
async fn serves_nested_paths() {
    let (_dir, app) = uploads_with(&[("images/avatars/u1/a.png", b"png-bytes")]);
    let reply = get(&app, "/api/storage/images/avatars/u1/a.png").await;
    assert_eq!(reply.status.as_u16(), 200);
    assert_eq!(reply.header("content-type"), Some("image/png"));
    assert_eq!(reply.body.as_ref(), b"png-bytes");
}

#[tokio::test]
async fn serves_files_in_production_too() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("storage/images")).unwrap();
    fs::write(dir.path().join("storage/images/a.txt"), b"hola").unwrap();
    let app = app(with_uploads_dir(prod_config(), dir.path()));
    let reply = get(&app, "/api/storage/images/a.txt").await;
    assert_eq!(reply.status.as_u16(), 200);
    assert_eq!(reply.body.as_ref(), b"hola");
}

#[tokio::test]
async fn missing_file_is_404_file_not_found() {
    let (_dir, app) = uploads_with(&[("images/existe.png", b"x")]);
    let reply = get(&app, "/api/storage/images/no-existe.png").await;
    assert_error(&reply, 404, "file_not_found", "Archivo no encontrado");
    assert_request_id_matches(&reply);
}

#[tokio::test]
async fn missing_bucket_is_404_file_not_found() {
    let (_dir, app) = uploads_with(&[("images/existe.png", b"x")]);
    let reply = get(&app, "/api/storage/otro-bucket/existe.png").await;
    assert_error(&reply, 404, "file_not_found", "Archivo no encontrado");
}

#[rstest]
#[case("/api/storage/images/../secreto.txt")]
#[case("/api/storage/images/a/../../secreto.txt")]
#[case("/api/storage/../images/a.png")]
#[case("/api/storage/images/..")]
#[tokio::test]
async fn dot_dot_in_bucket_or_path_is_403(#[case] uri: &str) {
    let (dir, app) = uploads_with(&[("images/a.png", b"x")]);
    fs::write(dir.path().join("secreto.txt"), b"TOP-SECRET").unwrap();
    let reply = get(&app, uri).await;
    assert_error(&reply, 403, "forbidden", "Ruta no permitida");
    assert_request_id_matches(&reply);
    assert!(!reply.text().contains("TOP-SECRET"));
}

#[rstest]
#[case("/api/storage/images/%2e%2e/%2e%2e/secreto.txt")]
#[case("/api/storage/images/%2E%2E%2F%2E%2E%2Fsecreto.txt")]
#[case("/api/storage/%2e%2e/secreto.txt")]
#[tokio::test]
async fn encoded_traversal_never_leaks_files_outside_storage(#[case] uri: &str) {
    let (dir, app) = uploads_with(&[("images/a.png", b"x")]);
    fs::write(dir.path().join("secreto.txt"), b"TOP-SECRET").unwrap();
    let reply = get(&app, uri).await;
    assert!(
        matches!(reply.status.as_u16(), 400 | 403 | 404),
        "status {}",
        reply.status
    );
    assert!(!reply.text().contains("TOP-SECRET"));
}

#[tokio::test]
async fn each_app_reads_from_its_own_uploads_dir() {
    let (_first_dir, first_app) = uploads_with(&[("images/a.txt", b"primero")]);
    let (_second_dir, second_app) = uploads_with(&[("images/a.txt", b"segundo")]);
    assert_eq!(
        get(&first_app, "/api/storage/images/a.txt")
            .await
            .body
            .as_ref(),
        b"primero"
    );
    assert_eq!(
        get(&second_app, "/api/storage/images/a.txt")
            .await
            .body
            .as_ref(),
        b"segundo"
    );
}
