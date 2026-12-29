//! 统一认证适配层：`XxlJobAuthProvider`。
//!
//! XXL-JOB 存在两套真实登录实现：
//! - 2.3.x–3.1.x：`POST /login` → Cookie `XXL_JOB_LOGIN_IDENTITY`；
//! - 3.2.0+（xxl-sso）：`POST /auth/doLogin` → Cookie `xxl_job_login_token`。
//!
//! 两者参数均为 `userName / password / ifRemember`，响应均为 JSON `code`，
//! 但登录路径、登出路径和 Cookie 名不同。本模块只依据接口行为适配，
//! 不假设版本号；Cookie 只存在于内存 Cookie jar 中。

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use reqwest::cookie::{CookieStore, Jar};
use reqwest::header::{CONTENT_TYPE, LOCATION};
use reqwest::redirect::Policy;
use reqwest::Client;
use serde_json::Value;
use url::Url;

use crate::error::{ErrorCode, OperationError};
use crate::instances::join_endpoint;
use crate::protocol::{AuthKind, HttpsConfig};

pub(crate) const DEFAULT_MAX_BODY_BYTES: usize = 2 * 1024 * 1024;
pub(crate) const LOG_MAX_BODY_BYTES: usize = 32 * 1024 * 1024;
pub(crate) const LOG_SEGMENT_MAX_BYTES: usize = 512 * 1024;
const LEGACY_COOKIE: &str = "XXL_JOB_LOGIN_IDENTITY";
const SSO_COOKIE: &str = "xxl_job_login_token";

/// 一次 HTTP 响应（已按大小限制读取；不记录请求 / 响应原文）。
pub(crate) struct HttpReply {
    pub(crate) status: u16,
    pub(crate) content_type: String,
    pub(crate) location: Option<String>,
    pub(crate) body: Vec<u8>,
}

/// 单个 Admin 实例的内存 HTTP 会话：Client + Cookie jar（进程退出即释放）。
pub struct HttpSession {
    base: Url,
    client: Client,
    jar: Arc<Jar>,
}

impl HttpSession {
    pub fn new(
        base_url: &str,
        timeout_ms: u64,
        https: &HttpsConfig,
    ) -> Result<Self, OperationError> {
        let base =
            Url::parse(base_url).map_err(|_| OperationError::invalid("Admin 地址格式不正确"))?;
        if base.scheme() != "http" && base.scheme() != "https" {
            return Err(OperationError::invalid("Admin 地址仅支持 http / https"));
        }
        let jar = Arc::new(Jar::default());
        let mut builder = Client::builder()
            .cookie_provider(jar.clone())
            .redirect(Policy::none())
            .timeout(Duration::from_millis(timeout_ms))
            .connect_timeout(Duration::from_millis(timeout_ms.min(5_000)));
        if !https.verify_tls {
            builder = builder.danger_accept_invalid_certs(true);
        }
        if let Some(pem) = &https.ca_cert {
            let cert = reqwest::Certificate::from_pem(pem.as_bytes())
                .map_err(|_| OperationError::invalid("CA 证书解析失败（需为 PEM 格式）"))?;
            builder = builder.add_root_certificate(cert);
        }
        let client = builder
            .build()
            .map_err(|e| OperationError::invalid(format!("无法创建 HTTP 客户端：{e}")))?;
        Ok(Self { base, client, jar })
    }

    pub fn base_url(&self) -> &Url {
        &self.base
    }

    fn endpoint(&self, relative: &str) -> Result<Url, OperationError> {
        join_endpoint(&self.base, relative)
    }

    fn has_expected_cookie(&self, expected: &str) -> bool {
        let Some(header) = self.jar.cookies(&self.base) else {
            return false;
        };
        let Ok(value) = header.to_str() else {
            return false;
        };
        value.split(';').any(|pair| {
            pair.trim()
                .split_once('=')
                .map(|(name, _)| name.trim() == expected)
                .unwrap_or(false)
        })
    }

    fn has_any_cookie(&self) -> bool {
        self.jar.cookies(&self.base).is_some()
    }

    async fn send(
        &self,
        request: reqwest::RequestBuilder,
        path_label: &str,
    ) -> Result<HttpReply, OperationError> {
        self.send_with_limit(request, path_label, DEFAULT_MAX_BODY_BYTES)
            .await
    }

