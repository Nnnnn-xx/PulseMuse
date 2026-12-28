#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ai;
mod ble;
mod controller;
// 记忆表的校验/写入 API 与客户端窗口、记忆模型共用，后续票接入命令层。
#[allow(dead_code)]
mod memory;
mod mcp;
mod model_client;
mod prompts;
mod settings;
mod protocol;
mod service;
mod sound;
mod tools;
mod wave;

use std::sync::Arc;

use serde_json::Value;
use tauri::{Manager, State};

use ai::{AiService, TauriEventSink};
use controller::Controller;
use model_client::HttpModelClient;
use settings::{default_ai_db_path, default_config_path};

#[tauri::command]
fn get_state(controller: State<'_, Controller>) -> Value {
    controller.get_state()
}

#[tauri::command]
fn vibrate(controller: State<'_, Controller>, level: i64) -> Result<Value, String> {
    controller.vibrate(level)
}

#[tauri::command]
fn stop(controller: State<'_, Controller>) -> Result<Value, String> {
    controller.stop()
}

#[tauri::command]
fn set_mode(controller: State<'_, Controller>, mode: i64) -> Result<Value, String> {
    controller.set_mode(mode)
}

#[tauri::command]
fn set_heat(controller: State<'_, Controller>, on: bool) -> Result<Value, String> {
    controller.set_heat(on)
}

#[tauri::command]
fn reconnect(controller: State<'_, Controller>) -> Value {
    controller.reconnect()
}

#[tauri::command]
fn set_sound(controller: State<'_, Controller>, on: bool) -> Value {
    controller.set_sound(on)
}

#[tauri::command]
fn set_sensitivity(controller: State<'_, Controller>, value: f64) -> f64 {
    controller.set_sensitivity(value)
}

#[tauri::command]
fn start_wave(
    controller: State<'_, Controller>,
    steps: Value,
    loop_flag: bool,
) -> Result<Value, String> {
    controller.start_wave(steps, loop_flag)
}

#[tauri::command]
fn stop_wave(controller: State<'_, Controller>) -> Value {
    controller.stop_wave()
}

#[tauri::command]
fn set_service(
    controller: State<'_, Controller>,
    http_enabled: bool,
    mcp_enabled: bool,
    port: Option<i64>,
    api_key: Option<String>,
) -> Value {
    controller.set_service(http_enabled, mcp_enabled, port, api_key)
}

#[tauri::command]
fn ai_get_state(ai: State<'_, AiService>) -> Result<Value, String> {
    ai.get_state()
}

#[tauri::command]
fn ai_set_main_model(
    ai: State<'_, AiService>,
    base_url: String,
    model: String,
    api_key: String,
) -> Result<Value, String> {
    ai.set_main_model(&base_url, &model, &api_key)
}

#[tauri::command]
fn ai_set_memory_model(
    ai: State<'_, AiService>,
    base_url: String,
    model: String,
    api_key: String,
) -> Result<Value, String> {
    ai.set_memory_model(&base_url, &model, &api_key)
}

#[tauri::command]
fn ai_copy_main_model_to_memory(ai: State<'_, AiService>) -> Result<Value, String> {
    ai.copy_main_model_to_memory()
}

#[tauri::command]
fn ai_set_skill(ai: State<'_, AiService>, skill: String) -> Result<Value, String> {
    ai.set_skill(&skill)
}

#[tauri::command]
fn ai_set_memory_schedule(
    ai: State<'_, AiService>,
    auto_interval_layers: i64,
    auto_ref_layers: i64,
) -> Result<Value, String> {
    ai.set_memory_schedule(auto_interval_layers, auto_ref_layers)
}

#[tauri::command]
fn ai_memory_state(ai: State<'_, AiService>, session_id: i64) -> Result<Value, String> {
    ai.memory_schedule_state(session_id)
}

#[tauri::command]
async fn ai_retry_memory(
    ai: State<'_, AiService>,
    session_id: i64,
    request_id: String,
) -> Result<Value, String> {
    let service = ai.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        service.retry_memory_update(session_id, &request_id)
    })
    .await
    .map_err(|e| format!("重试记忆整理失败：{e}"))?
}

#[tauri::command]
fn ai_skip_memory(ai: State<'_, AiService>, session_id: i64) -> Result<Value, String> {
    ai.skip_pending_memory_update(session_id)
}

#[tauri::command]
fn persona_create(ai: State<'_, AiService>, name: String, content: String) -> Result<Value, String> {
    ai.create_persona(&name, &content)
}

