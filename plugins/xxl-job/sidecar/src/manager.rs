//! 实例与会话管理：组合 `InstanceStore`（持久化）与内存 HTTP 会话。
//!
//! 安全边界：
//! - 密码只在登录 / 测试连接时从加密存储解密到短生命周期局部变量；
//! - Cookie 只在 `HttpSession` 的 `reqwest::cookie::Jar`（内存）中；
//! - 实例配置修改 / 删除 / 停用会释放对应会话，不跨实例复用 Cookie。

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use tokio::sync::Mutex;

use crate::api::{ApiProfile, VersionDetector, XxlJobAdminClient};
use crate::auth::{
    check_session, login_with_adapters, logout_with_adapters, provider_order, HttpSession,
    SessionProbe,
};
use crate::error::{ErrorCode, OperationError};
use crate::instances::{
    normalize_base_url, now_ms, validate_https, validate_timeout, validate_version, InstanceStore,
    StoredInstance,
};
use crate::protocol::{
    default_timeout_ms, AdminDeleteData, AdminDeleteParams, AdminDuplicateData,
    AdminDuplicateParams, AdminInstanceView, AdminListData, AdminSaveData, AdminSaveParams,
    AdminSetDefaultData, AdminTestData, AdminTestParams, AuthKind, SessionLoginData,
    SessionStatusData,
};

#[derive(Default)]
struct RuntimeState {
    session: Option<Arc<HttpSession>>,
    auth_kind: Option<AuthKind>,
    profile: Option<ApiProfile>,
    authenticated: bool,
    session_expired: bool,
    last_error: Option<String>,
}

pub struct InstanceManager {
    store: InstanceStore,
    states: Mutex<HashMap<String, RuntimeState>>,
}

impl InstanceManager {
    pub fn new(plugin_data_dir: &Path, data_dir: Option<&Path>) -> Self {
        Self {
            store: InstanceStore::open(plugin_data_dir, data_dir),
            states: Mutex::new(HashMap::new()),
        }
    }

    pub fn storage_error(&self) -> Option<String> {
        self.store.load_error()
    }

    pub async fn list(&self) -> Result<AdminListData, OperationError> {
        let stored = self.store.list()?;
        let default_id = self.store.default_instance_id()?;
        let states = self.states.lock().await;
        let instances = stored
            .iter()
            .map(|s| build_view(s, states.get(&s.instance_id), default_id.as_deref()))
            .collect();
        Ok(AdminListData {
            instances,
            default_instance_id: default_id,
        })
    }

    pub async fn get(&self, instance_id: &str) -> Result<AdminInstanceView, OperationError> {
        let stored = self.store.get(instance_id)?;
        let default_id = self.store.default_instance_id()?;
        let states = self.states.lock().await;
        Ok(build_view(
            &stored,
            states.get(instance_id),
            default_id.as_deref(),
        ))
    }

    pub async fn save(&self, params: AdminSaveParams) -> Result<AdminSaveData, OperationError> {
        let previous = params
            .instance_id
            .as_deref()
            .and_then(|id| self.store.get(id).ok());
        let stored = self.store.save(params, now_ms())?;
        if let Some(previous) = previous {
            let connection_changed = previous.base_url != stored.base_url
                || previous.username != stored.username
                || previous.xxl_job_version != stored.xxl_job_version
                || previous.timeout_ms != stored.timeout_ms
                || previous.https != stored.https
                || previous.secrets_enc != stored.secrets_enc;
            // 仅改名 / 切换生产标记不应强制重新登录；连接相关字段变化才释放旧会话。
            if connection_changed {
                self.clear_session(&stored.instance_id, true).await;
            }
        }
        Ok(AdminSaveData {
            instance: self.get(&stored.instance_id).await?,
        })
    }

