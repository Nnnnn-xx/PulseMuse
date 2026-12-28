use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Value};

use crate::memory::{self, InjectionMode, MemoryWriteMode};
use crate::model_client::{
    ChatMessage, ChatRequest, ChatResult, HttpModelClient, ModelClient, StreamEvent, ToolCall,
};
use crate::prompts::{
    build_memory_update_prompt, build_system_prompt, conversation_window, SystemPromptParts,
    DEFAULT_SKILL,
};
use crate::settings::{load_config, update_config};
use crate::tools::{
    execute_toy_tool, parse_tool_arguments, toy_tool_definitions, DeviceControl, UnavailableDevice,
};

/// 每条用户消息最多允许的工具调用轮数。
pub const MAX_TOOL_ROUNDS: usize = 20;

/// 默认自动整理间隔（层）：每条用户/AI 消息各 1 层，默认 2 层即每轮回复后整理。
pub const DEFAULT_AUTO_INTERVAL_LAYERS: u64 = 2;
/// 默认整理参考层数（层）：默认只向记忆模型发送最近 3 条消息。
pub const DEFAULT_AUTO_REF_LAYERS: u64 = 3;
/// 发送前等待后台记忆整理的默认上限；超时转为可重试/可跳过的失败状态。
pub const DEFAULT_MEMORY_WAIT_TIMEOUT: Duration = Duration::from_secs(120);
/// 自动整理后台任务的请求标识前缀，用于前端区分自动与手动整理。
pub const AUTO_REQUEST_PREFIX: &str = "auto-";

/// 前端通过 `window.__TAURI__.event.listen` 订阅的事件名。
pub const AI_EVENT_NAME: &str = "ai_event";

/// 推送给前端的 AI 事件；后续记忆整理/压缩/状态事件在此枚举上扩展即可。
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AiEvent {
    Delta {
        #[serde(rename = "session_id")]
        session_id: i64,
        #[serde(rename = "request_id")]
        request_id: String,
        content: String,
    },
    Done {
        #[serde(rename = "session_id")]
        session_id: i64,
        #[serde(rename = "request_id")]
        request_id: String,
        content: String,
        cancelled: bool,
        #[serde(rename = "message_id")]
        message_id: Option<i64>,
    },
    Error {
        #[serde(rename = "session_id")]
        session_id: i64,
        #[serde(rename = "request_id")]
        request_id: String,
        message: String,
    },
    MemoryUpdateStarted {
        #[serde(rename = "session_id")]
        session_id: i64,
        #[serde(rename = "request_id")]
        request_id: String,
    },
    MemoryUpdateSucceeded {
        #[serde(rename = "session_id")]
        session_id: i64,
        #[serde(rename = "request_id")]
        request_id: String,
        summary: Value,
        rounds: usize,
        #[serde(rename = "tool_calls")]
        tool_calls: usize,
        inserted: usize,
        updated: usize,
        deleted: usize,
    },
    MemoryUpdateFailed {
        #[serde(rename = "session_id")]
        session_id: i64,
        #[serde(rename = "request_id")]
        request_id: String,
        message: String,
    },
}

/// 事件输出接缝：生产通过 Tauri 发事件，测试记录到内存。
pub trait EventSink: Send + Sync {
    fn emit(&self, event: AiEvent);
}

#[allow(dead_code)] // 保留无事件接收器的构造路径（ticket #2 的 `AiService::new` 使用）
pub struct NoopEventSink;

impl EventSink for NoopEventSink {
    fn emit(&self, _event: AiEvent) {}
}

pub struct TauriEventSink {
    app: tauri::AppHandle,
}

impl TauriEventSink {
    pub fn new(app: tauri::AppHandle) -> Self {
        TauriEventSink { app }
    }
}

impl EventSink for TauriEventSink {
    fn emit(&self, event: AiEvent) {
        use tauri::Emitter;
        let _ = self.app.emit(AI_EVENT_NAME, &event);
    }
}

struct ActiveGeneration {
    cancel: Arc<AtomicBool>,
    request_id: String,
    token: u64,
}

#[derive(Clone, Debug)]
struct MessageRow {
    id: i64,
    role: String,
    content: String,
    created_at: i64,
}

impl MessageRow {
    fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "role": self.role,
            "content": self.content,
            "created_at": self.created_at,
        })
    }
}

struct SessionContext {
    persona: String,
    worldbook: Option<String>,
}

struct MainModelConfig {
    base_url: String,
    model: String,
    api_key: String,
}

struct MemoryModelConfig {
    base_url: String,
    model: String,
    api_key: String,
}

/// 每会话自动记忆整理调度状态（持久化到 `memory_schedule_state`）。
#[derive(Clone, Debug)]
struct ScheduleSnapshot {
    state: String,
    processed_layers: usize,
    last_error: Option<String>,
    last_request_id: Option<String>,
    last_summary: Option<Value>,
    last_updated_at: Option<i64>,
    retry_count: u64,
    skipped_count: u64,
}

struct ScheduleSessionInner {
    snapshot: ScheduleSnapshot,
    spawned: bool,
    deleted: bool,
    cancel: Option<Arc<AtomicBool>>,
    cancel_reason: Option<String>,
}

struct ScheduleSession {
    inner: Mutex<ScheduleSessionInner>,
    cv: Condvar,
}

impl ScheduleSession {
    fn new(snapshot: ScheduleSnapshot) -> Self {
        ScheduleSession {
            inner: Mutex::new(ScheduleSessionInner {
                snapshot,
                spawned: false,
                deleted: false,
                cancel: None,
                cancel_reason: None,
            }),
            cv: Condvar::new(),
        }
    }

    fn notify_all(&self) {
        self.cv.notify_all();
    }
}

#[derive(Clone)]
pub struct AiService {
    inner: Arc<AiInner>,
}

struct AiInner {
    conn: Mutex<Connection>,
    config_path: PathBuf,
    model: Arc<dyn ModelClient>,
    events: Arc<dyn EventSink>,
    device: Arc<dyn DeviceControl>,
    active: Mutex<HashMap<i64, ActiveGeneration>>,
    next_generation: AtomicU64,
    schedules: Mutex<HashMap<i64, Arc<ScheduleSession>>>,
    memory_gates: Mutex<HashMap<i64, Arc<Mutex<()>>>>,
    next_auto_request: AtomicU64,
    memory_wait_timeout: Duration,
}

