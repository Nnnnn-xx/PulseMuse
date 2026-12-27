#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ai;
mod ble;
mod controller;
mod settings;
mod protocol;
mod service;
mod sound;
mod wave;

use serde_json::Value;
use tauri::{Manager, State};

use ai::AiService;
use controller::Controller;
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
    enabled: bool,
    port: Option<i64>,
    api_key: Option<String>,
) -> Value {
    controller.set_service(enabled, port, api_key)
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
    let ai = AiService::new(default_ai_db_path(), default_config_path())
        .expect("初始化 AI 数据失败");
    tauri::Builder::default()
        .manage(managed)
        .manage(ai)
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
            persona_create,
            persona_update,
            persona_delete,
            worldbook_create,
            worldbook_update,
            worldbook_delete,
            session_create,
            session_rename,
            session_delete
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
