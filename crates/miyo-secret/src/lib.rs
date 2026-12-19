//! 环境变量加密存储（M11）。
//!
//! 使用 AES-256-GCM：随机 32 字节主密钥保存在
//! `{data_dir}/Miyo/master.key`（权限 0600，与数据库同目录），每次加密
//! 生成随机 12 字节 nonce，输出格式 `base64(nonce):base64(ciphertext||tag)`。
//! 兼容性：非加密格式（无 `:` / nonce 非 12 字节）原样返回（旧版本明文
//! 数据容错）；明确加密格式但解密失败（主密钥丢失/更换、密文损坏）返回
//! `SecretError::DecryptionFailed`，由上层提示用户，避免把 base64 密文当
//! 明文继续解析导致环境变量静默丢失。

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use base64::Engine;
use rand::Rng as _;
use std::path::PathBuf;
use std::sync::OnceLock;

/// 加密相关错误。
#[derive(Debug, thiserror::Error)]
pub enum SecretError {
    #[error("密钥文件不可用：{0}")]
    IoError(std::io::Error),
    #[error("非法的密钥文件内容（应为 32 字节 Base64）")]
    InvalidKey,
    #[error("密文格式损坏")]
    InvalidCiphertext,
    #[error("解密失败：主密钥不匹配或密文已损坏")]
    DecryptionFailed,
}

pub type Result<T> = std::result::Result<T, SecretError>;

/// 主密钥（32 字节）。
#[derive(Clone)]
pub struct MasterKey([u8; 32]);

/// 数据目录（与 miyo-storage::db::data_dir 一致：Windows 上同为 Roaming，
/// 保证 master.key 与 miyo.db 同树，用户整目录备份不会漏密钥）。
/// 可覆盖（`MIYO_DATA_DIR` / bootstrap 文件），见 `miyo_core::paths`；
/// 无覆盖时保持历史行为（固定 `Miyo`，无 -dev 后缀——dev 的库在
/// Miyo-dev 而密钥在此，改动会 orphan 现有密钥，故维持原样）。
pub fn data_dir() -> PathBuf {
    miyo_core::paths::data_dir_override().unwrap_or_else(|| {
        dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Miyo")
    })
}

/// 旧版密钥候选（按优先级；均为品牌更名前的历史位置，仅读取并迁移）：
/// 1. `{系统数据目录}/RustFox/master.key`——更名前的统一目录（与旧库同树，Windows Roaming）；
/// 2. `{本地数据目录}/RustFox/master.key`——M11 之前的 Windows 位置（Local，
///    与库不同树）。macOS/Linux 上两者同路径，重复候选无害。
fn legacy_key_candidates() -> Vec<PathBuf> {
    [
        dirs::data_dir().map(|d| d.join("RustFox")),
        dirs::data_local_dir().map(|d| d.join("RustFox")),
    ]
    .into_iter()
    .flatten()
    .map(|d| d.join("master.key"))
    .collect()
}

fn key_path() -> PathBuf {
    data_dir().join("master.key")
}

/// 进程内主密钥缓存：环境列表的每行加解密都会取密钥，
/// 缓存避免每次一次同步磁盘 IO。密钥与进程同生命周期、不运行时轮换。
static KEY_CACHE: OnceLock<MasterKey> = OnceLock::new();

/// 首调互斥：`KEY_CACHE` 的 check-then-set 本身非原子——并行测试首次调用时
/// 两线程可同时 miss 缓存、各自生成不同密钥，`OnceLock::set` 失败方被静默丢弃
/// 却返回自己的密钥，后续加解密走缓存密钥即 `DecryptionFailed`（CI 新机无密钥
/// 文件时稳定复现，本地有文件则永远命中缓存）。持锁内二次检查，保证同一进程
/// 永远只用一把密钥。临界区仅同步文件 IO（无 await），async 上下文可直接调用。
static KEY_INIT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// 确保主密钥存在（不存在则生成并写入，权限 0600），返回主密钥。
///
/// 首次调用后进程内缓存；后续调用零磁盘开销。
pub fn ensure_master_key() -> Result<MasterKey> {
    if let Some(key) = KEY_CACHE.get() {
        return Ok(key.clone());
    }
    let _guard = KEY_INIT_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    // 持锁后二次检查：等待期间可能已有线程完成初始化。
    if let Some(key) = KEY_CACHE.get() {
        return Ok(key.clone());
    }
    let key = load_or_create_key()?;
    let _ = KEY_CACHE.set(key.clone());
    Ok(key)
}

fn load_or_create_key() -> Result<MasterKey> {
    let path = key_path();
    if path.exists() {
        return read_key_file(&path);
    }
    // 兼容更名前的历史安装（旧密钥在 RustFox 目录，Local/Roaming 两个候选都查）：
    // 复制（非移动）到统一数据目录，整目录迁移失败时用户仍可整目录手动恢复；
    // 复制失败不影响本次使用（本次用新密钥，下次重试）。
    for legacy in legacy_key_candidates() {
        if !legacy.exists() {
            continue;
        }
        let key = read_key_file(&legacy)?;
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if std::fs::copy(&legacy, &path).is_ok() {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
            }
        }
        return Ok(key);
    }

    create_and_write_key(&path)
}

/// 显式数据目录版本（用于独立进程 / 测试，不依赖环境变量读取路径）。
///
/// 不迁移旧品牌路径；生产调用仍走 [`ensure_master_key`]（保留历史迁移与
/// 进程内缓存）。
pub fn ensure_master_key_at(dir: &std::path::Path) -> Result<MasterKey> {
    let path = dir.join("master.key");
    if path.exists() {
        return read_key_file(&path);
    }
    create_and_write_key(&path)
}

