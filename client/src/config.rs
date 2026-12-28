use std::path::Path;

use serde_json::{json, Value};

use crate::context::DEFAULT_CONTEXT_BUDGET;
use crate::prompts::{BASE_ROLEPLAY_PROMPT, DEFAULT_SKILL};
use crate::settings::load_config;

pub const DEFAULT_AUTO_INTERVAL_LAYERS: u64 = 2;
pub const DEFAULT_AUTO_REF_LAYERS: u64 = 3;

pub struct ModelConfig {
    pub base_url: String,
    pub model: String,
    pub api_key: String,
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
