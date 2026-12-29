//! WebDAV 同步基础：设置、连接测试、加密同步文件、双向同步、冲突副本与删除传播。
//! 同步密码只由调用方传入，不写入配置或同步文件。

pub mod crypto;
mod engine;
mod session;
pub mod webdav;

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::settings::{load_config, update_config};

pub use engine::{sync_with_client, sync_with_client_mode, SyncMode, SyncReport};
pub use webdav::{HttpWebDavClient, WebDav};

fn default_true() -> bool {
    true
}

/// 可单独勾选的同步项。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct SyncItems {
    #[serde(default = "default_true")]
    pub skill: bool,
    #[serde(default = "default_true")]
    pub system_prompt: bool,
    #[serde(default)]
    pub personas: bool,
    #[serde(default)]
    pub worldbooks: bool,
    #[serde(default)]
    pub user_cards: bool,
    #[serde(default)]
    pub sessions: bool,
    #[serde(default)]
    pub model_config: bool,
}

impl Default for SyncItems {
    fn default() -> Self {
        Self {
            skill: true,
            system_prompt: true,
            personas: false,
            worldbooks: false,
            user_cards: false,
            sessions: false,
            model_config: false,
        }
    }
}

/// WebDAV 配置（不含同步密码；同步密码由 Android 安全存储保存）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct SyncSettings {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub app_password: String,
    #[serde(default)]
    pub items: SyncItems,
}

/// 一次同步的结果摘要，供设置页展示。
#[derive(Clone, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct SyncResult {
    pub pushed: Vec<String>,
    pub pulled: Vec<String>,
    pub conflicts: Vec<String>,
    pub deleted_local: Vec<String>,
    pub deleted_remote: Vec<String>,
    pub message: String,
}

/// 读取 `config.json` 中的同步设置；缺失字段使用默认值。
pub fn read_sync_settings(config_path: &Path) -> SyncSettings {
    let cfg = load_config(config_path);
    cfg.get("sync")
        .cloned()
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default()
}

/// 保存同步设置到 `config.json`；不会写入同步密码。
pub fn write_sync_settings(config_path: &Path, settings: &SyncSettings) -> Result<(), String> {
    let value = serde_json::to_value(settings).map_err(|e| format!("序列化同步设置失败：{e}"))?;
    update_config(config_path, &json!({ "sync": value }))
}

/// 测试 WebDAV 地址与凭据。
pub fn test_connection(url: &str, username: &str, app_password: &str) -> Result<String, String> {
    let client = HttpWebDavClient::new(url, username, app_password)?;
    client.test_connection()?;
    Ok("连接成功".to_string())
}

/// 使用 `config.json` 中的同步设置执行一次同步。
pub fn sync_now(data_dir: &Path, password: &str) -> Result<SyncReport, String> {
    sync_mode(data_dir, password, SyncMode::Merge)
}

/// 以本地为准上传到 WebDAV。
pub fn sync_upload(data_dir: &Path, password: &str) -> Result<SyncReport, String> {
    sync_mode(data_dir, password, SyncMode::Upload)
}

/// 以远端为准下载到本地。
pub fn sync_download(data_dir: &Path, password: &str) -> Result<SyncReport, String> {
    sync_mode(data_dir, password, SyncMode::Download)
}

fn sync_mode(data_dir: &Path, password: &str, mode: SyncMode) -> Result<SyncReport, String> {
    let config_path = data_dir.join("config.json");
    let settings = read_sync_settings(&config_path);
    if settings.url.trim().is_empty() {
        return Err("请先配置 WebDAV 地址".to_string());
    }
    if password.trim().is_empty() {
        return Err("请先设置同步密码".to_string());
    }
    let client = HttpWebDavClient::new(&settings.url, &settings.username, &settings.app_password)?;
    sync_with_client_mode(data_dir, &config_path, password, &client, &settings, mode)
}
