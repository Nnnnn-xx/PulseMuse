//! 上下文用量估算（纯逻辑）。
//!
//! 估算规则：CJK 字符按 1 token/字；其他字符按 4 字符/token，并向上取整
//! （`ceil(other_chars / 4)`），即每 4 个非 CJK 字符计 1 token，余数也计 1 token。
//! 该估算只用于客户端预算控制与用量展示，不代表模型真实分词结果。

/// 默认上下文预算（tokens）：客户端估算上限，不是模型真实上下文窗口。
pub const DEFAULT_CONTEXT_BUDGET: u64 = 500_000;

/// 判断字符是否按 CJK 规则（约 1 token/字）估算。
///
/// 覆盖汉字（含扩展区）、日文假名、韩文音节、CJK 标点与全角字符。
pub fn is_cjk(ch: char) -> bool {
    matches!(
        ch as u32,
        0x3000..=0x303F
            | 0x3040..=0x30FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xAC00..=0xD7AF
            | 0xF900..=0xFAFF
            | 0xFF00..=0xFFEF
            | 0x20000..=0x2FA1F
    )
}

/// 估算文本 tokens：CJK 字符各 1 token；其余字符按 4 字符/token 向上取整。
pub fn estimate_tokens(text: &str) -> usize {
    let mut cjk = 0usize;
    let mut other = 0usize;
    for ch in text.chars() {
        if is_cjk(ch) {
            cjk += 1;
        } else {
            other += 1;
        }
    }
    cjk + other.div_ceil(4)
}

/// 文本字符数（Unicode scalar value 数），用于用量分段明细。
pub fn char_count(text: &str) -> usize {
    text.chars().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cjk_characters_count_one_token_each() {
        assert_eq!(estimate_tokens(""), 0);
        assert_eq!(estimate_tokens("你好世界"), 4);
        assert_eq!(estimate_tokens("こんにちは"), 5);
        assert_eq!(estimate_tokens("안녕하세요"), 5);
        assert_eq!(estimate_tokens("你好，世界！"), 6); // 含全角标点
    }

    #[test]
    fn non_cjk_characters_round_up_every_four_chars() {
        assert_eq!(estimate_tokens("a"), 1);
        assert_eq!(estimate_tokens("abcd"), 1);
        assert_eq!(estimate_tokens("abcde"), 2);
        assert_eq!(estimate_tokens("abcdefgh"), 2);
        assert_eq!(estimate_tokens("abcdefghi"), 3);
        // 换行与空格也按普通字符计入。
        assert_eq!(estimate_tokens("ab\ncd"), 2);
    }

    #[test]
    fn mixed_text_adds_cjk_and_rounding_separately() {
        assert_eq!(estimate_tokens("你好abcd"), 2 + 1);
        assert_eq!(estimate_tokens("你好abc"), 2 + 1);
        assert_eq!(estimate_tokens("你好abcde"), 2 + 2);
        assert_eq!(estimate_tokens("a你b好c"), 2 + 1);
    }

    #[test]
    fn char_count_counts_unicode_scalars() {
        assert_eq!(char_count(""), 0);
        assert_eq!(char_count("你好abc"), 5);
        assert_eq!(char_count("😀"), 1);
    }
}
