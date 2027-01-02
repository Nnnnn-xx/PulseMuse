#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod controller;
mod devices;
mod events;
mod mcp;
mod platform;
mod secret;
mod service;
mod share;
mod share_gate;
mod sound;
mod tunnel;

use std::sync::{Arc, Mutex};

use pulsemuse_core::ai::AiService;
use pulsemuse_core::device::{Device, DiscoveredDevice};
use pulsemuse_core::memory::MemoryWriteMode;
use pulsemuse_core::model_client::{fetch_models, HttpModelClient};
use pulsemuse_core::settings::{data_dir, default_ai_db_path, default_config_path};
use pulsemuse_core::sync::{self, SyncSettings};
use serde_json::{json, Value};
use tauri::window::{Effect, EffectState, EffectsBuilder};
use tauri::{Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

use events::TauriEventSink;
use controller::Controller;

#[derive(Default)]
struct MemoryWindowState {
    session_id: Mutex<Option<i64>>,
}

#[tauri::command]
fn get_state(controller: State<'_, Controller>) -> Value {
    controller.get_state()
}

#[tauri::command]
fn vibrate(controller: State<'_, Controller>, level: i64) -> Result<Value, String> {
    controller.vibrate(level)
}

#[tauri::command]
fn set_levels(
    controller: State<'_, Controller>,
    stretch: i64,
    vibration_a: i64,
    vibration_b: i64,
) -> Result<Value, String> {
    controller.set_levels(stretch, vibration_a, vibration_b)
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
fn set_device_kind(controller: State<'_, Controller>, kind: String) -> Result<Value, String> {
    controller.set_device_kind(kind)
}

#[tauri::command]
fn disconnect(controller: State<'_, Controller>) -> Value {
    controller.disconnect()
}

#[tauri::command]
async fn scan_devices(
    kind: Option<String>,
    timeout_secs: Option<u64>,
) -> Result<Vec<DiscoveredDevice>, String> {
    let kind = kind.unwrap_or_else(|| "tfrock".into());
    let timeout = timeout_secs.unwrap_or(5).clamp(1, 15);
    controller::scan_devices(&kind, timeout).await
}

#[tauri::command]
fn connect_device(
    controller: State<'_, Controller>,
    address: Option<String>,
    name: String,
    kind: String,
) -> Result<Value, String> {
    controller.connect_device(address, name, kind)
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
async fn set_service(
    controller: State<'_, Controller>,
    enabled: bool,
    port: Option<i64>,
    api_key: Option<String>,
    listen: Option<String>,
) -> Result<Value, String> {
    let controller = controller.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        controller.set_service(enabled, port, api_key, listen)
    })
    .await
    .map_err(|e| format!("接口服务操作失败：{e}"))
}

#[tauri::command]
async fn set_share(controller: State<'_, Controller>, enabled: bool) -> Result<Value, String> {
    let controller = controller.inner().clone();
    tauri::async_runtime::spawn_blocking(move || controller.set_share(enabled))
        .await
        .map_err(|e| format!("分享操作失败：{e}"))
}

#[tauri::command]
async fn retry_share(controller: State<'_, Controller>) -> Result<Value, String> {
    let controller = controller.inner().clone();
    tauri::async_runtime::spawn_blocking(move || controller.retry_share())
        .await
        .map_err(|e| format!("分享操作失败：{e}"))
}

#[tauri::command]
fn open_share_login(controller: State<'_, Controller>) -> Result<(), String> {
    controller.open_share_login()
}

#[tauri::command]
fn open_share_help(controller: State<'_, Controller>) -> Result<(), String> {
    controller.open_share_help()
}

#[tauri::command]
fn disconnect_guest(controller: State<'_, Controller>) -> Value {
    controller.disconnect_guest()
}

#[tauri::command]
fn ai_get_state(ai: State<'_, AiService>) -> Result<Value, String> {
    ai.get_state()
}

#[tauri::command]
fn ai_provider_save(
    ai: State<'_, AiService>,
    id: Option<i64>,
    name: String,
    base_url: String,
    api_key: String,
    models: Vec<String>,
) -> Result<Value, String> {
    ai.save_provider_with_models(id, &name, &base_url, &api_key, &models)
}

#[tauri::command]
fn ai_provider_delete(ai: State<'_, AiService>, id: i64) -> Result<Value, String> {
    ai.delete_provider(id)
}

#[tauri::command]
async fn ai_fetch_models(base_url: String, api_key: String) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || fetch_models(&base_url, &api_key))
        .await
        .map_err(|e| format!("获取模型列表失败：{e}"))?
}

