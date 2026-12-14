use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, Layer, fmt};

use crate::config::Config;

const LOG_DIR: &str = "logs";
const RETENTION_DAYS: usize = 14;

fn filter(config: &Config) -> EnvFilter {
    let level = config.log_level.clone().unwrap_or_else(|| {
        if config.is_production {
            "info"
        } else {
            "debug"
        }
        .to_string()
    });
    EnvFilter::try_new(format!("{level},sqlx=warn,hyper=warn,reqwest=warn"))
        .unwrap_or_else(|_| EnvFilter::new("info"))
}

fn file_writer(prefix: &str) -> Option<(tracing_appender::non_blocking::NonBlocking, WorkerGuard)> {
    let appender = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix(prefix)
        .filename_suffix("log")
        .max_log_files(RETENTION_DAYS)
        .build(LOG_DIR)
        .ok()?;
    Some(tracing_appender::non_blocking(appender))
}

pub fn init(config: &Config) -> Vec<WorkerGuard> {
    let mut guards = Vec::new();

    let console = if config.is_production {
        fmt::layer().json().flatten_event(true).boxed()
    } else {
        fmt::layer().compact().boxed()
    }
    .with_filter(filter(config));

    let combined = file_writer("combined").map(|(writer, guard)| {
        guards.push(guard);
        fmt::layer()
            .json()
            .flatten_event(true)
            .with_ansi(false)
            .with_writer(writer)
            .with_filter(filter(config))
    });

    let errors = file_writer("error").map(|(writer, guard)| {
        guards.push(guard);
        fmt::layer()
            .json()
            .flatten_event(true)
            .with_ansi(false)
            .with_writer(writer)
            .with_filter(LevelFilter::ERROR)
    });

    let _ = tracing_subscriber::registry()
        .with(console)
        .with(combined)
        .with(errors)
        .try_init();

    guards
}
