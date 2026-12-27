use crate::model_client::ChatMessage;

/// 最近携带给主模型的来回数（每个来回包含用户与 AI 各一条消息）。
pub const RECENT_EXCHANGES: usize = 5;
/// 最近携带给主模型的消息上限（用户 + AI）。
pub const RECENT_MESSAGE_LIMIT: usize = RECENT_EXCHANGES * 2;

pub const BASE_ROLEPLAY_PROMPT: &str = "你正在进行角色扮演对话。请始终以指定角色的身份、语气和视角回应，不要脱离角色，不要代替用户发言，不要引入旁白或其他角色。";

/// 内置默认控制规则（Skill）：与仓库中的外部 Skill 文件为同一份内容。
pub const DEFAULT_SKILL: &str = include_str!("../../skills/tfrock-control/SKILL.md");

/// 主模型系统提示的各个片段。
///
/// 顺序固定为：基础角色扮演指令 → 控制规则（Skill）→ 人设 → 世界书（可选）→
/// 记忆表规则 → 注入的记忆表内容 → 记忆表使用/冲突规则。
/// 后续功能只需填充对应字段，不需要改动组装顺序。
#[derive(Clone, Debug, Default)]
pub struct SystemPromptParts<'a> {
    pub skill: Option<&'a str>,
    pub persona: &'a str,
    pub worldbook: Option<&'a str>,
    pub memory_rules: Option<&'a str>,
    pub memory_injection: Option<&'a str>,
    pub memory_conflict_rules: Option<&'a str>,
}

fn push_section(out: &mut String, title: &str, body: &str) {
    let body = body.trim();
    if body.is_empty() {
        return;
    }
    if !out.is_empty() {
        out.push_str("\n\n");
    }
    out.push('【');
    out.push_str(title);
    out.push_str("】\n");
    out.push_str(body);
}

pub fn build_system_prompt(parts: &SystemPromptParts) -> String {
    let mut out = String::from(BASE_ROLEPLAY_PROMPT);
    push_section(&mut out, "控制规则", parts.skill.unwrap_or(""));
    push_section(&mut out, "人设", parts.persona);
    push_section(&mut out, "世界书", parts.worldbook.unwrap_or(""));
    push_section(&mut out, "记忆表规则", parts.memory_rules.unwrap_or(""));
    push_section(&mut out, "记忆表内容", parts.memory_injection.unwrap_or(""));
    push_section(&mut out, "记忆表使用说明", parts.memory_conflict_rules.unwrap_or(""));
    out
}

/// 组装记忆模型整理请求的 `(system, user)` 提示词。
///
/// 固定规则不使用可编辑的控制规则（Skill）；表规则与注入快照来自共享记忆层。
pub fn build_memory_update_prompt(
    table_rules: &str,
    injection_snapshot: &str,
    recent_messages: &str,
) -> (String, String) {
    let mut system = String::from(crate::memory::MEMORY_MODEL_FIXED_RULES);
    push_section(&mut system, "九张核心记忆表规则", table_rules);
    let snapshot = if injection_snapshot.trim().is_empty() {
        "（当前没有按参考窗口关键词命中的记忆表内容；需要时请用 table_list / table_describe / table_read 查询。）"
    } else {
        injection_snapshot
    };
    push_section(&mut system, "当前记忆表快照（按参考窗口关键词匹配生成）", snapshot);
    let user = format!(
        "【最近参考层消息】\n{}\n\n请依据以上固定规则、九张记忆表规则与最近参考层消息，使用工具增量整理本会话记忆表；完成后输出简短中文摘要。",
        recent_messages.trim()
    );
    (system, user)
}