#[tauri::command]
fn ai_model_remove(ai: State<'_, AiService>, id: i64) -> Result<Value, String> {
    ai.remove_model(id)
}

#[tauri::command]
fn ai_set_roles(ai: State<'_, AiService>, roles: Value) -> Result<Value, String> {
    ai.set_roles(&roles)
}

#[tauri::command]
fn ai_set_shared_skill(ai: State<'_, AiService>, skill: String) -> Result<Value, String> {
    ai.set_shared_skill(&skill)
}

#[tauri::command]
fn ai_set_skill(ai: State<'_, AiService>, kind: String, skill: String) -> Result<Value, String> {
    ai.set_device_skill(&kind, &skill)
}

#[tauri::command]
fn ai_reset_shared_skill(ai: State<'_, AiService>) -> Result<Value, String> {
    ai.reset_shared_skill()
}

#[tauri::command]
fn ai_reset_skill(ai: State<'_, AiService>, kind: String) -> Result<Value, String> {
    ai.reset_device_skill(&kind)
}

#[tauri::command]
fn ai_set_system_prompt(
    ai: State<'_, AiService>,
    system_prompt: String,
) -> Result<Value, String> {
    ai.set_system_prompt(&system_prompt)
}

#[tauri::command]
fn ai_reset_system_prompt(ai: State<'_, AiService>) -> Result<Value, String> {
    ai.reset_system_prompt()
}

#[tauri::command]
fn ai_set_control_limits(
    ai: State<'_, AiService>,
    min_level: i64,
    min_seconds: f64,
    heartbeat_level: i64,
) -> Result<Value, String> {
    ai.set_control_limits(min_level, min_seconds, heartbeat_level)
}

#[tauri::command]
fn ai_set_theme(
    app: tauri::AppHandle,
    ai: State<'_, AiService>,
    theme: String,
) -> Result<Value, String> {
    let state = ai.set_theme(&theme)?;
    let _ = app.emit("theme_changed", &theme);
    Ok(state)
}

#[tauri::command]
fn ai_get_theme(ai: State<'_, AiService>) -> String {
    ai.get_theme()
}

#[tauri::command]
fn ai_set_accent(
    app: tauri::AppHandle,
    ai: State<'_, AiService>,
    accent: String,
) -> Result<Value, String> {
    let state = ai.set_accent(&accent)?;
    let _ = app.emit("accent_changed", &accent);
    Ok(state)
}

#[tauri::command]
fn ai_get_accent(ai: State<'_, AiService>) -> String {
    ai.get_accent()
}

#[tauri::command]
fn show_main_window(app: tauri::AppHandle) -> bool {
    let Some(window) = app.get_webview_window("main") else {
        return false;
    };
    let _ = window.show();
    let _ = window.set_focus();
    true
}

#[tauri::command]
fn window_set_backdrop(window: tauri::WebviewWindow, dark: bool) -> bool {
    #[cfg(target_os = "windows")]
    {
        let effects = EffectsBuilder::new()
            .effect(if dark { Effect::MicaDark } else { Effect::MicaLight })
            .state(EffectState::Active)
            .build();
        return window.set_effects(effects).is_ok();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, dark);
        false
    }
}

#[tauri::command]
fn ai_set_reasoning_effort(ai: State<'_, AiService>, effort: String) -> Result<Value, String> {
    ai.set_reasoning_effort(&effort)
}

#[tauri::command]
fn user_card_create(
    ai: State<'_, AiService>,
    name: String,
    content: String,
) -> Result<Value, String> {
    ai.create_user_card(&name, &content)
}

#[tauri::command]
fn user_card_update(
    ai: State<'_, AiService>,
    id: i64,
    name: String,
    content: String,
) -> Result<Value, String> {
    ai.update_user_card(id, &name, &content)
}

#[tauri::command]
fn user_card_delete(ai: State<'_, AiService>, id: i64) -> Result<Value, String> {
    ai.delete_user_card(id)
}

