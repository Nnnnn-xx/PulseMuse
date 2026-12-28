use serde::Serialize;
use serde_json::Value;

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
    ControlApplied {
        #[serde(rename = "session_id")]
        session_id: i64,
        #[serde(rename = "request_id")]
        request_id: String,
        action: String,
        result: Value,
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
    CompressionStarted {
        #[serde(rename = "session_id")]
        session_id: i64,
        #[serde(rename = "request_id")]
        request_id: String,
        attempt: usize,
    },
    CompressionSucceeded {
        #[serde(rename = "session_id")]
        session_id: i64,
        #[serde(rename = "request_id")]
        request_id: String,
        attempt: usize,
        summary: Value,
        #[serde(rename = "merged_rows")]
        merged_rows: usize,
        #[serde(rename = "deleted_rows")]
        deleted_rows: usize,
        #[serde(rename = "tokens_before")]
        tokens_before: usize,
        #[serde(rename = "tokens_after")]
        tokens_after: usize,
        #[serde(rename = "tokens_reduced")]
        tokens_reduced: usize,
    },
    CompressionFailed {
        #[serde(rename = "session_id")]
        session_id: i64,
        #[serde(rename = "request_id")]
        request_id: String,
        attempt: usize,
        message: String,
    },
}

/// 事件输出接缝：生产通过 Tauri 发事件，测试记录到内存。
pub trait EventSink: Send + Sync {
    fn emit(&self, event: AiEvent);
}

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