    pub(crate) async fn send_with_limit(
        &self,
        request: reqwest::RequestBuilder,
        path_label: &str,
        max_bytes: usize,
    ) -> Result<HttpReply, OperationError> {
        let response = request.send().await.map_err(|err| {
            if err.is_timeout() {
                OperationError {
                    retryable: true,
                    ..OperationError::with_code(
                        ErrorCode::AdminTimeout,
                        format!("请求 Admin 超时（{path_label}）"),
                    )
                }
            } else {
                OperationError {
                    retryable: true,
                    ..OperationError::with_code(
                        ErrorCode::AdminUnreachable,
                        format!(
                            "无法连接 Admin（{path_label}）：{}",
                            sanitize(&err.to_string())
                        ),
                    )
                }
            }
        })?;
        let status = response.status().as_u16();
        let content_type = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        let location = response
            .headers()
            .get(LOCATION)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        if let Some(len) = response.content_length() {
            if len as usize > max_bytes {
                return Err(OperationError::with_code(
                    ErrorCode::ApiIncompatible,
                    format!("Admin 响应体超过 {} MiB 上限", max_bytes / (1024 * 1024)),
                ));
            }
        }
        // 流式分块读取，边读边限制总大小，避免一次性分配超大响应。
        let mut response = response;
        let mut body: Vec<u8> = Vec::new();
        loop {
            let chunk = response.chunk().await.map_err(|err| {
                if err.is_timeout() {
                    OperationError::with_code(ErrorCode::AdminTimeout, "读取 Admin 响应超时")
                } else {
                    OperationError::with_code(ErrorCode::AdminUnreachable, "读取 Admin 响应失败")
                }
            })?;
            let Some(chunk) = chunk else { break };
            if body.len().saturating_add(chunk.len()) > max_bytes {
                return Err(OperationError::with_code(
                    ErrorCode::ApiIncompatible,
                    format!("Admin 响应体超过 {} MiB 上限", max_bytes / (1024 * 1024)),
                ));
            }
            body.extend_from_slice(&chunk);
        }
        Ok(HttpReply {
            status,
            content_type,
            location,
            body,
        })
    }

    pub(crate) async fn post_form(
        &self,
        relative: &str,
        fields: &[(&str, &str)],
    ) -> Result<HttpReply, OperationError> {
        let url = self.endpoint(relative)?;
        let path_label = url.path().to_string();
        let body = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(fields.iter().copied())
            .finish();
        let request = self
            .client
            .post(url)
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(body);
        self.send(request, &path_label).await
    }

    pub(crate) async fn get(&self, relative_with_query: &str) -> Result<HttpReply, OperationError> {
        let url = self.endpoint(relative_with_query)?;
        let path_label = url.path().to_string();
        let request = self.client.get(url);
        self.send(request, &path_label).await
    }

    pub(crate) async fn get_with_limit(
        &self,
        relative_with_query: &str,
        max_bytes: usize,
    ) -> Result<HttpReply, OperationError> {
        let url = self.endpoint(relative_with_query)?;
        let path_label = url.path().to_string();
        let request = self.client.get(url);
        self.send_with_limit(request, &path_label, max_bytes).await
    }

    /// 用受保护接口探测会话是否有效。
    ///
    /// - 302/303/401/403、Location 指向登录页、HTML 响应 → 会话过期；
    /// - JSON `code == 200` → 会话有效；
    /// - 网络错误 → 调用方按连接错误处理，不误判为过期。
    pub async fn probe_session(&self) -> Result<SessionProbe, OperationError> {
        let url = self.endpoint("jobinfo/nextTriggerTime")?;
        let mut endpoint = url;
        endpoint.set_query(Some("scheduleType=NONE&scheduleConf="));
        let path_label = endpoint.path().to_string();
        let reply = self.send(self.client.get(endpoint), &path_label).await?;
        Ok(classify_probe_reply(&reply))
    }

    fn clear_cookies(&self) {
        // Jar 是进程内内存容器；重建 session 即可丢弃全部 Cookie。
        // reqwest::cookie::Jar 没有显式 clear API，这里不做额外持久化。
    }
}

pub enum SessionProbe {
    Authenticated,
    Expired(String),
}

