use std::path::Path;

use serde_json::{json, Value};

use crate::context::DEFAULT_CONTEXT_BUDGET;
use crate::prompts::{BASE_ROLEPLAY_PROMPT, SHARED_CONTROL_SKILL};
use crate::settings::{load_config, update_config};

pub const DEFAULT_AUTO_INTERVAL_LAYERS: u64 = 2;
pub const DEFAULT_AUTO_REF_LAYERS: u64 = 3;

pub struct ModelConfig {
    pub base_url: String,
    pub model: String,
    pub api_key: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProviderEntry {
    pub id: i64,
    pub name: String,
    pub base_url: String,
    pub api_key: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelEntry {
    pub id: i64,
    pub provider_id: i64,
    pub model: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReasoningEffort {
    None,
    Low,
    Medium,
    High,
}

impl ReasoningEffort {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim() {
            "none" => Ok(Self::None),
            "low" => Ok(Self::Low),
            "medium" => Ok(Self::Medium),
            "high" => Ok(Self::High),
            _ => Err("思考强度只能是 low、medium、high 或 none".to_string()),
        }
    }

    pub fn parse_or_default(raw: &str, default: Self) -> Self {
        Self::parse(raw).unwrap_or(default)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }

    pub fn as_option(self) -> Option<String> {
        match self {
            Self::None => None,
            other => Some(other.as_str().to_string()),
        }
    }

    pub fn default_for(role: AiRole) -> Self {
        match role {
            AiRole::Chat | AiRole::Assist => Self::Low,
            AiRole::Memory => Self::None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoleSelection {
    pub model_id: Option<i64>,
    pub reasoning_effort: ReasoningEffort,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoleSelections {
    pub chat: RoleSelection,
    pub memory: RoleSelection,
    pub assist: RoleSelection,
}

impl RoleSelections {
    pub fn selection(&self, role: AiRole) -> &RoleSelection {
        match role {
            AiRole::Chat => &self.chat,
            AiRole::Memory => &self.memory,
            AiRole::Assist => &self.assist,
        }
    }

    pub fn selection_mut(&mut self, role: AiRole) -> &mut RoleSelection {
        match role {
            AiRole::Chat => &mut self.chat,
            AiRole::Memory => &mut self.memory,
            AiRole::Assist => &mut self.assist,
        }
    }

    pub fn selections_mut(&mut self) -> [&mut RoleSelection; 3] {
        [&mut self.chat, &mut self.memory, &mut self.assist]
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelRegistry {
    pub providers: Vec<ProviderEntry>,
    pub models: Vec<ModelEntry>,
    pub roles: RoleSelections,
}

impl ModelRegistry {
    pub fn clear_role_models(&mut self, removed_ids: &[i64]) {
        for selection in self.roles.selections_mut() {
            if selection
                .model_id
                .map(|model_id| removed_ids.contains(&model_id))
                .unwrap_or(false)
            {
                selection.model_id = None;
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiRole {
    Chat,
    Memory,
    Assist,
}

impl AiRole {
    pub fn key(self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::Memory => "memory",
            Self::Assist => "assist",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Chat => "主对话",
            Self::Memory => "记忆整理",
            Self::Assist => "辅助写卡",
        }
    }
}

pub struct RoleModelConfig {
    pub config: ModelConfig,
    pub reasoning_effort: Option<String>,
}

pub fn user_card_prompt(name: Option<&str>, content: Option<&str>) -> String {
    let name = name.unwrap_or("").trim();
    let content = content.unwrap_or("").trim();
    if name.is_empty() && content.is_empty() {
        return String::new();
    }
    let mut out = String::new();
    if !name.is_empty() {
        out.push_str(&format!("用户的名字：{name}"));
    }
    if !content.is_empty() {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(content);
    }
    out
}

pub fn substitute_user_placeholders(text: &str, user_name: &str) -> String {
    let name = if user_name.trim().is_empty() {
        "用户"
    } else {
        user_name.trim()
    };
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = next_placeholder_start(rest) {
        out.push_str(&rest[..start]);
        if rest[start..].starts_with("{{") {
            let after = &rest[start + 2..];
            match user_placeholder_len(after, false) {
                Some(end) => {
                    out.push_str(name);
                    rest = &after[end..];
                }
                None => {
                    out.push_str("{{");
                    rest = after;
                }
            }
        } else {
            let after = &rest[start + 1..];
            match user_placeholder_len(after, true) {
                Some(end) => {
                    out.push_str(name);
                    rest = &after[end..];
                }
                None => {
                    out.push('<');
                    rest = after;
                }
            }
        }
    }
    out.push_str(rest);
    out
}

/// 匹配 `user` / `username` 占位符主体（忽略大小写），返回包含闭合符的总字节数。
/// 尖括号形式允许两侧空白，`{{...}}` 形式要求紧贴；只做有界扫描，避免对每个未闭合符号重复查找。
fn user_placeholder_len(after: &str, angle: bool) -> Option<usize> {
    let candidate = if angle { after.trim_start() } else { after };
    let leading = after.len() - candidate.len();
    let bytes = candidate.as_bytes();
    let token_len = if bytes.len() >= 8 && bytes[..8].eq_ignore_ascii_case(b"username") {
        8
    } else if bytes.len() >= 4 && bytes[..4].eq_ignore_ascii_case(b"user") {
        4
    } else {
        return None;
    };
    let tail = &candidate[token_len..];
    if angle {
        let trimmed = tail.trim_start();
        trimmed.strip_prefix('>')?;
        Some(leading + token_len + (tail.len() - trimmed.len()) + 1)
    } else {
        tail.strip_prefix("}}")?;
        Some(token_len + 2)
    }
}

fn next_placeholder_start(text: &str) -> Option<usize> {
    match (text.find("{{"), text.find('<')) {
        (Some(brace), Some(angle)) => Some(brace.min(angle)),
        (Some(brace), None) => Some(brace),
        (None, Some(angle)) => Some(angle),
        (None, None) => None,
    }
}

fn provider_secret_name(id: i64) -> String {
    format!("ai_provider_key_{id}")
}

fn parse_providers(cfg: &Value) -> Option<Vec<ProviderEntry>> {
    let items = cfg.pointer("/ai/providers")?.as_array()?;
    Some(
        items
            .iter()
            .filter_map(|item| {
                Some(ProviderEntry {
                    id: item.get("id")?.as_i64()?,
                    name: item.get("name")?.as_str()?.trim().to_string(),
                    base_url: item.get("base_url")?.as_str()?.trim().to_string(),
                    api_key: item
                        .get("api_key")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim()
                        .to_string(),
                })
            })
            .collect(),
    )
}

fn parse_models(cfg: &Value) -> Option<Vec<ModelEntry>> {
    let items = cfg.pointer("/ai/models")?.as_array()?;
    Some(
        items
            .iter()
            .filter_map(|item| {
                Some(ModelEntry {
                    id: item.get("id")?.as_i64()?,
                    provider_id: item.get("provider_id")?.as_i64()?,
                    model: item.get("model")?.as_str()?.trim().to_string(),
                })
            })
            .collect(),
    )
}

fn empty_role_selections() -> RoleSelections {
    RoleSelections {
        chat: RoleSelection {
            model_id: None,
            reasoning_effort: ReasoningEffort::Low,
        },
        memory: RoleSelection {
            model_id: None,
            reasoning_effort: ReasoningEffort::None,
        },
        assist: RoleSelection {
            model_id: None,
            reasoning_effort: ReasoningEffort::Low,
        },
    }
}

fn parse_role_selection(
    value: Option<&Value>,
    role: &str,
    fallback: &RoleSelection,
) -> Result<RoleSelection, String> {
    let Some(value) = value else {
        return Ok(fallback.clone());
    };
    let model_id = match value.get("model_id") {
        Some(Value::Null) | None => None,
        Some(raw) => Some(
            raw.as_i64()
                .ok_or_else(|| format!("角色 {role} 的 model_id 必须是整数"))?,
        ),
    };
    let reasoning_effort = value
        .get("reasoning_effort")
        .and_then(Value::as_str)
        .map(|raw| ReasoningEffort::parse_or_default(raw, fallback.reasoning_effort))
        .unwrap_or(fallback.reasoning_effort);
    Ok(RoleSelection {
        model_id,
        reasoning_effort,
    })
}

pub fn read_model_registry(config_path: &Path) -> Result<ModelRegistry, String> {
    let cfg = load_config(config_path);
    let mut providers = parse_providers(&cfg).unwrap_or_default();
    let models = parse_models(&cfg).unwrap_or_default();
    for provider in &mut providers {
        let secret_name = provider_secret_name(provider.id);
        provider.api_key = crate::secrets::get(config_path, &secret_name).unwrap_or_default();
    }
    let fallback = empty_role_selections();
    let roles = match cfg.pointer("/ai/roles") {
        Some(Value::Object(_)) => RoleSelections {
            chat: parse_role_selection(cfg.pointer("/ai/roles/chat"), "chat", &fallback.chat)?,
            memory: parse_role_selection(
                cfg.pointer("/ai/roles/memory"),
                "memory",
                &fallback.memory,
            )?,
            assist: parse_role_selection(
                cfg.pointer("/ai/roles/assist"),
                "assist",
                &fallback.assist,
            )?,
        },
        _ => fallback,
    };
    Ok(ModelRegistry {
        providers,
        models,
        roles,
    })
}

fn provider_value(provider: &ProviderEntry) -> Value {
    json!({
        "id": provider.id,
        "name": provider.name,
        "base_url": provider.base_url,
        "api_key": provider.api_key,
    })
}

fn model_value(model: &ModelEntry, provider_name: Option<&str>) -> Value {
    let mut value = json!({
        "id": model.id,
        "provider_id": model.provider_id,
        "model": model.model,
    });
    if let Some(name) = provider_name {
        value["provider_name"] = json!(name);
    }
    value
}

fn roles_value(roles: &RoleSelections) -> Value {
    let role_value = |selection: &RoleSelection| {
        json!({
            "model_id": selection.model_id,
            "reasoning_effort": selection.reasoning_effort.as_str(),
        })
    };
    json!({
        "chat": role_value(&roles.chat),
        "memory": role_value(&roles.memory),
        "assist": role_value(&roles.assist),
    })
}

fn registry_value(registry: &ModelRegistry) -> Value {
    let providers: Vec<Value> = registry.providers.iter().map(provider_value).collect();
    let models: Vec<Value> = registry
        .models
        .iter()
        .map(|model| model_value(model, None))
        .collect();
    let roles = roles_value(&registry.roles);
    json!({
        "providers": providers,
        "models": models,
        "roles": roles,
    })
}

pub fn write_model_registry(config_path: &Path, registry: &ModelRegistry) -> Result<(), String> {
    let mut value = registry_value(registry);
    if let Some(providers) = value.get_mut("providers").and_then(Value::as_array_mut) {
        for (index, provider) in registry.providers.iter().enumerate() {
            crate::secrets::set(
                config_path,
                &provider_secret_name(provider.id),
                Some(&provider.api_key),
            )?;
            if let Some(object) = providers.get_mut(index).and_then(Value::as_object_mut) {
                object.insert("api_key".into(), json!(""));
            }
        }
    }
    update_config(config_path, &json!({ "ai": value }))
}

/// 模型配置的同步内容：供应商、模型列表与角色分配；API Key 只留在本机安全存储，不随同步上传。
pub fn model_registry_sync_value(config_path: &Path) -> Result<Value, String> {
    let registry = read_model_registry(config_path)?;
    let mut value = registry_value(&registry);
    if let Some(items) = value.get_mut("providers").and_then(Value::as_array_mut) {
        for item in items {
            if let Some(object) = item.as_object_mut() {
                object.insert("api_key".into(), json!(""));
            }
        }
    }
    Ok(value)
}

/// 用同步内容覆盖本地模型配置；保留 `ai` 下其他字段。
pub fn write_model_registry_value(config_path: &Path, value: &Value) -> Result<(), String> {
    let mut providers = value
        .get("providers")
        .filter(|item| item.is_array())
        .cloned()
        .ok_or_else(|| "模型配置缺少供应商列表".to_string())?;
    if let Some(items) = providers.as_array_mut() {
        for item in items {
            let Some(object) = item.as_object_mut() else {
                continue;
            };
            let Some(id) = object.get("id").and_then(Value::as_i64) else {
                continue;
            };
            let key = object
                .get("api_key")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            // 远端同步文件不再携带 Key；空值不应清掉本机已保存的凭据。
            if !key.is_empty() {
                crate::secrets::set(config_path, &provider_secret_name(id), Some(&key))?;
            }
            object.insert("api_key".into(), json!(""));
        }
    }
    let models = value
        .get("models")
        .filter(|item| item.is_array())
        .cloned()
        .ok_or_else(|| "模型配置缺少模型列表".to_string())?;
    let roles = value
        .get("roles")
        .filter(|item| item.is_object())
        .cloned()
        .ok_or_else(|| "模型配置缺少角色分配".to_string())?;
    update_config(
        config_path,
        &json!({
            "ai": {
                "providers": providers,
                "models": models,
                "roles": roles,
            }
        }),
    )
}


pub fn model_registry_value(config_path: &Path) -> Result<Value, String> {
    let registry = read_model_registry(config_path)?;
    let provider_name = |id: i64| {
        registry
            .providers
            .iter()
            .find(|provider| provider.id == id)
            .map(|provider| provider.name.clone())
            .unwrap_or_default()
    };
    let providers: Vec<Value> = registry.providers.iter().map(provider_value).collect();
    let models: Vec<Value> = registry
        .models
        .iter()
        .map(|model| model_value(model, Some(&provider_name(model.provider_id))))
        .collect();
    Ok(json!({
        "providers": providers,
        "models": models,
        "roles": roles_value(&registry.roles),
    }))
}

pub fn require_role_model_config(
    config_path: &Path,
    role: AiRole,
) -> Result<RoleModelConfig, String> {
    let registry = read_model_registry(config_path)?;
    let selection = registry.roles.selection(role);
    let model_id = selection
        .model_id
        .ok_or_else(|| format!("请先在 AI 设置的角色中为{}选择模型", role.label()))?;
    let model = registry
        .models
        .iter()
        .find(|model| model.id == model_id)
        .ok_or_else(|| format!("{}选择的模型不存在，请重新选择", role.label()))?;
    let provider = registry
        .providers
        .iter()
        .find(|provider| provider.id == model.provider_id)
        .ok_or_else(|| format!("{}模型对应的供应商不存在", role.label()))?;
    if provider.base_url.is_empty() {
        return Err(format!("{}的供应商 Base URL 不能为空", role.label()));
    }
    crate::util::validate_transport_url(
        &provider.base_url,
        &format!("{}的供应商 Base URL ", role.label()),
    )?;
    if model.model.trim().is_empty() {
        return Err(format!("{}选择的模型名称不能为空", role.label()));
    }
    Ok(RoleModelConfig {
        config: ModelConfig {
            base_url: provider.base_url.clone(),
            model: model.model.clone(),
            api_key: provider.api_key.clone(),
        },
        reasoning_effort: selection.reasoning_effort.as_option(),
    })
}

fn read_text_or_default(config_path: &Path, key: &str, default: &str) -> String {
    let cfg = load_config(config_path);
    let stored = cfg
        .get("ai")
        .and_then(|ai| ai.get(key))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if stored.is_empty() {
        default.to_string()
    } else {
        stored.to_string()
    }
}

/// 当前保存的设备类型（`device.kind`），缺省为 TF-ROCK。
pub fn read_device_kind(config_path: &Path) -> crate::device::DeviceKind {
    load_config(config_path)
        .get("device")
        .and_then(|device| device.get("kind"))
        .and_then(Value::as_str)
        .and_then(|raw| crate::device::DeviceKind::parse(raw).ok())
        .unwrap_or(crate::device::DeviceKind::TfRock)
}

/// 某类设备当前生效的控制规则（Skill）：按设备类型读取配置，缺失或空白时回退到该设备的内置默认内容。
pub fn read_device_skill(config_path: &Path, kind: crate::device::DeviceKind) -> String {
    let cfg = load_config(config_path);
    let stored = match kind {
        crate::device::DeviceKind::TfRock => cfg
            .get("ai")
            .and_then(|ai| ai.get("skill"))
            .and_then(Value::as_str),
        #[allow(unreachable_patterns)]
        _ => cfg
            .pointer(&format!("/ai/device_skills/{}", kind.as_str()))
            .and_then(Value::as_str),
    };
    match stored.map(str::trim).filter(|text| !text.is_empty()) {
        Some(text) => text.to_string(),
        None => kind.default_skill().to_string(),
    }
}

/// 保存某类设备的控制规则；空字符串表示恢复内置默认。
pub fn write_device_skill(
    config_path: &Path,
    kind: crate::device::DeviceKind,
    skill: &str,
) -> Result<(), String> {
    let trimmed = skill.trim();
    let patch = match kind {
        crate::device::DeviceKind::TfRock => json!({ "ai": { "skill": trimmed } }),
        #[allow(unreachable_patterns)]
        other => json!({ "ai": { "device_skills": { other.as_str(): trimmed } } }),
    };
    update_config(config_path, &patch)
}

/// 给设置页展示的设备列表及各设备当前生效的控制规则与内置默认值。
pub fn device_skill_list(
    config_path: &Path,
    active: crate::device::DeviceKind,
) -> Vec<Value> {
    crate::device::DeviceKind::all()
        .iter()
        .map(|kind| {
            json!({
                "kind": kind.as_str(),
                "name": kind.label(),
                "active": *kind == active,
                "skill": read_device_skill(config_path, *kind),
                "default_skill": kind.default_skill().to_string(),
            })
        })
        .collect()
}

/// 当前生效的共享控制规则：配置中存储的值；缺失或空白时回退到内置默认内容。
pub fn read_shared_skill(config_path: &Path) -> String {
    read_text_or_default(config_path, "shared_skill", SHARED_CONTROL_SKILL)
}

/// 当前生效的系统提示词：配置中存储的值；缺失或空白时回退到内置默认内容。
pub fn read_system_prompt(config_path: &Path) -> String {
    read_text_or_default(config_path, "system_prompt", BASE_ROLEPLAY_PROMPT)
}

pub fn read_reasoning_effort(config_path: &Path) -> Option<String> {
    let cfg = load_config(config_path);
    let raw = cfg
        .pointer("/ai/roles/chat/reasoning_effort")
        .and_then(Value::as_str)
        .unwrap_or("low");
    ReasoningEffort::parse_or_default(raw, ReasoningEffort::Low).as_option()
}

pub fn write_chat_reasoning_effort(
    config_path: &Path,
    effort: ReasoningEffort,
) -> Result<(), String> {
    update_config(
        config_path,
        &json!({ "ai": { "roles": { "chat": { "reasoning_effort": effort.as_str() } } } }),
    )
}

fn default_memory_table_ids() -> Vec<String> {
    crate::memory::tables()
        .iter()
        .map(|def| def.id.to_string())
        .collect()
}

fn normalize_memory_table_order<'a>(
    ids: impl IntoIterator<Item = &'a str>,
    reject_unknown: bool,
) -> Result<Vec<String>, String> {
    let default = default_memory_table_ids();
    let mut out = Vec::new();
    for raw in ids {
        let id = raw.trim();
        if !default.iter().any(|known| known == id) {
            if reject_unknown {
                return Err(format!("未知记忆表“{id}”"));
            }
            continue;
        }
        if !out.iter().any(|existing| existing == id) {
            out.push(id.to_string());
        }
    }
    for id in default {
        if !out.iter().any(|existing| existing == &id) {
            out.push(id);
        }
    }
    Ok(out)
}

pub fn read_memory_table_order(config_path: &Path) -> Vec<String> {
    let cfg = load_config(config_path);
    let ids: Vec<&str> = cfg
        .pointer("/ai/memory_table_order")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    normalize_memory_table_order(ids, false).unwrap_or_else(|_| default_memory_table_ids())
}

pub fn write_memory_table_order(
    config_path: &Path,
    order: &[String],
) -> Result<Vec<String>, String> {
    let normalized = normalize_memory_table_order(order.iter().map(String::as_str), true)?;
    update_config(
        config_path,
        &json!({ "ai": { "memory_table_order": normalized } }),
    )?;
    Ok(normalized)
}


fn read_positive_u64(config_path: &Path, key: &str, default: u64) -> u64 {
    let cfg = load_config(config_path);
    let value = cfg
        .get("ai")
        .and_then(|ai| ai.get(key))
        .and_then(Value::as_u64)
        .unwrap_or(default);
    if value == 0 {
        default
    } else {
        value
    }
}

pub fn read_auto_ref_layers_raw(config_path: &Path) -> u64 {
    read_positive_u64(config_path, "auto_ref_layers", DEFAULT_AUTO_REF_LAYERS)
}

/// 手动/自动整理参考的最近消息条数（层）；读取 `ai.auto_ref_layers`，缺省 3。
pub fn read_auto_ref_layers(config_path: &Path) -> usize {
    usize::try_from(read_auto_ref_layers_raw(config_path)).unwrap_or(usize::MAX)
}

pub fn read_auto_interval_layers_raw(config_path: &Path) -> u64 {
    read_positive_u64(
        config_path,
        "auto_interval_layers",
        DEFAULT_AUTO_INTERVAL_LAYERS,
    )
}

/// 自动整理间隔层数；读取 `ai.auto_interval_layers`，缺省 2。
pub fn read_auto_interval_layers(config_path: &Path) -> usize {
    usize::try_from(read_auto_interval_layers_raw(config_path)).unwrap_or(usize::MAX)
}

/// 上下文预算（tokens）；读取 `ai.context_budget`，缺省或非法时回退 500,000。
pub fn read_context_budget(config_path: &Path) -> u64 {
    read_positive_u64(config_path, "context_budget", DEFAULT_CONTEXT_BUDGET)
}

pub const DEFAULT_MIN_VIBRATE_LEVEL: i64 = 25;
pub const DEFAULT_MIN_VIBRATE_SECONDS: f64 = 30.0;
pub const DEFAULT_HEARTBEAT_LEVEL: i64 = 25;
/// 控制限值的安全下限：防止模型/同步配置把保护性下限降到 0。
pub const MIN_VIBRATE_LEVEL_FLOOR: i64 = 10;
pub const MIN_VIBRATE_SECONDS_FLOOR: f64 = 5.0;
pub fn read_min_vibrate_level(config_path: &Path) -> i64 {
    load_config(config_path)
        .get("ai")
        .and_then(|ai| ai.get("min_vibrate_level"))
        .and_then(Value::as_i64)
        .filter(|value| (MIN_VIBRATE_LEVEL_FLOOR..=100).contains(value))
        .unwrap_or(DEFAULT_MIN_VIBRATE_LEVEL)
}
pub fn read_min_vibrate_seconds(config_path: &Path) -> f64 {
    load_config(config_path)
        .get("ai")
        .and_then(|ai| ai.get("min_vibrate_seconds"))
        .and_then(Value::as_f64)
        .filter(|value| value.is_finite() && *value >= MIN_VIBRATE_SECONDS_FLOOR)
        .unwrap_or(DEFAULT_MIN_VIBRATE_SECONDS)
}

pub fn read_heartbeat_level(config_path: &Path) -> i64 {
    load_config(config_path)
        .get("ai")
        .and_then(|ai| ai.get("heartbeat_level"))
        .and_then(Value::as_i64)
        .filter(|value| (1..=100).contains(value))
        .unwrap_or(DEFAULT_HEARTBEAT_LEVEL)
}

pub fn write_control_limits(
    config_path: &Path,
    min_level: i64,
    min_seconds: f64,
    heartbeat_level: i64,
) -> Result<(), String> {
    if !(MIN_VIBRATE_LEVEL_FLOOR..=100).contains(&min_level) {
        return Err(format!(
            "最小震动等级必须是 {}..100 的整数",
            MIN_VIBRATE_LEVEL_FLOOR
        ));
    }
    if !min_seconds.is_finite() || min_seconds < MIN_VIBRATE_SECONDS_FLOOR {
        return Err(format!(
            "最小震动时长必须是不小于 {} 秒的数字",
            MIN_VIBRATE_SECONDS_FLOOR
        ));
    }
    if !(1..=100).contains(&heartbeat_level) {
        return Err("心跳震动强度必须是 1..100 的整数".into());
    }
    update_config(
        config_path,
        &json!({
            "ai": {
                "min_vibrate_level": min_level,
                "min_vibrate_seconds": min_seconds,
                "heartbeat_level": heartbeat_level,
            }
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::substitute_user_placeholders;

    #[test]
    fn substitutes_brace_and_angle_user_placeholders() {
        assert_eq!(
            substitute_user_placeholders("{{user}}/{{USERNAME}}/<user>/< Username >", "小明"),
            "小明/小明/小明/小明"
        );
        assert_eq!(
            substitute_user_placeholders("{{ user }} <userx> <user name> {{user}}", "小明"),
            "{{ user }} <userx> <user name> 小明"
        );
        assert_eq!(
            substitute_user_placeholders("a < b <user> c", "阿澄"),
            "a < b 阿澄 c"
        );
    }

    #[test]
    fn unmatched_placeholder_starts_do_not_break_later_substitutions() {
        let text = format!("{}<user>{}", "<".repeat(50_000), "{{".repeat(10_000));
        let out = substitute_user_placeholders(&text, "X");
        assert!(out.ends_with(&format!("X{}", "{{".repeat(10_000))));
        assert_eq!(out.matches('X').count(), 1);
        assert_eq!(out.len(), text.len() + "X".len() - "<user>".len());
    }
}
