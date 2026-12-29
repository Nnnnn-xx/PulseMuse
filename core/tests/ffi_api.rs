use std::path::PathBuf;

use pulsemuse_core::ffi::{
    config_path, core_version, load_config_json, read_prompt_settings, read_sync_settings,
    read_theme, save_skill, save_sync_settings, save_system_prompt, set_theme, sync_now,
    test_webdav_connection, update_config_json, AppTheme, CoreError,
};
use pulsemuse_core::sync::{SyncItems, SyncSettings};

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

#[test]
fn ffi_sync_settings_and_prompt_settings_round_trip() {
    let dir = temp_dir("sync-settings");
    let data_dir = dir.to_string_lossy().into_owned();

    let defaults = read_sync_settings(data_dir.clone());
    assert!(defaults.items.skill);
    assert!(defaults.items.system_prompt);
    assert!(!defaults.items.sessions);

    let saved = SyncSettings {
        url: "https://dav.example/root".to_string(),
        username: "alice".to_string(),
        app_password: "app-secret".to_string(),
        items: SyncItems {
            skill: false,
            system_prompt: true,
            ..SyncItems::default()
        },
    };
    save_sync_settings(data_dir.clone(), saved.clone()).unwrap();
    assert_eq!(read_sync_settings(data_dir.clone()), saved);

    let prompts = read_prompt_settings(data_dir.clone());
    assert_eq!(prompts.skill, prompts.default_skill);
    assert_eq!(prompts.system_prompt, prompts.default_system_prompt);

    save_skill(data_dir.clone(), "共享规则".to_string(), "设备规则".to_string()).unwrap();
    let prompts = read_prompt_settings(data_dir.clone());
    assert_eq!(prompts.shared_skill, "共享规则");
    assert_eq!(prompts.skill, "设备规则");

    save_system_prompt(data_dir.clone(), "自定义系统提示".to_string()).unwrap();
    assert_eq!(
        read_prompt_settings(data_dir.clone()).system_prompt,
        "自定义系统提示"
    );

    save_skill(data_dir.clone(), String::new(), String::new()).unwrap();
    save_system_prompt(data_dir.clone(), String::new()).unwrap();
    let prompts = read_prompt_settings(data_dir.clone());
    assert_eq!(prompts.shared_skill, prompts.default_shared_skill);
    assert_eq!(prompts.skill, prompts.default_skill);
    assert_eq!(prompts.system_prompt, prompts.default_system_prompt);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ffi_sync_requires_webdav_url_and_sync_password() {
    let dir = temp_dir("sync-errors");
    let data_dir = dir.to_string_lossy().into_owned();

    let err = sync_now(data_dir.clone(), "pw".to_string()).unwrap_err();
    assert!(matches!(err, CoreError::Sync { .. }));
    assert!(err.to_string().contains("WebDAV"));

    save_sync_settings(
        data_dir.clone(),
        SyncSettings {
            url: "https://dav.example/root".to_string(),
            username: "alice".to_string(),
            app_password: "app-secret".to_string(),
            items: SyncItems::default(),
        },
    )
    .unwrap();
    let err = sync_now(data_dir.clone(), String::new()).unwrap_err();
    assert!(err.to_string().contains("同步密码"));

    let err = test_webdav_connection(String::new(), String::new(), String::new()).unwrap_err();
    assert!(err.to_string().contains("WebDAV"));
    let _ = std::fs::remove_dir_all(&dir);
}