fn classify_probe_reply(reply: &HttpReply) -> SessionProbe {
    if reply.status == 301
        || reply.status == 302
        || reply.status == 303
        || reply.status == 401
        || reply.status == 403
    {
        let target = reply.location.as_deref().unwrap_or("");
        return SessionProbe::Expired(if target.contains("login") || target.contains("toLogin") {
            "会话已失效（重定向到登录页）".to_string()
        } else {
            format!("会话已失效（HTTP {}）", reply.status)
        });
    }
    if reply.content_type.contains("text/html") {
        return SessionProbe::Expired("会话已失效（返回登录页面）".to_string());
    }
    if reply.status != 200 {
        return SessionProbe::Expired(format!("会话已失效（HTTP {}）", reply.status));
    }
    match serde_json::from_slice::<Value>(&reply.body) {
        Ok(json) => {
            let code = json.get("code").and_then(json_code);
            if code == Some(200) {
                SessionProbe::Authenticated
            } else {
                let msg = json
                    .get("msg")
                    .and_then(Value::as_str)
                    .unwrap_or("会话校验失败");
                SessionProbe::Expired(format!("会话已失效（{msg}）"))
            }
        }
        Err(_) => SessionProbe::Expired("会话已失效（响应不是 JSON）".to_string()),
    }
}

fn json_code(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_str().and_then(|s| s.parse::<i64>().ok()))
}

fn sanitize(raw: &str) -> String {
    // 网络错误消息可能包含 URL 或系统细节；截断并移除换行，避免日志膨胀。
    let flat: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let mut truncated = flat;
    if truncated.chars().count() > 240 {
        truncated = truncated.chars().take(240).collect();
    }
    truncated
}

fn parse_login_reply(
    reply: &HttpReply,
    cookie_name: &str,
    session: &HttpSession,
) -> Result<(), OperationError> {
    if reply.status == 404 || reply.status == 405 || (300..400).contains(&reply.status) {
        return Err(OperationError::with_code(
            ErrorCode::ApiIncompatible,
            format!("当前 Admin 不支持该登录入口（HTTP {}）", reply.status),
        ));
    }
    if reply.status == 401 || reply.status == 403 {
        return Err(OperationError::with_code(
            ErrorCode::AuthFailed,
            "Admin 拒绝了登录请求",
        ));
    }
    if reply.status >= 500 {
        return Err(OperationError::with_code(
            ErrorCode::AdminHttpError,
            format!("Admin 返回错误（HTTP {}）", reply.status),
        ));
    }
    if reply.content_type.contains("text/html") {
        return Err(OperationError::with_code(
            ErrorCode::ApiIncompatible,
            "该登录入口返回了 HTML 页面，可能不是对应版本的登录接口",
        ));
    }
    if reply.status != 200 {
        return Err(OperationError::with_code(
            ErrorCode::AdminHttpError,
            format!("Admin 返回非预期状态（HTTP {}）", reply.status),
        ));
    }
    let json: Value = serde_json::from_slice(&reply.body).map_err(|_| {
        OperationError::with_code(
            ErrorCode::ApiIncompatible,
            "登录响应不是 JSON，可能不是 XXL-JOB Admin 或接口版本不匹配",
        )
    })?;
    let code = json.get("code").and_then(json_code);
    if code != Some(200) {
        let msg = json
            .get("msg")
            .and_then(Value::as_str)
            .or_else(|| json.get("message").and_then(Value::as_str))
            .unwrap_or("账号或密码错误");
        return Err(OperationError::with_code(
            ErrorCode::AuthFailed,
            format!("登录失败：{}", sanitize(msg)),
        ));
    }
    if !session.has_expected_cookie(cookie_name) && !session.has_any_cookie() {
        return Err(OperationError::with_code(
            ErrorCode::AuthFailed,
            "登录响应成功但未收到会话 Cookie",
        ));
    }
    Ok(())
}

/// 统一认证适配层。
#[async_trait]
pub trait XxlJobAuthProvider: Send + Sync {
    fn kind(&self) -> AuthKind;
    fn cookie_name(&self) -> &'static str;
    fn login_path(&self) -> &'static str;
    fn logout_path(&self) -> &'static str;

    async fn login(
        &self,
        session: &HttpSession,
        username: &str,
        password: &str,
    ) -> Result<(), OperationError> {
        let reply = session
            .post_form(
                self.login_path(),
                &[
                    ("userName", username),
                    ("password", password),
                    ("ifRemember", "off"),
                ],
            )
            .await?;
        parse_login_reply(&reply, self.cookie_name(), session)
    }

