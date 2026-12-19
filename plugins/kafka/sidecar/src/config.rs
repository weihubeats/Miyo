//! 连接配置持久化与凭据加密。
//!
//! 连接配置与运行实例分离：
//! - 配置落盘到插件私有数据目录 `connections.json`；
//! - 密码与客户端私钥进入 `secrets_enc`（AES-256-GCM，密钥来自宿主共享
//!   `master.key`），磁盘上不出现明文；
//! - 运行连接（rdkafka Client）只在 Sidecar 内存中，进程退出 / 断开即释放。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use miyo_secret::{decrypt, encrypt, ensure_master_key, ensure_master_key_at, MasterKey};
use serde::{Deserialize, Serialize};

use crate::protocol::{
    ConnectionConfigInput, ConnectionConfigView, ConnectionInfo, ErrorCode, OperationError, SslView,
};

pub(crate) const DEFAULT_CONNECTION_TIMEOUT_MS: u64 = 10_000;
pub(crate) const MIN_CONNECTION_TIMEOUT_MS: u64 = 1_000;
/// 与宿主 Supervisor 30s 请求通道对齐：连接超时不得超过 20s。
pub(crate) const MAX_CONNECTION_TIMEOUT_MS: u64 = 20_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SecurityProtocol {
    Plaintext,
    Ssl,
    SaslPlaintext,
    SaslSsl,
}

impl SecurityProtocol {
    pub fn parse(raw: &str) -> Result<Self, OperationError> {
        let normalized = raw.trim().to_ascii_uppercase().replace('-', "_");
        match normalized.as_str() {
            "PLAINTEXT" => Ok(Self::Plaintext),
            "SSL" => Ok(Self::Ssl),
            "SASL_PLAINTEXT" => Ok(Self::SaslPlaintext),
            "SASL_SSL" => Ok(Self::SaslSsl),
            _ => Err(OperationError::new(
                ErrorCode::UnsupportedSecurityProtocol,
                format!(
                    "不支持的安全协议：{raw}（支持 PLAINTEXT / SSL / SASL_PLAINTEXT / SASL_SSL）"
                ),
            )),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Plaintext => "PLAINTEXT",
            Self::Ssl => "SSL",
            Self::SaslPlaintext => "SASL_PLAINTEXT",
            Self::SaslSsl => "SASL_SSL",
        }
    }

    pub fn uses_sasl(self) -> bool {
        matches!(self, Self::SaslPlaintext | Self::SaslSsl)
    }

