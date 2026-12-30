//! Admin 实例配置持久化与密码加密。
//!
//! - 非敏感配置与密文写入 `{MIYO_PLUGIN_DATA_DIR}/admins.json`（0600，原子写）；
//! - 密码使用 `miyo-secret`（AES-256-GCM，密钥来自宿主共享 `master.key`）
//!   写入 `secrets_enc`，永不回显、不写日志；
//! - 登录 Cookie 不在此模块持久化（只存在于 Sidecar 内存会话中）。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use miyo_secret::{decrypt, encrypt, ensure_master_key, ensure_master_key_at, MasterKey};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::error::{ErrorCode, OperationError};
use crate::protocol::{default_timeout_ms, AdminSaveParams, HttpsConfig};

const STORE_FILE: &str = "admins.json";
const MIN_TIMEOUT_MS: u64 = 1_000;
const MAX_TIMEOUT_MS: u64 = 15_000;
const MAX_NAME_LEN: usize = 64;
const MAX_USERNAME_LEN: usize = 128;
const MAX_CA_CERT_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredInstance {
    pub instance_id: String,
    pub name: String,
    pub base_url: String,
    pub username: String,
    #[serde(default = "default_version")]
    pub xxl_job_version: String,
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: u64,
    #[serde(default)]
    pub https: HttpsConfig,
    /// 生产实例标记：仅用于前端高风险操作提示，不改变 Admin API 行为。
    #[serde(default)]
    pub is_production: bool,
    /// 显式环境标签（development / testing / staging / production）；旧数据缺省时由前端推断。
    #[serde(default)]
    pub environment: Option<String>,
    #[serde(default)]
    pub has_password: bool,
    #[serde(default)]
    pub secrets_enc: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

fn default_version() -> String {
    "auto".to_string()
}

#[derive(Clone, Serialize)]
struct SecretBundle {
    password: String,
}

impl SecretBundle {
    fn to_json(&self) -> Result<String, OperationError> {
        serde_json::to_string(self)
            .map_err(|e| OperationError::storage(format!("凭据序列化失败：{e}")))
    }
}

#[derive(Serialize, Deserialize)]
struct SecretPersisted {
    password: String,
}

impl From<SecretPersisted> for SecretBundle {
    fn from(value: SecretPersisted) -> Self {
        Self {
            password: value.password,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct PersistedStore {
    #[serde(default = "default_store_version")]
    version: u32,
    #[serde(default)]
    default_instance_id: Option<String>,
    #[serde(default)]
    instances: Vec<StoredInstance>,
}

fn default_store_version() -> u32 {
    1
}

struct StoreState {
    default_instance_id: Option<String>,
    instances: BTreeMap<String, StoredInstance>,
}

pub struct InstanceStore {
    path: PathBuf,
    key: Option<MasterKey>,
    state: Mutex<StoreState>,
    load_error: Option<String>,
}

fn is_production_environment(value: &str) -> bool {
    let text = value.trim().to_lowercase();
    text.contains("生产") || text.contains("prod") || text.contains("live")
}

impl InstanceStore {
    /// `data_dir=None` 时复用宿主 `MIYO_DATA_DIR` / 默认主密钥；测试可显式注入。
    pub fn open(plugin_data_dir: &Path, data_dir: Option<&Path>) -> Self {
        let path = plugin_data_dir.join(STORE_FILE);
        let key = match data_dir {
            Some(dir) => ensure_master_key_at(dir),
            None => ensure_master_key(),
        };
        let key = match key {
            Ok(key) => Some(key),
            Err(err) => {
                return Self {
                    path,
                    key: None,
                    state: Mutex::new(StoreState {
                        default_instance_id: None,
                        instances: BTreeMap::new(),
                    }),
                    load_error: Some(format!("凭据主密钥不可用：{err}")),
                };
            }
        };
        if !path.exists() {
            return Self {
                path,
                key,
                state: Mutex::new(StoreState {
                    default_instance_id: None,
                    instances: BTreeMap::new(),
                }),
                load_error: None,
            };
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }
        match std::fs::read_to_string(&path)
            .map_err(|e| format!("读取实例配置失败：{e}"))
            .and_then(|text| {
                serde_json::from_str::<PersistedStore>(&text)
                    .map_err(|e| format!("实例配置文件损坏：{e}"))
            }) {
            Ok(persisted) => {
                let instances = persisted
                    .instances
                    .into_iter()
                    .map(|i| (i.instance_id.clone(), i))
                    .collect();
                Self {
                    path,
                    key,
                    state: Mutex::new(StoreState {
                        default_instance_id: persisted.default_instance_id,
                        instances,
                    }),
                    load_error: None,
                }
            }
            Err(err) => Self {
                path,
                key,
                state: Mutex::new(StoreState {
                    default_instance_id: None,
                    instances: BTreeMap::new(),
                }),
                load_error: Some(err),
            },
        }
    }

    pub fn load_error(&self) -> Option<String> {
        self.load_error.clone()
    }

    fn guard(&self) -> Result<std::sync::MutexGuard<'_, StoreState>, OperationError> {
        if let Some(err) = &self.load_error {
            return Err(OperationError::with_code(
                ErrorCode::StorageError,
                err.clone(),
            ));
        }
        Ok(self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()))
    }

    fn require_key(&self) -> Result<&MasterKey, OperationError> {
        self.key.as_ref().ok_or_else(|| {
            OperationError::with_code(ErrorCode::SecretStoreError, "凭据主密钥不可用")
        })
    }

    pub fn default_instance_id(&self) -> Result<Option<String>, OperationError> {
        Ok(self.guard()?.default_instance_id.clone())
    }

    pub fn list(&self) -> Result<Vec<StoredInstance>, OperationError> {
        Ok(self.guard()?.instances.values().cloned().collect())
    }

    pub fn get(&self, instance_id: &str) -> Result<StoredInstance, OperationError> {
        self.guard()?
            .instances
            .get(instance_id)
            .cloned()
            .ok_or_else(|| instance_not_found(instance_id))
    }

    fn decrypt_password(&self, stored: &StoredInstance) -> Result<String, OperationError> {
        let Some(enc) = stored.secrets_enc.as_deref() else {
            return Err(OperationError::with_code(
                ErrorCode::SecretStoreError,
                "该实例未保存密码，请重新填写",
            ));
        };
        let key = self.require_key()?;
        let plain = decrypt(key, enc).map_err(|_| {
            OperationError::with_code(
                ErrorCode::SecretStoreError,
                "凭据解密失败：主密钥不匹配或配置损坏，请重新填写密码",
            )
        })?;
        let parsed: SecretPersisted = serde_json::from_str(&plain).map_err(|_| {
            OperationError::with_code(ErrorCode::SecretStoreError, "凭据内容损坏，请重新填写密码")
        })?;
        Ok(SecretBundle::from(parsed).password)
    }

    pub fn password_for(&self, instance_id: &str) -> Result<String, OperationError> {
        let stored = self.get(instance_id)?;
        self.decrypt_password(&stored)
    }

    pub fn save(
        &self,
        params: AdminSaveParams,
        now_ms: i64,
    ) -> Result<StoredInstance, OperationError> {
        let mut state = self.guard()?;
        let existing = match &params.instance_id {
            Some(id) => Some(
                state
                    .instances
                    .get(id)
                    .cloned()
                    .ok_or_else(|| instance_not_found(id))?,
            ),
            None => None,
        };
        let name = params.name.trim().to_string();
        if name.is_empty() || name.chars().count() > MAX_NAME_LEN {
            return Err(OperationError::invalid(format!(
                "实例名称长度必须在 1-{MAX_NAME_LEN} 字符之间"
            )));
        }
        let base_url = normalize_base_url(&params.base_url)?;
        let username = params.username.trim().to_string();
        if username.is_empty() || username.chars().count() > MAX_USERNAME_LEN {
            return Err(OperationError::invalid(format!(
                "用户名长度必须在 1-{MAX_USERNAME_LEN} 字符之间"
            )));
        }
        let version = validate_version(params.xxl_job_version.as_deref())?;
        let timeout_ms = params
            .timeout_ms
            .or_else(|| existing.as_ref().map(|e| e.timeout_ms))
            .unwrap_or_else(default_timeout_ms);
        validate_timeout(timeout_ms)?;
        let https = match params.https {
            Some(cfg) => validate_https(cfg)?,
            None => existing
                .as_ref()
                .map(|e| e.https.clone())
                .unwrap_or_default(),
        };

        let existing_password_change = params
            .password
            .as_deref()
            .map(|p| !p.is_empty())
            .unwrap_or(false);
        let secrets_enc = if existing_password_change {
            let password = params.password.unwrap_or_default();
            if password.is_empty() {
                None
            } else {
                Some(self.encrypt_password(&password)?)
            }
        } else if let Some(existing) = &existing {
            existing.secrets_enc.clone()
        } else {
            return Err(OperationError::invalid("新增实例必须填写密码"));
        };
        if secrets_enc.is_none() {
            return Err(OperationError::invalid("新增实例必须填写密码"));
        }

        let instance_id = existing
            .as_ref()
            .map(|e| e.instance_id.clone())
            .unwrap_or_else(|| format!("adm-{}", uuid::Uuid::new_v4().simple()));
        let created_at_ms = existing.as_ref().map(|e| e.created_at_ms).unwrap_or(now_ms);
        let environment = match params.environment {
            Some(value) => {
                let value = value.trim();
                if value.chars().count() > 32 {
                    return Err(OperationError::invalid("环境标签不能超过 32 个字符"));
                }
                if value.is_empty() {
                    None
                } else {
                    Some(value.to_string())
                }
            }
            None => existing.as_ref().and_then(|e| e.environment.clone()),
        };
        let is_production = params
            .is_production
            .unwrap_or_else(|| match environment.as_deref() {
                Some(value) => is_production_environment(value),
                None => existing.as_ref().map(|e| e.is_production).unwrap_or(false),
            });
        let stored = StoredInstance {
            instance_id: instance_id.clone(),
            name,
            base_url,
            username,
            xxl_job_version: version,
            timeout_ms,
            https,
            is_production,
            environment,
            has_password: true,
            secrets_enc,
            created_at_ms,
            updated_at_ms: now_ms,
        };
        state.instances.insert(instance_id.clone(), stored.clone());
        if params.is_default == Some(true) || state.default_instance_id.is_none() {
            state.default_instance_id = Some(instance_id.clone());
        } else if params.is_default == Some(false)
            && state.default_instance_id.as_deref() == Some(instance_id.as_str())
        {
            state.default_instance_id = state
                .instances
                .keys()
                .find(|id| id.as_str() != instance_id)
                .cloned();
        }
        if let Err(err) = self.persist(&state) {
            // 回滚内存状态（重新加载不可行时至少恢复本次改动）。
            match existing {
                Some(old) => {
                    state.instances.insert(old.instance_id.clone(), old);
                }
                None => {
                    state.instances.remove(&instance_id);
                }
            }
            return Err(err);
        }
        Ok(stored)
    }

    pub fn duplicate(
        &self,
        instance_id: &str,
        name: Option<&str>,
        now_ms: i64,
    ) -> Result<StoredInstance, OperationError> {
        let mut state = self.guard()?;
        let source = state
            .instances
            .get(instance_id)
            .cloned()
            .ok_or_else(|| instance_not_found(instance_id))?;
        let name = match name {
            Some(n) if !n.trim().is_empty() => n.trim().to_string(),
            _ => format!("{} 副本", source.name),
        };
        if name.chars().count() > MAX_NAME_LEN {
            return Err(OperationError::invalid(format!(
                "实例名称长度必须在 1-{MAX_NAME_LEN} 字符之间"
            )));
        }
        let new_id = format!("adm-{}", uuid::Uuid::new_v4().simple());
        let stored = StoredInstance {
            instance_id: new_id.clone(),
            name,
            base_url: source.base_url,
            username: source.username,
            xxl_job_version: source.xxl_job_version,
            timeout_ms: source.timeout_ms,
            https: source.https,
            is_production: source.is_production,
            environment: source.environment,
            has_password: true,
            secrets_enc: source.secrets_enc,
            created_at_ms: now_ms,
            updated_at_ms: now_ms,
        };
        state.instances.insert(new_id, stored.clone());
        if let Err(err) = self.persist(&state) {
            state.instances.remove(&stored.instance_id);
            return Err(err);
        }
        Ok(stored)
    }

    pub fn delete(&self, instance_id: &str) -> Result<bool, OperationError> {
        let mut state = self.guard()?;
        let removed = state.instances.remove(instance_id);
        if removed.is_none() {
            return Ok(false);
        }
        if state.default_instance_id.as_deref() == Some(instance_id) {
            state.default_instance_id = state.instances.keys().next().cloned();
        }
        if let Err(err) = self.persist(&state) {
            if let Some(old) = removed {
                state.instances.insert(instance_id.to_string(), old);
            }
            return Err(err);
        }
        Ok(true)
    }

    pub fn set_default(&self, instance_id: &str) -> Result<(), OperationError> {
        let mut state = self.guard()?;
        if !state.instances.contains_key(instance_id) {
            return Err(instance_not_found(instance_id));
        }
        let previous = state.default_instance_id.replace(instance_id.to_string());
        if let Err(err) = self.persist(&state) {
            state.default_instance_id = previous;
            return Err(err);
        }
        Ok(())
    }

    fn encrypt_password(&self, password: &str) -> Result<String, OperationError> {
        let key = self.require_key()?;
        let plain = SecretBundle {
            password: password.to_string(),
        }
        .to_json()?;
        encrypt(key, &plain).map_err(|e| OperationError::storage(format!("凭据加密失败：{e}")))
    }

    fn persist(&self, state: &StoreState) -> Result<(), OperationError> {
        let persisted = PersistedStore {
            version: 1,
            default_instance_id: state.default_instance_id.clone(),
            instances: state.instances.values().cloned().collect(),
        };
        let body = serde_json::to_string_pretty(&persisted)
            .map_err(|e| OperationError::storage(format!("实例配置序列化失败：{e}")))?;
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| OperationError::storage(format!("创建插件数据目录失败：{e}")))?;
        }
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, body.as_bytes())
            .map_err(|e| OperationError::storage(format!("写入实例配置失败：{e}")))?;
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
            return Err(OperationError::storage(format!("保存实例配置失败：{err}")));
        }
        Ok(())
    }
}

