use cinnamon_api::db::migrate;
use sqlx::PgPool;

const BASELINE: &str = include_str!("../migrations/0001_baseline.sql");

const TABLES: [&str; 24] = [
    "BankAccounts",
    "Banner",
    "Cart",
    "Categories",
    "Ciclo",
    "ClienteCC",
    "CuentaCorriente",
    "DeliveryOptions",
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
    "StoreSettings",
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
async fn empty_database_gets_the_24_tables(pool: PgPool) {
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
    assert_eq!(
        applied_versions(&pool).await,
        vec![(1, true), (2, true), (3, true), (4, true)]
    );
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
    assert_eq!(
        applied_versions(&pool).await,
        vec![(1, true), (2, true), (3, true), (4, true)]
    );
    assert_eq!(app_tables(&pool).await.len(), 24);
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
    assert_eq!(
        applied_versions(&pool).await,
        vec![(1, true), (2, true), (3, true), (4, true)]
    );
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
    assert_eq!(app_tables(&pool).await.len(), 24);
    assert_eq!(enums(&pool).await.len(), 8);
}

#[sqlx::test(migrations = false)]
async fn prisma_database_migrate_twice_is_idempotent(pool: PgPool) {
    create_old_prisma_schema(&pool).await;
    migrate(&pool).await.unwrap();
    migrate(&pool).await.unwrap();
    assert_eq!(
        applied_versions(&pool).await,
        vec![(1, true), (2, true), (3, true), (4, true)]
    );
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

async fn insert_business(pool: &PgPool, id: &str, banner: Option<serde_json::Value>) {
    sqlx::query(
        r#"INSERT INTO "BusinessData" (id, name, email, phone, address, city, state, banner_config)
           VALUES ($1, 'Tienda', 't@t.test', '1', 'Calle', 'Ciudad', 'Provincia', $2)"#,
    )
    .bind(id)
    .bind(banner)
    .execute(pool)
    .await
    .unwrap();
}

async fn insert_bank(pool: &PgPool, id: &str, business: &str, bank: &str, alias: Option<&str>) {
    sqlx::query(
        r#"INSERT INTO "BusinessBankData" (id, bank_name, account_number, account_holder, "businessId", alias, cbu)
           VALUES ($1, $2, '000-111', 'Titular', $3, $4, NULL)"#,
    )
    .bind(id)
    .bind(bank)
    .bind(business)
    .bind(alias)
    .execute(pool)
    .await
    .unwrap();
}

async fn rows(pool: &PgPool, sql: &'static str) -> Vec<serde_json::Value> {
    sqlx::query_scalar(sql).fetch_all(pool).await.unwrap()
}

const BANNER_ROWS: &str = r#"SELECT to_jsonb(b) FROM "Banner" b"#;
const ACCOUNT_ROWS: &str = r#"SELECT to_jsonb(b) FROM "BankAccounts" b ORDER BY b."position""#;

#[sqlx::test(migrations = false)]
async fn the_banner_and_accounts_of_the_shown_business_survive_its_removal(pool: PgPool) {
    create_old_prisma_schema(&pool).await;
    let banner = serde_json::json!({"variant": "centered", "title_main": "Hola"});
    insert_business(&pool, "b2", Some(serde_json::json!({"variant": "none"}))).await;
    insert_business(&pool, "b1", Some(banner.clone())).await;
    insert_bank(&pool, "k2", "b1", "Banco A", None).await;
    insert_bank(&pool, "k1", "b1", "Banco Z", Some("mi.alias")).await;
    insert_bank(&pool, "k0", "b2", "Banco ajeno", None).await;
    migrate(&pool).await.unwrap();
    assert_eq!(
        rows(&pool, BANNER_ROWS).await,
        vec![serde_json::json!({"id": 1, "config": banner})]
    );
    assert_eq!(
        rows(&pool, ACCOUNT_ROWS).await,
        vec![
            serde_json::json!({"id": "k1", "bank_name": "Banco Z", "account_number": "000-111", "account_holder": "Titular", "alias": "mi.alias", "cbu": null, "position": 0}),
            serde_json::json!({"id": "k2", "bank_name": "Banco A", "account_number": "000-111", "account_holder": "Titular", "alias": null, "cbu": null, "position": 1}),
        ]
    );
    assert!(
        !app_tables(&pool)
            .await
            .iter()
            .any(|t| t.starts_with("Business"))
    );
}

#[sqlx::test(migrations = false)]
async fn a_business_without_banner_or_accounts_migrates_to_empty_tables(pool: PgPool) {
    create_old_prisma_schema(&pool).await;
    insert_business(&pool, "b1", None).await;
    insert_business(&pool, "b2", Some(serde_json::json!({"variant": "none"}))).await;
    migrate(&pool).await.unwrap();
    assert!(rows(&pool, BANNER_ROWS).await.is_empty());
    assert!(rows(&pool, ACCOUNT_ROWS).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_json_null_banner_is_not_copied(pool: PgPool) {
    create_old_prisma_schema(&pool).await;
    insert_business(&pool, "b1", Some(serde_json::Value::Null)).await;
    migrate(&pool).await.unwrap();
    assert!(rows(&pool, BANNER_ROWS).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn the_database_accepts_a_single_banner(pool: PgPool) {
    migrate(&pool).await.unwrap();
    sqlx::query(r#"INSERT INTO "Banner" (config) VALUES ('{}')"#)
        .execute(&pool)
        .await
        .unwrap();
    for sql in [
        r#"INSERT INTO "Banner" (config) VALUES ('{}')"#,
        r#"INSERT INTO "Banner" (id, config) VALUES (2, '{}')"#,
    ] {
        assert!(sqlx::query(sql).execute(&pool).await.is_err(), "{sql}");
    }
}