    pub fn uses_ssl(self) -> bool {
        matches!(self, Self::Ssl | Self::SaslSsl)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SaslMechanism {
    Plain,
    ScramSha256,
    ScramSha512,
}

impl SaslMechanism {
    pub fn parse(raw: &str) -> Result<Self, OperationError> {
        let upper = raw.trim().to_ascii_uppercase().replace('_', "-");
        let stripped = upper.strip_prefix("SASL/").unwrap_or(&upper);
        match stripped {
            "PLAIN" => Ok(Self::Plain),
            "SCRAM-SHA-256" => Ok(Self::ScramSha256),
            "SCRAM-SHA-512" => Ok(Self::ScramSha512),
            "GSSAPI" => Err(OperationError::new(
                ErrorCode::UnsupportedSaslMechanism,
                "SASL/GSSAPI 首版未启用：需要 Kerberos/GSSAPI 运行时依赖，跨平台构建与部署成本较高",
            )),
            _ => Err(OperationError::new(
                ErrorCode::UnsupportedSaslMechanism,
                format!(
                    "不支持的 SASL 认证方式：{raw}（支持 PLAIN / SCRAM-SHA-256 / SCRAM-SHA-512）"
                ),
            )),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Plain => "PLAIN",
            Self::ScramSha256 => "SCRAM-SHA-256",
            Self::ScramSha512 => "SCRAM-SHA-512",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct StoredConnection {
    pub connection_id: String,
    pub name: String,
    pub bootstrap_servers: String,
    pub security_protocol: String,
    #[serde(default)]
    pub sasl_mechanism: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub ca_cert: Option<String>,
    #[serde(default)]
    pub client_cert: Option<String>,
    #[serde(default)]
    pub timeout_ms: u64,
    #[serde(default)]
    pub has_password: bool,
    #[serde(default)]
    pub has_client_key: bool,
    #[serde(default)]
    pub secrets_enc: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct SecretBundle {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_key: Option<String>,
}

impl SecretBundle {
    pub fn is_empty(&self) -> bool {
        self.password.as_deref().unwrap_or("").is_empty()
            && self.client_key.as_deref().unwrap_or("").is_empty()
    }

    /// 日志/错误脱敏用候选值（只含非空秘密）。
    pub fn sensitive_values(&self) -> Vec<String> {
        [self.password.as_deref(), self.client_key.as_deref()]
            .into_iter()
            .flatten()
            .filter(|v| !v.is_empty())
            .map(str::to_string)
            .collect()
    }
}

#[derive(Clone)]
pub(crate) struct ResolvedConfig {
    pub stored: StoredConnection,
    pub secrets: SecretBundle,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct PersistedStore {
    #[serde(default = "default_store_version")]
    version: u32,
    #[serde(default)]
    default_connection_id: Option<String>,
    #[serde(default)]
    connections: Vec<StoredConnection>,
}

fn default_store_version() -> u32 {
    1
}

#[derive(Default)]
struct StoreState {
    default_connection_id: Option<String>,
    connections: BTreeMap<String, StoredConnection>,
}

pub(crate) struct ConfigStore {
    path: PathBuf,
    key: Option<MasterKey>,
    state: Mutex<StoreState>,
    load_error: Option<String>,
}

impl ConfigStore {
    /// `data_dir` 为 None 时使用进程共享的 `miyo_secret` 数据目录（读取
    /// `MIYO_DATA_DIR` / bootstrap）；显式传入用于测试与独立进程。
    pub fn open(plugin_data_dir: &Path, data_dir: Option<&Path>) -> Self {
        let path = plugin_data_dir.join("connections.json");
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
                    state: Mutex::new(StoreState::default()),
                    load_error: Some(format!("凭据主密钥不可用：{err}")),
                };
            }
        };

        if !path.exists() {
            return Self {
                path,
                key,
                state: Mutex::new(StoreState::default()),
                load_error: None,
            };
        }
        // 兼容旧版本或外部复制进来的配置文件：打开时收紧为仅属主读写。
        // 失败不阻断读取（只读文件系统上仍尽力提供已加密配置）。
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }
        match std::fs::read_to_string(&path)
            .map_err(|e| format!("读取连接配置失败：{e}"))
            .and_then(|text| {
                serde_json::from_str::<PersistedStore>(&text)
                    .map_err(|e| format!("连接配置文件损坏：{e}"))
            }) {
            Ok(persisted) => {
                let connections = persisted
                    .connections
                    .into_iter()
                    .map(|c| (c.connection_id.clone(), c))
                    .collect();
                Self {
                    path,
                    key,
                    state: Mutex::new(StoreState {
                        default_connection_id: persisted.default_connection_id,
                        connections,
                    }),
                    load_error: None,
                }
            }
            Err(err) => Self {
                path,
                key,
                state: Mutex::new(StoreState::default()),
                load_error: Some(err),
            },
        }
    }

    pub fn load_error(&self) -> Option<String> {
        self.load_error.clone()
    }

    fn guard(&self) -> Result<std::sync::MutexGuard<'_, StoreState>, OperationError> {
        if let Some(err) = &self.load_error {
            return Err(OperationError::new(
                ErrorCode::SecretStoreError,
                err.clone(),
            ));
        }
        if self.key.is_none() {
            return Err(OperationError::new(
                ErrorCode::SecretStoreError,
                "凭据主密钥不可用",
            ));
        }
        Ok(self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()))
    }

    fn persist(&self, state: &StoreState) -> Result<(), OperationError> {
        let persisted = PersistedStore {
            version: 1,
            default_connection_id: state.default_connection_id.clone(),
            connections: state.connections.values().cloned().collect(),
        };
        let body = serde_json::to_string_pretty(&persisted).map_err(|e| {
            OperationError::new(ErrorCode::Internal, format!("连接配置序列化失败：{e}"))
        })?;
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| {
                OperationError::new(
                    ErrorCode::SecretStoreError,
                    format!("创建数据目录失败：{e}"),
                )
            })?;
        }
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, body.as_bytes()).map_err(|e| {
            OperationError::new(
                ErrorCode::SecretStoreError,
                format!("写入连接配置失败：{e}"),
            )
        })?;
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
            return Err(OperationError::new(
                ErrorCode::SecretStoreError,
                format!("保存连接配置失败：{err}"),
            ));
        }
        Ok(())
    }

    fn decrypt_secrets(&self, stored: &StoredConnection) -> Result<SecretBundle, OperationError> {
        let Some(enc) = stored.secrets_enc.as_deref() else {
            return Ok(SecretBundle::default());
        };
        let key = self
            .key
            .as_ref()
            .ok_or_else(|| OperationError::new(ErrorCode::SecretStoreError, "凭据主密钥不可用"))?;
        let plain = decrypt(key, enc).map_err(|_| {
            OperationError::new(
                ErrorCode::SecretStoreError,
                "凭据解密失败：主密钥不匹配或连接配置损坏，请重新填写密码 / 私钥",
            )
        })?;
        serde_json::from_str(&plain).map_err(|_| {
            OperationError::new(
                ErrorCode::SecretStoreError,
                "凭据内容损坏，请重新填写密码 / 私钥",
            )
        })
    }

    fn build_connection(
        &self,
        connection_id: &str,
        existing: Option<&StoredConnection>,
        input: &ConnectionConfigInput,
        now_ms: i64,
    ) -> Result<ResolvedConfig, OperationError> {
        let protocol = SecurityProtocol::parse(&input.security_protocol)?;
        let name = input.name.trim().to_string();
        if name.is_empty() {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                "连接名称不能为空",
            ));
        }
        let bootstrap = input.bootstrap_servers.trim().to_string();
        if bootstrap.is_empty() {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                "Bootstrap Servers 不能为空",
            ));
        }

        let mut secrets = if let Some(ex) = existing {
            self.decrypt_secrets(ex)?
        } else {
            SecretBundle::default()
        };

        // 密码：None 保留现有（编辑语义），Some("") 清除，Some(非空) 替换。
        match input.password.as_deref() {
            Some("") => secrets.password = None,
            Some(value) => secrets.password = Some(value.to_string()),
            None => {}
        }

        // SSL 配置：未提供 ssl 对象时保留现有；提供的字段 full replacement
        //（空字符串 = 清除）；client_key 同样遵从 None 保留 / "" 清除 / 非空替换。
        let mut ca_cert = existing.and_then(|e| e.ca_cert.clone());
        let mut client_cert = existing.and_then(|e| e.client_cert.clone());
        if let Some(ssl) = &input.ssl {
            ca_cert = normalized_pem(ssl.ca_cert.as_deref());
            client_cert = normalized_pem(ssl.client_cert.as_deref());
            match ssl.client_key.as_deref() {
                Some("") => secrets.client_key = None,
                Some(value) => secrets.client_key = Some(value.to_string()),
                None => {}
            }
        }

        let mut mechanism = input
            .sasl_mechanism
            .clone()
            .or_else(|| existing.and_then(|e| e.sasl_mechanism.clone()));
        if mechanism.as_deref() == Some("") {
            mechanism = None;
        }
        let mut username = input
            .username
            .clone()
            .or_else(|| existing.and_then(|e| e.username.clone()));
        if username.as_deref().map(str::trim) == Some("") {
            username = None;
        }

        let sasl_mechanism = if protocol.uses_sasl() {
            let raw_mechanism = mechanism.as_deref().unwrap_or("").trim();
            if raw_mechanism.is_empty() {
                return Err(OperationError::new(
                    ErrorCode::InvalidRequest,
                    "SASL 模式必须选择认证方式",
                ));
            }
            let parsed = SaslMechanism::parse(raw_mechanism)?;
            let user = username.as_deref().map(str::trim).unwrap_or("");
            if user.is_empty() {
                return Err(OperationError::new(
                    ErrorCode::InvalidRequest,
                    "SASL 模式必须填写 Username",
                ));
            }
            if secrets.password.as_deref().unwrap_or("").is_empty() {
                return Err(OperationError::new(
                    ErrorCode::InvalidRequest,
                    "SASL 模式必须填写 Password",
                ));
            }
            username = Some(user.to_string());
            Some(parsed.as_str().to_string())
        } else {
            username = None;
            secrets.password = None;
            None
        };

        if protocol.uses_ssl() {
            if client_cert.is_some() != secrets.client_key.is_some() {
                return Err(OperationError::new(
                    ErrorCode::InvalidRequest,
                    "客户端证书与客户端私钥必须成对配置",
                ));
            }
        } else {
            ca_cert = None;
            client_cert = None;
            secrets.client_key = None;
        }

        let timeout_ms = input.timeout_ms.unwrap_or_else(|| {
            existing
                .map(|e| e.timeout_ms)
                .filter(|v| *v != 0)
                .unwrap_or(DEFAULT_CONNECTION_TIMEOUT_MS)
        });
        if !(MIN_CONNECTION_TIMEOUT_MS..=MAX_CONNECTION_TIMEOUT_MS).contains(&timeout_ms) {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                format!(
                    "连接超时时间必须在 {MIN_CONNECTION_TIMEOUT_MS}–{MAX_CONNECTION_TIMEOUT_MS} 毫秒之间"
                ),
            ));
        }

        let secrets_enc = if secrets.is_empty() {
            None
        } else {
            let key = self.key.as_ref().ok_or_else(|| {
                OperationError::new(ErrorCode::SecretStoreError, "凭据主密钥不可用")
            })?;
            let plain = serde_json::to_string(&secrets).map_err(|e| {
                OperationError::new(ErrorCode::Internal, format!("凭据序列化失败：{e}"))
            })?;
            Some(encrypt(key, &plain).map_err(|e| {
                OperationError::new(ErrorCode::SecretStoreError, format!("凭据加密失败：{e}"))
            })?)
        };

        let stored = StoredConnection {
            connection_id: connection_id.to_string(),
            name,
            bootstrap_servers: bootstrap,
            security_protocol: protocol.as_str().to_string(),
            sasl_mechanism,
            username,
            ca_cert,
            client_cert,
            timeout_ms,
            has_password: secrets
                .password
                .as_deref()
                .map(|v| !v.is_empty())
                .unwrap_or(false),
            has_client_key: secrets
                .client_key
                .as_deref()
                .map(|v| !v.is_empty())
                .unwrap_or(false),
            secrets_enc,
            created_at_ms: existing.map(|e| e.created_at_ms).unwrap_or(now_ms),
            updated_at_ms: now_ms,
        };
        Ok(ResolvedConfig { stored, secrets })
    }

    pub fn list(&self) -> Result<Vec<StoredConnection>, OperationError> {
        let state = self.guard()?;
        let mut list: Vec<StoredConnection> = state.connections.values().cloned().collect();
        list.sort_by(|a, b| {
            a.created_at_ms
                .cmp(&b.created_at_ms)
                .then_with(|| a.connection_id.cmp(&b.connection_id))
        });
        Ok(list)
    }

    pub fn default_id(&self) -> Result<Option<String>, OperationError> {
        Ok(self.guard()?.default_connection_id.clone())
    }

    pub fn get(&self, connection_id: &str) -> Result<Option<StoredConnection>, OperationError> {
        Ok(self.guard()?.connections.get(connection_id).cloned())
    }

    pub fn resolve_saved(&self, connection_id: &str) -> Result<ResolvedConfig, OperationError> {
        let stored = self
            .get(connection_id)?
            .ok_or_else(|| config_not_found(connection_id))?;
        let secrets = self.decrypt_secrets(&stored)?;
        Ok(ResolvedConfig { stored, secrets })
    }

    pub fn resolve_draft(
        &self,
        connection_id: Option<&str>,
        input: &ConnectionConfigInput,
    ) -> Result<ResolvedConfig, OperationError> {
        let state = self.guard()?;
        let existing = match connection_id {
            Some(id) => Some(
                state
                    .connections
                    .get(id)
                    .cloned()
                    .ok_or_else(|| config_not_found(id))?,
            ),
            None => None,
        };
        let id = connection_id
            .map(str::to_string)
            .unwrap_or_else(|| "draft".to_string());
        self.build_connection(&id, existing.as_ref(), input, unix_ms())
    }

    pub fn save(
        &self,
        connection_id: Option<&str>,
        input: ConnectionConfigInput,
    ) -> Result<StoredConnection, OperationError> {
        let mut state = self.guard()?;
        let (id, existing) = match connection_id {
            Some(id) => {
                let existing = state
                    .connections
                    .get(id)
                    .cloned()
                    .ok_or_else(|| config_not_found(id))?;
                (id.to_string(), Some(existing))
            }
            None => (format!("conn-{}", uuid::Uuid::new_v4().simple()), None),
        };
        let now = unix_ms();
        let resolved = self.build_connection(&id, existing.as_ref(), &input, now)?;
        let stored = resolved.stored;
        state.connections.insert(id.clone(), stored.clone());
        if state.default_connection_id.is_none() {
            state.default_connection_id = Some(id);
        }
        self.persist(&state)?;
        Ok(stored)
    }

    pub fn duplicate(
        &self,
        connection_id: &str,
        name: Option<String>,
    ) -> Result<StoredConnection, OperationError> {
        let mut state = self.guard()?;
        let source = state
            .connections
            .get(connection_id)
            .cloned()
            .ok_or_else(|| config_not_found(connection_id))?;
        let new_name = name
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| format!("{} 副本", source.name));
        let now = unix_ms();
        let copy = StoredConnection {
            connection_id: format!("conn-{}", uuid::Uuid::new_v4().simple()),
            name: new_name,
            created_at_ms: now,
            updated_at_ms: now,
            ..source
        };
        let id = copy.connection_id.clone();
        state.connections.insert(id, copy.clone());
        self.persist(&state)?;
        Ok(copy)
    }

    pub fn set_default(
        &self,
        connection_id: Option<&str>,
    ) -> Result<Option<String>, OperationError> {
        let mut state = self.guard()?;
        if let Some(id) = connection_id {
            if !state.connections.contains_key(id) {
                return Err(config_not_found(id));
            }
        }
        state.default_connection_id = connection_id.map(str::to_string);
        self.persist(&state)?;
        Ok(state.default_connection_id.clone())
    }

    pub fn delete(&self, connection_id: &str) -> Result<StoredConnection, OperationError> {
        let mut state = self.guard()?;
        let removed = state
            .connections
            .remove(connection_id)
            .ok_or_else(|| config_not_found(connection_id))?;
        if state.default_connection_id.as_deref() == Some(connection_id) {
            state.default_connection_id = state
                .connections
                .values()
                .min_by_key(|c| (c.created_at_ms, c.connection_id.clone()))
                .map(|c| c.connection_id.clone());
        }
        self.persist(&state)?;
        Ok(removed)
    }
}

