mod common;

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use cinnamon_api::products::drafts::{Draft, DraftStore};
use cinnamon_api::products::jobs::{
    PurgeReport, cleanup_temp_uploads, purge_deleted_products, purge_if_due, spawn, until_next,
};
use cinnamon_api::state::AppState;
use cinnamon_api::storage::Storage;
use common::e1::*;
use common::e3::World;
use common::e7::*;
use common::*;
use serde_json::{Map, Value, json};
use sqlx::PgPool;

fn draft_keys(value: &Value) -> Vec<&str> {
    let mut keys: Vec<&str> = value
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort();
    keys
}

async fn failed_save(w: &World) {
    let parts = vec![
        text("title", "Remera"),
        text("price", ""),
        text("stock", "3"),
        text("category_id", "cat9"),
        text("sku", "SKU-1"),
        text("description", "no se guarda"),
        image("productImages"),
    ];
    let reply = form(w, "POST", &url("/save-product"), &parts).await;
    assert_missing(&reply, &["price"]);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_failed_save_leaves_a_draft_only_its_owner_can_use(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    let other = seed_admin(&w.h.pool, "otro@tienda.com").await;
    failed_save(&w).await;

    let list = w.get(&url("/drafts")).await;
    assert_eq!(list.status.as_u16(), 200, "{}", list.text());
    let drafts = list.json()["drafts"].clone();
    assert_eq!(drafts.as_array().unwrap().len(), 1);
    let summary = &drafts[0];
    let temp_id = summary["tempId"].as_str().unwrap().to_string();
    assert_eq!(
        draft_keys(summary),
        vec![
            "category_id",
            "createdAt",
            "imageUrl",
            "sku",
            "tempId",
            "title"
        ]
    );
    assert_eq!(summary["title"], json!("Remera"));
    assert_eq!(summary["category_id"], json!("cat9"));
    assert_eq!(summary["sku"], json!("SKU-1"));
    assert_eq!(
        summary["imageUrl"],
        json!(format!("/api/products/draft/{temp_id}/image"))
    );
    assert!(summary["createdAt"].as_i64().unwrap() > 1_700_000_000_000);
    assert_eq!(temp_files(dir.path()), vec![format!("{temp_id}.png")]);

    let full = w.get(&url(&format!("/draft/{temp_id}"))).await;
    assert_eq!(full.status.as_u16(), 200, "{}", full.text());
    let draft = full.json()["draft"].clone();
    assert_eq!(
        draft_keys(&draft),
        vec![
            "category_id",
            "createdAt",
            "imageMime",
            "price",
            "sku",
            "stock",
            "tempId",
            "title",
            "userId"
        ]
    );
    assert_eq!(draft["userId"], json!(w.admin.id.to_string()));
    assert_eq!(draft["price"], json!(""));
    assert_eq!(draft["stock"], json!("3"));
    assert_eq!(draft["imageMime"], json!("image/png"));

    let image = w.get(&url(&format!("/draft/{temp_id}/image"))).await;
    assert_eq!(image.status.as_u16(), 200);
    assert_eq!(image.header("content-type"), Some("image/png"));
    assert_eq!(image.header("cache-control"), Some("private, max-age=60"));
    assert_eq!(image.body.to_vec(), png());

    for path in [
        format!("/draft/{temp_id}"),
        format!("/draft/{temp_id}/image"),
    ] {
        let reply = w.h.authed("GET", &url(&path), &other.token).await;
        assert_app_error(&reply, 403, "forbidden", "No podés acceder a este borrador");
    }
    let foreign = w.h.authed("GET", &url("/drafts"), &other.token).await;
    assert_eq!(foreign.json(), json!({"ok": true, "drafts": []}));
    assert_ok(
        &w.h.authed("DELETE", &url(&format!("/draft/{temp_id}")), &other.token)
            .await,
    );
    assert_eq!(
        w.get(&url(&format!("/draft/{temp_id}")))
            .await
            .status
            .as_u16(),
        200
    );

    assert_ok(&w.delete(&url(&format!("/draft/{temp_id}"))).await);
    let gone = w.get(&url(&format!("/draft/{temp_id}"))).await;
    assert_app_error(
        &gone,
        404,
        "draft_not_found",
        "Borrador no encontrado o expirado",
    );
    assert_eq!(temp_files(dir.path()), Vec::<String>::new());
    assert_ok(&w.delete(&url(&format!("/draft/{temp_id}"))).await);
}

#[sqlx::test(migrations = "./migrations")]
async fn update_drafts_remember_the_product_and_the_image_lists(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    product(&w.h.pool, P::new("p1", 1)).await;
    let parts = vec![
        text("price", "3"),
        text("stock", "1"),
        text("existingImageUrls", "[\"http://x/images/a.png\"]"),
        text("deleted_image_urls", "[]"),
        image("productImages"),
    ];
    let reply = form(&w, "PUT", &url("/p1"), &parts).await;
    assert_missing(&reply, &["title"]);
    let drafts = w.get(&url("/drafts")).await.json()["drafts"].clone();
    let temp_id = drafts[0]["tempId"].as_str().unwrap().to_string();
    assert_eq!(
        draft_keys(&drafts[0]),
        vec!["createdAt", "imageUrl", "tempId", "title"]
    );
    let draft = w.get(&url(&format!("/draft/{temp_id}"))).await.json()["draft"].clone();
    assert_eq!(draft["productId"], json!("p1"));
    assert_eq!(draft["title"], json!(""));
    assert_eq!(
        draft["existingImageUrls"],
        json!("[\"http://x/images/a.png\"]")
    );
    assert_eq!(draft["deletedImageUrls"], json!("[]"));
}

#[sqlx::test(migrations = "./migrations")]
async fn successful_saves_clear_their_draft(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    product(&w.h.pool, P::new("p1", 1)).await;
    let mut parts = fields("A", "1", "1");
    parts.push(image("productImages"));
    assert_eq!(
        form(&w, "POST", &url("/save-product"), &parts)
            .await
            .status
            .as_u16(),
        201
    );
    let mut parts = fields("A", "1", "1");
    parts.push(image("productImages"));
    assert_eq!(
        form(&w, "PUT", &url("/p1"), &parts).await.status.as_u16(),
        200
    );
    assert_eq!(
        w.get(&url("/drafts")).await.json(),
        json!({"ok": true, "drafts": []})
    );
    assert_eq!(temp_files(dir.path()), Vec::<String>::new());
    let no_file = w
        .send_json("POST", &url("/save-product"), &json!({"title": "B"}))
        .await;
    assert_missing(&no_file, &["price"]);
    assert_eq!(w.get(&url("/drafts")).await.json()["drafts"], json!([]));
}

#[sqlx::test(migrations = "./migrations")]
async fn draft_images_need_a_safe_id_and_a_file(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let w = world_in(pool, dir.path()).await;
    for id in ["a..b", "a%2Fb"] {
        let reply = w.get(&url(&format!("/draft/{id}/image"))).await;
        assert_app_error(&reply, 400, "invalid_temp_id", "tempId inválido");
    }
    let missing = w.get(&url("/draft/nada/image")).await;
    assert_app_error(
        &missing,
        404,
        "draft_not_found",
        "Borrador no encontrado o expirado",
    );
    failed_save(&w).await;
    let temp_id = w.get(&url("/drafts")).await.json()["drafts"][0]["tempId"]
        .as_str()
        .unwrap()
        .to_string();
    std::fs::remove_file(dir.path().join(format!("{temp_id}.png"))).unwrap();
    let reply = w.get(&url(&format!("/draft/{temp_id}/image"))).await;
    assert_eq!(reply.status.as_u16(), 410);
    assert_eq!(
        reply.json(),
        json!({"ok": false, "error": "draft_image_gone"})
    );
}

fn draft(id: &str, user: &str, created_at: i64) -> Draft {
    Draft {
        temp_id: id.to_string(),
        user_id: user.to_string(),
        fields: Map::new(),
        image_path: Path::new("/nada").join(id),
        image_mime: "image/png".to_string(),
        created_at,
    }
}

#[test]
fn the_draft_store_expires_and_caps_drafts_per_user() {
    let store = DraftStore::new(Duration::from_secs(1800), 20);
    let start = Instant::now();
    for n in 0..21 {
        let evicted = store.save(draft(&format!("d{n}"), "1", n), start);
        let expected: Vec<String> = if n == 20 {
            vec!["d0".to_string()]
        } else {
            Vec::new()
        };
        assert_eq!(
            evicted
                .iter()
                .map(|d| d.temp_id.clone())
                .collect::<Vec<_>>(),
            expected
        );
    }
    store.save(draft("x", "2", 100), start);
    let mine: Vec<String> = store
        .list("1", start)
        .into_iter()
        .map(|d| d.temp_id)
        .collect();
    let expected: Vec<String> = (1..21).rev().map(|n| format!("d{n}")).collect();
    assert_eq!(mine, expected);
    assert!(store.get("d0", start).is_none());
    assert!(store.get("d5", start + Duration::from_secs(1799)).is_some());
    assert!(store.get("d5", start + Duration::from_secs(1801)).is_none());
    assert!(
        store
            .list("2", start + Duration::from_secs(1801))
            .is_empty()
    );
    assert_eq!(
        store.remove("d6").map(|d| d.temp_id),
        Some("d6".to_string())
    );
    assert!(store.remove("d6").is_none());
}

fn job_state(pool: PgPool, storage: Arc<MemStorage>) -> AppState {
    AppState::new(pool, dev_config(), storage, Arc::new(MemMailer::new()))
}

#[sqlx::test(migrations = "./migrations")]
async fn purge_removes_old_deleted_products_and_only_their_images(pool: PgPool) {
    let storage = Arc::new(MemStorage::new());
    let admin = seed_admin(&pool, "jefe@tienda.com").await;
    for key in [
        "products/viejo.png",
        "products/pedido.png",
        "products/reciente.png",
    ] {
        storage.put(key, png(), "image/png").await.unwrap();
    }
    let rows = [
        ("viejo", "products/viejo.png", Some(40)),
        ("pedido", "products/pedido.png", Some(40)),
        ("reciente", "products/reciente.png", Some(10)),
        ("activo", "products/activo.png", None),
    ];
    for (n, (id, key, days)) in rows.into_iter().enumerate() {
        let mut p = P::new(id, n as i32);
        p.images = json!([stored(key), "http://otro.host/products/activo.png"]);
        product(&pool, p).await;
        if let Some(days) = days {
            set_deleted(&pool, id, days).await;
        }
    }
    let mut sin_fecha = P::new("sin_fecha", 9);
    sin_fecha.state = "deleted";
    product(&pool, sin_fecha).await;
    order_item(&pool, admin.id, "pedido").await;
    let state = job_state(pool.clone(), storage.clone());
    let report = purge_deleted_products(&state).await.unwrap();
    assert_eq!(
        report,
        PurgeReport {
            deleted: 1,
            skipped: 1
        }
    );
    assert!(row(&pool, "viejo").await.is_none());
    for id in ["pedido", "reciente", "activo", "sin_fecha"] {
        assert!(row(&pool, id).await.is_some(), "{id}");
    }
    assert_eq!(
        storage.keys(),
        vec![
            "products/pedido.png".to_string(),
            "products/reciente.png".to_string()
        ]
    );
    assert_eq!(
        purge_deleted_products(&state).await.unwrap(),
        PurgeReport {
            deleted: 0,
            skipped: 1
        }
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn purge_runs_on_start_only_when_thirty_days_passed(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("lastrun");
    let state = job_state(pool.clone(), Arc::new(MemStorage::new()));
    product(&pool, P::new("viejo", 1)).await;
    set_deleted(&pool, "viejo", 40).await;
    let now: i64 = 1_800_000_000_000;
    let day: i64 = 86_400_000;
    assert_eq!(
        purge_if_due(&state, &file, now).await.unwrap(),
        Some(PurgeReport {
            deleted: 1,
            skipped: 0
        })
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), now.to_string());
    assert_eq!(
        purge_if_due(&state, &file, now + 29 * day).await.unwrap(),
        None
    );
    assert_eq!(
        purge_if_due(&state, &file, now + 30 * day).await.unwrap(),
        Some(PurgeReport {
            deleted: 0,
            skipped: 0
        })
    );
    std::fs::write(&file, "basura").unwrap();
    assert!(purge_if_due(&state, &file, now).await.unwrap().is_some());
}

#[test]
fn cleanup_removes_only_temp_files_older_than_a_day() {
    let dir = tempfile::tempdir().unwrap();
    let now = SystemTime::now();
    for (name, age) in [("viejo.png", 25), ("nuevo.png", 1), ("justo.png", 23)] {
        let path = dir.path().join(name);
        std::fs::write(&path, b"x").unwrap();
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(now - Duration::from_secs(age * 3600))
            .unwrap();
    }
    std::fs::create_dir(dir.path().join("carpeta")).unwrap();
    let removed = cleanup_temp_uploads(dir.path(), Duration::from_secs(24 * 3600), now);
    assert_eq!(removed, 1);
    assert_eq!(
        temp_files(dir.path()),
        vec!["carpeta", "justo.png", "nuevo.png"]
    );
    assert_eq!(
        cleanup_temp_uploads(&dir.path().join("no-existe"), Duration::from_secs(1), now),
        0
    );
}

#[test]
fn jobs_wait_until_the_next_local_time() {
    let at = |text: &str| text.parse::<jiff::Timestamp>().unwrap();
    let tz = "America/Argentina/Buenos_Aires";
    assert_eq!(
        until_next(at("2026-12-13T05:00:00Z"), tz, 3, 30),
        Duration::from_secs(90 * 60)
    );
    assert_eq!(
        until_next(at("2026-12-13T07:00:00Z"), tz, 3, 30),
        Duration::from_secs(23 * 3600 + 30 * 60)
    );
    assert_eq!(
        until_next(at("2026-12-13T06:30:00Z"), tz, 3, 30),
        Duration::from_secs(24 * 3600)
    );
    assert_eq!(
        until_next(at("2026-12-13T06:59:59Z"), tz, 4, 0),
        Duration::from_secs(1)
    );
}

#[test]
fn an_unknown_time_zone_waits_a_whole_day() {
    let now = "2026-12-13T05:00:00Z".parse::<jiff::Timestamp>().unwrap();
    assert_eq!(
        until_next(now, "Nowhere/Atlantis", 3, 30),
        Duration::from_secs(24 * 3600)
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn an_unwritable_state_file_does_not_stop_the_purge(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let state = job_state(pool.clone(), Arc::new(MemStorage::new()));
    product(&pool, P::new("viejo", 1)).await;
    set_deleted(&pool, "viejo", 40).await;
    assert_eq!(
        purge_if_due(&state, dir.path(), 1_800_000_000_000)
            .await
            .unwrap(),
        Some(PurgeReport {
            deleted: 1,
            skipped: 0
        })
    );
    assert!(row(&pool, "viejo").await.is_none());
}

#[sqlx::test(migrations = "./migrations")]
async fn starting_the_jobs_purges_and_cleans_right_away(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let temp = dir.path().join("temp");
    std::fs::create_dir(&temp).unwrap();
    let viejo = temp.join("viejo.png");
    std::fs::write(&viejo, b"x").unwrap();
    std::fs::File::options()
        .write(true)
        .open(&viejo)
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(25 * 3600))
        .unwrap();
    std::fs::write(temp.join("nuevo.png"), b"x").unwrap();
    let file = dir.path().join("estado").join("lastrun");
    let mut config = dev_config();
    config.temp_uploads_dir = temp.to_string_lossy().to_string();
    config.purge_state_file = file.to_string_lossy().to_string();
    product(&pool, P::new("viejo", 1)).await;
    set_deleted(&pool, "viejo", 40).await;
    product(&pool, P::new("vivo", 2)).await;
    spawn(AppState::new(
        pool.clone(),
        config,
        Arc::new(MemStorage::new()),
        Arc::new(MemMailer::new()),
    ));
    let started = Instant::now();
    while (row(&pool, "viejo").await.is_some() || !file.exists() || viejo.exists())
        && started.elapsed() < Duration::from_secs(3)
    {
        tokio::task::yield_now().await;
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(row(&pool, "viejo").await.is_none());
    assert!(row(&pool, "vivo").await.is_some());
    assert!(file.exists());
    assert_eq!(temp_files(&temp), vec!["nuevo.png"]);
}