#[tauri::command]
fn persona_update(
    ai: State<'_, AiService>,
    id: i64,
    name: String,
    content: String,
) -> Result<Value, String> {
    ai.update_persona(id, &name, &content)
}

#[tauri::command]
fn persona_delete(ai: State<'_, AiService>, id: i64) -> Result<Value, String> {
    ai.delete_persona(id)
}

#[tauri::command]
fn worldbook_create(
    ai: State<'_, AiService>,
    name: String,
    content: String,
) -> Result<Value, String> {
    ai.create_worldbook(&name, &content)
}

#[tauri::command]
fn worldbook_update(
    ai: State<'_, AiService>,
    id: i64,
    name: String,
    content: String,
) -> Result<Value, String> {
    ai.update_worldbook(id, &name, &content)
}

#[tauri::command]
fn worldbook_delete(ai: State<'_, AiService>, id: i64) -> Result<Value, String> {
    ai.delete_worldbook(id)
}

#[tauri::command]
fn session_create(
    ai: State<'_, AiService>,
    name: Option<String>,
    persona_id: i64,
    worldbook_id: Option<i64>,
) -> Result<Value, String> {
    ai.create_session(name.as_deref(), persona_id, worldbook_id)
}

#[tauri::command]
fn session_rename(ai: State<'_, AiService>, id: i64, name: String) -> Result<Value, String> {
    ai.rename_session(id, &name)
}

#[tauri::command]
fn session_delete(ai: State<'_, AiService>, id: i64) -> Result<Value, String> {
    ai.delete_session(id)
}

#[tauri::command]
fn ai_messages(ai: State<'_, AiService>, session_id: i64) -> Result<Value, String> {
    ai.messages(session_id)
}

#[tauri::command]
async fn ai_send(
    ai: State<'_, AiService>,
    session_id: i64,
    text: String,
    request_id: String,
) -> Result<Value, String> {
    let service = ai.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        service.send_message(session_id, &text, &request_id)
    })
    .await
    .map_err(|e| format!("发送消息失败：{e}"))?
}

#[tauri::command]
async fn ai_regenerate(
    ai: State<'_, AiService>,
    session_id: i64,
    request_id: String,
) -> Result<Value, String> {
    let service = ai.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        service.regenerate_last(session_id, &request_id)
    })
    .await
    .map_err(|e| format!("重新生成失败：{e}"))?
}

#[tauri::command]
fn ai_stop(ai: State<'_, AiService>, session_id: i64) -> Result<Value, String> {
    ai.stop_generation(session_id)
}

#[tauri::command]
async fn ai_update_memory(
    ai: State<'_, AiService>,
    session_id: i64,
    request_id: String,
) -> Result<Value, String> {
    let service = ai.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        service.update_memory_now(session_id, &request_id)
    })
    .await
    .map_err(|e| format!("更新记忆表失败：{e}"))?
}

fn parse_args() -> (Option<String>, Option<String>) {
    let mut address = None;
    let mut name = None;
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--address" => address = it.next(),
            "--name" => name = it.next(),
            _ => {}
        }
    }
    (address, name)
}

fn main() {
    let (address, name) = parse_args();
    let controller = Controller::new(address, name);
    let managed = controller.clone();
    let device: Arc<dyn tools::DeviceControl> = Arc::new(controller.clone());
    let db_path = default_ai_db_path();
    let config_path = default_config_path();
    tauri::Builder::default()
        .manage(managed)
        .setup(move |app| {
            let sink = Arc::new(TauriEventSink::new(app.handle().clone()));
            let model = Arc::new(HttpModelClient::new());
            let ai = AiService::with_deps(db_path, config_path, model, sink, device)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
            app.manage(ai);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            vibrate,
            stop,
            set_mode,
            set_heat,
            reconnect,
            set_sound,
            set_sensitivity,
            start_wave,
            stop_wave,
            set_service,
            ai_get_state,
            ai_set_main_model,
            ai_set_memory_model,
            ai_copy_main_model_to_memory,
            ai_set_skill,
            ai_set_memory_schedule,
            ai_memory_state,
            ai_retry_memory,
            ai_skip_memory,
            persona_create,
            persona_update,
            persona_delete,
            worldbook_create,
            worldbook_update,
            worldbook_delete,
            session_create,
            session_rename,
            session_delete,
            ai_messages,
            ai_send,
            ai_stop,
            ai_regenerate,
            ai_update_memory
        ])
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { .. } = event {
                if let Some(ctrl) = window.try_state::<Controller>() {
                    ctrl.shutdown();
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("启动 TF-ROCK 控制端失败");
}
