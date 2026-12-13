mod common;

use common::e1::*;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;

const LIMIT: usize = 30 * 1024 * 1024;
const NOT_ALLOWED: &str = "Formato de imagen no permitido. Use: .jpg, .jpeg, .png, .gif, .webp";

fn assert_avatar_key(key: &str, id: i32, ext: &str) {
    let rest = key
        .strip_prefix(&format!("avatars/avatar-{id}-"))
        .unwrap_or_else(|| panic!("key inesperada: {key}"));
    let (ms, tail) = rest
        .split_once('-')
        .unwrap_or_else(|| panic!("key sin rand: {key}"));
    assert_eq!(ms.len(), 13, "{key}");
    assert!(ms.chars().all(|c| c.is_ascii_digit()), "{key}");
    let rand = tail
        .strip_suffix(ext)
        .unwrap_or_else(|| panic!("la key no termina en {ext}: {key}"));
    assert!(!rand.is_empty(), "{key}");
    assert!(
        rand.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'),
        "{key}"
    );
}

async fn world(pool: PgPool) -> (Harness, Seed) {
    let h = Harness::new(pool);
    let user = seed_customer(&h.pool, "cliente@tienda.com").await;
    (h, user)
}

async fn upload(
    h: &Harness,
    user: &Seed,
    filename: &str,
    content_type: &str,
    data: Vec<u8>,
) -> Reply {
    h.send(avatar_rq(
        &user.token,
        "image",
        filename,
        content_type,
        data,
    ))
    .await
}

fn assert_plain_error(reply: &Reply, error: &str, message: &str) {
    assert_eq!(reply.status.as_u16(), 400, "{}", reply.text());
    assert_eq!(reply.json(), json!({"error": error, "message": message}));
}

async fn nothing_was_saved(h: &Harness, user: &Seed) {
    assert!(
        h.storage.keys().is_empty(),
        "storage: {:?}",
        h.storage.keys()
    );
    assert_eq!(text_col(&h.pool, user.id, "profile_image").await, None);
}

