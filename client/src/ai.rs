use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Value};

use crate::model_client::{
    ChatMessage, ChatRequest, ChatResult, HttpModelClient, ModelClient, StreamEvent, ToolCall,
};
use crate::prompts::{build_system_prompt, conversation_window, SystemPromptParts, DEFAULT_SKILL};
use crate::settings::{load_config, update_config};
use crate::tools::{
    execute_toy_tool, parse_tool_arguments, toy_tool_definitions, DeviceControl, UnavailableDevice,
};

/// 每条用户消息最多允许的工具调用轮数。
pub const MAX_TOOL_ROUNDS: usize = 20;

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
        Ok(AiService {
            inner: Arc::new(AiInner {
                conn: Mutex::new(conn),
                config_path,
                model,
                events,
                device,
                active: Mutex::new(HashMap::new()),
                next_generation: AtomicU64::new(1),
            }),
        })
    }

    pub fn get_state(&self) -> Result<Value, String> {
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
        Ok(json!({
            "main_model": main_model_from_config(&self.inner.config_path),
            "skill": read_skill(&self.inner.config_path),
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

    /// 保存全局控制规则（Skill）；只写入 `ai.skill`，保留其它配置字段。
    pub fn set_skill(&self, skill: &str) -> Result<Value, String> {
        let skill = required(skill, "控制规则不能为空")?;
        let patch = json!({ "ai": { "skill": skill } });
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
            let conn = self.inner.conn.lock().unwrap();
            let tx = conn
                .unchecked_transaction()
                .map_err(|e| format!("删除会话失败：{e}"))?;
            // 外键已设 ON DELETE CASCADE；显式清理消息，兼容旧库或外键未生效的连接。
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
    ) -> ChatRequest {
        let mut messages = vec![ChatMessage::system(build_system_prompt(
            &SystemPromptParts {
                skill: Some(skill),
                persona: &context.persona,
                worldbook: context.worldbook.as_deref(),
                ..Default::default()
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
            tools: toy_tool_definitions(),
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
    fn execute_tool_call(&self, call: &ToolCall) -> String {
        let result = parse_tool_arguments(&call.function.arguments).and_then(|args| {
            execute_toy_tool(self.inner.device.as_ref(), &call.function.name, &args)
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
        cancel: Arc<AtomicBool>,
    ) -> Result<ChatResult, String> {
        let skill = read_skill(&self.inner.config_path);
        let base = self.build_request(cfg, context, history, &skill);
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
                let tool_content = self.execute_tool_call(call);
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
        let result = self.run_tool_loop(session_id, &request_id, &cfg, &context, &history, cancel);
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

        let prior_history = &history[..history.len() - 1];
        let result =
            self.run_tool_loop(session_id, &request_id, &cfg, &context, prior_history, cancel);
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

    enum Script {
        Chunks(Vec<String>),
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
            let script = self
                .scripts
                .lock()
                .unwrap()
                .pop_front()
                .expect("scripted model ran out of scripts");
            match script {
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
            vec!["vibrate", "wave", "stop", "get_status"],
            "main model tools must be exactly the four toy tools"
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
        assert!(base < skill && skill_end < persona && persona < worldbook, "{system}");
        assert!(system.starts_with("你正在进行角色扮演"));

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
}
