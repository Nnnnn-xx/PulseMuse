use std::path::{Path, PathBuf};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN,
};

fn secret_path(config_path: &Path) -> PathBuf {
    config_path.with_file_name("sync_secret.dat")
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

/// 用当前 Windows 用户的 DPAPI 加密保存同步密码；空密码会删除已保存文件。
pub fn save_sync_password(config_path: &Path, password: &str) -> Result<(), String> {
    let path = secret_path(config_path);
    if password.trim().is_empty() {
        if path.exists() {
            std::fs::remove_file(&path).map_err(|e| format!("删除同步密码失败：{e}"))?;
        }
        return Ok(());
    }
    let input = blob(password.as_bytes());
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
        .map_err(|e| format!("加密同步密码失败：{e}"))?;
    }
    let encrypted = take_blob(output);
    std::fs::write(&path, encrypted).map_err(|e| format!("保存同步密码失败：{e}"))
}

/// 读取当前 Windows 用户加密保存的同步密码；缺失或损坏时返回空字符串。
pub fn load_sync_password(config_path: &Path) -> String {
    let path = secret_path(config_path);
    let Ok(encrypted) = std::fs::read(&path) else {
        return String::new();
    };
    if encrypted.is_empty() {
        return String::new();
    }
    let input = blob(&encrypted);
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
        return String::new();
    }
    String::from_utf8(take_blob(output)).unwrap_or_default()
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
}
