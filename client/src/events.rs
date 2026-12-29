use pulsemuse_core::events::{AiEvent, EventSink, AI_EVENT_NAME};

/// 生产事件接收器：通过 Tauri 把核心事件推送给前端。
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
