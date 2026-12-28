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

fn data_dir_from(override_dir: Option<PathBuf>) -> PathBuf {
    match override_dir {
        Some(path) if !path.as_os_str().is_empty() => path,
        _ => install_dir(),
    }
}

/// 数据目录：默认在可执行文件旁；设置 `TFROCK_DATA_DIR` 时改用该目录（用于隔离冒烟/测试）。
pub fn data_dir() -> PathBuf {
    data_dir_from(
        std::env::var_os("TFROCK_DATA_DIR")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from),
    )
}

pub fn default_config_path() -> PathBuf {
    data_dir().join("config.json")
}

pub fn default_ai_db_path() -> PathBuf {
    data_dir().join("ai.db")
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

/// 读取界面主题偏好：light / dark / system，默认跟随系统。
pub fn read_theme(path: &Path) -> String {
    load_config(path)
        .get("appearance")
        .and_then(|value| value.get("theme"))
        .and_then(Value::as_str)
        .filter(|value| matches!(*value, "light" | "dark" | "system"))
        .unwrap_or("system")
        .to_string()
}

/// 保存界面主题偏好。
pub fn set_theme(path: &Path, theme: &str) -> Result<(), String> {
    if !matches!(theme, "light" | "dark" | "system") {
        return Err("主题只能是 light、dark 或 system".to_string());
    }
    update_config(path, &json!({ "appearance": { "theme": theme } }))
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
    use std::sync::Mutex;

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
    fn theme_defaults_to_system_and_validates() {
        let dir = std::env::temp_dir().join(format!(
            "tfrock-theme-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        assert_eq!(read_theme(&path), "system");
        set_theme(&path, "dark").unwrap();
        assert_eq!(read_theme(&path), "dark");
        set_theme(&path, "light").unwrap();
        assert_eq!(read_theme(&path), "light");
        assert!(set_theme(&path, "neon").is_err());
        assert_eq!(read_theme(&path), "light");
        let _ = std::fs::remove_dir_all(&dir);
    }

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn default_paths_live_beside_the_executable() {
        let _guard = ENV_LOCK.lock().unwrap();
        std::env::remove_var("TFROCK_DATA_DIR");
        let exe_dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        assert_eq!(default_config_path(), exe_dir.join("config.json"));
        assert_eq!(default_ai_db_path(), exe_dir.join("ai.db"));
    }

    #[test]
    fn data_dir_override_redirects_config_and_ai_database() {
        let _guard = ENV_LOCK.lock().unwrap();
        let temp = std::env::temp_dir().join("tfrock-data-dir-override");
        std::env::set_var("TFROCK_DATA_DIR", &temp);
        assert_eq!(data_dir(), temp);
        assert_eq!(default_config_path(), temp.join("config.json"));
        assert_eq!(default_ai_db_path(), temp.join("ai.db"));

        std::env::remove_var("TFROCK_DATA_DIR");
        std::env::set_var("TFROCK_DATA_DIR", "");
        let exe_dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf();
        assert_eq!(data_dir(), exe_dir);

        std::env::set_var("TFROCK_DATA_DIR", &temp);
        std::env::remove_var("TFROCK_DATA_DIR");
        assert_eq!(data_dir_from(Some(temp.clone())), temp);
        assert_eq!(data_dir_from(None), exe_dir);
    }
}
