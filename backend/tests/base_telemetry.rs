mod common;

use std::{fs, path::Path};

use cinnamon_api::telemetry;
use common::*;
use serde_json::Value;

fn read_log(dir: &Path, prefix: &str) -> String {
    let mut text = String::new();
    for entry in fs::read_dir(dir.join("logs")).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with(&format!("{prefix}.")) && name.ends_with(".log") {
            text.push_str(&fs::read_to_string(entry.path()).unwrap());
        }
    }
    text
}

fn parse_lines(text: &str) -> Vec<Value> {
    text.lines()
        .map(|line| serde_json::from_str(line).unwrap_or_else(|e| panic!("{e}: {line}")))
        .collect()
}

fn log_everything_and_flush(config: cinnamon_api::config::Config) {
    let guards = telemetry::init(&config);
    assert_eq!(guards.len(), 2);
    tracing::info!(requestId = "r-1", "mensaje informativo");
    tracing::warn!("mensaje de aviso");
    tracing::error!("mensaje de error");
    tracing::debug!("mensaje de debug");
    drop(guards);
}

#[test]
fn combined_log_has_every_event_and_error_log_only_errors() {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_current_dir(dir.path()).unwrap();
    log_everything_and_flush(dev_config());

    let combined = parse_lines(&read_log(dir.path(), "combined"));
    let messages: Vec<&str> = combined
        .iter()
        .filter_map(|e| e["message"].as_str())
        .collect();
    assert!(messages.contains(&"mensaje informativo"));
    assert!(messages.contains(&"mensaje de aviso"));
    assert!(messages.contains(&"mensaje de error"));
    assert!(messages.contains(&"mensaje de debug"));
    let info = combined
        .iter()
        .find(|e| e["message"] == "mensaje informativo")
        .unwrap();
    assert_eq!(info["requestId"], "r-1");
    assert_eq!(info["level"], "INFO");

    let errors = parse_lines(&read_log(dir.path(), "error"));
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0]["message"], "mensaje de error");
    assert_eq!(errors[0]["level"], "ERROR");
}

#[test]
fn log_files_are_named_with_a_daily_date_suffix() {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_current_dir(dir.path()).unwrap();
    log_everything_and_flush(dev_config());
    let mut names: Vec<String> = fs::read_dir(dir.path().join("logs"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    names.sort();
    assert_eq!(names.len(), 2);
    for (name, prefix) in names.iter().zip(["combined", "error"]) {
        let rest = name.strip_prefix(&format!("{prefix}.")).unwrap();
        let date = rest.strip_suffix(".log").unwrap();
        assert_eq!(date.len(), 10, "{name}");
        assert_eq!(date.matches('-').count(), 2, "{name}");
    }
}

#[test]
fn log_level_from_config_filters_files() {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_current_dir(dir.path()).unwrap();
    let mut config = dev_config();
    config.log_level = Some("warn".to_string());
    log_everything_and_flush(config);
    let combined = read_log(dir.path(), "combined");
    assert!(combined.contains("mensaje de aviso"));
    assert!(combined.contains("mensaje de error"));
    assert!(!combined.contains("mensaje informativo"));
    assert!(!combined.contains("mensaje de debug"));
}

#[test]
fn production_defaults_to_info_level() {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_current_dir(dir.path()).unwrap();
    log_everything_and_flush(prod_config());
    let combined = read_log(dir.path(), "combined");
    assert!(combined.contains("mensaje informativo"));
    assert!(!combined.contains("mensaje de debug"));
}

#[test]
fn invalid_log_level_falls_back_to_info() {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_current_dir(dir.path()).unwrap();
    let mut config = dev_config();
    config.log_level = Some("=== no es un nivel ===".to_string());
    log_everything_and_flush(config);
    let combined = read_log(dir.path(), "combined");
    assert!(combined.contains("mensaje informativo"));
    assert!(!combined.contains("mensaje de debug"));
}

#[test]
fn unwritable_log_dir_still_initializes_without_files() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("logs"), b"soy un archivo").unwrap();
    std::env::set_current_dir(dir.path()).unwrap();
    let guards = telemetry::init(&dev_config());
    assert!(guards.is_empty());
    tracing::info!("no debe romper");
}