    async fn logout(&self, session: &HttpSession) -> Result<(), OperationError> {
        let reply = session.post_form(self.logout_path(), &[]).await?;
        if reply.status == 404 || reply.status == 405 {
            return Ok(());
        }
        if reply.status >= 500 {
            return Err(OperationError::with_code(
                ErrorCode::AdminHttpError,
                format!("Admin 登出失败（HTTP {}）", reply.status),
            ));
        }
        Ok(())
    }
}

pub struct LegacyAuthProvider;
pub struct SsoAuthProvider;

#[async_trait]
impl XxlJobAuthProvider for LegacyAuthProvider {
    fn kind(&self) -> AuthKind {
        AuthKind::Legacy
    }
    fn cookie_name(&self) -> &'static str {
        LEGACY_COOKIE
    }
    fn login_path(&self) -> &'static str {
        "login"
    }
    fn logout_path(&self) -> &'static str {
        "logout"
    }
}

#[async_trait]
impl XxlJobAuthProvider for SsoAuthProvider {
    fn kind(&self) -> AuthKind {
        AuthKind::Sso
    }
    fn cookie_name(&self) -> &'static str {
        SSO_COOKIE
    }
    fn login_path(&self) -> &'static str {
        "auth/doLogin"
    }
    fn logout_path(&self) -> &'static str {
        "auth/logout"
    }
}

/// 根据版本字段得到尝试顺序（`auto` 先 SSO 再旧版）。
pub fn provider_order(version: &str) -> Vec<Box<dyn XxlJobAuthProvider>> {
    let legacy_first = matches!(version, "2.3" | "2.4" | "2.5" | "3.0" | "3.1");
    if legacy_first {
        vec![Box::new(LegacyAuthProvider), Box::new(SsoAuthProvider)]
    } else {
        vec![Box::new(SsoAuthProvider), Box::new(LegacyAuthProvider)]
    }
}

/// 依次尝试认证提供方；命中可识别的登录接口后以该结果为准。
pub async fn login_with_adapters(
    session: &HttpSession,
    username: &str,
    password: &str,
    version: &str,
) -> Result<AuthKind, OperationError> {
    let providers = provider_order(version);
    let mut last_incompatible: Option<OperationError> = None;
    for provider in providers {
        match provider.login(session, username, password).await {
            Ok(()) => {
                // 独立探测一次受保护接口，确认 Cookie 真正可用。
                match tokio::time::timeout(Duration::from_secs(5), session.probe_session()).await {
                    Ok(Ok(SessionProbe::Authenticated)) => return Ok(provider.kind()),
                    Ok(Ok(SessionProbe::Expired(reason))) => {
                        return Err(OperationError::with_code(
                            ErrorCode::AuthFailed,
                            format!("登录成功但会话校验失败：{reason}"),
                        ))
                    }
                    Ok(Err(err)) => return Err(err),
                    Err(_) => {
                        return Err(OperationError {
                            retryable: true,
                            ..OperationError::with_code(ErrorCode::AdminTimeout, "验证登录会话超时")
                        })
                    }
                }
            }
            Err(err)
                if matches!(
                    err.code,
                    ErrorCode::ApiIncompatible | ErrorCode::NotFound | ErrorCode::MethodNotFound
                ) =>
            {
                last_incompatible = Some(err);
            }
            Err(err) => return Err(err),
        }
    }
    Err(last_incompatible.unwrap_or_else(|| {
        OperationError::with_code(
            ErrorCode::ApiIncompatible,
            "未找到可用的 XXL-JOB Admin 登录入口",
        )
    }))
}

/// 登出辅助：任何失败都不应阻止本地会话清理。
pub async fn logout_with_adapters(session: &HttpSession, kind: AuthKind) {
    let logout = async {
        match kind {
            AuthKind::Legacy => LegacyAuthProvider.logout(session).await,
            AuthKind::Sso => SsoAuthProvider.logout(session).await,
        }
    };
    // 登出只是尽力通知服务端；本地会话无论如何都会丢弃，不能长时间阻塞操作。
    match tokio::time::timeout(Duration::from_secs(2), logout).await {
        Ok(Ok(())) => {}
        Ok(Err(err)) => {
            tracing::warn!(
                code = ?err.code,
                "Admin 登出请求未成功（本地会话仍将清理）"
            );
        }
        Err(_) => {
            tracing::warn!("Admin 登出请求超时（本地会话仍将清理）");
        }
    }
    session.clear_cookies();
}

/// 检查一个已登录会话是否过期。
pub async fn check_session(session: &HttpSession) -> Result<SessionProbe, OperationError> {
    session.probe_session().await
}
