//! 双向同步引擎：以同步项为单位做三方合并（本地 / 远端 / 上次同步基线），
//! 支持冲突副本、删除标记与删除传播。远端文件全部解密成功后才允许写入。

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::settings::{load_config, update_config};
use crate::sync::crypto;
use crate::sync::webdav::WebDav;
use crate::sync::{SyncItems, SyncResult, SyncSettings};
use crate::util::now_ts;

pub const ITEM_SKILL: &str = "skill";
pub const ITEM_SYSTEM_PROMPT: &str = "system_prompt";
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

fn item_file(item: &str) -> String {
    format!("{item}.enc")
}

fn enabled_items(settings: &SyncSettings) -> Vec<&'static str> {
    let SyncItems {
        skill,
        system_prompt,
        ..
    } = settings.items;
    let mut items = Vec::new();
    if skill {
        items.push(ITEM_SKILL);
    }
    if system_prompt {
        items.push(ITEM_SYSTEM_PROMPT);
    }
    items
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
            if shared.is_empty() && skill.is_empty() {
                None
            } else {
                Some(json!({ "shared_skill": shared, "skill": skill }))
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
            update_config(
                config_path,
                &json!({ "ai": { "shared_skill": shared, "skill": skill } }),
            )
        }
        ITEM_SYSTEM_PROMPT => {
            let prompt = content
                .and_then(|value| value.get("system_prompt"))
                .and_then(Value::as_str)
                .unwrap_or("");
            update_config(config_path, &json!({ "ai": { "system_prompt": prompt } }))
        }
        _ => Ok(()),
    }
}

fn push_item(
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
    client.put(&item_file(item), &bytes)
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
    let copy = json!({
        "item": item,
        "created_at": now_ts(),
        "reason": reason,
        "content": content,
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
    data_dir: &Path,
    config_path: &Path,
    password: &str,
    client: &dyn WebDav,
    report: &mut SyncReport,
) -> Result<Option<Value>, String> {
    let remote = match remote_payload {
        Some(payload) if payload.deleted => None,
        Some(payload) => payload.content.clone(),
        None => None,
    };
    let local_changed = local != base;
    let remote_changed = remote != base;
    if !local_changed && !remote_changed {
        return Ok(base);
    }
    if local_changed && !remote_changed {
        push_item(item, local.as_ref(), client, password)?;
        if local.is_some() {
            report.pushed.push(item.to_string());
        } else {
            report.deleted_remote.push(item.to_string());
        }
        return Ok(local);
    }
    if !local_changed && remote_changed {
        apply_local(item, remote.as_ref(), config_path)?;
        if remote.is_some() {
            report.pulled.push(item.to_string());
        } else {
            report.deleted_local.push(item.to_string());
        }
        return Ok(remote);
    }
    match (local, remote) {
        (None, None) => Ok(None),
        (None, Some(remote_content)) => {
            write_conflict_copy(
                data_dir,
                item,
                "delete_vs_modify",
                Some(&remote_content),
                client,
                password,
            )?;
            apply_local(item, Some(&remote_content), config_path)?;
            report.conflicts.push(item.to_string());
            report.pulled.push(item.to_string());
            Ok(Some(remote_content))
        }
        (Some(local_content), None) => {
            write_conflict_copy(
                data_dir,
                item,
                "delete_vs_modify",
                Some(&local_content),
                client,
                password,
            )?;
            push_item(item, Some(&local_content), client, password)?;
            report.conflicts.push(item.to_string());
            report.pushed.push(item.to_string());
            Ok(Some(local_content))
        }
        (Some(local_content), Some(remote_content)) => {
            write_conflict_copy(
                data_dir,
                item,
                "both_modified",
                Some(&remote_content),
                client,
                password,
            )?;
            push_item(item, Some(&local_content), client, password)?;
            report.conflicts.push(item.to_string());
            report.pushed.push(item.to_string());
            Ok(Some(local_content))
        }
    }
}

/// 使用给定 WebDAV 客户端执行一次双向同步。测试通过内存假实现驱动。
pub fn sync_with_client(
    data_dir: &Path,
    config_path: &Path,
    password: &str,
    client: &dyn WebDav,
    settings: &SyncSettings,
) -> Result<SyncReport, String> {
    if password.trim().is_empty() {
        return Err("请先设置同步密码".to_string());
    }
    let items = enabled_items(settings);
    let mut report = SyncReport::default();
    if items.is_empty() {
        report.note = Some("没有勾选可同步的同步项".to_string());
        return Ok(report);
    }

    client.mkcol("")?;

    // 先读取并解密全部远端文件；任何密码/格式错误都在写入前中止。
    let mut remote_items: BTreeMap<&'static str, Option<SyncPayload>> = BTreeMap::new();
    for item in &items {
        let bytes = client.get(&item_file(item))?;
        let payload = match bytes {
            Some(bytes) => {
                let value = crypto::decrypt_json(password, &bytes)?;
                let payload: SyncPayload = serde_json::from_value(value)
                    .map_err(|_| "同步文件内容无效".to_string())?;
                if payload.version != crypto::SYNC_VERSION {
                    return Err(format!("不支持的同步文件版本：{}", payload.version));
                }
                if payload.item != *item {
                    return Err("同步文件类型不匹配".to_string());
                }
                Some(payload)
            }
            None => None,
        };
        remote_items.insert(item, payload);
    }

    let state_path = data_dir.join("sync_state.json");
    let mut state = load_state(&state_path);
    for item in &items {
        let local = local_content(item, config_path);
        let base = state.items.get(*item).and_then(|entry| entry.base.clone());
        let remote_payload = remote_items.get(item).and_then(|payload| payload.as_ref());
        let new_base = sync_item(
            item,
            local,
            remote_payload,
            base,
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
    state.version = STATE_VERSION;
    save_state(&state_path, &state)?;
    Ok(report)
}
