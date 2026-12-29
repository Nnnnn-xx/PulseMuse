//! UniFFI bridge for the Android client. All paths are supplied by the caller
//! (the app-private files directory) so the core never guesses platform paths.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;

use crate::ai::AiService;
use crate::events::{AiEvent, EventSink};
use crate::model_client::{self, HttpModelClient};
use crate::settings::{self, Theme};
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
    Io,
    Ai(String),
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidJson => write!(f, "配置不是有效的 JSON 对象"),
            Self::Io => write!(f, "读写配置失败"),
            Self::Ai(message) => write!(f, "{message}"),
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

#[uniffi::export]
impl AiCore {
    #[uniffi::constructor]
    pub fn new(
        data_dir: String,
        listener: Arc<dyn AiEventListener>,
    ) -> Result<Arc<Self>, CoreError> {
        let dir = PathBuf::from(&data_dir);
        std::fs::create_dir_all(&dir).map_err(|_| CoreError::Io)?;
        let service = AiService::with_deps(
            dir.join("ai.db"),
            config_file(&data_dir),
            Arc::new(HttpModelClient::new()),
            Arc::new(CallbackEventSink { listener }),
            Arc::new(UnavailableDevice),
        )
        .map_err(ai_error)?;
        Ok(Arc::new(Self { service }))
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
}

/// 从 OpenAI 兼容供应商获取模型列表。
#[uniffi::export]
pub fn fetch_models(base_url: String, api_key: String) -> Result<Vec<String>, CoreError> {
    model_client::fetch_models(&base_url, &api_key).map_err(ai_error)
}