/// 只保留最近 5 个来回（最多 10 条消息）用于主模型请求。
pub fn conversation_window(messages: &[ChatMessage]) -> &[ChatMessage] {
    if messages.len() <= RECENT_MESSAGE_LIMIT {
        messages
    } else {
        &messages[messages.len() - RECENT_MESSAGE_LIMIT..]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(role: &str, content: &str) -> ChatMessage {
        ChatMessage::new(role, content)
    }

    #[test]
    fn system_prompt_orders_base_skill_persona_worldbook_then_memory_sections() {
        let prompt = build_system_prompt(&SystemPromptParts {
            skill: Some("控制规则内容"),
            persona: "  人设内容  ",
            worldbook: Some("世界书内容"),
            memory_rules: Some("记忆表规则内容"),
            memory_injection: Some("记忆表内容"),
            memory_conflict_rules: Some("冲突规则内容"),
        });
        assert!(prompt.starts_with(BASE_ROLEPLAY_PROMPT));
        let positions = [
            "控制规则内容",
            "人设内容",
            "世界书内容",
            "记忆表规则内容",
            "记忆表内容",
            "冲突规则内容",
        ]
        .map(|needle| prompt.find(needle).unwrap());
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]), "{positions:?}");
        assert!(prompt.contains("【人设】\n人设内容"));
        assert!(prompt.contains("【世界书】\n世界书内容"));
    }

    #[test]
    fn system_prompt_omits_empty_optional_sections() {
        let prompt = build_system_prompt(&SystemPromptParts {
            persona: "只有人设",
            ..Default::default()
        });
        assert_eq!(prompt, format!("{BASE_ROLEPLAY_PROMPT}\n\n【人设】\n只有人设"));

        let no_worldbook = build_system_prompt(&SystemPromptParts {
            persona: "人设",
            worldbook: Some("   "),
            ..Default::default()
        });
        assert!(!no_worldbook.contains("世界书"));
        assert!(!no_worldbook.contains("控制规则"));
        assert!(!no_worldbook.contains("记忆表"));

        // 世界书存在时排在全部记忆表片段之前。
        let with_memory = build_system_prompt(&SystemPromptParts {
            persona: "人设",
            worldbook: Some("世界"),
            memory_rules: Some("规则"),
            ..Default::default()
        });
        assert!(with_memory.find("人设").unwrap() < with_memory.find("世界").unwrap());
        assert!(with_memory.find("世界").unwrap() < with_memory.find("规则").unwrap());
    }

    #[test]
    fn default_skill_constant_equals_repository_skill_file() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../skills/tfrock-control/SKILL.md");
        let file = std::fs::read_to_string(path).unwrap();
        assert_eq!(DEFAULT_SKILL, file);
        assert!(DEFAULT_SKILL.contains("性爱"));
        assert!(DEFAULT_SKILL.contains("10–20"));
        assert!(DEFAULT_SKILL.contains("25–35"));
        assert!(DEFAULT_SKILL.contains("40–50"));
        assert!(DEFAULT_SKILL.contains("loop=true"));
        assert!(DEFAULT_SKILL.contains("MCP"));
        assert!(DEFAULT_SKILL.contains("记忆表"));
        // 记忆表规则属于固定系统提示，默认 Skill 只包含玩具控制规则。
        assert!(!DEFAULT_SKILL.contains("table_upsert"));
        assert!(!DEFAULT_SKILL.contains("table_delete"));
    }

    #[test]
    fn conversation_window_keeps_last_ten_messages() {
        let all: Vec<ChatMessage> = (1..=15)
            .map(|i| msg(if i % 2 == 0 { "assistant" } else { "user" }, &format!("m{i}")))
            .collect();
        let window = conversation_window(&all);
        assert_eq!(window.len(), 10);
        assert_eq!(window[0].content, "m6");
        assert_eq!(window[9].content, "m15");

        let short: Vec<ChatMessage> = (1..=10).map(|i| msg("user", &format!("s{i}"))).collect();
        assert_eq!(conversation_window(&short), short.as_slice());

        let eleven: Vec<ChatMessage> = (1..=11).map(|i| msg("user", &format!("e{i}"))).collect();
        let window = conversation_window(&eleven);
        assert_eq!(window.len(), 10);
        assert_eq!(window[0].content, "e2");
        assert!(conversation_window(&[]).is_empty());
    }
}
