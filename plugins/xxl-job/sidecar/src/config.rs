//! 插件私有存储：`{MIYO_PLUGIN_DATA_DIR}/plugin-store.json`。
//!
//! 只保存插件自己的 KV 数据（UI 偏好 / 非敏感配置）。所有凭据类字段必须
//! 在上层使用 `miyo-secret` 加密后再写入，且不得进入日志或响应。
//! 写入采用临时文件 + rename，Unix 下收紧为 0600。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::OperationError;

const STORE_FILE: &str = "plugin-store.json";
const MAX_KEY_LEN: usize = 128;
const MAX_VALUE_BYTES: usize = 1024 * 1024;
const MAX_STORE_BYTES: usize = 4 * 1024 * 1024;
const MAX_KEYS: usize = 512;
const ALLOWED_KEY_PREFIXES: [&str; 1] = ["xxl."];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct PersistedStore {
    #[serde(default = "default_version")]
    version: u32,
    #[serde(default)]
    keys: BTreeMap<String, Value>,
}

fn default_version() -> u32 {
    1
}

pub struct ConfigStore {
    path: PathBuf,
    state: Mutex<BTreeMap<String, Value>>,
    load_error: Option<String>,
}

impl ConfigStore {
    pub fn open(plugin_data_dir: &Path) -> Self {
        let path = plugin_data_dir.join(STORE_FILE);
        if !path.exists() {
            return Self {
                path,
                state: Mutex::new(BTreeMap::new()),
                load_error: None,
            };
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }
        match std::fs::read_to_string(&path)
            .map_err(|e| format!("读取插件存储失败：{e}"))
            .and_then(|text| {
                serde_json::from_str::<PersistedStore>(&text)
                    .map_err(|e| format!("插件存储文件损坏：{e}"))
            }) {
            Ok(persisted) => Self {
                path,
                state: Mutex::new(persisted.keys),
                load_error: None,
            },
            Err(err) => Self {
                path,
                state: Mutex::new(BTreeMap::new()),
                load_error: Some(err),
            },
        }
    }

    pub fn load_error(&self) -> Option<String> {
        self.load_error.clone()
    }

    pub fn key_count(&self) -> usize {
        self.state.lock().map(|s| s.len()).unwrap_or(0)
    }

    fn guard(&self) -> Result<std::sync::MutexGuard<'_, BTreeMap<String, Value>>, OperationError> {
        if let Some(err) = &self.load_error {
            return Err(OperationError::storage(err.clone()));
        }
        Ok(self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()))
    }

    pub fn get(&self, key: &str) -> Result<Option<Value>, OperationError> {
        validate_key(key)?;
        Ok(self.guard()?.get(key).cloned())
    }

    pub fn keys(&self) -> Result<Vec<String>, OperationError> {
        Ok(self.guard()?.keys().cloned().collect())
    }

    pub fn set(&self, key: &str, value: Value) -> Result<(), OperationError> {
        validate_key(key)?;
        let serialized = serde_json::to_vec(&value)
            .map_err(|e| OperationError::invalid(format!("value 无法序列化：{e}")))?;
        if serialized.len() > MAX_VALUE_BYTES {
            return Err(OperationError::invalid(format!(
                "value 超过单键上限 {MAX_VALUE_BYTES} 字节"
            )));
        }
        let mut state = self.guard()?;
        if !state.contains_key(key) && state.len() >= MAX_KEYS {
            return Err(OperationError::invalid(format!(
                "插件存储键数量超过上限 {MAX_KEYS}"
            )));
        }
        let previous = state.insert(key.to_string(), value);
        if let Err(err) = self.persist(&state) {
            match previous {
                Some(old) => {
                    state.insert(key.to_string(), old);
                }
                None => {
                    state.remove(key);
                }
            }
            return Err(err);
        }
        Ok(())
    }

    pub fn delete(&self, key: &str) -> Result<bool, OperationError> {
        validate_key(key)?;
        let mut state = self.guard()?;
        let previous = state.remove(key);
        if previous.is_none() {
            return Ok(false);
        }
        if let Err(err) = self.persist(&state) {
            if let Some(old) = previous {
                state.insert(key.to_string(), old);
            }
            return Err(err);
        }
        Ok(true)
    }

    fn persist(&self, state: &BTreeMap<String, Value>) -> Result<(), OperationError> {
        let persisted = PersistedStore {
            version: 1,
            keys: state.clone(),
        };
        let body = serde_json::to_string_pretty(&persisted)
            .map_err(|e| OperationError::storage(format!("插件存储序列化失败：{e}")))?;
        if body.len() > MAX_STORE_BYTES {
            return Err(OperationError::storage(format!(
                "插件存储总大小超过上限 {MAX_STORE_BYTES} 字节"
            )));
        }
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| OperationError::storage(format!("创建插件数据目录失败：{e}")))?;
        }
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, body.as_bytes())
            .map_err(|e| OperationError::storage(format!("写入插件存储失败：{e}")))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
        }
        if let Err(err) = std::fs::rename(&tmp, &self.path) {
            #[cfg(windows)]
            {
                let _ = std::fs::remove_file(&self.path);
                if std::fs::rename(&tmp, &self.path).is_ok() {
                    return Ok(());
                }
            }
            let _ = std::fs::remove_file(&tmp);
            return Err(OperationError::storage(format!("保存插件存储失败：{err}")));
        }
        Ok(())
    }
}

