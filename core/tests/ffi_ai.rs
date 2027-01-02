//! UniFFI AI 接缝测试：通过 Android 端实际调用的 `AiCore` 对象与 `fetch_models`
//! 函数验证供应商/模型/角色配置、API Key 私有持久化与流式对话事件。

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use pulsemuse_core::ffi::{
    fetch_models, read_prompt_settings, save_skill, AiCore, AiEventListener, CoreError,
};
use pulsemuse_core::ffi_control::{
    AndroidControl, BleError, BleStatus, BleTransport, ForegroundServiceHost, SoundCapture,
};
use pulsemuse_core::sound::SoundSnapshot;
use serde_json::{json, Value};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "pulsemuse-ffi-ai-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[derive(Default)]
struct RecordingListener {
    events: Mutex<Vec<String>>,
}

impl RecordingListener {
    fn events(&self) -> Vec<Value> {
        self.events
            .lock()
            .unwrap()
            .iter()
            .map(|raw| serde_json::from_str(raw).unwrap())
            .collect()
    }
}

impl AiEventListener for RecordingListener {
    fn on_event(&self, event_json: String) {
        self.events.lock().unwrap().push(event_json);
    }
}

fn find_subsequence(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn read_request(stream: &mut std::net::TcpStream) -> String {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 2048];
    loop {
        let n = stream.read(&mut tmp).unwrap();
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = find_subsequence(&buf, b"\r\n\r\n") {
            let headers = String::from_utf8_lossy(&buf[..pos]).to_string();
            let content_length = headers
                .lines()
                .find_map(|line| {
                    let lower = line.to_lowercase();
                    lower
                        .strip_prefix("content-length:")
                        .map(|value| value.trim().parse::<usize>().unwrap_or(0))
                })
                .unwrap_or(0);
            let total = pos + 4 + content_length;
            while buf.len() < total {
                let n = stream.read(&mut tmp).unwrap();
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&tmp[..n]);
            }
            return String::from_utf8_lossy(&buf).to_string();
        }
    }
    String::from_utf8_lossy(&buf).to_string()
}

struct FakeServer {
    base_url: String,
    requests: Arc<Mutex<Vec<String>>>,
    handle: Option<thread::JoinHandle<()>>,
}

impl FakeServer {
    fn start<F>(connections: usize, respond: F) -> Self
    where
        F: Fn(&str) -> (String, String) + Send + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let recorded = requests.clone();
        let handle = thread::spawn(move || {
            for _ in 0..connections {
                let (mut stream, _) = listener.accept().unwrap();
                let request = read_request(&mut stream);
                recorded.lock().unwrap().push(request.clone());
                let (content_type, body) = respond(&request);
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(response.as_bytes()).unwrap();
                stream.flush().unwrap();
            }
        });
        FakeServer {
            base_url: format!("http://127.0.0.1:{port}/v1"),
            requests,
            handle: Some(handle),
        }
    }

    fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }

    fn join(mut self) {
        if let Some(handle) = self.handle.take() {
            handle.join().unwrap();
        }
    }
}

