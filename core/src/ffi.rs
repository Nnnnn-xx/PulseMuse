//! UniFFI bridge for the Android client. All paths are supplied by the caller
//! (the app-private files directory) so the core never guesses platform paths.

use std::fmt;
use std::path::PathBuf;

use serde_json::Value;

use crate::settings::{self, Theme};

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
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidJson => write!(f, "配置不是有效的 JSON 对象"),
            Self::Io => write!(f, "读写配置失败"),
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
