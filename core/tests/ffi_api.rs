use std::path::PathBuf;

use pulsemuse_core::ffi::{
    config_path, core_version, load_config_json, read_theme, set_theme, update_config_json,
    AppTheme, CoreError,
};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "pulsemuse-ffi-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn ffi_reports_core_version() {
    assert!(!core_version().is_empty());
}

#[test]
fn ffi_config_path_lives_in_app_private_data_dir() {
    let dir = temp_dir("path");
    let path = config_path(dir.to_string_lossy().into_owned());
    assert_eq!(PathBuf::from(path), dir.join("config.json"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ffi_loads_missing_config_as_empty_object() {
    let dir = temp_dir("missing");
    let json = load_config_json(dir.to_string_lossy().into_owned());
    assert_eq!(json, "{}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ffi_theme_defaults_to_system_and_persists_to_config_file() {
    let dir = temp_dir("theme");
    let data_dir = dir.to_string_lossy().into_owned();
    assert_eq!(read_theme(data_dir.clone()), AppTheme::System);

    set_theme(data_dir.clone(), AppTheme::Dark).unwrap();
    assert_eq!(read_theme(data_dir.clone()), AppTheme::Dark);
    let json: serde_json::Value = serde_json::from_str(&load_config_json(data_dir.clone())).unwrap();
    assert_eq!(json["appearance"]["theme"], "dark");

    set_theme(data_dir.clone(), AppTheme::Light).unwrap();
    assert_eq!(read_theme(data_dir.clone()), AppTheme::Light);
    assert!(dir.join("config.json").is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ffi_update_config_merges_nested_keys_and_rejects_invalid_json() {
    let dir = temp_dir("update");
    let data_dir = dir.to_string_lossy().into_owned();
    update_config_json(
        data_dir.clone(),
        r#"{"ai":{"context_budget":123456},"custom":"keep"}"#.to_string(),
    )
    .unwrap();
    update_config_json(data_dir.clone(), r#"{"ai":{"context_budget":999}}"#.to_string()).unwrap();
    let json: serde_json::Value = serde_json::from_str(&load_config_json(data_dir.clone())).unwrap();
    assert_eq!(json["ai"]["context_budget"], 999);
    assert_eq!(json["custom"], "keep");

    let err = update_config_json(data_dir.clone(), "not json".to_string()).unwrap_err();
    assert!(matches!(err, CoreError::InvalidJson));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ffi_theme_parse_accepts_only_known_values() {
    assert_eq!(AppTheme::parse("light"), Some(AppTheme::Light));
    assert_eq!(AppTheme::parse("dark"), Some(AppTheme::Dark));
    assert_eq!(AppTheme::parse("system"), Some(AppTheme::System));
    assert_eq!(AppTheme::parse("neon"), None);
}
