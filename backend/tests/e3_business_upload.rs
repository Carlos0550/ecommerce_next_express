mod common;

use common::e1::*;
use common::e3::*;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;

const IMAGE: &str = "/api/business/upload-image";
const BANNER: &str = "/api/business/upload-banner-image";
const LIMIT: usize = 30 * 1024 * 1024;
const NOT_ALLOWED: &str = "Formato de imagen no permitido. Use: .jpg, .jpeg, .png, .gif, .webp";
const ONLY_IMAGES: &str = "Solo se permiten archivos de imagen";

const ROUTES: [(&str, &str); 2] = [
    (IMAGE, "business/images/business-"),
    (BANNER, "business/banner/banner-"),
];

async fn seeded(pool: PgPool) -> World {
    let w = world(pool).await;
    insert_business(&w.h.pool, "b1").await;
    set_text(&w.h.pool, "b1", "business_image", Some("orig-image")).await;
    set_text(&w.h.pool, "b1", "favicon", Some("orig-favicon")).await;
    set_text(&w.h.pool, "b1", "hero_image", Some("orig-hero")).await;
    w
}

impl World {
    async fn upload(&self, uri: &str, filename: &str, content_type: &str, data: Vec<u8>) -> Reply {
        self.h
            .send(image_rq(
                &self.admin.token,
                uri,
                filename,
                content_type,
                data,
            ))
            .await
    }

    async fn upload_parts(&self, uri: &str, parts: &[Part<'_>]) -> Reply {
        self.h.send(upload_rq(&self.admin.token, uri, parts)).await
    }

    async fn nothing_was_saved(&self, before: &[Value]) {
        assert!(
            self.h.storage.keys().is_empty(),
            "storage: {:?}",
            self.h.storage.keys()
        );
        assert_eq!(&all_businesses(&self.h.pool).await, before);
    }
}

fn url_of(key: &str) -> String {
    format!("http://storage.test/images/{key}")
}

fn count_files(path: &std::path::Path) -> usize {
    std::fs::read_dir(path)
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            if path.is_dir() { count_files(&path) } else { 1 }
        })
        .sum()
}