#[sqlx::test(migrations = "./migrations")]
async fn valid_images_are_stored_and_linked(pool: PgPool) {
    let (h, user) = world(pool).await;
    let cases: Vec<(Vec<u8>, &str, &str, &str)> = vec![
        (png(), "foto.png", "image/png", ".png"),
        (jpeg(), "foto.jpg", "image/jpeg", ".jpg"),
        (jpeg(), "foto.jpeg", "image/jpeg", ".jpeg"),
        (gif(), "foto.gif", "image/gif", ".gif"),
        (webp(), "foto.webp", "image/webp", ".webp"),
        (png(), "FOTO.PNG", "image/png", ".PNG"),
        (jpeg(), "mi.foto.final.jpg", "image/jpeg", ".jpg"),
    ];
    for (bytes, filename, content_type, ext) in cases {
        let before = h.storage.keys();
        let reply = upload(&h, &user, filename, content_type, bytes.clone()).await;
        assert_eq!(reply.status.as_u16(), 200, "{filename}: {}", reply.text());
        let keys: Vec<String> = h
            .storage
            .keys()
            .into_iter()
            .filter(|k| !before.contains(k))
            .collect();
        assert_eq!(keys.len(), 1, "{filename}: {keys:?}");
        let key = &keys[0];
        assert_avatar_key(key, user.id, ext);
        assert!(!key.contains("mi.foto"), "{key}");
        let url = format!("http://storage.test/images/{key}");
        assert_eq!(
            reply.json(),
            json!({
                "ok": true,
                "user": {"id": user.id, "email": "cliente@tienda.com", "name": "cliente", "profile_image": url},
                "url": url
            }),
            "{filename}"
        );
        assert!(reply.json()["user"]["id"].is_number());
        let (stored, stored_type) = h.storage.get(key).unwrap();
        assert_eq!(stored, bytes, "{filename}");
        assert_eq!(stored_type, content_type, "{filename}");
        assert_eq!(text_col(&h.pool, user.id, "profile_image").await, Some(url));
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn stored_content_type_is_the_one_the_client_declared(pool: PgPool) {
    let (h, user) = world(pool).await;
    let reply = upload(&h, &user, "foto.png", "image/jpeg", png()).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let key = h.storage.keys().pop().unwrap();
    assert_eq!(h.storage.get(&key).unwrap().1, "image/jpeg");
}

#[sqlx::test(migrations = "./migrations")]
async fn sniffed_format_may_differ_from_the_extension_if_it_is_allowed(pool: PgPool) {
    let (h, user) = world(pool).await;
    let reply = upload(&h, &user, "foto.png", "image/png", gif()).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
}

#[sqlx::test(migrations = "./migrations")]
async fn avatar_only_touches_profile_image(pool: PgPool) {
    let (h, user) = world(pool).await;
    sqlx::query(r#"UPDATE "User" SET phone = '1155550000' WHERE id = $1"#)
        .bind(user.id)
        .execute(&h.pool)
        .await
        .unwrap();
    let hash = db_hash(&h.pool, user.id).await;
    upload(&h, &user, "foto.png", "image/png", png()).await;
    assert_eq!(
        text_col(&h.pool, user.id, "phone").await.as_deref(),
        Some("1155550000")
    );
    assert_eq!(
        text_col(&h.pool, user.id, "name").await.as_deref(),
        Some("cliente")
    );
    assert_eq!(db_hash(&h.pool, user.id).await, hash);
}

#[sqlx::test(migrations = "./migrations")]
async fn two_uploads_get_two_different_keys_and_the_last_wins(pool: PgPool) {
    let (h, user) = world(pool).await;
    let first = upload(&h, &user, "a.png", "image/png", png()).await;
    let second = upload(&h, &user, "b.png", "image/png", png()).await;
    let first_url = first.json()["url"].as_str().unwrap().to_string();
    let second_url = second.json()["url"].as_str().unwrap().to_string();
    assert_ne!(first_url, second_url);
    assert_eq!(h.storage.keys().len(), 2);
    assert_eq!(
        text_col(&h.pool, user.id, "profile_image").await,
        Some(second_url)
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn request_without_a_file_is_missing_fields(pool: PgPool) {
    let (h, user) = world(pool).await;
    let (header, body) = multipart_body(&[Part {
        name: "otro",
        filename: None,
        content_type: None,
        data: b"texto".to_vec(),
    }]);
    let text_only = h
        .send(
            authed("POST", "/api/profile/avatar", &user.token)
                .header("content-type", &header)
                .body(body),
        )
        .await;
    let json_body = h
        .authed_json("POST", "/api/profile/avatar", &user.token, &json!({}))
        .await;
    let no_body = h.authed("POST", "/api/profile/avatar", &user.token).await;
    for reply in [text_only, json_body, no_body] {
        assert_missing_fields(&reply, &["image"]);
    }
    nothing_was_saved(&h, &user).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn wrong_field_name_is_a_multer_style_error(pool: PgPool) {
    let (h, user) = world(pool).await;
    for field in ["photo", "file", "Image", "images"] {
        let reply = h
            .send(avatar_rq(
                &user.token,
                field,
                "foto.png",
                "image/png",
                png(),
            ))
            .await;
        assert_plain_error(&reply, "Error al subir imagen", "Unexpected field");
        assert!(reply.json().get("ok").is_none());
        assert!(reply.json().get("requestId").is_none());
    }
    nothing_was_saved(&h, &user).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn two_files_are_an_unexpected_field(pool: PgPool) {
    let (h, user) = world(pool).await;
    let part = || Part {
        name: "image",
        filename: Some("foto.png"),
        content_type: Some("image/png"),
        data: png(),
    };
    let (header, body) = multipart_body(&[part(), part()]);
    let reply = h
        .send(
            authed("POST", "/api/profile/avatar", &user.token)
                .header("content-type", &header)
                .body(body),
        )
        .await;
    assert_plain_error(&reply, "Error al subir imagen", "Unexpected field");
    nothing_was_saved(&h, &user).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn non_image_mimetype_is_rejected(pool: PgPool) {
    let (h, user) = world(pool).await;
    for content_type in [
        "text/plain",
        "application/octet-stream",
        "application/pdf",
        "video/mp4",
    ] {
        let reply = upload(&h, &user, "foto.png", content_type, png()).await;
        assert_plain_error(
            &reply,
            "Formato inválido",
            "Solo se permiten archivos de imagen",
        );
    }
    nothing_was_saved(&h, &user).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn disallowed_extension_is_rejected(pool: PgPool) {
    let (h, user) = world(pool).await;
    for (filename, content_type) in [
        ("foto.bmp", "image/bmp"),
        ("foto.svg", "image/svg+xml"),
        ("foto.tiff", "image/tiff"),
        ("foto.png.exe", "image/png"),
        ("foto", "image/png"),
        ("foto.", "image/png"),
    ] {
        let reply = upload(&h, &user, filename, content_type, png()).await;
        assert_plain_error(&reply, "Formato inválido", NOT_ALLOWED);
    }
    nothing_was_saved(&h, &user).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn content_that_is_not_an_allowed_image_is_rejected(pool: PgPool) {
    let (h, user) = world(pool).await;
    let mut bmp = b"BM".to_vec();
    bmp.extend_from_slice(&[
        0x3A, 0, 0, 0, 0, 0, 0, 0, 0x36, 0, 0, 0, 0x28, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0,
        0x18, 0,
    ]);
    let samples: Vec<(&str, Vec<u8>)> = vec![
        ("texto", b"esto no es una imagen".to_vec()),
        ("pdf", b"%PDF-1.4\n1 0 obj\n<<>>\nendobj\n".to_vec()),
        (
            "svg",
            br#"<svg xmlns="http://www.w3.org/2000/svg"></svg>"#.to_vec(),
        ),
        ("zip", vec![b'P', b'K', 3, 4, 20, 0, 0, 0, 8, 0]),
        ("bmp", bmp),
        ("tiff", vec![b'I', b'I', 42, 0, 8, 0, 0, 0, 0, 0]),
        ("ico", vec![0, 0, 1, 0, 1, 0, 16, 16, 0, 0, 1, 0, 32, 0]),
        ("html", b"<html><script>alert(1)</script></html>".to_vec()),
    ];
    for (label, bytes) in samples {
        let reply = upload(&h, &user, "foto.png", "image/png", bytes).await;
        assert_eq!(reply.status.as_u16(), 400, "{label}: {}", reply.text());
        assert_eq!(
            reply.json(),
            json!({
                "ok": false,
                "error": "invalid_file_type",
                "message": "El contenido del archivo no coincide con un formato de imagen permitido"
            }),
            "{label}"
        );
    }
    nothing_was_saved(&h, &user).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn more_than_30mb_is_too_large(pool: PgPool) {
    let (h, user) = world(pool).await;
    let reply = upload(&h, &user, "foto.png", "image/png", padded(png(), LIMIT + 1)).await;
    assert_plain_error(
        &reply,
        "Imagen demasiado grande",
        "El tamaño de la imagen excede el límite de 30MB",
    );
    nothing_was_saved(&h, &user).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn exactly_30mb_is_accepted(pool: PgPool) {
    let (h, user) = world(pool).await;
    let reply = upload(&h, &user, "foto.png", "image/png", padded(png(), LIMIT)).await;
    assert_eq!(
        reply.status.as_u16(),
        200,
        "{}",
        &reply.text()[..reply.text().len().min(300)]
    );
    let key = h.storage.keys().pop().unwrap();
    assert_eq!(h.storage.get(&key).unwrap().0.len(), LIMIT);
}

#[sqlx::test(migrations = "./migrations")]
async fn storage_failure_is_a_500_image_upload_failed(pool: PgPool) {
    let h = Harness::with_storage(dev_config(), pool, MemStorage::failing());
    let user = seed_customer(&h.pool, "cliente@tienda.com").await;
    let reply = upload(&h, &user, "foto.png", "image/png", png()).await;
    assert_app_error(
        &reply,
        500,
        "image_upload_failed",
        "Error al subir la imagen",
    );
    assert_eq!(text_col(&h.pool, user.id, "profile_image").await, None);
}

#[sqlx::test(migrations = "./migrations")]
async fn storage_failure_message_is_generic_in_production(pool: PgPool) {
    let h = Harness::with_storage(prod_config(), pool, MemStorage::failing());
    let user = seed_customer(&h.pool, "cliente@tienda.com").await;
    let reply = upload(&h, &user, "foto.png", "image/png", png()).await;
    assert_app_error(
        &reply,
        500,
        "image_upload_failed",
        "Error en el procesamiento",
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn avatar_requires_a_valid_active_user_before_reading_the_body(pool: PgPool) {
    let (h, user) = world(pool).await;
    let big = padded(png(), LIMIT + 1);
    let no_token = h
        .send(
            Rq::post("/api/profile/avatar")
                .header("content-type", "multipart/form-data; boundary=x")
                .body(big.clone()),
        )
        .await;
    assert_auth_error(&no_token, 401, "missing_bearer_token");
    let bad_token = h
        .send(avatar_rq("basura", "image", "foto.png", "image/png", png()))
        .await;
    assert_auth_error(&bad_token, 401, "invalid_token");
    set_active(&h.pool, user.id, false).await;
    let inactive = upload(&h, &user, "foto.png", "image/png", png()).await;
    assert_auth_error(&inactive, 403, "account_inactive");
    nothing_was_saved(&h, &user).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn admins_can_upload_too(pool: PgPool) {
    let h = Harness::new(pool);
    let admin = seed_admin(&h.pool, "jefe@tienda.com").await;
    let reply = upload(&h, &admin, "foto.webp", "image/webp", webp()).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    let body: Value = reply.json();
    assert_eq!(body["user"]["id"], json!(admin.id));
    assert_avatar_key(&h.storage.keys()[0], admin.id, ".webp");
}