#[tauri::command]
async fn ai_assist_write(
    ai: State<'_, AiService>,
    kind: String,
    name: String,
    content: String,
    request: String,
) -> Result<Value, String> {
    let service = ai.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        service.assist_write(&kind, &name, &content, &request)
    })
    .await
    .map_err(|e| format!("AI 辅助写作失败：{e}"))?
}

#[tauri::command]
fn ai_set_context_budget(ai: State<'_, AiService>, budget: i64) -> Result<Value, String> {
    ai.set_context_budget(budget)
}

#[tauri::command]
fn ai_context_usage(
    ai: State<'_, AiService>,
    session_id: i64,
    pending_input: Option<String>,
) -> Result<Value, String> {
    ai.context_usage(session_id, pending_input.as_deref())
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
fn persona_create(
    ai: State<'_, AiService>,
    name: String,
    content: String,
    opening: String,
) -> Result<Value, String> {
    ai.create_persona_with_opening(&name, &content, &opening)
}

#[tauri::command]
fn persona_update(
    ai: State<'_, AiService>,
    id: i64,
    name: String,
    content: String,
    opening: String,
) -> Result<Value, String> {
    ai.update_persona_with_opening(id, &name, &content, &opening)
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
    user_card_id: Option<i64>,
) -> Result<Value, String> {
    ai.create_session(name.as_deref(), persona_id, worldbook_id, user_card_id)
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


fn require_session(ai: &AiService, session_id: i64) -> Result<(), String> {
    let state = ai.get_state()?;
    let exists = state["sessions"]
        .as_array()
        .map(|sessions| {
            sessions
                .iter()
                .any(|session| session["id"].as_i64() == Some(session_id))
        })
        .unwrap_or(false);
    if exists {
        Ok(())
    } else {
        Err("会话不存在".into())
    }
}

#[tauri::command]
async fn memory_open_window(
    app: tauri::AppHandle,
    state: State<'_, MemoryWindowState>,
    ai: State<'_, AiService>,
    session_id: i64,
) -> Result<Value, String> {
    require_session(&ai, session_id)?;
    *state.session_id.lock().unwrap() = Some(session_id);
    if let Some(window) = app.get_webview_window("memory") {
        window
            .emit("memory_session_changed", json!({ "session_id": session_id }))
            .map_err(|e| format!("通知记忆表窗口失败：{e}"))?;
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(json!({ "ok": true, "session_id": session_id, "reused": true }));
    }
    let url = format!("memory.html?session_id={session_id}");
    let script = format!("window.__TFROCK_MEMORY_SESSION_ID__ = {session_id};");
    let mut builder = WebviewWindowBuilder::new(&app, "memory", WebviewUrl::App(url.into()))
        .title("记忆表 · PulseMuse")
        .inner_size(1400.0, 900.0)
        .min_inner_size(1080.0, 680.0)
        .resizable(true)
        .center()
        .transparent(true)
        .initialization_script(&script);
    #[cfg(target_os = "windows")]
    {
        builder = builder.effects(
            EffectsBuilder::new()
                .effect(Effect::Mica)
                .state(EffectState::Active)
                .build(),
        );
    }
    builder
        .build()
        .map_err(|e| format!("打开记忆表窗口失败：{e}"))?;
    Ok(json!({ "ok": true, "session_id": session_id, "reused": false }))
}

#[tauri::command]
fn memory_current_session(state: State<'_, MemoryWindowState>) -> Option<i64> {
    *state.session_id.lock().unwrap()
}

#[tauri::command]
fn memory_list_tables(ai: State<'_, AiService>, session_id: i64) -> Result<Value, String> {
    ai.memory_list_tables(session_id)
}

#[tauri::command]
fn memory_reorder_tables(
    ai: State<'_, AiService>,
    order: Vec<String>,
) -> Result<Value, String> {
    ai.set_memory_table_order(&order)
}

#[tauri::command]
fn memory_describe_table(
    ai: State<'_, AiService>,
    session_id: i64,
    table_id: String,
) -> Result<Value, String> {
    ai.memory_describe_table(session_id, &table_id)
}

#[tauri::command]
fn memory_table_rows(
    ai: State<'_, AiService>,
    session_id: i64,
    table_id: String,
) -> Result<Value, String> {
    ai.memory_table_rows(session_id, &table_id)
}

#[tauri::command]
fn memory_upsert_rows(
    app: tauri::AppHandle,
    ai: State<'_, AiService>,
    session_id: i64,
    table_id: String,
    rows: Vec<Value>,
) -> Result<Value, String> {
    let value = ai.memory_upsert_rows(session_id, &table_id, &rows, MemoryWriteMode::User)?;
    let _ = app.emit("memory_tables_changed", json!({ "session_id": session_id }));
    Ok(value)
}

#[tauri::command]
fn memory_insert_rows(
    app: tauri::AppHandle,
    ai: State<'_, AiService>,
    session_id: i64,
    table_id: String,
    rows: Vec<Value>,
) -> Result<Value, String> {
    let value = ai.memory_insert_rows(session_id, &table_id, &rows, MemoryWriteMode::User)?;
    let _ = app.emit("memory_tables_changed", json!({ "session_id": session_id }));
    Ok(value)
}

#[tauri::command]
fn memory_delete_rows(
    app: tauri::AppHandle,
    ai: State<'_, AiService>,
    session_id: i64,
    table_id: String,
    row_ids: Vec<i64>,
) -> Result<Value, String> {
    let value = ai.memory_delete_rows(session_id, &table_id, &row_ids, MemoryWriteMode::User)?;
    let _ = app.emit("memory_tables_changed", json!({ "session_id": session_id }));
    Ok(value)
}

#[tauri::command]
fn memory_set_injection_mode(
    app: tauri::AppHandle,
    ai: State<'_, AiService>,
    session_id: i64,
    table_id: String,
    mode: String,
) -> Result<Value, String> {
    let value = ai.memory_set_injection_mode(session_id, &table_id, &mode)?;
    let _ = app.emit("memory_tables_changed", json!({ "session_id": session_id }));
    Ok(value)
}

#[tauri::command]
fn memory_injection_mode(
    ai: State<'_, AiService>,
    session_id: i64,
    table_id: String,
) -> Result<Value, String> {
    ai.memory_injection_mode(session_id, &table_id)
}

#[tauri::command]
async fn ai_apply_pending_controls(
    ai: State<'_, AiService>,
    session_id: i64,
    request_id: String,
) -> Result<Value, String> {
    let service = ai.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        service.apply_pending_controls(session_id, &request_id)
    })
    .await
    .map_err(|e| format!("执行 AI 设备控制失败：{e}"))?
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

#[tauri::command]
fn sync_get_settings() -> Result<Value, String> {
    serde_json::to_value(sync::read_sync_settings(&default_config_path()))
        .map_err(|e| format!("读取同步设置失败：{e}"))
}

#[tauri::command]
fn sync_save_settings(settings: SyncSettings) -> Result<(), String> {
    sync::write_sync_settings(&default_config_path(), &settings)
}

#[tauri::command]
async fn sync_test_connection(
    url: String,
    username: String,
    app_password: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        sync::test_connection(&url, &username, &app_password)
    })
    .await
    .map_err(|e| format!("测试 WebDAV 连接失败：{e}"))?
}

