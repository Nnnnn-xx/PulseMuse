//! UniFFI bridge for the Android client. All paths are supplied by the caller
//! (the app-private files directory) so the core never guesses platform paths.

use std::fmt;
use std::path::PathBuf;

use serde_json::Value;

use crate::config;
use crate::prompts::{BASE_ROLEPLAY_PROMPT, DEFAULT_SKILL, SHARED_CONTROL_SKILL};
use crate::settings::{self, Theme};
use crate::sync::{self, SyncResult, SyncSettings};

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum AppTheme {
    Light,
    Dark,
    System,
}

impl AppTheme {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            "system" => Some(Self::System),
            _ => None,
        }
    }

    fn from_theme(theme: Theme) -> Self {
        match theme {
            Theme::Light => Self::Light,
            Theme::Dark => Self::Dark,
            Theme::System => Self::System,
        }
    }

    fn to_theme(self) -> Theme {
        match self {
            Self::Light => Theme::Light,
            Self::Dark => Theme::Dark,
            Self::System => Theme::System,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Error)]
pub enum CoreError {
    InvalidJson,
    Io,
    Sync { detail: String },
}

fn sync_error(detail: String) -> CoreError {
    CoreError::Sync { detail }
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidJson => write!(f, "配置不是有效的 JSON 对象"),
            Self::Io => write!(f, "读写配置失败"),
            Self::Sync { detail } => write!(f, "{detail}"),
        }
    }
}

impl std::error::Error for CoreError {}

fn config_file(data_dir: &str) -> PathBuf {
    PathBuf::from(data_dir).join("config.json")
}

/// Core crate version, used by the Android shell to prove the bridge is live.
#[uniffi::export]
pub fn core_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Absolute path of `config.json` inside the supplied app-private data directory.
#[uniffi::export]
pub fn config_path(data_dir: String) -> String {
    config_file(&data_dir).to_string_lossy().into_owned()
}

/// Load `config.json` as a JSON object string; missing or invalid files yield `{}`.
#[uniffi::export]
pub fn load_config_json(data_dir: String) -> String {
    let value = settings::load_config(&config_file(&data_dir));
    if value.is_object() {
        value.to_string()
    } else {
        "{}".to_string()
    }
}

/// Recursively merge a JSON object patch into `config.json`.
#[uniffi::export]
pub fn update_config_json(data_dir: String, patch_json: String) -> Result<(), CoreError> {
    let patch: Value = serde_json::from_str(&patch_json).map_err(|_| CoreError::InvalidJson)?;
    if !patch.is_object() {
        return Err(CoreError::InvalidJson);
    }
    settings::update_config(&config_file(&data_dir), &patch).map_err(|_| CoreError::Io)
}

/// Read the persisted interface theme; defaults to following the system.
#[uniffi::export]
pub fn read_theme(data_dir: String) -> AppTheme {
    AppTheme::from_theme(settings::read_theme(&config_file(&data_dir)))
}

/// Persist the interface theme into `config.json`.
#[uniffi::export]
pub fn set_theme(data_dir: String, theme: AppTheme) -> Result<(), CoreError> {
    settings::set_theme(&config_file(&data_dir), theme.to_theme()).map_err(|_| CoreError::Io)
}

/// 设置页展示的 Skill 与系统提示词内容及内置默认值。
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct PromptSettings {
    pub shared_skill: String,
    pub skill: String,
    pub system_prompt: String,
    pub default_shared_skill: String,
    pub default_skill: String,
    pub default_system_prompt: String,
}

/// 读取 WebDAV 同步设置（不含同步密码）。
#[uniffi::export]
pub fn read_sync_settings(data_dir: String) -> SyncSettings {
    sync::read_sync_settings(&config_file(&data_dir))
}

/// 保存 WebDAV 同步设置；同步密码由 Android 安全存储单独保存。
#[uniffi::export]
pub fn save_sync_settings(data_dir: String, settings: SyncSettings) -> Result<(), CoreError> {
    sync::write_sync_settings(&config_file(&data_dir), &settings).map_err(sync_error)
}

/// 测试 WebDAV 地址与凭据。
#[uniffi::export]
pub fn test_webdav_connection(
    url: String,
    username: String,
    app_password: String,
) -> Result<String, CoreError> {
    sync::test_connection(&url, &username, &app_password).map_err(sync_error)
}

/// 使用配置中的 WebDAV 设置与传入的同步密码执行一次同步。
#[uniffi::export]
pub fn sync_now(data_dir: String, sync_password: String) -> Result<SyncResult, CoreError> {
    let report =
        sync::sync_now(&PathBuf::from(&data_dir), &sync_password).map_err(sync_error)?;
    Ok(report.into_result())
}

/// 读取当前生效的 Skill 与系统提示词，以及内置默认值。
#[uniffi::export]
pub fn read_prompt_settings(data_dir: String) -> PromptSettings {
    let path = config_file(&data_dir);
    PromptSettings {
        shared_skill: config::read_shared_skill(&path),
        skill: config::read_skill(&path),
        system_prompt: config::read_system_prompt(&path),
        default_shared_skill: SHARED_CONTROL_SKILL.to_string(),
        default_skill: DEFAULT_SKILL.to_string(),
        default_system_prompt: BASE_ROLEPLAY_PROMPT.to_string(),
    }
}

/// 保存共享控制规则与设备控制规则；两者都为空表示恢复默认（同步删除标记）。
#[uniffi::export]
pub fn save_skill(
    data_dir: String,
    shared_skill: String,
    skill: String,
) -> Result<(), CoreError> {
    let patch = serde_json::json!({
        "ai": {
            "shared_skill": shared_skill.trim(),
            "skill": skill.trim(),
        }
    });
    settings::update_config(&config_file(&data_dir), &patch).map_err(sync_error)
}

/// 保存系统提示词；空字符串表示恢复默认（同步删除标记）。
#[uniffi::export]
pub fn save_system_prompt(data_dir: String, system_prompt: String) -> Result<(), CoreError> {
    let patch = serde_json::json!({ "ai": { "system_prompt": system_prompt.trim() } });
    settings::update_config(&config_file(&data_dir), &patch).map_err(sync_error)
}