fn now_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn main_model_from_config(config_path: &Path) -> Value {
    let cfg = load_config(config_path);
    let section = cfg.get("ai").and_then(|ai| ai.get("main_model"));
    let text = |key: &str| {
        section
            .and_then(|s| s.get(key))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    json!({
        "base_url": text("base_url"),
        "model": text("model"),
        "api_key": text("api_key"),
    })
}

/// 当前生效的控制规则（Skill）：配置中存储的值；缺失或空白时回退到内置默认内容。
fn read_skill(config_path: &Path) -> String {
    let cfg = load_config(config_path);
    let stored = cfg
        .get("ai")
        .and_then(|ai| ai.get("skill"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if stored.is_empty() {
        DEFAULT_SKILL.to_string()
    } else {
        stored.to_string()
    }
}

fn read_main_model(config_path: &Path) -> MainModelConfig {
    let cfg = load_config(config_path);
    let section = cfg.get("ai").and_then(|ai| ai.get("main_model"));
    let text = |key: &str| {
        section
            .and_then(|s| s.get(key))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    MainModelConfig {
        base_url: text("base_url").trim().to_string(),
        model: text("model").trim().to_string(),
        api_key: text("api_key").trim().to_string(),
    }
}

fn require_model_config(config_path: &Path) -> Result<MainModelConfig, String> {
    let cfg = read_main_model(config_path);
    if cfg.base_url.is_empty() {
        return Err("请先在 AI 设置中配置主模型 Base URL".into());
    }
    if !(cfg.base_url.starts_with("http://") || cfg.base_url.starts_with("https://")) {
        return Err("主模型 Base URL 需以 http:// 或 https:// 开头".into());
    }
    if cfg.model.is_empty() {
        return Err("请先在 AI 设置中配置主模型名称".into());
    }
    Ok(cfg)
}

fn memory_model_from_config(config_path: &Path) -> Value {
    let cfg = load_config(config_path);
    let section = cfg.get("ai").and_then(|ai| ai.get("memory_model"));
    let text = |key: &str| {
        section
            .and_then(|s| s.get(key))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    json!({
        "base_url": text("base_url"),
        "model": text("model"),
        "api_key": text("api_key"),
    })
}

fn read_memory_model(config_path: &Path) -> MemoryModelConfig {
    let cfg = load_config(config_path);
    let section = cfg.get("ai").and_then(|ai| ai.get("memory_model"));
    let text = |key: &str| {
        section
            .and_then(|s| s.get(key))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string()
    };
    MemoryModelConfig {
        base_url: text("base_url"),
        model: text("model"),
        api_key: text("api_key"),
    }
}

fn require_memory_model_config(config_path: &Path) -> Result<MemoryModelConfig, String> {
    let cfg = read_memory_model(config_path);
    if cfg.base_url.is_empty() {
        return Err("请先在 AI 设置中配置记忆模型 Base URL".into());
    }
    if !(cfg.base_url.starts_with("http://") || cfg.base_url.starts_with("https://")) {
        return Err("记忆模型 Base URL 需以 http:// 或 https:// 开头".into());
    }
    if cfg.model.is_empty() {
        return Err("请先在 AI 设置中配置记忆模型名称".into());
    }
    Ok(cfg)
}

fn read_auto_ref_layers_raw(config_path: &Path) -> u64 {
    let cfg = load_config(config_path);
    let layers = cfg
        .get("ai")
        .and_then(|ai| ai.get("auto_ref_layers"))
        .and_then(Value::as_u64)
        .unwrap_or(DEFAULT_AUTO_REF_LAYERS);
    if layers == 0 {
        DEFAULT_AUTO_REF_LAYERS
    } else {
        layers
    }
}

/// 手动/自动整理参考的最近消息条数（层）；读取 `ai.auto_ref_layers`，缺省 3。
fn read_auto_ref_layers(config_path: &Path) -> usize {
    usize::try_from(read_auto_ref_layers_raw(config_path)).unwrap_or(usize::MAX)
}

fn read_auto_interval_layers_raw(config_path: &Path) -> u64 {
    let cfg = load_config(config_path);
    let layers = cfg
        .get("ai")
        .and_then(|ai| ai.get("auto_interval_layers"))
        .and_then(Value::as_u64)
        .unwrap_or(DEFAULT_AUTO_INTERVAL_LAYERS);
    if layers == 0 {
        DEFAULT_AUTO_INTERVAL_LAYERS
    } else {
        layers
    }
}

/// 自动整理间隔层数；读取 `ai.auto_interval_layers`，缺省 2。
fn read_auto_interval_layers(config_path: &Path) -> usize {
    usize::try_from(read_auto_interval_layers_raw(config_path)).unwrap_or(usize::MAX)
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
        device: Arc<dyn DeviceControl>,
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
        device: Arc<dyn DeviceControl>,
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
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             CREATE TABLE IF NOT EXISTS personas (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 name TEXT NOT NULL,
                 content TEXT NOT NULL,
                 created_at INTEGER NOT NULL,
                 updated_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS worldbooks (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 name TEXT NOT NULL,
                 content TEXT NOT NULL,
                 created_at INTEGER NOT NULL,
                 updated_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS sessions (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 name TEXT NOT NULL,
                 persona_id INTEGER NOT NULL REFERENCES personas(id) ON DELETE RESTRICT,
                 worldbook_id INTEGER REFERENCES worldbooks(id) ON DELETE RESTRICT,
                 created_at INTEGER NOT NULL,
                 updated_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS messages (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 session_id INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
                 role TEXT NOT NULL CHECK (role IN ('user', 'assistant')),
                 content TEXT NOT NULL,
                 created_at INTEGER NOT NULL,
                 updated_at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_messages_session ON messages(session_id, id);",
        )
        .map_err(|e| format!("初始化 AI 数据库失败：{e}"))?;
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
                next_generation: AtomicU64::new(1),
                schedules: Mutex::new(schedules),
                memory_gates: Mutex::new(HashMap::new()),
                next_auto_request: AtomicU64::new(1),
                memory_wait_timeout,
            }),
        })
    }

    pub fn get_state(&self) -> Result<Value, String> {
        let (personas, worldbooks, mut sessions) = {
        let conn = self.inner.conn.lock().unwrap();
        let personas = conn
            .prepare("SELECT id, name, content FROM personas ORDER BY id ASC")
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
            .map_err(|e| format!("读取人设失败：{e}"))?;
        let worldbooks = conn
            .prepare("SELECT id, name, content FROM worldbooks ORDER BY id ASC")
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
            .map_err(|e| format!("读取世界书失败：{e}"))?;
        let sessions = conn
            .prepare(
                "SELECT s.id, s.name, s.persona_id, s.worldbook_id, p.name, w.name
                 FROM sessions s
                 JOIN personas p ON p.id = s.persona_id
                 LEFT JOIN worldbooks w ON w.id = s.worldbook_id
                 ORDER BY s.id ASC",
            )
            .and_then(|mut stmt| {
                stmt.query_map([], |row| {
                    Ok(json!({
                        "id": row.get::<_, i64>(0)?,
                        "name": row.get::<_, String>(1)?,
                        "persona_id": row.get::<_, i64>(2)?,
                        "worldbook_id": row.get::<_, Option<i64>>(3)?,
                        "persona_name": row.get::<_, String>(4)?,
                        "worldbook_name": row.get::<_, Option<String>>(5)?,
                    }))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(|e| format!("读取会话失败：{e}"))?;
        (personas, worldbooks, sessions)
        };
        for session in sessions.iter_mut() {
            if let Some(session_id) = session.get("id").and_then(Value::as_i64) {
                if let Ok(state) = self.memory_schedule_state_value(session_id) {
                    session["memory_state"] = state;
                }
            }
        }
        Ok(json!({
            "main_model": main_model_from_config(&self.inner.config_path),
            "memory_model": memory_model_from_config(&self.inner.config_path),
            "skill": read_skill(&self.inner.config_path),
            "auto_interval_layers": read_auto_interval_layers_raw(&self.inner.config_path),
            "auto_ref_layers": read_auto_ref_layers_raw(&self.inner.config_path),
            "personas": personas,
            "worldbooks": worldbooks,
            "sessions": sessions,
        }))
    }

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
                    "api_key": api_key.trim(),
                }
            }
        });
        update_config(&self.inner.config_path, &patch)?;
        self.get_state()
    }

    /// 保存独立记忆模型配置（trim；调用前要求 Base URL 与模型名称，API Key 可为空）。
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
                    "api_key": api_key.trim(),
                }
            }
        });
        update_config(&self.inner.config_path, &patch)?;
        self.get_state()
    }

    /// 一键把当前主模型配置复制到记忆模型配置并持久化。
    pub fn copy_main_model_to_memory(&self) -> Result<Value, String> {
        let cfg = read_main_model(&self.inner.config_path);
        self.set_memory_model(&cfg.base_url, &cfg.model, &cfg.api_key)
    }

    /// 保存全局控制规则（Skill）；只写入 `ai.skill`，保留其它配置字段。
    pub fn set_skill(&self, skill: &str) -> Result<Value, String> {
        let skill = required(skill, "控制规则不能为空")?;
        let patch = json!({ "ai": { "skill": skill } });
        update_config(&self.inner.config_path, &patch)?;
        self.get_state()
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

    pub fn create_persona(&self, name: &str, content: &str) -> Result<Value, String> {
        let name = required(name, "人设名称不能为空")?;
        let content = required(content, "人设内容不能为空")?;
        {
            let conn = self.inner.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO personas (name, content, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?3)",
                rusqlite::params![name, content, now_ts()],
            )
            .map_err(|e| format!("保存人设失败：{e}"))?;
        }
        self.get_state()
    }

    pub fn update_persona(&self, id: i64, name: &str, content: &str) -> Result<Value, String> {
        let name = required(name, "人设名称不能为空")?;
        let content = required(content, "人设内容不能为空")?;
        {
            let conn = self.inner.conn.lock().unwrap();
            let changed = conn
                .execute(
                    "UPDATE personas SET name = ?1, content = ?2, updated_at = ?3 WHERE id = ?4",
                    rusqlite::params![name, content, now_ts(), id],
                )
                .map_err(|e| format!("更新人设失败：{e}"))?;
            if changed == 0 {
                return Err("人设不存在".into());
            }
        }
        self.get_state()
    }

    pub fn delete_persona(&self, id: i64) -> Result<Value, String> {
        {
            let conn = self.inner.conn.lock().unwrap();
            let refs: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sessions WHERE persona_id = ?1",
                    [id],
                    |row| row.get(0),
                )
                .map_err(|e| format!("检查人设引用失败：{e}"))?;
            if refs > 0 {
                return Err(format!("该人设正被 {refs} 个会话引用，无法删除"));
            }
            let changed = conn
                .execute("DELETE FROM personas WHERE id = ?1", [id])
                .map_err(|e| format!("删除人设失败：{e}"))?;
            if changed == 0 {
                return Err("人设不存在".into());
            }
        }
        self.get_state()
    }

    pub fn create_worldbook(&self, name: &str, content: &str) -> Result<Value, String> {
        let name = required(name, "世界书名称不能为空")?;
        let content = required(content, "世界书内容不能为空")?;
        {
            let conn = self.inner.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO worldbooks (name, content, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?3)",
                rusqlite::params![name, content, now_ts()],
            )
            .map_err(|e| format!("保存世界书失败：{e}"))?;
        }
        self.get_state()
    }

    pub fn update_worldbook(&self, id: i64, name: &str, content: &str) -> Result<Value, String> {
        let name = required(name, "世界书名称不能为空")?;
        let content = required(content, "世界书内容不能为空")?;
        {
            let conn = self.inner.conn.lock().unwrap();
            let changed = conn
                .execute(
                    "UPDATE worldbooks SET name = ?1, content = ?2, updated_at = ?3 WHERE id = ?4",
                    rusqlite::params![name, content, now_ts(), id],
                )
                .map_err(|e| format!("更新世界书失败：{e}"))?;
            if changed == 0 {
                return Err("世界书不存在".into());
            }
        }
        self.get_state()
    }

    pub fn delete_worldbook(&self, id: i64) -> Result<Value, String> {
        {
            let conn = self.inner.conn.lock().unwrap();
            let refs: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sessions WHERE worldbook_id = ?1",
                    [id],
                    |row| row.get(0),
                )
                .map_err(|e| format!("检查世界书引用失败：{e}"))?;
            if refs > 0 {
                return Err(format!("该世界书正被 {refs} 个会话引用，无法删除"));
            }
            let changed = conn
                .execute("DELETE FROM worldbooks WHERE id = ?1", [id])
                .map_err(|e| format!("删除世界书失败：{e}"))?;
            if changed == 0 {
                return Err("世界书不存在".into());
            }
        }
        self.get_state()
    }

    pub fn create_session(
        &self,
        name: Option<&str>,
        persona_id: i64,
        worldbook_id: Option<i64>,
    ) -> Result<Value, String> {
        let session_name = name
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .unwrap_or("新会话")
            .to_string();
        {
            let conn = self.inner.conn.lock().unwrap();
            let persona_exists: Option<i64> = conn
                .query_row(
                    "SELECT id FROM personas WHERE id = ?1",
                    [persona_id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|e| format!("检查人设失败：{e}"))?;
            if persona_exists.is_none() {
                return Err("请选择有效的人设".into());
            }
            if let Some(worldbook_id) = worldbook_id {
                let worldbook_exists: Option<i64> = conn
                    .query_row(
                        "SELECT id FROM worldbooks WHERE id = ?1",
                        [worldbook_id],
                        |row| row.get(0),
                    )
                    .optional()
                    .map_err(|e| format!("检查世界书失败：{e}"))?;
                if worldbook_exists.is_none() {
                    return Err("所选世界书不存在".into());
                }
            }
            conn.execute(
                "INSERT INTO sessions (name, persona_id, worldbook_id, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?4)",
                rusqlite::params![session_name, persona_id, worldbook_id, now_ts()],
            )
            .map_err(|e| format!("保存会话失败：{e}"))?;
            let session_id = conn.last_insert_rowid();
            init_schedule_row_for_session(&conn, session_id)?;
            self.register_schedule_runtime(session_id)?;
        }
        self.get_state()
    }

    pub fn rename_session(&self, id: i64, name: &str) -> Result<Value, String> {
        let name = required(name, "会话名称不能为空")?;
        {
            let conn = self.inner.conn.lock().unwrap();
            let changed = conn
                .execute(
                    "UPDATE sessions SET name = ?1, updated_at = ?2 WHERE id = ?3",
                    rusqlite::params![name, now_ts(), id],
                )
                .map_err(|e| format!("重命名会话失败：{e}"))?;
            if changed == 0 {
                return Err("会话不存在".into());
            }
        }
        self.get_state()
    }

    pub fn delete_session(&self, id: i64) -> Result<Value, String> {
        {
            if let Some(active) = self.inner.active.lock().unwrap().get(&id) {
                active.cancel.store(true, Ordering::SeqCst);
            }
            self.cancel_schedule_for_delete(id);
            let conn = self.inner.conn.lock().unwrap();
            let tx = conn
                .unchecked_transaction()
                .map_err(|e| format!("删除会话失败：{e}"))?;
            // 外键已设 ON DELETE CASCADE；显式清理消息与记忆表，兼容旧库或外键未生效的连接。
            for table in [
                "memory_rows",
                "memory_table_settings",
                "memory_counters",
                "memory_schedule_state",
            ] {
                tx.execute(&format!("DELETE FROM {table} WHERE session_id = ?1"), [id])
                    .map_err(|e| format!("删除会话记忆表失败：{e}"))?;
            }
            tx.execute("DELETE FROM messages WHERE session_id = ?1", [id])
                .map_err(|e| format!("删除会话消息失败：{e}"))?;
            let changed = tx
                .execute("DELETE FROM sessions WHERE id = ?1", [id])
                .map_err(|e| format!("删除会话失败：{e}"))?;
            if changed == 0 {
                return Err("会话不存在".into());
            }
            tx.commit().map_err(|e| format!("删除会话失败：{e}"))?;
        }
        self.get_state()
    }

    /// 列出某会话的 9 张核心记忆表（含行数、当前注入方式、列定义与完整规则）。
    #[allow(dead_code)]
    pub fn memory_list_tables(&self, session_id: i64) -> Result<Value, String> {
        let conn = self.inner.conn.lock().unwrap();
        ensure_session_exists(&conn, session_id)?;
        memory::list_tables_value(&conn, session_id)
    }

    /// 查看单张记忆表的完整定义与当前注入方式。
    #[allow(dead_code)]
    pub fn memory_describe_table(&self, session_id: i64, table_id: &str) -> Result<Value, String> {
        let conn = self.inner.conn.lock().unwrap();
        ensure_session_exists(&conn, session_id)?;
        memory::describe_table_value(&conn, session_id, table_id)
    }

    /// 读取某会话某张表的全部行（row_id 升序）。
    #[allow(dead_code)]
    pub fn memory_table_rows(&self, session_id: i64, table_id: &str) -> Result<Value, String> {
        let conn = self.inner.conn.lock().unwrap();
        ensure_session_exists(&conn, session_id)?;
        memory::rows_value(&conn, session_id, table_id)
    }

    /// 原子批量写入记忆表行；调用方显式传入权限模式（用户窗口/普通整理/压缩）。
    #[allow(dead_code)]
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

    /// 删除记忆表行；权限先于执行，未找到的 id 会在结果中列明。
    #[allow(dead_code)]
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
    #[allow(dead_code)]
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
    #[allow(dead_code)]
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
        let conn = self.inner.conn.lock().unwrap();
        ensure_session_exists(&conn, session_id)?;
        memory::injection_text_for_session(&conn, session_id, keyword_context)
    }

    /// 读取某会话的自动记忆整理调度状态（层计数、待处理/失败、上次摘要与参数）。
    pub fn memory_schedule_state(&self, session_id: i64) -> Result<Value, String> {
        self.memory_schedule_state_value(session_id)
    }

    fn memory_schedule_state_value(&self, session_id: i64) -> Result<Value, String> {
        let total = {
            let conn = self.inner.conn.lock().unwrap();
            ensure_session_exists(&conn, session_id)?;
            let count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM messages WHERE session_id = ?1",
                    [session_id],
                    |row| row.get(0),
                )
                .map_err(|e| format!("读取消息层数失败：{e}"))?;
            count.max(0) as usize
        };
        let schedule = self.schedule_session_arc(session_id)?;
        let snap = {
            let inner = schedule.inner.lock().unwrap();
            if inner.deleted {
                return Err("会话不存在".into());
            }
            inner.snapshot.clone()
        };
        Ok(json!({
            "session_id": session_id,
            "state": snap.state,
            "pending": snap.state != "idle",
            "processed_layers": snap.processed_layers,
            "total_layers": total,
            "unprocessed_layers": total.saturating_sub(snap.processed_layers),
            "auto_interval_layers": read_auto_interval_layers_raw(&self.inner.config_path),
            "auto_ref_layers": read_auto_ref_layers_raw(&self.inner.config_path),
            "last_error": snap.last_error,
            "last_request_id": snap.last_request_id,
            "last_summary": snap.last_summary,
            "last_updated_at": snap.last_updated_at,
            "retry_count": snap.retry_count,
            "skipped_count": snap.skipped_count,
        }))
    }

    fn count_layers(&self, session_id: i64) -> Result<usize, String> {
        let conn = self.inner.conn.lock().unwrap();
        ensure_session_exists(&conn, session_id)?;
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM messages WHERE session_id = ?1",
                [session_id],
                |row| row.get(0),
            )
            .map_err(|e| format!("读取消息层数失败：{e}"))?;
        Ok(count.max(0) as usize)
    }

    fn schedule_session_arc(&self, session_id: i64) -> Result<Arc<ScheduleSession>, String> {
        if let Some(schedule) = self.inner.schedules.lock().unwrap().get(&session_id).cloned() {
            return Ok(schedule);
        }
        let snapshot = {
            let conn = self.inner.conn.lock().unwrap();
            ensure_session_exists(&conn, session_id)?;
            init_schedule_row_for_session(&conn, session_id)?;
            load_schedule_snapshot(&conn, session_id)?
        };
        let schedule = Arc::new(ScheduleSession::new(snapshot));
        let mut map = self.inner.schedules.lock().unwrap();
        Ok(map.entry(session_id).or_insert(schedule).clone())
    }

    fn schedule_arc_opt(&self, session_id: i64) -> Option<Arc<ScheduleSession>> {
        self.inner.schedules.lock().unwrap().get(&session_id).cloned()
    }

    fn register_schedule_runtime(&self, session_id: i64) -> Result<(), String> {
        let mut map = self.inner.schedules.lock().unwrap();
        map.entry(session_id).or_insert_with(|| {
            Arc::new(ScheduleSession::new(ScheduleSnapshot {
                state: "idle".into(),
                processed_layers: 0,
                last_error: None,
                last_request_id: None,
                last_summary: None,
                last_updated_at: None,
                retry_count: 0,
                skipped_count: 0,
            }))
        });
        Ok(())
    }

    fn cancel_schedule_for_delete(&self, session_id: i64) {
        let schedule = self.inner.schedules.lock().unwrap().remove(&session_id);
        if let Some(schedule) = schedule {
            let mut inner = schedule.inner.lock().unwrap();
            inner.deleted = true;
            if let Some(cancel) = inner.cancel.take() {
                cancel.store(true, Ordering::SeqCst);
            }
            inner.cancel_reason = Some("deleted".into());
            inner.spawned = false;
            drop(inner);
            schedule.notify_all();
        }
    }

    fn memory_gate(&self, session_id: i64) -> Arc<Mutex<()>> {
        let mut gates = self.inner.memory_gates.lock().unwrap();
        gates
            .entry(session_id)
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    }

    fn next_auto_request_id(&self, session_id: i64) -> String {
        let seq = self.inner.next_auto_request.fetch_add(1, Ordering::SeqCst);
        format!("{AUTO_REQUEST_PREFIX}{session_id}-{seq}")
    }

    fn persist_schedule_snapshot(&self, session_id: i64, snap: &ScheduleSnapshot) {
        let summary_text = snap.last_summary.as_ref().map(|value| value.to_string());
        let conn = self.inner.conn.lock().unwrap();
        let _ = conn.execute(
            "UPDATE memory_schedule_state
             SET state = ?1, processed_layers = ?2, last_error = ?3, last_request_id = ?4,
                 last_summary = ?5, last_updated_at = ?6, retry_count = ?7, skipped_count = ?8
             WHERE session_id = ?9",
            rusqlite::params![
                snap.state,
                snap.processed_layers as i64,
                snap.last_error.as_deref(),
                snap.last_request_id.as_deref(),
                summary_text.as_deref(),
                snap.last_updated_at,
                snap.retry_count as i64,
                snap.skipped_count as i64,
                session_id,
            ],
        );
    }

    fn emit_memory_update_started(&self, session_id: i64, request_id: &str) {
        self.inner.events.emit(AiEvent::MemoryUpdateStarted {
            session_id,
            request_id: request_id.to_string(),
        });
    }

    fn emit_memory_update_succeeded(&self, session_id: i64, request_id: &str, summary: &Value) {
        let count = |key: &str| {
            summary
                .get(key)
                .and_then(Value::as_u64)
                .unwrap_or(0) as usize
        };
        self.inner.events.emit(AiEvent::MemoryUpdateSucceeded {
            session_id,
            request_id: request_id.to_string(),
            summary: summary.clone(),
            rounds: count("rounds"),
            tool_calls: count("tool_calls"),
            inserted: count("inserted"),
            updated: count("updated"),
            deleted: count("deleted"),
        });
    }

    fn emit_memory_update_failed(&self, session_id: i64, request_id: &str, message: &str) {
        self.inner.events.emit(AiEvent::MemoryUpdateFailed {
            session_id,
            request_id: request_id.to_string(),
            message: message.to_string(),
        });
    }

    fn mark_memory_update_succeeded(
        &self,
        session_id: i64,
        layers_at_start: usize,
        summary: &Value,
    ) -> bool {
        let Some(schedule) = self.schedule_arc_opt(session_id) else {
            return false;
        };
        let snap = {
            let mut inner = schedule.inner.lock().unwrap();
            if inner.deleted || inner.snapshot.state != "running" {
                return false;
            }
            inner.snapshot.state = "idle".into();
            inner.snapshot.processed_layers = layers_at_start;
            inner.snapshot.last_error = None;
            inner.snapshot.last_summary = Some(summary.clone());
            inner.snapshot.last_updated_at = Some(now_ts());
            inner.cancel = None;
            inner.cancel_reason = None;
            inner.spawned = false;
            inner.snapshot.clone()
        };
        self.persist_schedule_snapshot(session_id, &snap);
        schedule.notify_all();
        true
    }

    fn mark_memory_update_failed(
        &self,
        session_id: i64,
        message: &str,
        keep_failed_state: bool,
    ) -> bool {
        let Some(schedule) = self.schedule_arc_opt(session_id) else {
            return false;
        };
        let snap = {
            let mut inner = schedule.inner.lock().unwrap();
            if inner.deleted
                || !matches!(inner.snapshot.state.as_str(), "pending" | "running")
            {
                return false;
            }
            inner.snapshot.state = if keep_failed_state {
                "failed".into()
            } else {
                "idle".into()
            };
            inner.snapshot.last_error = Some(message.to_string());
            inner.snapshot.last_updated_at = Some(now_ts());
            inner.cancel = None;
            inner.cancel_reason = None;
            inner.spawned = false;
            inner.snapshot.clone()
        };
        self.persist_schedule_snapshot(session_id, &snap);
        schedule.notify_all();
        true
    }

    /// 启动已标记为 pending 的后台自动整理任务（恢复后或刚触发时调用）。
    fn start_pending_runner(&self, session_id: i64) -> Result<(), String> {
        let schedule = self.schedule_session_arc(session_id)?;
        let request_id = {
            let mut inner = schedule.inner.lock().unwrap();
            if inner.deleted {
                return Err("会话不存在".into());
            }
            if inner.snapshot.state != "pending" || inner.spawned {
                return Ok(());
            }
            inner.spawned = true;
            let request_id = inner
                .snapshot
                .last_request_id
                .clone()
                .unwrap_or_else(|| self.next_auto_request_id(session_id));
            inner.snapshot.last_request_id = Some(request_id.clone());
            if inner.cancel.is_none() {
                inner.cancel = Some(Arc::new(AtomicBool::new(false)));
            }
            inner.cancel_reason = None;
            request_id
        };
        let snap = schedule.inner.lock().unwrap().snapshot.clone();
        self.persist_schedule_snapshot(session_id, &snap);
        let svc = self.clone();
        let request_for_error = request_id.clone();
        let spawn_result = std::thread::Builder::new()
            .name(format!("tfrock-memory-{session_id}"))
            .spawn(move || svc.run_auto_memory_update(session_id, request_id));
        if let Err(err) = spawn_result {
            let message = format!("无法启动记忆整理任务：{err}");
            let failed = self.mark_memory_update_failed(session_id, &message, true);
            if failed {
                self.emit_memory_update_failed(session_id, &request_for_error, &message);
            }
            return Err(message);
        }
        Ok(())
    }

    /// 后台自动整理线程主体：状态 running → 执行共享整理管线 → idle/failed，并通知等待中的发送。
    fn run_auto_memory_update(&self, session_id: i64, request_id: String) {
        let Ok(schedule) = self.schedule_session_arc(session_id) else {
            return;
        };
        let cancel = {
            let mut inner = schedule.inner.lock().unwrap();
            if inner.deleted {
                return;
            }
            if inner.snapshot.state != "pending" || inner.cancel_reason.is_some() {
                inner.spawned = false;
                return;
            }
            inner.snapshot.state = "running".into();
            inner.snapshot.last_request_id = Some(request_id.clone());
            inner.snapshot.last_updated_at = Some(now_ts());
            inner.spawned = true;
            if inner.cancel.is_none() {
                inner.cancel = Some(Arc::new(AtomicBool::new(false)));
            }
            inner.cancel.clone().unwrap()
        };
        let snap = schedule.inner.lock().unwrap().snapshot.clone();
        self.persist_schedule_snapshot(session_id, &snap);
        self.emit_memory_update_started(session_id, &request_id);

        let gate = self.memory_gate(session_id);
        let _guard = gate.lock().unwrap();
        {
            let inner = schedule.inner.lock().unwrap();
            if inner.deleted || inner.cancel_reason.is_some() {
                drop(inner);
                schedule.notify_all();
                return;
            }
        }
        let layers_at_start = match self.count_layers(session_id) {
            Ok(layers) => layers,
            Err(_) => {
                let mut inner = schedule.inner.lock().unwrap();
                inner.spawned = false;
                inner.cancel = None;
                drop(inner);
                schedule.notify_all();
                return;
            }
        };
        let result = self.run_memory_update_guarded(session_id, &request_id, cancel);
        {
            let inner = schedule.inner.lock().unwrap();
            if inner.deleted
                || inner.cancel_reason.is_some()
                || inner.snapshot.state != "running"
            {
                drop(inner);
                schedule.notify_all();
                return;
            }
        }
        match result {
            Ok(summary) => {
                if self.mark_memory_update_succeeded(session_id, layers_at_start, &summary) {
                    self.emit_memory_update_succeeded(session_id, &request_id, &summary);
                }
            }
            Err(message) => {
                if self.mark_memory_update_failed(session_id, &message, true) {
                    self.emit_memory_update_failed(session_id, &request_id, &message);
                }
            }
        }
        schedule.notify_all();
    }

    /// AI 回复持久化后检查累计层数是否达到自动整理间隔并触发后台整理。
    fn maybe_schedule_auto_update(&self, session_id: i64) {
        if require_memory_model_config(&self.inner.config_path).is_err() {
            return;
        }
        let interval = read_auto_interval_layers(&self.inner.config_path);
        let total = match self.count_layers(session_id) {
            Ok(total) => total,
            Err(_) => return,
        };
        let schedule = match self.schedule_session_arc(session_id) {
            Ok(schedule) => schedule,
            Err(_) => return,
        };
        let snap = {
            let mut inner = schedule.inner.lock().unwrap();
            if inner.deleted || inner.snapshot.state != "idle" {
                return;
            }
            let unprocessed = total.saturating_sub(inner.snapshot.processed_layers);
            if unprocessed < interval {
                return;
            }
            let request_id = self.next_auto_request_id(session_id);
            inner.snapshot.state = "pending".into();
            inner.snapshot.last_request_id = Some(request_id);
            inner.snapshot.last_error = None;
            inner.snapshot.last_updated_at = Some(now_ts());
            inner.cancel = Some(Arc::new(AtomicBool::new(false)));
            inner.cancel_reason = None;
            inner.spawned = false;
            inner.snapshot.clone()
        };
        self.persist_schedule_snapshot(session_id, &snap);
        let _ = self.start_pending_runner(session_id);
    }

    /// 重新生成成功后把最后 1 个来回（用户 + AI，共 2 层）重新视为未整理并按间隔检查。
    fn maybe_schedule_after_regenerate(&self, session_id: i64) {
        if require_memory_model_config(&self.inner.config_path).is_err() {
            return;
        }
        let total = match self.count_layers(session_id) {
            Ok(total) => total,
            Err(_) => return,
        };
        let schedule = match self.schedule_session_arc(session_id) {
            Ok(schedule) => schedule,
            Err(_) => return,
        };
        let changed = {
            let mut inner = schedule.inner.lock().unwrap();
            if inner.deleted || inner.snapshot.state != "idle" {
                return;
            }
            let next = inner
                .snapshot
                .processed_layers
                .min(total.saturating_sub(2));
            let changed = next != inner.snapshot.processed_layers;
            if changed {
                inner.snapshot.processed_layers = next;
                inner.snapshot.last_updated_at = Some(now_ts());
            }
            changed
        };
        if changed {
            let snap = schedule.inner.lock().unwrap().snapshot.clone();
            self.persist_schedule_snapshot(session_id, &snap);
        }
        self.maybe_schedule_auto_update(session_id);
    }

    /// 发送前等待自动/手动整理完成；失败或超时返回可重试/可跳过的错误状态。
    fn wait_for_memory_update_before_send(
        &self,
        session_id: i64,
        request_id: &str,
        cancel: &Arc<AtomicBool>,
        block_on_failed: bool,
    ) -> Result<(), String> {
        let schedule = self.schedule_session_arc(session_id)?;
        let deadline = Instant::now() + self.inner.memory_wait_timeout;
        loop {
            if cancel.load(Ordering::SeqCst) {
                return Err("已停止生成".into());
            }
            let (state, last_error, need_spawn, deleted) = {
                let inner = schedule.inner.lock().unwrap();
                (
                    inner.snapshot.state.clone(),
                    inner.snapshot.last_error.clone(),
                    inner.snapshot.state == "pending" && !inner.spawned,
                    inner.deleted,
                )
            };
            if deleted {
                return Err("会话不存在".into());
            }
            match state.as_str() {
                "idle" => return Ok(()),
                "failed" => {
                    if block_on_failed {
                        let detail = last_error.unwrap_or_else(|| "未知错误".into());
                        return Err(format!("记忆整理失败：{detail}"));
                    }
                    return Ok(());
                }
                "pending" => {
                    if need_spawn {
                        self.start_pending_runner(session_id)?;
                        continue;
                    }
                }
                "running" => {}
                _ => return Ok(()),
            }
            let mut inner = schedule.inner.lock().unwrap();
            if inner.deleted {
                return Err("会话不存在".into());
            }
            let now = Instant::now();
            if now >= deadline {
                if matches!(inner.snapshot.state.as_str(), "pending" | "running") {
                    let timeout_msg = "等待记忆整理超时，请重试更新或跳过本次整理".to_string();
                    let req_id = inner
                        .snapshot
                        .last_request_id
                        .clone()
                        .unwrap_or_else(|| request_id.to_string());
                    inner.snapshot.state = "failed".into();
                    inner.snapshot.last_error = Some(timeout_msg.clone());
                    inner.snapshot.last_updated_at = Some(now_ts());
                    inner.cancel_reason = Some("timeout".into());
                    inner.spawned = false;
                    if let Some(flag) = &inner.cancel {
                        flag.store(true, Ordering::SeqCst);
                    }
                    let snap = inner.snapshot.clone();
                    drop(inner);
                    self.persist_schedule_snapshot(session_id, &snap);
                    self.emit_memory_update_failed(session_id, &req_id, &timeout_msg);
                    schedule.notify_all();
                    return Err(format!("记忆整理失败：{timeout_msg}"));
                }
                drop(inner);
                continue;
            }
            let wait_duration = std::cmp::min(
                deadline.saturating_duration_since(now),
                Duration::from_millis(50),
            );
            let (guard, _) = schedule.cv.wait_timeout(inner, wait_duration).unwrap();
            drop(guard);
        }
    }

    /// 跳过当前待处理/失败的记忆整理：推进层基线，不再立即重试旧整理，也不阻塞下次发送。
    pub fn skip_pending_memory_update(&self, session_id: i64) -> Result<Value, String> {
        let schedule = self.schedule_session_arc(session_id)?;
        let total = self.count_layers(session_id)?;
        let snap = {
            let mut inner = schedule.inner.lock().unwrap();
            if inner.deleted {
                return Err("会话不存在".into());
            }
            match inner.snapshot.state.as_str() {
                "running" => return Err("记忆整理正在进行，无法跳过".into()),
                "failed" | "pending" => {
                    if let Some(flag) = inner.cancel.take() {
                        flag.store(true, Ordering::SeqCst);
                    }
                    inner.cancel_reason = Some("skipped".into());
                    inner.snapshot.state = "idle".into();
                    inner.snapshot.processed_layers = total;
                    inner.snapshot.last_error = None;
                    inner.snapshot.last_summary = None;
                    inner.snapshot.last_updated_at = Some(now_ts());
                    inner.snapshot.skipped_count += 1;
                    inner.spawned = false;
                    Some(inner.snapshot.clone())
                }
                _ => None,
            }
        };
        if let Some(snap) = snap {
            self.persist_schedule_snapshot(session_id, &snap);
            schedule.notify_all();
        }
        self.memory_schedule_state_value(session_id)
    }

    /// 重试失败的自动整理（同步执行；成功后更新层基线并清除失败状态）。
    pub fn retry_memory_update(&self, session_id: i64, request_id: &str) -> Result<Value, String> {
        let request_id = required(request_id, "请求标识不能为空")?;
        let schedule = self.schedule_session_arc(session_id)?;
        let cancel = {
            let mut inner = schedule.inner.lock().unwrap();
            if inner.deleted {
                return Err("会话不存在".into());
            }
            match inner.snapshot.state.as_str() {
                "failed" | "pending" => {}
                "running" => return Err("该会话正在整理记忆，请稍候再试".into()),
                _ => return Err("当前没有待重试的记忆整理".into()),
            }
            inner.snapshot.retry_count += 1;
            inner.snapshot.state = "running".into();
            inner.snapshot.last_request_id = Some(request_id.clone());
            inner.snapshot.last_error = None;
            inner.snapshot.last_updated_at = Some(now_ts());
            inner.cancel = Some(Arc::new(AtomicBool::new(false)));
            inner.cancel_reason = None;
            inner.spawned = true;
            inner.cancel.clone().unwrap()
        };
        let snap = schedule.inner.lock().unwrap().snapshot.clone();
        self.persist_schedule_snapshot(session_id, &snap);
        self.emit_memory_update_started(session_id, &request_id);

        let gate = self.memory_gate(session_id);
        let (result, layers_at_start) = {
            let _guard = gate.lock().unwrap();
            let deleted = {
                let inner = schedule.inner.lock().unwrap();
                inner.deleted || inner.cancel_reason.is_some()
            };
            if deleted {
                (Err("会话不存在".into()), 0usize)
            } else {
                match self.count_layers(session_id) {
                    Ok(layers) => (
                        self.run_memory_update_guarded(session_id, &request_id, cancel),
                        layers,
                    ),
                    Err(err) => (Err(err), 0usize),
                }
            }
        };
        match &result {
            Ok(summary) => {
                if !self.mark_memory_update_succeeded(session_id, layers_at_start, summary) {
                    return Err("会话不存在".into());
                }
                self.emit_memory_update_succeeded(session_id, &request_id, summary);
                Ok(summary.clone())
            }
            Err(message) => {
                if !self.mark_memory_update_failed(session_id, message, true) {
                    return Err("会话不存在".into());
                }
                self.emit_memory_update_failed(session_id, &request_id, message);
                Err(message.clone())
            }
        }
    }

    /// 立即用记忆模型整理某会话的记忆表（手动按钮；与自动整理共用同一管线与互斥）。
    ///
    /// 输入：9 张表清理规则 + 按参考窗口关键词生成的注入快照 + 最近 N 条消息
    /// （`ai.auto_ref_layers`，默认 3）；记忆模型可通过工具继续读取更多表。
    /// 成功后同步推进层基线，避免与自动整理重复处理同一批消息。
    pub fn update_memory_now(&self, session_id: i64, request_id: &str) -> Result<Value, String> {
        let request_id = required(request_id, "请求标识不能为空")?;
        let schedule = self.schedule_session_arc(session_id)?;
        let (was_failed, cancel) = {
            let mut inner = schedule.inner.lock().unwrap();
            if inner.deleted {
                return Err("会话不存在".into());
            }
            if matches!(inner.snapshot.state.as_str(), "pending" | "running") {
                return Err("该会话正在整理记忆，请稍候再试".into());
            }
            let was_failed = inner.snapshot.state == "failed";
            let cancel = Arc::new(AtomicBool::new(false));
            inner.snapshot.state = "running".into();
            inner.snapshot.last_request_id = Some(request_id.clone());
            inner.snapshot.last_updated_at = Some(now_ts());
            inner.cancel = Some(cancel.clone());
            inner.cancel_reason = None;
            inner.spawned = true;
            (was_failed, cancel)
        };
        let snap = schedule.inner.lock().unwrap().snapshot.clone();
        self.persist_schedule_snapshot(session_id, &snap);
        self.emit_memory_update_started(session_id, &request_id);

        let gate = self.memory_gate(session_id);
        let (result, layers_at_start) = {
            let _guard = gate.lock().unwrap();
            let deleted = {
                let inner = schedule.inner.lock().unwrap();
                inner.deleted || inner.cancel_reason.as_deref() == Some("deleted")
            };
            if deleted {
                (Err("会话不存在".into()), 0usize)
            } else {
                match self.count_layers(session_id) {
                    Ok(layers) => (
                        self.run_memory_update_guarded(session_id, &request_id, cancel),
                        layers,
                    ),
                    Err(err) => (Err(err), 0usize),
                }
            }
        };
        match &result {
            Ok(summary) => {
                if !self.mark_memory_update_succeeded(session_id, layers_at_start, summary) {
                    return Err("会话不存在".into());
                }
                self.emit_memory_update_succeeded(session_id, &request_id, summary);
                Ok(summary.clone())
            }
            Err(message) => {
                if !self.mark_memory_update_failed(session_id, message, was_failed) {
                    return Err("会话不存在".into());
                }
                self.emit_memory_update_failed(session_id, &request_id, message);
                Err(message.clone())
            }
        }
    }

    fn run_memory_update_guarded(
        &self,
        session_id: i64,
        request_id: &str,
        cancel: Arc<AtomicBool>,
    ) -> Result<Value, String> {
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.run_memory_update(session_id, request_id, cancel)
        })) {
            Ok(result) => result,
            Err(_) => Err("记忆整理任务异常中止，请重试".into()),
        }
    }

    fn run_memory_update(
        &self,
        session_id: i64,
        request_id: &str,
        cancel: Arc<AtomicBool>,
    ) -> Result<Value, String> {
        let cfg = require_memory_model_config(&self.inner.config_path)?;
        ensure_session_exists(&self.inner.conn.lock().unwrap(), session_id)?;
        let layers = read_auto_ref_layers(&self.inner.config_path);
        let all_messages = self.load_messages(session_id)?;
        if all_messages.is_empty() {
            return Err("当前会话还没有消息，无法整理记忆表".into());
        }
        let start = all_messages.len().saturating_sub(layers);
        let recent = &all_messages[start..];
        let keyword_context = recent
            .iter()
            .map(|row| row.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let snapshot = {
            let conn = self.inner.conn.lock().unwrap();
            memory::injection_text_for_session(&conn, session_id, &keyword_context)?
        };
        let recent_text = recent
            .iter()
            .map(|row| {
                let speaker = if row.role == "assistant" { "AI" } else { "用户" };
                format!("{speaker}：{}", row.content)
            })
            .collect::<Vec<_>>()
            .join("\n");
        let (system, user) = build_memory_update_prompt(
            memory::memory_rules_prompt(),
            &snapshot,
            &recent_text,
        );
        self.run_memory_model_loop(session_id, request_id, &cfg, system, user, cancel)
    }

    /// 记忆模型的工具调用循环：最多 `MAX_TOOL_ROUNDS` 轮，工具错误作为结果返回给模型继续。
    fn run_memory_model_loop(
        &self,
        session_id: i64,
        request_id: &str,
        cfg: &MemoryModelConfig,
        system_prompt: String,
        user_prompt: String,
        cancel: Arc<AtomicBool>,
    ) -> Result<Value, String> {
        let tools = memory::memory_all_tool_definitions();
        let mut messages = vec![
            ChatMessage::system(system_prompt),
            ChatMessage::new("user", user_prompt),
        ];
        let mut rounds = 0usize;
        let mut tool_calls = 0usize;
        let mut inserted = 0usize;
        let mut updated = 0usize;
        let mut deleted = 0usize;
        let mut model_content = String::new();
        loop {
            if cancel.load(Ordering::SeqCst) {
                return Err("记忆整理已取消".into());
            }
            let request = ChatRequest {
                base_url: cfg.base_url.clone(),
                model: cfg.model.clone(),
                api_key: cfg.api_key.clone(),
                messages: messages.clone(),
                tools: tools.clone(),
            };
            let result = self
                .inner
                .model
                .chat_stream(request, cancel.clone(), &mut |_event| {})?;
            if result.cancelled {
                return Err("记忆整理已取消".into());
            }
            if !result.content.trim().is_empty() {
                model_content = result.content.clone();
            }
            if result.tool_calls.is_empty() {
                return Ok(json!({
                    "ok": true,
                    "session_id": session_id,
                    "request_id": request_id,
                    "rounds": rounds,
                    "tool_calls": tool_calls,
                    "upserted": inserted + updated,
                    "inserted": inserted,
                    "updated": updated,
                    "deleted": deleted,
                    "summary": model_content.trim(),
                }));
            }
            rounds += 1;
            if rounds > MAX_TOOL_ROUNDS {
                return Err(format!(
                    "记忆整理工具调用已超过 {MAX_TOOL_ROUNDS} 轮上限，已停止；请检查模型是否正确结束工具调用。"
                ));
            }
            messages.push(ChatMessage {
                role: "assistant".into(),
                content: result.content.clone(),
                tool_calls: result.tool_calls.clone(),
                tool_call_id: None,
            });
            for call in &result.tool_calls {
                tool_calls += 1;
                let content = self.execute_memory_tool_call(session_id, call);
                if let Ok(value) = serde_json::from_str::<Value>(&content) {
                    if value.get("ok").and_then(Value::as_bool) == Some(true) {
                        if call.function.name == memory::TOOL_TABLE_UPSERT {
                            if let Some(rows) = value.get("rows").and_then(Value::as_array) {
                                for row in rows {
                                    if row.get("action").and_then(Value::as_str) == Some("updated") {
                                        updated += 1;
                                    } else {
                                        inserted += 1;
                                    }
                                }
                            }
                        } else if call.function.name == memory::TOOL_TABLE_DELETE {
                            deleted += value
                                .get("deleted")
                                .and_then(Value::as_array)
                                .map(Vec::len)
                                .unwrap_or(0);
                        }
                    }
                }
                messages.push(ChatMessage {
                    role: "tool".into(),
                    content,
                    tool_calls: Vec::new(),
                    tool_call_id: Some(call.id.clone()),
                });
            }
        }
    }

    /// 执行记忆模型工具：只读工具 + 写工具（普通整理权限）；错误转成模型可读结果。
    fn execute_memory_tool_call(&self, session_id: i64, call: &ToolCall) -> String {
        let result = parse_tool_arguments(&call.function.arguments).and_then(|args| {
            let conn = self.inner.conn.lock().unwrap();
            ensure_session_exists(&conn, session_id)?;
            if memory::is_memory_read_tool(&call.function.name) {
                memory::execute_memory_read_tool(&conn, session_id, &call.function.name, &args)
            } else if memory::is_memory_write_tool(&call.function.name) {
                memory::execute_memory_write_tool(
                    &conn,
                    session_id,
                    &call.function.name,
                    &args,
                    MemoryWriteMode::AiNormal,
                )
            } else {
                Err(format!(
                    "未知工具：{}；记忆模型可用工具：table_list、table_describe、table_read、table_upsert、table_delete",
                    call.function.name
                ))
            }
        });
        match result {
            Ok(value) => value.to_string(),
            Err(err) => json!({ "ok": false, "error": err }).to_string(),
        }
    }

    pub fn messages(&self, session_id: i64) -> Result<Value, String> {
        {
            let conn = self.inner.conn.lock().unwrap();
            let exists: Option<i64> = conn
                .query_row("SELECT id FROM sessions WHERE id = ?1", [session_id], |row| {
                    row.get(0)
                })
                .optional()
                .map_err(|e| format!("读取会话失败：{e}"))?;
            if exists.is_none() {
                return Err("会话不存在".into());
            }
        }
        let rows = self.load_messages(session_id)?;
        Ok(json!({
            "session_id": session_id,
            "messages": rows.iter().map(MessageRow::to_json).collect::<Vec<_>>(),
        }))
    }

    fn session_context(&self, session_id: i64) -> Result<SessionContext, String> {
        let conn = self.inner.conn.lock().unwrap();
        let row = conn
            .query_row(
                "SELECT p.content, w.content
                 FROM sessions s
                 JOIN personas p ON p.id = s.persona_id
                 LEFT JOIN worldbooks w ON w.id = s.worldbook_id
                 WHERE s.id = ?1",
                [session_id],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?)),
            )
            .optional()
            .map_err(|e| format!("读取会话失败：{e}"))?;
        let Some((persona, worldbook)) = row else {
            return Err("会话不存在".into());
        };
        let persona = persona.trim().to_string();
        if persona.is_empty() {
            return Err("会话的人设内容为空，请先在设置中填写人设".into());
        }
        Ok(SessionContext {
            persona,
            worldbook: worldbook
                .map(|content| content.trim().to_string())
                .filter(|content| !content.is_empty()),
        })
    }

    fn load_messages(&self, session_id: i64) -> Result<Vec<MessageRow>, String> {
        let conn = self.inner.conn.lock().unwrap();
        conn.prepare(
            "SELECT id, role, content, created_at
             FROM messages WHERE session_id = ?1 ORDER BY id ASC",
        )
        .and_then(|mut stmt| {
            stmt.query_map([session_id], |row| {
                Ok(MessageRow {
                    id: row.get(0)?,
                    role: row.get(1)?,
                    content: row.get(2)?,
                    created_at: row.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
        })
        .map_err(|e| format!("读取消息失败：{e}"))
    }

    fn insert_message(&self, session_id: i64, role: &str, content: &str) -> Result<i64, String> {
        let conn = self.inner.conn.lock().unwrap();
        let ts = now_ts();
        conn.execute(
            "INSERT INTO messages (session_id, role, content, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?4)",
            rusqlite::params![session_id, role, content, ts],
        )
        .map_err(|e| format!("保存消息失败：{e}"))?;
        Ok(conn.last_insert_rowid())
    }

    fn delete_message(&self, message_id: i64) -> Result<(), String> {
        let conn = self.inner.conn.lock().unwrap();
        conn.execute("DELETE FROM messages WHERE id = ?1", [message_id])
            .map_err(|e| format!("回滚消息失败：{e}"))?;
        Ok(())
    }

    fn update_message_content(&self, message_id: i64, content: &str) -> Result<(), String> {
        let conn = self.inner.conn.lock().unwrap();
        let changed = conn
            .execute(
                "UPDATE messages SET content = ?1, updated_at = ?2 WHERE id = ?3",
                rusqlite::params![content, now_ts(), message_id],
            )
            .map_err(|e| format!("更新消息失败：{e}"))?;
        if changed == 0 {
            return Err("消息不存在".into());
        }
        Ok(())
    }

    fn begin_generation(
        &self,
        session_id: i64,
        request_id: &str,
        cancel: Arc<AtomicBool>,
    ) -> Result<u64, String> {
        let mut active = self.inner.active.lock().unwrap();
        if active.contains_key(&session_id) {
            return Err("该会话正在生成回复，请先停止生成".into());
        }
        let token = self.inner.next_generation.fetch_add(1, Ordering::SeqCst);
        active.insert(
            session_id,
            ActiveGeneration {
                cancel,
                request_id: request_id.to_string(),
                token,
            },
        );
        Ok(token)
    }

    fn end_generation(&self, session_id: i64, token: u64) {
        let mut active = self.inner.active.lock().unwrap();
        if active.get(&session_id).map(|generation| generation.token) == Some(token) {
            active.remove(&session_id);
        }
    }

    fn build_request(
        &self,
        cfg: &MainModelConfig,
        context: &SessionContext,
        history: &[MessageRow],
        skill: &str,
        memory_injection: &str,
    ) -> ChatRequest {
        let mut messages = vec![ChatMessage::system(build_system_prompt(
            &SystemPromptParts {
                skill: Some(skill),
                persona: &context.persona,
                worldbook: context.worldbook.as_deref(),
                memory_rules: Some(memory::memory_rules_prompt()),
                memory_injection: Some(memory_injection),
                memory_conflict_rules: Some(memory::MEMORY_CONFLICT_RULES),
            },
        ))];
        let conversation: Vec<ChatMessage> = history
            .iter()
            .map(|row| ChatMessage::new(row.role.clone(), row.content.clone()))
            .collect();
        messages.extend(conversation_window(&conversation).iter().cloned());
        ChatRequest {
            base_url: cfg.base_url.clone(),
            model: cfg.model.clone(),
            api_key: cfg.api_key.clone(),
            messages,
            tools: main_tool_definitions(),
        }
    }

    fn stream_request(
        &self,
        session_id: i64,
        request_id: &str,
        request: ChatRequest,
        cancel: Arc<AtomicBool>,
    ) -> Result<ChatResult, String> {
        let sink = &self.inner.events;
        let mut on_event = |event: StreamEvent| {
            if let StreamEvent::ContentDelta(content) = event {
                sink.emit(AiEvent::Delta {
                    session_id,
                    request_id: request_id.to_string(),
                    content,
                });
            }
        };
        self.inner.model.chat_stream(request, cancel, &mut on_event)
    }

    /// 把模型返回的工具调用交给共享工具层执行；任何失败都转成模型可读的工具结果文本。
    fn execute_tool_call(&self, session_id: i64, call: &ToolCall) -> String {
        let result = parse_tool_arguments(&call.function.arguments).and_then(|args| {
            if memory::is_memory_read_tool(&call.function.name) {
                let conn = self.inner.conn.lock().unwrap();
                memory::execute_memory_read_tool(&conn, session_id, &call.function.name, &args)
            } else {
                execute_toy_tool(self.inner.device.as_ref(), &call.function.name, &args)
            }
        });
        match result {
            Ok(value) => value.to_string(),
            Err(err) => json!({ "ok": false, "error": err }).to_string(),
        }
    }

    /// 流式工具调用循环：累加所有轮次的正文，最多执行 `MAX_TOOL_ROUNDS` 轮工具调用。
    fn run_tool_loop(
        &self,
        session_id: i64,
        request_id: &str,
        cfg: &MainModelConfig,
        context: &SessionContext,
        history: &[MessageRow],
        current_input: &str,
        cancel: Arc<AtomicBool>,
    ) -> Result<ChatResult, String> {
        let skill = read_skill(&self.inner.config_path);
        let conversation: Vec<ChatMessage> = history
            .iter()
            .map(|row| ChatMessage::new(row.role.clone(), row.content.clone()))
            .collect();
        let window = conversation_window(&conversation);
        let mut keyword_context = window
            .iter()
            .map(|message| message.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let trimmed_input = current_input.trim();
        if !trimmed_input.is_empty() {
            keyword_context.push('\n');
            keyword_context.push_str(trimmed_input);
        }
        let memory_injection = self.memory_injection_text(session_id, &keyword_context)?;
        let base = self.build_request(cfg, context, history, &skill, &memory_injection);
        let tools = base.tools;
        let mut messages = base.messages;
        let mut accumulated = String::new();
        let mut rounds = 0usize;

        loop {
            if cancel.load(Ordering::SeqCst) {
                return Ok(ChatResult {
                    content: accumulated,
                    cancelled: true,
                    ..Default::default()
                });
            }
            let request = ChatRequest {
                base_url: cfg.base_url.clone(),
                model: cfg.model.clone(),
                api_key: cfg.api_key.clone(),
                messages: messages.clone(),
                tools: tools.clone(),
            };
            let result = self.stream_request(session_id, request_id, request, cancel.clone())?;
            accumulated.push_str(&result.content);
            if result.cancelled {
                // 中断时不提交不完整的工具调用。
                return Ok(ChatResult {
                    content: accumulated,
                    cancelled: true,
                    finish_reason: result.finish_reason,
                    tool_calls: Vec::new(),
                });
            }
            if result.tool_calls.is_empty() {
                return Ok(ChatResult {
                    content: accumulated,
                    cancelled: false,
                    finish_reason: result.finish_reason,
                    tool_calls: Vec::new(),
                });
            }
            rounds += 1;
            if rounds > MAX_TOOL_ROUNDS {
                return Err(format!(
                    "工具调用已超过 {MAX_TOOL_ROUNDS} 轮上限，已停止生成；请检查模型是否正确结束工具调用。"
                ));
            }
            if cancel.load(Ordering::SeqCst) {
                return Ok(ChatResult {
                    content: accumulated,
                    cancelled: true,
                    ..Default::default()
                });
            }
            messages.push(ChatMessage {
                role: "assistant".into(),
                content: result.content.clone(),
                tool_calls: result.tool_calls.clone(),
                tool_call_id: None,
            });
            for call in &result.tool_calls {
                if cancel.load(Ordering::SeqCst) {
                    return Ok(ChatResult {
                        content: accumulated,
                        cancelled: true,
                        ..Default::default()
                    });
                }
                let tool_content = self.execute_tool_call(session_id, call);
                messages.push(ChatMessage {
                    role: "tool".into(),
                    content: tool_content,
                    tool_calls: Vec::new(),
                    tool_call_id: Some(call.id.clone()),
                });
            }
        }
    }

    /// 发送一条用户消息并流式获取 AI 回复，完成后返回最新消息快照。
    pub fn send_message(
        &self,
        session_id: i64,
        text: &str,
        request_id: &str,
    ) -> Result<Value, String> {
        let content = required(text, "消息不能为空")?;
        let request_id = required(request_id, "请求标识不能为空")?;
        let context = self.session_context(session_id)?;
        let cfg = require_model_config(&self.inner.config_path)?;
        let cancel = Arc::new(AtomicBool::new(false));
        let token = self.begin_generation(session_id, &request_id, cancel.clone())?;

        if let Err(err) =
            self.wait_for_memory_update_before_send(session_id, &request_id, &cancel, true)
        {
            self.end_generation(session_id, token);
            self.inner.events.emit(AiEvent::Error {
                session_id,
                request_id,
                message: err.clone(),
            });
            return Err(err);
        }
        if cancel.load(Ordering::SeqCst) {
            self.end_generation(session_id, token);
            let err = "已停止生成".to_string();
            self.inner.events.emit(AiEvent::Error {
                session_id,
                request_id,
                message: err.clone(),
            });
            return Err(err);
        }

        let user_message_id = match self.insert_message(session_id, "user", &content) {
            Ok(id) => id,
            Err(err) => {
                self.end_generation(session_id, token);
                return Err(err);
            }
        };

        let finish_error = |err: String| -> Result<Value, String> {
            let rollback = self.delete_message(user_message_id);
            self.end_generation(session_id, token);
            let message = match rollback {
                Ok(()) => err,
                Err(rollback_err) => format!("{err}（{rollback_err}）"),
            };
            self.inner.events.emit(AiEvent::Error {
                session_id,
                request_id: request_id.clone(),
                message: message.clone(),
            });
            Err(message)
        };

        let history = match self.load_messages(session_id) {
            Ok(rows) => rows,
            Err(err) => return finish_error(err),
        };
        let result = self.run_tool_loop(
            session_id,
            &request_id,
            &cfg,
            &context,
            &history,
            &content,
            cancel,
        );
        match result {
            Ok(result) if result.cancelled => {
                let partial = result.content;
                let assistant_id = if partial.is_empty() {
                    None
                } else {
                    match self.insert_message(session_id, "assistant", &partial) {
                        Ok(id) => Some(id),
                        Err(err) => return finish_error(err),
                    }
                };
                if assistant_id.is_some() {
                    self.maybe_schedule_auto_update(session_id);
                }
                self.end_generation(session_id, token);
                self.inner.events.emit(AiEvent::Done {
                    session_id,
                    request_id,
                    content: partial,
                    cancelled: true,
                    message_id: assistant_id,
                });
                self.messages(session_id)
            }
            Ok(result) => {
                let assistant_id =
                    match self.insert_message(session_id, "assistant", &result.content) {
                        Ok(id) => id,
                        Err(err) => return finish_error(err),
                    };
                self.maybe_schedule_auto_update(session_id);
                self.end_generation(session_id, token);
                self.inner.events.emit(AiEvent::Done {
                    session_id,
                    request_id,
                    content: result.content,
                    cancelled: false,
                    message_id: Some(assistant_id),
                });
                self.messages(session_id)
            }
            Err(err) => finish_error(err),
        }
    }

    /// 重新生成最后一条 AI 回复；失败时保留原回复。
    pub fn regenerate_last(&self, session_id: i64, request_id: &str) -> Result<Value, String> {
        let request_id = required(request_id, "请求标识不能为空")?;
        let context = self.session_context(session_id)?;
        let cfg = require_model_config(&self.inner.config_path)?;
        let history = self.load_messages(session_id)?;
        let old_message = match history.last() {
            Some(row) if row.role == "assistant" => row.clone(),
            _ => return Err("没有可重新生成的 AI 回复".into()),
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let token = self.begin_generation(session_id, &request_id, cancel.clone())?;

        let finish_error = |err: String| -> Result<Value, String> {
            self.end_generation(session_id, token);
            self.inner.events.emit(AiEvent::Error {
                session_id,
                request_id: request_id.clone(),
                message: err.clone(),
            });
            Err(err)
        };
        if let Err(err) =
            self.wait_for_memory_update_before_send(session_id, &request_id, &cancel, false)
        {
            return finish_error(err);
        }
        if cancel.load(Ordering::SeqCst) {
            return finish_error("已停止生成".into());
        }

        let prior_history = &history[..history.len() - 1];
        let current_input = prior_history
            .iter()
            .rev()
            .find(|row| row.role == "user")
            .map(|row| row.content.clone())
            .unwrap_or_default();
        let result = self.run_tool_loop(
            session_id,
            &request_id,
            &cfg,
            &context,
            prior_history,
            &current_input,
            cancel,
        );
        match result {
            Ok(result) if result.cancelled => {
                let partial = result.content;
                if partial.is_empty() {
                    self.end_generation(session_id, token);
                    self.inner.events.emit(AiEvent::Done {
                        session_id,
                        request_id,
                        content: old_message.content.clone(),
                        cancelled: true,
                        message_id: Some(old_message.id),
                    });
                    return self.messages(session_id);
                }
                if let Err(err) = self.update_message_content(old_message.id, &partial) {
                    return finish_error(err);
                }
                self.maybe_schedule_after_regenerate(session_id);
                self.end_generation(session_id, token);
                self.inner.events.emit(AiEvent::Done {
                    session_id,
                    request_id,
                    content: partial,
                    cancelled: true,
                    message_id: Some(old_message.id),
                });
                self.messages(session_id)
            }
            Ok(result) => {
                if let Err(err) = self.update_message_content(old_message.id, &result.content) {
                    return finish_error(err);
                }
                self.maybe_schedule_after_regenerate(session_id);
                self.end_generation(session_id, token);
                self.inner.events.emit(AiEvent::Done {
                    session_id,
                    request_id,
                    content: result.content,
                    cancelled: false,
                    message_id: Some(old_message.id),
                });
                self.messages(session_id)
            }
            Err(err) => finish_error(err),
        }
    }

    /// 请求中止当前生成；已生成的部分由发送流程保留。没有生成时安全返回。
    pub fn stop_generation(&self, session_id: i64) -> Result<Value, String> {
        let stopped = {
            let active = self.inner.active.lock().unwrap();
            match active.get(&session_id) {
                Some(generation) => {
                    generation.cancel.store(true, Ordering::SeqCst);
                    Some(generation.request_id.clone())
                }
                None => None,
            }
        };
        Ok(json!({
            "session_id": session_id,
            "stopped": stopped.is_some(),
            "request_id": stopped,
        }))
    }
}

fn init_schedule_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS memory_schedule_state (
             session_id INTEGER PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
             state TEXT NOT NULL DEFAULT 'idle',
             processed_layers INTEGER NOT NULL DEFAULT 0,
             last_error TEXT,
             last_request_id TEXT,
             last_summary TEXT,
             last_updated_at INTEGER,
             retry_count INTEGER NOT NULL DEFAULT 0,
             skipped_count INTEGER NOT NULL DEFAULT 0
         );",
    )
    .map_err(|e| format!("初始化记忆整理调度表失败：{e}"))
}

fn init_schedule_row_for_session(conn: &Connection, session_id: i64) -> Result<(), String> {
    conn.execute(
        "INSERT OR IGNORE INTO memory_schedule_state (session_id, state, processed_layers)
         VALUES (?1, 'idle', 0)",
        [session_id],
    )
    .map_err(|e| format!("初始化会话记忆调度状态失败：{e}"))?;
    Ok(())
}

fn load_schedule_snapshot(conn: &Connection, session_id: i64) -> Result<ScheduleSnapshot, String> {
    conn.query_row(
        "SELECT state, processed_layers, last_error, last_request_id, last_summary,
                last_updated_at, retry_count, skipped_count
         FROM memory_schedule_state WHERE session_id = ?1",
        [session_id],
        |row| {
            let summary_text: Option<String> = row.get(4)?;
            Ok(ScheduleSnapshot {
                state: row.get(0)?,
                processed_layers: row.get::<_, i64>(1)?.max(0) as usize,
                last_error: row.get(2)?,
                last_request_id: row.get(3)?,
                last_summary: summary_text.and_then(|text| serde_json::from_str(&text).ok()),
                last_updated_at: row.get(5)?,
                retry_count: row.get::<_, i64>(6)?.max(0) as u64,
                skipped_count: row.get::<_, i64>(7)?.max(0) as u64,
            })
        },
    )
    .optional()
    .map_err(|e| format!("读取会话记忆调度状态失败：{e}"))?
    .ok_or_else(|| "会话不存在".into())
}

fn recover_schedule_rows(conn: &Connection, config_path: &Path) -> Result<(), String> {
    conn.execute(
        "INSERT OR IGNORE INTO memory_schedule_state (session_id, state, processed_layers)
         SELECT id, 'idle', 0 FROM sessions",
        [],
    )
    .map_err(|e| format!("初始化会话记忆调度状态失败：{e}"))?;
    // 重启时把未完成的 running 状态降级为 pending（可在下次发送前重新执行）。
    conn.execute(
        "UPDATE memory_schedule_state
         SET state = 'pending', last_updated_at = ?1
         WHERE state = 'running'",
        [now_ts()],
    )
    .map_err(|e| format!("恢复记忆整理调度状态失败：{e}"))?;
    // 仅在记忆模型已配置时，把重启前漏触发且累计层数已达间隔的空闲会话标为 pending。
    if require_memory_model_config(config_path).is_ok() {
        let interval = read_auto_interval_layers(config_path) as i64;
        let eligible: Vec<i64> = {
            let mut stmt = conn
                .prepare(
                    "SELECT s.id FROM sessions s
                     JOIN memory_schedule_state ms ON ms.session_id = s.id
                     WHERE ms.state = 'idle'
                       AND (
                         (SELECT COUNT(*) FROM messages m WHERE m.session_id = s.id)
                         - ms.processed_layers
                       ) >= ?1",
                )
                .map_err(|e| format!("检查记忆整理调度状态失败：{e}"))?;
            let rows = stmt
                .query_map([interval], |row| row.get::<_, i64>(0))
                .map_err(|e| format!("检查记忆整理调度状态失败：{e}"))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(|e| format!("检查记忆整理调度状态失败：{e}"))?
        };
        for session_id in eligible {
            conn.execute(
                "UPDATE memory_schedule_state
                 SET state = 'pending', last_error = NULL, last_request_id = NULL, last_updated_at = ?1
                 WHERE session_id = ?2 AND state = 'idle'",
                rusqlite::params![now_ts(), session_id],
            )
            .map_err(|e| format!("恢复记忆整理调度状态失败：{e}"))?;
        }
    }
    Ok(())
}

fn load_schedule_runtimes(
    conn: &Connection,
) -> Result<HashMap<i64, Arc<ScheduleSession>>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT session_id, state, processed_layers, last_error, last_request_id, last_summary,
                    last_updated_at, retry_count, skipped_count
             FROM memory_schedule_state",
        )
        .map_err(|e| format!("读取会话记忆调度状态失败：{e}"))?;
    let rows = stmt
        .query_map([], |row| {
            let session_id: i64 = row.get(0)?;
            let summary_text: Option<String> = row.get(5)?;
            Ok((
                session_id,
                ScheduleSnapshot {
                    state: row.get(1)?,
                    processed_layers: row.get::<_, i64>(2)?.max(0) as usize,
                    last_error: row.get(3)?,
                    last_request_id: row.get(4)?,
                    last_summary: summary_text.and_then(|text| serde_json::from_str(&text).ok()),
                    last_updated_at: row.get(6)?,
                    retry_count: row.get::<_, i64>(7)?.max(0) as u64,
                    skipped_count: row.get::<_, i64>(8)?.max(0) as u64,
                },
            ))
        })
        .map_err(|e| format!("读取会话记忆调度状态失败：{e}"))?;
    let mut map = HashMap::new();
    for row in rows {
        let (session_id, snapshot) =
            row.map_err(|e| format!("读取会话记忆调度状态失败：{e}"))?;
        map.insert(session_id, Arc::new(ScheduleSession::new(snapshot)));
    }
    Ok(map)
}

fn ensure_session_exists(conn: &Connection, session_id: i64) -> Result<(), String> {
    let exists: Option<i64> = conn
        .query_row("SELECT id FROM sessions WHERE id = ?1", [session_id], |row| {
            row.get(0)
        })
        .optional()
        .map_err(|e| format!("读取会话失败：{e}"))?;
    if exists.is_none() {
        return Err("会话不存在".into());
    }
    Ok(())
}

fn main_tool_definitions() -> Vec<Value> {
    let mut definitions = toy_tool_definitions();
    definitions.extend(memory::memory_tool_definitions());
    definitions
}

fn required(value: &str, message: &str) -> Result<String, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        Err(message.into())
    } else {
        Ok(trimmed.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model_client::ToolFunction;
    use crate::tools::{DeviceCall, RecordingDevice};
    use std::path::{Path, PathBuf};
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TempEnv {
        dir: PathBuf,
    }

    impl TempEnv {
        fn new(tag: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let dir = std::env::temp_dir()
                .join(format!("tfrock-ai-{tag}-{}-{nanos}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            TempEnv { dir }
        }

        fn db(&self) -> PathBuf {
            self.dir.join("ai.db")
        }

        fn config(&self) -> PathBuf {
            self.dir.join("config.json")
        }
    }

    impl Drop for TempEnv {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn service(env: &TempEnv) -> AiService {
        AiService::new(env.db(), env.config()).unwrap()
    }

    fn read_config(path: &Path) -> Value {
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn fresh_state_and_main_model_settings_persist_without_clobbering_service_config() {
        let env = TempEnv::new("settings");
        std::fs::write(
            env.config(),
            r#"{"port": 9001, "api_key": "service-key-123", "extra": "keep"}"#,
        )
        .unwrap();

        let svc = service(&env);
        let state = svc.get_state().unwrap();
        assert_eq!(
            state["main_model"],
            json!({"base_url": "", "model": "", "api_key": ""})
        );
        assert!(state["personas"].as_array().unwrap().is_empty());
        assert!(state["worldbooks"].as_array().unwrap().is_empty());
        assert!(state["sessions"].as_array().unwrap().is_empty());

        let state = svc
            .set_main_model(" https://api.example.com/v1 ", " test-model ", " test-key ")
            .unwrap();
        assert_eq!(
            state["main_model"],
            json!({
                "base_url": "https://api.example.com/v1",
                "model": "test-model",
                "api_key": "test-key"
            })
        );

        let reopened = service(&env);
        assert_eq!(
            reopened.get_state().unwrap()["main_model"],
            json!({
                "base_url": "https://api.example.com/v1",
                "model": "test-model",
                "api_key": "test-key"
            })
        );

        let cfg = read_config(&env.config());
        assert_eq!(cfg["port"], 9001);
        assert_eq!(cfg["api_key"], "service-key-123");
        assert_eq!(cfg["extra"], "keep");
    }

    #[test]
    fn persona_and_worldbook_crud_validates_and_persists() {
        let env = TempEnv::new("crud");
        let svc = service(&env);

        assert!(svc.create_persona("  ", "内容").is_err());
        assert!(svc.create_persona("名字", "  ").is_err());
        let state = svc.create_persona(" 女仆 ", "你是女仆").unwrap();
        assert_eq!(state["personas"][0]["name"], "女仆");
        assert_eq!(state["personas"][0]["content"], "你是女仆");
        let pid = state["personas"][0]["id"].as_i64().unwrap();

        let state = svc.update_persona(pid, " 女仆长 ", "更新后的设定").unwrap();
        assert_eq!(state["personas"][0]["name"], "女仆长");
        assert_eq!(state["personas"][0]["content"], "更新后的设定");
        assert!(svc.update_persona(pid, "", "x").is_err());
        assert!(svc.update_persona(999_999, "x", "y").is_err());

        assert!(svc.create_worldbook(" ", "内容").is_err());
        assert!(svc.create_worldbook("学园", "  ").is_err());
        let state = svc.create_worldbook(" 学园 ", "魔法学园").unwrap();
        assert_eq!(state["worldbooks"][0]["name"], "学园");
        let wid = state["worldbooks"][0]["id"].as_i64().unwrap();
        let state = svc.update_worldbook(wid, "学园都市", "更新世界").unwrap();
        assert_eq!(state["worldbooks"][0]["name"], "学园都市");
        assert_eq!(state["worldbooks"][0]["content"], "更新世界");
        assert!(svc.update_worldbook(wid, "", "x").is_err());
        assert!(svc.update_worldbook(wid, "x", "  ").is_err());
        assert!(svc.update_worldbook(999_999, "x", "y").is_err());

        let reopened = service(&env);
        let state = reopened.get_state().unwrap();
        assert_eq!(state["personas"][0]["content"], "更新后的设定");
        assert_eq!(state["worldbooks"][0]["name"], "学园都市");

        let state = reopened.delete_worldbook(wid).unwrap();
        assert!(state["worldbooks"].as_array().unwrap().is_empty());
        assert!(reopened.delete_worldbook(wid).is_err());
        let state = reopened.delete_persona(pid).unwrap();
        assert!(state["personas"].as_array().unwrap().is_empty());
        assert!(reopened.delete_persona(pid).is_err());
    }

    #[test]
    fn session_lifecycle_live_references_and_reference_protection() {
        let env = TempEnv::new("sessions");
        let svc = service(&env);

        assert!(svc.create_session(None, 1, None).is_err());
        let state = svc.create_persona("爱丽丝", "人设A").unwrap();
        let pid = state["personas"][0]["id"].as_i64().unwrap();
        assert!(svc.create_session(Some("测试"), pid, Some(999)).is_err());

        let state = svc.create_session(None, pid, None).unwrap();
        assert_eq!(state["sessions"][0]["name"], "新会话");
        assert_eq!(state["sessions"][0]["persona_id"], pid);
        assert!(state["sessions"][0]["worldbook_id"].is_null());
        assert_eq!(state["sessions"][0]["persona_name"], "爱丽丝");
        let sid = state["sessions"][0]["id"].as_i64().unwrap();

        let state = svc.create_worldbook("学园", "世界A").unwrap();
        let wid = state["worldbooks"][0]["id"].as_i64().unwrap();
        let state = svc.create_session(Some(" 日常 "), pid, Some(wid)).unwrap();
        assert_eq!(state["sessions"][1]["name"], "日常");
        assert_eq!(state["sessions"][1]["worldbook_name"], "学园");
        let sid2 = state["sessions"][1]["id"].as_i64().unwrap();

        let state = svc.update_persona(pid, "爱丽丝改", "人设B").unwrap();
        assert_eq!(state["personas"][0]["content"], "人设B");
        assert!(state["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["persona_name"] == "爱丽丝改"));
        let state = svc.update_worldbook(wid, "新学园", "世界B").unwrap();
        assert_eq!(state["worldbooks"][0]["content"], "世界B");
        assert_eq!(state["sessions"][1]["worldbook_name"], "新学园");

        let err = svc.delete_persona(pid).unwrap_err();
        assert!(err.contains("引用"), "unexpected error: {err}");
        let err = svc.delete_worldbook(wid).unwrap_err();
        assert!(err.contains("引用"), "unexpected error: {err}");

        let state = svc.rename_session(sid, " 重命名 ").unwrap();
        assert_eq!(state["sessions"][0]["name"], "重命名");
        assert!(svc.rename_session(sid, " ").is_err());
        assert!(svc.rename_session(999_999, "x").is_err());

        let reopened = service(&env);
        let state = reopened.get_state().unwrap();
        assert_eq!(state["sessions"][0]["name"], "重命名");
        assert_eq!(state["sessions"][1]["persona_name"], "爱丽丝改");

        let state = reopened.delete_session(sid).unwrap();
        assert_eq!(state["sessions"].as_array().unwrap().len(), 1);
        assert!(reopened.delete_session(sid).is_err());
        assert!(reopened.delete_persona(pid).is_err());
        let state = reopened.delete_session(sid2).unwrap();
        assert!(state["sessions"].as_array().unwrap().is_empty());
        let state = reopened.delete_worldbook(wid).unwrap();
        assert!(state["worldbooks"].as_array().unwrap().is_empty());
        let state = reopened.delete_persona(pid).unwrap();
        assert!(state["personas"].as_array().unwrap().is_empty());
    }

    #[derive(Clone)]
    struct ScriptToolCall {
        id: String,
        name: String,
        arguments_parts: Vec<String>,
    }

    fn tool_call(id: &str, name: &str, arguments: &str) -> ScriptToolCall {
        ScriptToolCall {
            id: id.to_string(),
            name: name.to_string(),
            arguments_parts: vec![arguments.to_string()],
        }
    }

    struct TestGate {
        open: Mutex<bool>,
        cv: Condvar,
    }

    impl TestGate {
        fn new() -> Arc<Self> {
            Arc::new(TestGate {
                open: Mutex::new(false),
                cv: Condvar::new(),
            })
        }

        fn release(&self) {
            *self.open.lock().unwrap() = true;
            self.cv.notify_all();
        }

        /// 阻塞直到放行或取消；返回是否被取消。
        fn wait(&self, cancel: &Arc<AtomicBool>) -> bool {
            let deadline = Instant::now() + Duration::from_secs(5);
            let mut open = self.open.lock().unwrap();
            while !*open && !cancel.load(Ordering::SeqCst) {
                if Instant::now() >= deadline {
                    break;
                }
                let (guard, _) = self.cv.wait_timeout(open, Duration::from_millis(10)).unwrap();
                open = guard;
            }
            cancel.load(Ordering::SeqCst)
        }
    }

    enum Script {
        Chunks(Vec<String>),
        Gate {
            gate: Arc<TestGate>,
            inner: Box<Script>,
        },
        ToolCalls {
            content: Vec<String>,
            calls: Vec<ScriptToolCall>,
        },
        ToolCallWaitForCancel {
            before: String,
            call_id: String,
            name: String,
            partial_args: String,
        },
        WaitForCancel {
            before: String,
        },
        Fail {
            before: Vec<String>,
            error: String,
        },
    }

    struct ScriptedModel {
        scripts: Mutex<std::collections::VecDeque<Script>>,
        requests: Mutex<Vec<ChatRequest>>,
    }

    impl ScriptedModel {
        fn new(scripts: Vec<Script>) -> Self {
            ScriptedModel {
                scripts: Mutex::new(scripts.into_iter().collect()),
                requests: Mutex::new(Vec::new()),
            }
        }

        fn requests(&self) -> Vec<ChatRequest> {
            self.requests.lock().unwrap().clone()
        }
    }

    impl ModelClient for ScriptedModel {
        fn chat_stream(
            &self,
            request: ChatRequest,
            cancel: Arc<AtomicBool>,
            on_event: &mut (dyn FnMut(StreamEvent) + Send),
        ) -> Result<crate::model_client::ChatResult, String> {
            self.requests.lock().unwrap().push(request);
            let mut script = self
                .scripts
                .lock()
                .unwrap()
                .pop_front()
                .expect("scripted model ran out of scripts");
            while let Script::Gate { gate, inner } = script {
                if gate.wait(&cancel) {
                    return Ok(crate::model_client::ChatResult {
                        cancelled: true,
                        ..Default::default()
                    });
                }
                script = *inner;
            }
            match script {
                Script::Gate { .. } => unreachable!("gate handled above"),
                Script::Chunks(chunks) => {
                    let mut content = String::new();
                    for chunk in chunks {
                        if cancel.load(Ordering::SeqCst) {
                            return Ok(crate::model_client::ChatResult {
                                content,
                                cancelled: true,
                                ..Default::default()
                            });
                        }
                        content.push_str(&chunk);
                        on_event(StreamEvent::ContentDelta(chunk));
                    }
                    Ok(crate::model_client::ChatResult {
                        content,
                        finish_reason: Some("stop".into()),
                        ..Default::default()
                    })
                }
                Script::WaitForCancel { before } => {
                    on_event(StreamEvent::ContentDelta(before.clone()));
                    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
                    while !cancel.load(Ordering::SeqCst) {
                        if std::time::Instant::now() > deadline {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                    let cancelled = cancel.load(Ordering::SeqCst);
                    Ok(crate::model_client::ChatResult {
                        content: before,
                        cancelled,
                        finish_reason: if cancelled { None } else { Some("stop".into()) },
                        ..Default::default()
                    })
                }
                Script::Fail { before, error } => {
                    for chunk in before {
                        on_event(StreamEvent::ContentDelta(chunk));
                    }
                    Err(error)
                }
                Script::ToolCalls { content, calls } => {
                    let mut text = String::new();
                    for chunk in content {
                        if cancel.load(Ordering::SeqCst) {
                            return Ok(crate::model_client::ChatResult {
                                content: text,
                                cancelled: true,
                                ..Default::default()
                            });
                        }
                        text.push_str(&chunk);
                        on_event(StreamEvent::ContentDelta(chunk));
                    }
                    let mut result_calls = Vec::new();
                    for (index, spec) in calls.iter().enumerate() {
                        let mut arguments = String::new();
                        for (part_index, part) in spec.arguments_parts.iter().enumerate() {
                            if cancel.load(Ordering::SeqCst) {
                                return Ok(crate::model_client::ChatResult {
                                    content: text,
                                    cancelled: true,
                                    ..Default::default()
                                });
                            }
                            arguments.push_str(part);
                            on_event(StreamEvent::ToolCallDelta {
                                index,
                                id: if part_index == 0 {
                                    Some(spec.id.clone())
                                } else {
                                    None
                                },
                                name: if part_index == 0 {
                                    Some(spec.name.clone())
                                } else {
                                    None
                                },
                                arguments: part.clone(),
                            });
                        }
                        result_calls.push(ToolCall {
                            id: spec.id.clone(),
                            kind: "function".into(),
                            function: ToolFunction {
                                name: spec.name.clone(),
                                arguments,
                            },
                        });
                    }
                    Ok(crate::model_client::ChatResult {
                        content: text,
                        cancelled: false,
                        finish_reason: Some("tool_calls".into()),
                        tool_calls: result_calls,
                    })
                }
                Script::ToolCallWaitForCancel {
                    before,
                    call_id,
                    name,
                    partial_args,
                } => {
                    on_event(StreamEvent::ContentDelta(before.clone()));
                    on_event(StreamEvent::ToolCallDelta {
                        index: 0,
                        id: Some(call_id.clone()),
                        name: Some(name.clone()),
                        arguments: partial_args.clone(),
                    });
                    let deadline =
                        std::time::Instant::now() + std::time::Duration::from_secs(5);
                    while !cancel.load(Ordering::SeqCst) {
                        if std::time::Instant::now() > deadline {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                    let cancelled = cancel.load(Ordering::SeqCst);
                    Ok(crate::model_client::ChatResult {
                        content: before,
                        cancelled,
                        finish_reason: if cancelled {
                            None
                        } else {
                            Some("tool_calls".into())
                        },
                        tool_calls: vec![ToolCall {
                            id: call_id,
                            kind: "function".into(),
                            function: ToolFunction {
                                name,
                                arguments: partial_args,
                            },
                        }],
                    })
                }
            }
        }
    }

    #[derive(Default)]
    struct RecordingSink {
        events: Mutex<Vec<AiEvent>>,
    }

    impl RecordingSink {
        fn events(&self) -> Vec<AiEvent> {
            self.events.lock().unwrap().clone()
        }

        fn wait_for_events(&self, count: usize) -> Vec<AiEvent> {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
            loop {
                let events = self.events();
                if events.len() >= count || std::time::Instant::now() > deadline {
                    return events;
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        }
    }

    impl EventSink for RecordingSink {
        fn emit(&self, event: AiEvent) {
            self.events.lock().unwrap().push(event);
        }
    }

    fn chat_service_with_device(
        env: &TempEnv,
        scripts: Vec<Script>,
        device: Arc<RecordingDevice>,
    ) -> (AiService, Arc<ScriptedModel>, Arc<RecordingSink>) {
        let model = Arc::new(ScriptedModel::new(scripts));
        let sink = Arc::new(RecordingSink::default());
        let svc = AiService::with_deps(
            env.db(),
            env.config(),
            model.clone(),
            sink.clone(),
            device,
        )
        .unwrap();
        (svc, model, sink)
    }

    fn chat_service(
        env: &TempEnv,
        scripts: Vec<Script>,
    ) -> (AiService, Arc<ScriptedModel>, Arc<RecordingSink>) {
        chat_service_with_device(env, scripts, Arc::new(RecordingDevice::new()))
    }

    fn seed_session(svc: &AiService) -> (i64, i64, i64) {
        let state = svc.create_persona("女仆", "你是女仆小春，温柔体贴。").unwrap();
        let pid = state["personas"][0]["id"].as_i64().unwrap();
        let state = svc.create_worldbook("学园", "故事发生在海边的魔法学园。").unwrap();
        let wid = state["worldbooks"][0]["id"].as_i64().unwrap();
        let state = svc.create_session(Some("主线"), pid, Some(wid)).unwrap();
        let sid = state["sessions"][0]["id"].as_i64().unwrap();
        svc.set_main_model("http://127.0.0.1:9/v1", "test-model", "sk-test")
            .unwrap();
        (sid, pid, wid)
    }

    fn contents(snapshot: &Value) -> Vec<(String, String)> {
        snapshot["messages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| {
                (
                    m["role"].as_str().unwrap().to_string(),
                    m["content"].as_str().unwrap().to_string(),
                )
            })
            .collect()
    }

    #[test]
    fn send_streams_chunks_persists_messages_and_builds_ordered_prompt() {
        let env = TempEnv::new("stream");
        let (svc, model, sink) = chat_service(
            &env,
            vec![Script::Chunks(vec!["你好".into(), "，世界".into(), "！".into()])],
        );
        let (sid, _, _) = seed_session(&svc);

        let snapshot = svc.send_message(sid, " 你好呀 ", "req-1").unwrap();
        assert_eq!(snapshot["session_id"], sid);
        assert_eq!(
            contents(&snapshot),
            vec![
                ("user".into(), "你好呀".into()),
                ("assistant".into(), "你好，世界！".into())
            ]
        );
        assert_eq!(svc.messages(sid).unwrap(), snapshot);

        let requests = model.requests();
        assert_eq!(requests.len(), 1);
        let request = &requests[0];
        assert_eq!(request.base_url, "http://127.0.0.1:9/v1");
        assert_eq!(request.model, "test-model");
        assert_eq!(request.api_key, "sk-test");
        let tool_names: Vec<&str> = request
            .tools
            .iter()
            .map(|tool| tool["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            tool_names,
            vec![
                "vibrate",
                "wave",
                "stop",
                "get_status",
                "table_list",
                "table_describe",
                "table_read"
            ],
            "main model tools must be exactly the four toy tools plus three read-only memory tools"
        );
        assert_eq!(request.messages.len(), 2);
        assert_eq!(request.messages[0].role, "system");
        assert_eq!(request.messages[1].role, "user");
        assert_eq!(request.messages[1].content, "你好呀");
        let system = &request.messages[0].content;
        let base = system.find("你正在进行角色扮演").unwrap();
        let skill = system.find("TF-ROCK 控制规则").unwrap();
        let skill_end = system.find("## 可用工具").unwrap();
        let persona = system.find("你是女仆小春").unwrap();
        let worldbook = system.find("海边的魔法学园").unwrap();
        let memory_rules = system.find("【记忆表规则】").unwrap();
        let memory_conflict = system.find("【记忆表使用说明】").unwrap();
        assert!(base < skill && skill_end < persona && persona < worldbook, "{system}");
        assert!(worldbook < memory_rules && memory_rules < memory_conflict, "{system}");
        assert!(system.starts_with("你正在进行角色扮演"));
        assert!(system.contains("阶段性整理的快照"));

        let events = sink.events();
        assert_eq!(
            events,
            vec![
                AiEvent::Delta {
                    session_id: sid,
                    request_id: "req-1".into(),
                    content: "你好".into(),
                },
                AiEvent::Delta {
                    session_id: sid,
                    request_id: "req-1".into(),
                    content: "，世界".into(),
                },
                AiEvent::Delta {
                    session_id: sid,
                    request_id: "req-1".into(),
                    content: "！".into(),
                },
                AiEvent::Done {
                    session_id: sid,
                    request_id: "req-1".into(),
                    content: "你好，世界！".into(),
                    cancelled: false,
                    message_id: Some(2),
                },
            ]
        );
    }

    #[test]
    fn main_model_request_carries_only_last_five_exchanges_but_keeps_history() {
        let env = TempEnv::new("window");
        let scripts: Vec<Script> = (1..=8)
            .map(|i| Script::Chunks(vec![format!("A{i}")]))
            .collect();
        let (svc, model, _) = chat_service(&env, scripts);
        let (sid, _, _) = seed_session(&svc);

        for i in 1..=8 {
            svc.send_message(sid, &format!("U{i}"), &format!("req-{i}"))
                .unwrap();
        }
        let all = contents(&svc.messages(sid).unwrap());
        assert_eq!(all.len(), 16);
        assert_eq!(all[0], ("user".into(), "U1".into()));

        let requests = model.requests();
        assert_eq!(requests.len(), 8);
        let last = &requests[7];
        // 系统提示 + 最近 10 条对话消息。
        assert_eq!(last.messages.len(), 11);
        assert_eq!(last.messages[0].role, "system");
        let conversation: Vec<(&str, &str)> = last.messages[1..]
            .iter()
            .map(|m| (m.role.as_str(), m.content.as_str()))
            .collect();
        assert_eq!(
            conversation,
            vec![
                ("assistant", "A3"),
                ("user", "U4"),
                ("assistant", "A4"),
                ("user", "U5"),
                ("assistant", "A5"),
                ("user", "U6"),
                ("assistant", "A6"),
                ("user", "U7"),
                ("assistant", "A7"),
                ("user", "U8"),
            ]
        );
    }

    #[test]
    fn messages_persist_across_reopen_and_live_persona_edits_apply_to_next_request() {
        let env = TempEnv::new("persist");
        let (svc, _, _) = chat_service(&env, vec![Script::Chunks(vec!["旧设定回复".into()])]);
        let (sid, pid, _) = seed_session(&svc);
        svc.send_message(sid, "第一句", "req-1").unwrap();

        let model = Arc::new(ScriptedModel::new(vec![Script::Chunks(vec!["新设定回复".into()])]));
        let sink = Arc::new(RecordingSink::default());
        let reopened = AiService::with_deps(
            env.db(),
            env.config(),
            model.clone(),
            sink,
            Arc::new(RecordingDevice::new()),
        )
        .unwrap();
        let snapshot = reopened.messages(sid).unwrap();
        assert_eq!(
            contents(&snapshot),
            vec![
                ("user".into(), "第一句".into()),
                ("assistant".into(), "旧设定回复".into())
            ]
        );

        reopened
            .update_persona(pid, "女仆", "更新后的人设内容")
            .unwrap();
        reopened.send_message(sid, "第二句", "req-2").unwrap();
        let request = &model.requests()[0];
        assert!(request.messages[0]
            .content
            .contains("更新后的人设内容"));
        assert_eq!(request.messages.len(), 4);
        assert_eq!(request.messages[1].content, "第一句");
        assert_eq!(request.messages[2].content, "旧设定回复");
        assert_eq!(request.messages[3].content, "第二句");
    }

    #[test]
    fn stop_generation_aborts_stream_and_keeps_partial_output() {
        let env = TempEnv::new("stop");
        let (svc, _, sink) = chat_service(
            &env,
            vec![Script::WaitForCancel {
                before: "前半段已经生成".into(),
            }],
        );
        let (sid, _, _) = seed_session(&svc);

        let worker = svc.clone();
        let handle =
            std::thread::spawn(move || worker.send_message(sid, "讲讲", "req-stop"));
        let events = sink.wait_for_events(1);
        assert_eq!(
            events[0],
            AiEvent::Delta {
                session_id: sid,
                request_id: "req-stop".into(),
                content: "前半段已经生成".into(),
            }
        );

        let busy = svc.send_message(sid, "再发", "req-busy").unwrap_err();
        assert!(busy.contains("正在生成"), "{busy}");

        let stopped = svc.stop_generation(sid).unwrap();
        assert_eq!(stopped["stopped"], true);
        let snapshot = handle.join().unwrap().unwrap();
        assert_eq!(
            contents(&snapshot),
            vec![
                ("user".into(), "讲讲".into()),
                ("assistant".into(), "前半段已经生成".into())
            ]
        );
        let events = sink.events();
        assert_eq!(
            events.last(),
            Some(&AiEvent::Done {
                session_id: sid,
                request_id: "req-stop".into(),
                content: "前半段已经生成".into(),
                cancelled: true,
                message_id: Some(2),
            })
        );
        let idle = svc.stop_generation(sid).unwrap();
        assert_eq!(idle["stopped"], false);
    }

    #[test]
    fn regenerate_replaces_last_ai_reply_and_error_preserves_it() {
        let env = TempEnv::new("regen");
        let (svc, model, sink) = chat_service(
            &env,
            vec![
                Script::Chunks(vec!["第一答".into()]),
                Script::Chunks(vec!["第二答".into()]),
                Script::Chunks(vec!["重新".into(), "生成".into()]),
                Script::Fail {
                    before: vec!["坏的".into()],
                    error: "模型接口请求失败（HTTP 500）：upstream boom".into(),
                },
            ],
        );
        let (sid, _, _) = seed_session(&svc);
        svc.send_message(sid, "U1", "req-1").unwrap();
        svc.send_message(sid, "U2", "req-2").unwrap();

        let snapshot = svc.regenerate_last(sid, "req-regen").unwrap();
        assert_eq!(
            contents(&snapshot),
            vec![
                ("user".into(), "U1".into()),
                ("assistant".into(), "第一答".into()),
                ("user".into(), "U2".into()),
                ("assistant".into(), "重新生成".into()),
            ]
        );
        let regen_request = &model.requests()[2];
        assert_eq!(regen_request.messages.len(), 4);
        assert_eq!(regen_request.messages[0].role, "system");
        assert_eq!(regen_request.messages[1].content, "U1");
        assert_eq!(regen_request.messages[2].content, "第一答");
        assert_eq!(regen_request.messages[3].content, "U2");
        assert!(sink.events().iter().any(|event| matches!(
            event,
            AiEvent::Done { request_id, cancelled: false, content, .. }
                if request_id == "req-regen" && content == "重新生成"
        )));

        let err = svc.regenerate_last(sid, "req-regen-fail").unwrap_err();
        assert!(err.contains("HTTP 500") && err.contains("boom"), "{err}");
        let snapshot = svc.messages(sid).unwrap();
        assert_eq!(
            contents(&snapshot),
            vec![
                ("user".into(), "U1".into()),
                ("assistant".into(), "第一答".into()),
                ("user".into(), "U2".into()),
                ("assistant".into(), "重新生成".into()),
            ]
        );
        assert!(sink.events().iter().any(|event| matches!(
            event,
            AiEvent::Error { request_id, message, .. }
                if request_id == "req-regen-fail" && message.contains("boom")
        )));

        let reopened = service(&env);
        assert_eq!(contents(&reopened.messages(sid).unwrap()), contents(&snapshot));

        let state = reopened.create_session(Some("空会话"), 1, None).unwrap();
        let empty_sid = state["sessions"].as_array().unwrap().last().unwrap()["id"]
            .as_i64()
            .unwrap();
        let err = reopened.regenerate_last(empty_sid, "req-empty").unwrap_err();
        assert!(err.contains("没有可重新生成"), "{err}");
        assert_eq!(model.requests().len(), 4);
    }

    #[test]
    fn missing_model_config_and_empty_persona_fail_without_persisting_messages() {
        let env = TempEnv::new("config");
        let (svc, model, sink) = chat_service(&env, Vec::new());
        let state = svc.create_persona("女仆", "人设内容").unwrap();
        let pid = state["personas"][0]["id"].as_i64().unwrap();
        let state = svc.create_session(None, pid, None).unwrap();
        let sid = state["sessions"][0]["id"].as_i64().unwrap();

        let err = svc.send_message(sid, "你好", "req-a").unwrap_err();
        assert!(err.contains("Base URL"), "{err}");
        svc.set_main_model("ftp://bad", "m", "").unwrap();
        let err = svc.send_message(sid, "你好", "req-b").unwrap_err();
        assert!(err.contains("http://"), "{err}");
        svc.set_main_model("http://127.0.0.1:9/v1", "  ", "").unwrap();
        let err = svc.send_message(sid, "你好", "req-c").unwrap_err();
        assert!(err.contains("模型"), "{err}");

        svc.set_main_model("http://127.0.0.1:9/v1", "m", "").unwrap();
        let err = svc.send_message(sid, "  ", "req-d").unwrap_err();
        assert!(err.contains("消息不能为空"), "{err}");

        {
            let conn = Connection::open(env.db()).unwrap();
            conn.execute("UPDATE personas SET content = '   ' WHERE id = ?1", [pid])
                .unwrap();
        }
        let err = svc.send_message(sid, "你好", "req-e").unwrap_err();
        assert!(err.contains("人设"), "{err}");

        assert_eq!(contents(&svc.messages(sid).unwrap()), Vec::<(String, String)>::new());
        assert!(model.requests().is_empty());
        assert!(sink.events().is_empty());
    }

    #[test]
    fn api_error_rolls_back_attempt_and_preserves_existing_messages() {
        let env = TempEnv::new("apierror");
        let (svc, model, sink) = chat_service(
            &env,
            vec![
                Script::Chunks(vec!["旧回复".into()]),
                Script::Fail {
                    before: vec!["半截".into()],
                    error: "流式响应意外中断：连接在回复完成前关闭".into(),
                },
            ],
        );
        let (sid, _, _) = seed_session(&svc);
        svc.send_message(sid, "U1", "req-1").unwrap();

        let err = svc.send_message(sid, "U2", "req-fail").unwrap_err();
        assert!(err.contains("意外中断"), "{err}");
        let snapshot = svc.messages(sid).unwrap();
        assert_eq!(
            contents(&snapshot),
            vec![
                ("user".into(), "U1".into()),
                ("assistant".into(), "旧回复".into())
            ]
        );
        let events = sink.events();
        assert!(events.iter().any(|event| matches!(
            event,
            AiEvent::Delta { request_id, content, .. }
                if request_id == "req-fail" && content == "半截"
        )));
        assert_eq!(
            events.last(),
            Some(&AiEvent::Error {
                session_id: sid,
                request_id: "req-fail".into(),
                message: err.clone(),
            })
        );
        assert_eq!(model.requests().len(), 2);
        let reopened = service(&env);
        assert_eq!(contents(&reopened.messages(sid).unwrap()), contents(&snapshot));
        // 失败后仍能正常继续发送。
        let (svc2, _, _) = chat_service(&env, vec![Script::Chunks(vec!["恢复".into()])]);
        let snapshot = svc2.send_message(sid, "U3", "req-3").unwrap();
        assert_eq!(contents(&snapshot).last().unwrap().1, "恢复");
    }

    #[test]
    fn deleting_session_cascades_messages_and_legacy_database_still_opens() {
        let env = TempEnv::new("legacy");
        {
            let conn = Connection::open(env.db()).unwrap();
            conn.execute_batch(
                "CREATE TABLE personas (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, content TEXT NOT NULL, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
                 CREATE TABLE worldbooks (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, content TEXT NOT NULL, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
                 CREATE TABLE sessions (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, persona_id INTEGER NOT NULL REFERENCES personas(id) ON DELETE RESTRICT, worldbook_id INTEGER REFERENCES worldbooks(id) ON DELETE RESTRICT, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
                 INSERT INTO personas (id, name, content, created_at, updated_at) VALUES (1, '旧人设', '旧人设内容', 1, 1);
                 INSERT INTO sessions (id, name, persona_id, worldbook_id, created_at, updated_at) VALUES (1, '旧会话', 1, NULL, 1, 1);",
            )
            .unwrap();
        }
        let (svc, _, _) = chat_service(&env, vec![Script::Chunks(vec!["升级后回复".into()])]);
        svc.set_main_model("http://127.0.0.1:9/v1", "m", "")
            .unwrap();
        assert!(contents(&svc.messages(1).unwrap()).is_empty());
        let snapshot = svc.send_message(1, "旧会话消息", "req-legacy").unwrap();
        assert_eq!(snapshot["messages"].as_array().unwrap().len(), 2);

        svc.delete_session(1).unwrap();
        assert!(svc.messages(1).unwrap_err().contains("会话不存在"));
        let conn = Connection::open(env.db()).unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM messages", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn skill_default_prefill_save_restart_persists_and_injects_into_system_prompt() {
        let env = TempEnv::new("skill");
        std::fs::write(
            env.config(),
            r#"{"port": 9001, "api_key": "service-key-123", "extra": "keep", "ai": {"main_model": {"base_url": "http://127.0.0.1:9/v1", "model": "m", "api_key": ""}}}"#,
        )
        .unwrap();
        let (svc, model, _) = chat_service(
            &env,
            vec![Script::Chunks(vec!["默认规则回复".into()])],
        );
        let state = svc.get_state().unwrap();
        assert_eq!(state["skill"], crate::prompts::DEFAULT_SKILL);
        let file = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../skills/tfrock-control/SKILL.md"),
        )
        .unwrap();
        assert_eq!(state["skill"].as_str().unwrap(), file);

        let state = svc.create_persona("女仆", "你是女仆").unwrap();
        let pid = state["personas"][0]["id"].as_i64().unwrap();
        let state = svc.create_session(None, pid, None).unwrap();
        let sid = state["sessions"][0]["id"].as_i64().unwrap();
        svc.send_message(sid, "你好", "req-default").unwrap();
        let default_system = model.requests()[0].messages[0].content.clone();
        assert!(default_system.contains(crate::prompts::DEFAULT_SKILL));
        let default_skill_pos = default_system.find("TF-ROCK 控制规则").unwrap();
        let persona_pos = default_system.find("你是女仆").unwrap();
        assert!(default_skill_pos < persona_pos, "{default_system}");

        let state = svc.set_skill(" 自定义规则：只在雨夜控制玩具。 ").unwrap();
        assert_eq!(state["skill"], "自定义规则：只在雨夜控制玩具。");
        assert!(svc.set_skill("   ").is_err());

        let cfg = read_config(&env.config());
        assert_eq!(cfg["port"], 9001);
        assert_eq!(cfg["api_key"], "service-key-123");
        assert_eq!(cfg["extra"], "keep");
        assert_eq!(cfg["ai"]["skill"], "自定义规则：只在雨夜控制玩具。");
        assert_eq!(cfg["ai"]["main_model"]["model"], "m");

        let (reopened, model2, _) =
            chat_service(&env, vec![Script::Chunks(vec!["自定义回复".into()])]);
        assert_eq!(
            reopened.get_state().unwrap()["skill"],
            "自定义规则：只在雨夜控制玩具。"
        );
        reopened.send_message(sid, "再来", "req-custom").unwrap();
        let system = &model2.requests()[0].messages[0].content;
        assert!(system.contains("自定义规则：只在雨夜控制玩具。"));
        assert!(!system.contains("TF-ROCK 控制规则"));
    }

    #[test]
    fn tool_call_loop_drives_fake_device_accumulates_content_and_keeps_tools_transient() {
        let env = TempEnv::new("tools-loop");
        let device = Arc::new(RecordingDevice::new());
        let scripts = vec![
            Script::ToolCalls {
                content: vec!["先".into(), "这样".into()],
                calls: vec![
                    tool_call("call_1", "vibrate", "{\"level\": 30}"),
                    ScriptToolCall {
                        id: "call_2".into(),
                        name: "wave".into(),
                        arguments_parts: vec![
                            "{\"steps\":[{\"strength\":40,".into(),
                            "\"seconds\":2}],\"loop\":true}".into(),
                        ],
                    },
                ],
            },
            Script::ToolCalls {
                content: vec!["然后".into()],
                calls: vec![
                    tool_call("call_3", "get_status", ""),
                    tool_call("call_4", "stop", "{}"),
                ],
            },
            Script::Chunks(vec!["完成".into(), "。".into()]),
        ];
        let (svc, model, sink) = chat_service_with_device(&env, scripts, device.clone());
        let (sid, _, _) = seed_session(&svc);

        let snapshot = svc.send_message(sid, "开始", "req-tools").unwrap();
        assert_eq!(
            contents(&snapshot),
            vec![
                ("user".into(), "开始".into()),
                ("assistant".into(), "先这样然后完成。".into()),
            ]
        );
        let conn = Connection::open(env.db()).unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM messages", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 2, "tool messages must stay transient");
        assert_eq!(
            device.calls(),
            vec![
                DeviceCall::Vibrate(30),
                DeviceCall::Wave(vec![(40.0, 2.0)], true),
                DeviceCall::Status,
                DeviceCall::Stop,
            ]
        );

        let requests = model.requests();
        assert_eq!(requests.len(), 3);
        let second = &requests[1];
        assert_eq!(second.messages.len(), 5);
        assert_eq!(second.messages[0].role, "system");
        assert_eq!(second.messages[1].role, "user");
        assert_eq!(second.messages[2].role, "assistant");
        assert_eq!(second.messages[2].content, "先这样");
        assert_eq!(second.messages[2].tool_calls.len(), 2);
        assert_eq!(second.messages[2].tool_calls[0].id, "call_1");
        assert_eq!(second.messages[2].tool_calls[0].function.name, "vibrate");
        assert_eq!(
            second.messages[2].tool_calls[0].function.arguments,
            "{\"level\": 30}"
        );
        assert_eq!(second.messages[2].tool_calls[1].id, "call_2");
        assert_eq!(
            second.messages[2].tool_calls[1].function.arguments,
            "{\"steps\":[{\"strength\":40,\"seconds\":2}],\"loop\":true}"
        );
        assert_eq!(second.messages[3].role, "tool");
        assert_eq!(second.messages[3].tool_call_id.as_deref(), Some("call_1"));
        assert!(second.messages[3].content.contains("\"ok\":true"));
        assert_eq!(second.messages[4].tool_call_id.as_deref(), Some("call_2"));
        assert!(second.messages[4].content.contains("\"steps\":1"));
        assert_eq!(requests[2].messages.len(), 8);
        assert_eq!(requests[2].messages[5].role, "assistant");
        assert_eq!(requests[2].messages[5].content, "然后");
        assert_eq!(requests[2].messages[5].tool_calls.len(), 2);
        assert_eq!(requests[2].messages[6].role, "tool");
        assert_eq!(requests[2].messages[6].tool_call_id.as_deref(), Some("call_3"));

        let deltas: Vec<String> = sink
            .events()
            .iter()
            .filter_map(|event| match event {
                AiEvent::Delta { content, .. } => Some(content.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(deltas, vec!["先", "这样", "然后", "完成", "。"]);
        assert!(matches!(
            sink.events().last(),
            Some(AiEvent::Done { content, cancelled: false, .. }) if content == "先这样然后完成。"
        ));

        // 重新打开后仍只有用户与最终 AI 消息。
        let reopened = service(&env);
        assert_eq!(contents(&reopened.messages(sid).unwrap()), contents(&snapshot));
    }

    #[test]
    fn invalid_tool_arguments_and_unknown_tools_return_readable_errors_and_chat_continues() {
        let env = TempEnv::new("tools-invalid");
        let device = Arc::new(RecordingDevice::new());
        let scripts = vec![
            Script::ToolCalls {
                content: vec![],
                calls: vec![
                    tool_call("c1", "vibrate", "{\"level\":51}"),
                    tool_call("c2", "vibrate", "{\"level\":\"30\"}"),
                    tool_call("c3", "vibrate", "{\"level\":10.5}"),
                    tool_call("c4", "wave", "{\"steps\":[],\"loop\":false}"),
                    tool_call(
                        "c5",
                        "wave",
                        "{\"steps\":[{\"strength\":120,\"seconds\":1}],\"loop\":false}",
                    ),
                    tool_call(
                        "c6",
                        "wave",
                        "{\"steps\":[{\"strength\":10,\"seconds\":1}],\"loop\":\"yes\"}",
                    ),
                    tool_call("c7", "vibrate", "{not json"),
                    tool_call("c8", "table_upsert", "{}"),
                ],
            },
            Script::Chunks(vec!["我还是继续剧情".into()]),
        ];
        let (svc, model, _) = chat_service_with_device(&env, scripts, device.clone());
        let (sid, _, _) = seed_session(&svc);

        let snapshot = svc.send_message(sid, "台词", "req-invalid").unwrap();
        assert_eq!(
            contents(&snapshot),
            vec![
                ("user".into(), "台词".into()),
                ("assistant".into(), "我还是继续剧情".into())
            ]
        );
        assert!(device.calls().is_empty(), "invalid calls must not reach device");
        let requests = model.requests();
        let second = &requests[1];
        let tool_messages: Vec<&ChatMessage> = second
            .messages
            .iter()
            .filter(|message| message.role == "tool")
            .collect();
        assert_eq!(tool_messages.len(), 8);
        for message in &tool_messages {
            assert!(message.content.contains("\"ok\":false"), "{}", message.content);
        }
        assert!(tool_messages[0].content.contains("level"));
        assert!(tool_messages[3].content.contains("steps"));
        assert!(tool_messages[4].content.contains("strength"));
        assert!(tool_messages[5].content.contains("loop"));
        assert!(tool_messages[6].content.contains("JSON"));
        assert!(tool_messages[7].content.contains("未知工具"));
        assert_eq!(contents(&svc.messages(sid).unwrap()).len(), 2);
    }

    #[test]
    fn disconnected_device_returns_readable_tool_results_and_stop_is_idempotent() {
        let env = TempEnv::new("tools-disconnected");
        let device = Arc::new(RecordingDevice::new());
        device.set_connected(false);
        let scripts = vec![
            Script::ToolCalls {
                content: vec![],
                calls: vec![
                    tool_call("c1", "vibrate", "{\"level\":20}"),
                    tool_call(
                        "c2",
                        "wave",
                        "{\"steps\":[{\"strength\":30,\"seconds\":1}],\"loop\":false}",
                    ),
                    tool_call("c3", "get_status", "{}"),
                    tool_call("c4", "stop", "{}"),
                ],
            },
            Script::Chunks(vec!["我继续陪你说话".into()]),
        ];
        let (svc, model, _) = chat_service_with_device(&env, scripts, device.clone());
        let (sid, _, _) = seed_session(&svc);

        let snapshot = svc.send_message(sid, "开始", "req-disconnected").unwrap();
        assert_eq!(
            contents(&snapshot),
            vec![
                ("user".into(), "开始".into()),
                ("assistant".into(), "我继续陪你说话".into())
            ]
        );
        assert_eq!(device.calls(), vec![DeviceCall::Stop]);
        let second = &model.requests()[1];
        let tool_messages: Vec<&ChatMessage> = second
            .messages
            .iter()
            .filter(|message| message.role == "tool")
            .collect();
        assert_eq!(tool_messages.len(), 4);
        assert!(tool_messages[0].content.contains("设备未连接"), "{}", tool_messages[0].content);
        assert!(tool_messages[0].content.contains("\"ok\":false"), "{}", tool_messages[0].content);
        assert!(tool_messages[1].content.contains("设备未连接"), "{}", tool_messages[1].content);
        let status: Value = serde_json::from_str(&tool_messages[2].content).unwrap();
        assert_eq!(status["connected"], false);
        let stopped: Value = serde_json::from_str(&tool_messages[3].content).unwrap();
        assert_eq!(stopped["ok"], true);
    }

    #[test]
    fn fake_ble_failure_is_returned_to_model_without_breaking_conversation() {
        let env = TempEnv::new("tools-ble-fail");
        let device = Arc::new(RecordingDevice::new());
        device.set_failure(Some("BLE 写入失败：GATT 写入超时"));
        let scripts = vec![
            Script::ToolCalls {
                content: vec![],
                calls: vec![
                    tool_call("c1", "vibrate", "{\"level\":20}"),
                    tool_call("c2", "get_status", "{}"),
                ],
            },
            Script::Chunks(vec!["设备有点问题，但不影响剧情".into()]),
        ];
        let (svc, model, _) = chat_service_with_device(&env, scripts, device);
        let (sid, _, _) = seed_session(&svc);

        let snapshot = svc.send_message(sid, "继续", "req-ble-fail").unwrap();
        assert_eq!(
            contents(&snapshot),
            vec![
                ("user".into(), "继续".into()),
                ("assistant".into(), "设备有点问题，但不影响剧情".into())
            ]
        );
        let second = &model.requests()[1];
        let tool_messages: Vec<&ChatMessage> = second
            .messages
            .iter()
            .filter(|message| message.role == "tool")
            .collect();
        assert_eq!(tool_messages.len(), 2);
        assert!(
            tool_messages[0].content.contains("BLE 写入失败"),
            "{}",
            tool_messages[0].content
        );
        assert!(
            tool_messages[1].content.contains("BLE 写入失败"),
            "{}",
            tool_messages[1].content
        );
    }

    #[test]
    fn tool_loop_allows_twenty_rounds_then_fails_with_readable_error() {
        let env = TempEnv::new("tools-cap-ok");
        let device = Arc::new(RecordingDevice::new());
        let mut scripts: Vec<Script> = (0..20)
            .map(|i| Script::ToolCalls {
                content: vec![],
                calls: vec![tool_call(&format!("call-{i}"), "vibrate", "{\"level\":1}")],
            })
            .collect();
        scripts.push(Script::Chunks(vec!["最终答复".into()]));
        let (svc, model, _) = chat_service_with_device(&env, scripts, device.clone());
        let (sid, _, _) = seed_session(&svc);
        let snapshot = svc.send_message(sid, "开始", "req-20-ok").unwrap();
        assert_eq!(
            contents(&snapshot),
            vec![
                ("user".into(), "开始".into()),
                ("assistant".into(), "最终答复".into())
            ]
        );
        assert_eq!(model.requests().len(), 21);
        assert_eq!(device.calls().len(), 20);

        let env = TempEnv::new("tools-cap-fail");
        let device = Arc::new(RecordingDevice::new());
        let scripts: Vec<Script> = (0..21)
            .map(|i| Script::ToolCalls {
                content: vec![],
                calls: vec![tool_call(&format!("call-{i}"), "vibrate", "{\"level\":1}")],
            })
            .collect();
        let (svc, model, sink) = chat_service_with_device(&env, scripts, device.clone());
        let (sid, _, _) = seed_session(&svc);
        let err = svc.send_message(sid, "开始", "req-21-fail").unwrap_err();
        assert!(err.contains("20") && err.contains("工具调用"), "{err}");
        assert_eq!(model.requests().len(), 21);
        assert_eq!(device.calls().len(), 20);
        assert!(contents(&svc.messages(sid).unwrap()).is_empty());
        assert!(matches!(
            sink.events().last(),
            Some(AiEvent::Error { request_id, message, .. })
                if request_id == "req-21-fail" && message == &err
        ));
    }

    #[test]
    fn stop_mid_tool_call_preserves_partial_output_and_does_not_submit_tool_call() {
        let env = TempEnv::new("tools-stop");
        let device = Arc::new(RecordingDevice::new());
        let (svc, model, sink) = chat_service_with_device(
            &env,
            vec![Script::ToolCallWaitForCancel {
                before: "前半段已经生成".into(),
                call_id: "call_partial".into(),
                name: "vibrate".into(),
                partial_args: "{\"level\":".into(),
            }],
            device.clone(),
        );
        let (sid, _, _) = seed_session(&svc);

        let worker = svc.clone();
        let handle = std::thread::spawn(move || worker.send_message(sid, "讲讲", "req-stop-tool"));
        let events = sink.wait_for_events(1);
        assert_eq!(
            events[0],
            AiEvent::Delta {
                session_id: sid,
                request_id: "req-stop-tool".into(),
                content: "前半段已经生成".into(),
            }
        );

        let stopped = svc.stop_generation(sid).unwrap();
        assert_eq!(stopped["stopped"], true);
        let snapshot = handle.join().unwrap().unwrap();
        assert_eq!(
            contents(&snapshot),
            vec![
                ("user".into(), "讲讲".into()),
                ("assistant".into(), "前半段已经生成".into())
            ]
        );
        assert!(
            device.calls().is_empty(),
            "incomplete tool call must not be submitted to device"
        );
        assert_eq!(model.requests().len(), 1);
        assert_eq!(
            sink.events().last(),
            Some(&AiEvent::Done {
                session_id: sid,
                request_id: "req-stop-tool".into(),
                content: "前半段已经生成".into(),
                cancelled: true,
                message_id: Some(2),
            })
        );
        assert_eq!(
            contents(&svc.messages(sid).unwrap()),
            contents(&snapshot)
        );
    }

    fn valid_row_for(table_id: &str) -> Value {
        match table_id {
            "protagonist_info" => json!({
                "姓名": "主角甲",
                "性别": "男",
                "生日": "2004-05-01",
                "外貌特征": "短黑发，灰色眼睛，黑色外套",
                "身份背景": "学生，擅长射箭",
                "近况": "刚睡醒",
                "瑟瑟能量": 1
            }),
            "romance_targets" => json!({
                "姓名": "Aria",
                "性别": "女",
                "生日": "2006-08-12",
                "一句话介绍": "转校生",
                "外貌特征": "冷白肤色，黑色长直发，灰蓝色眼眸，五官清冷",
                "身份": "学生",
                "语言风格和口癖": "说话轻柔",
                "对主角态度": "关系：恋人；态度：好像不讨厌待在一起，但也说不好是习惯还是别的。",
                "过往经历": "Aria的秘密过往",
                "最近亲密互动": "无"
            }),
            "important_characters" => json!({
                "姓名": "校长",
                "性别": "男",
                "生日": "1966-04-18",
                "一句话介绍": "学院的神秘校长",
                "外貌特征": "白发，手持手杖，目光深邃",
                "身份": "校长",
                "语言风格和口癖": "说话不紧不慢",
                "对主角态度": "关系：师生；态度：礼貌但透着距离感",
                "过往经历": "知晓学院的许多秘密"
            }),
            "character_relations" => json!({
                "人物A": "Aria",
                "人物B": "校长",
                "关系类型": "师徒",
                "相互看法": "Aria敬畏校长；校长视她为可造之才",
                "起因备注": "入学考核中校长亲自收她为徒",
                "关系状态": "相处日笃，训练从严"
            }),
            "present_characters" => json!({
                "姓名": "Aria",
                "当前状态": "靠在窗边看书",
                "内心想法": "有点在意他",
                "下一步打算": "等他先开口",
                "当前穿搭": "校服搭配针织开衫",
                "上装": "奶白色薄针织开衫，布料柔软贴肤",
                "下装": "深蓝色百褶裙，裙摆随动作轻晃",
                "内衣/内裤": "浅色棉质内衣与配套内裤",
                "袜子": "白色及膝袜",
                "鞋子": "棕色乐福鞋",
                "饰品": "红色发绳",
                "情绪": "开心"
            }),
            "instant_physiology" => json!({
                "姓名": "Aria",
                "胸部": "平稳",
                "下体": "平稳"
            }),
            "nsfw_info" => json!({
                "姓名": "Aria",
                "身高/体重": "162cm / 48kg,纤细轻盈",
                "三围/罩杯": "B82(B杯)-W58-H84,腰线明显",
                "身材与特异性征": "Aria身体基线",
                "性爱接受度和XP倾向": "被动接受，易被温柔引导",
                "性经验程度": "缺乏经验",
                "下体状态": "分泌基线正常",
                "后庭状态": "未开发",
                "泌乳/体液状态": "正常",
                "床上淫语风格": "声音轻，容易脸红",
                "羞耻点/心理防线": "被直视时容易崩溃",
                "调教值": 0,
                "性爱次数": 0,
                "最近性行为": "无",
                "对主角的称呼": "学长"
            }),
            "romance_diary" => json!({
                "写作角色": "Aria",
                "关联角色": "主角",
                "日记内容": "Aria日记内容",
                "发生时间": "2024-04-01 12:30",
                "事件类型": "初次相遇"
            }),
            "chronicle" => json!({
                "编码索引": "AM0001",
                "时间跨度": "2026-02-04 08:00 ~ 2026-02-04 08:30",
                "概览": "Aria在教室",
                "纪要": "纪要正文内容",
                "重要对话": "Aria：你也在这里吃饭啊。"
            }),
            other => panic!("unknown table {other}"),
        }
    }

    fn set_field(row: Value, field: &str, value: Value) -> Value {
        let mut obj = row.as_object().unwrap().clone();
        obj.insert(field.to_string(), value);
        Value::Object(obj)
    }

    fn seed_plain_session(svc: &AiService) -> i64 {
        let state = svc.create_persona("测试人设", "测试人设内容").unwrap();
        let pid = state["personas"].as_array().unwrap().last().unwrap()["id"]
            .as_i64()
            .unwrap();
        let state = svc.create_session(Some("记忆会话"), pid, None).unwrap();
        state["sessions"].as_array().unwrap().last().unwrap()["id"]
            .as_i64()
            .unwrap()
    }

    #[test]
    fn system_prompt_contains_ordered_memory_rules_injection_conflict_and_read_only_tools() {
        let env = TempEnv::new("memory-prompt");
        let (svc, model, _) = chat_service(&env, vec![Script::Chunks(vec!["收到".into()])]);
        let (sid, _, _) = seed_session(&svc);
        for id in [
            "protagonist_info",
            "romance_targets",
            "important_characters",
            "character_relations",
            "present_characters",
            "instant_physiology",
            "nsfw_info",
            "romance_diary",
            "chronicle",
        ] {
            svc.memory_upsert_rows(sid, id, &[valid_row_for(id)], MemoryWriteMode::User)
                .unwrap();
        }
        let mika = set_field(valid_row_for("romance_targets"), "姓名", json!("Mika"));
        let mika = set_field(mika, "过往经历", json!("Mika的秘密过往"));
        svc.memory_upsert_rows(sid, "romance_targets", &[mika], MemoryWriteMode::User)
            .unwrap();

        svc.send_message(sid, "Aria和校长在教室说话", "req-memory")
            .unwrap();
        let requests = model.requests();
        assert_eq!(requests.len(), 1);
        let request = &requests[0];
        let tool_names: Vec<&str> = request
            .tools
            .iter()
            .map(|tool| tool["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            tool_names,
            vec![
                "vibrate",
                "wave",
                "stop",
                "get_status",
                "table_list",
                "table_describe",
                "table_read"
            ]
        );
        assert!(!tool_names.contains(&"table_upsert"));
        assert!(!tool_names.contains(&"table_delete"));

        let system = &request.messages[0].content;
        let base = system.find("你正在进行角色扮演").unwrap();
        let skill = system.find("TF-ROCK 控制规则").unwrap();
        let persona = system.find("你是女仆小春").unwrap();
        let worldbook = system.find("海边的魔法学园").unwrap();
        let rules = system.find("【记忆表规则】").unwrap();
        let injection = system.find("【记忆表内容】").unwrap();
        let conflict = system.find("【记忆表使用说明】").unwrap();
        assert!(
            base < skill && skill < persona && persona < worldbook && worldbook < rules
                && rules < injection && injection < conflict,
            "{system}"
        );
        // 九张表规则与文风/格式示例。
        for name in [
            "主角信息表",
            "恋爱对象表",
            "重要角色表",
            "人物关系表",
            "在场角色表",
            "即时生理反应表",
            "NSFW信息表",
            "恋爱日记表",
            "纪要表",
        ] {
            assert!(system.contains(name), "missing rule for {name}");
        }
        for example in [
            "好像不讨厌待在一起，但也说不好是习惯还是别的",
            "这段话是否可以被摄像头原样拍下来",
            "strikethrough",
            "性行为事实清单",
            "肤色、发型、发色、瞳色",
        ] {
            assert!(system.contains(example), "missing example {example}");
        }
        // 注入内容：整表、索引、关键词命中整行。
        let injection_text = &system[injection..conflict];
        assert!(injection_text.contains("主角甲"), "{injection_text}");
        assert!(injection_text.contains("刚睡醒"), "{injection_text}");
        assert!(injection_text.contains("外貌特征：短黑发，灰色眼睛，黑色外套"), "{injection_text}");
        assert!(injection_text.contains("靠在窗边看书"), "{injection_text}");
        assert!(injection_text.contains("情绪：开心"), "{injection_text}");
        assert!(injection_text.contains("胸部：平稳"), "{injection_text}");
        assert!(injection_text.contains("恋爱对象表（romance_targets）· 索引"), "{injection_text}");
        assert!(injection_text.contains("姓名=Aria") && injection_text.contains("姓名=Mika"), "{injection_text}");
        assert!(injection_text.contains("关键词命中行"), "{injection_text}");
        assert!(injection_text.contains("Aria的秘密过往"), "{injection_text}");
        assert!(!injection_text.contains("Mika的秘密过往"), "{injection_text}");
        assert!(injection_text.contains("关系类型：师徒"), "{injection_text}");
        assert!(injection_text.contains("Aria身体基线"), "{injection_text}");
        assert!(injection_text.contains("Aria日记内容"), "{injection_text}");
        assert!(injection_text.contains("编码索引=AM0001"), "{injection_text}");
        assert!(!injection_text.contains("纪要正文内容"), "{injection_text}");
        // 冲突/查表规则。
        for needle in [
            "阶段性整理的快照",
            "最近 5 个来回",
            "以最近文本为准",
            "不要向用户提及",
            "table_list",
            "table_describe",
            "table_read",
        ] {
            assert!(system[conflict..].contains(needle), "missing {needle}");
        }
    }

    #[test]
    fn keyword_matching_uses_recent_five_exchanges_current_input_index_always_and_mode_switch() {
        let env = TempEnv::new("memory-window");
        let scripts: Vec<Script> = (1..=9)
            .map(|i| Script::Chunks(vec![format!("回复{i}")]))
            .collect();
        let (svc, model, _) = chat_service(&env, scripts);
        let (sid, _, _) = seed_session(&svc);
        svc.memory_upsert_rows(
            sid,
            "romance_targets",
            &[valid_row_for("romance_targets")],
            MemoryWriteMode::User,
        )
        .unwrap();

        for i in 1..=6 {
            let input = if i == 1 { "Aria出场" } else { "无关对话" };
            svc.send_message(sid, input, &format!("req-{i}")).unwrap();
        }
        let requests = model.requests();
        // 第 1 条：当前输入含 Aria，命中整行。
        assert!(requests[0].messages[0].content.contains("Aria的秘密过往"));
        // 第 6 条：含 Aria 的第 1 轮已离开最近 5 个来回窗口，只剩索引。
        let sixth = &requests[5].messages[0].content;
        assert!(sixth.contains("恋爱对象表（romance_targets）· 索引"), "{sixth}");
        assert!(sixth.contains("姓名=Aria"), "{sixth}");
        assert!(!sixth.contains("Aria的秘密过往"), "{sixth}");
        assert!(!sixth.contains("关键词命中行"), "{sixth}");

        // 当前输入命中关键词。
        svc.send_message(sid, "Aria走过来", "req-7").unwrap();
        let seventh = &model.requests()[6].messages[0].content;
        assert!(seventh.contains("Aria的秘密过往"), "{seventh}");
        assert!(seventh.contains("关键词命中行"), "{seventh}");

        // 切换到仅工具读取：不注入行/索引，但规则仍在系统提示中。
        svc.memory_set_injection_mode(sid, "romance_targets", "tool_only")
            .unwrap();
        svc.send_message(sid, "Aria又来", "req-8").unwrap();
        let eighth = &model.requests()[7].messages[0].content;
        assert!(eighth.contains("【记忆表规则】"), "{eighth}");
        assert!(eighth.contains("记录对主角有恋爱关系或潜在恋爱关系"), "{eighth}");
        assert!(!eighth.contains("【恋爱对象表（romance_targets）· 索引】"), "{eighth}");
        assert!(!eighth.contains("关键词命中行"), "{eighth}");
        assert!(!eighth.contains("整表"), "{eighth}");
        assert!(!eighth.contains("Aria的秘密过往"), "{eighth}");

        // 切回索引+关键词（可任意切换三种模式）；规则部分始终保留。
        svc.memory_set_injection_mode(sid, "romance_targets", "index_keyword")
            .unwrap();
        svc.send_message(sid, "Aria来了", "req-9").unwrap();
        let ninth = &model.requests()[8].messages[0].content;
        assert!(ninth.contains("恋爱对象表（romance_targets）· 索引"), "{ninth}");
        assert!(ninth.contains("Aria的秘密过往"), "{ninth}");
    }

    #[test]
    fn upsert_singleton_name_unordered_relation_chronicle_diary_and_partial_merge() {
        let env = TempEnv::new("memory-upsert");
        let svc = service(&env);
        let sid = seed_plain_session(&svc);

        // 主角信息表：单行 row_id=1，首次插入补齐默认值，后续只更新唯一行。
        let mut protagonist = valid_row_for("protagonist_info");
        protagonist.as_object_mut().unwrap().remove("近况");
        protagonist.as_object_mut().unwrap().remove("瑟瑟能量");
        let res = svc
            .memory_upsert_rows(sid, "protagonist_info", &[protagonist], MemoryWriteMode::User)
            .unwrap();
        assert_eq!(res["rows"][0]["row_id"], 1);
        assert_eq!(res["rows"][0]["action"], "inserted");
        let rows = svc.memory_table_rows(sid, "protagonist_info").unwrap();
        assert_eq!(rows["total_rows"], 1);
        assert_eq!(rows["rows"][0]["近况"], "一切如常");
        assert_eq!(rows["rows"][0]["瑟瑟能量"], 0);

        let res = svc
            .memory_upsert_rows(
                sid,
                "protagonist_info",
                &[json!({"row_id": 1, "近况": "有点困"})],
                MemoryWriteMode::User,
            )
            .unwrap();
        assert_eq!(res["rows"][0]["action"], "updated");
        assert_eq!(res["rows"][0]["外貌特征"], "短黑发，灰色眼睛，黑色外套");
        assert_eq!(res["rows"][0]["近况"], "有点困");

        // 不带 row_id 也落到唯一行；不能插入第二行。
        svc.memory_upsert_rows(
            sid,
            "protagonist_info",
            &[json!({"瑟瑟能量": 2, "近况": "休息好了"})],
            MemoryWriteMode::User,
        )
        .unwrap();
        let rows = svc.memory_table_rows(sid, "protagonist_info").unwrap();
        assert_eq!(rows["total_rows"], 1);
        assert_eq!(rows["rows"][0]["瑟瑟能量"], 2);
        assert_eq!(rows["rows"][0]["近况"], "休息好了");
        let err = svc
            .memory_upsert_rows(
                sid,
                "protagonist_info",
                &[json!({"row_id": 2, "近况": "非法"})],
                MemoryWriteMode::User,
            )
            .unwrap_err();
        assert!(err.contains("row_id=1") && err.contains("单行"), "{err}");

        // 姓名唯一键 + 部分合并。
        let mika = set_field(valid_row_for("romance_targets"), "姓名", json!("Mika"));
        svc.memory_upsert_rows(
            sid,
            "romance_targets",
            &[valid_row_for("romance_targets"), mika],
            MemoryWriteMode::User,
        )
        .unwrap();
        let res = svc
            .memory_upsert_rows(
                sid,
                "romance_targets",
                &[json!({"姓名": "Aria", "最近亲密互动": "2024-04-01：一起吃饭"})],
                MemoryWriteMode::User,
            )
            .unwrap();
        assert_eq!(res["rows"][0]["row_id"], 1);
        assert_eq!(res["rows"][0]["action"], "updated");
        assert_eq!(res["rows"][0]["外貌特征"], "冷白肤色，黑色长直发，灰蓝色眼眸，五官清冷");
        assert_eq!(res["rows"][0]["最近亲密互动"], "2024-04-01：一起吃饭");
        let err = svc
            .memory_upsert_rows(
                sid,
                "romance_targets",
                &[json!({"row_id": 2, "姓名": "Aria"})],
                MemoryWriteMode::User,
            )
            .unwrap_err();
        assert!(err.contains("已存在") && err.contains("姓名"), "{err}");

        // 整批原子：第 2 行失败时第 1 行也不提交。
        let err = svc
            .memory_upsert_rows(
                sid,
                "romance_targets",
                &[
                    json!({"姓名": "第三人"}),
                    json!({"姓名": "第四人", "未知列": "x"}),
                ],
                MemoryWriteMode::User,
            )
            .unwrap_err();
        assert!(err.contains("第 2 行") && err.contains("未知列"), "{err}");
        let rows = svc.memory_table_rows(sid, "romance_targets").unwrap();
        assert_eq!(rows["total_rows"], 2);

        // 人物关系：无序对、A ≠ B。
        let rel = valid_row_for("character_relations");
        svc.memory_upsert_rows(sid, "character_relations", &[rel], MemoryWriteMode::User)
            .unwrap();
        let swapped = json!({
            "人物A": "校长",
            "人物B": "Aria",
            "关系类型": "师徒",
            "关系状态": "相处日笃，训练从严"
        });
        let res = svc
            .memory_upsert_rows(sid, "character_relations", &[swapped], MemoryWriteMode::User)
            .unwrap();
        assert_eq!(res["rows"][0]["row_id"], 1);
        assert_eq!(res["rows"][0]["action"], "updated");
        let rows = svc.memory_table_rows(sid, "character_relations").unwrap();
        assert_eq!(rows["total_rows"], 1);
        assert_eq!(rows["rows"][0]["关系状态"], "相处日笃，训练从严");
        let err = svc
            .memory_upsert_rows(
                sid,
                "character_relations",
                &[json!({"人物A": "校长", "人物B": "校长", "关系类型": "自己"})],
                MemoryWriteMode::User,
            )
            .unwrap_err();
        assert!(err.contains("不能相同"), "{err}");

        // 纪要：编码索引唯一、格式，普通整理禁止更新/合并。
        svc.memory_upsert_rows(sid, "chronicle", &[valid_row_for("chronicle")], MemoryWriteMode::User)
            .unwrap();
        let err = svc
            .memory_upsert_rows(
                sid,
                "chronicle",
                &[json!({"编码索引": "AM0001", "概览": "试图更新"})],
                MemoryWriteMode::AiNormal,
            )
            .unwrap_err();
        assert!(err.contains("禁止更新"), "{err}");
        let second_chronicle = set_field(valid_row_for("chronicle"), "编码索引", json!("AM0002"));
        let res = svc
            .memory_upsert_rows(
                sid,
                "chronicle",
                &[second_chronicle],
                MemoryWriteMode::AiNormal,
            )
            .unwrap();
        assert_eq!(res["rows"][0]["row_id"], 2);
        assert_eq!(res["rows"][0]["action"], "inserted");
        let err = svc
            .memory_upsert_rows(
                sid,
                "chronicle",
                &[json!({"row_id": 2, "编码索引": "AM0001"})],
                MemoryWriteMode::User,
            )
            .unwrap_err();
        assert!(err.contains("已存在") && err.contains("AM0001"), "{err}");
        let err = svc
            .memory_upsert_rows(
                sid,
                "chronicle",
                &[json!({"编码索引": "AM1"})],
                MemoryWriteMode::User,
            )
            .unwrap_err();
        assert!(err.contains("编码索引") && err.contains("AM"), "{err}");

        // 恋爱日记：自动多行 row_id、普通整理只能新增、row_id 不复用、部分合并。
        let diary1 = valid_row_for("romance_diary");
        let diary2 = set_field(diary1.clone(), "日记内容", json!("第二篇日记内容"));
        let res = svc
            .memory_upsert_rows(sid, "romance_diary", &[diary1.clone(), diary2], MemoryWriteMode::User)
            .unwrap();
        assert_eq!(res["rows"][0]["row_id"], 1);
        assert_eq!(res["rows"][1]["row_id"], 2);
        let err = svc
            .memory_upsert_rows(
                sid,
                "romance_diary",
                &[json!({"row_id": 1, "日记内容": "禁止更新"})],
                MemoryWriteMode::AiNormal,
            )
            .unwrap_err();
        assert!(err.contains("禁止更新"), "{err}");
        let res = svc
            .memory_upsert_rows(sid, "romance_diary", &[diary1], MemoryWriteMode::AiNormal)
            .unwrap();
        assert_eq!(res["rows"][0]["row_id"], 3);
        let res = svc
            .memory_delete_rows(sid, "romance_diary", &[2, 999], MemoryWriteMode::User)
            .unwrap();
        assert_eq!(res["deleted"], json!([2]));
        assert_eq!(res["not_found"], json!([999]));
        // 删除最高 row_id 后也不复用。
        let res = svc
            .memory_upsert_rows(
                sid,
                "romance_diary",
                &[set_field(valid_row_for("romance_diary"), "日记内容", json!("第三篇"))],
                MemoryWriteMode::User,
            )
            .unwrap();
        assert_eq!(res["rows"][0]["row_id"], 4);
        let res = svc
            .memory_upsert_rows(
                sid,
                "romance_diary",
                &[json!({"row_id": 1, "日记内容": "用户改写的日记"})],
                MemoryWriteMode::User,
            )
            .unwrap();
        assert_eq!(res["rows"][0]["写作角色"], "Aria");
        assert_eq!(res["rows"][0]["日记内容"], "用户改写的日记");
    }

    #[test]
    fn memory_permissions_matrix_and_delete_rules() {
        let env = TempEnv::new("memory-perm");
        let svc = service(&env);
        let sid = seed_plain_session(&svc);

        // 普通整理：仅在场角色表/即时生理反应表可删。
        svc.memory_upsert_rows(sid, "present_characters", &[valid_row_for("present_characters")], MemoryWriteMode::User)
            .unwrap();
        let res = svc
            .memory_delete_rows(sid, "present_characters", &[1], MemoryWriteMode::AiNormal)
            .unwrap();
        assert_eq!(res["deleted"], json!([1]));
        svc.memory_upsert_rows(sid, "instant_physiology", &[valid_row_for("instant_physiology")], MemoryWriteMode::User)
            .unwrap();
        let res = svc
            .memory_delete_rows(sid, "instant_physiology", &[1], MemoryWriteMode::AiNormal)
            .unwrap();
        assert_eq!(res["deleted"], json!([1]));
        svc.memory_upsert_rows(sid, "romance_targets", &[valid_row_for("romance_targets")], MemoryWriteMode::User)
            .unwrap();
        for table in ["romance_targets", "important_characters", "nsfw_info", "character_relations", "romance_diary", "chronicle", "protagonist_info"] {
            let err = svc
                .memory_delete_rows(sid, table, &[1], MemoryWriteMode::AiNormal)
                .unwrap_err();
            assert!(err.contains("禁止 AI 删除"), "{table}: {err}");
        }

        // 压缩模式：纪要/日记可新增/更新/删除；其他表只能改写已有行，不能新增/删除。
        let diary_id = svc
            .memory_upsert_rows(sid, "romance_diary", &[valid_row_for("romance_diary")], MemoryWriteMode::Compression)
            .unwrap()["rows"][0]["row_id"]
            .as_i64()
            .unwrap();
        let res = svc
            .memory_upsert_rows(
                sid,
                "romance_diary",
                &[json!({"row_id": diary_id, "日记内容": "压缩后的日记"})],
                MemoryWriteMode::Compression,
            )
            .unwrap();
        assert_eq!(res["rows"][0]["action"], "updated");
        let res = svc
            .memory_delete_rows(sid, "romance_diary", &[diary_id], MemoryWriteMode::Compression)
            .unwrap();
        assert_eq!(res["deleted"], json!([diary_id]));

        let second_chronicle = set_field(valid_row_for("chronicle"), "编码索引", json!("AM0002"));
        let code_id = svc
            .memory_upsert_rows(sid, "chronicle", &[second_chronicle], MemoryWriteMode::Compression)
            .unwrap()["rows"][0]["row_id"]
            .as_i64()
            .unwrap();
        let res = svc
            .memory_upsert_rows(
                sid,
                "chronicle",
                &[json!({"row_id": code_id, "概览": "压缩合并后的概览"})],
                MemoryWriteMode::Compression,
            )
            .unwrap();
        assert_eq!(res["rows"][0]["action"], "updated");
        let res = svc
            .memory_delete_rows(sid, "chronicle", &[code_id], MemoryWriteMode::Compression)
            .unwrap();
        assert_eq!(res["deleted"], json!([code_id]));

        // 压缩模式其它表：可更新已有行，不允许新增或删除。
        svc.memory_upsert_rows(sid, "romance_targets", &[valid_row_for("romance_targets")], MemoryWriteMode::User)
            .unwrap();
        let res = svc
            .memory_upsert_rows(
                sid,
                "romance_targets",
                &[json!({"row_id": 1, "最近亲密互动": "压缩更新"})],
                MemoryWriteMode::Compression,
            )
            .unwrap();
        assert_eq!(res["rows"][0]["action"], "updated");
        let err = svc
            .memory_upsert_rows(
                sid,
                "romance_targets",
                &[set_field(valid_row_for("romance_targets"), "姓名", json!("新人"))],
                MemoryWriteMode::Compression,
            )
            .unwrap_err();
        assert!(err.contains("不允许新增"), "{err}");
        let err = svc
            .memory_delete_rows(sid, "romance_targets", &[1], MemoryWriteMode::Compression)
            .unwrap_err();
        assert!(err.contains("禁止删除"), "{err}");
        // 在场/即时压缩模式不允许新增。
        for table in ["present_characters", "instant_physiology"] {
            let err = svc
                .memory_upsert_rows(
                    sid,
                    table,
                    &[valid_row_for(table)],
                    MemoryWriteMode::Compression,
                )
                .unwrap_err();
            assert!(err.contains("不允许新增"), "{table}: {err}");
        }
        // 压缩模式允许删除在场/即时行。
        svc.memory_upsert_rows(sid, "present_characters", &[valid_row_for("present_characters")], MemoryWriteMode::User)
            .unwrap();
        let res = svc
            .memory_delete_rows(sid, "present_characters", &[2], MemoryWriteMode::Compression)
            .unwrap();
        assert_eq!(res["deleted"], json!([2]));

        // 用户窗口始终允许删除任意表。
        let res = svc
            .memory_delete_rows(sid, "romance_targets", &[1], MemoryWriteMode::User)
            .unwrap();
        assert_eq!(res["deleted"], json!([1]));
    }

    #[test]
    fn memory_validation_covers_all_nine_tables_formats_and_name_uniques() {
        let env = TempEnv::new("memory-validate");
        let svc = service(&env);
        let sid = seed_plain_session(&svc);

        for def in memory::tables() {
            let valid = valid_row_for(def.id);
            assert!(
                memory::parse_row_input(def, &valid).is_ok(),
                "{} valid row must pass",
                def.id
            );
            // 未知列。
            let bad = set_field(valid.clone(), "不存在列", json!("x"));
            let err = memory::parse_row_input(def, &bad).unwrap_err();
            assert!(err.contains("未知列") && err.contains("可用列"), "{}: {err}", def.id);
            // 类型错误：文本列给数字。
            if let Some(col) = def.columns.iter().find(|col| col.kind != memory::ColumnType::Int) {
                let bad = set_field(valid.clone(), col.name, json!(123));
                let err = memory::parse_row_input(def, &bad).unwrap_err();
                assert!(err.contains(col.name) && err.contains("类型错误"), "{}: {err}", def.id);
            }
            // 长度超限：按 Unicode 字符计数。
            if let Some(col) = def.columns.iter().find(|col| col.max_len.is_some()) {
                let bad = set_field(valid.clone(), col.name, json!("字".repeat(col.max_len.unwrap() + 1)));
                let err = memory::parse_row_input(def, &bad).unwrap_err();
                assert!(
                    err.contains(col.name) && err.contains("超长") && err.contains(&col.max_len.unwrap().to_string()),
                    "{}: {err}",
                    def.id
                );
            }
            // 格式/枚举错误（每张带格式约束的表都覆盖）。
            for col in def.columns.iter().filter_map(|col| col.format.map(|f| (col, f))) {
                let invalid = match col.1 {
                    memory::Format::Birthday => "2000-13-40",
                    memory::Format::Attitude => "恋人",
                    memory::Format::Emotion => "未知情绪",
                    memory::Format::DiaryEventType => "未知事件",
                    memory::Format::ChronicleCode => "BAD",
                    memory::Format::TimeSpan => "2026-02-04 08:00 - 2026-02-04 08:30",
                    memory::Format::DiaryTime => "2024/04/01 12:30",
                    memory::Format::DiaryContent => "<b>不允许</b>",
                };
                let bad = set_field(valid.clone(), col.0.name, json!(invalid));
                let err = memory::parse_row_input(def, &bad).unwrap_err();
                assert!(err.contains(col.0.name), "{}: {err}", def.id);
            }
        }

        // 五张姓名唯一键表：空姓名与改名为已有姓名。
        for table in [
            "romance_targets",
            "important_characters",
            "present_characters",
            "instant_physiology",
            "nsfw_info",
        ] {
            let first = set_field(valid_row_for(table), "姓名", json!("甲角色"));
            let second = set_field(valid_row_for(table), "姓名", json!("乙角色"));
            svc.memory_upsert_rows(sid, table, &[first, second], MemoryWriteMode::User)
                .unwrap();
            let err = svc
                .memory_upsert_rows(
                    sid,
                    table,
                    &[json!({"row_id": 2, "姓名": "甲角色"})],
                    MemoryWriteMode::User,
                )
                .unwrap_err();
            assert!(err.contains("已存在") && err.contains("甲角色"), "{table}: {err}");
            let err = svc
                .memory_upsert_rows(
                    sid,
                    table,
                    &[set_field(valid_row_for(table), "姓名", json!("   "))],
                    MemoryWriteMode::User,
                )
                .unwrap_err();
            assert!(err.contains("姓名") && err.contains("不能为空"), "{table}: {err}");
        }

        // 跨表/跨会话隔离、重开持久化、会话删除级联。
        let s2 = seed_plain_session(&svc);
        svc.memory_set_injection_mode(sid, "romance_targets", "tool_only")
            .unwrap();
        let reopened = service(&env);
        assert_eq!(
            reopened.memory_injection_mode(sid, "romance_targets").unwrap()["injection_mode"],
            "tool_only"
        );
        assert_eq!(
            reopened.memory_injection_mode(s2, "romance_targets").unwrap()["injection_mode"],
            "index_keyword"
        );
        let described = reopened.memory_describe_table(s2, "romance_targets").unwrap();
        assert_eq!(described["id"], "romance_targets");
        assert_eq!(described["default_injection"], "index_keyword");
        let rows1 = reopened.memory_table_rows(sid, "romance_targets").unwrap();
        let rows2 = reopened.memory_table_rows(s2, "romance_targets").unwrap();
        assert_eq!(rows1["total_rows"], 2);
        assert_eq!(rows2["total_rows"], 0);

        reopened.delete_session(sid).unwrap();
        assert!(reopened.memory_list_tables(sid).unwrap_err().contains("会话不存在"));
        let conn = Connection::open(env.db()).unwrap();
        for table in ["memory_rows", "memory_table_settings", "memory_counters"] {
            let count: i64 = conn
                .query_row(
                    &format!("SELECT COUNT(*) FROM {table} WHERE session_id = ?1"),
                    [sid],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(count, 0, "{table} must cascade on session delete");
        }
    }

    #[test]
    fn fake_model_calls_read_only_memory_tools_for_injected_and_uninjected_tables() {
        let env = TempEnv::new("memory-tools");
        let scripts = vec![
            Script::ToolCalls {
                content: vec![],
                calls: vec![
                    tool_call("m1", "table_list", "{}"),
                    tool_call("m2", "table_describe", "{\"table\":\"nsfw_info\"}"),
                    tool_call("m3", "table_read", "{\"table\":\"nsfw_info\"}"),
                    tool_call(
                        "m4",
                        "table_read",
                        "{\"table\":\"romance_targets\",\"query\":\"Mika\"}",
                    ),
                    tool_call("m5", "table_read", "{\"table\":\"chronicle\"}"),
                    tool_call("m6", "table_describe", "{\"table\":\"no_such_table\"}"),
                    tool_call("m7", "table_read", "{\"table\":\"romance_targets\",\"limit\":1}"),
                    tool_call("m8", "table_upsert", "{}"),
                ],
            },
            Script::Chunks(vec!["读完了".into()]),
        ];
        let (svc, model, _) = chat_service(&env, scripts);
        let (sid, _, _) = seed_session(&svc);
        svc.memory_upsert_rows(sid, "romance_targets", &[valid_row_for("romance_targets")], MemoryWriteMode::User)
            .unwrap();
        let mika = set_field(valid_row_for("romance_targets"), "姓名", json!("Mika"));
        svc.memory_upsert_rows(sid, "romance_targets", &[mika], MemoryWriteMode::User)
            .unwrap();
        svc.memory_upsert_rows(sid, "nsfw_info", &[valid_row_for("nsfw_info")], MemoryWriteMode::User)
            .unwrap();

        let snapshot = svc.send_message(sid, "你好", "req-readtools").unwrap();
        assert_eq!(
            contents(&snapshot),
            vec![
                ("user".into(), "你好".into()),
                ("assistant".into(), "读完了".into())
            ]
        );
        let requests = model.requests();
        assert_eq!(requests.len(), 2);
        // nsfw_info 默认无索引关键词命中；当前输入未提 Aria，因此不进提示词，但工具可读。
        let first_prompt = &requests[0].messages[0].content;
        assert!(!first_prompt.contains("Aria身体基线"), "{first_prompt}");
        assert!(first_prompt.contains("163cm") == false);
        let tool_messages: Vec<Value> = requests[1]
            .messages
            .iter()
            .filter(|message| message.role == "tool")
            .map(|message| serde_json::from_str(&message.content).unwrap())
            .collect();
        assert_eq!(tool_messages.len(), 8);

        // table_list：九张表、列/唯一键/默认与当前注入方式、规则。
        let list = &tool_messages[0];
        assert_eq!(list["ok"], true);
        assert_eq!(list["tables"].as_array().unwrap().len(), 9);
        let ids: Vec<&str> = list["tables"]
            .as_array()
            .unwrap()
            .iter()
            .map(|table| table["id"].as_str().unwrap())
            .collect();
        assert_eq!(
            ids,
            vec![
                "protagonist_info",
                "romance_targets",
                "important_characters",
                "character_relations",
                "present_characters",
                "instant_physiology",
                "nsfw_info",
                "romance_diary",
                "chronicle"
            ]
        );
        let romance = list["tables"].as_array().unwrap().iter().find(|t| t["id"] == "romance_targets").unwrap();
        assert_eq!(romance["name"], "恋爱对象表");
        assert_eq!(romance["unique_key"], "姓名");
        assert_eq!(romance["default_injection"], "index_keyword");
        assert_eq!(romance["injection_mode"], "index_keyword");
        assert_eq!(romance["row_count"], 2);
        assert!(romance["rules"].as_str().unwrap().contains("好像不讨厌待在一起"));
        assert!(romance["rules"].as_str().unwrap().contains("肤色、发型、发色、瞳色"));
        assert!(!romance["rules"].as_str().unwrap().contains("SQL示例"));

        // table_describe：完整列约束、唯一键、注入方式、索引/关键词与清理规则。
        let describe = &tool_messages[1];
        assert_eq!(describe["ok"], true);
        assert_eq!(describe["id"], "nsfw_info");
        assert_eq!(describe["unique_key"], "姓名");
        assert_eq!(describe["default_injection"], "index_keyword");
        assert_eq!(describe["index_columns"], json!([]));
        assert_eq!(describe["keyword_columns"], json!(["姓名"]));
        assert_eq!(describe["ai_normal_delete"], false);
        let columns = describe["columns"].as_array().unwrap();
        assert!(columns.iter().any(|col| col["name"] == "身高/体重" && col["type"] == "text" && col["max_len"] == 40));
        assert!(columns.iter().any(|col| col["name"] == "调教值" && col["type"] == "int" && col["max"] == 1000));
        assert!(describe["rules"].as_str().unwrap().contains("身体基线"));
        assert!(describe["rules"].as_str().unwrap().contains("同名覆盖"));

        // table_read：默认 20 行、按最近更新排序（同批量 row_id DESC）、总行数、包含查询。
        let read_nsfw = &tool_messages[2];
        assert_eq!(read_nsfw["ok"], true);
        assert_eq!(read_nsfw["total_rows"], 1);
        assert_eq!(read_nsfw["returned"], 1);
        assert_eq!(read_nsfw["rows"][0]["姓名"], "Aria");
        assert_eq!(read_nsfw["rows"][0]["身材与特异性征"], "Aria身体基线");
        assert!(read_nsfw["rows"][0]["updated_at"].as_i64().is_some());

        let read_query = &tool_messages[3];
        assert_eq!(read_query["ok"], true);
        assert_eq!(read_query["total_rows"], 2);
        assert_eq!(read_query["matched_rows"], 1);
        assert_eq!(read_query["rows"][0]["姓名"], "Mika");

        let read_empty = &tool_messages[4];
        assert_eq!(read_empty["ok"], true);
        assert_eq!(read_empty["total_rows"], 0);
        assert_eq!(read_empty["rows"], json!([]));

        let bad_describe = &tool_messages[5];
        assert_eq!(bad_describe["ok"], false);
        let err = bad_describe["error"].as_str().unwrap();
        assert!(err.contains("未知记忆表") && err.contains("可用表"), "{err}");

        // limit=1 返回最近更新的行（Mika 后插入）。
        let read_limit = &tool_messages[6];
        assert_eq!(read_limit["returned"], 1);
        assert_eq!(read_limit["total_rows"], 2);
        assert_eq!(read_limit["rows"][0]["姓名"], "Mika");

        // 主模型没有写表工具；写工具调用返回可读错误且不破坏对话。
        let write_attempt = &tool_messages[7];
        assert_eq!(write_attempt["ok"], false);
        assert!(write_attempt["error"].as_str().unwrap().contains("未知工具"));
    }

    #[test]
    fn memory_window_edits_persist_validation_rejects_and_next_main_request_uses_changes() {
        let env = TempEnv::new("memory-window-ticket");
        let scripts = vec![
            Script::Chunks(vec!["回复一".into()]),
            Script::Chunks(vec!["回复二".into()]),
        ];
        let (svc, model, _) = chat_service(&env, scripts);
        let (sid, _, _) = seed_session(&svc);

        // 初始为空：9 张表、0 行、默认注入方式。
        let listed = svc.memory_list_tables(sid).unwrap();
        let tables = listed["tables"].as_array().unwrap();
        assert_eq!(tables.len(), 9);
        assert!(tables.iter().all(|table| table["row_count"] == 0));

        // 用户窗口为每张表新增一行。
        for def in memory::tables() {
            let res = svc
                .memory_upsert_rows(
                    sid,
                    def.id,
                    &[valid_row_for(def.id)],
                    MemoryWriteMode::User,
                )
                .unwrap();
            assert_eq!(res["rows"][0]["row_id"], 1, "{}", def.id);
            assert_eq!(res["rows"][0]["action"], "inserted", "{}", def.id);
        }
        let listed = svc.memory_list_tables(sid).unwrap();
        for table in listed["tables"].as_array().unwrap() {
            assert_eq!(table["row_count"], 1, "{}", table["id"]);
        }

        // 单元格编辑（部分字段更新）只改该字段，其余列保持原值。
        let res = svc
            .memory_upsert_rows(
                sid,
                "romance_targets",
                &[json!({"row_id": 1, "最近亲密互动": "窗边拥抱"})],
                MemoryWriteMode::User,
            )
            .unwrap();
        assert_eq!(res["rows"][0]["action"], "updated");
        let rows = svc.memory_table_rows(sid, "romance_targets").unwrap();
        assert_eq!(rows["rows"][0]["最近亲密互动"], "窗边拥抱");
        assert_eq!(rows["rows"][0]["姓名"], "Aria");
        assert_eq!(rows["rows"][0]["过往经历"], "Aria的秘密过往");

        // 新增第二行与删除该行（用户模式允许全部表的新增/更新/删除）。
        let added = set_field(valid_row_for("important_characters"), "姓名", json!("新角色"));
        let res = svc
            .memory_upsert_rows(sid, "important_characters", &[added], MemoryWriteMode::User)
            .unwrap();
        let added_id = res["rows"][0]["row_id"].as_i64().unwrap();
        assert_eq!(added_id, 2);
        assert_eq!(
            svc.memory_table_rows(sid, "important_characters").unwrap()["total_rows"],
            2
        );
        let existing_name = valid_row_for("important_characters")["姓名"].clone();
        let duplicate_name = svc
            .memory_upsert_rows(
                sid,
                "important_characters",
                &[json!({"row_id": added_id, "姓名": existing_name})],
                MemoryWriteMode::User,
            )
            .unwrap_err();
        assert!(duplicate_name.contains("已存在"), "{duplicate_name}");
        let res = svc
            .memory_delete_rows(sid, "important_characters", &[added_id], MemoryWriteMode::User)
            .unwrap();
        assert_eq!(res["deleted"], json!([2]));
        assert_eq!(
            svc.memory_table_rows(sid, "important_characters").unwrap()["total_rows"],
            1
        );

        // 非法输入整批拒绝并提示，原有数据保持不变。
        let romance_def = memory::table_def("romance_targets").unwrap();
        let too_long = "字".repeat(
            romance_def
                .column("外貌特征")
                .unwrap()
                .max_len
                .unwrap()
                + 1,
        );
        let bad_cases = vec![
            (
                "romance_targets",
                json!({"row_id": 1, "不存在列": "x"}),
                "未知列",
            ),
            (
                "romance_targets",
                json!({"row_id": 1, "姓名": "Aria", "一句话介绍": 123}),
                "类型错误",
            ),
            (
                "romance_targets",
                json!({"row_id": 1, "外貌特征": too_long}),
                "超长",
            ),
            (
                "protagonist_info",
                json!({"row_id": 1, "生日": "2000-13-40"}),
                "生日",
            ),
            (
                "protagonist_info",
                json!({"row_id": 1, "瑟瑟能量": "abc"}),
                "瑟瑟能量",
            ),
            (
                "romance_targets",
                json!({"row_id": 1, "姓名": "   "}),
                "不能为空",
            ),
        ];
        for (table, bad_row, needle) in bad_cases {
            let err = svc
                .memory_upsert_rows(sid, table, &[bad_row], MemoryWriteMode::User)
                .unwrap_err();
            assert!(err.contains(needle), "{table}: {err}");
        }
        let rows = svc.memory_table_rows(sid, "romance_targets").unwrap();
        assert_eq!(rows["total_rows"], 1);
        assert_eq!(rows["rows"][0]["最近亲密互动"], "窗边拥抱");
        assert_eq!(
            svc.memory_table_rows(sid, "protagonist_info").unwrap()["rows"][0]["生日"],
            valid_row_for("protagonist_info")["生日"]
        );

        // 注入方式切换持久化，且下一次主模型请求立即按新注入方式组装并使用最新行数据。
        svc.memory_set_injection_mode(sid, "romance_targets", "full")
            .unwrap();
        svc.send_message(sid, "今天天气不错", "mw-req-1").unwrap();
        let first_system = &model.requests()[0].messages[0].content;
        assert!(first_system.contains("【恋爱对象表（romance_targets）· 整表】"), "{first_system}");
        assert!(first_system.contains("窗边拥抱"), "{first_system}");

        svc.memory_upsert_rows(
            sid,
            "romance_targets",
            &[json!({"row_id": 1, "最近亲密互动": "牵手散步"})],
            MemoryWriteMode::User,
        )
        .unwrap();
        svc.memory_set_injection_mode(sid, "romance_targets", "tool_only")
            .unwrap();
        svc.send_message(sid, "Aria来了", "mw-req-2").unwrap();
        let second_system = &model.requests()[1].messages[0].content;
        assert!(second_system.contains("【记忆表规则】"), "{second_system}");
        assert!(second_system.contains("记录对主角有恋爱关系或潜在恋爱关系"), "{second_system}");
        assert!(!second_system.contains("【恋爱对象表（romance_targets）· 索引】"), "{second_system}");
        assert!(!second_system.contains("牵手散步"), "{second_system}");
        assert!(!second_system.contains("窗边拥抱"), "{second_system}");

        // 重开后编辑结果、注入模式与行计数持久化。
        let reopened = service(&env);
        let described = reopened.memory_describe_table(sid, "romance_targets").unwrap();
        assert_eq!(described["injection_mode"], "tool_only");
        assert_eq!(described["row_count"], 1);
        let rows = reopened.memory_table_rows(sid, "romance_targets").unwrap();
        assert_eq!(rows["rows"][0]["最近亲密互动"], "牵手散步");
        assert_eq!(
            reopened
                .memory_injection_mode(sid, "romance_targets")
                .unwrap()["injection_mode"],
            "tool_only"
        );

        // 用户模式可确认删除任意表的行（全部 9 张表）。
        for def in memory::tables() {
            let res = svc
                .memory_delete_rows(sid, def.id, &[1], MemoryWriteMode::User)
                .unwrap();
            assert_eq!(res["deleted"], json!([1]), "{}", def.id);
            assert_eq!(
                svc.memory_table_rows(sid, def.id).unwrap()["total_rows"],
                0,
                "{}",
                def.id
            );
        }
    }

    fn tool_args_call(id: &str, name: &str, args: Value) -> ScriptToolCall {
        tool_call(id, name, &args.to_string())
    }

    fn seed_memory_session(svc: &AiService) -> i64 {
        let sid = seed_plain_session(svc);
        svc.insert_message(sid, "user", "参考消息").unwrap();
        sid
    }

    fn configure_memory_model(svc: &AiService) {
        svc.set_memory_model("http://127.0.0.1:9/v1", "memory-model", "sk-memory")
            .unwrap();
    }

    fn tool_results(request: &ChatRequest) -> Vec<Value> {
        request
            .messages
            .iter()
            .filter(|message| message.role == "tool")
            .map(|message| serde_json::from_str(&message.content).unwrap())
            .collect()
    }

    #[test]
    fn memory_model_settings_save_copy_merge_persist_and_unconfigured_error() {
        let env = TempEnv::new("memory-settings");
        std::fs::write(
            env.config(),
            r#"{"port":9001,"api_key":"keep-key","ai":{"main_model":{"base_url":"https://main.example/v1","model":"main-model","api_key":"sk-main"},"extra":"keep-ai"}}"#,
        )
        .unwrap();
        let svc = service(&env);
        let state = svc.get_state().unwrap();
        assert_eq!(
            state["memory_model"],
            json!({"base_url": "", "model": "", "api_key": ""})
        );
        assert_eq!(
            state["main_model"],
            json!({"base_url": "https://main.example/v1", "model": "main-model", "api_key": "sk-main"})
        );

        let state = svc
            .set_memory_model(" https://mem.example/v1 ", " mem-model ", " sk-mem ")
            .unwrap();
        assert_eq!(
            state["memory_model"],
            json!({"base_url": "https://mem.example/v1", "model": "mem-model", "api_key": "sk-mem"})
        );
        assert_eq!(state["main_model"]["model"], "main-model");
        let cfg = read_config(&env.config());
        assert_eq!(cfg["port"], 9001);
        assert_eq!(cfg["api_key"], "keep-key");
        assert_eq!(cfg["ai"]["extra"], "keep-ai");
        assert_eq!(cfg["ai"]["main_model"]["model"], "main-model");
        assert_eq!(cfg["ai"]["memory_model"]["model"], "mem-model");

        // API Key 可为空。
        svc.set_memory_model("https://mem.example/v1", "mem-model", "  ")
            .unwrap();
        assert_eq!(
            svc.get_state().unwrap()["memory_model"]["api_key"],
            ""
        );

        // 一键复制主模型配置。
        let state = svc.copy_main_model_to_memory().unwrap();
        assert_eq!(
            state["memory_model"],
            json!({"base_url": "https://main.example/v1", "model": "main-model", "api_key": "sk-main"})
        );
        let reopened = service(&env);
        assert_eq!(
            reopened.get_state().unwrap()["memory_model"],
            json!({"base_url": "https://main.example/v1", "model": "main-model", "api_key": "sk-main"})
        );

        // 未配置时给出明确提示并发出开始/失败事件，不请求模型。
        let env2 = TempEnv::new("memory-unconfigured");
        let (svc2, model2, sink2) = chat_service(&env2, vec![]);
        let sid = seed_plain_session(&svc2);
        svc2.insert_message(sid, "user", "你好").unwrap();
        let err = svc2.update_memory_now(sid, "req-unconfigured").unwrap_err();
        assert!(err.contains("记忆模型") && err.contains("Base URL"), "{err}");
        assert!(model2.requests().is_empty());
        let events = sink2.events();
        assert!(matches!(
            events.first(),
            Some(AiEvent::MemoryUpdateStarted { session_id, request_id })
                if *session_id == sid && request_id == "req-unconfigured"
        ));
        assert!(matches!(
            events.last(),
            Some(AiEvent::MemoryUpdateFailed { message, .. }) if message == &err
        ));

        // 缺少模型名称同样明确报错。
        svc2.set_memory_model("https://mem.example/v1", " ", "").unwrap();
        let err = svc2
            .update_memory_now(sid, "req-unconfigured-model")
            .unwrap_err();
        assert!(err.contains("记忆模型") && err.contains("模型"), "{err}");
    }

    #[test]
    fn memory_model_write_tools_cover_upsert_keys_validation_permissions_and_retry() {
        let env = TempEnv::new("memory-model-write");
        let mika_romance = set_field(valid_row_for("romance_targets"), "姓名", json!("Mika"));
        let mika_romance = set_field(mika_romance, "外貌特征", json!("黑色短发，琥珀色眼眸"));
        let second_diary = set_field(
            valid_row_for("romance_diary"),
            "日记内容",
            json!("第二篇日记内容"),
        );
        let round1_calls = vec![
            tool_args_call(
                "c1",
                "table_upsert",
                json!({"table": "protagonist_info", "rows": [valid_row_for("protagonist_info")]}),
            ),
            tool_args_call(
                "c2",
                "table_upsert",
                json!({"table": "protagonist_info", "rows": [{"row_id": 2, "近况": "非法"}]}),
            ),
            tool_args_call(
                "c3",
                "table_upsert",
                json!({"table": "protagonist_info", "rows": [{"近况": "更新状态"}]}),
            ),
            tool_args_call(
                "c4",
                "table_upsert",
                json!({"table": "romance_targets", "rows": [valid_row_for("romance_targets")]}),
            ),
            tool_args_call(
                "c5",
                "table_upsert",
                json!({"table": "romance_targets", "rows": [mika_romance]}),
            ),
            tool_args_call(
                "c6",
                "table_upsert",
                json!({"table": "romance_targets", "rows": [{"row_id": 2, "姓名": "Aria"}]}),
            ),
            tool_args_call(
                "c7",
                "table_upsert",
                json!({"table": "romance_targets", "rows": [{"姓名": "Aria", "最近亲密互动": "一起散步"}]}),
            ),
            tool_args_call(
                "c8",
                "table_upsert",
                json!({"table": "important_characters", "rows": [valid_row_for("important_characters")]}),
            ),
            tool_args_call(
                "c9",
                "table_upsert",
                json!({"table": "present_characters", "rows": [valid_row_for("present_characters")]}),
            ),
            tool_args_call(
                "c10",
                "table_upsert",
                json!({"table": "instant_physiology", "rows": [valid_row_for("instant_physiology")]}),
            ),
            tool_args_call(
                "c11",
                "table_upsert",
                json!({"table": "nsfw_info", "rows": [valid_row_for("nsfw_info")]}),
            ),
            tool_args_call(
                "c12",
                "table_upsert",
                json!({"table": "character_relations", "rows": [valid_row_for("character_relations")]}),
            ),
            tool_args_call(
                "c13",
                "table_upsert",
                json!({"table": "character_relations", "rows": [{"人物A": "校长", "人物B": "Aria", "关系状态": "更新后的关系状态"}]}),
            ),
            tool_args_call(
                "c14",
                "table_upsert",
                json!({"table": "chronicle", "rows": [valid_row_for("chronicle")]}),
            ),
            tool_args_call(
                "c15",
                "table_upsert",
                json!({"table": "chronicle", "rows": [{"编码索引": "AM0001", "概览": "试图更新"}]}),
            ),
            tool_args_call(
                "c16",
                "table_upsert",
                json!({"table": "romance_diary", "rows": [valid_row_for("romance_diary")]}),
            ),
            tool_args_call(
                "c17",
                "table_upsert",
                json!({"table": "romance_diary", "rows": [{"row_id": 1, "日记内容": "试图更新日记"}]}),
            ),
            tool_args_call(
                "c18",
                "table_upsert",
                json!({"table": "nsfw_info", "rows": [{"姓名": "Aria", "调教值": "3"}]}),
            ),
            tool_args_call(
                "c19",
                "table_upsert",
                json!({"table": "nsfw_info", "rows": [{"姓名": "Aria", "调教值": 1001}]}),
            ),
            tool_args_call(
                "c20",
                "table_upsert",
                json!({"table": "romance_targets", "rows": [{"姓名": "Aria", "未知列": "x"}]}),
            ),
            tool_args_call(
                "c21",
                "table_delete",
                json!({"table": "romance_targets", "row_ids": [1]}),
            ),
            tool_args_call(
                "c22",
                "table_delete",
                json!({"table": "present_characters", "row_ids": [1]}),
            ),
            tool_args_call(
                "c23",
                "table_delete",
                json!({"table": "instant_physiology", "row_ids": [1]}),
            ),
        ];
        let round2_calls = vec![
            tool_args_call(
                "c24",
                "table_upsert",
                json!({"table": "romance_diary", "rows": [second_diary]}),
            ),
            tool_args_call(
                "c25",
                "table_upsert",
                json!({"table": "present_characters", "rows": [valid_row_for("present_characters")]}),
            ),
            tool_args_call(
                "c26",
                "table_read",
                json!({"table": "present_characters"}),
            ),
        ];
        let scripts = vec![
            Script::ToolCalls {
                content: vec![],
                calls: round1_calls,
            },
            Script::ToolCalls {
                content: vec![],
                calls: round2_calls,
            },
            Script::Chunks(vec!["整理完成".into()]),
        ];
        let (svc, model, sink) = chat_service(&env, scripts);
        let sid = seed_memory_session(&svc);
        configure_memory_model(&svc);

        let summary = svc.update_memory_now(sid, "req-write-tools").unwrap();
        assert_eq!(summary["ok"], true);
        assert_eq!(summary["rounds"], 2);
        assert_eq!(summary["tool_calls"], 26);
        assert_eq!(summary["inserted"], 12);
        assert_eq!(summary["updated"], 3);
        assert_eq!(summary["deleted"], 2);
        assert_eq!(summary["summary"], "整理完成");

        let requests = model.requests();
        assert_eq!(requests.len(), 3);
        for request in &requests {
            assert_eq!(request.base_url, "http://127.0.0.1:9/v1");
            assert_eq!(request.model, "memory-model");
            assert_eq!(request.api_key, "sk-memory");
            let names: Vec<&str> = request
                .tools
                .iter()
                .map(|tool| tool["function"]["name"].as_str().unwrap())
                .collect();
            assert_eq!(
                names,
                vec![
                    "table_list",
                    "table_describe",
                    "table_read",
                    "table_upsert",
                    "table_delete"
                ]
            );
        }
        let results = tool_results(&requests[2]);
        assert_eq!(results.len(), 26);
        // 主角单行与部分合并。
        assert_eq!(results[0]["ok"], true);
        assert_eq!(results[0]["rows"][0]["row_id"], 1);
        assert_eq!(results[0]["rows"][0]["action"], "inserted");
        assert_eq!(results[1]["ok"], false);
        let err = results[1]["error"].as_str().unwrap();
        assert!(err.contains("row_id=1") && err.contains("单行"), "{err}");
        assert_eq!(results[2]["ok"], true);
        assert_eq!(results[2]["rows"][0]["action"], "updated");
        assert_eq!(results[2]["rows"][0]["近况"], "更新状态");
        assert_eq!(
            results[2]["rows"][0]["外貌特征"],
            "短黑发，灰色眼睛，黑色外套"
        );
        // 姓名唯一键、row_id 与唯一键指向不同行的冲突、部分合并。
        assert_eq!(results[3]["rows"][0]["action"], "inserted");
        assert_eq!(results[4]["rows"][0]["action"], "inserted");
        assert_eq!(results[4]["rows"][0]["姓名"], "Mika");
        assert_eq!(results[5]["ok"], false);
        let err = results[5]["error"].as_str().unwrap();
        assert!(err.contains("指向不同"), "{err}");
        assert_eq!(results[6]["ok"], true);
        assert_eq!(results[6]["rows"][0]["row_id"], 1);
        assert_eq!(results[6]["rows"][0]["最近亲密互动"], "一起散步");
        assert_eq!(
            results[6]["rows"][0]["外貌特征"],
            "冷白肤色，黑色长直发，灰蓝色眼眸，五官清冷"
        );
        // 其余唯一键表与人物关系无序对。
        assert_eq!(results[7]["rows"][0]["action"], "inserted");
        assert_eq!(results[8]["rows"][0]["row_id"], 1);
        assert_eq!(results[9]["rows"][0]["row_id"], 1);
        assert_eq!(results[10]["rows"][0]["row_id"], 1);
        assert_eq!(results[11]["rows"][0]["row_id"], 1);
        assert_eq!(results[12]["ok"], true);
        assert_eq!(results[12]["rows"][0]["row_id"], 1);
        assert_eq!(results[12]["rows"][0]["action"], "updated");
        assert_eq!(results[12]["rows"][0]["关系状态"], "更新后的关系状态");
        assert_eq!(results[13]["rows"][0]["编码索引"], "AM0001");
        // 普通整理禁止更新纪要/日记已有行。
        assert_eq!(results[14]["ok"], false);
        let err = results[14]["error"].as_str().unwrap();
        assert!(err.contains("禁止更新") && err.contains("编码索引"), "{err}");
        assert_eq!(results[15]["rows"][0]["action"], "inserted");
        assert_eq!(results[16]["ok"], false);
        let err = results[16]["error"].as_str().unwrap();
        assert!(err.contains("禁止更新"), "{err}");
        // 类型/范围/未知列错误可读。
        assert_eq!(results[17]["ok"], false);
        let err = results[17]["error"].as_str().unwrap();
        assert!(err.contains("调教值") && err.contains("类型错误"), "{err}");
        assert_eq!(results[18]["ok"], false);
        let err = results[18]["error"].as_str().unwrap();
        assert!(err.contains("调教值") && err.contains("1000"), "{err}");
        assert_eq!(results[19]["ok"], false);
        let err = results[19]["error"].as_str().unwrap();
        assert!(err.contains("未知列") && err.contains("可用列"), "{err}");
        // 删除权限矩阵：仅在场/即时允许。
        assert_eq!(results[20]["ok"], false);
        let err = results[20]["error"].as_str().unwrap();
        assert!(err.contains("禁止 AI 删除"), "{err}");
        assert_eq!(results[21]["ok"], true);
        assert_eq!(results[21]["deleted"], json!([1]));
        assert_eq!(results[22]["ok"], true);
        assert_eq!(results[22]["deleted"], json!([1]));
        // 模型收到错误后在同一整理任务内修正重试。
        assert_eq!(results[23]["ok"], true);
        assert_eq!(results[23]["rows"][0]["row_id"], 2);
        assert_eq!(results[23]["rows"][0]["日记内容"], "第二篇日记内容");
        assert_eq!(results[24]["ok"], true);
        assert_eq!(results[24]["rows"][0]["row_id"], 2);
        assert_eq!(results[25]["ok"], true);
        assert_eq!(results[25]["total_rows"], 1);

        // 持久化结果与重开可见性。
        let rows = svc.memory_table_rows(sid, "protagonist_info").unwrap();
        assert_eq!(rows["total_rows"], 1);
        assert_eq!(rows["rows"][0]["近况"], "更新状态");
        let rows = svc.memory_table_rows(sid, "romance_targets").unwrap();
        assert_eq!(rows["total_rows"], 2);
        let aria = rows["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["姓名"] == "Aria")
            .unwrap();
        assert_eq!(aria["最近亲密互动"], "一起散步");
        assert_eq!(aria["外貌特征"], "冷白肤色，黑色长直发，灰蓝色眼眸，五官清冷");
        assert_eq!(svc.memory_table_rows(sid, "important_characters").unwrap()["total_rows"], 1);
        let present = svc.memory_table_rows(sid, "present_characters").unwrap();
        assert_eq!(present["total_rows"], 1);
        assert_eq!(present["rows"][0]["row_id"], 2);
        assert_eq!(svc.memory_table_rows(sid, "instant_physiology").unwrap()["total_rows"], 0);
        assert_eq!(svc.memory_table_rows(sid, "nsfw_info").unwrap()["total_rows"], 1);
        let relations = svc.memory_table_rows(sid, "character_relations").unwrap();
        assert_eq!(relations["total_rows"], 1);
        assert_eq!(relations["rows"][0]["关系状态"], "更新后的关系状态");
        let chronicle = svc.memory_table_rows(sid, "chronicle").unwrap();
        assert_eq!(chronicle["total_rows"], 1);
        assert_eq!(chronicle["rows"][0]["概览"], "Aria在教室");
        let diaries = svc.memory_table_rows(sid, "romance_diary").unwrap();
        assert_eq!(diaries["total_rows"], 2);
        assert_eq!(diaries["rows"][1]["日记内容"], "第二篇日记内容");

        let events = sink.events();
        assert_eq!(events.len(), 2);
        assert!(matches!(
            &events[0],
            AiEvent::MemoryUpdateStarted { session_id, request_id }
                if *session_id == sid && request_id == "req-write-tools"
        ));
        assert!(matches!(
            &events[1],
            AiEvent::MemoryUpdateSucceeded {
                rounds,
                tool_calls,
                inserted,
                updated,
                deleted,
                ..
            } if *rounds == 2 && *tool_calls == 26 && *inserted == 12 && *updated == 3 && *deleted == 2
        ));

        let reopened = service(&env);
        assert_eq!(
            reopened.memory_table_rows(sid, "romance_diary").unwrap()["total_rows"],
            2
        );
        assert_eq!(
            reopened.memory_table_rows(sid, "romance_targets").unwrap()["total_rows"],
            2
        );
    }

    #[test]
    fn memory_model_tool_loop_allows_twenty_rounds_then_fails() {
        let env = TempEnv::new("memory-cap-ok");
        let mut scripts: Vec<Script> = (0..20)
            .map(|i| Script::ToolCalls {
                content: vec![],
                calls: vec![tool_call(
                    &format!("m-{i}"),
                    "table_list",
                    "{}",
                )],
            })
            .collect();
        scripts.push(Script::Chunks(vec!["整理完成".into()]));
        let (svc, model, sink) = chat_service(&env, scripts);
        let sid = seed_memory_session(&svc);
        configure_memory_model(&svc);
        let summary = svc.update_memory_now(sid, "req-mem-20").unwrap();
        assert_eq!(summary["rounds"], 20);
        assert_eq!(summary["tool_calls"], 20);
        assert_eq!(model.requests().len(), 21);
        assert!(matches!(
            sink.events().last(),
            Some(AiEvent::MemoryUpdateSucceeded { rounds: 20, .. })
        ));

        let env2 = TempEnv::new("memory-cap-fail");
        let scripts: Vec<Script> = (0..21)
            .map(|i| Script::ToolCalls {
                content: vec![],
                calls: vec![tool_call(
                    &format!("m-{i}"),
                    "table_list",
                    "{}",
                )],
            })
            .collect();
        let (svc2, model2, sink2) = chat_service(&env2, scripts);
        let sid2 = seed_memory_session(&svc2);
        configure_memory_model(&svc2);
        let err = svc2.update_memory_now(sid2, "req-mem-21").unwrap_err();
        assert!(err.contains("20") && err.contains("记忆整理"), "{err}");
        assert_eq!(model2.requests().len(), 21);
        let events = sink2.events();
        assert!(matches!(events.first(), Some(AiEvent::MemoryUpdateStarted { .. })));
        assert!(matches!(
            events.last(),
            Some(AiEvent::MemoryUpdateFailed { message, .. }) if message == &err
        ));
    }

    #[test]
    fn manual_memory_update_prompt_uses_rules_snapshot_last_n_messages_and_persists() {
        let env = TempEnv::new("memory-manual");
        let scripts = vec![
            Script::ToolCalls {
                content: vec![],
                calls: vec![
                    tool_args_call(
                        "m1",
                        "table_upsert",
                        json!({
                            "table": "romance_targets",
                            "rows": [set_field(
                                valid_row_for("romance_targets"),
                                "姓名",
                                json!("Mika")
                            )]
                        }),
                    ),
                    tool_args_call(
                        "m2",
                        "table_delete",
                        json!({"table": "present_characters", "row_ids": [1]}),
                    ),
                ],
            },
            Script::Chunks(vec!["整理完成".into()]),
            Script::Chunks(vec!["没有新变化".into()]),
        ];
        let (svc, model, sink) = chat_service(&env, scripts);
        let sid = seed_plain_session(&svc);
        configure_memory_model(&svc);
        svc.memory_upsert_rows(
            sid,
            "romance_targets",
            &[valid_row_for("romance_targets")],
            MemoryWriteMode::User,
        )
        .unwrap();
        svc.memory_upsert_rows(
            sid,
            "present_characters",
            &[valid_row_for("present_characters")],
            MemoryWriteMode::User,
        )
        .unwrap();
        svc.insert_message(sid, "user", "消息1 OLD_MARKER").unwrap();
        svc.insert_message(sid, "assistant", "消息2").unwrap();
        svc.insert_message(sid, "user", "消息3").unwrap();
        svc.insert_message(sid, "assistant", "消息4").unwrap();
        svc.insert_message(sid, "user", "消息5").unwrap();
        svc.insert_message(sid, "assistant", "消息6 Aria走过来").unwrap();

        let summary = svc.update_memory_now(sid, "req-manual-1").unwrap();
        assert_eq!(summary["ok"], true);
        assert_eq!(summary["rounds"], 1);
        assert_eq!(summary["inserted"], 1);
        assert_eq!(summary["updated"], 0);
        assert_eq!(summary["deleted"], 1);
        assert_eq!(summary["summary"], "整理完成");

        let requests = model.requests();
        assert_eq!(requests.len(), 2);
        let first = &requests[0];
        assert_eq!(first.model, "memory-model");
        assert_eq!(first.base_url, "http://127.0.0.1:9/v1");
        assert_eq!(first.api_key, "sk-memory");
        let names: Vec<&str> = first
            .tools
            .iter()
            .map(|tool| tool["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            vec![
                "table_list",
                "table_describe",
                "table_read",
                "table_upsert",
                "table_delete"
            ]
        );
        let system = &first.messages[0].content;
        assert!(system.contains("独立记忆整理模型"), "{system}");
        assert!(!system.contains("TF-ROCK 控制规则"), "{system}");
        for name in [
            "主角信息表",
            "恋爱对象表",
            "重要角色表",
            "人物关系表",
            "在场角色表",
            "即时生理反应表",
            "NSFW信息表",
            "恋爱日记表",
            "纪要表",
        ] {
            assert!(system.contains(name), "missing rule for {name}");
        }
        assert!(system.contains("好像不讨厌待在一起"), "{system}");
        assert!(system.contains("摄像头"), "{system}");
        assert!(system.contains("当前记忆表快照"), "{system}");
        assert!(system.contains("恋爱对象表（romance_targets）· 索引"), "{system}");
        assert!(system.contains("Aria的秘密过往"), "{system}");
        assert!(system.contains("关键词命中行"), "{system}");
        assert!(system.contains("靠在窗边看书"), "{system}");
        let user = &first.messages[1].content;
        assert!(user.contains("用户：消息5"), "{user}");
        assert!(user.contains("AI：消息6 Aria走过来"), "{user}");
        assert!(user.contains("AI：消息4"), "{user}");
        assert!(!user.contains("消息3"), "{user}");
        assert!(!user.contains("消息2"), "{user}");
        assert!(!user.contains("消息1"), "{user}");
        assert!(!user.contains("OLD_MARKER"), "{user}");

        let romance = svc.memory_table_rows(sid, "romance_targets").unwrap();
        assert_eq!(romance["total_rows"], 2);
        assert!(romance["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["姓名"] == "Mika"));
        assert_eq!(
            svc.memory_table_rows(sid, "present_characters").unwrap()["total_rows"],
            0
        );
        let events = sink.events();
        assert_eq!(events.len(), 2);
        assert!(matches!(
            &events[0],
            AiEvent::MemoryUpdateStarted { session_id, request_id }
                if *session_id == sid && request_id == "req-manual-1"
        ));
        assert!(matches!(
            &events[1],
            AiEvent::MemoryUpdateSucceeded { inserted: 1, deleted: 1, .. }
        ));

        // 读取 ai.auto_ref_layers：手动整理只携带最近 N 条消息。
        crate::settings::update_config(
            &env.config(),
            &json!({"ai": {"auto_ref_layers": 2}}),
        )
        .unwrap();
        svc.insert_message(sid, "user", "消息7 最新一句").unwrap();
        let summary2 = svc.update_memory_now(sid, "req-manual-2").unwrap();
        assert_eq!(summary2["rounds"], 0);
        assert_eq!(summary2["inserted"], 0);
        assert_eq!(summary2["summary"], "没有新变化");
        let requests = model.requests();
        assert_eq!(requests.len(), 3);
        let user2 = &requests[2].messages[1].content;
        assert!(user2.contains("AI：消息6 Aria走过来"), "{user2}");
        assert!(user2.contains("用户：消息7 最新一句"), "{user2}");
        assert!(!user2.contains("消息5"), "{user2}");
        assert!(!user2.contains("消息4"), "{user2}");

        let reopened = service(&env);
        assert_eq!(
            reopened.memory_table_rows(sid, "romance_targets").unwrap()["total_rows"],
            2
        );
        assert_eq!(
            reopened.memory_table_rows(sid, "present_characters").unwrap()["total_rows"],
            0
        );
    }

    #[test]
    fn manual_memory_update_failure_emits_event_and_retry_succeeds() {
        let env = TempEnv::new("memory-retry");
        let scripts = vec![
            Script::Fail {
                before: vec![],
                error: "memory server boom".into(),
            },
            Script::ToolCalls {
                content: vec![],
                calls: vec![tool_args_call(
                    "r1",
                    "table_upsert",
                    json!({"table": "romance_targets", "rows": [valid_row_for("romance_targets")]}),
                )],
            },
            Script::Chunks(vec!["重试完成".into()]),
        ];
        let (svc, model, sink) = chat_service(&env, scripts);
        let sid = seed_memory_session(&svc);
        configure_memory_model(&svc);

        let err = svc.update_memory_now(sid, "req-retry-1").unwrap_err();
        assert!(err.contains("memory server boom"), "{err}");
        let events = sink.events();
        assert_eq!(events.len(), 2);
        assert!(matches!(
            &events[0],
            AiEvent::MemoryUpdateStarted { request_id, .. } if request_id == "req-retry-1"
        ));
        assert!(matches!(
            &events[1],
            AiEvent::MemoryUpdateFailed { request_id, message, .. }
                if request_id == "req-retry-1" && message == &err
        ));
        assert_eq!(
            svc.memory_table_rows(sid, "romance_targets").unwrap()["total_rows"],
            0
        );

        let summary = svc.update_memory_now(sid, "req-retry-2").unwrap();
        assert_eq!(summary["inserted"], 1);
        assert_eq!(summary["summary"], "重试完成");
        let events = sink.events();
        assert_eq!(events.len(), 4);
        assert!(matches!(
            events.last(),
            Some(AiEvent::MemoryUpdateSucceeded { request_id, inserted: 1, .. })
                if request_id == "req-retry-2"
        ));
        assert_eq!(model.requests().len(), 3);
        let reopened = service(&env);
        assert_eq!(
            reopened.memory_table_rows(sid, "romance_targets").unwrap()["total_rows"],
            1
        );
    }

    fn is_memory_event(event: &AiEvent) -> bool {
        matches!(
            event,
            AiEvent::MemoryUpdateStarted { .. }
                | AiEvent::MemoryUpdateSucceeded { .. }
                | AiEvent::MemoryUpdateFailed { .. }
        )
    }

    fn wait_for_memory_events(sink: &RecordingSink, count: usize) -> Vec<AiEvent> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let events: Vec<AiEvent> = sink.events().into_iter().filter(is_memory_event).collect();
            if events.len() >= count || Instant::now() >= deadline {
                return events;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn wait_until<F: FnMut() -> bool>(mut condition: F, label: &str) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !condition() {
            assert!(Instant::now() < deadline, "等待超时：{label}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn auto_memory_schedule_settings_validate_merge_persist_and_expose_in_state() {
        let env = TempEnv::new("auto-settings");
        std::fs::write(
            env.config(),
            r#"{"port":9001,"api_key":"keep-key","ai":{"main_model":{"base_url":"https://main.example/v1","model":"main-model","api_key":"sk-main"},"extra":"keep-ai"}}"#,
        )
        .unwrap();
        let svc = service(&env);
        let state = svc.get_state().unwrap();
        assert_eq!(state["auto_interval_layers"], 2);
        assert_eq!(state["auto_ref_layers"], 3);

        assert!(svc.set_memory_schedule(0, 3).is_err());
        assert!(svc.set_memory_schedule(2, 0).is_err());
        assert!(svc.set_memory_schedule(-1, 2).is_err());

        let state = svc.set_memory_schedule(4, 5).unwrap();
        assert_eq!(state["auto_interval_layers"], 4);
        assert_eq!(state["auto_ref_layers"], 5);
        assert_eq!(state["main_model"]["model"], "main-model");
        let cfg = read_config(&env.config());
        assert_eq!(cfg["port"], 9001);
        assert_eq!(cfg["api_key"], "keep-key");
        assert_eq!(cfg["ai"]["extra"], "keep-ai");
        assert_eq!(cfg["ai"]["auto_interval_layers"], 4);
        assert_eq!(cfg["ai"]["auto_ref_layers"], 5);

        let reopened = service(&env);
        let state = reopened.get_state().unwrap();
        assert_eq!(state["auto_interval_layers"], 4);
        assert_eq!(state["auto_ref_layers"], 5);
    }

    #[test]
    fn auto_memory_default_interval_runs_background_and_waits_before_next_send_with_updated_table() {
        let env = TempEnv::new("auto-default");
        let gate = TestGate::new();
        let upsert_row = set_field(
            valid_row_for("protagonist_info"),
            "近况",
            json!("AUTO_UPDATED_近况"),
        );
        let scripts = vec![
            Script::Chunks(vec!["回复一".into()]),
            Script::Gate {
                gate: gate.clone(),
                inner: Box::new(Script::ToolCalls {
                    content: vec![],
                    calls: vec![tool_args_call(
                        "a1",
                        "table_upsert",
                        json!({"table": "protagonist_info", "rows": [upsert_row]}),
                    )],
                }),
            },
            Script::Chunks(vec!["整理完成一".into()]),
            Script::Chunks(vec!["回复二".into()]),
            Script::Chunks(vec!["整理完成二".into()]),
        ];
        let (svc, model, sink) = chat_service(&env, scripts);
        let sid = seed_plain_session(&svc);
        svc.set_main_model("http://127.0.0.1:9/v1", "test-model", "sk-test")
            .unwrap();
        configure_memory_model(&svc);

        let snapshot = svc.send_message(sid, "第一句", "req-1").unwrap();
        assert_eq!(contents(&snapshot).len(), 2);

        let events = wait_for_memory_events(&sink, 1);
        assert!(
            matches!(
                &events[0],
                AiEvent::MemoryUpdateStarted {
                    session_id,
                    request_id
                } if *session_id == sid && request_id.starts_with(AUTO_REQUEST_PREFIX)
            ),
            "{events:?}"
        );
        assert_eq!(svc.memory_schedule_state(sid).unwrap()["state"], "running");
        wait_until(|| model.requests().len() == 2, "主回复与后台整理请求各 1 次");
        let state = svc.memory_schedule_state(sid).unwrap();
        assert_eq!(state["total_layers"], 2);
        assert_eq!(state["pending"], true);

        // 后台整理在阻塞时 send_message 已经返回；下一条发送必须等待整理完成。
        let svc_clone = svc.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let handle = std::thread::spawn(move || {
            let result = svc_clone.send_message(sid, "第二句", "req-2");
            let _ = tx.send(result);
        });
        assert!(
            rx.recv_timeout(Duration::from_millis(150)).is_err(),
            "下一条发送应等待正在运行的记忆整理"
        );
        assert_eq!(
            svc.messages(sid).unwrap()["messages"].as_array().unwrap().len(),
            2
        );
        gate.release();
        handle.join().unwrap();
        let snapshot2 = rx.recv_timeout(Duration::from_secs(3)).expect("发送结果").unwrap();
        assert_eq!(contents(&snapshot2).len(), 4);

        let events2 = wait_for_memory_events(&sink, 4);
        assert_eq!(events2.len(), 4);
        assert!(matches!(
            &events2[1],
            AiEvent::MemoryUpdateSucceeded { inserted: 1, .. }
                if matches!(&events2[0], AiEvent::MemoryUpdateStarted { .. })
        ));
        assert!(matches!(
            &events2[3],
            AiEvent::MemoryUpdateSucceeded { .. }
        ));
        wait_until(
            || {
                let state = svc.memory_schedule_state(sid).unwrap();
                state["state"] == "idle" && state["processed_layers"] == 4
            },
            "第二轮整理完成且层基线为 4",
        );

        let requests = model.requests();
        assert_eq!(requests.len(), 5);
        let mem_prompt = &requests[1].messages[1].content;
        assert!(mem_prompt.contains("用户：第一句"), "{mem_prompt}");
        assert!(mem_prompt.contains("AI：回复一"), "{mem_prompt}");
        assert_eq!(requests[1].messages.len(), 2);
        let main2_system = &requests[3].messages[0].content;
        assert!(
            main2_system.contains("AUTO_UPDATED_近况"),
            "主请求应看到整理后的记忆表：{main2_system}"
        );
    }

    #[test]
    fn auto_memory_custom_interval_accumulates_layers_and_reference_window_limits_messages() {
        let env = TempEnv::new("auto-custom");
        let scripts = vec![
            Script::Chunks(vec!["回复一".into()]),
            Script::Chunks(vec!["回复二".into()]),
            Script::Chunks(vec!["完成二".into()]),
            Script::Chunks(vec!["回复三".into()]),
            Script::Chunks(vec!["回复四".into()]),
            Script::Chunks(vec!["完成四".into()]),
        ];
        let (svc, model, sink) = chat_service(&env, scripts);
        let sid = seed_plain_session(&svc);
        svc.set_main_model("http://127.0.0.1:9/v1", "test-model", "sk-test")
            .unwrap();
        configure_memory_model(&svc);
        let state = svc.set_memory_schedule(3, 2).unwrap();
        assert_eq!(state["auto_interval_layers"], 3);
        assert_eq!(state["auto_ref_layers"], 2);

        svc.send_message(sid, "第一句", "r1").unwrap();
        let state = svc.memory_schedule_state(sid).unwrap();
        assert_eq!(state["state"], "idle");
        assert_eq!(state["total_layers"], 2);
        assert_eq!(state["processed_layers"], 0);
        assert_eq!(model.requests().len(), 1);

        svc.send_message(sid, "第二句", "r2").unwrap();
        let events = wait_for_memory_events(&sink, 2);
        assert!(matches!(&events[1], AiEvent::MemoryUpdateSucceeded { .. }), "{events:?}");
        wait_until(
            || {
                let state = svc.memory_schedule_state(sid).unwrap();
                state["state"] == "idle" && state["processed_layers"] == 4
            },
            "累计 4 层后触发并处理至第 4 层",
        );
        assert_eq!(model.requests().len(), 3);
        let mem2 = &model.requests()[2];
        assert_eq!(mem2.messages.len(), 2);
        let mem2_user = &mem2.messages[1].content;
        assert!(mem2_user.contains("用户：第二句"), "{mem2_user}");
        assert!(mem2_user.contains("AI：回复二"), "{mem2_user}");
        assert!(!mem2_user.contains("第一句"), "{mem2_user}");
        assert!(!mem2_user.contains("回复一"), "{mem2_user}");

        // 第 3 轮累计 2 层 < 间隔 3：不触发。
        svc.send_message(sid, "第三句", "r3").unwrap();
        assert_eq!(model.requests().len(), 4);
        let state = svc.memory_schedule_state(sid).unwrap();
        assert_eq!(state["state"], "idle");
        assert_eq!(state["processed_layers"], 4);
        assert_eq!(state["total_layers"], 6);

        // 第 4 轮累计 4 层 >= 间隔 3：再次触发。
        svc.send_message(sid, "第四句", "r4").unwrap();
        let events4 = wait_for_memory_events(&sink, 4);
        assert!(matches!(&events4[3], AiEvent::MemoryUpdateSucceeded { .. }), "{events4:?}");
        wait_until(
            || {
                let state = svc.memory_schedule_state(sid).unwrap();
                state["state"] == "idle" && state["processed_layers"] == 8
            },
            "第 4 轮触发并处理至第 8 层",
        );
        let requests = model.requests();
        assert_eq!(requests.len(), 6);
        let mem4_user = &requests[5].messages[1].content;
        assert!(mem4_user.contains("用户：第四句"), "{mem4_user}");
        assert!(mem4_user.contains("AI：回复四"), "{mem4_user}");
        assert!(!mem4_user.contains("第三句"), "{mem4_user}");
        assert!(!mem4_user.contains("回复三"), "{mem4_user}");
        assert_eq!(requests[5].messages.len(), 2);
    }

    #[test]
    fn auto_memory_failure_skip_allows_resend_without_retrigger_loop() {
        let env = TempEnv::new("auto-skip");
        let scripts = vec![
            Script::Chunks(vec!["回复一".into()]),
            Script::Fail {
                before: vec![],
                error: "memory boom".into(),
            },
            Script::Chunks(vec!["回复二".into()]),
            Script::Chunks(vec!["第二轮完成".into()]),
        ];
        let (svc, model, sink) = chat_service(&env, scripts);
        let sid = seed_plain_session(&svc);
        svc.set_main_model("http://127.0.0.1:9/v1", "test-model", "sk-test")
            .unwrap();
        configure_memory_model(&svc);

        svc.send_message(sid, "第一句", "r1").unwrap();
        let events = wait_for_memory_events(&sink, 2);
        assert!(matches!(
            &events[1],
            AiEvent::MemoryUpdateFailed { message, .. } if message.contains("memory boom")
        ), "{events:?}");
        let state = svc.memory_schedule_state(sid).unwrap();
        assert_eq!(state["state"], "failed");
        assert_eq!(state["pending"], true);
        assert_eq!(state["total_layers"], 2);
        assert_eq!(state["processed_layers"], 0);
        assert!(state["last_error"].as_str().unwrap().contains("memory boom"));

        let err = svc.send_message(sid, "第二句", "r2").unwrap_err();
        assert!(err.contains("记忆整理失败") && err.contains("memory boom"), "{err}");
        assert_eq!(model.requests().len(), 2);
        assert_eq!(
            svc.messages(sid).unwrap()["messages"].as_array().unwrap().len(),
            2
        );

        let state = svc.skip_pending_memory_update(sid).unwrap();
        assert_eq!(state["state"], "idle");
        assert_eq!(state["pending"], false);
        assert_eq!(state["processed_layers"], 2);
        assert_eq!(state["unprocessed_layers"], 0);
        assert_eq!(state["skipped_count"], 1);
        assert!(state["last_error"].is_null());
        std::thread::sleep(Duration::from_millis(80));
        assert_eq!(model.requests().len(), 2, "跳过后不应立即重试旧整理");

        let snapshot = svc.send_message(sid, "第二句", "r2").unwrap();
        assert_eq!(contents(&snapshot).len(), 4);
        let events2 = wait_for_memory_events(&sink, 4);
        assert_eq!(events2.len(), 4, "{events2:?}");
        assert!(matches!(&events2[3], AiEvent::MemoryUpdateSucceeded { .. }), "{events2:?}");
        wait_until(
            || {
                let state = svc.memory_schedule_state(sid).unwrap();
                state["state"] == "idle" && state["processed_layers"] == 4
            },
            "新回合整理完成",
        );
        let requests = model.requests();
        assert_eq!(requests.len(), 4);
        let mem2_user = &requests[3].messages[1].content;
        assert!(mem2_user.contains("用户：第二句"), "{mem2_user}");
        assert!(mem2_user.contains("AI：回复二"), "{mem2_user}");
        assert!(!mem2_user.contains("用户：第一句"), "{mem2_user}");
    }

    #[test]
    fn auto_memory_failure_retry_then_send_sees_updated_table_and_updates_baseline() {
        let env = TempEnv::new("auto-retry");
        let retry_row = set_field(
            valid_row_for("protagonist_info"),
            "近况",
            json!("RETRY_MARKER_近况"),
        );
        let scripts = vec![
            Script::Chunks(vec!["回复一".into()]),
            Script::Fail {
                before: vec![],
                error: "retryable boom".into(),
            },
            Script::ToolCalls {
                content: vec![],
                calls: vec![tool_args_call(
                    "p1",
                    "table_upsert",
                    json!({"table": "protagonist_info", "rows": [retry_row]}),
                )],
            },
            Script::Chunks(vec!["重试完成".into()]),
            Script::Chunks(vec!["回复二".into()]),
            Script::Chunks(vec!["后续整理".into()]),
        ];
        let (svc, model, sink) = chat_service(&env, scripts);
        let sid = seed_plain_session(&svc);
        svc.set_main_model("http://127.0.0.1:9/v1", "test-model", "sk-test")
            .unwrap();
        configure_memory_model(&svc);

        svc.send_message(sid, "第一句", "r1").unwrap();
        let events = wait_for_memory_events(&sink, 2);
        assert!(matches!(&events[1], AiEvent::MemoryUpdateFailed { .. }), "{events:?}");
        assert_eq!(svc.memory_schedule_state(sid).unwrap()["state"], "failed");
        let err = svc.send_message(sid, "第二句", "r2").unwrap_err();
        assert!(err.contains("记忆整理失败"), "{err}");

        let summary = svc.retry_memory_update(sid, "retry-1").unwrap();
        assert_eq!(summary["inserted"], 1);
        let state = svc.memory_schedule_state(sid).unwrap();
        assert_eq!(state["state"], "idle");
        assert_eq!(state["processed_layers"], 2);
        assert_eq!(state["retry_count"], 1);
        assert!(state["last_error"].is_null());
        let events_retry = wait_for_memory_events(&sink, 4);
        assert!(matches!(
            &events_retry[3],
            AiEvent::MemoryUpdateSucceeded { inserted: 1, request_id, .. }
                if request_id == "retry-1"
        ));

        let snapshot = svc.send_message(sid, "第二句", "r2").unwrap();
        assert_eq!(contents(&snapshot).len(), 4);
        let requests = model.requests();
        assert_eq!(requests.len() >= 5, true);
        let main2_system = &requests[4].messages[0].content;
        assert!(
            main2_system.contains("RETRY_MARKER_近况"),
            "重试成功后的主请求应使用更新表：{main2_system}"
        );
        let _ = wait_for_memory_events(&sink, 6);
        wait_until(
            || {
                let state = svc.memory_schedule_state(sid).unwrap();
                state["state"] == "idle" && state["processed_layers"] == 4
            },
            "重试后新回合整理完成",
        );
        assert_eq!(model.requests().len(), 6);
    }

    #[test]
    fn manual_memory_update_advances_baseline_and_auto_does_not_duplicate() {
        let env = TempEnv::new("manual-baseline");
        let scripts = vec![
            Script::Chunks(vec!["手动整理完成".into()]),
            Script::Chunks(vec!["回复".into()]),
        ];
        let (svc, model, sink) = chat_service(&env, scripts);
        let sid = seed_plain_session(&svc);
        svc.set_main_model("http://127.0.0.1:9/v1", "test-model", "sk-test")
            .unwrap();
        configure_memory_model(&svc);
        svc.set_memory_schedule(3, 3).unwrap();
        svc.insert_message(sid, "user", "旧问题").unwrap();
        svc.insert_message(sid, "assistant", "旧回复").unwrap();

        let summary = svc.update_memory_now(sid, "manual-baseline").unwrap();
        assert_eq!(summary["summary"], "手动整理完成");
        let state = svc.memory_schedule_state(sid).unwrap();
        assert_eq!(state["state"], "idle");
        assert_eq!(state["total_layers"], 2);
        assert_eq!(state["processed_layers"], 2);
        assert_eq!(state["unprocessed_layers"], 0);

        svc.send_message(sid, "新问题", "r-new").unwrap();
        let state = svc.memory_schedule_state(sid).unwrap();
        assert_eq!(state["state"], "idle");
        assert_eq!(state["total_layers"], 4);
        assert_eq!(state["processed_layers"], 2);
        assert_eq!(state["unprocessed_layers"], 2);
        assert_eq!(model.requests().len(), 2, "手动整理推进基线后未重复自动整理");
        assert_eq!(
            sink.events().iter().filter(|e| is_memory_event(e)).count(),
            2
        );
    }

    #[test]
    fn auto_memory_failed_state_and_layers_persist_across_reopen_and_retry_then_send() {
        let env = TempEnv::new("auto-reopen-failed");
        let scripts = vec![
            Script::Chunks(vec!["回复一".into()]),
            Script::Fail {
                before: vec![],
                error: "persisted boom".into(),
            },
        ];
        let (svc, model, sink) = chat_service(&env, scripts);
        let sid = seed_plain_session(&svc);
        svc.set_main_model("http://127.0.0.1:9/v1", "test-model", "sk-test")
            .unwrap();
        configure_memory_model(&svc);
        svc.send_message(sid, "第一句", "r1").unwrap();
        let events = wait_for_memory_events(&sink, 2);
        assert!(matches!(
            &events[1],
            AiEvent::MemoryUpdateFailed { message, .. } if message.contains("persisted boom")
        ), "{events:?}");
        let state = svc.memory_schedule_state(sid).unwrap();
        assert_eq!(state["state"], "failed");
        assert_eq!(state["total_layers"], 2);
        assert_eq!(state["processed_layers"], 0);
        drop(model);
        drop(sink);
        drop(svc);

        let retry_row = set_field(
            valid_row_for("protagonist_info"),
            "近况",
            json!("REOPEN_RETRY_MARKER"),
        );
        let scripts2 = vec![
            Script::ToolCalls {
                content: vec![],
                calls: vec![tool_args_call(
                    "p1",
                    "table_upsert",
                    json!({"table": "protagonist_info", "rows": [retry_row]}),
                )],
            },
            Script::Chunks(vec!["重试完成".into()]),
            Script::Chunks(vec!["回复二".into()]),
            Script::Chunks(vec!["后续整理".into()]),
        ];
        let (reopened, model2, sink2) = chat_service(&env, scripts2);
        let state = reopened.memory_schedule_state(sid).unwrap();
        assert_eq!(state["state"], "failed");
        assert_eq!(state["total_layers"], 2);
        assert!(state["last_error"].as_str().unwrap().contains("persisted boom"));

        let err = reopened.send_message(sid, "第二句", "r2").unwrap_err();
        assert!(err.contains("记忆整理失败") && err.contains("persisted boom"), "{err}");
        assert!(model2.requests().is_empty());

        let summary = reopened.retry_memory_update(sid, "retry-persist").unwrap();
        assert_eq!(summary["inserted"], 1);
        let state = reopened.memory_schedule_state(sid).unwrap();
        assert_eq!(state["state"], "idle");
        assert_eq!(state["processed_layers"], 2);
        assert_eq!(state["retry_count"], 1);

        let snapshot = reopened.send_message(sid, "第二句", "r2").unwrap();
        assert_eq!(contents(&snapshot).len(), 4);
        let requests = model2.requests();
        assert_eq!(requests.len() >= 3, true);
        assert!(requests[2].messages[0].content.contains("REOPEN_RETRY_MARKER"));
        let _ = wait_for_memory_events(&sink2, 4);
        wait_until(
            || {
                let state = reopened.memory_schedule_state(sid).unwrap();
                state["state"] == "idle" && state["processed_layers"] == 4
            },
            "重开后新回合整理完成",
        );
    }

    #[test]
    fn auto_memory_running_state_recovers_as_pending_on_reopen_and_runs_before_send() {
        let env = TempEnv::new("auto-reopen-running");
        let svc = service(&env);
        let sid = seed_plain_session(&svc);
        svc.set_main_model("http://127.0.0.1:9/v1", "test-model", "sk-test")
            .unwrap();
        configure_memory_model(&svc);
        svc.insert_message(sid, "user", "旧问题").unwrap();
        svc.insert_message(sid, "assistant", "旧回复").unwrap();
        // 模拟上一次运行在整理进行中退出：持久化状态仍为 running。
        let conn = rusqlite::Connection::open(env.db()).unwrap();
        conn.execute(
            "UPDATE memory_schedule_state SET state = 'running', last_request_id = 'auto-old-1'
             WHERE session_id = ?1",
            [sid],
        )
        .unwrap();
        drop(conn);
        drop(svc);

        let scripts = vec![
            Script::Chunks(vec!["恢复整理完成".into()]),
            Script::Chunks(vec!["新回复".into()]),
            Script::Chunks(vec!["新整理完成".into()]),
        ];
        let (reopened, model, sink) = chat_service(&env, scripts);
        let state = reopened.memory_schedule_state(sid).unwrap();
        assert_eq!(state["state"], "pending");
        assert_eq!(state["total_layers"], 2);

        let snapshot = reopened.send_message(sid, "新问题", "r-new").unwrap();
        assert_eq!(contents(&snapshot).len(), 4);
        let requests = model.requests();
        assert_eq!(requests.len() >= 2, true);
        let mem_prompt = &requests[0].messages[1].content;
        assert!(mem_prompt.contains("用户：旧问题"), "{mem_prompt}");
        assert!(mem_prompt.contains("AI：旧回复"), "{mem_prompt}");
        assert!(requests[1].messages[0].content.contains("记忆表规则"));

        let events = wait_for_memory_events(&sink, 4);
        assert_eq!(events.len(), 4, "{events:?}");
        assert!(matches!(
            &events[0],
            AiEvent::MemoryUpdateStarted { request_id, .. } if request_id == "auto-old-1"
        ));
        assert!(matches!(&events[1], AiEvent::MemoryUpdateSucceeded { .. }));
        wait_until(
            || {
                let state = reopened.memory_schedule_state(sid).unwrap();
                state["state"] == "idle" && state["processed_layers"] == 4
            },
            "恢复会话新回合整理完成",
        );

        reopened.delete_session(sid).unwrap();
        let conn = rusqlite::Connection::open(env.db()).unwrap();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM memory_schedule_state WHERE session_id = ?1",
                [sid],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn auto_memory_reopen_marks_idle_session_pending_when_unprocessed_layers_reach_interval() {
        let env = TempEnv::new("auto-reopen-pending");
        let svc = service(&env);
        let sid = seed_plain_session(&svc);
        svc.set_main_model("http://127.0.0.1:9/v1", "test-model", "sk-test")
            .unwrap();
        configure_memory_model(&svc);
        svc.insert_message(sid, "user", "旧问题").unwrap();
        svc.insert_message(sid, "assistant", "旧回复").unwrap();
        drop(svc);

        let scripts = vec![
            Script::Chunks(vec!["恢复整理".into()]),
            Script::Chunks(vec!["新回复".into()]),
            Script::Chunks(vec!["新整理".into()]),
        ];
        let (reopened, model, sink) = chat_service(&env, scripts);
        let state = reopened.memory_schedule_state(sid).unwrap();
        assert_eq!(state["state"], "pending");
        let snapshot = reopened.send_message(sid, "新问题", "r-new").unwrap();
        assert_eq!(contents(&snapshot).len(), 4);
        assert_eq!(model.requests()[0].messages[1].content.contains("旧问题"), true);
        let _ = wait_for_memory_events(&sink, 4);
        wait_until(
            || {
                let state = reopened.memory_schedule_state(sid).unwrap();
                state["state"] == "idle" && state["processed_layers"] == 4
            },
            "补触发的新回合整理完成",
        );
    }

    #[test]
    fn auto_memory_wait_timeout_becomes_failed_state_and_skip_allows_send() {
        let env = TempEnv::new("auto-timeout");
        let gate = TestGate::new();
        let scripts = vec![
            Script::Chunks(vec!["回复一".into()]),
            Script::Gate {
                gate: gate.clone(),
                inner: Box::new(Script::Chunks(vec!["太晚了".into()])),
            },
            Script::Chunks(vec!["回复二".into()]),
            Script::Chunks(vec!["整理完成".into()]),
        ];
        let model = Arc::new(ScriptedModel::new(scripts));
        let sink = Arc::new(RecordingSink::default());
        let svc = AiService::with_deps_and_wait_timeout(
            env.db(),
            env.config(),
            model.clone(),
            sink.clone(),
            Arc::new(RecordingDevice::new()),
            Duration::from_millis(120),
        )
        .unwrap();
        let sid = seed_plain_session(&svc);
        svc.set_main_model("http://127.0.0.1:9/v1", "test-model", "sk-test")
            .unwrap();
        configure_memory_model(&svc);

        svc.send_message(sid, "第一句", "r1").unwrap();
        let events = wait_for_memory_events(&sink, 1);
        assert!(matches!(&events[0], AiEvent::MemoryUpdateStarted { .. }));
        let err = svc.send_message(sid, "第二句", "r2").unwrap_err();
        assert!(err.contains("超时"), "{err}");
        let state = svc.memory_schedule_state(sid).unwrap();
        assert_eq!(state["state"], "failed");
        assert_eq!(state["pending"], true);
        assert!(state["last_error"].as_str().unwrap().contains("超时"));
        assert_eq!(state["total_layers"], 2);
        assert_eq!(
            svc.messages(sid).unwrap()["messages"].as_array().unwrap().len(),
            2
        );

        let state = svc.skip_pending_memory_update(sid).unwrap();
        assert_eq!(state["state"], "idle");
        assert_eq!(state["processed_layers"], 2);
        let snapshot = svc.send_message(sid, "第二句", "r2").unwrap();
        assert_eq!(contents(&snapshot).len(), 4);
        let _ = wait_for_memory_events(&sink, 4);
        wait_until(
            || {
                let state = svc.memory_schedule_state(sid).unwrap();
                state["state"] == "idle" && state["processed_layers"] == 4
            },
            "超时跳过后新回合整理完成",
        );
        gate.release();
    }
}