fn validate_key(key: &str) -> Result<(), OperationError> {
    if key.is_empty() || key.len() > MAX_KEY_LEN {
        return Err(OperationError::invalid(format!(
            "存储键长度必须在 1-{MAX_KEY_LEN} 之间"
        )));
    }
    if !key
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    {
        return Err(OperationError::invalid(
            "存储键只允许字母、数字、点、下划线与连字符",
        ));
    }
    if !ALLOWED_KEY_PREFIXES.iter().any(|p| key.starts_with(p)) {
        return Err(OperationError::invalid(
            "存储键必须以插件命名空间前缀（xxl.）开头",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "miyo-xxl-job-store-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn set_get_delete_roundtrip_and_persistence() {
        let dir = temp_dir("roundtrip");
        let store = ConfigStore::open(&dir);
        store
            .set("xxl.ui.prefs", json!({"pageSize": 20, "theme": "dark"}))
            .unwrap();
        assert_eq!(
            store.get("xxl.ui.prefs").unwrap(),
            Some(json!({"pageSize": 20, "theme": "dark"}))
        );
        assert_eq!(store.keys().unwrap(), vec!["xxl.ui.prefs"]);

        let reopened = ConfigStore::open(&dir);
        assert_eq!(
            reopened.get("xxl.ui.prefs").unwrap(),
            Some(json!({"pageSize": 20, "theme": "dark"}))
        );

        assert!(store.delete("xxl.ui.prefs").unwrap());
        assert!(!store.delete("xxl.ui.prefs").unwrap());
        assert_eq!(store.get("xxl.ui.prefs").unwrap(), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rejects_invalid_keys_and_oversized_values() {
        let dir = temp_dir("invalid");
        let store = ConfigStore::open(&dir);
        assert!(store.get("").is_err());
        assert!(store.get("other.key").is_err());
        assert!(store.get("xxl.bad key").is_err());
        assert!(store
            .set("xxl.big", Value::String("x".repeat(MAX_VALUE_BYTES + 1)))
            .is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn corrupt_store_reports_storage_error() {
        let dir = temp_dir("corrupt");
        std::fs::write(dir.join(STORE_FILE), b"not-json").unwrap();
        let store = ConfigStore::open(&dir);
        assert!(store.load_error().is_some());
        assert!(store.get("xxl.ui.prefs").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
