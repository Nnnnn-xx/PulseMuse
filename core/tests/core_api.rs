//! 核心库公共 API 接缝测试：只通过 `pulsemuse_core` 的公开接口驱动 AI 对话、
//! 记忆表、卡片、会话、配置与辅助写卡，确保桌面端与 Android 端可复用同一核心。

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use pulsemuse_core::ai::AiService;
use pulsemuse_core::events::{AiEvent, EventSink};
use pulsemuse_core::memory::MemoryWriteMode;
use pulsemuse_core::model_client::{
    ChatRequest, ChatResult, ModelClient, StreamEvent, ToolCall, ToolFunction,
};
use pulsemuse_core::tools::{DeviceCall, RecordingDevice};
use serde_json::{json, Value};

struct TempEnv {
    dir: PathBuf,
}

impl TempEnv {
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "pulsemuse-core-{tag}-{}-{nanos}",
            std::process::id()
        ));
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

enum Script {
    Chunks(Vec<String>),
    ToolCalls {
        content: Vec<String>,
        calls: Vec<ToolCall>,
    },
}

struct ScriptedModel {
    scripts: Mutex<VecDeque<Script>>,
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
        _cancel: Arc<AtomicBool>,
        on_event: &mut (dyn FnMut(StreamEvent) + Send),
    ) -> Result<ChatResult, String> {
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
                    content.push_str(&chunk);
                    on_event(StreamEvent::ContentDelta(chunk));
                }
                Ok(ChatResult {
                    content,
                    finish_reason: Some("stop".into()),
                    ..Default::default()
                })
            }
            Script::ToolCalls { content, calls } => {
                let mut text = String::new();
                for chunk in content {
                    text.push_str(&chunk);
                    on_event(StreamEvent::ContentDelta(chunk));
                }
                Ok(ChatResult {
                    content: text,
                    finish_reason: Some("tool_calls".into()),
                    tool_calls: calls,
                    ..Default::default()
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
}

impl EventSink for RecordingSink {
    fn emit(&self, event: AiEvent) {
        self.events.lock().unwrap().push(event);
    }
}

fn service(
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

fn tool_call(id: &str, name: &str, arguments: &str) -> ToolCall {
    ToolCall {
        id: id.to_string(),
        kind: "function".into(),
        function: ToolFunction {
            name: name.to_string(),
            arguments: arguments.to_string(),
        },
    }
}

fn contents(snapshot: &Value) -> Vec<(String, String)> {
    snapshot["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|message| {
            (
                message["role"].as_str().unwrap().to_string(),
                message["content"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

fn seed_session(svc: &AiService) -> i64 {
    svc.create_persona_with_opening("女仆", "你是女仆小春，温柔体贴。", "开场白")
        .unwrap();
    let state = svc.get_state().unwrap();
    let persona_id = state["personas"]
        .as_array()
        .unwrap()
        .iter()
        .find(|persona| persona["name"] == "女仆")
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    svc.create_worldbook("学园", "故事发生在海边的魔法学园。")
        .unwrap();
    let state = svc.get_state().unwrap();
    let worldbook_id = state["worldbooks"][0]["id"].as_i64().unwrap();
    svc.create_user_card("主角", "用户设定").unwrap();
    let state = svc.get_state().unwrap();
    let user_card_id = state["user_cards"][0]["id"].as_i64().unwrap();
    let state = svc
        .create_session(Some("主线"), persona_id, Some(worldbook_id), Some(user_card_id))
        .unwrap();
    state["sessions"][0]["id"].as_i64().unwrap()
}

fn configure_models(
    svc: &AiService,
    base_url: &str,
    api_key: &str,
    models: &[&str],
) -> Vec<i64> {
    let models: Vec<String> = models.iter().map(|model| model.to_string()).collect();
    svc.save_provider_with_models(None, "测试供应商", base_url, api_key, &models)
        .unwrap();
    let state = svc.get_state().unwrap();
    let provider_id = state["providers"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    state["models"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|model| model["provider_id"].as_i64() == Some(provider_id))
        .map(|model| model["id"].as_i64().unwrap())
        .collect()
}

fn read_config(path: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn core_public_api_chat_tool_loop_streams_and_persists() {
    let env = TempEnv::new("chat");
    let device = Arc::new(RecordingDevice::new());
    let scripts = vec![
        Script::ToolCalls {
            content: vec!["先".into(), "这样".into()],
            calls: vec![tool_call("call_1", "vibrate", "{\"level\": 30}")],
        },
        Script::Chunks(vec!["完成".into(), "。".into()]),
    ];
    let (svc, model, sink) = service(&env, scripts, device.clone());
    let session_id = seed_session(&svc);
    let model_ids = configure_models(&svc, "http://127.0.0.1:9/v1", "sk-test", &["test-model"]);
    svc.set_roles(&json!({"chat": {"model_id": model_ids[0], "reasoning_effort": "low"}}))
        .unwrap();

    let snapshot = svc.send_message(session_id, " 开始 ", "req-1").unwrap();
    assert_eq!(
        contents(&snapshot),
        vec![
            ("assistant".into(), "开场白".into()),
            ("user".into(), "开始".into()),
            ("assistant".into(), "先这样完成。".into()),
        ]
    );
    assert_eq!(snapshot["messages"][2]["has_control"], true);
    assert_eq!(device.calls(), vec![DeviceCall::Vibrate(15)]);

    let requests = model.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].base_url, "http://127.0.0.1:9/v1");
    assert_eq!(requests[0].model, "test-model");
    assert_eq!(requests[0].api_key, "sk-test");
    let tool_names: Vec<&str> = requests[0]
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
            "table_read",
        ]
    );
    let system = &requests[0].messages[0].content;
    assert!(system.contains("你是女仆小春"), "{system}");
    assert!(system.contains("海边的魔法学园"), "{system}");

    let events = sink.events();
    assert_eq!(
        events,
        vec![
            AiEvent::Delta {
                session_id,
                request_id: "req-1".into(),
                content: "先".into(),
            },
            AiEvent::Delta {
                session_id,
                request_id: "req-1".into(),
                content: "这样".into(),
            },
            AiEvent::ControlApplied {
                session_id,
                request_id: "req-1".into(),
                action: "vibrate".into(),
                result: json!({"ok": true, "action": "vibrate", "level": 30}),
            },
            AiEvent::Delta {
                session_id,
                request_id: "req-1".into(),
                content: "完成".into(),
            },
            AiEvent::Delta {
                session_id,
                request_id: "req-1".into(),
                content: "。".into(),
            },
            AiEvent::Done {
                session_id,
                request_id: "req-1".into(),
                content: "先这样完成。".into(),
                cancelled: false,
                message_id: Some(3),
            },
        ]
    );

    let reopened = AiService::new(env.db(), env.config()).unwrap();
    assert_eq!(contents(&reopened.messages(session_id).unwrap()), contents(&snapshot));
}

#[test]
fn core_public_api_cards_sessions_memory_and_config_round_trip() {
    let env = TempEnv::new("cards");
    std::fs::write(
        env.config(),
        r#"{"port": 9001, "api_key": "keep-key", "extra": "keep"}"#,
    )
    .unwrap();
    let (svc, _, _) = service(&env, vec![], Arc::new(RecordingDevice::new()));
    let session_id = seed_session(&svc);

    let state = svc.rename_session(session_id, " 新名字 ").unwrap();
    assert_eq!(state["sessions"][0]["name"], "新名字");

    let tables = svc.memory_list_tables(session_id).unwrap();
    assert_eq!(tables["tables"].as_array().unwrap().len(), 9);

    let row = json!({
        "当前详细地点": "星海商圈-陶艺店",
        "上轮场景时间": "2026-02-03 09:00 周二",
        "经过的时间": "3小时20分",
        "当前时间": "2026-02-03 12:20 周二"
    });
    let inserted = svc
        .memory_insert_rows(session_id, "global_data", &[row], MemoryWriteMode::User)
        .unwrap();
    assert_eq!(inserted["upserted"], 1);
    assert_eq!(inserted["rows"][0]["action"], "inserted");
    let row_id = inserted["rows"][0]["row_id"].as_i64().unwrap();

    let updated = svc
        .memory_upsert_rows(
            session_id,
            "global_data",
            &[json!({"row_id": row_id, "当前详细地点": "图书馆"})],
            MemoryWriteMode::User,
        )
        .unwrap();
    assert_eq!(updated["rows"][0]["action"], "updated");
    let rows = svc.memory_table_rows(session_id, "global_data").unwrap();
    assert_eq!(rows["total_rows"], 1);
    assert_eq!(rows["rows"][0]["当前详细地点"], "图书馆");

    let mode = svc
        .memory_set_injection_mode(session_id, "global_data", "index_keyword")
        .unwrap();
    assert_eq!(mode["injection_mode"], "index_keyword");
    assert_eq!(
        svc.memory_injection_mode(session_id, "global_data").unwrap()["injection_mode"],
        "index_keyword"
    );
    assert!(svc
        .memory_injection_text(session_id, "图书馆")
        .unwrap()
        .contains("图书馆"));

    let deleted = svc
        .memory_delete_rows(session_id, "global_data", &[row_id], MemoryWriteMode::User)
        .unwrap();
    assert_eq!(deleted["deleted"], json!([row_id]));
    assert_eq!(
        svc.memory_table_rows(session_id, "global_data").unwrap()["total_rows"],
        0
    );

    svc.set_context_budget(123_456).unwrap();
    svc.set_theme("dark").unwrap();
    svc.set_system_prompt("自定义系统提示").unwrap();
    svc.set_shared_skill("共享规则").unwrap();
    svc.set_skill("设备规则").unwrap();
    svc.set_memory_schedule(4, 5).unwrap();

    let state = svc.get_state().unwrap();
    assert_eq!(state["context_budget"], 123_456);
    assert_eq!(state["theme"], "dark");
    assert_eq!(state["system_prompt"], "自定义系统提示");
    assert_eq!(state["shared_skill"], "共享规则");
    assert_eq!(state["skill"], "设备规则");
    assert_eq!(state["auto_interval_layers"], 4);
    assert_eq!(state["auto_ref_layers"], 5);

    let cfg = read_config(&env.config());
    assert_eq!(cfg["port"], 9001);
    assert_eq!(cfg["api_key"], "keep-key");
    assert_eq!(cfg["extra"], "keep");
    assert_eq!(cfg["ai"]["context_budget"], 123_456);

    let state = svc.delete_session(session_id).unwrap();
    assert!(state["sessions"].as_array().unwrap().is_empty());
    let worldbook_id = state["worldbooks"][0]["id"].as_i64().unwrap();
    let user_card_id = state["user_cards"][0]["id"].as_i64().unwrap();
    let persona_id = state["personas"]
        .as_array()
        .unwrap()
        .iter()
        .find(|persona| persona["name"] == "女仆")
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    svc.delete_worldbook(worldbook_id).unwrap();
    svc.delete_user_card(user_card_id).unwrap();
    let state = svc.delete_persona(persona_id).unwrap();
    assert!(state["worldbooks"].as_array().unwrap().is_empty());
    assert!(state["user_cards"].as_array().unwrap().is_empty());
    assert_eq!(state["personas"].as_array().unwrap().len(), 1);
}

#[test]
fn core_public_api_memory_role_updates_tables_through_tool_loop() {
    let env = TempEnv::new("memory-role");
    pulsemuse_core::settings::update_config(
        &env.config(),
        &json!({"ai": {"auto_interval_layers": 100}}),
    )
    .unwrap();
    let scripts = vec![
        Script::Chunks(vec!["你好".into()]),
        Script::ToolCalls {
            content: vec![],
            calls: vec![tool_call(
                "m1",
                "table_upsert",
                &json!({
                    "table": "chronicle",
                    "rows": [{
                        "编码索引": "AM0001",
                        "时间跨度": "2026-02-04 08:00 ~ 2026-02-04 08:30",
                        "概览": "教室相遇",
                        "纪要": "两人在教室第一次交谈。",
                        "重要对话": "你好。"
                    }]
                })
                .to_string(),
            )],
        },
        Script::Chunks(vec!["整理完成".into()]),
    ];
    let (svc, model, sink) = service(&env, scripts, Arc::new(RecordingDevice::new()));
    let session_id = seed_session(&svc);
    let model_ids = configure_models(
        &svc,
        "http://127.0.0.1:9/v1",
        "sk-memory",
        &["test-model", "memory-model"],
    );
    svc.set_roles(&json!({
        "chat": {"model_id": model_ids[0], "reasoning_effort": "low"},
        "memory": {"model_id": model_ids[1], "reasoning_effort": "none"}
    }))
    .unwrap();

    svc.send_message(session_id, "你好", "req-chat").unwrap();
    let summary = svc.update_memory_now(session_id, "req-mem").unwrap();
    assert_eq!(summary["ok"], true);
    assert_eq!(summary["rounds"], 1);
    assert_eq!(summary["inserted"], 1);
    assert_eq!(summary["summary"], "整理完成");

    let rows = svc.memory_table_rows(session_id, "chronicle").unwrap();
    assert_eq!(rows["total_rows"], 1);
    assert_eq!(rows["rows"][0]["编码索引"], "AM0001");

    let requests = model.requests();
    assert_eq!(requests.len(), 3);
    let memory_request = &requests[1];
    assert_eq!(memory_request.model, "memory-model");
    assert_eq!(memory_request.api_key, "sk-memory");
    let tool_names: Vec<&str> = memory_request
        .tools
        .iter()
        .map(|tool| tool["function"]["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        tool_names,
        vec![
            "table_list",
            "table_describe",
            "table_read",
            "table_upsert",
            "table_delete",
        ]
    );

    let events = sink.events();
    assert!(events.iter().any(|event| matches!(
        event,
        AiEvent::MemoryUpdateStarted { session_id: id, request_id }
            if *id == session_id && request_id == "req-mem"
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        AiEvent::MemoryUpdateSucceeded { inserted: 1, .. }
    )));
}

#[test]
fn core_public_api_assist_write_uses_configured_role_model() {
    let env = TempEnv::new("assist");
    let scripts = vec![Script::Chunks(vec![
        "{\"name\":\"润色人设\",\"content\":\"你是润色后的角色。\"}".into(),
    ])];
    let (svc, model, _) = service(&env, scripts, Arc::new(RecordingDevice::new()));
    let model_ids = configure_models(&svc, "http://127.0.0.1:9/v1", "sk-assist", &["assist-model"]);
    svc.set_roles(&json!({"assist": {"model_id": model_ids[0], "reasoning_effort": "low"}}))
        .unwrap();

    let result = svc
        .assist_write("persona", "旧人设", "旧内容", "请润色")
        .unwrap();
    assert_eq!(result["name"], "润色人设");
    assert_eq!(result["content"], "你是润色后的角色。");

    let requests = model.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].model, "assist-model");
    assert_eq!(requests[0].api_key, "sk-assist");
    assert!(requests[0].messages[0].content.contains("人设卡写作助手"));
    assert!(requests[0].messages[1].content.contains("请润色"));
}

#[test]
fn core_public_api_exposes_pure_helpers() {
    assert_eq!(pulsemuse_core::context::estimate_tokens("你好abcd"), 3);
    assert_eq!(pulsemuse_core::tools::toy_tool_registry().definitions().len(), 4);
    let steps = pulsemuse_core::wave::parse_steps(&json!([
        {"strength": 30, "seconds": 5},
        {"strength": 50, "seconds": 10}
    ]))
    .unwrap();
    assert_eq!(steps.len(), 2);
    assert_eq!(steps[0].level(), 15);
    let prompt = pulsemuse_core::prompts::build_system_prompt(
        &pulsemuse_core::prompts::SystemPromptParts {
            persona: "你是测试角色。",
            ..Default::default()
        },
    );
    assert!(prompt.contains("你是测试角色。"));
    assert_eq!(pulsemuse_core::memory::tables().len(), 9);
}

#[test]
fn vibration_durations_are_bounded_to_prevent_worker_panic() {
    let huge = serde_json::json!({"strength": 30, "seconds": 1e30});
    assert!(pulsemuse_core::wave::parse_steps(&huge).is_err());
    let ok = serde_json::json!({"strength": 30, "seconds": 3600});
    assert!(pulsemuse_core::wave::parse_steps(&ok).is_ok());
    let huge_vibrate = serde_json::json!({"level": 30, "seconds": 1e30});
    assert!(pulsemuse_core::tools::parse_vibrate_args(&huge_vibrate).is_err());
    let ok_vibrate = serde_json::json!({"level": 30, "seconds": 3600});
    assert!(pulsemuse_core::tools::parse_vibrate_args(&ok_vibrate).is_ok());
}