impl Drop for FakeServer {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn parse(json: &str) -> Value {
    serde_json::from_str(json).unwrap()
}

#[test]
fn ffi_ai_provider_crud_models_roles_and_api_key_persistence() {
    let dir = temp_dir("config");
    let data_dir = dir.to_string_lossy().into_owned();
    let listener = Arc::new(RecordingListener::default());
    let core = AiCore::new(data_dir.clone(), listener).unwrap();

    let state = parse(&core.get_state_json().unwrap());
    assert_eq!(state["providers"].as_array().unwrap().len(), 0);
    assert_eq!(state["roles"]["chat"]["reasoning_effort"], "low");
    assert_eq!(state["roles"]["memory"]["reasoning_effort"], "none");
    assert_eq!(state["roles"]["assist"]["reasoning_effort"], "low");

    let state = parse(
        &core
            .save_provider(
                None,
                "测试供应商".into(),
                "http://127.0.0.1:9/v1".into(),
                "sk-secret".into(),
                vec!["model-a".into(), "model-b".into()],
            )
            .unwrap(),
    );
    let provider_id = state["providers"][0]["id"].as_i64().unwrap();
    assert_eq!(state["providers"][0]["name"], "测试供应商");
    assert_eq!(state["providers"][0]["api_key"], "sk-secret");
    let model_ids: Vec<i64> = state["models"]
        .as_array()
        .unwrap()
        .iter()
        .map(|model| model["id"].as_i64().unwrap())
        .collect();
    assert_eq!(model_ids.len(), 2);

    // API Key 走平台安全存储，config.json 中不保留明文。
    let config_path = dir.join("config.json");
    let config: Value =
        serde_json::from_str(&std::fs::read_to_string(&config_path).unwrap()).unwrap();
    assert_eq!(config["ai"]["providers"][0]["api_key"], "");

    // 编辑供应商。
    let state = parse(
        &core
            .save_provider(
                Some(provider_id),
                "改名供应商".into(),
                "http://127.0.0.1:9/v2".into(),
                "sk-updated".into(),
                Vec::new(),
            )
            .unwrap(),
    );
    assert_eq!(state["providers"][0]["name"], "改名供应商");
    assert_eq!(state["providers"][0]["base_url"], "http://127.0.0.1:9/v2");
    assert_eq!(state["providers"][0]["api_key"], "sk-updated");

    // 移除模型。
    let state = parse(&core.remove_model(model_ids[1]).unwrap());
    assert_eq!(state["models"].as_array().unwrap().len(), 1);

    // 三个角色分别选择模型与思考强度。
    let roles = json!({
        "chat": {"model_id": model_ids[0], "reasoning_effort": "medium"},
        "memory": {"model_id": model_ids[0], "reasoning_effort": "none"},
        "assist": {"model_id": model_ids[0], "reasoning_effort": "high"},
    });
    let state = parse(&core.set_roles_json(roles.to_string()).unwrap());
    assert_eq!(state["roles"]["chat"]["model_id"], model_ids[0]);
    assert_eq!(state["roles"]["chat"]["reasoning_effort"], "medium");
    assert_eq!(state["roles"]["memory"]["reasoning_effort"], "none");
    assert_eq!(state["roles"]["assist"]["reasoning_effort"], "high");

    let err = core.set_roles_json("not json".into()).unwrap_err();
    assert!(matches!(err, CoreError::InvalidJson));
    let err = core
        .set_roles_json(json!({"chat": {"model_id": 9999}}).to_string())
        .unwrap_err();
    assert!(matches!(err, CoreError::Ai(_)));

    // 删除供应商会清理其模型与角色引用。
    let state = parse(&core.delete_provider(provider_id).unwrap());
    assert_eq!(state["providers"].as_array().unwrap().len(), 0);
    assert_eq!(state["models"].as_array().unwrap().len(), 0);
    assert!(state["roles"]["chat"]["model_id"].is_null());
    assert!(state["roles"]["assist"]["model_id"].is_null());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ffi_ai_fetch_models_rejects_insecure_or_private_targets() {
    let http_err = fetch_models("http://8.8.8.8/v1".into(), "sk-list".into())
        .unwrap_err()
        .to_string();
    assert!(http_err.contains("https"), "{http_err}");
    let lan_err = fetch_models("https://192.168.1.5/v1".into(), "sk-list".into())
        .unwrap_err()
        .to_string();
    assert!(lan_err.contains("内网"), "{lan_err}");
}

#[test]
fn ffi_ai_streams_chat_through_listener_and_persists_messages() {
    let dir = temp_dir("chat");
    let data_dir = dir.to_string_lossy().into_owned();
    let server = FakeServer::start(1, |_request| {
        let sse = concat!(
            "data: {\"choices\":[{\"delta\":{\"content\":\"你好\"},\"finish_reason\":null}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"，世界\"},\"finish_reason\":\"stop\"}]}\n\n",
            "data: [DONE]\n\n"
        );
        ("text/event-stream".into(), sse.into())
    });
    let listener = Arc::new(RecordingListener::default());
    let core = AiCore::new(data_dir.clone(), listener.clone()).unwrap();

    let state = parse(
        &core
            .save_provider(
                None,
                "本地假模型".into(),
                server.base_url.clone(),
                "sk-chat".into(),
                vec!["test-model".into()],
            )
            .unwrap(),
    );
    let model_id = state["models"][0]["id"].as_i64().unwrap();
    core.set_roles_json(
        json!({"chat": {"model_id": model_id, "reasoning_effort": "medium"}}).to_string(),
    )
    .unwrap();

    let state = parse(&core.create_user_card("我".into(), "普通用户".into()).unwrap());
    let user_card_id = state["user_cards"][0]["id"].as_i64().unwrap();
    let persona_id = state["personas"][0]["id"].as_i64().unwrap();
    let state = parse(
        &core
            .create_session(
                Some("测试会话".into()),
                persona_id,
                None,
                Some(user_card_id),
            )
            .unwrap(),
    );
    let session_id = state["sessions"][0]["id"].as_i64().unwrap();

    let opening = parse(&core.messages_json(session_id).unwrap());
    assert_eq!(opening["messages"][0]["is_opening"], true);

    let result = parse(&core.send_message(session_id, "你好".into(), "req-1".into()).unwrap());
    let messages = result["messages"].as_array().unwrap();
    assert_eq!(messages.last().unwrap()["role"], "assistant");
    assert_eq!(messages.last().unwrap()["content"], "你好，世界");
    assert_eq!(messages[messages.len() - 2]["role"], "user");
    assert_eq!(messages[messages.len() - 2]["content"], "你好");

    let events = listener.events();
    let deltas: Vec<&str> = events
        .iter()
        .filter(|event| event["type"] == "delta")
        .map(|event| event["content"].as_str().unwrap())
        .collect();
    assert_eq!(deltas, vec!["你好", "，世界"]);
    let done = events
        .iter()
        .find(|event| event["type"] == "done")
        .expect("done event");
    assert_eq!(done["content"], "你好，世界");
    assert_eq!(done["cancelled"], false);

    let request = &server.requests()[0];
    assert!(request.starts_with("POST /v1/chat/completions "), "{request}");
    assert!(request.contains("Bearer sk-chat"), "{request}");
    assert!(request.contains("\"model\":\"test-model\""), "{request}");
    assert!(request.contains("\"reasoning_effort\":\"medium\""), "{request}");

    let config: Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("config.json")).unwrap()).unwrap();
    assert_eq!(config["ai"]["providers"][0]["api_key"], "");

