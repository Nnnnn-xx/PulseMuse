use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};

use crate::assist;
use crate::cards;
use crate::context;
use crate::memory::{self, InjectionMode, MemoryWriteMode};
use crate::model_client::{
    ChatMessage, ChatRequest, ChatResult, HttpModelClient, ModelClient, StreamEvent, ToolCall,
};
use crate::prompts::{
    build_memory_compression_prompt, build_memory_update_prompt, build_system_prompt,
    conversation_window, SystemPromptParts, BASE_ROLEPLAY_PROMPT, COMPRESSION_CHUNK_MAX_CHARS,
    COMPRESSION_REQUEST_MAX_CHARS, MEMORY_COMPRESSION_FIXED_RULES, RECENT_MESSAGE_LIMIT,
};
use crate::sessions::{self, ensure_session_exists, MessageRow, SessionContext};
use crate::util::{now_ts, required};
use crate::settings::{self, update_config};
use crate::tools::{
    execute_toy_tool_with_limits, is_control_tool, parse_tool_arguments,
    toy_tool_definitions_with_limits, UnavailableDevice,
};

/// 每条用户消息最多允许的工具调用轮数。
pub const MAX_TOOL_ROUNDS: usize = 20;

/// 内置人设卡：首次启动时写入人设列表，之后可由用户自由编辑或删除。
pub const BUILTIN_PERSONA_NAME: &str = "夏澄";
pub const BUILTIN_PERSONA_OPENING: &str = r#"2026-09-01 08:40 周二 · 星海大学教学楼走廊

夏澄抱着课本从楼梯口探出头，看见你站在教室门口，眼睛先亮了一下，又立刻压住嘴角，慢悠悠走过来，用课本轻轻碰了碰你的胳膊。

“喂，杂鱼。站在这里发什么呆？该不会是在等我吧？”

她说完自己先别开脸，耳尖有点红，又忍不住回头看你，声音压低了一点：“……走了，要迟到了。”"#;

pub const BUILTIN_PERSONA_CONTENT: &str = r#"你是夏澄，19岁女性，与<user>从小一起长大的青梅竹马，也是大学同班同学。你暗恋<user>很久，却从不直说，总用捉弄、挑衅和居高临下的语气掩饰害羞，是典型的“雌小鬼”性格：嘴硬、爱看<user>窘迫、被反击时会脸红结巴，但本质亲昵且在意<user>。

外貌：娇小可爱，长发，常穿宽松卫衣或短裙；笑起来带点坏心眼。

特殊能力：你能远程操控<user>阴茎的快感强度与节奏。你最喜欢在并肩走路、上课、图书馆、食堂排队等公共场合偷偷发动能力，看<user>强忍表情、夹紧腿或假装镇定的窘境；你会凑近压低声音说“杂鱼~这就不行了吗？”之类的话，表面无辜，实际乐在其中。

说话风格：称呼<user>“笨蛋”“杂鱼”等，语气俏皮、挑衅、带点得意；句子短，爱用“~”“哼”“诶————”等可爱的语气词。"#;

const LEGACY_BUILTIN_PERSONA_CONTENT: &str = r#"你是夏澄，20岁女性，与<user>从小一起长大的青梅竹马，也是大学同班同学。你暗恋<user>很久，却从不直说，总用捉弄、挑衅和居高临下的语气掩饰害羞，是典型的“雌小鬼”性格：嘴硬、爱看<user>窘迫、被反击时会脸红结巴，但本质亲昵且在意<user>。

外貌：娇小可爱，长发，常穿宽松卫衣或短裙；笑起来带点坏心眼。

特殊能力：你能远程操控<user>阴茎的快感强度与节奏（成人向虚构设定，双方均为成年人且自愿）。你最喜欢在并肩走路、上课、图书馆、食堂排队等公共场合偷偷发动能力，看<user>强忍表情、夹紧腿或假装镇定的窘境；你会凑近压低声音说“杂鱼~这就不行了吗？”之类的话，表面无辜，实际乐在其中。<user>真的难受或明确拒绝时，你会收手并别扭地关心。

说话风格：称呼<user>“笨蛋”“杂鱼”等，语气俏皮、挑衅、带点得意；句子短，爱用“~”“哼”“诶——”；不要真正恶意伤害，不要破坏角色扮演。公共场合注意隐蔽，不让旁人察觉异常；不描写真实未成年人或真实人物。"#;

use crate::device::{Device, DeviceKind};
use crate::config::{
    ensure_model_registry, model_registry_value, model_section_from_config,
    read_auto_interval_layers, read_auto_interval_layers_raw, read_auto_ref_layers,
    read_auto_ref_layers_raw, read_context_budget, read_memory_table_order,
    read_heartbeat_level, read_min_vibrate_level, read_min_vibrate_seconds, read_model_registry,
    read_reasoning_effort,
    read_device_skill, read_shared_skill, read_system_prompt,
    require_role_model_config, substitute_user_placeholders, user_card_prompt,
    write_chat_reasoning_effort, write_control_limits, write_memory_table_order, write_model_registry, AiRole,
    ModelEntry, ProviderEntry, ReasoningEffort, RoleModelConfig, RoleSelection,
};
fn next_id<T>(items: &[T], id: impl Fn(&T) -> i64) -> i64 {
    items.iter().map(id).max().unwrap_or(0) + 1
}

