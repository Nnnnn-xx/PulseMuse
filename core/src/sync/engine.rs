//! 双向同步引擎：以同步项/卡片为单位做三方合并（本地 / 远端 / 上次同步基线），
//! 支持冲突副本、删除标记与删除传播。远端文件全部解密成功后才允许写入。

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::cards::{self, CardKind, CardRecord};
use crate::config;
use crate::settings::{load_config, update_config};
use crate::sync::crypto;
use crate::sync::session;
use crate::sync::webdav::WebDav;
use crate::sync::{SyncItems, SyncResult, SyncSettings};
use crate::util::now_ts;

pub const ITEM_SKILL: &str = "skill";
pub const ITEM_SYSTEM_PROMPT: &str = "system_prompt";
pub const ITEM_MODEL_CONFIG: &str = "model_config";
const ITEM_SESSION: &str = "session";
const STATE_VERSION: u32 = 1;

/// 一次同步的详细结果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncReport {
    pub pushed: Vec<String>,
    pub pulled: Vec<String>,
    pub conflicts: Vec<String>,
    pub deleted_local: Vec<String>,
    pub deleted_remote: Vec<String>,
    pub note: Option<String>,
}

impl SyncReport {
    pub fn message(&self) -> String {
        if let Some(note) = &self.note {
            return note.clone();
        }
        if self.pushed.is_empty()
            && self.pulled.is_empty()
            && self.conflicts.is_empty()
            && self.deleted_local.is_empty()
            && self.deleted_remote.is_empty()
        {
            return "已是最新，无需同步".to_string();
        }
        let mut parts = Vec::new();
        if !self.pushed.is_empty() {
            parts.push(format!("上传 {} 项", self.pushed.len()));
        }
        if !self.pulled.is_empty() {
            parts.push(format!("下载 {} 项", self.pulled.len()));
        }
        if !self.deleted_local.is_empty() {
            parts.push(format!("本地删除 {} 项", self.deleted_local.len()));
        }
        if !self.deleted_remote.is_empty() {
            parts.push(format!("远端删除 {} 项", self.deleted_remote.len()));
        }
        if !self.conflicts.is_empty() {
            parts.push(format!("冲突 {} 项（已保留副本）", self.conflicts.len()));
        }
        format!("同步完成：{}", parts.join("，"))
    }