    server.join();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ffi_ai_assist_write_uses_assist_role_model_and_reasoning_effort() {
    let dir = temp_dir("assist");
    let data_dir = dir.to_string_lossy().into_owned();
    let server = FakeServer::start(1, |_request| {
        let payload = json!({
            "choices": [{
                "delta": {"content": "{\"name\":\"星野\",\"content\":\"你是星野。\"}"},
                "finish_reason": "stop"
            }]
        });
        let sse = format!("data: {payload}\n\ndata: [DONE]\n\n");
        ("text/event-stream".into(), sse)
    });
    let listener = Arc::new(RecordingListener::default());
    let core = AiCore::new(data_dir.clone(), listener).unwrap();
    let state = parse(
        &core
            .save_provider(
                None,
                "本地假模型".into(),
                server.base_url.clone(),
                "sk-assist".into(),
                vec!["chat-model".into(), "assist-model".into()],
            )
            .unwrap(),
    );
    let chat_id = state["models"][0]["id"].as_i64().unwrap();
    let assist_id = state["models"][1]["id"].as_i64().unwrap();
    core.set_roles_json(
        json!({
            "chat": {"model_id": chat_id, "reasoning_effort": "low"},
            "assist": {"model_id": assist_id, "reasoning_effort": "high"},
        })
        .to_string(),
    )
    .unwrap();

    let result = parse(
        &core
            .assist_write(
                "persona".into(),
                "".into(),
                "".into(),
                "写一个温柔的女仆".into(),
            )
            .unwrap(),
    );
    assert_eq!(result["name"], "星野");
    assert_eq!(result["content"], "你是星野。");

    let request = &server.requests()[0];
    assert!(request.starts_with("POST /v1/chat/completions "), "{request}");
    assert!(request.contains("Bearer sk-assist"), "{request}");
    assert!(request.contains("\"model\":\"assist-model\""), "{request}");
    assert!(request.contains("\"reasoning_effort\":\"high\""), "{request}");
    assert!(request.contains("人设卡"), "{request}");
    server.join();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ffi_ai_assist_write_requires_assist_role_model() {
    let dir = temp_dir("assist-missing");
    let core = AiCore::new(
        dir.to_string_lossy().into_owned(),
        Arc::new(RecordingListener::default()),
    )
    .unwrap();
    core.save_provider(
        None,
        "本地假模型".into(),
        "http://127.0.0.1:9/v1".into(),
        "sk-assist".into(),
        vec!["assist-model".into()],
    )
    .unwrap();
    core.set_roles_json(
        json!({"assist": {"model_id": null, "reasoning_effort": "low"}}).to_string(),
    )
    .unwrap();
    let err = core
        .assist_write("worldbook".into(), "".into(), "".into(), "写世界".into())
        .unwrap_err();
    match err {
        CoreError::Ai(message) => assert!(message.contains("辅助写卡"), "{message}"),
        other => panic!("unexpected error: {other:?}"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ffi_ai_manages_cards_and_sessions() {
    let dir = temp_dir("sessions");
    let data_dir = dir.to_string_lossy().into_owned();
    let listener = Arc::new(RecordingListener::default());
    let core = AiCore::new(data_dir, listener).unwrap();

    let state = parse(
        &core
            .create_persona("女仆".into(), "你是女仆小春。".into(), "欢迎回来，主人。".into())
            .unwrap(),
    );
    let persona = state["personas"]
        .as_array()
        .unwrap()
        .iter()
        .find(|persona| persona["name"] == "女仆")
        .unwrap();
    let persona_id = persona["id"].as_i64().unwrap();
    assert_eq!(persona["opening"], "欢迎回来，主人。");

    let state = parse(
        &core
            .create_worldbook("学园".into(), "海边的魔法学园。".into())
            .unwrap(),
    );
    let worldbook_id = state["worldbooks"][0]["id"].as_i64().unwrap();

    let state = parse(&core.create_user_card("主角".into(), "普通学生".into()).unwrap());
    let user_card_id = state["user_cards"][0]["id"].as_i64().unwrap();

    // 创建会话必须选择人设与主角卡。
    assert!(core
        .create_session(Some("缺主角卡".into()), persona_id, None, None)
        .is_err());
    assert!(core
        .create_session(Some("缺人设".into()), 999, None, Some(user_card_id))
        .is_err());

    let state = parse(
        &core
            .create_session(
                Some("主线".into()),
                persona_id,
                Some(worldbook_id),
                Some(user_card_id),
            )
            .unwrap(),
    );
    let session = &state["sessions"][0];
    let session_id = session["id"].as_i64().unwrap();
    assert_eq!(session["name"], "主线");
    assert_eq!(session["persona_name"], "女仆");
    assert_eq!(session["worldbook_name"], "学园");
    assert_eq!(session["user_card_name"], "主角");

    let messages = parse(&core.messages_json(session_id).unwrap());
    assert_eq!(messages["messages"][0]["content"], "欢迎回来，主人。");
    assert_eq!(messages["messages"][0]["is_opening"], true);

    let state = parse(&core.rename_session(session_id, "新名字".into()).unwrap());
    assert_eq!(state["sessions"][0]["name"], "新名字");
    assert!(core.rename_session(session_id, "  ".into()).is_err());

    // 被会话引用的卡片不能删除。
    assert!(core.delete_persona(persona_id).is_err());
    assert!(core.delete_user_card(user_card_id).is_err());
    assert!(core.delete_worldbook(worldbook_id).is_err());

    let state = parse(&core.update_persona(persona_id, "女仆".into(), "更新后的人设".into(), "新开场白".into()).unwrap());
    let updated = state["personas"]
        .as_array()
        .unwrap()
        .iter()
        .find(|persona| persona["id"] == persona_id)
        .unwrap();
    assert_eq!(updated["content"], "更新后的人设");
    assert_eq!(updated["opening"], "新开场白");
    let state = parse(&core.update_worldbook(worldbook_id, "学园".into(), "更新后的世界".into()).unwrap());
    assert_eq!(state["worldbooks"][0]["content"], "更新后的世界");
    let state = parse(&core.update_user_card(user_card_id, "主角".into(), "更新后的主角".into()).unwrap());
    assert_eq!(state["user_cards"][0]["content"], "更新后的主角");

    let state = parse(&core.delete_session(session_id).unwrap());
    assert!(state["sessions"].as_array().unwrap().is_empty());
    assert!(core.messages_json(session_id).is_err());

    let state = parse(&core.delete_persona(persona_id).unwrap());
    assert!(state["personas"]
        .as_array()
        .unwrap()
        .iter()
        .all(|persona| persona["id"] != persona_id));
    let state = parse(&core.delete_worldbook(worldbook_id).unwrap());
    assert!(state["worldbooks"].as_array().unwrap().is_empty());
    let state = parse(&core.delete_user_card(user_card_id).unwrap());
    assert!(state["user_cards"].as_array().unwrap().is_empty());

    let _ = std::fs::remove_dir_all(&dir);
}

#[derive(Default)]
struct FakeBle {
    connected: AtomicBool,
    levels: Mutex<Vec<(u8, u8, u8, bool)>>,
    stop_calls: AtomicUsize,
}

impl BleTransport for FakeBle {
    fn connect(
        &self,
        _kind: String,
        _address: Option<String>,
        _name: String,
        _timeout_secs: u64,
    ) -> Result<Option<BleStatus>, BleError> {
        self.connected.store(true, Ordering::SeqCst);
        Ok(Some(BleStatus {
            battery: Some(80),
            state: Some(1),
            mode: Some(1),
            heating: Some(false),
        }))
    }

    fn set_levels(
        &self,
        stretch: u8,
        vibration_a: u8,
        vibration_b: u8,
        fast: bool,
    ) -> Result<(), BleError> {
        self.levels
            .lock()
            .unwrap()
            .push((stretch, vibration_a, vibration_b, fast));
        Ok(())
    }

    fn vibrate(&self, _level: u8, _fast: bool) -> Result<(), BleError> {
        Ok(())
    }

    fn set_mode(&self, _mode: u8) -> Result<(), BleError> {
        Ok(())
    }

    fn heat(&self, _on: bool) -> Result<(), BleError> {
        Ok(())
    }

    fn stop(&self) -> Result<(), BleError> {
        self.stop_calls.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    fn is_connected(&self) -> Result<bool, BleError> {
        Ok(self.connected.load(Ordering::SeqCst))
    }

    fn disconnect(&self) {
        self.connected.store(false, Ordering::SeqCst);
    }

    fn drain_statuses(&self) -> Vec<BleStatus> {
        Vec::new()
    }
}

struct FakeForeground;

impl ForegroundServiceHost for FakeForeground {
    fn set_foreground_service(&self, _active: bool) {}
}

#[derive(Default)]
struct FakeSound;

impl SoundCapture for FakeSound {
    fn snapshot(&self) -> SoundSnapshot {
        SoundSnapshot::default()
    }

    fn set_sensitivity(&self, _value: f64) {}

    fn start(&self) {}

    fn stop(&self) {}
}

fn wait_until(mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if condition() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("condition not met before timeout");
}

#[test]
fn ffi_ai_control_tools_execute_immediately_on_android_device_and_mark_bubble() {
    let dir = temp_dir("control-tools");
    let data_dir = dir.to_string_lossy().into_owned();
    let transport = Arc::new(FakeBle::default());
    let control = Arc::new(AndroidControl::new(
        transport.clone(),
        Arc::new(FakeForeground),
        Arc::new(FakeSound),
        None,
        "TF-ROCK".into(),
        "tfrock".into(),
    ));
    control
        .connect_device(Some("AA:BB".into()), "TF-ROCK".into(), "tfrock".into())
        .unwrap();
    wait_until(|| control.snapshot().connected);

    let server = FakeServer::start(2, |request| {
        if request.contains("\"role\":\"tool\"") {
            let sse = concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"结束\"},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            );
            ("text/event-stream".into(), sse.into())
        } else {
            let sse = concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"剧情\"},\"finish_reason\":null}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"c1\",\"type\":\"function\",\"function\":{\"name\":\"vibrate\",\"arguments\":\"{\\\"level\\\":25}\"}}]},\"finish_reason\":null}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":1,\"id\":\"c2\",\"type\":\"function\",\"function\":{\"name\":\"get_status\",\"arguments\":\"{}\"}}]},\"finish_reason\":null}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":2,\"id\":\"c3\",\"type\":\"function\",\"function\":{\"name\":\"stop\",\"arguments\":\"{}\"}}]},\"finish_reason\":null}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":3,\"id\":\"c4\",\"type\":\"function\",\"function\":{\"name\":\"wave\",\"arguments\":\"{\\\"steps\\\":[{\\\"strength\\\":30,\\\"seconds\\\":1}],\\\"loop\\\":false}\"}}]},\"finish_reason\":null}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"tool_calls\"}]}\n\n",
                "data: [DONE]\n\n"
            );
            ("text/event-stream".into(), sse.into())
        }
    });

    let listener = Arc::new(RecordingListener::default());
    let core = AiCore::new_with_control(data_dir.clone(), listener.clone(), control.clone()).unwrap();
    let state = parse(
        &core
            .save_provider(
                None,
                "本地假模型".into(),
                server.base_url.clone(),
                "sk-control".into(),
                vec!["test-model".into()],
            )
            .unwrap(),
    );
    let model_id = state["models"][0]["id"].as_i64().unwrap();
    core.set_roles_json(
        json!({"chat": {"model_id": model_id, "reasoning_effort": "low"}}).to_string(),
    )
    .unwrap();
    let state = parse(&core.create_user_card("我".into(), "普通用户".into()).unwrap());
    let user_card_id = state["user_cards"][0]["id"].as_i64().unwrap();
    let persona_id = state["personas"][0]["id"].as_i64().unwrap();
    let state = parse(
        &core
            .create_session(None, persona_id, None, Some(user_card_id))
            .unwrap(),
    );
    let session_id = state["sessions"][0]["id"].as_i64().unwrap();

    let result = parse(
        &core
            .send_message(session_id, "开始".into(), "req-control".into())
            .unwrap(),
    );
    let messages = result["messages"].as_array().unwrap();
    let assistant = messages.last().unwrap();
    assert_eq!(assistant["role"], "assistant");
    assert_eq!(assistant["content"], "剧情结束");
    assert_eq!(assistant["has_control"], true);

    wait_until(|| transport.levels.lock().unwrap().contains(&(30, 30, 30, true)));
    let levels = transport.levels.lock().unwrap().clone();
    assert!(
        levels.contains(&(0, 26, 0, false)),
        "vibrate tool must reach the Android device: {levels:?}"
    );
    assert!(
        levels.contains(&(30, 30, 30, true)),
        "wave tool must reach the Android device: {levels:?}"
    );
    assert!(transport.stop_calls.load(Ordering::SeqCst) >= 1);

    let events = listener.events();
    let position = |predicate: &dyn Fn(&Value) -> bool| -> usize {
        events
            .iter()
            .position(predicate)
            .unwrap_or_else(|| panic!("event not found in {events:?}"))
    };
    let narrative = position(&|event| event["type"] == "delta" && event["content"] == "剧情");
    let applied = position(&|event| event["type"] == "control_applied" && event["action"] == "vibrate");
    let final_delta = position(&|event| event["type"] == "delta" && event["content"] == "结束");
    let done = position(&|event| event["type"] == "done");
    assert!(
        narrative < applied && applied < final_delta && final_delta < done,
        "control must execute right after the triggering narrative segment: {events:?}"
    );

    let requests = server.requests();
    assert_eq!(requests.len(), 2);
    assert!(requests[1].contains("\"role\":\"tool\""), "{}", requests[1]);
    assert!(requests[1].contains("vibrate"), "{}", requests[1]);

    server.join();
    control.shutdown();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ffi_ai_injects_edited_shared_and_device_control_rules_into_system_prompt() {
    let dir = temp_dir("control-rules");
    let data_dir = dir.to_string_lossy().into_owned();
    let server = FakeServer::start(1, |_request| {
        let sse = concat!(
            "data: {\"choices\":[{\"delta\":{\"content\":\"好的\"},\"finish_reason\":\"stop\"}]}\n\n",
            "data: [DONE]\n\n"
        );
        ("text/event-stream".into(), sse.into())
    });
    let listener = Arc::new(RecordingListener::default());
    let core = AiCore::new(data_dir.clone(), listener).unwrap();
    let state = parse(
        &core
            .save_provider(
                None,
                "本地假模型".into(),
                server.base_url.clone(),
                "sk-rules".into(),
                vec!["test-model".into()],
            )
            .unwrap(),
    );
    let model_id = state["models"][0]["id"].as_i64().unwrap();
    core.set_roles_json(
        json!({"chat": {"model_id": model_id, "reasoning_effort": "low"}}).to_string(),
    )
    .unwrap();
    let state = parse(&core.create_user_card("我".into(), "普通用户".into()).unwrap());
    let user_card_id = state["user_cards"][0]["id"].as_i64().unwrap();
    let persona_id = state["personas"][0]["id"].as_i64().unwrap();
    let state = parse(
        &core
            .create_session(None, persona_id, None, Some(user_card_id))
            .unwrap(),
    );
    let session_id = state["sessions"][0]["id"].as_i64().unwrap();

    save_skill(
        data_dir.clone(),
        "共享规则：只在雨夜控制".into(),
        "设备规则：强度不超过 20".into(),
    )
    .unwrap();
    let prompts = read_prompt_settings(data_dir.clone());
    assert_eq!(prompts.shared_skill, "共享规则：只在雨夜控制");
    assert_eq!(prompts.skill, "设备规则：强度不超过 20");

    core.send_message(session_id, "你好".into(), "req-rules".into())
        .unwrap();
    let request = &server.requests()[0];
    assert!(request.contains("共享规则：只在雨夜控制"), "{request}");
    assert!(request.contains("设备规则：强度不超过 20"), "{request}");
    assert!(!request.contains("TF-ROCK 控制规则"), "{request}");

    server.join();
    let _ = std::fs::remove_dir_all(&dir);
}
