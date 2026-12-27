use std::path::{Path, PathBuf};

use serde_json::{json, Value};

/// 安装目录：可执行文件所在目录；取不到时退回当前工作目录。
fn install_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(|parent| parent.to_path_buf()))
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn default_config_path() -> PathBuf {
    install_dir().join("config.json")
}

pub fn default_ai_db_path() -> PathBuf {
    install_dir().join("ai.db")
}

pub fn load_config(path: &Path) -> Value {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null)
}

fn merge(dst: &mut Value, patch: &Value) {
    match (dst, patch) {
        (Value::Object(dst_map), Value::Object(patch_map)) => {
            for (key, value) in patch_map {
                match dst_map.get_mut(key) {
                    Some(existing) => merge(existing, value),
                    None => {
                        dst_map.insert(key.clone(), value.clone());
                    }
                }
            }
        }
        (dst, patch) => *dst = patch.clone(),
    }
}

/// 读取现有配置，把 patch 递归合并进去后写回，保留不相关的配置字段。
pub fn update_config(path: &Path, patch: &Value) -> Result<(), String> {
    let mut current = load_config(path);
    if !current.is_object() {
        current = json!({});
    }
    merge(&mut current, patch);
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("创建配置目录失败：{e}"))?;
        }
    }
    let text =
        serde_json::to_string_pretty(&current).map_err(|e| format!("序列化配置失败：{e}"))?;
    std::fs::write(path, text).map_err(|e| format!("写入配置失败：{e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn update_config_merges_nested_keys_without_clobbering() {
        let dir = std::env::temp_dir().join(format!(
            "tfrock-settings-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");

        update_config(&path, &json!({"port": 8765, "api_key": "service-key-123"})).unwrap();
        update_config(
            &path,
            &json!({"ai": {"main_model": {"base_url": "u", "model": "m", "api_key": "k"}}}),
        )
        .unwrap();
        update_config(&path, &json!({"port": 8766})).unwrap();

        let cfg = load_config(&path);
        assert_eq!(cfg["port"], 8766);
        assert_eq!(cfg["api_key"], "service-key-123");
        assert_eq!(cfg["ai"]["main_model"]["model"], "m");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn default_paths_live_beside_the_executable() {
        let exe_dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        assert_eq!(default_config_path(), exe_dir.join("config.json"));
        assert_eq!(default_ai_db_path(), exe_dir.join("ai.db"));
    }
}
