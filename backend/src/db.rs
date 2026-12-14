use sqlx::PgPool;
use sqlx::migrate::Migrator;

pub static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

const BASELINE_VERSION: i64 = 1;

pub async fn migrate(pool: &PgPool) -> Result<(), sqlx::Error> {
    adopt_prisma_baseline(pool).await?;
    MIGRATOR.run(pool).await?;
    Ok(())
}

async fn adopt_prisma_baseline(pool: &PgPool) -> Result<(), sqlx::Error> {
    let has_prisma: bool =
        sqlx::query_scalar("SELECT to_regclass('public._prisma_migrations') IS NOT NULL")
            .fetch_one(pool)
            .await?;
    if !has_prisma {
        return Ok(());
    }

    let Some(baseline) = MIGRATOR.iter().find(|m| m.version == BASELINE_VERSION) else {
        return Ok(());
    };

    let mut tx = pool.begin().await?;
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS _sqlx_migrations (
            version BIGINT PRIMARY KEY,
            description TEXT NOT NULL,
            installed_on TIMESTAMPTZ NOT NULL DEFAULT now(),
            success BOOLEAN NOT NULL,
            checksum BYTEA NOT NULL,
            execution_time BIGINT NOT NULL
        )",
    )
    .execute(&mut *tx)
    .await?;

    let already: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM _sqlx_migrations WHERE version = $1)")
            .bind(BASELINE_VERSION)
            .fetch_one(&mut *tx)
            .await?;

    if !already {
        sqlx::query(
            "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time)
             VALUES ($1, $2, TRUE, $3, 0)
             ON CONFLICT (version) DO NOTHING",
        )
        .bind(baseline.version)
        .bind(baseline.description.as_ref())
        .bind(baseline.checksum.as_ref())
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok(())
}