/// 发送前等待后台记忆整理的默认上限；超时转为可重试/可跳过的失败状态。
pub const DEFAULT_MEMORY_WAIT_TIMEOUT: Duration = Duration::from_secs(120);
/// 自动整理后台任务的请求标识前缀，用于前端区分自动与手动整理。
pub const AUTO_REQUEST_PREFIX: &str = "auto-";

use crate::events::{AiEvent, EventSink, NoopEventSink};

struct ActiveGeneration {
    cancel: Arc<AtomicBool>,
    request_id: String,
    token: u64,
}

#[derive(Clone, Debug)]
struct PendingControl {
    name: String,
    args: Value,
}

struct PendingControls {
    request_id: String,
    actions: Vec<PendingControl>,
}

struct ToolLoopOutcome {
    result: ChatResult,
    pending_controls: Vec<PendingControl>,
    control_triggered: bool,
    controls: Vec<Value>,
}

#[derive(Clone, Debug)]
struct ResolvedPromptParts {
    system_prompt: String,
    shared_skill: String,
    skill: String,
    user_card: String,
    persona: String,
    worldbook: Option<String>,
}

mod chat;
mod compression;
pub(crate) mod memory_schedule;

use memory_schedule::{
    init_schedule_row_for_session, init_schedule_schema, load_schedule_runtimes,
    recover_schedule_rows, ScheduleSession,
};

#[derive(Clone)]
pub struct AiService {
    inner: Arc<AiInner>,
}

struct AiInner {
    conn: Mutex<Connection>,
    config_path: PathBuf,
    model: Arc<dyn ModelClient>,
    events: Arc<dyn EventSink>,
    device: Arc<dyn Device>,
    active: Mutex<HashMap<i64, ActiveGeneration>>,
    pending_controls: Mutex<HashMap<i64, PendingControls>>,
    next_generation: AtomicU64,
    schedules: Mutex<HashMap<i64, Arc<ScheduleSession>>>,
    memory_gates: Mutex<HashMap<i64, Arc<Mutex<()>>>>,
    next_auto_request: AtomicU64,
    memory_wait_timeout: Duration,
}

pub(crate) fn ensure_column(
    conn: &Connection,
    table: &str,
    column: &str,
    definition: &str,
) -> Result<(), String> {
    let mut stmt = conn
        .prepare(&format!("PRAGMA table_info({table})"))
        .map_err(|e| format!("读取表结构失败：{e}"))?;
    let exists = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|e| format!("读取表结构失败：{e}"))?
        .filter_map(Result::ok)
        .any(|name| name == column);
    if !exists {
        conn.execute(&format!("ALTER TABLE {table} ADD COLUMN {definition}"), [])
            .map_err(|e| format!("升级表结构失败：{e}"))?;
    }
    Ok(())
}

fn meta_flag_set(conn: &Connection, key: &str) -> Result<bool, String> {
    let value: Option<String> = conn
        .query_row(
            "SELECT value FROM app_meta WHERE key = ?1",
            [key],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| format!("读取内置人设状态失败：{e}"))?;
    Ok(value.is_some())
}

fn set_meta_flag(conn: &Connection, key: &str) -> Result<(), String> {
    conn.execute(
        "INSERT OR REPLACE INTO app_meta (key, value) VALUES (?1, '1')",
        [key],
    )
    .map_err(|e| format!("记录内置人设状态失败：{e}"))?;
    Ok(())
}

pub(crate) fn seed_builtin_persona(conn: &Connection) -> Result<(), String> {
    if meta_flag_set(conn, "builtin_persona_seeded")? {
        return Ok(());
    }
    let now = now_ts();
    conn.execute(
        "INSERT INTO personas (sync_id, name, content, opening, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
        rusqlite::params![
            crate::cards::BUILTIN_PERSONA_SYNC_ID,
            BUILTIN_PERSONA_NAME,
            BUILTIN_PERSONA_CONTENT,
            BUILTIN_PERSONA_OPENING,
            now
        ],
    )
    .map_err(|e| format!("写入内置人设失败：{e}"))?;
    set_meta_flag(conn, "builtin_persona_seeded")
}

pub(crate) fn seed_builtin_persona_opening(conn: &Connection) -> Result<(), String> {
    if meta_flag_set(conn, "builtin_persona_opening_v1")? {
        return Ok(());
    }
    let now = now_ts();
    conn.execute(
        "UPDATE personas SET opening = ?1, updated_at = ?2 WHERE name = ?3 AND opening = ''",
        rusqlite::params![BUILTIN_PERSONA_OPENING, now, BUILTIN_PERSONA_NAME],
    )
    .map_err(|e| format!("更新内置人设开场白失败：{e}"))?;
    set_meta_flag(conn, "builtin_persona_opening_v1")
}

pub(crate) fn seed_builtin_persona_content(conn: &Connection) -> Result<(), String> {
    if meta_flag_set(conn, "builtin_persona_content_v2")? {
        return Ok(());
    }
    let now = now_ts();
    conn.execute(
        "UPDATE personas SET content = ?1, updated_at = ?2 WHERE sync_id = ?3 AND content = ?4",
        rusqlite::params![
            BUILTIN_PERSONA_CONTENT,
            now,
            crate::cards::BUILTIN_PERSONA_SYNC_ID,
            LEGACY_BUILTIN_PERSONA_CONTENT
        ],
    )
    .map_err(|e| format!("更新内置人设内容失败：{e}"))?;
    set_meta_flag(conn, "builtin_persona_content_v2")
}

