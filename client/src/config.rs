use std::path::Path;

use serde_json::{json, Value};

use crate::context::DEFAULT_CONTEXT_BUDGET;
use crate::prompts::{BASE_ROLEPLAY_PROMPT, DEFAULT_SKILL};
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoleSelection {
    pub model_id: Option<i64>,
    pub reasoning_effort: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoleSelections {
    pub chat: RoleSelection,
    pub memory: RoleSelection,
    pub assist: RoleSelection,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelRegistry {
    pub providers: Vec<ProviderEntry>,
    pub models: Vec<ModelEntry>,
    pub roles: RoleSelections,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AiRole {
    Chat,
    Memory,
    Assist,
}

impl AiRole {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim() {
            "chat" => Ok(Self::Chat),
            "memory" => Ok(Self::Memory),
            "assist" => Ok(Self::Assist),
            _ => Err("角色只能是 chat、memory 或 assist".to_string()),
        }
    }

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

    pub fn default_effort(self) -> &'static str {
        match self {
            Self::Chat | Self::Assist => "low",
            Self::Memory => "none",
        }
    }
}

pub struct RoleModelConfig {
    pub config: ModelConfig,
    pub reasoning_effort: Option<String>,
}

pub fn validate_reasoning_effort(raw: &str) -> Result<(), String> {
    match raw.trim() {
        "none" | "low" | "medium" | "high" => Ok(()),
        _ => Err("思考等级只能是 low、medium、high 或 none".to_string()),
    }
}

fn normalize_effort(raw: &str, default: &str) -> Option<String> {
    match raw.trim() {
        "none" => None,
        "low" | "medium" | "high" => Some(raw.trim().to_string()),
        _ => match default {
            "none" => None,
            other => Some(other.to_string()),
        },
    }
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
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        if let Some(end) = after.find("}}") {
            let token = &after[..end];
            if token.eq_ignore_ascii_case("user") || token.eq_ignore_ascii_case("username") {
                out.push_str(name);
                rest = &after[end + 2..];
                continue;
            }
        }
        out.push_str("{{");
        rest = after;
    }
    out.push_str(rest);
    out
}

pub fn model_section_from_config(config_path: &Path, section_name: &str) -> Value {
    let cfg = read_model_config(config_path, section_name);
    json!({
        "base_url": cfg.base_url,
        "model": cfg.model,
        "api_key": cfg.api_key,
    })
}

