//! UniFFI bridge for the Android client. All paths are supplied by the caller
//! (the app-private files directory) so the core never guesses platform paths.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;

use crate::ai::AiService;
use crate::config;
use crate::device::{Device, DeviceKind};
use crate::events::{AiEvent, EventSink};
use crate::ffi_control::AndroidControl;
use crate::memory::MemoryWriteMode;
use crate::model_client::{self, HttpModelClient};
use crate::prompts::{BASE_ROLEPLAY_PROMPT, SHARED_CONTROL_SKILL};
use crate::settings::{self, Theme};
use crate::sync::{self, SyncResult, SyncSettings};
use crate::tools::UnavailableDevice;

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
    InvalidInput(String),
    Io,
    Ai(String),
    Sync { detail: String },
}

fn sync_error(detail: String) -> CoreError {
    CoreError::Sync { detail }
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidJson => write!(f, "配置不是有效的 JSON 对象"),
            Self::InvalidInput(message) => write!(f, "{message}"),
            Self::Io => write!(f, "读写配置失败"),
            Self::Ai(message) => write!(f, "{message}"),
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

/// 流式 AI 事件回调：Android 端实现该接口接收 `AiEvent` 的 JSON 字符串。
#[uniffi::export(foreign)]
pub trait AiEventListener: Send + Sync {
    fn on_event(&self, event_json: String);
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Error)]
pub enum SecretStoreError {
    Failed { detail: String },
}

impl fmt::Display for SecretStoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Failed { detail } => write!(f, "{detail}"),
        }
    }
}

impl std::error::Error for SecretStoreError {}

/// Android 端安全存储回调（Keystore 加密）：保存同步密码、WebDAV 应用密码、AI API Key 等。
#[uniffi::export(with_foreign)]
pub trait AndroidSecretStore: Send + Sync {
    fn get_secret(&self, data_dir: String, name: String) -> Option<String>;
    fn set_secret(
        &self,
        data_dir: String,
        name: String,
        value: Option<String>,
    ) -> Result<(), SecretStoreError>;
}

struct CallbackSecretStore {
    inner: Arc<dyn AndroidSecretStore>,
}

fn data_dir_of(config_path: &str) -> String {
    std::path::Path::new(config_path)
        .parent()
        .map(|parent| parent.to_string_lossy().into_owned())
        .unwrap_or_else(|| config_path.to_string())
}

impl crate::secrets::SecretStore for CallbackSecretStore {
    fn get_secret(&self, config_path: &str, name: &str) -> Option<String> {
        self.inner.get_secret(data_dir_of(config_path), name.to_string())
    }

    fn set_secret(
        &self,
        config_path: &str,
        name: &str,
        value: Option<&str>,
    ) -> Result<(), String> {
        self.inner
            .set_secret(
                data_dir_of(config_path),
                name.to_string(),
                value.map(str::to_owned),
            )
            .map_err(|err| match err {
                SecretStoreError::Failed { detail } => detail,
            })
    }
}

/// 注册 Android 端安全存储实现；需在读取配置或创建 AI 服务之前调用。
#[uniffi::export]
pub fn set_secret_store(store: Arc<dyn AndroidSecretStore>) {
    crate::secrets::set_platform_store(Arc::new(CallbackSecretStore { inner: store }));
}

struct CallbackEventSink {
    listener: Arc<dyn AiEventListener>,
}

impl EventSink for CallbackEventSink {
    fn emit(&self, event: AiEvent) {
        if let Ok(json) = serde_json::to_string(&event) {
            self.listener.on_event(json);
        }
    }
}

/// Android 端使用的 AI 核心对象：持有同一 `AiService` 实例，保证流式生成与停止
/// 操作共享状态。所有配置与消息以 JSON 字符串跨 FFI 传递。
#[derive(uniffi::Object)]
pub struct AiCore {
    service: AiService,
}

fn ai_error(err: String) -> CoreError {
    CoreError::Ai(err)
}

fn parse_rows_json(rows_json: &str) -> Result<Vec<Value>, CoreError> {
    serde_json::from_str::<Vec<Value>>(rows_json).map_err(|_| CoreError::InvalidJson)
}

impl AiCore {
    fn create(
        data_dir: String,
        listener: Arc<dyn AiEventListener>,
        device: Arc<dyn Device>,
    ) -> Result<Arc<Self>, CoreError> {
        let dir = PathBuf::from(&data_dir);
        std::fs::create_dir_all(&dir).map_err(|_| CoreError::Io)?;
        let service = AiService::with_deps(
            dir.join("ai.db"),
            config_file(&data_dir),
            Arc::new(HttpModelClient::new()),
            Arc::new(CallbackEventSink { listener }),
            device,
        )
        .map_err(ai_error)?;
        Ok(Arc::new(Self { service }))
    }
}

