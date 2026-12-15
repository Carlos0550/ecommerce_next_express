mod common;

use cinnamon_api::{auth::local_admin, config::Config};
use common::e1::*;
use common::*;
use serde_json::json;
use sqlx::PgPool;

const EMAIL: &str = "local@tienda.com";
const PASSWORD: &str = "Secreta987";
const NAME: &str = "Ana Local";

type Row = (String, String, String, String, bool, String);

fn configured() -> Config {
    Config {
        local_admin_email: Some(EMAIL.to_string()),
        local_admin_password: Some(PASSWORD.to_string()),
        local_admin_name: Some(NAME.to_string()),
        ..dev_config()
    }
}

async fn ensure(config: Config, pool: &PgPool) {
    local_admin::ensure(&state(config, pool.clone()))
        .await
        .unwrap();
}

async fn users(pool: &PgPool) -> Vec<Row> {
    sqlx::query_as(
        r#"SELECT email, name, password, role::text, is_active, updated_at::text
           FROM "User" ORDER BY id"#,
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn login_status(pool: &PgPool, email: &str, password: &str) -> u16 {
    Harness::new(pool.clone())
        .post(
            "/api/admin/login",
            &json!({"email": email, "password": password}),
        )
        .await
        .status
        .as_u16()
}

#[sqlx::test(migrations = "./migrations")]
async fn empty_database_gets_an_active_admin_that_can_log_in(pool: PgPool) {
    ensure(configured(), &pool).await;
    let rows = users(&pool).await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].0, EMAIL);
    assert_eq!(rows[0].1.to_lowercase(), NAME.to_lowercase());
    assert_ne!(rows[0].2, PASSWORD);
    assert_eq!(rows[0].3, "ADMIN");
    assert!(rows[0].4);
    assert_eq!(login_status(&pool, EMAIL, PASSWORD).await, 200);
}

#[sqlx::test(migrations = "./migrations")]
async fn customers_alone_do_not_prevent_the_admin(pool: PgPool) {
    let customer = seed_customer(&pool, "cliente@tienda.com").await;
    let before = users(&pool).await;
    ensure(configured(), &pool).await;
    let after = users(&pool).await;
    assert_eq!(after.len(), 2);
    assert_eq!(after[0], before[0]);
    assert_eq!(after[0].0, customer.email);
    assert_eq!((after[1].0.as_str(), after[1].3.as_str()), (EMAIL, "ADMIN"));
}

#[sqlx::test(migrations = "./migrations")]
async fn any_existing_admin_leaves_the_database_untouched(pool: PgPool) {
    for active in [true, false] {
        sqlx::query(r#"DELETE FROM "User""#)
            .execute(&pool)
            .await
            .unwrap();
        seed(&pool, "otro@tienda.com", "ADMIN", ADMIN_PW, active).await;
        seed(&pool, EMAIL, "CUSTOMER", CUSTOMER_PW, true).await;
        let before = users(&pool).await;
        ensure(configured(), &pool).await;
        assert_eq!(users(&pool).await, before, "admin activo: {active}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn second_start_keeps_the_first_admin_even_with_another_password(pool: PgPool) {
    ensure(configured(), &pool).await;
    let before = users(&pool).await;
    let changed = Config {
        local_admin_password: Some("Distinta123".to_string()),
        ..configured()
    };
    ensure(changed, &pool).await;
    assert_eq!(users(&pool).await, before);
}

#[sqlx::test(migrations = "./migrations")]
async fn simultaneous_starts_leave_a_single_admin(pool: PgPool) {
    let state = state(configured(), pool.clone());
    let (first, second) = tokio::join!(local_admin::ensure(&state), local_admin::ensure(&state));
    first.unwrap();
    second.unwrap();
    assert_eq!(users(&pool).await.len(), 1);
}

#[sqlx::test(migrations = "./migrations")]
async fn customer_with_that_email_is_promoted_keeping_password_and_data(pool: PgPool) {
    for active in [true, false] {
        sqlx::query(r#"DELETE FROM "User""#)
            .execute(&pool)
            .await
            .unwrap();
        seed(&pool, EMAIL, "CUSTOMER", CUSTOMER_PW, active).await;
        let before = users(&pool).await;
        ensure(configured(), &pool).await;
        let after = users(&pool).await;
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].1, before[0].1);
        assert_eq!(after[0].2, before[0].2);
        assert_eq!(after[0].3, "ADMIN");
        assert!(after[0].4, "cliente activo: {active}");
        assert_eq!(login_status(&pool, EMAIL, CUSTOMER_PW).await, 200);
        assert_eq!(login_status(&pool, EMAIL, PASSWORD).await, 401);
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn production_never_creates_nor_promotes(pool: PgPool) {
    let production = Config {
        is_production: true,
        ..configured()
    };
    ensure(production.clone(), &pool).await;
    assert!(users(&pool).await.is_empty());
    seed_customer(&pool, EMAIL).await;
    let before = users(&pool).await;
    ensure(production, &pool).await;
    assert_eq!(users(&pool).await, before);
}

#[sqlx::test(migrations = "./migrations")]
async fn missing_or_invalid_variables_only_warn(pool: PgPool) {
    let cases: [(&str, Config); 6] = [
        (
            "LOCAL_ADMIN_EMAIL",
            Config {
                local_admin_email: None,
                ..configured()
            },
        ),
        (
            "LOCAL_ADMIN_PASSWORD",
            Config {
                local_admin_password: None,
                ..configured()
            },
        ),
        (
            "LOCAL_ADMIN_NAME",
            Config {
                local_admin_name: None,
                ..configured()
            },
        ),
        (
            "LOCAL_ADMIN_EMAIL",
            Config {
                local_admin_email: Some("sin-arroba".to_string()),
                ..configured()
            },
        ),
        (
            "LOCAL_ADMIN_PASSWORD",
            Config {
                local_admin_password: Some("debil987".to_string()),
                ..configured()
            },
        ),
        ("LOCAL_ADMIN_EMAIL", dev_config()),
    ];
    for (variable, config) in cases {
        let (log, guard) = capture();
        ensure(config, &pool).await;
        drop(guard);
        assert!(users(&pool).await.is_empty(), "{variable}");
        let warned = log
            .events()
            .iter()
            .any(|event| event["level"] == "WARN" && event.to_string().contains(variable));
        assert!(warned, "sin aviso de {variable}: {}", log.raw());
        assert!(!log.raw().contains("debil987"), "{}", log.raw());
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn password_is_never_logged(pool: PgPool) {
    let (log, _guard) = capture();
    ensure(configured(), &pool).await;
    assert!(log.events().iter().any(|event| event["level"] == "INFO"));
    assert!(!log.raw().contains(PASSWORD), "{}", log.raw());
    assert!(!log.raw().contains(&users(&pool).await[0].2));
}

#[tokio::test]
async fn database_failure_is_reported() {
    let result = local_admin::ensure(&state(configured(), dead_pool())).await;
    assert!(result.is_err());
}