fn model_config_from_value(cfg: &Value, section_name: &str) -> ModelConfig {
    let section = cfg.get("ai").and_then(|ai| ai.get(section_name));
    let text = |key: &str| {
        section
            .and_then(|s| s.get(key))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string()
    };
    ModelConfig {
        base_url: text("base_url"),
        model: text("model"),
        api_key: text("api_key"),
    }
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

fn parse_role_selection(value: Option<&Value>, fallback: &RoleSelection) -> RoleSelection {
    let Some(value) = value else {
        return fallback.clone();
    };
    let model_id = match value.get("model_id") {
        Some(Value::Null) | None => None,
        Some(raw) => raw.as_i64(),
    };
    let reasoning_effort = value
        .get("reasoning_effort")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .unwrap_or(&fallback.reasoning_effort)
        .to_string();
    RoleSelection {
        model_id,
        reasoning_effort,
    }
}

fn derive_legacy_registry(cfg: &Value) -> ModelRegistry {
    let main = model_config_from_value(cfg, "main_model");
    let memory = model_config_from_value(cfg, "memory_model");
    let legacy_effort = cfg
        .pointer("/ai/reasoning_effort")
        .and_then(Value::as_str)
        .unwrap_or("low")
        .trim()
        .to_string();
    let legacy_effort = match legacy_effort.as_str() {
        "none" | "low" | "medium" | "high" => legacy_effort,
        _ => "low".to_string(),
    };
    let mut providers: Vec<ProviderEntry> = Vec::new();
    let mut models: Vec<ModelEntry> = Vec::new();
    let mut ensure_provider = |name: &str, config: &ModelConfig| -> Option<i64> {
        if config.base_url.is_empty() || config.model.is_empty() {
            return None;
        }
        if let Some(existing) = providers
            .iter()
            .find(|p| p.base_url == config.base_url && p.api_key == config.api_key)
        {
            return Some(existing.id);
        }
        let id = providers.iter().map(|p| p.id).max().unwrap_or(0) + 1;
        providers.push(ProviderEntry {
            id,
            name: name.to_string(),
            base_url: config.base_url.clone(),
            api_key: config.api_key.clone(),
        });
        Some(id)
    };
    let mut ensure_model = |provider_id: i64, model: &str| -> i64 {
        if let Some(existing) = models
            .iter()
            .find(|m| m.provider_id == provider_id && m.model == model)
        {
            return existing.id;
        }
        let id = models.iter().map(|m| m.id).max().unwrap_or(0) + 1;
        models.push(ModelEntry {
            id,
            provider_id,
            model: model.to_string(),
        });
        id
    };
    let main_model_id = ensure_provider("主模型", &main).map(|pid| ensure_model(pid, &main.model));
    let memory_model_id =
        ensure_provider("记忆模型", &memory).map(|pid| ensure_model(pid, &memory.model));
    ModelRegistry {
        providers,
        models,
        roles: RoleSelections {
            chat: RoleSelection {
                model_id: main_model_id,
                reasoning_effort: legacy_effort.clone(),
            },
            memory: RoleSelection {
                model_id: memory_model_id,
                reasoning_effort: "none".to_string(),
            },
            assist: RoleSelection {
                model_id: main_model_id,
                reasoning_effort: legacy_effort,
            },
        },
    }
}

pub fn read_model_registry(config_path: &Path) -> ModelRegistry {
    let cfg = load_config(config_path);
    let derived = derive_legacy_registry(&cfg);
    let providers = parse_providers(&cfg).unwrap_or(derived.providers);
    let models = parse_models(&cfg).unwrap_or(derived.models);
    let roles = match cfg.pointer("/ai/roles") {
        Some(Value::Object(_)) => RoleSelections {
            chat: parse_role_selection(cfg.pointer("/ai/roles/chat"), &derived.roles.chat),
            memory: parse_role_selection(cfg.pointer("/ai/roles/memory"), &derived.roles.memory),
            assist: parse_role_selection(cfg.pointer("/ai/roles/assist"), &derived.roles.assist),
        },
        _ => derived.roles,
    };
    ModelRegistry {
        providers,
        models,
        roles,
    }
}

pub fn write_model_registry(config_path: &Path, registry: &ModelRegistry) -> Result<(), String> {
    let providers: Vec<Value> = registry
        .providers
        .iter()
        .map(|provider| {
            json!({
                "id": provider.id,
                "name": provider.name,
                "base_url": provider.base_url,
                "api_key": provider.api_key,
            })
        })
        .collect();
    let models: Vec<Value> = registry
        .models
        .iter()
        .map(|model| {
            json!({
                "id": model.id,
                "provider_id": model.provider_id,
                "model": model.model,
            })
        })
        .collect();
    let roles = json!({
        "chat": {
            "model_id": registry.roles.chat.model_id,
            "reasoning_effort": registry.roles.chat.reasoning_effort,
        },
        "memory": {
            "model_id": registry.roles.memory.model_id,
            "reasoning_effort": registry.roles.memory.reasoning_effort,
        },
        "assist": {
            "model_id": registry.roles.assist.model_id,
            "reasoning_effort": registry.roles.assist.reasoning_effort,
        },
    });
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

pub fn ensure_model_registry(config_path: &Path) -> Result<(), String> {
    let cfg = load_config(config_path);
    let has_all = cfg.pointer("/ai/providers").is_some()
        && cfg.pointer("/ai/models").is_some()
        && cfg.pointer("/ai/roles").is_some();
    if has_all {
        return Ok(());
    }
    let registry = read_model_registry(config_path);
    write_model_registry(config_path, &registry)
}

pub fn model_registry_value(config_path: &Path) -> Value {
    let registry = read_model_registry(config_path);
    let provider_name = |id: i64| {
        registry
            .providers
            .iter()
            .find(|provider| provider.id == id)
            .map(|provider| provider.name.clone())
            .unwrap_or_default()
    };
    let providers: Vec<Value> = registry
        .providers
        .iter()
        .map(|provider| {
            json!({
                "id": provider.id,
                "name": provider.name,
                "base_url": provider.base_url,
                "api_key": provider.api_key,
            })
        })
        .collect();
    let models: Vec<Value> = registry
        .models
        .iter()
        .map(|model| {
            json!({
                "id": model.id,
                "provider_id": model.provider_id,
                "provider_name": provider_name(model.provider_id),
                "model": model.model,
            })
        })
        .collect();
    let role_value = |selection: &RoleSelection| {
        json!({
            "model_id": selection.model_id,
            "reasoning_effort": selection.reasoning_effort,
        })
    };
    json!({
        "providers": providers,
        "models": models,
        "roles": {
            "chat": role_value(&registry.roles.chat),
            "memory": role_value(&registry.roles.memory),
            "assist": role_value(&registry.roles.assist),
        },
    })
}

pub fn require_role_model_config(
    config_path: &Path,
    role: AiRole,
) -> Result<RoleModelConfig, String> {
    let cfg = load_config(config_path);
    if cfg.pointer("/ai/roles").is_none() {
        return match role {
            AiRole::Chat => {
                let config = require_model_config(config_path, "main_model", "主模型")?;
                Ok(RoleModelConfig {
                    config,
                    reasoning_effort: read_reasoning_effort(config_path),
                })
            }
            AiRole::Memory => {
                let config = require_model_config(config_path, "memory_model", "记忆模型")?;
                Ok(RoleModelConfig {
                    config,
                    reasoning_effort: None,
                })
            }
            AiRole::Assist => {
                let config = require_model_config(config_path, "main_model", "主模型")?;
                Ok(RoleModelConfig {
                    config,
                    reasoning_effort: read_reasoning_effort(config_path),
                })
            }
        };
    }
    let registry = read_model_registry(config_path);
    let selection = match role {
        AiRole::Chat => &registry.roles.chat,
        AiRole::Memory => &registry.roles.memory,
        AiRole::Assist => &registry.roles.assist,
    };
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
    if !(provider.base_url.starts_with("http://") || provider.base_url.starts_with("https://")) {
        return Err(format!(
            "{}的供应商 Base URL 需以 http:// 或 https:// 开头",
            role.label()
        ));
    }
    if model.model.trim().is_empty() {
        return Err(format!("{}选择的模型名称不能为空", role.label()));
    }
    Ok(RoleModelConfig {
        config: ModelConfig {
            base_url: provider.base_url.clone(),
            model: model.model.clone(),
            api_key: provider.api_key.clone(),
        },
        reasoning_effort: normalize_effort(&selection.reasoning_effort, role.default_effort()),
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

/// 当前生效的控制规则（Skill）：配置中存储的值；缺失或空白时回退到内置默认内容。
pub fn read_skill(config_path: &Path) -> String {
    read_text_or_default(config_path, "skill", DEFAULT_SKILL)
}

/// 当前生效的系统提示词：配置中存储的值；缺失或空白时回退到内置默认内容。
pub fn read_system_prompt(config_path: &Path) -> String {
    read_text_or_default(config_path, "system_prompt", BASE_ROLEPLAY_PROMPT)
}

pub fn read_reasoning_effort(config_path: &Path) -> Option<String> {
    let cfg = load_config(config_path);
    if let Some(raw) = cfg
        .pointer("/ai/roles/chat/reasoning_effort")
        .and_then(Value::as_str)
    {
        return normalize_effort(raw, "low");
    }
    let value = cfg
        .get("ai")
        .and_then(|ai| ai.get("reasoning_effort"))
        .and_then(Value::as_str)
        .unwrap_or("low")
        .trim()
        .to_string();
    match value.as_str() {
        "none" => None,
        "medium" | "high" => Some(value),
        _ => Some("low".to_string()),
    }
}

pub fn read_model_config(config_path: &Path, section_name: &str) -> ModelConfig {
    let cfg = load_config(config_path);
    model_config_from_value(&cfg, section_name)
}

pub fn require_model_config(
    config_path: &Path,
    section_name: &str,
    label: &str,
) -> Result<ModelConfig, String> {
    let cfg = read_model_config(config_path, section_name);
    if cfg.base_url.is_empty() {
        return Err(format!("请先在 AI 设置中配置{label} Base URL"));
    }
    if !(cfg.base_url.starts_with("http://") || cfg.base_url.starts_with("https://")) {
        return Err(format!("{label} Base URL 需以 http:// 或 https:// 开头"));
    }
    if cfg.model.is_empty() {
        return Err(format!("请先在 AI 设置中配置{label}名称"));
    }
    Ok(cfg)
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