pub(crate) fn config_not_found(connection_id: &str) -> OperationError {
    OperationError::new(
        ErrorCode::ConfigNotFound,
        format!("连接配置不存在：{connection_id}"),
    )
}

pub(crate) fn config_view(
    stored: &StoredConnection,
    default_id: Option<&str>,
    runtime: Option<ConnectionInfo>,
) -> ConnectionConfigView {
    ConnectionConfigView {
        connection_id: stored.connection_id.clone(),
        name: stored.name.clone(),
        bootstrap_servers: stored.bootstrap_servers.clone(),
        security_protocol: stored.security_protocol.clone(),
        sasl_mechanism: stored.sasl_mechanism.clone(),
        username: stored.username.clone(),
        ssl: SslView {
            ca_cert: stored.ca_cert.clone(),
            client_cert: stored.client_cert.clone(),
            has_client_key: stored.has_client_key,
        },
        timeout_ms: stored.timeout_ms,
        is_default: default_id == Some(stored.connection_id.as_str()),
        has_password: stored.has_password,
        has_client_key: stored.has_client_key,
        created_at_ms: stored.created_at_ms,
        updated_at_ms: stored.updated_at_ms,
        runtime,
    }
}

pub(crate) fn redact_secrets(message: &str, secrets: &SecretBundle) -> String {
    let mut out = message.to_string();
    for value in secrets.sensitive_values() {
        if !value.is_empty() {
            out = out.replace(&value, "***");
        }
    }
    out
}