#[sqlx::test(migrations = "./migrations")]
async fn valid_images_are_stored_under_the_route_prefix_with_a_sanitized_name(pool: PgPool) {
    let w = seeded(pool).await;
    let cases: Vec<(Vec<u8>, &str, &str, &str)> = vec![
        (png(), "foto.png", "image/png", "foto.png"),
        (jpeg(), "FOTO.JPG", "image/jpeg", "FOTO.JPG"),
        (jpeg(), "foto.jpeg", "image/jpeg", "foto.jpeg"),
        (gif(), "foto.gif", "image/gif", "foto.gif"),
        (webp(), "foto.webp", "image/webp", "foto.webp"),
        (png(), "mi foto (1).png", "image/png", "mi_foto__1_.png"),
        (png(), "a+b&c#d.png", "image/png", "a_b_c_d.png"),
        (png(), "x-y.z.png", "image/png", "x-y.z.png"),
        (png(), "a_b.png", "image/png", "a_b.png"),
    ];
    for (uri, prefix) in ROUTES {
        for (bytes, filename, content_type, name) in &cases {
            let before = w.h.storage.keys();
            let reply = w.upload(uri, filename, content_type, bytes.clone()).await;
            assert_eq!(
                reply.status.as_u16(),
                200,
                "{uri} {filename}: {}",
                reply.text()
            );
            let keys: Vec<String> =
                w.h.storage
                    .keys()
                    .into_iter()
                    .filter(|k| !before.contains(k))
                    .collect();
            assert_eq!(keys.len(), 1, "{uri} {filename}: {keys:?}");
            assert_stored_name(&keys[0], prefix, name);
            let (stored, stored_type) = w.h.storage.get(&keys[0]).unwrap();
            assert_eq!(&stored, bytes, "{uri} {filename}");
            assert_eq!(&stored_type, content_type, "{uri} {filename}");
            assert_eq!(
                reply.json()["url"],
                json!(url_of(&keys[0])),
                "{uri} {filename}"
            );
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_stored_content_type_is_the_one_the_client_declared(pool: PgPool) {
    let w = seeded(pool).await;
    for (uri, _) in ROUTES {
        let reply = w.upload(uri, "foto.png", "image/jpeg", png()).await;
        assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
        let key =
            w.h.storage
                .keys()
                .into_iter()
                .find(|k| url_of(k) == reply.json()["url"].as_str().unwrap())
                .unwrap();
        assert_eq!(w.h.storage.get(&key).unwrap().1, "image/jpeg");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_sniffed_format_may_differ_from_the_extension_if_it_is_allowed(pool: PgPool) {
    let w = seeded(pool).await;
    for (uri, _) in ROUTES {
        let reply = w.upload(uri, "foto.png", "image/png", gif()).await;
        assert_eq!(reply.status.as_u16(), 200, "{uri}: {}", reply.text());
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn upload_image_updates_the_chosen_column_and_answers_field_and_id(pool: PgPool) {
    let w = seeded(pool).await;
    let cases: Vec<(String, Vec<Part<'static>>, &str)> = vec![
        (IMAGE.to_string(), vec![], "business_image"),
        (
            format!("{IMAGE}?field=business_image"),
            vec![],
            "business_image",
        ),
        (format!("{IMAGE}?field=favicon"), vec![], "favicon"),
        (format!("{IMAGE}?field=hero_image"), vec![], "hero_image"),
        (format!("{IMAGE}?field=otro"), vec![], "business_image"),
        (format!("{IMAGE}?field=Favicon"), vec![], "business_image"),
        (
            IMAGE.to_string(),
            vec![text_part("field", "favicon")],
            "favicon",
        ),
        (
            IMAGE.to_string(),
            vec![text_part("field", "hero_image")],
            "hero_image",
        ),
        (
            IMAGE.to_string(),
            vec![text_part("field", "logo")],
            "business_image",
        ),
        (
            format!("{IMAGE}?field=favicon"),
            vec![text_part("field", "hero_image")],
            "favicon",
        ),
    ];
    for (uri, mut parts, column) in cases {
        let before = snapshot(&w.h.pool, "b1").await.unwrap();
        parts.push(file_part("file", "foto.png", "image/png", png()));
        let reply = w.upload_parts(&uri, &parts).await;
        assert_eq!(reply.status.as_u16(), 200, "{uri}: {}", reply.text());
        let body = reply.json();
        let url = body["url"].as_str().unwrap().to_string();
        assert_eq!(
            body,
            json!({"success": true, "url": url, "field": column, "id": "b1"}),
            "{uri}"
        );
        assert!(w.h.storage.keys().iter().any(|k| url_of(k) == url));
        let mut expected = before.clone();
        expected[column] = json!(url);
        assert_eq!(snapshot(&w.h.pool, "b1").await.unwrap(), expected, "{uri}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn upload_image_targets_the_business_from_query_then_body_then_the_first_one(pool: PgPool) {
    let w = world(pool).await;
    insert_business(&w.h.pool, "b2").await;
    insert_business(&w.h.pool, "b1").await;
    insert_business(&w.h.pool, "b3").await;
    let file = || file_part("file", "foto.png", "image/png", png());
    let cases: Vec<(String, Vec<Part<'static>>, &str)> = vec![
        (IMAGE.to_string(), vec![], "b1"),
        (format!("{IMAGE}?id=b2"), vec![], "b2"),
        (IMAGE.to_string(), vec![text_part("id", "b3")], "b3"),
        (format!("{IMAGE}?id=b2"), vec![text_part("id", "b3")], "b2"),
    ];
    for (uri, mut parts, target) in cases {
        let before = all_businesses(&w.h.pool).await;
        parts.push(file());
        let reply = w.upload_parts(&uri, &parts).await;
        assert_eq!(reply.status.as_u16(), 200, "{uri}: {}", reply.text());
        assert_eq!(reply.json()["id"], json!(target), "{uri}");
        let url = reply.json()["url"].as_str().unwrap().to_string();
        let after = all_businesses(&w.h.pool).await;
        for (b, a) in before.iter().zip(after.iter()) {
            if a["id"] == json!(target) {
                assert_eq!(a["business_image"], json!(url), "{uri}");
                let mut restored = a.clone();
                restored["business_image"] = b["business_image"].clone();
                assert_eq!(&restored, b, "{uri}");
            } else {
                assert_eq!(a, b, "{uri}");
            }
        }
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn upload_image_without_any_business_still_stores_and_answers_without_id(pool: PgPool) {
    let w = world(pool).await;
    for (n, uri) in [IMAGE.to_string(), format!("{IMAGE}?field=favicon")]
        .into_iter()
        .enumerate()
    {
        let reply = w
            .upload(&uri, &format!("foto{n}.png"), "image/png", png())
            .await;
        assert_eq!(reply.status.as_u16(), 200, "{uri}: {}", reply.text());
        let body = reply.json();
        assert!(body.get("id").is_none(), "{body}");
        assert_eq!(body["success"], json!(true));
        assert_eq!(keys_of(&body), sorted(&["success", "url", "field"]));
    }
    assert_eq!(w.h.storage.keys().len(), 2);
    assert_eq!(business_count(&w.h.pool).await, 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn upload_image_for_an_unknown_id_is_a_404_and_touches_no_business(pool: PgPool) {
    let w = seeded(pool).await;
    let before = all_businesses(&w.h.pool).await;
    for uri in [
        format!("{IMAGE}?id=no-existe"),
        format!("{IMAGE}?id=no-existe&field=favicon"),
    ] {
        let reply = w.upload(&uri, "foto.png", "image/png", png()).await;
        assert_app_error(&reply, 404, "not_found", "Recurso no encontrado");
    }
    assert_eq!(all_businesses(&w.h.pool).await, before);
}

#[sqlx::test(migrations = "./migrations")]
async fn upload_banner_image_answers_only_success_and_url_and_leaves_the_database_alone(
    pool: PgPool,
) {
    let w = seeded(pool).await;
    insert_business(&w.h.pool, "b0").await;
    let before = all_businesses(&w.h.pool).await;
    for (n, uri) in [
        BANNER.to_string(),
        format!("{BANNER}?id=b1&field=favicon"),
        format!("{BANNER}?id=b0"),
    ]
    .into_iter()
    .enumerate()
    {
        let reply = w
            .upload(&uri, &format!("banner{n}.webp"), "image/webp", webp())
            .await;
        assert_eq!(reply.status.as_u16(), 200, "{uri}: {}", reply.text());
        let body = reply.json();
        let key =
            w.h.storage
                .keys()
                .into_iter()
                .find(|k| url_of(k) == body["url"].as_str().unwrap())
                .unwrap();
        assert!(key.starts_with("business/banner/banner-"), "{key}");
        assert_eq!(body, json!({"success": true, "url": url_of(&key)}), "{uri}");
    }
    assert_eq!(w.h.storage.keys().len(), 3);
    assert_eq!(all_businesses(&w.h.pool).await, before);
}

#[sqlx::test(migrations = "./migrations")]
async fn upload_banner_image_works_without_any_business(pool: PgPool) {
    let w = world(pool).await;
    let reply = w.upload(BANNER, "banner.png", "image/png", png()).await;
    assert_eq!(reply.status.as_u16(), 200, "{}", reply.text());
    assert_eq!(reply.json()["success"], json!(true));
    assert_eq!(w.h.storage.keys().len(), 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_request_without_a_file_is_missing_file(pool: PgPool) {
    let w = seeded(pool).await;
    let before = all_businesses(&w.h.pool).await;
    for (uri, _) in ROUTES {
        let text_only = w
            .upload_parts(uri, &[text_part("otro", "texto"), text_part("id", "b1")])
            .await;
        let json_body = w.send_json("POST", uri, &json!({})).await;
        let no_body = w.h.authed("POST", uri, &w.admin.token).await;
        let empty_multipart = w.upload_parts(uri, &[]).await;
        for reply in [text_only, json_body, no_body, empty_multipart] {
            assert_app_error(
                &reply,
                400,
                "missing_file",
                "No se proporcionó ningún archivo",
            );
        }
    }
    w.nothing_was_saved(&before).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn a_wrong_field_name_is_a_multer_style_error(pool: PgPool) {
    let w = seeded(pool).await;
    let before = all_businesses(&w.h.pool).await;
    for (uri, _) in ROUTES {
        for field in ["image", "files", "File", "archivo", "business_image"] {
            let reply = w
                .upload_parts(uri, &[file_part(field, "foto.png", "image/png", png())])
                .await;
            assert_plain_error(&reply, "Error al subir imagen", "Unexpected field");
            assert!(reply.json().get("ok").is_none());
            assert!(reply.json().get("requestId").is_none());
        }
    }
    w.nothing_was_saved(&before).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn two_files_are_an_unexpected_field(pool: PgPool) {
    let w = seeded(pool).await;
    let before = all_businesses(&w.h.pool).await;
    for (uri, _) in ROUTES {
        let reply = w
            .upload_parts(
                uri,
                &[
                    file_part("file", "a.png", "image/png", png()),
                    file_part("file", "b.png", "image/png", png()),
                ],
            )
            .await;
        assert_plain_error(&reply, "Error al subir imagen", "Unexpected field");
    }
    w.nothing_was_saved(&before).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn a_non_image_mimetype_or_extension_is_a_format_error(pool: PgPool) {
    let w = seeded(pool).await;
    let before = all_businesses(&w.h.pool).await;
    let cases: Vec<(&str, &str, &str)> = vec![
        ("foto.png", "text/plain", ONLY_IMAGES),
        ("foto.png", "application/octet-stream", ONLY_IMAGES),
        ("foto.png", "application/pdf", ONLY_IMAGES),
        ("foto.png", "video/mp4", ONLY_IMAGES),
        ("foto.bmp", "text/plain", ONLY_IMAGES),
        ("foto.bmp", "image/bmp", NOT_ALLOWED),
        ("foto.svg", "image/svg+xml", NOT_ALLOWED),
        ("foto.tiff", "image/tiff", NOT_ALLOWED),
        ("foto.png.exe", "image/png", NOT_ALLOWED),
        ("foto", "image/png", NOT_ALLOWED),
        ("foto.", "image/png", NOT_ALLOWED),
    ];
    for (uri, _) in ROUTES {
        for (filename, content_type, message) in &cases {
            let reply = w.upload(uri, filename, content_type, png()).await;
            assert_plain_error(&reply, "Formato inválido", message);
            assert!(reply.json().get("ok").is_none());
        }
    }
    w.nothing_was_saved(&before).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn content_that_is_not_an_allowed_image_is_rejected_by_its_magic_bytes(pool: PgPool) {
    let w = seeded(pool).await;
    let before = all_businesses(&w.h.pool).await;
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
        ("html", b"<html><script>alert(1)</script></html>".to_vec()),
        ("vacío", Vec::new()),
    ];
    for (uri, _) in ROUTES {
        for (label, bytes) in &samples {
            let reply = w.upload(uri, "foto.png", "image/png", bytes.clone()).await;
            assert_eq!(
                reply.status.as_u16(),
                400,
                "{uri} {label}: {}",
                reply.text()
            );
            assert_eq!(
                reply.json(),
                json!({
                    "ok": false,
                    "error": "invalid_file_type",
                    "message": "El contenido del archivo no coincide con un formato de imagen permitido"
                }),
                "{uri} {label}"
            );
        }
    }
    w.nothing_was_saved(&before).await;
}

#[sqlx::test(migrations = "./migrations")]
async fn more_than_30mb_is_too_large_and_exactly_30mb_is_accepted(pool: PgPool) {
    let w = seeded(pool).await;
    let before = all_businesses(&w.h.pool).await;
    for (uri, _) in ROUTES {
        let reply = w
            .upload(uri, "foto.png", "image/png", padded(png(), LIMIT + 1))
            .await;
        assert_plain_error(
            &reply,
            "Imagen demasiado grande",
            "El tamaño de la imagen excede el límite de 30MB",
        );
    }
    w.nothing_was_saved(&before).await;
    let reply = w
        .upload(BANNER, "foto.png", "image/png", padded(png(), LIMIT))
        .await;
    assert_eq!(
        reply.status.as_u16(),
        200,
        "{}",
        &reply.text()[..reply.text().len().min(300)]
    );
    let key = w.h.storage.keys().pop().unwrap();
    assert_eq!(w.h.storage.get(&key).unwrap().0.len(), LIMIT);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_failing_storage_is_a_500_image_upload_failed_and_changes_nothing(pool: PgPool) {
    let h = Harness::with_storage(dev_config(), pool, MemStorage::failing());
    let w = world_with(h).await;
    insert_business(&w.h.pool, "b1").await;
    let before = all_businesses(&w.h.pool).await;
    for (uri, _) in ROUTES {
        let reply = w.upload(uri, "foto.png", "image/png", png()).await;
        assert_app_error(
            &reply,
            500,
            "image_upload_failed",
            "Error al subir la imagen",
        );
    }
    assert_eq!(all_businesses(&w.h.pool).await, before);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_failing_storage_hides_its_message_in_production(pool: PgPool) {
    let h = Harness::with_storage(prod_config(), pool, MemStorage::failing());
    let w = world_with(h).await;
    for (uri, _) in ROUTES {
        let reply = w.upload(uri, "foto.png", "image/png", png()).await;
        assert_app_error(
            &reply,
            500,
            "image_upload_failed",
            "Error en el procesamiento",
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn uploads_never_write_to_the_local_disk(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let config = with_uploads_dir(dev_config(), dir.path());
    let w = world_with(Harness::with_config(config, pool)).await;
    insert_business(&w.h.pool, "b1").await;
    for (uri, _) in ROUTES {
        let ok = w.upload(uri, "foto.png", "image/png", png()).await;
        assert_eq!(ok.status.as_u16(), 200, "{}", ok.text());
        let rejected = w
            .upload(uri, "foto.png", "image/png", b"nada".to_vec())
            .await;
        assert_eq!(rejected.status.as_u16(), 400);
    }
    assert_eq!(count_files(dir.path()), 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn uploads_require_an_active_admin_before_reading_the_body(pool: PgPool) {
    let w = seeded(pool).await;
    let before = all_businesses(&w.h.pool).await;
    let big = padded(png(), LIMIT + 1);
    for (uri, _) in ROUTES {
        let no_token =
            w.h.send(
                Rq::post(uri)
                    .header("content-type", "multipart/form-data; boundary=x")
                    .body(big.clone()),
            )
            .await;
        assert_auth_error(&no_token, 401, "missing_bearer_token");
        let bad_token =
            w.h.send(image_rq("basura", uri, "foto.png", "image/png", png()))
                .await;
        assert_auth_error(&bad_token, 401, "invalid_token");
        let customer =
            w.h.send(image_rq(
                &w.customer.token,
                uri,
                "foto.png",
                "image/png",
                png(),
            ))
            .await;
        assert_auth_error(&customer, 403, "forbidden");
        let customer_big =
            w.h.send(image_rq(
                &w.customer.token,
                uri,
                "foto.png",
                "image/png",
                big.clone(),
            ))
            .await;
        assert_auth_error(&customer_big, 403, "forbidden");
    }
    set_active(&w.h.pool, w.admin.id, false).await;
    for (uri, _) in ROUTES {
        let inactive = w.upload(uri, "foto.png", "image/png", png()).await;
        assert_auth_error(&inactive, 403, "account_inactive");
    }
    w.nothing_was_saved(&before).await;
}