    pub async fn delete(
        &self,
        params: AdminDeleteParams,
    ) -> Result<AdminDeleteData, OperationError> {
        if !params.confirm {
            return Err(OperationError::with_code(
                ErrorCode::ConfirmationRequired,
                "删除实例需要确认（confirm=true）",
            ));
        }
        let stored = self.store.get(&params.instance_id)?;
        let had_session = self.clear_session(&stored.instance_id, true).await;
        let deleted = self.store.delete(&stored.instance_id)?;
        self.states.lock().await.remove(&stored.instance_id);
        Ok(AdminDeleteData {
            instance_id: stored.instance_id,
            deleted,
            session_released: had_session,
        })
    }

    pub async fn duplicate(
        &self,
        params: AdminDuplicateParams,
    ) -> Result<AdminDuplicateData, OperationError> {
        let stored = self
            .store
            .duplicate(&params.instance_id, params.name.as_deref(), now_ms())?;
        Ok(AdminDuplicateData {
            instance: self.get(&stored.instance_id).await?,
        })
    }

    pub async fn set_default(
        &self,
        instance_id: &str,
    ) -> Result<AdminSetDefaultData, OperationError> {
        self.store.set_default(instance_id)?;
        Ok(AdminSetDefaultData {
            default_instance_id: instance_id.to_string(),
        })
    }

    pub async fn test(&self, params: AdminTestParams) -> Result<AdminTestData, OperationError> {
        let stored = match &params.instance_id {
            Some(id) => Some(self.store.get(id)?),
            None => None,
        };
        let base_url = match params.base_url {
            Some(url) => normalize_base_url(&url)?,
            None => stored
                .as_ref()
                .map(|s| s.base_url.clone())
                .ok_or_else(|| OperationError::invalid("缺少 Admin 地址"))?,
        };
        let username = params
            .username
            .map(|s| s.trim().to_string())
            .or_else(|| stored.as_ref().map(|s| s.username.clone()))
            .filter(|s| !s.is_empty())
            .ok_or_else(|| OperationError::invalid("缺少用户名"))?;
        let password = match params.password {
            Some(p) if !p.is_empty() => p,
            _ => match &stored {
                Some(s) => self.store.password_for(&s.instance_id)?,
                None => return Err(OperationError::invalid("缺少密码")),
            },
        };
        let version = validate_version(
            params
                .xxl_job_version
                .as_deref()
                .or_else(|| stored.as_ref().map(|s| s.xxl_job_version.as_str())),
        )?;
        let timeout_ms = validate_timeout(
            params
                .timeout_ms
                .or_else(|| stored.as_ref().map(|s| s.timeout_ms))
                .unwrap_or_else(default_timeout_ms),
        )?;
        let https = validate_https(
            params
                .https
                .or_else(|| stored.as_ref().map(|s| s.https.clone()))
                .unwrap_or_default(),
        )?;

        let session = HttpSession::new(&base_url, timeout_ms, &https)?;
        let kind = login_with_adapters(&session, &username, &password, &version).await?;
        // 测试连接使用临时会话；成功后立即通知服务端登出，不保留任何 Cookie。
        logout_with_adapters(&session, kind).await;
        let detect_order = provider_order(&version)
            .iter()
            .map(|p| p.kind().as_str().to_string())
            .collect();
        Ok(AdminTestData {
            reachable: true,
            authenticated: true,
            auth_type: kind,
            detect_order,
        })
    }

