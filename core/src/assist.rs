use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use serde_json::{json, Value};

use crate::model_client::{ChatMessage, ChatRequest, ModelClient};

pub struct AssistModel<'a> {
    pub base_url: &'a str,
    pub model: &'a str,
    pub api_key: &'a str,
    pub reasoning_effort: Option<String>,
}

enum AssistKind {
    Persona,
    Worldbook,
    UserCard,
}

impl AssistKind {
    fn parse(raw: &str) -> Result<Self, String> {
        match raw {
            "persona" => Ok(Self::Persona),
            "worldbook" => Ok(Self::Worldbook),
            "user_card" => Ok(Self::UserCard),
            _ => Err("未知的辅助写作类型".into()),
        }
    }

    fn label(&self) -> &'static str {
        match self {
            Self::Persona => "人设卡",
            Self::Worldbook => "世界书",
            Self::UserCard => "主角卡",
        }
    }

    fn default_name(&self) -> &'static str {
        match self {
            Self::Persona => "AI 生成人设",
            Self::Worldbook => "AI 生成世界书",
            Self::UserCard => "AI 生成主角卡",
        }
    }

    fn system_prompt(&self) -> &'static str {
        match self {
            Self::Persona => "你是角色扮演用的人设卡写作助手。根据用户要求或现有草稿，写出可直接用于角色扮演的人设卡。只输出一个 JSON 对象，格式为 {\"name\":\"简短名称\",\"content\":\"完整人设内容\"}，不要输出 JSON 以外的文字。content 使用第二人称“你是……”描述角色身份、外貌、性格、说话风格、与用户的关系、行为边界；不要编造真实人物，不涉及未成年人性内容。",
            Self::Worldbook => "你是角色扮演用的世界书写作助手。根据用户要求或现有草稿，写出可直接用于角色扮演的世界观设定。只输出一个 JSON 对象，格式为 {\"name\":\"简短名称\",\"content\":\"完整世界书内容\"}，不要输出 JSON 以外的文字。content 描述世界背景、地点、规则、氛围、角色与用户的关系；不要编造真实人物，不涉及未成年人性内容。",
            Self::UserCard => "你是角色扮演用的主角卡写作助手。根据用户要求或现有草稿，写出可直接用于角色扮演的主角设定。只输出一个 JSON 对象，格式为 {\"name\":\"简短名称\",\"content\":\"完整主角卡内容\"}，不要输出 JSON 以外的文字。content 描述主角的姓名、外貌、性格、身份、与角色的关系等；不要编造真实人物，不涉及未成年人性内容。",
        }
    }
}

pub fn assist_write(
    model_client: &dyn ModelClient,
    model: AssistModel<'_>,
    kind: &str,
    name: &str,
    content: &str,
    request: &str,
) -> Result<Value, String> {
    let kind = AssistKind::parse(kind)?;
    let request = request.trim();
    let content = content.trim();
    if request.is_empty() && content.is_empty() {
        return Err("请先输入写作要求或现有内容".into());
    }
    let user_prompt = format!(
        "类型：{}\n现有名称：{}\n现有内容：{}\n用户要求：{}",
        kind.label(),
        name.trim(),
        content,
        if request.is_empty() {
            "请润色并扩写现有内容，保持原有设定。"
        } else {
            request
        }
    );
    let cancel = Arc::new(AtomicBool::new(false));
    let result = model_client.chat_stream(
        ChatRequest {
            base_url: model.base_url.to_string(),
            model: model.model.to_string(),
            api_key: model.api_key.to_string(),
            messages: vec![
                ChatMessage::system(kind.system_prompt()),
                ChatMessage::new("user", user_prompt),
            ],
            tools: Vec::new(),
            reasoning_effort: model.reasoning_effort,
        },
        cancel,
        &mut |_| {},
    )?;
    let raw = result.content.trim();
    if raw.is_empty() {
        return Err("AI 未返回有效内容".into());
    }
    let (out_name, out_content) = parse_assist_json(raw, name.trim(), kind.default_name());
    if out_content.trim().is_empty() {
        return Err("AI 未返回有效内容".into());
    }
    Ok(json!({"name": out_name, "content": out_content}))
}

fn parse_assist_json(raw: &str, fallback_name: &str, default_name: &str) -> (String, String) {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .unwrap_or(trimmed);
    let cleaned = stripped.strip_suffix("```").unwrap_or(stripped).trim();
    let candidate = match (cleaned.find('{'), cleaned.rfind('}')) {
        (Some(start), Some(end)) if end > start => &cleaned[start..=end],
        _ => cleaned,
    };
    if let Ok(value) = serde_json::from_str::<Value>(candidate) {
        let name = value
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(fallback_name);
        let content = value
            .get("content")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        if !content.is_empty() {
            let name = if name.is_empty() { default_name } else { name };
            return (name.to_string(), content.to_string());
        }
    }
    let name = if fallback_name.is_empty() {
        default_name.to_string()
    } else {
        fallback_name.to_string()
    };
    (name, cleaned.trim().to_string())
}