fn create_and_write_key(path: &PathBuf) -> Result<MasterKey> {
    let mut key = [0u8; 32];
    rand::rng().fill_bytes(&mut key);
    let encoded = base64::engine::general_purpose::STANDARD.encode(key);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(SecretError::IoError)?;
    }
    std::fs::write(path, encoded).map_err(SecretError::IoError)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(MasterKey(key))
}

fn read_key_file(path: &PathBuf) -> Result<MasterKey> {
    let content = std::fs::read_to_string(path).map_err(SecretError::IoError)?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(content.trim())
        .map_err(|_| SecretError::InvalidKey)?;
    let arr: [u8; 32] = bytes.try_into().map_err(|_| SecretError::InvalidKey)?;
    Ok(MasterKey(arr))
}

fn cipher(key: &MasterKey) -> Aes256Gcm {
    Aes256Gcm::new(&Key::<Aes256Gcm>::from(key.0))
}

/// 加密明文，返回 `base64(nonce):base64(ciphertext||tag)`。
pub fn encrypt(key: &MasterKey, plain: &str) -> Result<String> {
    let mut nonce_bytes = [0u8; 12];
    rand::rng().fill_bytes(&mut nonce_bytes);
    let ciphertext = cipher(key)
        .encrypt(&Nonce::from(nonce_bytes), plain.as_bytes())
        .map_err(|_| SecretError::InvalidCiphertext)?;
    let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
    Ok(format!("{}:{}", b64(&nonce_bytes), b64(&ciphertext)))
}

/// 解密 `encrypt` 产物。
///
/// - 非加密格式（无 `:`、nonce 非 12 字节的 base64）：视为旧版本明文，原样返回；
/// - 明确加密格式（`base64(12B nonce):base64(ciphertext)`）但解密失败
///   （主密钥不匹配 / 密文损坏）：返回 `SecretError::DecryptionFailed`。
pub fn decrypt(key: &MasterKey, text: &str) -> Result<String> {
    let Some((nonce_b64, cipher_b64)) = text.split_once(':') else {
        return Ok(text.to_string());
    };
    let engine = base64::engine::general_purpose::STANDARD;
    let Ok(nonce) = engine.decode(nonce_b64) else {
        return Ok(text.to_string());
    };
    if nonce.len() != 12 {
        return Ok(text.to_string());
    }
    let Ok(ciphertext) = engine.decode(cipher_b64) else {
        return Err(SecretError::DecryptionFailed);
    };
    let plain = {
        // nonce 已在上方校验为 12 字节；TryFrom 按长度校验构造。
        let n = Nonce::try_from(nonce.as_slice()).map_err(|_| SecretError::DecryptionFailed)?;
        cipher(key)
            .decrypt(&n, ciphertext.as_ref())
            .map_err(|_| SecretError::DecryptionFailed)?
    };
    String::from_utf8(plain).map_err(|_| SecretError::DecryptionFailed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_key(seed: u8) -> MasterKey {
        MasterKey([seed; 32])
    }

    #[test]
    fn encrypt_decrypt_roundtrip() {
        let key = test_key(7);
        let plain = r#"{"token":"secret-123","users":3}"#;
        let enc = encrypt(&key, plain).unwrap();
        assert_ne!(enc, plain);
        assert!(enc.contains(':'));
        assert_eq!(decrypt(&key, &enc).unwrap(), plain);
    }

    #[test]
    fn ciphertext_differs_each_time() {
        let key = test_key(9);
        let a = encrypt(&key, "same").unwrap();
        let b = encrypt(&key, "same").unwrap();
        assert_ne!(a, b);
        assert_eq!(decrypt(&key, &a).unwrap(), "same");
        assert_eq!(decrypt(&key, &b).unwrap(), "same");
    }

    #[test]
    fn plaintext_passthrough_when_not_encrypted() {
        let key = test_key(1);
        let legacy = r#"{"a":"b"}"#;
        assert_eq!(decrypt(&key, legacy).unwrap(), legacy);
    }

    #[test]
    fn wrong_key_returns_decryption_failed() {
        let key = test_key(2);
        let other = test_key(3);
        let enc = encrypt(&key, "top-secret").unwrap();
        assert!(matches!(
            decrypt(&other, &enc),
            Err(SecretError::DecryptionFailed)
        ));
    }

    #[test]
    fn valid_nonce_bad_ciphertext_errors() {
        // nonce 合法（12 字节 base64）但密文段不是合法 base64 → 判定为损坏密文。
        let key = test_key(5);
        let nonce = base64::engine::general_purpose::STANDARD.encode([0u8; 12]);
        let malformed = format!("{nonce}:!!!not-base64!!!");
        assert!(matches!(
            decrypt(&key, &malformed),
            Err(SecretError::DecryptionFailed)
        ));
    }

    #[test]
    fn malformed_ciphertext_passthrough() {
        let key = test_key(4);
        // nonce 非 12 字节 / 非 base64 → 视为明文原样返回。
        assert_eq!(decrypt(&key, "abc:def").unwrap(), "abc:def");
        assert_eq!(decrypt(&key, "QQ==:YQ==").unwrap(), "QQ==:YQ==");
        // 含冒号的明文 JSON 也被原样保留。
        let json = r#"{"a":"b"}"#;
        assert_eq!(decrypt(&key, json).unwrap(), json);
    }

    #[test]
    fn key_stability_across_instantiations() {
        // 同一密钥内容重复读取（文件已存在时 ensure_master_key 直接复用）。
        let k1 = ensure_master_key().unwrap();
        let enc = encrypt(&k1, "stable").unwrap();
        assert_eq!(decrypt(&k1, &enc).unwrap(), "stable");
    }
}
