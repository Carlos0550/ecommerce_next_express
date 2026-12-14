use std::path::Path;
use std::time::{Duration, SystemTime};

use serde_json::Value;

use super::urls;
use crate::error::AppError;
use crate::state::AppState;

const DAY_MS: i64 = 86_400_000;
const PURGE_EVERY_MS: i64 = 30 * DAY_MS;
const TEMP_MAX_AGE: Duration = Duration::from_secs(24 * 3600);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PurgeReport {
    pub deleted: u64,
    pub skipped: u64,
}

pub async fn purge_deleted_products(state: &AppState) -> Result<PurgeReport, AppError> {
    let candidates: Vec<(String, Value)> = sqlx::query_as(
        r#"SELECT id, images FROM "Products"
           WHERE state = 'deleted' AND deleted_at IS NOT NULL
             AND deleted_at <= (now() AT TIME ZONE 'UTC') - interval '30 days'
           ORDER BY deleted_at, id"#,
    )
    .fetch_all(&state.db)
    .await?;
    let mut report = PurgeReport::default();
    for (id, images) in candidates {
        let deleted = sqlx::query(
            r#"DELETE FROM "Products" p WHERE p.id = $1
                 AND NOT EXISTS (SELECT 1 FROM "OrderItems" oi WHERE oi."productId" = p.id)"#,
        )
        .bind(&id)
        .execute(&state.db)
        .await;
        match deleted {
            Ok(done) if done.rows_affected() == 1 => {
                report.deleted += 1;
                if let Value::Array(list) = images {
                    urls::delete_urls(state.storage.as_ref(), &list).await;
                }
            }
            Ok(_) => report.skipped += 1,
            Err(error) => {
                tracing::error!(error = %error, product = id, "product_purge_failed");
                report.skipped += 1;
            }
        }
    }
    tracing::info!(
        deleted = report.deleted,
        skipped = report.skipped,
        "product_purge_done"
    );
    Ok(report)
}

pub async fn purge_if_due(
    state: &AppState,
    file: &Path,
    now_ms: i64,
) -> Result<Option<PurgeReport>, AppError> {
    let last = std::fs::read_to_string(file)
        .ok()
        .and_then(|text| text.trim().parse::<i64>().ok());
    if last.is_some_and(|last| now_ms - last < PURGE_EVERY_MS) {
        return Ok(None);
    }
    purge_now(state, file, now_ms).await.map(Some)
}

pub async fn purge_now(
    state: &AppState,
    file: &Path,
    now_ms: i64,
) -> Result<PurgeReport, AppError> {
    let report = purge_deleted_products(state).await?;
    if let Some(parent) = file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Err(error) = std::fs::write(file, now_ms.to_string()) {
        tracing::warn!(error = %error, "product_purge_state_write_failed");
    }
    Ok(report)
}

pub fn cleanup_temp_uploads(dir: &Path, max_age: Duration, now: SystemTime) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let old = meta
            .modified()
            .ok()
            .and_then(|modified| now.duration_since(modified).ok())
            .is_some_and(|age| age > max_age);
        if old && std::fs::remove_file(entry.path()).is_ok() {
            removed += 1;
        }
    }
    removed
}

pub fn until_next(now: jiff::Timestamp, tz: &str, hour: i8, minute: i8) -> Duration {
    let Ok(zoned) = now.in_tz(tz) else {
        return Duration::from_secs(24 * 3600);
    };
    let today = zoned.date().at(hour, minute, 0, 0);
    let next = |date: jiff::civil::DateTime| date.in_tz(tz).ok().map(|z| z.timestamp());
    let mut target = next(today);
    if target.is_none_or(|t| t <= now) {
        target = today
            .checked_add(jiff::Span::new().days(1))
            .ok()
            .and_then(next);
    }
    target
        .and_then(|t| now.duration_until(t).try_into().ok())
        .unwrap_or(Duration::from_secs(24 * 3600))
}

async fn daily<F, Fut>(tz: String, hour: i8, minute: i8, mut job: F)
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = ()>,
{
    loop {
        tokio::time::sleep(until_next(jiff::Timestamp::now(), &tz, hour, minute)).await;
        job().await;
    }
}

fn cleanup_now(dir: &Path) {
    let removed = cleanup_temp_uploads(dir, TEMP_MAX_AGE, SystemTime::now());
    tracing::info!(removed, "temp_uploads_cleanup_done");
}

async fn purge_logged(state: &AppState, file: &Path, due_only: bool) {
    let now = jiff::Timestamp::now().as_millisecond();
    let result = if due_only {
        purge_if_due(state, file, now).await.map(|_| ())
    } else {
        purge_now(state, file, now).await.map(|_| ())
    };
    if let Err(error) = result {
        tracing::error!(error = %error, "product_purge_failed");
    }
}

pub fn spawn(state: AppState) {
    let dir = std::path::PathBuf::from(&state.config.temp_uploads_dir);
    let file = std::path::PathBuf::from(&state.config.purge_state_file);
    let tz = state.config.app_tz.clone();

    let purge_tz = tz.clone();
    tokio::spawn(async move {
        purge_logged(&state, &file, true).await;
        daily(purge_tz, 3, 30, || purge_logged(&state, &file, false)).await;
    });

    tokio::spawn(async move {
        cleanup_now(&dir);
        daily(tz, 4, 0, || async { cleanup_now(&dir) }).await;
    });
}