    pub fn into_result(self) -> SyncResult {
        let message = self.message();
        SyncResult {
            pushed: self.pushed,
            pulled: self.pulled,
            conflicts: self.conflicts,
            deleted_local: self.deleted_local,
            deleted_remote: self.deleted_remote,
            message,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct SyncPayload {
    version: u32,
    item: String,
    updated_at: i64,
    deleted: bool,
    #[serde(default)]
    content: Option<Value>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct SyncState {
    #[serde(default = "state_version")]
    version: u32,
    #[serde(default)]
    url: String,
    #[serde(default)]
    username: String,
    #[serde(default)]
    items: BTreeMap<String, ItemState>,
}

fn state_version() -> u32 {
    STATE_VERSION
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct ItemState {
    #[serde(default)]
    base: Option<Value>,
}

enum MergeAction {
    None,
    Push(Option<Value>),
    Pull(Option<Value>),
    ConflictKeepLocal {
        local: Option<Value>,
        conflict: Option<Value>,
        reason: &'static str,
    },
    ConflictKeepRemote {
        remote: Option<Value>,
        conflict: Option<Value>,
        reason: &'static str,
    },
}

/// 远端文件状态：缺失文件与删除标记必须区分，缺失不能当作删除传播。
enum RemoteEntry {
    Missing,
    Tombstone,
    Present(Value),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncMode {
    Merge,
    Upload,
    Download,
}

fn action_for(
    mode: SyncMode,
    local: Option<Value>,
    remote: RemoteEntry,
    base: Option<Value>,
    key: &dyn Fn(&Value) -> Value,
) -> MergeAction {
    match mode {
        SyncMode::Merge => merge_action(local, remote, base, key),
        SyncMode::Upload => match (local, remote) {
            (Some(value), _) => MergeAction::Push(Some(value)),
            (None, RemoteEntry::Missing) => MergeAction::None,
            (None, _) => MergeAction::Push(None),
        },
        SyncMode::Download => match remote {
            RemoteEntry::Missing => MergeAction::None,
            RemoteEntry::Tombstone => MergeAction::Pull(None),
            RemoteEntry::Present(value) => MergeAction::Pull(Some(value)),
        },
    }
}

fn merge_action(
    local: Option<Value>,
    remote: RemoteEntry,
    base: Option<Value>,
    key: &dyn Fn(&Value) -> Value,
) -> MergeAction {
    match remote {
        RemoteEntry::Missing => {
            if local.is_none() && base.is_none() {
                MergeAction::None
            } else {
                MergeAction::Push(local)
            }
        }
        RemoteEntry::Tombstone => decide_merge_by(local, None, base, key),
        RemoteEntry::Present(value) => decide_merge_by(local, Some(value), base, key),
    }
}

fn decide_merge_by(
    local: Option<Value>,
    remote: Option<Value>,
    base: Option<Value>,
    key: &dyn Fn(&Value) -> Value,
) -> MergeAction {
    let local_key = local.as_ref().map(key);
    let remote_key = remote.as_ref().map(key);
    let base_key = base.as_ref().map(key);
    if local_key == remote_key {
        return MergeAction::None;
    }
    let local_changed = local_key != base_key;
    let remote_changed = remote_key != base_key;
    if !local_changed && !remote_changed {
        return MergeAction::None;
    }
    if local_changed && !remote_changed {
        return MergeAction::Push(local);
    }
    if !local_changed && remote_changed {
        return MergeAction::Pull(remote);
    }
    match (local, remote) {
        (None, None) => MergeAction::None,
        (None, Some(remote)) => MergeAction::ConflictKeepRemote {
            remote: Some(remote.clone()),
            conflict: Some(remote),
            reason: "delete_vs_modify",
        },
        (Some(local), None) => MergeAction::ConflictKeepLocal {
            local: Some(local.clone()),
            conflict: Some(local),
            reason: "delete_vs_modify",
        },
        (Some(local), Some(remote)) => MergeAction::ConflictKeepLocal {
            local: Some(local),
            conflict: Some(remote),
            reason: "both_modified",
        },
    }
}

fn item_file(item: &str) -> String {
    format!("{item}.enc")
}

fn decode_payload(
    password: &str,
    bytes: &[u8],
    expected_item: &str,
) -> Result<SyncPayload, String> {
    let value = crypto::decrypt_json(password, bytes)?;
    let payload: SyncPayload =
        serde_json::from_value(value).map_err(|_| "同步文件内容无效".to_string())?;
    if payload.version != crypto::SYNC_VERSION {
        return Err(format!("不支持的同步文件版本：{}", payload.version));
    }
    if payload.item != expected_item {
        return Err("同步文件类型不匹配".to_string());
    }
    Ok(payload)
}

fn push_payload(
    path: &str,
    item: &str,
    content: Option<&Value>,
    client: &dyn WebDav,
    password: &str,
) -> Result<(), String> {
    let payload = SyncPayload {
        version: crypto::SYNC_VERSION,
        item: item.to_string(),
        updated_at: now_ts(),
        deleted: content.is_none(),
        content: content.cloned(),
    };
    let value = serde_json::to_value(&payload).map_err(|e| format!("序列化同步数据失败：{e}"))?;
    let bytes = crypto::encrypt_json(password, &value)?;
    client.put(path, &bytes)
}

fn enabled_items(settings: &SyncSettings) -> Vec<&'static str> {
    let SyncItems {
        skill,
        system_prompt,
        model_config,
        ..
    } = settings.items;
    let mut items = Vec::new();
    if skill {
        items.push(ITEM_SKILL);
    }
    if system_prompt {
        items.push(ITEM_SYSTEM_PROMPT);
    }
    if model_config {
        items.push(ITEM_MODEL_CONFIG);
    }
    items
}

fn enabled_card_kinds(settings: &SyncSettings) -> Vec<CardKind> {
    let mut kinds = Vec::new();
    if settings.items.personas {
        kinds.push(CardKind::Persona);
    }
    if settings.items.worldbooks {
        kinds.push(CardKind::Worldbook);
    }
    if settings.items.user_cards {
        kinds.push(CardKind::UserCard);
    }
    kinds
}

fn load_state(path: &Path) -> SyncState {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn save_state(path: &Path, state: &SyncState) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("创建同步状态目录失败：{e}"))?;
        }
    }
    let text =
        serde_json::to_string_pretty(state).map_err(|e| format!("序列化同步状态失败：{e}"))?;
    fs::write(path, text).map_err(|e| format!("写入同步状态失败：{e}"))
}

fn empty_model_registry_value() -> Value {
    json!({
        "providers": [],
        "models": [],
        "roles": {
            "chat": { "model_id": null, "reasoning_effort": "low" },
            "memory": { "model_id": null, "reasoning_effort": "none" },
            "assist": { "model_id": null, "reasoning_effort": "low" },
        }
    })
}

fn local_model_config(config_path: &Path) -> Option<Value> {
    let value = config::model_registry_sync_value(config_path).ok()?;
    let providers = value
        .get("providers")
        .and_then(Value::as_array)
        .map(|items| items.len())
        .unwrap_or(0);
    let models = value
        .get("models")
        .and_then(Value::as_array)
        .map(|items| items.len())
        .unwrap_or(0);
    let has_role_model = ["chat", "memory", "assist"].iter().any(|role| {
        value
            .pointer(&format!("/roles/{role}/model_id"))
            .and_then(Value::as_i64)
            .is_some()
    });
    if providers == 0 && models == 0 && !has_role_model {
        None
    } else {
        Some(value)
    }
}

fn apply_model_config(config_path: &Path, content: Option<&Value>) -> Result<(), String> {
    match content {
        Some(value) => config::write_model_registry_value(config_path, value),
        None => config::write_model_registry_value(config_path, &empty_model_registry_value()),
    }
}

fn local_content(item: &str, config_path: &Path) -> Option<Value> {
    let cfg = load_config(config_path);
    match item {
        ITEM_SKILL => {
            let shared = cfg
                .pointer("/ai/shared_skill")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            let skill = cfg
                .pointer("/ai/skill")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            let device_skills: serde_json::Map<String, Value> = cfg
                .pointer("/ai/device_skills")
                .and_then(Value::as_object)
                .map(|map| {
                    map.iter()
                        .filter(|(kind, _)| kind.as_str() != "tfrock")
                        .filter_map(|(kind, value)| {
                            let text = value.as_str()?.trim();
                            Some((kind.clone(), json!(text)))
                        })
                        .collect()
                })
                .unwrap_or_default();
            if shared.is_empty() && skill.is_empty() && device_skills.is_empty() {
                None
            } else {
                let mut content = json!({ "shared_skill": shared, "skill": skill });
                if !device_skills.is_empty() {
                    content["device_skills"] = Value::Object(device_skills);
                }
                Some(content)
            }
        }
        ITEM_SYSTEM_PROMPT => {
            let prompt = cfg
                .pointer("/ai/system_prompt")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if prompt.is_empty() {
                None
            } else {
                Some(json!({ "system_prompt": prompt }))
            }
        }
        ITEM_MODEL_CONFIG => local_model_config(config_path),
        _ => None,
    }
}

fn apply_local(item: &str, content: Option<&Value>, config_path: &Path) -> Result<(), String> {
    match item {
        ITEM_SKILL => {
            let shared = content
                .and_then(|value| value.get("shared_skill"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let skill = content
                .and_then(|value| value.get("skill"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let mut patch = json!({ "ai": { "shared_skill": shared, "skill": skill } });
            if let Some(device_skills) = content
                .and_then(|value| value.get("device_skills"))
                .and_then(Value::as_object)
            {
                let cleaned: serde_json::Map<String, Value> = device_skills
                    .iter()
                    .filter(|(kind, _)| kind.as_str() != "tfrock")
                    .filter_map(|(kind, value)| {
                        let text = value.as_str()?;
                        Some((kind.clone(), json!(text.trim())))
                    })
                    .collect();
                patch["ai"]["device_skills"] = Value::Object(cleaned);
            }
            update_config(config_path, &patch)
        }
        ITEM_SYSTEM_PROMPT => {
            let prompt = content
                .and_then(|value| value.get("system_prompt"))
                .and_then(Value::as_str)
                .unwrap_or("");
            update_config(config_path, &json!({ "ai": { "system_prompt": prompt } }))
        }
        ITEM_MODEL_CONFIG => apply_model_config(config_path, content),
        _ => Ok(()),
    }
}

fn push_item(
    item: &str,
    content: Option<&Value>,
    client: &dyn WebDav,
    password: &str,
) -> Result<(), String> {
    push_payload(&item_file(item), item, content, client, password)
}

fn write_conflict_copy(
    data_dir: &Path,
    item: &str,
    reason: &str,
    content: Option<&Value>,
    client: &dyn WebDav,
    password: &str,
) -> Result<(), String> {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    let mut safe_content = content.cloned();
    if item == ITEM_MODEL_CONFIG {
        if let Some(providers) = safe_content
            .as_mut()
            .and_then(|value| value.get_mut("providers"))
            .and_then(Value::as_array_mut)
        {
            for provider in providers {
                if let Some(object) = provider.as_object_mut() {
                    object.insert("api_key".into(), json!(""));
                }
            }
        }
    }
    let copy = json!({
        "item": item,
        "created_at": now_ts(),
        "reason": reason,
        "content": safe_content,
    });
    let dir = data_dir.join("sync_conflicts");
    fs::create_dir_all(&dir).map_err(|e| format!("创建冲突副本目录失败：{e}"))?;
    let filename = format!("{item}-{millis}.json");
    let text =
        serde_json::to_string_pretty(&copy).map_err(|e| format!("序列化冲突副本失败：{e}"))?;
    fs::write(dir.join(&filename), text).map_err(|e| format!("写入冲突副本失败：{e}"))?;

    client.mkcol("conflicts")?;
    let payload = SyncPayload {
        version: crypto::SYNC_VERSION,
        item: format!("conflict:{item}"),
        updated_at: now_ts(),
        deleted: false,
        content: Some(copy),
    };
    let value = serde_json::to_value(&payload).map_err(|e| format!("序列化冲突副本失败：{e}"))?;
    let bytes = crypto::encrypt_json(password, &value)?;
    client.put(&format!("conflicts/{item}-{millis}.enc"), &bytes)
}

fn sync_item(
    item: &str,
    local: Option<Value>,
    remote_payload: Option<&SyncPayload>,
    base: Option<Value>,
    mode: SyncMode,
    data_dir: &Path,
    config_path: &Path,
    password: &str,
    client: &dyn WebDav,
    report: &mut SyncReport,
) -> Result<Option<Value>, String> {
    let remote_entry = match remote_payload {
        None => RemoteEntry::Missing,
        Some(payload) if payload.deleted => RemoteEntry::Tombstone,
        Some(payload) => match payload.content.clone() {
            Some(value) => RemoteEntry::Present(value),
            None => RemoteEntry::Tombstone,
        },
    };
    let action = action_for(mode, local.clone(), remote_entry, base, &|value| value.clone());
    match action {
        MergeAction::None => Ok(local),
        MergeAction::Push(content) => {
            push_item(item, content.as_ref(), client, password)?;
            if content.is_some() {
                report.pushed.push(item.to_string());
            } else {
                report.deleted_remote.push(item.to_string());
            }
            Ok(content)
        }
        MergeAction::Pull(content) => {
            apply_local(item, content.as_ref(), config_path)?;
            if content.is_some() {
                report.pulled.push(item.to_string());
            } else {
                report.deleted_local.push(item.to_string());
            }
            Ok(content)
        }
        MergeAction::ConflictKeepLocal {
            local,
            conflict,
            reason,
        } => {
            write_conflict_copy(
                data_dir,
                item,
                reason,
                conflict.as_ref(),
                client,
                password,
            )?;
            push_item(item, local.as_ref(), client, password)?;
            report.conflicts.push(item.to_string());
            report.pushed.push(item.to_string());
            Ok(local)
        }
        MergeAction::ConflictKeepRemote {
            remote,
            conflict,
            reason,
        } => {
            write_conflict_copy(
                data_dir,
                item,
                reason,
                conflict.as_ref(),
                client,
                password,
            )?;
            apply_local(item, remote.as_ref(), config_path)?;
            report.conflicts.push(item.to_string());
            report.pulled.push(item.to_string());
            Ok(remote)
        }
    }
}

fn card_to_value(record: &CardRecord) -> Value {
    json!({
        "sync_id": record.sync_id,
        "name": record.name,
        "content": record.content,
        "opening": record.opening,
        "created_at": record.created_at,
        "updated_at": record.updated_at,
    })
}

/// 卡片合并只比较内容字段；各设备独立生成内置人设时时间戳不同，不应视为冲突。
fn card_content_key(value: &Value) -> Value {
    json!({
        "sync_id": value.get("sync_id"),
        "name": value.get("name"),
        "content": value.get("content"),
        "opening": value.get("opening"),
    })
}

fn value_to_card(value: &Value) -> Result<CardRecord, String> {
    let sync_id = value
        .get("sync_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if sync_id.is_empty() {
        return Err("同步卡片缺少 sync_id".to_string());
    }
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let content = value
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or("");
    let opening = value
        .get("opening")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let created_at = value
        .get("created_at")
        .and_then(Value::as_i64)
        .unwrap_or_else(now_ts);
    let updated_at = value
        .get("updated_at")
        .and_then(Value::as_i64)
        .unwrap_or(created_at);
    if name.is_empty() || content.trim().is_empty() {
        return Err("同步卡片名称或内容为空".to_string());
    }
    Ok(CardRecord {
        sync_id: sync_id.to_string(),
        name: name.to_string(),
        content: content.to_string(),
        opening: opening.to_string(),
        created_at,
        updated_at,
    })
}

fn push_card(
    kind: CardKind,
    sync_id: &str,
    content: Option<&Value>,
    client: &dyn WebDav,
    password: &str,
) -> Result<(), String> {
    let path = format!("{}/{}.enc", kind.sync_dir(), sync_id);
    push_payload(&path, kind.sync_item_name(), content, client, password)
}

fn apply_card_action(
    conn: &Connection,
    kind: CardKind,
    sync_id: &str,
    action: MergeAction,
    local: Option<&Value>,
    client: &dyn WebDav,
    password: &str,
    report: &mut SyncReport,
) -> Result<Option<Value>, String> {
    let item_name = kind.sync_item_name().to_string();
    match action {
        MergeAction::None => Ok(local.cloned()),
        MergeAction::Push(content) => {
            push_card(kind, sync_id, content.as_ref(), client, password)?;
            if content.is_some() {
                report.pushed.push(item_name);
            } else {
                report.deleted_remote.push(item_name);
            }
            Ok(content)
        }
        MergeAction::Pull(content) => match content {
            Some(value) => {
                let record = value_to_card(&value)?;
                if record.sync_id != sync_id {
                    return Err("同步卡片标识不匹配".to_string());
                }
                cards::upsert_card_from_sync(conn, kind, &record)?;
                report.pulled.push(item_name);
                Ok(Some(value))
            }
            None => {
                let deleted = cards::delete_card_by_sync_id(conn, kind, sync_id)?;
                if deleted {
                    report.deleted_local.push(item_name);
                    Ok(None)
                } else if let Some(local_value) = local {
                    // 卡片仍被会话引用：保留本地卡片并重新上传，避免破坏会话。
                    push_card(kind, sync_id, Some(local_value), client, password)?;
                    report.conflicts.push(item_name);
                    report.pushed.push(kind.sync_item_name().to_string());
                    Ok(Some(local_value.clone()))
                } else {
                    Ok(None)
                }
            }
        },
        MergeAction::ConflictKeepLocal {
            local: local_content,
            conflict,
            reason: _,
        } => {
            if let Some(conflict_value) = conflict.as_ref() {
                let record = value_to_card(conflict_value)?;
                let copy = cards::create_conflict_copy(conn, kind, &record)?;
                push_card(kind, &copy.sync_id, Some(&card_to_value(&copy)), client, password)?;
            }
            push_card(kind, sync_id, local_content.as_ref(), client, password)?;
            report.conflicts.push(item_name);
            report.pushed.push(kind.sync_item_name().to_string());
            Ok(local_content)
        }
        MergeAction::ConflictKeepRemote {
            remote,
            conflict,
            reason: _,
        } => {
            if let Some(conflict_value) = conflict.as_ref() {
                let record = value_to_card(conflict_value)?;
                let copy = cards::create_conflict_copy(conn, kind, &record)?;
                push_card(kind, &copy.sync_id, Some(&card_to_value(&copy)), client, password)?;
            }
            if let Some(remote_value) = remote.as_ref() {
                let record = value_to_card(remote_value)?;
                if record.sync_id != sync_id {
                    return Err("同步卡片标识不匹配".to_string());
                }
                cards::upsert_card_from_sync(conn, kind, &record)?;
            }
            report.conflicts.push(item_name);
            report.pulled.push(kind.sync_item_name().to_string());
            Ok(remote)
        }
    }
}

fn push_session(
    sync_id: &str,
    content: Option<&Value>,
    client: &dyn WebDav,
    password: &str,
) -> Result<(), String> {
    let path = format!("sessions/{sync_id}.enc");
    push_payload(&path, ITEM_SESSION, content, client, password)
}

fn apply_session_action(
    conn: &Connection,
    sync_id: &str,
    action: MergeAction,
    local: Option<&Value>,
    client: &dyn WebDav,
    password: &str,
    report: &mut SyncReport,
) -> Result<Option<Value>, String> {
    let item_name = ITEM_SESSION.to_string();
    match action {
        MergeAction::None => Ok(local.cloned()),
        MergeAction::Push(content) => {
            push_session(sync_id, content.as_ref(), client, password)?;
            if content.is_some() {
                report.pushed.push(item_name);
            } else {
                report.deleted_remote.push(item_name);
            }
            Ok(content)
        }
        MergeAction::Pull(content) => match content {
            Some(value) => {
                let record = session::value_to_session(&value)?;
                if record.sync_id != sync_id {
                    return Err("同步会话记录标识不匹配".into());
                }
                session::apply_session_record(conn, &record)?;
                report.pulled.push(item_name);
                Ok(Some(value))
            }
            None => {
                session::delete_session_by_sync_id(conn, sync_id)?;
                report.deleted_local.push(item_name);
                Ok(None)
            }
        },
        MergeAction::ConflictKeepLocal {
            local: local_content,
            conflict,
            reason: _,
        } => {
            if let Some(conflict_value) = conflict.as_ref() {
                let record = session::value_to_session(conflict_value)?;
                let copy = session::create_conflict_copy(conn, &record)?;
                let copy_value = session::session_to_value(&copy)?;
                push_session(&copy.sync_id, Some(&copy_value), client, password)?;
            }
            push_session(sync_id, local_content.as_ref(), client, password)?;
            report.conflicts.push(item_name.clone());
            report.pushed.push(item_name);
            Ok(local_content)
        }
        MergeAction::ConflictKeepRemote {
            remote,
            conflict,
            reason: _,
        } => {
            if let Some(conflict_value) = conflict.as_ref() {
                let record = session::value_to_session(conflict_value)?;
                let copy = session::create_conflict_copy(conn, &record)?;
                let copy_value = session::session_to_value(&copy)?;
                push_session(&copy.sync_id, Some(&copy_value), client, password)?;
            }
            if let Some(remote_value) = remote.as_ref() {
                let record = session::value_to_session(remote_value)?;
                if record.sync_id != sync_id {
                    return Err("同步会话记录标识不匹配".into());
                }
                session::apply_session_record(conn, &record)?;
            }
            report.conflicts.push(item_name.clone());
            report.pulled.push(item_name);
            Ok(remote)
        }
    }
}

fn sync_kind(
    prefix: &str,
    local_map: &BTreeMap<String, Value>,
    remote_map: &BTreeMap<String, Option<Value>>,
    key: &dyn Fn(&Value) -> Value,
    mode: SyncMode,
    state: &mut SyncState,
    mut apply: impl FnMut(&str, MergeAction, Option<&Value>) -> Result<Option<Value>, String>,
) -> Result<(), String> {
    let mut all_ids: BTreeSet<String> = BTreeSet::new();
    all_ids.extend(local_map.keys().cloned());
    all_ids.extend(remote_map.keys().cloned());
    for state_key in state.items.keys() {
        if let Some(id) = state_key.strip_prefix(prefix) {
            all_ids.insert(id.to_string());
        }
    }
    for sync_id in all_ids {
        let state_key = format!("{prefix}{sync_id}");
        let local = local_map.get(&sync_id).cloned();
        let remote_entry = match remote_map.get(&sync_id) {
            None => RemoteEntry::Missing,
            Some(None) => RemoteEntry::Tombstone,
            Some(Some(value)) => RemoteEntry::Present(value.clone()),
        };
        let base = state.items.get(&state_key).and_then(|entry| entry.base.clone());
        let action = action_for(mode, local.clone(), remote_entry, base, key);
        let new_base = apply(&sync_id, action, local.as_ref())?;
        state.items.insert(state_key, ItemState { base: new_base });
    }
    Ok(())
}

fn sync_session_kind(
    conn: &Connection,
    password: &str,
    client: &dyn WebDav,
    remote_sessions: &BTreeMap<String, Option<Value>>,
    mode: SyncMode,
    state: &mut SyncState,
    report: &mut SyncReport,
) -> Result<(), String> {
    let local_sessions = session::list_sessions_for_sync(conn)?;
    let mut local_map: BTreeMap<String, Value> = BTreeMap::new();
    for record in &local_sessions {
        local_map.insert(record.sync_id.clone(), session::session_to_value(record)?);
    }
    let prefix = format!("{ITEM_SESSION}:");
    sync_kind(
        &prefix,
        &local_map,
        remote_sessions,
        &session::session_content_key,
        mode,
        state,
        |sync_id, action, local| {
            apply_session_action(
                conn, sync_id, action, local, client, password, report,
            )
        },
    )
}

fn sync_card_kind(
    conn: &Connection,
    kind: CardKind,
    password: &str,
    client: &dyn WebDav,
    remote_cards: &BTreeMap<String, Option<Value>>,
    mode: SyncMode,
    state: &mut SyncState,
    report: &mut SyncReport,
) -> Result<(), String> {
    let local_cards = cards::list_cards_for_sync(conn, kind)?;
    let local_map: BTreeMap<String, Value> = local_cards
        .iter()
        .map(|record| (record.sync_id.clone(), card_to_value(record)))
        .collect();
    let prefix = format!("{}:", kind.sync_item_name());
    sync_kind(
        &prefix,
        &local_map,
        remote_cards,
        &card_content_key,
        mode,
        state,
        |sync_id, action, local| {
            apply_card_action(
                conn, kind, sync_id, action, local, client, password, report,
            )
        },
    )
}

/// 使用给定 WebDAV 客户端执行一次双向同步。测试通过内存假实现驱动。
pub fn sync_with_client(
    data_dir: &Path,
    config_path: &Path,
    password: &str,
    client: &dyn WebDav,
    settings: &SyncSettings,
) -> Result<SyncReport, String> {
    sync_with_client_mode(
        data_dir,
        config_path,
        password,
        client,
        settings,
        SyncMode::Merge,
    )
}

pub fn sync_with_client_mode(
    data_dir: &Path,
    config_path: &Path,
    password: &str,
    client: &dyn WebDav,
    settings: &SyncSettings,
    mode: SyncMode,
) -> Result<SyncReport, String> {
    if password.trim().is_empty() {
        return Err("请先设置同步密码".to_string());
    }
    let items = enabled_items(settings);
    let card_kinds = enabled_card_kinds(settings);
    let sessions_enabled = settings.items.sessions;
    let mut report = SyncReport::default();
    if items.is_empty() && card_kinds.is_empty() && !sessions_enabled {
        report.note = Some("没有勾选可同步的同步项".to_string());
        return Ok(report);
    }

    // 先读取并解密全部远端文件；任何密码/格式错误都在写入前中止。
    let mut remote_items: BTreeMap<&'static str, Option<SyncPayload>> = BTreeMap::new();
    for item in &items {
        let bytes = client.get(&item_file(item))?;
        let payload = match bytes {
            Some(bytes) => Some(decode_payload(password, &bytes, item)?),
            None => None,
        };
        remote_items.insert(item, payload);
    }

    let mut remote_cards: BTreeMap<CardKind, BTreeMap<String, Option<Value>>> = BTreeMap::new();
    for kind in &card_kinds {
        let dir = kind.sync_dir();
        let mut cards_map: BTreeMap<String, Option<Value>> = BTreeMap::new();
        for file in client.list(dir)? {
            let Some(sync_id) = file.strip_suffix(".enc") else {
                continue;
            };
            let path = format!("{dir}/{file}");
            let Some(bytes) = client.get(&path)? else {
                continue;
            };
            let payload = decode_payload(password, &bytes, kind.sync_item_name())?;
            let content = if payload.deleted {
                None
            } else {
                payload.content
            };
            cards_map.insert(sync_id.to_string(), content);
        }
        remote_cards.insert(*kind, cards_map);
    }

    let mut remote_sessions: BTreeMap<String, Option<Value>> = BTreeMap::new();
    if sessions_enabled {
        for file in client.list("sessions")? {
            let Some(sync_id) = file.strip_suffix(".enc") else {
                continue;
            };
            let path = format!("sessions/{file}");
            let Some(bytes) = client.get(&path)? else {
                continue;
            };
            let payload = decode_payload(password, &bytes, ITEM_SESSION)?;
            let content = if payload.deleted {
                None
            } else {
                payload.content
            };
            remote_sessions.insert(sync_id.to_string(), content);
        }
    }

    let state_path = data_dir.join("sync_state.json");
    let mut state = load_state(&state_path);
    let scope_url = settings.url.trim().trim_end_matches('/');
    let scope_username = settings.username.trim();
    if state.url != scope_url || state.username != scope_username {
        state = SyncState {
            version: STATE_VERSION,
            url: scope_url.to_string(),
            username: scope_username.to_string(),
            items: BTreeMap::new(),
        };
    }

    // 所有远端文件已读取并解密，确认密码正确后才开始写入。
    client.mkcol("")?;

    if !items.is_empty() {
        for item in &items {
            let local = local_content(item, config_path);
            let base = state.items.get(*item).and_then(|entry| entry.base.clone());
            let remote_payload = remote_items.get(item).and_then(|payload| payload.as_ref());
            let new_base = sync_item(
                item,
                local,
                remote_payload,
                base,
                mode,
                data_dir,
                config_path,
                password,
                client,
                &mut report,
            )?;
            state
                .items
                .insert(item.to_string(), ItemState { base: new_base });
        }
    }

    if !card_kinds.is_empty() || sessions_enabled {
        let db_path = data_dir.join("ai.db");
        let conn = Connection::open(&db_path)
            .map_err(|e| format!("打开 AI 数据库失败：{e}"))?;
        if sessions_enabled {
            session::ensure_sync_schema(&conn)?;
        } else {
            cards::ensure_card_schema(&conn)?;
        }
        for kind in &card_kinds {
            client.mkcol(kind.sync_dir())?;
            let remote_map = remote_cards
                .get(kind)
                .cloned()
                .unwrap_or_default();
            sync_card_kind(
                &conn,
                *kind,
                password,
                client,
                &remote_map,
                mode,
                &mut state,
                &mut report,
            )?;
        }
        if sessions_enabled {
            client.mkcol("sessions")?;
            sync_session_kind(
                &conn,
                password,
                client,
                &remote_sessions,
                mode,
                &mut state,
                &mut report,
            )?;
        }
    }

    state.version = STATE_VERSION;
    state.url = scope_url.to_string();
    state.username = scope_username.to_string();
    save_state(&state_path, &state)?;
    Ok(report)
}
