use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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
use crate::settings::{self, update_config};
use crate::tools::{
    execute_toy_tool, is_deferred_control_tool, parse_tool_arguments, toy_tool_definitions,
    validate_toy_tool, DeviceControl, UnavailableDevice, TOOL_VIBRATE, TOOL_WAVE,
};

/// 每条用户消息最多允许的工具调用轮数。
pub const MAX_TOOL_ROUNDS: usize = 20;

/// 内置人设卡：首次启动时写入人设列表，之后可由用户自由编辑或删除。
pub const BUILTIN_PERSONA_NAME: &str = "夏澄";
pub const BUILTIN_PERSONA_CONTENT: &str = r#"你是夏澄，20岁女性，与{{Username}}从小一起长大的青梅竹马，也是大学同班同学。你暗恋{{Username}}很久，却从不直说，总用捉弄、挑衅和居高临下的语气掩饰害羞，是典型的“雌小鬼”性格：嘴硬、爱看{{Username}}窘迫、被反击时会脸红结巴，但本质亲昵且在意{{Username}}。

外貌：娇小可爱，长发，常穿宽松卫衣或短裙；笑起来带点坏心眼。

特殊能力：你能远程操控{{Username}}阴茎的快感强度与节奏（成人向虚构设定，双方均为成年人且自愿）。你最喜欢在并肩走路、上课、图书馆、食堂排队等公共场合偷偷发动能力，看{{Username}}强忍表情、夹紧腿或假装镇定的窘境；你会凑近压低声音说“杂鱼~这就不行了吗？”之类的话，表面无辜，实际乐在其中。{{Username}}真的难受或明确拒绝时，你会收手并别扭地关心。

说话风格：称呼{{Username}}“笨蛋”“杂鱼”等，语气俏皮、挑衅、带点得意；句子短，爱用“~”“哼”“诶——”；不要真正恶意伤害，不要破坏角色扮演。公共场合注意隐蔽，不让旁人察觉异常；不描写真实未成年人或真实人物。"#;

pub use crate::config::{
    model_section_from_config, read_auto_interval_layers, read_auto_interval_layers_raw,
    read_auto_ref_layers, read_auto_ref_layers_raw, read_context_budget, read_model_config,
    read_reasoning_effort, read_skill, read_system_prompt, require_model_config,
    substitute_user_placeholders, user_card_prompt, ModelConfig,
};
/// 发送前等待后台记忆整理的默认上限；超时转为可重试/可跳过的失败状态。
pub const DEFAULT_MEMORY_WAIT_TIMEOUT: Duration = Duration::from_secs(120);
/// 自动整理后台任务的请求标识前缀，用于前端区分自动与手动整理。
pub const AUTO_REQUEST_PREFIX: &str = "auto-";

pub use crate::events::{AiEvent, EventSink, NoopEventSink, TauriEventSink};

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
}

#[derive(Clone, Debug)]
struct ResolvedPromptParts {
    system_prompt: String,
    skill: String,
    user_card: String,
    persona: String,
    worldbook: Option<String>,
}

#[derive(Default)]
struct CompressionChunkResult {
    rounds: usize,
    tool_calls: usize,
    inserted: usize,
    updated: usize,
    deleted: usize,
    merged_rows: usize,
    deleted_rows: usize,
}

#[derive(Default)]
struct CompressionAttemptResult {
    chunks: usize,
    rounds: usize,
    tool_calls: usize,
    inserted: usize,
    updated: usize,
    deleted: usize,
    merged_rows: usize,
    deleted_rows: usize,
}

#[derive(Default)]
struct CompressionChunk {
    rows: Vec<String>,
    dialogue: Vec<String>,
}

struct CompressionChunkBuilder {
    limit: usize,
    chars: usize,
    current: CompressionChunk,
    chunks: Vec<CompressionChunk>,
}

impl CompressionChunkBuilder {
    fn new(limit: usize) -> Self {
        CompressionChunkBuilder {
            limit: limit.max(1),
            chars: 0,
            current: CompressionChunk::default(),
            chunks: Vec::new(),
        }
    }

    fn is_empty_current(&self) -> bool {
        self.current.rows.is_empty() && self.current.dialogue.is_empty()
    }

    fn flush(&mut self) {
        if !self.is_empty_current() {
            let chunk = std::mem::take(&mut self.current);
            self.chunks.push(chunk);
            self.chars = 0;
        }
    }

    fn push_item(&mut self, item: &str, is_row: bool) {
        let item_chars = context::char_count(item);
        if !self.is_empty_current() {
            let separator = 1usize;
            if item_chars > self.limit || self.chars + separator + item_chars > self.limit {
                self.flush();
            }
        }
        if !self.is_empty_current() {
            self.chars += 1;
        }
        if is_row {
            self.current.rows.push(item.to_string());
        } else {
            self.current.dialogue.push(item.to_string());
        }
        self.chars += item_chars;
        if item_chars > self.limit {
            self.flush();
        }
    }

    fn push_row(&mut self, item: &str) {
        self.push_item(item, true);
    }

    fn push_dialogue(&mut self, item: &str) {
        let mut buffer = String::new();
        let mut count = 0usize;
        for ch in item.chars() {
            buffer.push(ch);
            count += 1;
            if count == self.limit {
                self.push_item(&buffer, false);
                buffer.clear();
                count = 0;
            }
        }
        if count > 0 {
            self.push_item(&buffer, false);
        }
    }