#[tauri::command]
fn sync_get_password() -> bool {
    !secret::load_sync_password(&default_config_path()).is_empty()
}

#[tauri::command]
fn sync_set_password(password: String) -> Result<(), String> {
    secret::save_sync_password(&default_config_path(), &password)
}

fn sync_report_json(report: sync::SyncReport) -> Value {
    json!({
        "message": report.message(),
        "pushed": report.pushed,
        "pulled": report.pulled,
        "conflicts": report.conflicts,
        "deleted_local": report.deleted_local,
        "deleted_remote": report.deleted_remote,
    })
}

async fn run_sync_command(
    sync_password: Option<String>,
    mode: sync::SyncMode,
) -> Result<Value, String> {
    let password = sync_password
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| secret::load_sync_password(&default_config_path()));
    if password.trim().is_empty() {
        return Err("请先设置同步密码".into());
    }
    let report = tauri::async_runtime::spawn_blocking(move || match mode {
        sync::SyncMode::Merge => sync::sync_now(&data_dir(), &password),
        sync::SyncMode::Upload => sync::sync_upload(&data_dir(), &password),
        sync::SyncMode::Download => sync::sync_download(&data_dir(), &password),
    })
    .await
    .map_err(|e| format!("同步失败：{e}"))??;
    Ok(sync_report_json(report))
}

