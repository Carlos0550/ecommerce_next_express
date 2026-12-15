mod common;

use std::{
    net::TcpListener,
    process::{Command, Output},
};

use common::*;
use sqlx::PgPool;

fn bin() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cinnamon-api"));
    command.env_clear();
    for name in ["SystemRoot", "PATH", "TEMP", "TMP", "LLVM_PROFILE_FILE"] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    command
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn database_url(pool: &PgPool) -> String {
    let options = pool.connect_options();
    format!(
        "postgres://cinnamon:cinnamon@{}:{}/{}",
        options.get_host(),
        options.get_port(),
        options.get_database().unwrap()
    )
}

#[test]
fn healthcheck_succeeds_when_something_listens_on_port() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let output = bin()
        .arg("healthcheck")
        .env("PORT", port.to_string())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", text(&output));
}

#[test]
fn healthcheck_fails_when_nothing_listens_on_port() {
    let output = bin()
        .arg("healthcheck")
        .env("PORT", closed_port().to_string())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn missing_required_config_exits_with_error_naming_the_variable() {
    let output = bin().output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    let out = text(&output);
    assert!(
        out.contains("DATABASE_URL") && out.contains("JWT_SECRET"),
        "{out}"
    );
}

#[test]
fn missing_production_config_exits_with_error_naming_the_variable() {
    let output = bin()
        .env("NODE_ENV", "production")
        .env("DATABASE_URL", "postgres://u:p@127.0.0.1:1/db")
        .env("JWT_SECRET", "s")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(
        text(&output).contains("RESEND_API_KEY"),
        "{}",
        text(&output)
    );
}

#[sqlx::test(migrations = false)]
async fn startup_migrates_and_creates_the_local_admin_before_listening(pool: PgPool) {
    let occupied = TcpListener::bind("0.0.0.0:0").unwrap();
    let port = occupied.local_addr().unwrap().port();
    let dir = tempfile::tempdir().unwrap();
    let url = database_url(&pool);
    let output = tokio::task::spawn_blocking(move || {
        bin()
            .current_dir(dir.path())
            .env("DATABASE_URL", url)
            .env("JWT_SECRET", "s")
            .env("PORT", port.to_string())
            .env("BCRYPT_SALT_ROUNDS", "4")
            .env("LOCAL_ADMIN_EMAIL", "local@tienda.com")
            .env("LOCAL_ADMIN_PASSWORD", "Secreta987")
            .env("LOCAL_ADMIN_NAME", "Ana Local")
            .output()
            .unwrap()
    })
    .await
    .unwrap();
    assert_eq!(output.status.code(), Some(1), "{}", text(&output));
    assert!(!text(&output).contains("Secreta987"), "{}", text(&output));
    let admins: Vec<String> =
        sqlx::query_scalar(r#"SELECT email FROM "User" WHERE role = 'ADMIN'"#)
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(admins, ["local@tienda.com"]);
    let tables: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.tables WHERE table_schema = 'public' AND table_name = 'User'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(tables, 1);
    let applied: i64 =
        sqlx::query_scalar("SELECT count(*) FROM _sqlx_migrations WHERE version = 1 AND success")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(applied, 1);
}

#[sqlx::test(migrations = false)]
async fn production_startup_builds_resend_mailer_and_reports_bind_failure(pool: PgPool) {
    let occupied = TcpListener::bind("0.0.0.0:0").unwrap();
    let port = occupied.local_addr().unwrap().port();
    let dir = tempfile::tempdir().unwrap();
    let url = database_url(&pool);
    let output = tokio::task::spawn_blocking(move || {
        bin()
            .current_dir(dir.path())
            .env("NODE_ENV", "production")
            .env("DATABASE_URL", url)
            .env("JWT_SECRET", "s")
            .env("PORT", port.to_string())
            .env("RESEND_API_KEY", "re_x")
            .env("RESEND_FROM", "Tienda <no-reply@tienda.test>")
            .env("STORE_URL", "https://tienda.test")
            .env("ADMINISTRATIVE_PANEL_URL", "https://admin.tienda.test")
            .env("RUSTFS_ENDPOINT", "127.0.0.1")
            .env("RUSTFS_PORT", "9000")
            .env("RUSTFS_USE_SSL", "false")
            .env("RUSTFS_ACCESS_KEY", "a")
            .env("RUSTFS_SECRET_KEY", "b")
            .env("RUSTFS_BUCKET", "images")
            .env("LOCAL_ADMIN_EMAIL", "local@tienda.com")
            .env("LOCAL_ADMIN_PASSWORD", "Secreta987")
            .env("LOCAL_ADMIN_NAME", "Ana Local")
            .output()
            .unwrap()
    })
    .await
    .unwrap();
    assert_eq!(output.status.code(), Some(1), "{}", text(&output));
    let users: i64 = sqlx::query_scalar(r#"SELECT count(*) FROM "User""#)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(users, 0);
}
