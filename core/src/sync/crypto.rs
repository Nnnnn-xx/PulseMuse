//! 同步文件加密：AES-256-GCM，密钥由同步密码经 PBKDF2-HMAC-SHA256 派生。
//! 远端只保存带版本号的加密信封，服务端无法直接读取明文。

use std::num::NonZeroU32;

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const SYNC_FORMAT: &str = "pulsemuse-sync";
pub const SYNC_VERSION: u32 = 1;
const KDF: &str = "pbkdf2-hmac-sha256";
const ITERATIONS: u32 = 100_000;
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;
const AAD: &[u8] = b"pulsemuse-sync-v1";

#[derive(Serialize, Deserialize)]
struct Envelope {
    format: String,
    version: u32,
    kdf: String,
    iterations: u32,
    salt: String,
    nonce: String,
    ciphertext: String,
}

fn derive_key(password: &str, salt: &[u8], iterations: u32) -> Result<[u8; 32], String> {
    let iterations =
        NonZeroU32::new(iterations).ok_or_else(|| "同步文件加密参数无效".to_string())?;
    let mut key = [0u8; 32];
    ring::pbkdf2::derive(
        ring::pbkdf2::PBKDF2_HMAC_SHA256,
        iterations,
        salt,
        password.as_bytes(),
        &mut key,
    );
    Ok(key)
}

/// 把 JSON 明文加密为带版本号的同步信封字节。
pub fn encrypt_json(password: &str, value: &Value) -> Result<Vec<u8>, String> {
    let plaintext =
        serde_json::to_vec(value).map_err(|e| format!("序列化同步数据失败：{e}"))?;
    let mut salt = [0u8; SALT_LEN];
    let mut nonce_bytes = [0u8; NONCE_LEN];
    let mut rng = rand::rngs::OsRng;
    rng.fill_bytes(&mut salt);
    rng.fill_bytes(&mut nonce_bytes);
    let key = derive_key(password, &salt, ITERATIONS)?;
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|_| "初始化同步加密失败".to_string())?;
    let ciphertext = cipher
        .encrypt(
            Nonce::from_slice(&nonce_bytes),
            Payload {
                msg: &plaintext,
                aad: AAD,
            },
        )
        .map_err(|_| "加密同步数据失败".to_string())?;
    let envelope = Envelope {
        format: SYNC_FORMAT.to_string(),
        version: SYNC_VERSION,
        kdf: KDF.to_string(),
        iterations: ITERATIONS,
        salt: BASE64.encode(salt),
        nonce: BASE64.encode(nonce_bytes),
        ciphertext: BASE64.encode(ciphertext),
    };
    serde_json::to_vec(&envelope).map_err(|e| format!("序列化同步信封失败：{e}"))
}

/// 解密同步信封；密码错误或文件损坏时返回错误，调用方不得覆盖远端。
pub fn decrypt_json(password: &str, bytes: &[u8]) -> Result<Value, String> {
    let envelope: Envelope =
        serde_json::from_slice(bytes).map_err(|_| "同步文件格式无效".to_string())?;
    if envelope.format != SYNC_FORMAT {
        return Err("同步文件格式无效".to_string());
    }
    if envelope.version != SYNC_VERSION {
        return Err(format!("不支持的同步文件版本：{}", envelope.version));
    }
    if envelope.kdf != KDF {
        return Err("不支持的同步加密算法".to_string());
    }
    if envelope.iterations == 0 || envelope.iterations > 2_000_000 {
        return Err("同步文件加密参数无效".to_string());
    }
    let salt = BASE64
        .decode(&envelope.salt)
        .map_err(|_| "同步文件格式无效".to_string())?;
    let nonce_bytes = BASE64
        .decode(&envelope.nonce)
        .map_err(|_| "同步文件格式无效".to_string())?;
    if nonce_bytes.len() != NONCE_LEN {
        return Err("同步文件格式无效".to_string());
    }
    let ciphertext = BASE64
        .decode(&envelope.ciphertext)
        .map_err(|_| "同步文件格式无效".to_string())?;
    let key = derive_key(password, &salt, envelope.iterations)?;
    let cipher = Aes256Gcm::new_from_slice(&key)
        .map_err(|_| "初始化同步解密失败".to_string())?;
    let plaintext = cipher
        .decrypt(
            Nonce::from_slice(&nonce_bytes),
            Payload {
                msg: &ciphertext,
                aad: AAD,
            },
        )
        .map_err(|_| "同步密码错误或远端文件已损坏".to_string())?;
    serde_json::from_slice(&plaintext).map_err(|_| "同步文件内容无效".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn encrypt_then_decrypt_round_trips_and_hides_plaintext() {
        let value = json!({"item": "skill", "content": {"skill": "秘密规则"}});
        let bytes = encrypt_json("pw", &value).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains("秘密规则"));
        assert_eq!(decrypt_json("pw", &bytes).unwrap(), value);
    }

    #[test]
    fn wrong_password_fails_authentication() {
        let value = json!({"item": "skill", "content": {"skill": "秘密规则"}});
        let bytes = encrypt_json("correct", &value).unwrap();
        let err = decrypt_json("wrong", &bytes).unwrap_err();
        assert!(err.contains("同步密码错误"), "{err}");
    }

    #[test]
    fn tampered_ciphertext_fails_authentication() {
        let value = json!({"item": "skill"});
        let bytes = encrypt_json("pw", &value).unwrap();
        let mut envelope: Value = serde_json::from_slice(&bytes).unwrap();
        let mut ciphertext = BASE64
            .decode(envelope["ciphertext"].as_str().unwrap())
            .unwrap();
        ciphertext[0] ^= 0xff;
        envelope["ciphertext"] = json!(BASE64.encode(ciphertext));
        let tampered = serde_json::to_vec(&envelope).unwrap();
        assert!(decrypt_json("pw", &tampered).is_err());
    }
}