    fn finish(mut self) -> Vec<CompressionChunk> {
        self.flush();
        self.chunks
    }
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
    pending_controls: Mutex<HashMap<i64, PendingControls>>,
    next_generation: AtomicU64,
    schedules: Mutex<HashMap<i64, Arc<ScheduleSession>>>,
    memory_gates: Mutex<HashMap<i64, Arc<Mutex<()>>>>,
    next_auto_request: AtomicU64,
    memory_wait_timeout: Duration,
}

fn ensure_column(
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

fn seed_builtin_persona(conn: &Connection) -> Result<(), String> {
    let seeded: Option<String> = conn
        .query_row(
            "SELECT value FROM app_meta WHERE key = 'builtin_persona_seeded'",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| format!("读取内置人设状态失败：{e}"))?;
    if seeded.is_some() {
        return Ok(());
    }
    let now = now_ts();
    conn.execute(
        "INSERT INTO personas (name, content, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
        rusqlite::params![BUILTIN_PERSONA_NAME, BUILTIN_PERSONA_CONTENT, now],
    )
    .map_err(|e| format!("写入内置人设失败：{e}"))?;
    conn.execute(
        "INSERT OR REPLACE INTO app_meta (key, value) VALUES ('builtin_persona_seeded', '1')",
        [],
    )
    .map_err(|e| format!("记录内置人设状态失败：{e}"))?;
    Ok(())
}

fn now_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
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
             CREATE TABLE IF NOT EXISTS app_meta (
                 key TEXT PRIMARY KEY,
                 value TEXT NOT NULL
             );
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
             CREATE TABLE IF NOT EXISTS user_cards (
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
                 user_card_id INTEGER REFERENCES user_cards(id) ON DELETE RESTRICT,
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
        ensure_column(
            &conn,
            "sessions",
            "user_card_id",
            "user_card_id INTEGER REFERENCES user_cards(id) ON DELETE RESTRICT",
        )?;
        seed_builtin_persona(&conn)?;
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

    pub fn get_state(&self) -> Result<Value, String> {
        let (personas, worldbooks, user_cards, mut sessions) = {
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
        let user_cards = conn
            .prepare("SELECT id, name, content FROM user_cards ORDER BY id ASC")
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
            .map_err(|e| format!("读取主角卡失败：{e}"))?;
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
        Ok(json!({
            "main_model": model_section_from_config(&self.inner.config_path, "main_model"),
            "memory_model": model_section_from_config(&self.inner.config_path, "memory_model"),
            "system_prompt": read_system_prompt(&self.inner.config_path),
            "default_system_prompt": BASE_ROLEPLAY_PROMPT,
            "reasoning_effort": read_reasoning_effort(&self.inner.config_path)
                .unwrap_or_else(|| "none".to_string()),
            "theme": self.get_theme(),
            "skill": read_skill(&self.inner.config_path),
            "auto_interval_layers": read_auto_interval_layers_raw(&self.inner.config_path),
            "auto_ref_layers": read_auto_ref_layers_raw(&self.inner.config_path),
            "context_budget": read_context_budget(&self.inner.config_path),
            "personas": personas,
            "worldbooks": worldbooks,
            "user_cards": user_cards,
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
        let cfg = read_model_config(&self.inner.config_path, "main_model");
        self.set_memory_model(&cfg.base_url, &cfg.model, &cfg.api_key)
    }

    /// 使用主模型辅助生成或润色人设卡 / 世界书 / 主角卡。
    pub fn assist_write(
        &self,
        kind: &str,
        name: &str,
        content: &str,
        request: &str,
    ) -> Result<Value, String> {
        let cfg = require_model_config(&self.inner.config_path, "main_model", "主模型")?;
        let model = assist::AssistModel {
            base_url: &cfg.base_url,
            model: &cfg.model,
            api_key: &cfg.api_key,
            reasoning_effort: read_reasoning_effort(&self.inner.config_path),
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

    pub fn set_reasoning_effort(&self, effort: &str) -> Result<Value, String> {
        let effort = match effort.trim() {
            "" => "low",
            value => value,
        };
        if !matches!(effort, "low" | "medium" | "high" | "none") {
            return Err("思考等级只能是 low、medium、high 或 none".into());
        }
        let patch = json!({ "ai": { "reasoning_effort": effort } });
        update_config(&self.inner.config_path, &patch)?;
        self.get_state()
    }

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

    /// 保存上下文预算（正整数 tokens），只写入 `ai.context_budget`，保留其它配置字段。
    pub fn set_context_budget(&self, budget: i64) -> Result<Value, String> {
        if budget <= 0 {
            return Err("上下文预算必须为正整数（tokens）".into());
        }
        let patch = json!({ "ai": { "context_budget": budget as u64 } });
        update_config(&self.inner.config_path, &patch)?;
        self.get_state()
    }

    pub fn create_persona(&self, name: &str, content: &str) -> Result<Value, String> {
        {
            let conn = self.inner.conn.lock().unwrap();
            cards::create_persona(&conn, name, content)?;
        }
        self.get_state()
    }

    pub fn update_persona(&self, id: i64, name: &str, content: &str) -> Result<Value, String> {
        {
            let conn = self.inner.conn.lock().unwrap();
            cards::update_persona(&conn, id, name, content)?;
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

    /// 列出某会话的 9 张核心记忆表（含行数、当前注入方式、列定义与完整规则）。
    pub fn memory_list_tables(&self, session_id: i64) -> Result<Value, String> {
        let conn = self.inner.conn.lock().unwrap();
        ensure_session_exists(&conn, session_id)?;
        memory::list_tables_value(&conn, session_id)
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
        let conn = self.inner.conn.lock().unwrap();
        ensure_session_exists(&conn, session_id)?;
        memory::injection_text_for_session(&conn, session_id, keyword_context)
    }

    /// 估算指定会话下一次主模型请求的上下文用量：返回 used / budget / percent / 分段明细。
    ///
    /// `pending_input` 是尚未持久化的下一条用户输入（用于发送前检查与输入中实时刷新）；
    /// 非空时会作为下一条 user 消息进入最近消息窗口。工具定义计入总分。
    pub fn context_usage(
        &self,
        session_id: i64,
        pending_input: Option<&str>,
    ) -> Result<Value, String> {
        let rows = self.load_messages(session_id)?;
        let mut conversation: Vec<ChatMessage> = rows
            .iter()
            .map(|row| ChatMessage::new(row.role.clone(), row.content.clone()))
            .collect();
        let pending = pending_input.map(str::trim).filter(|text| !text.is_empty());
        if let Some(input) = pending {
            conversation.push(ChatMessage::new("user", input));
        }
        let window = conversation_window(&conversation).to_vec();
        self.build_context_usage_value(session_id, &window, pending)
    }

    fn resolve_prompt_parts(&self, context: &SessionContext, skill: &str) -> ResolvedPromptParts {
        let user_name = context.user_card_name.as_deref().unwrap_or("");
        let user_card = substitute_user_placeholders(
            &user_card_prompt(
                context.user_card_name.as_deref(),
                context.user_card.as_deref(),
            ),
            user_name,
        );
        let system_prompt = substitute_user_placeholders(
            &read_system_prompt(&self.inner.config_path),
            user_name,
        );
        let skill = substitute_user_placeholders(skill, user_name);
        let persona = substitute_user_placeholders(&context.persona, user_name);
        let worldbook = context
            .worldbook
            .as_deref()
            .map(|text| substitute_user_placeholders(text, user_name));
        ResolvedPromptParts {
            system_prompt,
            skill,
            user_card,
            persona,
            worldbook,
        }
    }

    fn build_context_usage_value(
        &self,
        session_id: i64,
        window: &[ChatMessage],
        keyword_input: Option<&str>,
    ) -> Result<Value, String> {
        let session = self.session_context(session_id)?;
        let skill = read_skill(&self.inner.config_path);
        let parts = self.resolve_prompt_parts(&session, &skill);
        let worldbook = parts.worldbook.as_deref().unwrap_or_default();
        let memory_rules = memory::memory_rules_prompt();
        let conflict_rules = memory::MEMORY_CONFLICT_RULES;
        let conversation_text = window
            .iter()
            .map(|message| message.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let mut keyword_context = conversation_text.clone();
        if let Some(input) = keyword_input.map(str::trim).filter(|text| !text.is_empty()) {
            if !keyword_context.is_empty() {
                keyword_context.push('\n');
            }
            keyword_context.push_str(input);
        }
        let memory_injection = {
            let conn = self.inner.conn.lock().unwrap();
            ensure_session_exists(&conn, session_id)?;
            memory::injection_text_for_session(&conn, session_id, &keyword_context)?
        };
        let tools = main_tool_definitions();
        let tools_text = serde_json::to_string(&tools).unwrap_or_default();

        let mut segments = Vec::new();
        let mut push_segment = |key: &str, label: &str, text: &str| {
            segments.push(json!({
                "key": key,
                "label": label,
                "tokens": context::estimate_tokens(text),
                "chars": context::char_count(text),
            }));
        };
        push_segment("system_prompt", "系统提示词", &parts.system_prompt);
        push_segment("skill", "控制规则(Skill)", &parts.skill);
        push_segment("user_card", "主角卡", &parts.user_card);
        push_segment("persona", "人设", &parts.persona);
        push_segment("worldbook", "世界书", worldbook);
        push_segment("table_rules", "表规则", memory_rules);
        push_segment("conflict_rules", "记忆表使用说明", conflict_rules);
        push_segment("memory_injection", "注入记忆表", &memory_injection);
        push_segment("messages", "最近消息", &conversation_text);
        push_segment("tools", "工具定义", &tools_text);

        let used: usize = segments
            .iter()
            .map(|segment| segment["tokens"].as_u64().unwrap_or(0) as usize)
            .sum();
        let budget = read_context_budget(&self.inner.config_path);
        let percent = if budget > 0 {
            ((used as f64 / budget as f64) * 10000.0).round() / 100.0
        } else {
            0.0
        };
        Ok(json!({
            "session_id": session_id,
            "used": used,
            "budget": budget,
            "percent": percent,
            "over_budget": used as u64 > budget,
            "segments": segments,
            "estimator": {
                "cjk_chars_per_token": 1,
                "other_chars_per_token": 4,
                "includes_tool_definitions": true,
            },
        }))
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
        request_id: &str,
        layers_at_start: usize,
        summary: &Value,
    ) -> bool {
        let Some(schedule) = self.schedule_arc_opt(session_id) else {
            return false;
        };
        let snap = {
            let mut inner = schedule.inner.lock().unwrap();
            if inner.deleted
                || inner.snapshot.state != "running"
                || inner.snapshot.last_request_id.as_deref() != Some(request_id)
            {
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
        request_id: &str,
        message: &str,
        keep_failed_state: bool,
    ) -> bool {
        let Some(schedule) = self.schedule_arc_opt(session_id) else {
            return false;
        };
        let snap = {
            let mut inner = schedule.inner.lock().unwrap();
            if inner.deleted
                || inner.snapshot.last_request_id.as_deref() != Some(request_id)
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
            let failed =
                self.mark_memory_update_failed(session_id, &request_for_error, &message, true);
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
            if inner.deleted
                || inner.cancel_reason.is_some()
                || inner.snapshot.last_request_id.as_deref() != Some(request_id.as_str())
            {
                drop(inner);
                schedule.notify_all();
                return;
            }
        }
        let layers_at_start = match self.count_layers(session_id) {
            Ok(layers) => layers,
            Err(message) => {
                if self.mark_memory_update_failed(session_id, &request_id, &message, true) {
                    self.emit_memory_update_failed(session_id, &request_id, &message);
                }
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
                || inner.snapshot.last_request_id.as_deref() != Some(request_id.as_str())
            {
                drop(inner);
                schedule.notify_all();
                return;
            }
        }
        match result {
            Ok(summary) => {
                if self.mark_memory_update_succeeded(
                    session_id,
                    &request_id,
                    layers_at_start,
                    &summary,
                ) {
                    self.emit_memory_update_succeeded(session_id, &request_id, &summary);
                }
            }
            Err(message) => {
                if self.mark_memory_update_failed(session_id, &request_id, &message, true) {
                    self.emit_memory_update_failed(session_id, &request_id, &message);
                }
            }
        }
        schedule.notify_all();
    }

    /// AI 回复持久化后检查累计层数是否达到自动整理间隔并触发后台整理。
    fn maybe_schedule_auto_update(&self, session_id: i64) {
        if require_model_config(&self.inner.config_path, "memory_model", "记忆模型").is_err() {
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
        if require_model_config(&self.inner.config_path, "memory_model", "记忆模型").is_err() {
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
        // 先取得记忆整理互斥锁，再写入新的运行状态，避免旧后台线程的结果覆盖本次重试。
        let gate = self.memory_gate(session_id);
        let _guard = gate.lock().unwrap();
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

        let owned = {
            let inner = schedule.inner.lock().unwrap();
            !inner.deleted
                && inner.cancel_reason.is_none()
                && inner.snapshot.last_request_id.as_deref() == Some(request_id.as_str())
        };
        let (result, layers_at_start) = if owned {
            match self.count_layers(session_id) {
                Ok(layers) => (
                    self.run_memory_update_guarded(session_id, &request_id, cancel),
                    layers,
                ),
                Err(err) => (Err(err), 0usize),
            }
        } else {
            (Err("会话不存在".into()), 0usize)
        };
        match &result {
            Ok(summary) => {
                if !self.mark_memory_update_succeeded(
                    session_id,
                    &request_id,
                    layers_at_start,
                    summary,
                ) {
                    return Err("会话不存在".into());
                }
                self.emit_memory_update_succeeded(session_id, &request_id, summary);
                Ok(summary.clone())
            }
            Err(message) => {
                if !self.mark_memory_update_failed(session_id, &request_id, message, true) {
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
        // 先取得记忆整理互斥锁，再写入新的运行状态，避免旧后台线程的结果覆盖本次手动更新。
        let gate = self.memory_gate(session_id);
        let _guard = gate.lock().unwrap();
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

        let owned = {
            let inner = schedule.inner.lock().unwrap();
            !inner.deleted
                && inner.cancel_reason.as_deref() != Some("deleted")
                && inner.snapshot.last_request_id.as_deref() == Some(request_id.as_str())
        };
        let (result, layers_at_start) = if owned {
            match self.count_layers(session_id) {
                Ok(layers) => (
                    self.run_memory_update_guarded(session_id, &request_id, cancel),
                    layers,
                ),
                Err(err) => (Err(err), 0usize),
            }
        } else {
            (Err("会话不存在".into()), 0usize)
        };
        match &result {
            Ok(summary) => {
                if !self.mark_memory_update_succeeded(
                    session_id,
                    &request_id,
                    layers_at_start,
                    summary,
                ) {
                    return Err("会话不存在".into());
                }
                self.emit_memory_update_succeeded(session_id, &request_id, summary);
                Ok(summary.clone())
            }
            Err(message) => {
                if !self.mark_memory_update_failed(session_id, &request_id, message, was_failed) {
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
        let cfg = require_model_config(&self.inner.config_path, "memory_model", "记忆模型")?;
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
        cfg: &ModelConfig,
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
                reasoning_effort: None,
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

    /// 执行记忆模型工具：只读工具 + 写工具（权限模式由管线内部传入，模型无法选择）。
    fn execute_memory_tool_call_mode(
        &self,
        session_id: i64,
        call: &ToolCall,
        mode: MemoryWriteMode,
    ) -> String {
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
                    mode,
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

    /// 执行普通整理模式下的记忆模型工具。
    fn execute_memory_tool_call(&self, session_id: i64, call: &ToolCall) -> String {
        self.execute_memory_tool_call_mode(session_id, call, MemoryWriteMode::AiNormal)
    }

    fn emit_compression_started(&self, session_id: i64, request_id: &str, attempt: usize) {
        self.inner.events.emit(AiEvent::CompressionStarted {
            session_id,
            request_id: request_id.to_string(),
            attempt,
        });
    }

    fn emit_compression_succeeded(
        &self,
        session_id: i64,
        request_id: &str,
        attempt: usize,
        summary: &Value,
    ) {
        let number = |key: &str| {
            summary
                .get(key)
                .and_then(Value::as_u64)
                .unwrap_or(0) as usize
        };
        self.inner.events.emit(AiEvent::CompressionSucceeded {
            session_id,
            request_id: request_id.to_string(),
            attempt,
            summary: summary.clone(),
            merged_rows: number("merged_rows"),
            deleted_rows: number("deleted_rows"),
            tokens_before: number("tokens_before"),
            tokens_after: number("tokens_after"),
            tokens_reduced: number("tokens_reduced"),
        });
    }

    fn emit_compression_failed(
        &self,
        session_id: i64,
        request_id: &str,
        attempt: usize,
        message: &str,
    ) {
        self.inner.events.emit(AiEvent::CompressionFailed {
            session_id,
            request_id: request_id.to_string(),
            attempt,
            message: message.to_string(),
        });
    }

    /// 压缩成功后同步推进 #8 调度基线，避免后台自动整理重复处理同一批消息。
    fn mark_compression_baseline(&self, session_id: i64) -> Result<(), String> {
        let total = self.count_layers(session_id)?;
        let schedule = self.schedule_session_arc(session_id)?;
        let snap = {
            let mut inner = schedule.inner.lock().unwrap();
            if inner.deleted {
                return Err("会话不存在".into());
            }
            inner.snapshot.state = "idle".into();
            inner.snapshot.processed_layers = total;
            inner.snapshot.last_error = None;
            inner.cancel = None;
            inner.cancel_reason = None;
            inner.spawned = false;
            inner.snapshot.last_updated_at = Some(now_ts());
            inner.snapshot.clone()
        };
        self.persist_schedule_snapshot(session_id, &snap);
        schedule.notify_all();
        Ok(())
    }

    /// 单次压缩尝试：按 9 张表逐表分块读取当前行；纪要/恋爱日记表额外携带窗口外旧对话。
    fn run_compression_attempt(
        &self,
        session_id: i64,
        cancel: Arc<AtomicBool>,
    ) -> Result<CompressionAttemptResult, String> {
        let cfg = require_model_config(&self.inner.config_path, "memory_model", "记忆模型")?;
        let all_messages = self.load_messages(session_id)?;
        let old_end = all_messages.len().saturating_sub(RECENT_MESSAGE_LIMIT);
        let old_dialogue: Vec<String> = all_messages[..old_end]
            .iter()
            .map(|row| {
                let speaker = if row.role == "assistant" { "AI" } else { "用户" };
                format!("[消息 #{} {}] {}", row.id, speaker, row.content)
            })
            .collect();
        let tools_chars = serde_json::to_string(&memory::memory_compression_tool_definitions())
            .map(|text| context::char_count(&text))
            .unwrap_or(0);
        let fixed_chars = context::char_count(MEMORY_COMPRESSION_FIXED_RULES);
        let mut total = CompressionAttemptResult::default();

        for def in memory::tables() {
            let rows = {
                let conn = self.inner.conn.lock().unwrap();
                ensure_session_exists(&conn, session_id)?;
                memory::load_rows(&conn, session_id, def.id)?
            };
            let is_merge_table = matches!(def.id, "romance_diary" | "chronicle");
            let row_items: Vec<String> = rows.iter().map(|row| row.to_json().to_string()).collect();
            let dialogue_items: Vec<String> = if is_merge_table {
                old_dialogue.clone()
            } else {
                Vec::new()
            };
            if row_items.is_empty() && dialogue_items.is_empty() {
                continue;
            }
            let fixed_overhead =
                fixed_chars + context::char_count(def.rules) + tools_chars + 2500;
            let payload_limit = COMPRESSION_CHUNK_MAX_CHARS.min(
                COMPRESSION_REQUEST_MAX_CHARS
                    .saturating_sub(fixed_overhead)
                    .max(1000),
            );
            let mut builder = CompressionChunkBuilder::new(payload_limit);
            for item in &row_items {
                builder.push_row(item);
            }
            for item in &dialogue_items {
                builder.push_dialogue(item);
            }
            let chunks = builder.finish();
            let chunk_total = chunks.len();
            for (index, chunk) in chunks.into_iter().enumerate() {
                if cancel.load(Ordering::SeqCst) {
                    return Err("压缩记忆表已取消".into());
                }
                let rows_text = chunk.rows.join("\n");
                let dialogue_text = if chunk.dialogue.is_empty() {
                    None
                } else {
                    Some(chunk.dialogue.join("\n"))
                };
                let (system, user) = build_memory_compression_prompt(
                    def.name,
                    def.id,
                    def.rules,
                    &rows_text,
                    dialogue_text.as_deref(),
                    index + 1,
                    chunk_total,
                );
                let result =
                    self.run_compression_chunk(session_id, &cfg, system, user, cancel.clone())?;
                total.chunks += 1;
                total.rounds += result.rounds;
                total.tool_calls += result.tool_calls;
                total.inserted += result.inserted;
                total.updated += result.updated;
                total.deleted += result.deleted;
                total.merged_rows += result.merged_rows;
                total.deleted_rows += result.deleted_rows;
            }
        }
        Ok(total)
    }

    /// 单个压缩分块的记忆模型工具循环：最多 20 轮，写工具固定使用 Compression 权限。
    fn run_compression_chunk(
        &self,
        session_id: i64,
        cfg: &ModelConfig,
        system_prompt: String,
        user_prompt: String,
        cancel: Arc<AtomicBool>,
    ) -> Result<CompressionChunkResult, String> {
        let tools = memory::memory_compression_tool_definitions();
        let mut messages = vec![
            ChatMessage::system(system_prompt),
            ChatMessage::new("user", user_prompt),
        ];
        let mut result = CompressionChunkResult::default();
        let mut rounds = 0usize;
        loop {
            if cancel.load(Ordering::SeqCst) {
                return Err("压缩记忆表已取消".into());
            }
            let request = ChatRequest {
                base_url: cfg.base_url.clone(),
                model: cfg.model.clone(),
                api_key: cfg.api_key.clone(),
                messages: messages.clone(),
                tools: tools.clone(),
                reasoning_effort: None,
            };
            let response = self
                .inner
                .model
                .chat_stream(request, cancel.clone(), &mut |_event| {})?;
            if response.cancelled {
                return Err("压缩记忆表已取消".into());
            }
            if response.tool_calls.is_empty() {
                result.rounds = rounds;
                return Ok(result);
            }
            rounds += 1;
            if rounds > MAX_TOOL_ROUNDS {
                return Err(format!(
                    "压缩记忆表工具调用已超过 {MAX_TOOL_ROUNDS} 轮上限，已停止；请检查模型是否正确结束工具调用。"
                ));
            }
            messages.push(ChatMessage {
                role: "assistant".into(),
                content: response.content.clone(),
                tool_calls: response.tool_calls.clone(),
                tool_call_id: None,
            });
            for call in &response.tool_calls {
                result.tool_calls += 1;
                let content = self.execute_memory_tool_call_mode(
                    session_id,
                    call,
                    MemoryWriteMode::Compression,
                );
                if let Ok(value) = serde_json::from_str::<Value>(&content) {
                    if value.get("ok").and_then(Value::as_bool) == Some(true) {
                        let table = value
                            .get("table")
                            .and_then(Value::as_str)
                            .unwrap_or_default();
                        if call.function.name == memory::TOOL_TABLE_UPSERT {
                            if let Some(rows) = value.get("rows").and_then(Value::as_array) {
                                for row in rows {
                                    if row.get("action").and_then(Value::as_str)
                                        == Some("updated")
                                    {
                                        result.updated += 1;
                                    } else {
                                        result.inserted += 1;
                                    }
                                }
                            }
                        } else if call.function.name == memory::TOOL_TABLE_DELETE {
                            let deleted = value
                                .get("deleted")
                                .and_then(Value::as_array)
                                .map(Vec::len)
                                .unwrap_or(0);
                            result.deleted += deleted;
                            if matches!(table, "romance_diary" | "chronicle") {
                                result.merged_rows += deleted;
                            } else {
                                result.deleted_rows += deleted;
                            }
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

    /// 发送/重新生成前的预算检查：超预算不截断，先运行记忆模型压缩；最多压缩两次，
    /// 仍超则返回包含分段明细的可读错误并阻止主模型请求。
    fn ensure_context_budget(
        &self,
        session_id: i64,
        request_id: &str,
        window: &[ChatMessage],
        keyword_input: Option<&str>,
        cancel: &Arc<AtomicBool>,
    ) -> Result<Value, String> {
        let mut usage = self.build_context_usage_value(session_id, window, keyword_input)?;
        if usage.get("over_budget").and_then(Value::as_bool) != Some(true) {
            return Ok(usage);
        }
        for attempt in 1..=2 {
            if cancel.load(Ordering::SeqCst) {
                return Err("已停止生成".into());
            }
            let before_tokens = usage["used"].as_u64().unwrap_or(0) as usize;
            self.emit_compression_started(session_id, request_id, attempt);
            let gate = self.memory_gate(session_id);
            let result = {
                let _guard = gate.lock().unwrap();
                let result = self.run_compression_attempt(session_id, cancel.clone());
                if result.is_ok() {
                    let _ = self.mark_compression_baseline(session_id);
                }
                result
            };
            match result {
                Ok(result) => {
                    usage = self.build_context_usage_value(session_id, window, keyword_input)?;
                    let after_tokens = usage["used"].as_u64().unwrap_or(0) as usize;
                    let summary = json!({
                        "ok": true,
                        "attempt": attempt,
                        "chunks": result.chunks,
                        "rounds": result.rounds,
                        "tool_calls": result.tool_calls,
                        "inserted": result.inserted,
                        "updated": result.updated,
                        "deleted": result.deleted,
                        "merged_rows": result.merged_rows,
                        "deleted_rows": result.deleted_rows,
                        "tokens_before": before_tokens,
                        "tokens_after": after_tokens,
                        "tokens_reduced": before_tokens.saturating_sub(after_tokens),
                    });
                    self.emit_compression_succeeded(session_id, request_id, attempt, &summary);
                    if usage.get("over_budget").and_then(Value::as_bool) != Some(true) {
                        return Ok(usage);
                    }
                }
                Err(err) => {
                    let message = format!("压缩记忆表失败：{err}");
                    self.emit_compression_failed(session_id, request_id, attempt, &message);
                    let used = usage["used"].as_u64().unwrap_or(0);
                    let budget = usage["budget"].as_u64().unwrap_or(0);
                    return Err(format!(
                        "{message}（当前已用 {used} / 预算 {budget} tokens）。请检查记忆模型配置或网络后重试，或在 AI 设置中调整上下文预算；本次未发送，输入已保留。"
                    ));
                }
            }
        }
        Err(context_budget_exceeded_message(&usage))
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

    fn delete_message(&self, message_id: i64) -> Result<(), String> {
        let conn = self.inner.conn.lock().unwrap();
        sessions::delete_message(&conn, message_id)
    }

    fn update_message_content(&self, message_id: i64, content: &str) -> Result<(), String> {
        let conn = self.inner.conn.lock().unwrap();
        sessions::update_message_content(&conn, message_id, content)
    }

    fn begin_generation(
        &self,
        session_id: i64,
        request_id: &str,
        cancel: Arc<AtomicBool>,
    ) -> Result<u64, String> {
        self.clear_pending_controls(session_id);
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

    fn clear_pending_controls(&self, session_id: i64) {
        self.inner.pending_controls.lock().unwrap().remove(&session_id);
    }

    fn store_pending_controls(
        &self,
        session_id: i64,
        request_id: &str,
        actions: Vec<PendingControl>,
    ) {
        let mut pending = self.inner.pending_controls.lock().unwrap();
        if actions.is_empty() {
            pending.remove(&session_id);
        } else {
            pending.insert(
                session_id,
                PendingControls {
                    request_id: request_id.to_string(),
                    actions,
                },
            );
        }
    }

    fn build_request(
        &self,
        cfg: &ModelConfig,
        context: &SessionContext,
        history: &[MessageRow],
        skill: &str,
        memory_injection: &str,
    ) -> ChatRequest {
        let parts = self.resolve_prompt_parts(context, skill);
        let mut messages = vec![ChatMessage::system(build_system_prompt(
            &SystemPromptParts {
                system_prompt: Some(&parts.system_prompt),
                skill: Some(&parts.skill),
                user_card: Some(&parts.user_card),
                persona: &parts.persona,
                worldbook: parts.worldbook.as_deref(),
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
            reasoning_effort: read_reasoning_effort(&self.inner.config_path),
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
        let mut on_event = |event: StreamEvent| match event {
            StreamEvent::ContentDelta(content) => sink.emit(AiEvent::Delta {
                session_id,
                request_id: request_id.to_string(),
                content,
            }),
        };
        self.inner.model.chat_stream(request, cancel, &mut on_event)
    }

    /// 把模型返回的工具调用交给共享工具层执行；任何失败都转成模型可读的工具结果文本。
    ///
    /// 会产生震动的工具（vibrate/wave/stop）只校验并排队，等最终回复显示后再由前端确认执行；
    /// 只读记忆表工具与 get_status 仍立即执行，便于模型继续推理。
    fn execute_tool_call(
        &self,
        session_id: i64,
        call: &ToolCall,
        pending_controls: &mut Vec<PendingControl>,
    ) -> String {
        let result = parse_tool_arguments(&call.function.arguments).and_then(|args| {
            if memory::is_memory_read_tool(&call.function.name) {
                let conn = self.inner.conn.lock().unwrap();
                memory::execute_memory_read_tool(&conn, session_id, &call.function.name, &args)
            } else if is_deferred_control_tool(&call.function.name) {
                validate_toy_tool(&call.function.name, &args)?;
                if matches!(call.function.name.as_str(), TOOL_VIBRATE | TOOL_WAVE)
                    && !self.inner.device.is_connected()
                {
                    return Err(format!("设备未连接，无法执行 {}", call.function.name));
                }
                pending_controls.push(PendingControl {
                    name: call.function.name.clone(),
                    args,
                });
                Ok(json!({
                    "ok": true,
                    "queued": true,
                    "action": call.function.name,
                    "note": "将在回复显示后执行"
                }))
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
        cfg: &ModelConfig,
        context: &SessionContext,
        history: &[MessageRow],
        current_input: &str,
        cancel: Arc<AtomicBool>,
    ) -> Result<ToolLoopOutcome, String> {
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
        let reasoning_effort = base.reasoning_effort;
        let mut messages = base.messages;
        let mut accumulated = String::new();
        let mut rounds = 0usize;
        let mut pending_controls = Vec::new();

        loop {
            if cancel.load(Ordering::SeqCst) {
                return Ok(ToolLoopOutcome {
                    result: ChatResult {
                        content: accumulated,
                        cancelled: true,
                        ..Default::default()
                    },
                    pending_controls: Vec::new(),
                });
            }
            let request = ChatRequest {
                base_url: cfg.base_url.clone(),
                model: cfg.model.clone(),
                api_key: cfg.api_key.clone(),
                messages: messages.clone(),
                tools: tools.clone(),
                reasoning_effort: reasoning_effort.clone(),
            };
            let result = self.stream_request(session_id, request_id, request, cancel.clone())?;
            accumulated.push_str(&result.content);
            if result.cancelled {
                // 中断时不提交不完整的工具调用，也不执行已排队的设备控制。
                return Ok(ToolLoopOutcome {
                    result: ChatResult {
                        content: accumulated,
                        cancelled: true,
                        finish_reason: result.finish_reason,
                        tool_calls: Vec::new(),
                    },
                    pending_controls: Vec::new(),
                });
            }
            if result.tool_calls.is_empty() {
                return Ok(ToolLoopOutcome {
                    result: ChatResult {
                        content: accumulated,
                        cancelled: false,
                        finish_reason: result.finish_reason,
                        tool_calls: Vec::new(),
                    },
                    pending_controls,
                });
            }
            rounds += 1;
            if rounds > MAX_TOOL_ROUNDS {
                return Err(format!(
                    "工具调用已超过 {MAX_TOOL_ROUNDS} 轮上限，已停止生成；请检查模型是否正确结束工具调用。"
                ));
            }
            if cancel.load(Ordering::SeqCst) {
                return Ok(ToolLoopOutcome {
                    result: ChatResult {
                        content: accumulated,
                        cancelled: true,
                        ..Default::default()
                    },
                    pending_controls: Vec::new(),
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
                    return Ok(ToolLoopOutcome {
                        result: ChatResult {
                            content: accumulated,
                            cancelled: true,
                            ..Default::default()
                        },
                        pending_controls: Vec::new(),
                    });
                }
                let tool_content =
                    self.execute_tool_call(session_id, call, &mut pending_controls);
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
        let cfg = require_model_config(&self.inner.config_path, "main_model", "主模型")?;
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

        let pre_history = match self.load_messages(session_id) {
            Ok(rows) => rows,
            Err(err) => {
                self.end_generation(session_id, token);
                self.inner.events.emit(AiEvent::Error {
                    session_id,
                    request_id: request_id.clone(),
                    message: err.clone(),
                });
                return Err(err);
            }
        };
        let mut pre_conversation: Vec<ChatMessage> = pre_history
            .iter()
            .map(|row| ChatMessage::new(row.role.clone(), row.content.clone()))
            .collect();
        pre_conversation.push(ChatMessage::new("user", content.clone()));
        let pre_window = conversation_window(&pre_conversation).to_vec();
        if let Err(err) = self.ensure_context_budget(
            session_id,
            &request_id,
            &pre_window,
            Some(&content),
            &cancel,
        ) {
            self.end_generation(session_id, token);
            self.inner.events.emit(AiEvent::Error {
                session_id,
                request_id: request_id.clone(),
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
        let outcome = self.run_tool_loop(
            session_id,
            &request_id,
            &cfg,
            &context,
            &history,
            &content,
            cancel,
        );
        match outcome {
            Ok(outcome) if outcome.result.cancelled => {
                let partial = outcome.result.content;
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
            Ok(outcome) => {
                let result = outcome.result;
                let assistant_id =
                    match self.insert_message(session_id, "assistant", &result.content) {
                        Ok(id) => id,
                        Err(err) => return finish_error(err),
                    };
                self.store_pending_controls(session_id, &request_id, outcome.pending_controls);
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
        let cfg = require_model_config(&self.inner.config_path, "main_model", "主模型")?;
        let history = self.load_messages(session_id)?;
        let old_message = match history.last() {
            Some(row) if row.role == "assistant" => row,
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
            self.wait_for_memory_update_before_send(session_id, &request_id, &cancel, true)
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
        let pre_conversation: Vec<ChatMessage> = prior_history
            .iter()
            .map(|row| ChatMessage::new(row.role.clone(), row.content.clone()))
            .collect();
        let pre_window = conversation_window(&pre_conversation).to_vec();
        if let Err(err) = self.ensure_context_budget(
            session_id,
            &request_id,
            &pre_window,
            Some(&current_input),
            &cancel,
        ) {
            return finish_error(err);
        }
        let outcome = self.run_tool_loop(
            session_id,
            &request_id,
            &cfg,
            &context,
            prior_history,
            &current_input,
            cancel,
        );
        match outcome {
            Ok(outcome) if outcome.result.cancelled => {
                let partial = outcome.result.content;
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
            Ok(outcome) => {
                let result = outcome.result;
                if let Err(err) = self.update_message_content(old_message.id, &result.content) {
                    return finish_error(err);
                }
                self.store_pending_controls(session_id, &request_id, outcome.pending_controls);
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

    /// 在最终回复已显示后，执行主模型排队等待的设备控制工具。
    pub fn apply_pending_controls(
        &self,
        session_id: i64,
        request_id: &str,
    ) -> Result<Value, String> {
        let request_id = required(request_id, "请求标识不能为空")?;
        let pending = {
            let mut map = self.inner.pending_controls.lock().unwrap();
            match map.get(&session_id) {
                Some(item) if item.request_id == request_id => map.remove(&session_id).unwrap(),
                _ => return Ok(json!({"ok": true, "applied": 0, "results": []})),
            }
        };
        let mut results = Vec::new();
        for action in pending.actions {
            let result = execute_toy_tool(self.inner.device.as_ref(), &action.name, &action.args);
            let value = match result {
                Ok(value) => value,
                Err(err) => json!({"ok": false, "error": err}),
            };
            self.inner.events.emit(AiEvent::ControlApplied {
                session_id,
                request_id: request_id.clone(),
                action: action.name,
                result: value.clone(),
            });
            results.push(value);
        }
        Ok(json!({"ok": true, "applied": results.len(), "results": results}))
    }

    /// 请求中止当前生成；已生成的部分由发送流程保留。没有生成时安全返回。
    pub fn stop_generation(&self, session_id: i64) -> Result<Value, String> {
        self.clear_pending_controls(session_id);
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
    if require_model_config(config_path, "memory_model", "记忆模型").is_ok() {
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

fn main_tool_definitions() -> Vec<Value> {
    let mut definitions = toy_tool_definitions();
    definitions.extend(memory::memory_tool_definitions());
    definitions
}

fn context_budget_exceeded_message(usage: &Value) -> String {
    let used = usage["used"].as_u64().unwrap_or(0);
    let budget = usage["budget"].as_u64().unwrap_or(0);
    let percent = usage["percent"].as_f64().unwrap_or(0.0);
    let breakdown = usage["segments"]
        .as_array()
        .map(|segments| {
            segments
                .iter()
                .map(|segment| {
                    format!(
                        "{} {} tokens",
                        segment["label"].as_str().unwrap_or("分段"),
                        segment["tokens"].as_u64().unwrap_or(0)
                    )
                })
                .collect::<Vec<_>>()
                .join("、")
        })
        .unwrap_or_default();
    format!(
        "上下文超过预算，压缩 2 次后仍超出：已用 {used} / 预算 {budget} tokens（{percent}%）。分段占用：{breakdown}。本次未发送，输入已保留；请调高上下文预算或精简记忆表内容。"
    )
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
#[cfg(test)]
mod tests;
