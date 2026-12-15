use std::net::SocketAddr;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use cinnamon_api::app::build_app;
use cinnamon_api::auth::local_admin;
use cinnamon_api::config::Config;
use cinnamon_api::mail::{LogMailer, Mailer, ResendMailer};
use cinnamon_api::products::jobs;
use cinnamon_api::state::AppState;
use cinnamon_api::storage::{RustfsStorage, Storage};
use cinnamon_api::{db, telemetry, tls};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use tokio::net::{TcpListener, TcpStream};

#[tokio::main]
async fn main() -> ExitCode {
    let _ = dotenvy::dotenv();

    if std::env::args().nth(1).as_deref() == Some("healthcheck") {
        return healthcheck().await;
    }

    let config = match Config::from_env() {
        Ok(config) => config,
        Err(error) => {
            eprintln!("Error de configuración: {error}");
            return ExitCode::FAILURE;
        }
    };

    let _guards = telemetry::init(&config);
    for warning in &config.warnings {
        tracing::warn!("{warning}");
    }

    match run(config).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error}");
            ExitCode::FAILURE
        }
    }
}

async fn run(config: Config) -> Result<(), Box<dyn std::error::Error>> {
    tls::install_crypto_provider();

    let pool = connect(&config.database_url).await?;
    db::migrate(&pool).await?;

    let storage: Arc<dyn Storage> = Arc::new(RustfsStorage::new(&config)?);
    let mailer: Arc<dyn Mailer> = if config.is_production {
        let api_key = config.resend_api_key.clone().unwrap_or_default();
        Arc::new(ResendMailer::new(api_key, config.resend_from.clone())?)
    } else {
        Arc::new(LogMailer)
    };

    let port = config.port;
    let state = AppState::new(pool, config, storage, mailer);
    local_admin::ensure(&state).await?;
    jobs::spawn(state.clone());
    let app = build_app(state);

    let listener = TcpListener::bind(SocketAddr::from(([0, 0, 0, 0], port))).await?;
    tracing::info!("API escuchando en http://0.0.0.0:{port}");

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await?;

    tracing::info!("servidor detenido");
    Ok(())
}

async fn connect(database_url: &str) -> Result<PgPool, sqlx::Error> {
    let mut attempt = 0;
    loop {
        attempt += 1;
        let result = PgPoolOptions::new()
            .max_connections(10)
            .acquire_timeout(Duration::from_secs(5))
            .connect(database_url)
            .await;
        match result {
            Ok(pool) => return Ok(pool),
            Err(error) if attempt < 15 => {
                tracing::warn!(attempt, "base de datos no disponible: {error}");
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
            Err(error) => return Err(error),
        }
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}

async fn healthcheck() -> ExitCode {
    let port = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse::<u16>().ok())
        .unwrap_or(3001);
    let connect = TcpStream::connect(("127.0.0.1", port));
    match tokio::time::timeout(Duration::from_secs(3), connect).await {
        Ok(Ok(_)) => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}