    pub async fn login(&self, instance_id: &str) -> Result<SessionLoginData, OperationError> {
        let stored = self.store.get(instance_id)?;
        let password = self.store.password_for(instance_id)?;
        let session = HttpSession::new(&stored.base_url, stored.timeout_ms, &stored.https)?;
        let login_result = login_with_adapters(
            &session,
            &stored.username,
            &password,
            &stored.xxl_job_version,
        )
        .await;
        match login_result {
            Ok(kind) => {
                let session = Arc::new(session);
                // 登录成功后再探测 API Profile；探测失败不阻塞登录（可能是权限限制），
                // 后续业务调用会再次尝试探测或使用显式版本提示。
                let profile = match VersionDetector::detect(&session, &stored.xxl_job_version).await
                {
                    Ok(profile) => Some(profile),
                    Err(_) => ApiProfile::from_hint(&stored.xxl_job_version),
                };
                let mut states = self.states.lock().await;
                states.insert(
                    instance_id.to_string(),
                    RuntimeState {
                        session: Some(session),
                        auth_kind: Some(kind),
                        profile,
                        authenticated: true,
                        session_expired: false,
                        last_error: None,
                    },
                );
                Ok(SessionLoginData {
                    instance_id: instance_id.to_string(),
                    authenticated: true,
                    auth_type: kind,
                })
            }
            Err(err) => {
                let mut states = self.states.lock().await;
                let state = states.entry(instance_id.to_string()).or_default();
                state.session = None;
                state.authenticated = false;
                state.session_expired = false;
                state.last_error = Some(err.message.clone());
                Err(err)
            }
        }
    }

    /// 获取已登录客户端（会话 + API Profile）；未登录返回 `SESSION_EXPIRED`。
    pub async fn client_for(&self, instance_id: &str) -> Result<XxlJobAdminClient, OperationError> {
        let stored = self.store.get(instance_id)?;
        let (session, profile) = {
            let states = self.states.lock().await;
            let Some(state) = states.get(instance_id) else {
                return Err(OperationError::with_code(
                    ErrorCode::SessionExpired,
                    "实例尚未登录，请先登录",
                ));
            };
            let Some(session) = state.session.clone() else {
                return Err(OperationError::with_code(
                    ErrorCode::SessionExpired,
                    "实例尚未登录，请先登录",
                ));
            };
            (session, state.profile.clone())
        };
        let profile = match profile {
            Some(profile) => profile,
            None => {
                let detected = VersionDetector::detect(&session, &stored.xxl_job_version).await?;
                let mut states = self.states.lock().await;
                if let Some(state) = states.get_mut(instance_id) {
                    state.profile = Some(detected.clone());
                }
                detected
            }
        };
        Ok(XxlJobAdminClient::new(session, profile))
    }

    pub async fn logout(&self, instance_id: &str) -> Result<SessionStatusData, OperationError> {
        let stored = self.store.get(instance_id)?;
        self.clear_session(&stored.instance_id, true).await;
        Ok(Self::snapshot_status(&stored.instance_id, None))
    }

    pub async fn status(&self, instance_id: &str) -> Result<SessionStatusData, OperationError> {
        let stored = self.store.get(instance_id)?;
        let existing = {
            let states = self.states.lock().await;
            states.get(instance_id).map(|s| {
                (
                    s.session.clone(),
                    s.auth_kind,
                    s.authenticated,
                    s.session_expired,
                    s.last_error.clone(),
                )
            })
        };
        let Some((session, auth_kind, authenticated, session_expired, last_error)) = existing
        else {
            return Ok(Self::snapshot_status(instance_id, None));
        };
        let Some(session) = session else {
            return Ok(SessionStatusData {
                instance_id: instance_id.to_string(),
                authenticated,
                session_expired,
                auth_type: auth_kind,
                state: state_label(authenticated, session_expired, last_error.as_deref()),
                last_error,
            });
        };
        match tokio::time::timeout(std::time::Duration::from_secs(8), check_session(&session)).await
        {
            Ok(Ok(SessionProbe::Authenticated)) => {
                let mut states = self.states.lock().await;
                if let Some(state) = states.get_mut(instance_id) {
                    state.authenticated = true;
                    state.session_expired = false;
                    state.last_error = None;
                }
                Ok(SessionStatusData {
                    instance_id: instance_id.to_string(),
                    authenticated: true,
                    session_expired: false,
                    auth_type: auth_kind,
                    state: "authenticated".to_string(),
                    last_error: None,
                })
            }
            Ok(Ok(SessionProbe::Expired(reason))) => {
                let mut states = self.states.lock().await;
                let state = states.entry(instance_id.to_string()).or_default();
                state.session = None;
                state.authenticated = false;
                state.session_expired = true;
                state.last_error = Some(reason.clone());
                Ok(SessionStatusData {
                    instance_id: stored.instance_id,
                    authenticated: false,
                    session_expired: true,
                    auth_type: auth_kind,
                    state: "session_expired".to_string(),
                    last_error: Some(reason),
                })
            }
            Ok(Err(err)) => {
                let mut states = self.states.lock().await;
                let state = states.entry(instance_id.to_string()).or_default();
                state.authenticated = false;
                state.session_expired = false;
                state.last_error = Some(err.message.clone());
                Ok(SessionStatusData {
                    instance_id: stored.instance_id,
                    authenticated: false,
                    session_expired: false,
                    auth_type: auth_kind,
                    state: "error".to_string(),
                    last_error: Some(err.message),
                })
            }
            Err(_) => {
                let message = "会话状态探测超时".to_string();
                let mut states = self.states.lock().await;
                let state = states.entry(stored.instance_id.clone()).or_default();
                state.authenticated = false;
                state.session_expired = false;
                state.last_error = Some(message.clone());
                Ok(SessionStatusData {
                    instance_id: stored.instance_id,
                    authenticated: false,
                    session_expired: false,
                    auth_type: auth_kind,
                    state: "error".to_string(),
                    last_error: Some(message),
                })
            }
        }
    }

