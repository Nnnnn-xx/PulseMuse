use std::path::PathBuf;

use pulsemuse_core::ffi::{
    config_path, core_version, load_config_json, read_prompt_settings, read_sync_settings,
    read_theme, reset_device_skill, save_device_skill, save_skill, save_sync_settings,
    save_system_prompt, set_theme, sync_now, test_webdav_connection, update_config_json, AiCore,
    AiEventListener, AppTheme, CoreError,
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
    assert_eq!(prompts.active_device_kind, "tfrock");
    assert_eq!(prompts.device_skills.len(), 2);
    assert_eq!(prompts.device_skills[0].kind, "tfrock");
    assert!(prompts.device_skills[0].active);
    assert_eq!(prompts.device_skills[0].skill, prompts.device_skills[0].default_skill);
    assert_eq!(prompts.device_skills[1].kind, "afterkiss");
    assert!(!prompts.device_skills[1].active);
    assert_eq!(prompts.device_skills[1].skill, prompts.device_skills[1].default_skill);

    save_skill(data_dir.clone(), "共享规则".to_string(), "设备规则".to_string()).unwrap();
    let prompts = read_prompt_settings(data_dir.clone());
    assert_eq!(prompts.shared_skill, "共享规则");
    assert_eq!(prompts.skill, "设备规则");
    assert_eq!(prompts.device_skills[0].skill, "设备规则");

    save_device_skill(data_dir.clone(), "tfrock".into(), "单独保存".into()).unwrap();
    assert_eq!(
        read_prompt_settings(data_dir.clone()).device_skills[0].skill,
        "单独保存"
    );
    assert!(save_device_skill(data_dir.clone(), "unknown".into(), "x".into()).is_err());
    reset_device_skill(data_dir.clone(), "tfrock".into()).unwrap();
    assert_eq!(
        read_prompt_settings(data_dir.clone()).device_skills[0].skill,
        read_prompt_settings(data_dir.clone()).default_skill
    );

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

struct NoopListener;

impl AiEventListener for NoopListener {
    fn on_event(&self, _event_json: String) {}
}

#[test]
fn ffi_ai_core_memory_tables_and_settings_round_trip() {
    let dir = temp_dir("memory");
    let data_dir = dir.to_string_lossy().into_owned();
    let core = AiCore::new(data_dir.clone(), std::sync::Arc::new(NoopListener)).unwrap();

    let state: serde_json::Value = serde_json::from_str(&core.get_state_json().unwrap()).unwrap();
    let persona_id = state["personas"][0]["id"].as_i64().unwrap();
    let user_card_state: serde_json::Value =
        serde_json::from_str(&core.create_user_card("我".into(), "普通用户".into()).unwrap())
            .unwrap();
    let user_card_id = user_card_state["user_cards"][0]["id"].as_i64().unwrap();
    let session_state: serde_json::Value = serde_json::from_str(
        &core
            .create_session(Some("记忆测试".into()), persona_id, None, Some(user_card_id))
            .unwrap(),
    )
    .unwrap();
    let session_id = session_state["sessions"][0]["id"].as_i64().unwrap();

    let tables: serde_json::Value =
        serde_json::from_str(&core.memory_list_tables(session_id).unwrap()).unwrap();
    let table_list = tables["tables"].as_array().unwrap();
    assert_eq!(table_list.len(), 9);
    assert_eq!(table_list[0]["name"], "全局数据表");
    let column_names: Vec<&str> = table_list[0]["columns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|column| column["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        column_names,
        vec!["当前详细地点", "上轮场景时间", "经过的时间", "当前时间"]
    );

    let inserted: serde_json::Value = serde_json::from_str(
        &core
            .memory_insert_rows(
                session_id,
                "global_data".into(),
                r#"[{"当前详细地点":"陶艺店","经过的时间":"3小时20分","当前时间":"2026-02-03 12:20 周二"}]"#
                    .to_string(),
            )
            .unwrap(),
    )
    .unwrap();
    let row_id = inserted["rows"][0]["row_id"].as_i64().unwrap();
    let updated: serde_json::Value = serde_json::from_str(
        &core
            .memory_upsert_rows(
                session_id,
                "global_data".into(),
                format!(r#"[{{"row_id":{row_id},"当前详细地点":"图书馆"}}]"#),
            )
            .unwrap(),
    )
    .unwrap();
    assert_eq!(updated["rows"][0]["action"], "updated");
    let rows: serde_json::Value =
        serde_json::from_str(&core.memory_table_rows(session_id, "global_data".into()).unwrap())
            .unwrap();
    assert_eq!(rows["total_rows"], 1);
    assert_eq!(rows["rows"][0]["当前详细地点"], "图书馆");

    let schedule: serde_json::Value = serde_json::from_str(
        &core.set_memory_schedule(4, 5).unwrap(),
    )
    .unwrap();
    assert_eq!(schedule["auto_interval_layers"], 4);
    assert_eq!(schedule["auto_ref_layers"], 5);
    let budget: serde_json::Value =
        serde_json::from_str(&core.set_context_budget(123_456).unwrap()).unwrap();
    assert_eq!(budget["context_budget"], 123_456);

    let schedule_state: serde_json::Value =
        serde_json::from_str(&core.memory_schedule_state(session_id).unwrap()).unwrap();
    assert_eq!(schedule_state["state"], "idle");
    assert_eq!(schedule_state["auto_interval_layers"], 4);
    assert_eq!(schedule_state["auto_ref_layers"], 5);

    let deleted: serde_json::Value = serde_json::from_str(
        &core
            .memory_delete_rows(session_id, "global_data".into(), vec![row_id])
            .unwrap(),
    )
    .unwrap();
    assert_eq!(deleted["deleted"], serde_json::json!([row_id]));

    let invalid = core
        .memory_insert_rows(session_id, "global_data".into(), "not json".into())
        .unwrap_err();
    assert!(matches!(invalid, CoreError::InvalidJson));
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