pub fn instance_not_found(instance_id: &str) -> OperationError {
    OperationError::with_code(
        ErrorCode::InstanceNotFound,
        format!("实例不存在：{instance_id}"),
    )
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn validate_timeout(timeout_ms: u64) -> Result<u64, OperationError> {
    if !(MIN_TIMEOUT_MS..=MAX_TIMEOUT_MS).contains(&timeout_ms) {
        return Err(OperationError::invalid(format!(
            "请求超时必须在 {MIN_TIMEOUT_MS}-{MAX_TIMEOUT_MS} ms 之间"
        )));
    }
    Ok(timeout_ms)
}

pub fn validate_version(raw: Option<&str>) -> Result<String, OperationError> {
    let value = raw
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("auto");
    match value {
        "auto" | "2.3" | "2.4" | "2.5" | "3.0" | "3.1" | "3.2" | "3.3" | "3.4" | "3.5" => {
            Ok(value.to_string())
        }
        _ => Err(OperationError::invalid(format!(
            "不支持的 XXL-JOB 版本标识：{value}（可选 auto / 2.3 / 2.4 / 2.5 / 3.0 / 3.1 / 3.2 / 3.3 / 3.4 / 3.5）"
        ))),
    }
}

pub fn validate_https(mut cfg: HttpsConfig) -> Result<HttpsConfig, OperationError> {
    if let Some(ca) = &cfg.ca_cert {
        let trimmed = ca.trim();
        if trimmed.is_empty() {
            cfg.ca_cert = None;
        } else {
            if trimmed.len() > MAX_CA_CERT_BYTES {
                return Err(OperationError::invalid(format!(
                    "CA 证书超过上限 {MAX_CA_CERT_BYTES} 字节"
                )));
            }
            if !trimmed.contains("BEGIN CERTIFICATE") {
                return Err(OperationError::invalid(
                    "CA 证书必须是 PEM 格式（包含 BEGIN CERTIFICATE）",
                ));
            }
            cfg.ca_cert = Some(trimmed.to_string());
        }
    }
    Ok(cfg)
}

/// 规范化并校验 Admin 地址：
/// - 仅允许 http / https；
/// - 拒绝 userinfo、query、fragment、反斜杠与 `.`/`..` 路径段；
/// - 保留自定义 Context Path，去除末尾斜杠；
/// - 不允许通过路径拼接改变 origin。
pub fn normalize_base_url(raw: &str) -> Result<String, OperationError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(OperationError::invalid("Admin 地址不能为空"));
    }
    if trimmed.contains('\\') || trimmed.chars().any(char::is_whitespace) {
        return Err(OperationError::invalid("Admin 地址包含非法空白或反斜杠"));
    }
    if trimmed.contains("/../")
        || trimmed.ends_with("/..")
        || trimmed.contains("/./")
        || trimmed.ends_with("/.")
    {
        return Err(OperationError::invalid("Admin 地址路径包含非法段"));
    }
    let url = Url::parse(trimmed).map_err(|_| OperationError::invalid("Admin 地址格式不正确"))?;
    match url.scheme() {
        "http" | "https" => {}
        other => {
            return Err(OperationError::invalid(format!(
                "Admin 地址仅支持 http / https，当前为 {other}"
            )))
        }
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(OperationError::invalid("Admin 地址不能包含用户名或密码"));
    }
    if url.host_str().is_none() {
        return Err(OperationError::invalid("Admin 地址缺少主机名"));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(OperationError::invalid("Admin 地址不能包含查询参数或片段"));
    }
    let path = url.path();
    let segments: Vec<&str> = path.split('/').collect();
    if segments.iter().any(|s| *s == "." || *s == "..") {
        return Err(OperationError::invalid("Admin 地址路径包含非法段"));
    }
    let normalized_path = path.trim_end_matches('/');
    let mut normalized = url.origin().ascii_serialization();
    if !normalized_path.is_empty() {
        normalized.push_str(normalized_path);
    }
    Ok(normalized)
}

