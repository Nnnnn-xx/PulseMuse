//! WebDAV 同步基础：设置、连接测试、加密同步文件、双向同步、冲突副本与删除传播。
//! 同步密码只由调用方传入，不写入配置或同步文件。

pub mod crypto;
mod engine;
mod session;
pub mod webdav;

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::secrets;
use crate::settings::{load_config, update_config};

pub use engine::{sync_with_client, sync_with_client_mode, SyncMode, SyncReport};

const APP_PASSWORD_SECRET: &str = "sync_app_password";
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

/// WebDAV 配置：`app_password` 不落盘到 `config.json`，读写时走平台安全存储。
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

/// 读取同步设置；旧版明文 `app_password` 会被迁移到安全存储并从配置中清空。
pub fn read_sync_settings(config_path: &Path) -> SyncSettings {
    let cfg = load_config(config_path);
    let mut settings: SyncSettings = cfg
        .get("sync")
        .cloned()
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default();
    let legacy = settings.app_password.trim().to_string().to_string();
    if !legacy.is_empty() {
        if secrets::get(config_path, APP_PASSWORD_SECRET).is_none() {
            let _ = secrets::set(config_path, APP_PASSWORD_SECRET, Some(&legacy));
        }
        // 安全存储写入成功后才清掉旧明文，避免失败时丢密码。
        if secrets::get(config_path, APP_PASSWORD_SECRET).is_some() {
            let _ = update_config(
                config_path,
                &json!({ "sync": { "app_password": "" } }),
            );
        }
    }
    settings.app_password = secrets::get(config_path, APP_PASSWORD_SECRET).unwrap_or_default();
    settings
}

/// 保存同步设置：`app_password` 写入平台安全存储，`config.json` 只保留非敏感字段。
pub fn write_sync_settings(config_path: &Path, settings: &SyncSettings) -> Result<(), String> {
    let mut value =
        serde_json::to_value(settings).map_err(|e| format!("序列化同步设置失败：{e}"))?;
    if let Some(object) = value.as_object_mut() {
        object.insert("app_password".into(), json!(""));
    }
    secrets::set(config_path, APP_PASSWORD_SECRET, Some(&settings.app_password))?;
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