#[uniffi::export]
impl AiCore {
    #[uniffi::constructor]
    pub fn new(
        data_dir: String,
        listener: Arc<dyn AiEventListener>,
    ) -> Result<Arc<Self>, CoreError> {
        Self::create(data_dir, listener, Arc::new(UnavailableDevice))
    }

    /// 与 [`AiCore::new`] 相同，但把 Android 设备控制接入内置 AI 工具层，
    /// 使主对话的 vibrate/wave/stop/get_status 直接操作同一台已连接设备。
    #[uniffi::constructor]
    pub fn new_with_control(
        data_dir: String,
        listener: Arc<dyn AiEventListener>,
        control: Arc<AndroidControl>,
    ) -> Result<Arc<Self>, CoreError> {
        Self::create(data_dir, listener, control)
    }

    pub fn get_state_json(&self) -> Result<String, CoreError> {
        self.service
            .get_state()
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn save_provider(
        &self,
        id: Option<i64>,
        name: String,
        base_url: String,
        api_key: String,
        models: Vec<String>,
    ) -> Result<String, CoreError> {
        self.service
            .save_provider_with_models(id, &name, &base_url, &api_key, &models)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn delete_provider(&self, id: i64) -> Result<String, CoreError> {
        self.service
            .delete_provider(id)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn remove_model(&self, id: i64) -> Result<String, CoreError> {
        self.service
            .remove_model(id)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn set_roles_json(&self, roles_json: String) -> Result<String, CoreError> {
        let roles: Value = serde_json::from_str(&roles_json).map_err(|_| CoreError::InvalidJson)?;
        if !roles.is_object() {
            return Err(CoreError::InvalidJson);
        }
        self.service
            .set_roles(&roles)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn set_reasoning_effort(&self, effort: String) -> Result<String, CoreError> {
        self.service
            .set_reasoning_effort(&effort)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    /// 使用「辅助写卡」角色配置的模型与思考强度生成或润色卡片。
    pub fn assist_write(
        &self,
        kind: String,
        name: String,
        content: String,
        request: String,
    ) -> Result<String, CoreError> {
        self.service
            .assist_write(&kind, &name, &content, &request)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn create_persona(
        &self,
        name: String,
        content: String,
        opening: String,
    ) -> Result<String, CoreError> {
        self.service
            .create_persona_with_opening(&name, &content, &opening)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn update_persona(
        &self,
        id: i64,
        name: String,
        content: String,
        opening: String,
    ) -> Result<String, CoreError> {
        self.service
            .update_persona_with_opening(id, &name, &content, &opening)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn delete_persona(&self, id: i64) -> Result<String, CoreError> {
        self.service
            .delete_persona(id)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn create_worldbook(&self, name: String, content: String) -> Result<String, CoreError> {
        self.service
            .create_worldbook(&name, &content)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn update_worldbook(
        &self,
        id: i64,
        name: String,
        content: String,
    ) -> Result<String, CoreError> {
        self.service
            .update_worldbook(id, &name, &content)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn delete_worldbook(&self, id: i64) -> Result<String, CoreError> {
        self.service
            .delete_worldbook(id)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn create_user_card(&self, name: String, content: String) -> Result<String, CoreError> {
        self.service
            .create_user_card(&name, &content)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn update_user_card(
        &self,
        id: i64,
        name: String,
        content: String,
    ) -> Result<String, CoreError> {
        self.service
            .update_user_card(id, &name, &content)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn delete_user_card(&self, id: i64) -> Result<String, CoreError> {
        self.service
            .delete_user_card(id)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn create_session(
        &self,
        name: Option<String>,
        persona_id: i64,
        worldbook_id: Option<i64>,
        user_card_id: Option<i64>,
    ) -> Result<String, CoreError> {
        self.service
            .create_session(name.as_deref(), persona_id, worldbook_id, user_card_id)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn rename_session(&self, id: i64, name: String) -> Result<String, CoreError> {
        self.service
            .rename_session(id, &name)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn delete_session(&self, id: i64) -> Result<String, CoreError> {
        self.service
            .delete_session(id)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn messages_json(&self, session_id: i64) -> Result<String, CoreError> {
        self.service
            .messages(session_id)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn send_message(
        &self,
        session_id: i64,
        text: String,
        request_id: String,
    ) -> Result<String, CoreError> {
        self.service
            .send_message(session_id, &text, &request_id)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn regenerate_last(
        &self,
        session_id: i64,
        request_id: String,
    ) -> Result<String, CoreError> {
        self.service
            .regenerate_last(session_id, &request_id)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn stop_generation(&self, session_id: i64) -> Result<String, CoreError> {
        self.service
            .stop_generation(session_id)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn set_memory_schedule(
        &self,
        auto_interval_layers: i64,
        auto_ref_layers: i64,
    ) -> Result<String, CoreError> {
        self.service
            .set_memory_schedule(auto_interval_layers, auto_ref_layers)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn set_context_budget(&self, budget: i64) -> Result<String, CoreError> {
        self.service
            .set_context_budget(budget)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn memory_list_tables(&self, session_id: i64) -> Result<String, CoreError> {
        self.service
            .memory_list_tables(session_id)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn memory_describe_table(
        &self,
        session_id: i64,
        table_id: String,
    ) -> Result<String, CoreError> {
        self.service
            .memory_describe_table(session_id, &table_id)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn memory_table_rows(
        &self,
        session_id: i64,
        table_id: String,
    ) -> Result<String, CoreError> {
        self.service
            .memory_table_rows(session_id, &table_id)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn memory_upsert_rows(
        &self,
        session_id: i64,
        table_id: String,
        rows_json: String,
    ) -> Result<String, CoreError> {
        let rows = parse_rows_json(&rows_json)?;
        self.service
            .memory_upsert_rows(session_id, &table_id, &rows, MemoryWriteMode::User)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn memory_insert_rows(
        &self,
        session_id: i64,
        table_id: String,
        rows_json: String,
    ) -> Result<String, CoreError> {
        let rows = parse_rows_json(&rows_json)?;
        self.service
            .memory_insert_rows(session_id, &table_id, &rows, MemoryWriteMode::User)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn memory_delete_rows(
        &self,
        session_id: i64,
        table_id: String,
        row_ids: Vec<i64>,
    ) -> Result<String, CoreError> {
        self.service
            .memory_delete_rows(session_id, &table_id, &row_ids, MemoryWriteMode::User)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn memory_set_injection_mode(
        &self,
        session_id: i64,
        table_id: String,
        mode: String,
    ) -> Result<String, CoreError> {
        self.service
            .memory_set_injection_mode(session_id, &table_id, &mode)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn memory_schedule_state(&self, session_id: i64) -> Result<String, CoreError> {
        self.service
            .memory_schedule_state(session_id)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn update_memory_now(
        &self,
        session_id: i64,
        request_id: String,
    ) -> Result<String, CoreError> {
        self.service
            .update_memory_now(session_id, &request_id)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn skip_pending_memory_update(&self, session_id: i64) -> Result<String, CoreError> {
        self.service
            .skip_pending_memory_update(session_id)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }

    pub fn retry_memory_update(
        &self,
        session_id: i64,
        request_id: String,
    ) -> Result<String, CoreError> {
        self.service
            .retry_memory_update(session_id, &request_id)
            .map(|value| value.to_string())
            .map_err(ai_error)
    }
}

/// 从 OpenAI 兼容供应商获取模型列表。
#[uniffi::export]
pub fn fetch_models(base_url: String, api_key: String) -> Result<Vec<String>, CoreError> {
    model_client::fetch_models(&base_url, &api_key).map_err(ai_error)
}

/// 某类设备的设备控制规则（Skill）及其内置默认值。
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct DeviceSkillSetting {
    pub kind: String,
    pub name: String,
    pub skill: String,
    pub default_skill: String,
    pub active: bool,
}

/// 设置页展示的 Skill 与系统提示词内容及内置默认值。
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct PromptSettings {
    pub shared_skill: String,
    pub skill: String,
    pub system_prompt: String,
    pub default_shared_skill: String,
    pub default_skill: String,
    pub default_system_prompt: String,
    pub min_vibrate_level: i64,
    pub min_vibrate_seconds: f64,
    pub heartbeat_level: i64,
    pub active_device_kind: String,
    pub device_skills: Vec<DeviceSkillSetting>,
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

/// 以本地为准上传到 WebDAV。
#[uniffi::export]
pub fn sync_upload(data_dir: String, sync_password: String) -> Result<SyncResult, CoreError> {
    let report =
        sync::sync_upload(&PathBuf::from(&data_dir), &sync_password).map_err(sync_error)?;
    Ok(report.into_result())
}

/// 以远端为准下载到本地。
#[uniffi::export]
pub fn sync_download(data_dir: String, sync_password: String) -> Result<SyncResult, CoreError> {
    let report =
        sync::sync_download(&PathBuf::from(&data_dir), &sync_password).map_err(sync_error)?;
    Ok(report.into_result())
}

/// 读取当前生效的 Skill 与系统提示词，以及内置默认值。
#[uniffi::export]
pub fn read_prompt_settings(data_dir: String) -> PromptSettings {
    let path = config_file(&data_dir);
    let active_kind = config::read_device_kind(&path);
    let device_skills = DeviceKind::all()
        .iter()
        .map(|kind| DeviceSkillSetting {
            kind: kind.as_str().to_string(),
            name: kind.label().to_string(),
            skill: config::read_device_skill(&path, *kind),
            default_skill: kind.default_skill().to_string(),
            active: *kind == active_kind,
        })
        .collect();
    PromptSettings {
        shared_skill: config::read_shared_skill(&path),
        skill: config::read_device_skill(&path, active_kind),
        system_prompt: config::read_system_prompt(&path),
        default_shared_skill: SHARED_CONTROL_SKILL.to_string(),
        default_skill: active_kind.default_skill().to_string(),
        default_system_prompt: BASE_ROLEPLAY_PROMPT.to_string(),
        min_vibrate_level: config::read_min_vibrate_level(&path),
        min_vibrate_seconds: config::read_min_vibrate_seconds(&path),
        heartbeat_level: config::read_heartbeat_level(&path),
        active_device_kind: active_kind.as_str().to_string(),
        device_skills,
    }
}

/// 保存最小震动等级与最小时长。
#[uniffi::export]
pub fn save_control_limits(
    data_dir: String,
    min_level: i64,
    min_seconds: f64,
    heartbeat_level: i64,
) -> Result<(), CoreError> {
    config::write_control_limits(
        &config_file(&data_dir),
        min_level,
        min_seconds,
        heartbeat_level,
    )
    .map_err(CoreError::InvalidInput)
}

/// 保存共享控制规则与当前设备的控制规则；空字符串表示恢复默认（同步删除标记）。
#[uniffi::export]
pub fn save_skill(
    data_dir: String,
    shared_skill: String,
    skill: String,
) -> Result<(), CoreError> {
    let path = config_file(&data_dir);
    let patch = serde_json::json!({
        "ai": {
            "shared_skill": shared_skill.trim(),
        }
    });
    settings::update_config(&path, &patch).map_err(sync_error)?;
    let kind = config::read_device_kind(&path);
    config::write_device_skill(&path, kind, &skill).map_err(CoreError::InvalidInput)
}

#[uniffi::export]
pub fn save_shared_skill(data_dir: String, shared_skill: String) -> Result<(), CoreError> {
    let patch = serde_json::json!({ "ai": { "shared_skill": shared_skill.trim() } });
    settings::update_config(&config_file(&data_dir), &patch).map_err(sync_error)
}

#[uniffi::export]
pub fn save_device_skill(
    data_dir: String,
    kind: String,
    skill: String,
) -> Result<(), CoreError> {
    let kind = DeviceKind::parse(&kind).map_err(CoreError::InvalidInput)?;
    config::write_device_skill(&config_file(&data_dir), kind, &skill)
        .map_err(CoreError::InvalidInput)
}

#[uniffi::export]
pub fn reset_shared_skill(data_dir: String) -> Result<(), CoreError> {
    let patch = serde_json::json!({ "ai": { "shared_skill": "" } });
    settings::update_config(&config_file(&data_dir), &patch).map_err(sync_error)
}

#[uniffi::export]
pub fn reset_device_skill(data_dir: String, kind: String) -> Result<(), CoreError> {
    let kind = DeviceKind::parse(&kind).map_err(CoreError::InvalidInput)?;
    config::write_device_skill(&config_file(&data_dir), kind, "")
        .map_err(CoreError::InvalidInput)
}

/// 保存系统提示词；空字符串表示恢复默认（同步删除标记）。
#[uniffi::export]
pub fn save_system_prompt(data_dir: String, system_prompt: String) -> Result<(), CoreError> {
    let patch = serde_json::json!({ "ai": { "system_prompt": system_prompt.trim() } });
    settings::update_config(&config_file(&data_dir), &patch).map_err(sync_error)
}