    /// 清除本地会话；`remote_logout=true` 时尽力通知 Admin 登出。
    async fn clear_session(&self, instance_id: &str, remote_logout: bool) -> bool {
        let existing = {
            let mut states = self.states.lock().await;
            states.remove(instance_id)
        };
        let Some(state) = existing else {
            return false;
        };
        let had_session = state.session.is_some();
        if remote_logout {
            if let (Some(session), Some(kind)) = (state.session, state.auth_kind) {
                logout_with_adapters(&session, kind).await;
            }
        }
        had_session
    }

    fn snapshot_status(instance_id: &str, auth_kind: Option<AuthKind>) -> SessionStatusData {
        SessionStatusData {
            instance_id: instance_id.to_string(),
            authenticated: false,
            session_expired: false,
            auth_type: auth_kind,
            state: "unauthenticated".to_string(),
            last_error: None,
        }
    }
}

fn state_label(authenticated: bool, session_expired: bool, last_error: Option<&str>) -> String {
    if authenticated {
        "authenticated".to_string()
    } else if session_expired {
        "session_expired".to_string()
    } else if last_error.is_some() {
        "error".to_string()
    } else {
        "unauthenticated".to_string()
    }
}

fn build_view(
    stored: &StoredInstance,
    state: Option<&RuntimeState>,
    default_instance_id: Option<&str>,
) -> AdminInstanceView {
    let (auth_type, authenticated, session_expired, last_error) = match state {
        Some(s) => (
            s.auth_kind,
            s.authenticated,
            s.session_expired,
            s.last_error.clone(),
        ),
        None => (None, false, false, None),
    };
    AdminInstanceView {
        instance_id: stored.instance_id.clone(),
        name: stored.name.clone(),
        base_url: stored.base_url.clone(),
        username: stored.username.clone(),
        xxl_job_version: stored.xxl_job_version.clone(),
        timeout_ms: stored.timeout_ms,
        https: stored.https.clone(),
        is_default: default_instance_id == Some(stored.instance_id.as_str()),
        is_production: stored.is_production,
        environment: stored.environment.clone(),
        has_password: stored.has_password && stored.secrets_enc.is_some(),
        auth_type,
        authenticated,
        session_expired,
        state: state_label(authenticated, session_expired, last_error.as_deref()),
        last_error,
        created_at_ms: stored.created_at_ms,
        updated_at_ms: stored.updated_at_ms,
    }
}