/// 在已规范化 base URL 下拼接固定相对路径，保证不越出原 origin / base path。
pub fn join_endpoint(base: &Url, relative: &str) -> Result<Url, OperationError> {
    let rel = relative.trim_start_matches('/');
    let base_str = base.as_str().trim_end_matches('/');
    let joined = format!("{base_str}/{rel}");
    let url =
        Url::parse(&joined).map_err(|_| OperationError::invalid("无法构造 Admin 请求地址"))?;
    if url.origin() != base.origin() {
        return Err(OperationError::invalid("请求地址越出 Admin origin"));
    }
    if url.scheme() != "http" && url.scheme() != "https" {
        return Err(OperationError::invalid("请求地址协议非法"));
    }
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dirs(name: &str) -> (PathBuf, PathBuf) {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = std::env::temp_dir().join(format!(
            "miyo-xxl-instances-{name}-{}-{stamp}",
            std::process::id()
        ));
        let data = base.join("data");
        let plugin = base.join("plugin");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(&plugin).unwrap();
        (data, plugin)
    }

    fn save_params(id: Option<&str>, name: &str, password: Option<&str>) -> AdminSaveParams {
        AdminSaveParams {
            instance_id: id.map(str::to_string),
            name: name.to_string(),
            base_url: "http://127.0.0.1:8080/xxl-job-admin/".to_string(),
            username: "admin".to_string(),
            password: password.map(str::to_string),
            xxl_job_version: Some("auto".to_string()),
            timeout_ms: None,
            https: None,
            is_default: None,
            is_production: None,
            environment: None,
        }
    }

    #[test]
    fn save_encrypts_password_and_keeps_existing_when_blank() {
        let (data, plugin) = temp_dirs("save");
        let store = InstanceStore::open(&plugin, Some(&data));
        let created = store
            .save(save_params(None, "dev", Some("s3cret")), 1)
            .unwrap();
        assert_eq!(created.base_url, "http://127.0.0.1:8080/xxl-job-admin");
        assert!(created.has_password);
        let raw = std::fs::read_to_string(plugin.join(STORE_FILE)).unwrap();
        assert!(!raw.contains("s3cret"), "配置文件不得出现明文密码");
        assert!(raw.contains("secrets_enc"));
        assert_eq!(store.password_for(&created.instance_id).unwrap(), "s3cret");

        let updated = store
            .save(save_params(Some(&created.instance_id), "dev2", None), 2)
            .unwrap();
        assert_eq!(updated.name, "dev2");
        assert_eq!(store.password_for(&created.instance_id).unwrap(), "s3cret");

        let updated = store
            .save(
                save_params(Some(&created.instance_id), "dev2", Some("new-pass")),
                3,
            )
            .unwrap();
        assert_eq!(updated.updated_at_ms, 3);
        assert_eq!(
            store.password_for(&created.instance_id).unwrap(),
            "new-pass"
        );
        let _ = std::fs::remove_dir_all(plugin.parent().unwrap());
    }

    #[test]
    fn production_marker_persists_and_is_copied() {
        let (data, plugin) = temp_dirs("production");
        let store = InstanceStore::open(&plugin, Some(&data));
        let mut params = save_params(None, "prod-admin", Some("pass-prod"));
        params.is_production = Some(true);
        let created = store.save(params, 1).unwrap();
        assert!(created.is_production);

        // 编辑时未传该字段必须保留原标记。
        let edited = store
            .save(
                save_params(Some(&created.instance_id), "prod-admin-2", None),
                2,
            )
            .unwrap();
        assert!(edited.is_production);

        let copy = store
            .duplicate(&created.instance_id, Some("prod-copy"), 3)
            .unwrap();
        assert!(copy.is_production);

        let reopened = InstanceStore::open(&plugin, Some(&data));
        assert!(reopened.get(&created.instance_id).unwrap().is_production);
        let _ = std::fs::remove_dir_all(plugin.parent().unwrap());
    }

    #[test]
    fn duplicate_delete_default_and_persistence() {
        let (data, plugin) = temp_dirs("crud");
        let store = InstanceStore::open(&plugin, Some(&data));
        let a = store
            .save(save_params(None, "dev", Some("pass-a")), 1)
            .unwrap();
        let b = store
            .save(save_params(None, "test", Some("pass-b")), 2)
            .unwrap();
        assert_eq!(
            store.default_instance_id().unwrap(),
            Some(a.instance_id.clone())
        );

        let copy = store
            .duplicate(&a.instance_id, Some("dev-copy"), 3)
            .unwrap();
        assert_ne!(copy.instance_id, a.instance_id);
        assert_eq!(store.password_for(&copy.instance_id).unwrap(), "pass-a");

        store.set_default(&b.instance_id).unwrap();
        assert_eq!(
            store.default_instance_id().unwrap(),
            Some(b.instance_id.clone())
        );

        let reopened = InstanceStore::open(&plugin, Some(&data));
        assert_eq!(reopened.list().unwrap().len(), 3);
        assert_eq!(
            reopened.default_instance_id().unwrap(),
            Some(b.instance_id.clone())
        );

        assert!(store.delete(&b.instance_id).unwrap());
        assert!(!store.delete(&b.instance_id).unwrap());
        let default = store.default_instance_id().unwrap();
        assert!(default.is_some());
        assert_ne!(default, Some(b.instance_id));
        let _ = std::fs::remove_dir_all(plugin.parent().unwrap());
    }

    #[test]
    fn url_normalization_and_safety() {
        assert_eq!(
            normalize_base_url("http://127.0.0.1:8080/xxl-job-admin").unwrap(),
            "http://127.0.0.1:8080/xxl-job-admin"
        );
        assert_eq!(
            normalize_base_url("https://example.com/custom/path/").unwrap(),
            "https://example.com/custom/path"
        );
        assert_eq!(
            normalize_base_url("http://localhost:8080").unwrap(),
            "http://localhost:8080"
        );
        for bad in [
            "file:///tmp/admin",
            "ftp://example.com/app",
            "http://user:pass@example.com/app",
            "http://example.com/app?x=1",
            "http://example.com/app#frag",
            "http://example.com/app/../other",
            "http://example.com\\evil",
            "javascript:alert(1)",
        ] {
            assert!(normalize_base_url(bad).is_err(), "应拒绝：{bad}");
        }
        let base = Url::parse("http://127.0.0.1:8080/xxl-job-admin").unwrap();
        let endpoint = join_endpoint(&base, "auth/doLogin").unwrap();
        assert_eq!(
            endpoint.as_str(),
            "http://127.0.0.1:8080/xxl-job-admin/auth/doLogin"
        );
    }

    #[test]
    fn saves_explicit_environment_and_derives_production_flag() {
        let (data, plugin) = temp_dirs("env");
        let store = InstanceStore::open(&plugin, Some(&data));

        let mut staging = save_params(None, "staging", Some("pw"));
        staging.environment = Some("staging".to_string());
        let created = store.save(staging, 1).unwrap();
        assert_eq!(created.environment.as_deref(), Some("staging"));
        assert!(!created.is_production);

        let mut prod = save_params(None, "prod", Some("pw"));
        prod.environment = Some("production".to_string());
        let prod = store.save(prod, 2).unwrap();
        assert_eq!(prod.environment.as_deref(), Some("production"));
        assert!(prod.is_production);

        let mut gray = save_params(None, "gray", Some("pw"));
        gray.environment = Some("灰度".to_string());
        let gray = store.save(gray, 3).unwrap();
        assert_eq!(gray.environment.as_deref(), Some("灰度"));
        assert!(!gray.is_production);
    }
}