fn normalized_pem(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
}

fn unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::SslConfig;

    fn temp_dirs(name: &str) -> (PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!(
            "miyo-kafka-config-test-{name}-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4().simple()
        ));
        let data = base.join("data");
        let plugin = base.join("plugin");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(&plugin).unwrap();
        (data, plugin)
    }

    fn input(name: &str) -> ConnectionConfigInput {
        ConnectionConfigInput {
            name: name.into(),
            bootstrap_servers: "127.0.0.1:9092".into(),
            security_protocol: "PLAINTEXT".into(),
            sasl_mechanism: None,
            username: None,
            password: None,
            ssl: None,
            timeout_ms: None,
        }
    }

    #[test]
    fn secrets_are_encrypted_on_disk_and_preserved_on_edit() {
        let (data, plugin) = temp_dirs("secrets");
        let store = ConfigStore::open(&plugin, Some(&data));
        let mut sasl = input("prod");
        sasl.security_protocol = "SASL_SSL".into();
        sasl.sasl_mechanism = Some("SCRAM-SHA-256".into());
        sasl.username = Some("alice".into());
        sasl.password = Some("very-secret-password".into());
        sasl.ssl = Some(SslConfig {
            ca_cert: Some("-----BEGIN CERTIFICATE-----\nCA\n-----END CERTIFICATE-----".into()),
            client_cert: Some("CERT".into()),
            client_key: Some("-----BEGIN PRIVATE KEY-----\nKEY\n-----END PRIVATE KEY-----".into()),
        });
        let saved = store.save(None, sasl.clone()).unwrap();
        assert!(saved.has_password);
        assert!(saved.has_client_key);
        let id = saved.connection_id.clone();

        let raw = std::fs::read_to_string(plugin.join("connections.json")).unwrap();
        assert!(!raw.contains("very-secret-password"));
        assert!(!raw.contains("BEGIN PRIVATE KEY"));
        assert!(raw.contains("secrets_enc"));
        assert!(raw.contains("CERT"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(plugin.join("connections.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600, "连接配置文件含加密凭据，必须仅属主可读写");
        }

        // 编辑只改名称：密码 / 私钥保留（磁盘与解密结果均一致）。
        let mut edit = sasl.clone();
        edit.name = "prod-renamed".into();
        edit.password = None;
        edit.ssl = Some(SslConfig {
            ca_cert: sasl.ssl.as_ref().unwrap().ca_cert.clone(),
            client_cert: sasl.ssl.as_ref().unwrap().client_cert.clone(),
            client_key: None,
        });
        let edited = store.save(Some(&id), edit).unwrap();
        assert_eq!(edited.name, "prod-renamed");
        let resolved = store.resolve_saved(&id).unwrap();
        assert_eq!(
            resolved.secrets.password.as_deref(),
            Some("very-secret-password")
        );
        assert!(resolved.secrets.client_key.is_some());

        // 清除密码与私钥：加密秘密块移除。
        let mut clear = sasl;
        clear.security_protocol = "PLAINTEXT".into();
        clear.password = Some(String::new());
        clear.ssl = None;
        let cleared = store.save(Some(&id), clear).unwrap();
        assert!(!cleared.has_password);
        assert!(!cleared.has_client_key);
        assert!(cleared.secrets_enc.is_none());
    }

    #[test]
    fn crud_default_duplicate_and_delete_reassign_default() {
        let (data, plugin) = temp_dirs("crud");
        let store = ConfigStore::open(&plugin, Some(&data));
        let first = store.save(None, input("first")).unwrap();
        let second = store.save(None, input("second")).unwrap();
        assert_eq!(
            store.default_id().unwrap().as_deref(),
            Some(first.connection_id.as_str())
        );
        store.set_default(Some(&second.connection_id)).unwrap();
        assert_eq!(
            store.default_id().unwrap().as_deref(),
            Some(second.connection_id.as_str())
        );

        let copy = store
            .duplicate(&first.connection_id, Some("first-copy".into()))
            .unwrap();
        assert_ne!(copy.connection_id, first.connection_id);
        assert_eq!(copy.name, "first-copy");
        assert_eq!(store.list().unwrap().len(), 3);

        let removed = store.delete(&second.connection_id).unwrap();
        assert_eq!(removed.connection_id, second.connection_id);
        let remaining = store.list().unwrap();
        assert_eq!(remaining.len(), 2);
        assert!(store.default_id().unwrap().is_some());
        assert!(store
            .default_id()
            .unwrap()
            .as_deref()
            .map(|id| remaining.iter().any(|c| c.connection_id == id))
            .unwrap_or(false));
    }

    #[test]
    fn validation_rejects_bad_protocol_mechanism_and_tls_pair() {
        let (data, plugin) = temp_dirs("validate");
        let store = ConfigStore::open(&plugin, Some(&data));

        let mut bad_proto = input("bad");
        bad_proto.security_protocol = "SASL_GSSAPI".into();
        assert_eq!(
            store.save(None, bad_proto).unwrap_err().code,
            ErrorCode::UnsupportedSecurityProtocol
        );

        let mut gssapi = input("gssapi");
        gssapi.security_protocol = "SASL_PLAINTEXT".into();
        gssapi.sasl_mechanism = Some("GSSAPI".into());
        gssapi.username = Some("user".into());
        gssapi.password = Some("pw".into());
        assert_eq!(
            store.save(None, gssapi).unwrap_err().code,
            ErrorCode::UnsupportedSaslMechanism
        );

        let mut pair = input("pair");
        pair.security_protocol = "SSL".into();
        pair.ssl = Some(SslConfig {
            ca_cert: None,
            client_cert: Some("CERT".into()),
            client_key: None,
        });
        assert_eq!(
            store.save(None, pair).unwrap_err().code,
            ErrorCode::InvalidRequest
        );
    }

    #[test]
    fn redact_secrets_removes_password_and_private_key() {
        let secrets = SecretBundle {
            password: Some("p@ss".into()),
            client_key: Some("KEY-MATERIAL".into()),
        };
        let msg = redact_secrets("auth failed p@ss / KEY-MATERIAL", &secrets);
        assert!(!msg.contains("p@ss"));
        assert!(!msg.contains("KEY-MATERIAL"));
        assert!(msg.contains("***"));
    }
}
