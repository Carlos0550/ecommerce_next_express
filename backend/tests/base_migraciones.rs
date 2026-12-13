use cinnamon_api::db::migrate;
use sqlx::PgPool;

const BASELINE: &str = include_str!("../migrations/0001_baseline.sql");

const TABLES: [&str; 22] = [
    "BusinessBankData",
    "BusinessData",
    "Cart",
    "Categories",
    "Ciclo",
    "ClienteCC",
    "CuentaCorriente",
    "DeudaCC",
    "Egresos",
    "EgresosCategories",
    "FAQ",
    "OrderItems",
    "Orders",
    "PagoCC",
    "PasswordResetToken",
    "ProcessedMessage",
    "Products",
    "Sales",
    "User",
    "WhatsAppAlbumBuffer",
    "WhatsAppSession",
    "_ProductsToSales",
];

const ENUMS: [&str; 8] = [
    "CategoryStatus",
    "CicloEstado",
    "EgresoCategoryStatus",
    "OrderStatus",
    "PaymentMethod",
    "ProductState",
    "SaleSource",
    "UserRole",
];

async fn app_tables(pool: &PgPool) -> Vec<String> {
    let mut names: Vec<String> = sqlx::query_scalar(
        "SELECT table_name::text FROM information_schema.tables \
         WHERE table_schema = 'public' AND table_type = 'BASE TABLE' \
         AND table_name NOT IN ('_sqlx_migrations', '_prisma_migrations')",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    names.sort();
    names
}

async fn enums(pool: &PgPool) -> Vec<String> {
    let mut names: Vec<String> = sqlx::query_scalar(
        "SELECT t.typname::text FROM pg_type t JOIN pg_namespace n ON n.oid = t.typnamespace \
         WHERE n.nspname = 'public' AND t.typtype = 'e'",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    names.sort();
    names
}

async fn applied_versions(pool: &PgPool) -> Vec<(i64, bool)> {
    sqlx::query_as("SELECT version, success FROM _sqlx_migrations ORDER BY version")
        .fetch_all(pool)
        .await
        .unwrap()
}

async fn create_old_prisma_schema(pool: &PgPool) {
    sqlx::raw_sql(BASELINE).execute(pool).await.unwrap();
    sqlx::query("CREATE TABLE _prisma_migrations (id varchar(36) PRIMARY KEY, checksum varchar(64) NOT NULL, migration_name varchar(255) NOT NULL)")
        .execute(pool)
        .await
        .unwrap();
}

fn embedded_checksum() -> Vec<u8> {
    sqlx::migrate!("./migrations").migrations[0]
        .checksum
        .to_vec()
}

#[sqlx::test(migrations = false)]
async fn empty_database_gets_the_22_tables(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let mut expected: Vec<String> = TABLES.iter().map(|t| t.to_string()).collect();
    expected.sort();
    assert_eq!(app_tables(&pool).await, expected);
}

#[sqlx::test(migrations = false)]
async fn empty_database_gets_the_8_enums(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let mut expected: Vec<String> = ENUMS.iter().map(|t| t.to_string()).collect();
    expected.sort();
    assert_eq!(enums(&pool).await, expected);
}

#[sqlx::test(migrations = false)]
async fn empty_database_registers_baseline_as_applied(pool: PgPool) {
    migrate(&pool).await.unwrap();
    assert_eq!(applied_versions(&pool).await, vec![(1, true)]);
}

#[sqlx::test(migrations = false)]
async fn empty_database_baseline_is_really_executed(pool: PgPool) {
    migrate(&pool).await.unwrap();
    sqlx::query(r#"INSERT INTO "User" (id, email, updated_at, name, password) VALUES (1, 'a@a.com', now(), 'a', 'x')"#)
        .execute(&pool)
        .await
        .unwrap();
    let role: String = sqlx::query_scalar(r#"SELECT role::text FROM "User" WHERE id = 1"#)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(role, "CUSTOMER");
}

#[sqlx::test(migrations = false)]
async fn migrate_twice_is_idempotent(pool: PgPool) {
    migrate(&pool).await.unwrap();
    migrate(&pool).await.unwrap();
    assert_eq!(applied_versions(&pool).await, vec![(1, true)]);
    assert_eq!(app_tables(&pool).await.len(), 22);
}

#[sqlx::test(migrations = false)]
async fn prisma_database_migrates_without_error(pool: PgPool) {
    create_old_prisma_schema(&pool).await;
    migrate(&pool).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn prisma_database_registers_baseline_without_running_it(pool: PgPool) {
    create_old_prisma_schema(&pool).await;
    sqlx::query(r#"INSERT INTO "User" (id, email, updated_at, name, password) VALUES (7, 'viejo@a.com', now(), 'viejo', 'x')"#)
        .execute(&pool)
        .await
        .unwrap();
    migrate(&pool).await.unwrap();
    assert_eq!(applied_versions(&pool).await, vec![(1, true)]);
    let emails: Vec<String> = sqlx::query_scalar(r#"SELECT email FROM "User""#)
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(emails, vec!["viejo@a.com".to_string()]);
}

#[sqlx::test(migrations = false)]
async fn prisma_database_records_zero_execution_time_and_embedded_checksum(pool: PgPool) {
    create_old_prisma_schema(&pool).await;
    migrate(&pool).await.unwrap();
    let (checksum, execution_time): (Vec<u8>, i64) =
        sqlx::query_as("SELECT checksum, execution_time FROM _sqlx_migrations WHERE version = 1")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(checksum, embedded_checksum());
    assert_eq!(execution_time, 0);
}

#[sqlx::test(migrations = false)]
async fn prisma_database_keeps_its_prisma_table_and_schema(pool: PgPool) {
    create_old_prisma_schema(&pool).await;
    migrate(&pool).await.unwrap();
    let prisma: i64 = sqlx::query_scalar("SELECT count(*) FROM information_schema.tables WHERE table_schema = 'public' AND table_name = '_prisma_migrations'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(prisma, 1);
    assert_eq!(app_tables(&pool).await.len(), 22);
    assert_eq!(enums(&pool).await.len(), 8);
}

#[sqlx::test(migrations = false)]
async fn prisma_database_migrate_twice_is_idempotent(pool: PgPool) {
    create_old_prisma_schema(&pool).await;
    migrate(&pool).await.unwrap();
    migrate(&pool).await.unwrap();
    assert_eq!(applied_versions(&pool).await, vec![(1, true)]);
}

#[sqlx::test(migrations = false)]
async fn fresh_database_records_the_embedded_checksum(pool: PgPool) {
    migrate(&pool).await.unwrap();
    let checksum: Vec<u8> =
        sqlx::query_scalar("SELECT checksum FROM _sqlx_migrations WHERE version = 1")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(checksum, embedded_checksum());
}