#[tauri::command]
async fn sync_now(sync_password: Option<String>) -> Result<Value, String> {
    run_sync_command(sync_password, sync::SyncMode::Merge).await
}

#[tauri::command]
async fn sync_upload(sync_password: Option<String>) -> Result<Value, String> {
    run_sync_command(sync_password, sync::SyncMode::Upload).await
}

#[tauri::command]
async fn sync_download(sync_password: Option<String>) -> Result<Value, String> {
    run_sync_command(sync_password, sync::SyncMode::Download).await
}

/// 仅关闭主窗口才停止控制器（BLE 工作线程、声音与接口服务）；记忆表窗口关闭不影响主窗口与服务。
fn should_shutdown_on_window_close(label: &str) -> bool {
    label == "main"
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
    secret::register();
    let (address, name) = parse_args();
    let controller = Controller::new(address, name);
    let managed = controller.clone();
    let device: Arc<dyn Device> = Arc::new(controller.clone());
    let db_path = default_ai_db_path();
    let config_path = default_config_path();
    tauri::Builder::default()
        .manage(managed)
        .manage(MemoryWindowState::default())
        .setup(move |app| {
            let sink = Arc::new(TauriEventSink::new(app.handle().clone()));
            let model = Arc::new(HttpModelClient::new());
            let ai = AiService::with_deps(db_path, config_path, model, sink, device)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
            app.manage(ai);
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                // 兜底：若前端未能在启动后显示窗口，避免窗口一直隐藏。
                std::thread::sleep(std::time::Duration::from_secs(4));
                if let Some(window) = handle.get_webview_window("main") {
                    if !window.is_visible().unwrap_or(true) {
                        let _ = window.show();
                    }
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            vibrate,
            set_levels,
            stop,
            set_mode,
            set_heat,
            reconnect,
            disconnect,
            set_device_kind,
            scan_devices,
            connect_device,
            set_sound,
            set_sensitivity,
            start_wave,
            stop_wave,
            set_service,
            set_share,
            retry_share,
            open_share_login,
            open_share_help,
            disconnect_guest,
            ai_get_state,
            ai_provider_save,
            ai_provider_delete,
            ai_fetch_models,
            ai_model_remove,
            ai_set_roles,
            ai_set_shared_skill,
            ai_set_skill,
            ai_reset_shared_skill,
            ai_reset_skill,
            ai_set_system_prompt,
            ai_reset_system_prompt,
            ai_set_control_limits,
            ai_set_theme,
            ai_get_theme,
            ai_set_accent,
            ai_get_accent,
            window_set_backdrop,
            show_main_window,
            ai_set_reasoning_effort,
            user_card_create,
            user_card_update,
            user_card_delete,
            ai_assist_write,
            ai_set_context_budget,
            ai_context_usage,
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
            ai_apply_pending_controls,
            memory_open_window,
            memory_current_session,
            memory_list_tables,
            memory_reorder_tables,
            memory_describe_table,
            memory_table_rows,
            memory_upsert_rows,
            memory_insert_rows,
            memory_delete_rows,
            memory_set_injection_mode,
            memory_injection_mode,
            ai_update_memory,
            sync_get_settings,
            sync_save_settings,
            sync_test_connection,
            sync_get_password,
            sync_set_password,
            sync_now,
            sync_upload,
            sync_download
        ])
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if should_shutdown_on_window_close(window.label()) {
                    if let Some(ctrl) = window.try_state::<Controller>() {
                        api.prevent_close();
                        let _ = window.hide();
                        let ctrl = ctrl.inner().clone();
                        let window = window.clone();
                        std::thread::spawn(move || {
                            ctrl.shutdown();
                            let _ = window.destroy();
                        });
                    }
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("启动 PulseMuse 失败");
}

#[cfg(test)]
mod tests {
    use super::should_shutdown_on_window_close;

    #[test]
    fn only_main_window_close_shuts_down_controller() {
        assert!(should_shutdown_on_window_close("main"));
        assert!(!should_shutdown_on_window_close("memory"));
        assert!(!should_shutdown_on_window_close("other"));
    }
}
