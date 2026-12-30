//! 敏感信息存储接缝：桌面端用 DPAPI、Android 端用 Keystore 提供平台实现。
//! 未注册平台实现时退回进程内内存存储（测试用，不落盘）。

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};

pub trait SecretStore: Send + Sync {
    fn get_secret(&self, config_path: &str, name: &str) -> Option<String>;
    fn set_secret(
        &self,
        config_path: &str,
        name: &str,
        value: Option<&str>,
    ) -> Result<(), String>;
}

static PLATFORM_STORE: LazyLock<Mutex<Option<Arc<dyn SecretStore>>>> =
    LazyLock::new(|| Mutex::new(None));
static MEMORY_STORE: LazyLock<Mutex<HashMap<(String, String), String>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// 注册当前平台的敏感信息存储实现（应用启动时调用一次）。
pub fn set_platform_store(store: Arc<dyn SecretStore>) {
    *PLATFORM_STORE.lock().unwrap() = Some(store);
}

fn path_key(config_path: &Path) -> String {
    config_path.to_string_lossy().into_owned()
}

/// 读取敏感信息；缺失或为空时返回 `None`。
pub fn get(config_path: &Path, name: &str) -> Option<String> {
    let path = path_key(config_path);
    if let Some(store) = PLATFORM_STORE.lock().unwrap().clone() {
        return store
            .get_secret(&path, name)
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
    }
    MEMORY_STORE
        .lock()
        .unwrap()
        .get(&(path, name.to_string()))
        .cloned()
        .filter(|value| !value.is_empty())
}

/// 保存敏感信息；`None` 或空白字符串表示删除。
pub fn set(config_path: &Path, name: &str, value: Option<&str>) -> Result<(), String> {
    let path = path_key(config_path);
    let cleaned = value.map(str::trim).filter(|value| !value.is_empty());
    if let Some(store) = PLATFORM_STORE.lock().unwrap().clone() {
        return store.set_secret(&path, name, cleaned);
    }
    let mut map = MEMORY_STORE.lock().unwrap();
    match cleaned {
        Some(value) => {
            map.insert((path, name.to_string()), value.to_string());
        }
        None => {
            map.remove(&(path, name.to_string()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_store_round_trips_and_clears() {
        let path = Path::new("secrets-test-config.json");
        set(path, "sample", Some(" value ")).unwrap();
        assert_eq!(get(path, "sample").as_deref(), Some("value"));
        set(path, "sample", None).unwrap();
        assert_eq!(get(path, "sample"), None);
    }
}