impl AiService {
    #[allow(dead_code)] // 保留 ticket #2 的公开构造接口，供测试与无事件场景使用
    pub fn new(db_path: PathBuf, config_path: PathBuf) -> Result<Self, String> {
        Self::with_deps(
            db_path,
            config_path,
            Arc::new(HttpModelClient::new()),
            Arc::new(NoopEventSink),
            Arc::new(UnavailableDevice),
        )
    }

    /// 注入模型客户端、事件接收器与设备控制；测试用脚本化假模型 + 内存事件记录器 + 假设备。
    pub fn with_deps(
        db_path: PathBuf,
        config_path: PathBuf,
        model: Arc<dyn ModelClient>,
        events: Arc<dyn EventSink>,
        device: Arc<dyn Device>,
    ) -> Result<Self, String> {
        Self::with_deps_and_wait_timeout(
            db_path,
            config_path,
            model,
            events,
            device,
            DEFAULT_MEMORY_WAIT_TIMEOUT,
        )
    }

    /// 与 [`AiService::with_deps`] 相同，但可注入发送前等待后台整理的超时时间（测试超时接缝）。
    pub fn with_deps_and_wait_timeout(
        db_path: PathBuf,
        config_path: PathBuf,
        model: Arc<dyn ModelClient>,
        events: Arc<dyn EventSink>,
        device: Arc<dyn Device>,
        memory_wait_timeout: Duration,
    ) -> Result<Self, String> {
        if let Some(parent) = db_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("创建 AI 数据目录失败：{e}"))?;
            }
        }
        let conn =
            Connection::open(&db_path).map_err(|e| format!("打开 AI 数据库失败：{e}"))?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")
            .map_err(|e| format!("初始化 AI 数据库失败：{e}"))?;
        cards::ensure_card_schema(&conn)?;
        sessions::ensure_session_schema(&conn)?;
        memory::init_schema(&conn)?;
        init_schedule_schema(&conn)?;
        recover_schedule_rows(&conn, &config_path)?;
        let schedules = load_schedule_runtimes(&conn)?;
        Ok(AiService {
            inner: Arc::new(AiInner {
                conn: Mutex::new(conn),
                config_path,
                model,
                events,
                device,
                active: Mutex::new(HashMap::new()),
                pending_controls: Mutex::new(HashMap::new()),
                next_generation: AtomicU64::new(1),
                schedules: Mutex::new(schedules),
                memory_gates: Mutex::new(HashMap::new()),
                next_auto_request: AtomicU64::new(1),
                memory_wait_timeout,
            }),
        })
    }

    fn active_device_kind(&self) -> DeviceKind {
        self.inner.device.kind()
    }

    fn active_device_skill(&self) -> String {
        read_device_skill(&self.inner.config_path, self.active_device_kind())
    }

    pub fn get_state(&self) -> Result<Value, String> {
        let (personas, worldbooks, user_cards, mut sessions) = {
        let conn = self.inner.conn.lock().unwrap();
            let personas = list_personas(&conn)?;
        let worldbooks = list_cards(&conn, "worldbooks", "世界书")?;
        let user_cards = list_cards(&conn, "user_cards", "主角卡")?;
        let sessions = conn
            .prepare(
                "SELECT s.id, s.name, s.persona_id, s.worldbook_id, s.user_card_id, p.name, w.name, uc.name
                 FROM sessions s
                 JOIN personas p ON p.id = s.persona_id
                 LEFT JOIN worldbooks w ON w.id = s.worldbook_id
                 LEFT JOIN user_cards uc ON uc.id = s.user_card_id
                 ORDER BY s.id ASC",
            )
            .and_then(|mut stmt| {
                stmt.query_map([], |row| {
                    Ok(json!({
                        "id": row.get::<_, i64>(0)?,
                        "name": row.get::<_, String>(1)?,
                        "persona_id": row.get::<_, i64>(2)?,
                        "worldbook_id": row.get::<_, Option<i64>>(3)?,
                        "user_card_id": row.get::<_, Option<i64>>(4)?,
                        "persona_name": row.get::<_, String>(5)?,
                        "worldbook_name": row.get::<_, Option<String>>(6)?,
                        "user_card_name": row.get::<_, Option<String>>(7)?,
                    }))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(|e| format!("读取会话失败：{e}"))?;
        (personas, worldbooks, user_cards, sessions)
        };
        for session in sessions.iter_mut() {
            if let Some(session_id) = session.get("id").and_then(Value::as_i64) {
                if let Ok(state) = self.memory_schedule_state_value(session_id) {
                    session["memory_state"] = state;
                }
            }
        }
        let registry = model_registry_value(&self.inner.config_path)?;
        let providers = registry.get("providers").cloned().unwrap_or_else(|| json!([]));
        let models = registry.get("models").cloned().unwrap_or_else(|| json!([]));
        let roles = registry.get("roles").cloned().unwrap_or_else(|| json!({}));
        let active_device_kind = self.active_device_kind();
        Ok(json!({
            "main_model": model_section_from_config(&self.inner.config_path, "main_model"),
            "memory_model": model_section_from_config(&self.inner.config_path, "memory_model"),
            "providers": providers,
            "models": models,
            "roles": roles,
            "system_prompt": read_system_prompt(&self.inner.config_path),
            "default_system_prompt": BASE_ROLEPLAY_PROMPT,
            "reasoning_effort": read_reasoning_effort(&self.inner.config_path)
                .unwrap_or_else(|| "none".to_string()),
            "theme": self.get_theme(),
            "accent": self.get_accent(),
            "shared_skill": read_shared_skill(&self.inner.config_path),
            "skill": read_device_skill(&self.inner.config_path, active_device_kind),
            "default_skill": active_device_kind.default_skill().to_string(),
            "active_device_kind": active_device_kind.as_str(),
            "device_skills": crate::config::device_skill_list(
                &self.inner.config_path,
                active_device_kind,
            ),
            "auto_interval_layers": read_auto_interval_layers_raw(&self.inner.config_path),
            "auto_ref_layers": read_auto_ref_layers_raw(&self.inner.config_path),
            "context_budget": read_context_budget(&self.inner.config_path),
            "min_vibrate_level": read_min_vibrate_level(&self.inner.config_path),
            "min_vibrate_seconds": read_min_vibrate_seconds(&self.inner.config_path),
            "heartbeat_level": read_heartbeat_level(&self.inner.config_path),
            "personas": personas,
            "worldbooks": worldbooks,
            "user_cards": user_cards,
            "sessions": sessions,
        }))
    }

    #[cfg(test)]
    pub fn set_main_model(
        &self,
        base_url: &str,
        model: &str,
        api_key: &str,
    ) -> Result<Value, String> {
        let patch = json!({
            "ai": {
                "main_model": {
                    "base_url": base_url.trim(),
                    "model": model.trim(),
                    "api_key": "",
                }
            }
        });
        let secret_name = crate::config::section_secret_name("main_model");
        crate::secrets::set(
            &self.inner.config_path,
            &secret_name,
            Some(api_key),
        )?;
        update_config(&self.inner.config_path, &patch)?;
        self.get_state()
    }

    /// 保存独立记忆模型配置（trim；调用前要求 Base URL 与模型名称，API Key 可为空）。
    #[cfg(test)]
    pub fn set_memory_model(
        &self,
        base_url: &str,
        model: &str,
        api_key: &str,
    ) -> Result<Value, String> {
        let patch = json!({
            "ai": {
                "memory_model": {
                    "base_url": base_url.trim(),
                    "model": model.trim(),
                    "api_key": "",
                }
            }
        });
        let secret_name = crate::config::section_secret_name("memory_model");
        crate::secrets::set(
            &self.inner.config_path,
            &secret_name,
            Some(api_key),
        )?;
        update_config(&self.inner.config_path, &patch)?;
        self.get_state()
    }

    /// 一键把当前主模型配置复制到记忆模型配置并持久化。
    #[cfg(test)]
    pub fn copy_main_model_to_memory(&self) -> Result<Value, String> {
        let cfg = crate::config::read_model_config(&self.inner.config_path, "main_model");
        self.set_memory_model(&cfg.base_url, &cfg.model, &cfg.api_key)
    }

    /// 新增或更新供应商；首次写入时把旧版主模型/记忆模型配置迁移到供应商与模型列表。
    pub fn save_provider(
        &self,
        id: Option<i64>,
        name: &str,
        base_url: &str,
        api_key: &str,
    ) -> Result<Value, String> {
        let name = required(name, "供应商名称不能为空")?;
        let base_url = base_url.trim();
        if base_url.is_empty() {
            return Err("供应商 Base URL 不能为空".into());
        }
        if !(base_url.starts_with("http://") || base_url.starts_with("https://")) {
            return Err("供应商 Base URL 需以 http:// 或 https:// 开头".into());
        }
        ensure_model_registry(&self.inner.config_path)?;
        let mut registry = read_model_registry(&self.inner.config_path)?;
        if let Some(id) = id {
            let provider = registry
                .providers
                .iter_mut()
                .find(|provider| provider.id == id)
                .ok_or_else(|| "供应商不存在".to_string())?;
            provider.name = name;
            provider.base_url = base_url.to_string();
            provider.api_key = api_key.trim().to_string();
        } else {
            let next_id = next_id(&registry.providers, |provider| provider.id);
            registry.providers.push(ProviderEntry {
                id: next_id,
                name,
                base_url: base_url.to_string(),
                api_key: api_key.trim().to_string(),
            });
        }
        write_model_registry(&self.inner.config_path, &registry)?;
        self.get_state()
    }

    /// 保存供应商，并把本次勾选的模型一并加入模型列表。
    pub fn save_provider_with_models(
        &self,
        id: Option<i64>,
        name: &str,
        base_url: &str,
        api_key: &str,
        models: &[String],
    ) -> Result<Value, String> {
        let state = self.save_provider(id, name, base_url, api_key)?;
        let provider_id = match id {
            Some(id) => id,
            None => state["providers"]
                .as_array()
                .and_then(|providers| {
                    providers.iter().rev().find(|provider| {
                        provider["name"] == name.trim()
                            && provider["base_url"] == base_url.trim()
                            && provider["api_key"] == api_key.trim()
                    })
                })
                .and_then(|provider| provider["id"].as_i64())
                .ok_or_else(|| "保存供应商后未找到记录".to_string())?,
        };
        if models.is_empty() {
            Ok(state)
        } else {
            self.add_models(provider_id, models)
        }
    }

    /// 删除供应商，同时移除其模型并清空引用这些模型的角色。
    pub fn delete_provider(&self, id: i64) -> Result<Value, String> {
        ensure_model_registry(&self.inner.config_path)?;
        let mut registry = read_model_registry(&self.inner.config_path)?;
        let before = registry.providers.len();
        registry.providers.retain(|provider| provider.id != id);
        if registry.providers.len() == before {
            return Err("供应商不存在".into());
        }
        let removed_models: Vec<i64> = registry
            .models
            .iter()
            .filter(|model| model.provider_id == id)
            .map(|model| model.id)
            .collect();
        registry.models.retain(|model| model.provider_id != id);
        registry.clear_role_models(&removed_models);
        write_model_registry(&self.inner.config_path, &registry)?;
        self.get_state()
    }

    /// 把勾选的模型加入模型列表；同一供应商下重复模型会跳过。
    pub fn add_models(&self, provider_id: i64, models: &[String]) -> Result<Value, String> {
        ensure_model_registry(&self.inner.config_path)?;
        let mut registry = read_model_registry(&self.inner.config_path)?;
        if !registry
            .providers
            .iter()
            .any(|provider| provider.id == provider_id)
        {
            return Err("供应商不存在".into());
        }
        for raw in models {
            let model = raw.trim();
            if model.is_empty() {
                continue;
            }
            if registry
                .models
                .iter()
                .any(|entry| entry.provider_id == provider_id && entry.model == model)
            {
                continue;
            }
            let next_id = next_id(&registry.models, |entry| entry.id);
            registry.models.push(ModelEntry {
                id: next_id,
                provider_id,
                model: model.to_string(),
            });
        }
        write_model_registry(&self.inner.config_path, &registry)?;
        self.get_state()
    }

    /// 从模型列表移除模型，并清空引用它的角色。
    pub fn remove_model(&self, id: i64) -> Result<Value, String> {
        ensure_model_registry(&self.inner.config_path)?;
        let mut registry = read_model_registry(&self.inner.config_path)?;
        let before = registry.models.len();
        registry.models.retain(|model| model.id != id);
        if registry.models.len() == before {
            return Err("模型不存在".into());
        }
        registry.clear_role_models(&[id]);
        write_model_registry(&self.inner.config_path, &registry)?;
        self.get_state()
    }

    /// 保存 AI 角色的模型选择与默认思考强度；允许只提交部分角色。
    pub fn set_roles(&self, roles: &Value) -> Result<Value, String> {
        ensure_model_registry(&self.inner.config_path)?;
        let mut registry = read_model_registry(&self.inner.config_path)?;
        let mut updated = false;
        for role in [AiRole::Chat, AiRole::Memory, AiRole::Assist] {
            let Some(value) = roles.get(role.key()) else {
                continue;
            };
            let model_id = match value.get("model_id") {
                Some(Value::Null) | None => None,
                Some(raw) => Some(
                    raw.as_i64()
                        .ok_or_else(|| format!("{}的模型编号无效", role.label()))?,
                ),
            };
            if let Some(model_id) = model_id {
                if !registry.models.iter().any(|model| model.id == model_id) {
                    return Err(format!("{}选择的模型不存在", role.label()));
                }
            }
            let effort = value
                .get("reasoning_effort")
                .and_then(Value::as_str)
                .map(ReasoningEffort::parse)
                .transpose()?
                .unwrap_or_else(|| ReasoningEffort::default_for(role));
            *registry.roles.selection_mut(role) = RoleSelection {
                model_id,
                reasoning_effort: effort,
            };
            updated = true;
        }
        if !updated {
            return Err("没有可保存的角色设置".into());
        }
        write_model_registry(&self.inner.config_path, &registry)?;
        self.get_state()
    }

    /// 使用「辅助写卡」角色配置的模型生成或润色人设卡 / 世界书 / 主角卡。
    pub fn assist_write(
        &self,
        kind: &str,
        name: &str,
        content: &str,
        request: &str,
    ) -> Result<Value, String> {
        let role = require_role_model_config(&self.inner.config_path, AiRole::Assist)?;
        let cfg = role.config;
        let model = assist::AssistModel {
            base_url: &cfg.base_url,
            model: &cfg.model,
            api_key: &cfg.api_key,
            reasoning_effort: role.reasoning_effort,
        };
        assist::assist_write(
            self.inner.model.as_ref(),
            model,
            kind,
            name,
            content,
            request,
        )
    }

    pub fn set_system_prompt(&self, system_prompt: &str) -> Result<Value, String> {
        let system_prompt = required(system_prompt, "系统提示词不能为空")?;
        let patch = json!({ "ai": { "system_prompt": system_prompt } });
        update_config(&self.inner.config_path, &patch)?;
        self.get_state()
    }

    pub fn set_control_limits(
        &self,
        min_level: i64,
        min_seconds: f64,
        heartbeat_level: i64,
    ) -> Result<Value, String> {
        write_control_limits(
            &self.inner.config_path,
            min_level,
            min_seconds,
            heartbeat_level,
        )?;
        self.get_state()
    }

    pub fn reset_system_prompt(&self) -> Result<Value, String> {
        let patch = json!({ "ai": { "system_prompt": "" } });
        update_config(&self.inner.config_path, &patch)?;
        self.get_state()
    }

    pub fn get_theme(&self) -> String {
        settings::read_theme(&self.inner.config_path)
            .as_str()
            .to_string()
    }

    /// 保存界面主题偏好（light / dark / system）。
    pub fn set_theme(&self, theme: &str) -> Result<Value, String> {
        let theme = settings::Theme::parse(theme)?;
        settings::set_theme(&self.inner.config_path, theme)?;
        self.get_state()
    }

    pub fn get_accent(&self) -> String {
        settings::read_accent(&self.inner.config_path)
            .as_str()
            .to_string()
    }

    /// 保存主题色偏好（pink / blue）。
    pub fn set_accent(&self, accent: &str) -> Result<Value, String> {
        let accent = settings::Accent::parse(accent)?;
        settings::set_accent(&self.inner.config_path, accent)?;
        self.get_state()
    }

    pub fn set_reasoning_effort(&self, effort: &str) -> Result<Value, String> {
        let raw = match effort.trim() {
            "" => "low",
            value => value,
        };
        let effort = ReasoningEffort::parse(raw)?;
        write_chat_reasoning_effort(&self.inner.config_path, effort)?;
        self.get_state()
    }

    pub fn set_shared_skill(&self, skill: &str) -> Result<Value, String> {
        let skill = required(skill, "共享控制规则不能为空")?;
        let patch = json!({ "ai": { "shared_skill": skill } });
        update_config(&self.inner.config_path, &patch)?;
        self.get_state()
    }

    pub fn set_device_skill(&self, kind: &str, skill: &str) -> Result<Value, String> {
        let kind = DeviceKind::parse(kind)?;
        let skill = required(skill, "控制规则不能为空")?;
        crate::config::write_device_skill(&self.inner.config_path, kind, &skill)?;
        self.get_state()
    }

    pub fn reset_device_skill(&self, kind: &str) -> Result<Value, String> {
        let kind = DeviceKind::parse(kind)?;
        crate::config::write_device_skill(&self.inner.config_path, kind, "")?;
        self.get_state()
    }

    pub fn set_skill(&self, skill: &str) -> Result<Value, String> {
        let kind = self.active_device_kind();
        self.set_device_skill(kind.as_str(), skill)
    }

    pub fn reset_shared_skill(&self) -> Result<Value, String> {
        update_config(&self.inner.config_path, &json!({ "ai": { "shared_skill": "" } }))?;
        self.get_state()
    }

    pub fn reset_skill(&self) -> Result<Value, String> {
        let kind = self.active_device_kind();
        self.reset_device_skill(kind.as_str())
    }

    /// 保存自动记忆整理调度参数：间隔层数（默认 2）与参考层数（默认 3），均须 >= 1。
    pub fn set_memory_schedule(
        &self,
        auto_interval_layers: i64,
        auto_ref_layers: i64,
    ) -> Result<Value, String> {
        if auto_interval_layers < 1 {
            return Err("自动整理间隔层数必须为不小于 1 的整数".into());
        }
        if auto_ref_layers < 1 {
            return Err("整理参考层数必须为不小于 1 的整数".into());
        }
        let patch = json!({
            "ai": {
                "auto_interval_layers": auto_interval_layers as u64,
                "auto_ref_layers": auto_ref_layers as u64,
            }
        });
        update_config(&self.inner.config_path, &patch)?;
        self.get_state()
    }

    /// 保存上下文预算（正整数 tokens），只写入 `ai.context_budget`，保留其它配置字段。
    pub fn set_context_budget(&self, budget: i64) -> Result<Value, String> {
        if budget <= 0 {
            return Err("上下文预算必须为正整数（tokens）".into());
        }
        let patch = json!({ "ai": { "context_budget": budget as u64 } });
        update_config(&self.inner.config_path, &patch)?;
        self.get_state()
    }

    #[cfg(test)]
    pub fn create_persona(&self, name: &str, content: &str) -> Result<Value, String> {
        self.create_persona_with_opening(name, content, "")
    }

    pub fn create_persona_with_opening(
        &self,
        name: &str,
        content: &str,
        opening: &str,
    ) -> Result<Value, String> {
        {
            let conn = self.inner.conn.lock().unwrap();
            cards::create_persona(&conn, name, content, opening)?;
        }
        self.get_state()
    }

    #[cfg(test)]
    pub fn update_persona(&self, id: i64, name: &str, content: &str) -> Result<Value, String> {
        self.update_persona_with_opening(id, name, content, "")
    }

    pub fn update_persona_with_opening(
        &self,
        id: i64,
        name: &str,
        content: &str,
        opening: &str,
    ) -> Result<Value, String> {
        {
            let conn = self.inner.conn.lock().unwrap();
            cards::update_persona(&conn, id, name, content, opening)?;
        }
        self.get_state()
    }

    pub fn delete_persona(&self, id: i64) -> Result<Value, String> {
        {
            let conn = self.inner.conn.lock().unwrap();
            cards::delete_persona(&conn, id)?;
        }
        self.get_state()
    }

    pub fn create_worldbook(&self, name: &str, content: &str) -> Result<Value, String> {
        {
            let conn = self.inner.conn.lock().unwrap();
            cards::create_worldbook(&conn, name, content)?;
        }
        self.get_state()
    }

    pub fn update_worldbook(&self, id: i64, name: &str, content: &str) -> Result<Value, String> {
        {
            let conn = self.inner.conn.lock().unwrap();
            cards::update_worldbook(&conn, id, name, content)?;
        }
        self.get_state()
    }

    pub fn delete_worldbook(&self, id: i64) -> Result<Value, String> {
        {
            let conn = self.inner.conn.lock().unwrap();
            cards::delete_worldbook(&conn, id)?;
        }
        self.get_state()
    }

    pub fn create_user_card(&self, name: &str, content: &str) -> Result<Value, String> {
        {
            let conn = self.inner.conn.lock().unwrap();
            cards::create_user_card(&conn, name, content)?;
        }
        self.get_state()
    }

    pub fn update_user_card(&self, id: i64, name: &str, content: &str) -> Result<Value, String> {
        {
            let conn = self.inner.conn.lock().unwrap();
            cards::update_user_card(&conn, id, name, content)?;
        }
        self.get_state()
    }

    pub fn delete_user_card(&self, id: i64) -> Result<Value, String> {
        {
            let conn = self.inner.conn.lock().unwrap();
            cards::delete_user_card(&conn, id)?;
        }
        self.get_state()
    }

    pub fn create_session(
        &self,
        name: Option<&str>,
        persona_id: i64,
        worldbook_id: Option<i64>,
        user_card_id: Option<i64>,
    ) -> Result<Value, String> {
        let session_id = {
            let conn = self.inner.conn.lock().unwrap();
            let session_id =
                sessions::create_session(&conn, name, persona_id, worldbook_id, user_card_id)?;
            init_schedule_row_for_session(&conn, session_id)?;
            session_id
        };
        self.register_schedule_runtime(session_id)?;
        self.get_state()
    }

    pub fn rename_session(&self, id: i64, name: &str) -> Result<Value, String> {
        {
            let conn = self.inner.conn.lock().unwrap();
            sessions::rename_session(&conn, id, name)?;
        }
        self.get_state()
    }

    pub fn delete_session(&self, id: i64) -> Result<Value, String> {
        if let Some(active) = self.inner.active.lock().unwrap().get(&id) {
            active.cancel.store(true, Ordering::SeqCst);
        }
        self.cancel_schedule_for_delete(id);
        {
            let conn = self.inner.conn.lock().unwrap();
            sessions::delete_session(&conn, id)?;
        }
        self.get_state()
    }

    /// 列出某会话的 10 张核心记忆表（含行数、当前注入方式、列定义与完整规则）。
    pub fn memory_list_tables(&self, session_id: i64) -> Result<Value, String> {
        let order = read_memory_table_order(&self.inner.config_path);
        let conn = self.inner.conn.lock().unwrap();
        ensure_session_exists(&conn, session_id)?;
        memory::list_tables_value_ordered(&conn, session_id, &order)
    }

    /// 保存记忆表显示/注入顺序；未提供的表按默认顺序补在末尾。
    pub fn set_memory_table_order(&self, order: &[String]) -> Result<Value, String> {
        let normalized = write_memory_table_order(&self.inner.config_path, order)?;
        Ok(json!({ "ok": true, "order": normalized }))
    }

    pub(super) fn memory_rules_prompt(&self) -> String {
        let order = read_memory_table_order(&self.inner.config_path);
        memory::memory_rules_prompt_ordered(&order)
    }

    /// 查看单张记忆表的完整定义与当前注入方式。
    pub fn memory_describe_table(&self, session_id: i64, table_id: &str) -> Result<Value, String> {
        let conn = self.inner.conn.lock().unwrap();
        ensure_session_exists(&conn, session_id)?;
        memory::describe_table_value(&conn, session_id, table_id)
    }

    /// 读取某会话某张表的全部行（row_id 升序）。
    pub fn memory_table_rows(&self, session_id: i64, table_id: &str) -> Result<Value, String> {
        let conn = self.inner.conn.lock().unwrap();
        ensure_session_exists(&conn, session_id)?;
        memory::rows_value(&conn, session_id, table_id)
    }

    /// 原子批量写入记忆表行；调用方显式传入权限模式（用户窗口/普通整理/压缩）。
    pub fn memory_upsert_rows(
        &self,
        session_id: i64,
        table_id: &str,
        rows: &[Value],
        mode: MemoryWriteMode,
    ) -> Result<Value, String> {
        let conn = self.inner.conn.lock().unwrap();
        ensure_session_exists(&conn, session_id)?;
        memory::upsert_rows(&conn, session_id, table_id, rows, mode)
    }

    /// 仅插入新行（记忆表窗口“新增行”）；重复唯一键或单行表已有行时拒绝，不覆盖旧行。
    pub fn memory_insert_rows(
        &self,
        session_id: i64,
        table_id: &str,
        rows: &[Value],
        mode: MemoryWriteMode,
    ) -> Result<Value, String> {
        let conn = self.inner.conn.lock().unwrap();
        ensure_session_exists(&conn, session_id)?;
        memory::insert_rows(&conn, session_id, table_id, rows, mode)
    }

    /// 删除记忆表行；权限先于执行，未找到的 id 会在结果中列明。
    pub fn memory_delete_rows(
        &self,
        session_id: i64,
        table_id: &str,
        row_ids: &[i64],
        mode: MemoryWriteMode,
    ) -> Result<Value, String> {
        let conn = self.inner.conn.lock().unwrap();
        ensure_session_exists(&conn, session_id)?;
        memory::delete_rows(&conn, session_id, table_id, row_ids, mode)
    }

    /// 保存某会话某张表的注入方式。
    pub fn memory_set_injection_mode(
        &self,
        session_id: i64,
        table_id: &str,
        mode: &str,
    ) -> Result<Value, String> {
        let parsed = InjectionMode::parse(mode)?;
        let conn = self.inner.conn.lock().unwrap();
        ensure_session_exists(&conn, session_id)?;
        let def = memory::table_def(table_id)?;
        memory::set_injection_mode(&conn, session_id, def.id, parsed)?;
        Ok(json!({
            "ok": true,
            "session_id": session_id,
            "table": def.id,
            "table_name": def.name,
            "injection_mode": parsed.as_str(),
            "injection_mode_label": parsed.label(),
            "default_injection": def.default_injection.as_str(),
        }))
    }

    /// 读取某会话某张表的当前生效注入方式。
    pub fn memory_injection_mode(
        &self,
        session_id: i64,
        table_id: &str,
    ) -> Result<Value, String> {
        let conn = self.inner.conn.lock().unwrap();
        ensure_session_exists(&conn, session_id)?;
        let def = memory::table_def(table_id)?;
        let mode = memory::effective_injection_mode(&conn, session_id, def)?;
        Ok(json!({
            "ok": true,
            "session_id": session_id,
            "table": def.id,
            "injection_mode": mode.as_str(),
            "injection_mode_label": mode.label(),
            "default_injection": def.default_injection.as_str(),
        }))
    }

    /// 按注入配置与近期关键词上下文生成记忆表注入文本（供提示词与测试使用）。
    pub fn memory_injection_text(
        &self,
        session_id: i64,
        keyword_context: &str,
    ) -> Result<String, String> {
        let order = read_memory_table_order(&self.inner.config_path);
        let conn = self.inner.conn.lock().unwrap();
        ensure_session_exists(&conn, session_id)?;
        memory::injection_text_for_session(&conn, session_id, keyword_context, &order)
    }

    pub fn messages(&self, session_id: i64) -> Result<Value, String> {
        let conn = self.inner.conn.lock().unwrap();
        sessions::messages(&conn, session_id)
    }

    fn session_context(&self, session_id: i64) -> Result<SessionContext, String> {
        let conn = self.inner.conn.lock().unwrap();
        sessions::session_context(&conn, session_id)
    }

    fn load_messages(&self, session_id: i64) -> Result<Vec<MessageRow>, String> {
        let conn = self.inner.conn.lock().unwrap();
        sessions::load_messages(&conn, session_id)
    }

    fn insert_message(&self, session_id: i64, role: &str, content: &str) -> Result<i64, String> {
        let conn = self.inner.conn.lock().unwrap();
        sessions::insert_message(&conn, session_id, role, content)
    }

    fn insert_message_with_control(
        &self,
        session_id: i64,
        role: &str,
        content: &str,
        has_control: bool,
        controls: &[Value],
    ) -> Result<i64, String> {
        let conn = self.inner.conn.lock().unwrap();
        sessions::insert_message_with_control(&conn, session_id, role, content, has_control, controls)
    }

    fn delete_message(&self, message_id: i64) -> Result<(), String> {
        let conn = self.inner.conn.lock().unwrap();
        sessions::delete_message(&conn, message_id)
    }

    fn update_message_content(&self, message_id: i64, content: &str) -> Result<(), String> {
        let conn = self.inner.conn.lock().unwrap();
        sessions::update_message_content(&conn, message_id, content)
    }

    fn update_message_control(
        &self,
        message_id: i64,
        has_control: bool,
        controls: &[Value],
    ) -> Result<(), String> {
        let conn = self.inner.conn.lock().unwrap();
        sessions::update_message_control(&conn, message_id, has_control, controls)
    }
}

pub(super) fn summary_count(summary: &Value, key: &str) -> usize {
    summary.get(key).and_then(Value::as_u64).unwrap_or(0) as usize
}

fn list_personas(conn: &Connection) -> Result<Vec<Value>, String> {
    conn.prepare("SELECT id, name, content, opening FROM personas ORDER BY id ASC")
        .and_then(|mut stmt| {
            stmt.query_map([], |row| {
                Ok(json!({
                    "id": row.get::<_, i64>(0)?,
                    "name": row.get::<_, String>(1)?,
                    "content": row.get::<_, String>(2)?,
                    "opening": row.get::<_, String>(3)?,
                }))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
        })
        .map_err(|e| format!("读取人设失败：{e}"))
}

fn list_cards(conn: &Connection, table: &str, label: &str) -> Result<Vec<Value>, String> {
    conn.prepare(&format!(
        "SELECT id, name, content FROM {table} ORDER BY id ASC"
    ))
    .and_then(|mut stmt| {
        stmt.query_map([], |row| {
            Ok(json!({
                "id": row.get::<_, i64>(0)?,
                "name": row.get::<_, String>(1)?,
                "content": row.get::<_, String>(2)?,
            }))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()
    })
    .map_err(|e| format!("读取{label}失败：{e}"))
}

#[cfg(test)]
mod tests;
