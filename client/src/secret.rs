use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use pulsemuse_core::secrets::{self, SecretStore};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN,
};

const SECRETS_FILE: &str = "secrets.dat";
const LEGACY_SYNC_FILE: &str = "sync_secret.dat";
const SYNC_PASSWORD_SECRET: &str = "sync_password";

fn secrets_path(config_path: &Path) -> PathBuf {
    config_path.with_file_name(SECRETS_FILE)
}

fn legacy_sync_path(config_path: &Path) -> PathBuf {
    config_path.with_file_name(LEGACY_SYNC_FILE)
}

fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr() as *mut u8,
    }
}

fn take_blob(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    if out.pbData.is_null() || out.cbData == 0 {
        return Vec::new();
    }
    let bytes = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
    unsafe {
        LocalFree(HLOCAL(out.pbData as *mut core::ffi::c_void));
    }
    bytes
}

fn protect(data: &[u8]) -> Result<Vec<u8>, String> {
    let input = blob(data);
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptProtectData(
            &input,
            PCWSTR::null(),
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
        .map_err(|e| format!("加密敏感信息失败：{e}"))?;
    }
    Ok(take_blob(output))
}

fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
    if data.is_empty() {
        return None;
    }
    let input = blob(data);
    let mut output = CRYPT_INTEGER_BLOB::default();
    let result = unsafe {
        CryptUnprotectData(
            &input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if result.is_err() {
        return None;
    }
    Some(take_blob(output))
}

fn read_secret_map(path: &Path) -> BTreeMap<String, String> {
    let Ok(encrypted) = std::fs::read(path) else {
        return BTreeMap::new();
    };
    let Some(plain) = unprotect(&encrypted) else {
        return BTreeMap::new();
    };
    serde_json::from_slice(&plain).unwrap_or_default()
}

fn write_secret_map(path: &Path, map: &BTreeMap<String, String>) -> Result<(), String> {
    if map.is_empty() {
        if path.exists() {
            std::fs::remove_file(path).map_err(|e| format!("删除敏感信息失败：{e}"))?;
        }
        return Ok(());
    }
    let plain = serde_json::to_vec(map).map_err(|e| format!("序列化敏感信息失败：{e}"))?;
    let encrypted = protect(&plain)?;
    std::fs::write(path, encrypted).map_err(|e| format!("保存敏感信息失败：{e}"))
}

/// 桌面端 DPAPI 安全存储：所有敏感项加密保存在 `config.json` 同目录的 `secrets.dat`。
pub struct DpapiSecretStore;

impl SecretStore for DpapiSecretStore {
    fn get_secret(&self, config_path: &str, name: &str) -> Option<String> {
        let map = read_secret_map(&secrets_path(Path::new(config_path)));
        map.get(name).cloned().filter(|value| !value.is_empty())
    }

    fn set_secret(
        &self,
        config_path: &str,
        name: &str,
        value: Option<&str>,
    ) -> Result<(), String> {
        let path = secrets_path(Path::new(config_path));
        let mut map = read_secret_map(&path);
        match value {
            Some(value) => {
                map.insert(name.to_string(), value.to_string());
            }
            None => {
                map.remove(name);
            }
        }
        write_secret_map(&path, &map)
    }
}

/// 注册桌面端 DPAPI 安全存储；必须在读取配置前调用。
pub fn register() {
    secrets::set_platform_store(Arc::new(DpapiSecretStore));
}

/// 用当前 Windows 用户的 DPAPI 加密保存同步密码；空密码会删除已保存项。
pub fn save_sync_password(config_path: &Path, password: &str) -> Result<(), String> {
    let value = if password.trim().is_empty() {
        None
    } else {
        Some(password)
    };
    secrets::set(config_path, SYNC_PASSWORD_SECRET, value)?;
    let legacy = legacy_sync_path(config_path);
    if legacy.exists() {
        let _ = std::fs::remove_file(&legacy);
    }
    Ok(())
}

/// 读取当前 Windows 用户加密保存的同步密码；兼容并迁移旧版 `sync_secret.dat`。
pub fn load_sync_password(config_path: &Path) -> String {
    if let Some(value) = secrets::get(config_path, SYNC_PASSWORD_SECRET) {
        return value;
    }
    let legacy = legacy_sync_path(config_path);
    let Ok(encrypted) = std::fs::read(&legacy) else {
        return String::new();
    };
    let Some(plain) = unprotect(&encrypted) else {
        return String::new();
    };
    let password = String::from_utf8(plain).unwrap_or_default();
    if !password.is_empty() {
        let _ = secrets::set(config_path, SYNC_PASSWORD_SECRET, Some(&password));
        let _ = std::fs::remove_file(&legacy);
    }
    password
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_sync_password_and_clears_empty() {
        let dir = std::env::temp_dir().join(format!("pulsemuse-secret-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.json");
        save_sync_password(&config, "secret-123").unwrap();
        assert_eq!(load_sync_password(&config), "secret-123");
        save_sync_password(&config, "").unwrap();
        assert_eq!(load_sync_password(&config), "");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrates_legacy_sync_secret_file() {
        let dir = std::env::temp_dir().join(format!(
            "pulsemuse-secret-legacy-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.json");
        let legacy = legacy_sync_path(&config);
        std::fs::write(&legacy, protect(b"old-pass").unwrap()).unwrap();
        assert_eq!(load_sync_password(&config), "old-pass");
        assert!(!legacy.exists());
        assert_eq!(load_sync_password(&config), "old-pass");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
