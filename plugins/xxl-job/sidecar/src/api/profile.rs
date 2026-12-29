//! API Profile 与版本能力探测。
//!
//! 不信任单一版本号字符串：登录成功后通过真实接口响应的形状与参数要求
//! 探测当前 Admin 的 API 家族；版本选择仅在显式指定时作为探测失败的回退。

use serde_json::Value;

use crate::auth::HttpSession;
use crate::error::{ErrorCode, OperationError};
use crate::instances::join_endpoint;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiFamily {
    /// 2.3.x–3.2.x：旧分页 / ReturnT，但 3.2.0 使用 xxl-sso 登录。
    Legacy,
    /// 3.3.0–3.4.x：Response<PageModel> + offset/pagesize + jobDesc。
    V33,
    /// 3.5.0+：Response<PageModel> + offset/pagesize + name（jobDesc 更名）。
    V35,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pagination {
    StartLength,
    OffsetPagesize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobNameField {
    JobDesc,
    Name,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobWriteStyle {
    AddRemove,
    InsertDelete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutorWriteStyle {
    SaveRemove,
    InsertDelete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutorTitleField {
    Title,
    Name,
}

#[derive(Debug, Clone)]
pub struct ApiProfile {
    pub family: ApiFamily,
    pub pagination: Pagination,
    pub job_name_field: JobNameField,
    pub job_write_style: JobWriteStyle,
    pub executor_write_style: ExecutorWriteStyle,
    pub executor_title_field: ExecutorTitleField,
    pub detected: bool,
}

impl ApiProfile {
    pub fn from_family(family: ApiFamily, detected: bool) -> Self {
        match family {
            ApiFamily::Legacy => Self {
                family,
                pagination: Pagination::StartLength,
                job_name_field: JobNameField::JobDesc,
                job_write_style: JobWriteStyle::AddRemove,
                executor_write_style: ExecutorWriteStyle::SaveRemove,
                executor_title_field: ExecutorTitleField::Title,
                detected,
            },
            ApiFamily::V33 => Self {
                family,
                pagination: Pagination::OffsetPagesize,
                job_name_field: JobNameField::JobDesc,
                job_write_style: JobWriteStyle::InsertDelete,
                executor_write_style: ExecutorWriteStyle::InsertDelete,
                executor_title_field: ExecutorTitleField::Title,
                detected,
            },
            ApiFamily::V35 => Self {
                family,
                pagination: Pagination::OffsetPagesize,
                job_name_field: JobNameField::Name,
                job_write_style: JobWriteStyle::InsertDelete,
                executor_write_style: ExecutorWriteStyle::InsertDelete,
                executor_title_field: ExecutorTitleField::Name,
                detected,
            },
        }
    }

    /// 显式版本提示（`auto` 不提供回退）。
    pub fn from_hint(version: &str) -> Option<Self> {
        let family = match version {
            "2.3" | "2.4" | "2.5" | "3.0" | "3.1" | "3.2" => ApiFamily::Legacy,
            "3.3" | "3.4" => ApiFamily::V33,
            "3.5" => ApiFamily::V35,
            _ => return None,
        };
        Some(Self::from_family(family, false))
    }

    pub fn variant_name(&self) -> &'static str {
        match self.family {
            ApiFamily::Legacy => "legacy",
            ApiFamily::V33 => "sso-v33",
            ApiFamily::V35 => "sso-v35",
        }
    }

    /// 官方各版本均没有 GLUE 历史 JSON 接口（历史仅渲染在 HTML 页面中）。
    pub fn supports_glue_history(&self) -> bool {
        false
    }

    /// 官方各版本均没有 GLUE 版本回滚接口。
    pub fn supports_glue_rollback(&self) -> bool {
        false
    }

    pub fn executor_appname_editable(&self) -> bool {
        self.family != ApiFamily::V35
    }

    pub fn executor_access_token_supported(&self) -> bool {
        self.family == ApiFamily::V35
    }

    /// 3.3 / 3.4 的 joblog/pageList 要求 jobId >= 1，不能跨任务查询日志。
    pub fn logs_require_job_id(&self) -> bool {
        self.family == ApiFamily::V33
    }
}

pub struct VersionDetector;

impl VersionDetector {
    /// 通过真实分页请求探测 API 家族。
    ///
    /// 探测失败（网络错误 / 会话失效）会原样上抛；只有接口明确不接受时
    /// 才尝试下一个形态，最终无法识别返回 `API_INCOMPATIBLE`。
    pub async fn detect(
        session: &HttpSession,
        version_hint: &str,
    ) -> Result<ApiProfile, OperationError> {
        // 1. 新分页 + jobDesc：命中 V33；旧版会忽略未知参数并返回裸 Map。
        let v33_result = probe_page_list(
            session,
            "offset=0&pagesize=1&jobGroup=-1&triggerStatus=-1&jobDesc=&executorHandler=&author=",
        )
        .await;
        match v33_result {
            Ok(value) => {
                if value.get("recordsTotal").is_some() {
                    return Ok(ApiProfile::from_family(ApiFamily::Legacy, true));
                }
                if value.get("total").is_some() || value.get("data").is_some() {
                    if let Some(first) = value
                        .get("data")
                        .and_then(Value::as_array)
                        .and_then(|a| a.first())
                    {
                        if first.get("name").is_some() && first.get("jobDesc").is_none() {
                            return Ok(ApiProfile::from_family(ApiFamily::V35, true));
                        }
                    }
                    if probe_name_param(session).await? {
                        return Ok(ApiProfile::from_family(ApiFamily::V35, true));
                    }
                    return Ok(ApiProfile::from_family(ApiFamily::V33, true));
                }
            }
            Err(err) if err.code == ErrorCode::SessionExpired => return Err(err),
            Err(err) if is_network_error(err.code) => return Err(err),
            Err(_) => {}
        }

        // 1.5 新分页 + name（3.5+，jobDesc 更名后的控制器只接受 name）。
        let v35_result = probe_page_list(
            session,
            "offset=0&pagesize=1&jobGroup=-1&triggerStatus=-1&name=&executorHandler=&author=",
        )
        .await;
        match v35_result {
            Ok(value) => {
                if value.get("recordsTotal").is_some() {
                    return Ok(ApiProfile::from_family(ApiFamily::Legacy, true));
                }
                if value.get("total").is_some() || value.get("data").is_some() {
                    return Ok(ApiProfile::from_family(ApiFamily::V35, true));
                }
            }
            Err(err) if err.code == ErrorCode::SessionExpired => return Err(err),
            Err(err) if is_network_error(err.code) => return Err(err),
            Err(_) => {}
        }

        // 2. 旧分页 + jobDesc：命中 Legacy（含 3.2 混合态）。
        let legacy_query =
            "start=0&length=1&jobGroup=-1&triggerStatus=-1&jobDesc=&executorHandler=&author=";
        match probe_page_list(session, legacy_query).await {
            Ok(value) => {
                if value.get("recordsTotal").is_some() {
                    return Ok(ApiProfile::from_family(ApiFamily::Legacy, true));
                }
            }
            Err(err) if err.code == ErrorCode::SessionExpired => return Err(err),
            Err(err) if is_network_error(err.code) => return Err(err),
            Err(_) => {}
        }

        if let Some(profile) = ApiProfile::from_hint(version_hint) {
            return Ok(profile);
        }
        Err(OperationError::with_code(
            ErrorCode::ApiIncompatible,
            "无法识别当前 XXL-JOB Admin 的接口形态，请在实例配置中显式选择版本",
        ))
    }
}

fn is_network_error(code: ErrorCode) -> bool {
    matches!(code, ErrorCode::AdminUnreachable | ErrorCode::AdminTimeout)
}

async fn probe_page_list(session: &HttpSession, query: &str) -> Result<Value, OperationError> {
    let reply = session.get(&format!("jobinfo/pageList?{query}")).await?;
    let json = crate::api::parse::parse_json(&reply)?;
    Ok(match json.get("code") {
        Some(_) => crate::api::parse::unwrap_envelope(json)?,
        None => json,
    })
}

/// 3.5+ 的 `/jobinfo/pageList` 要求 `name` 参数；3.3/3.4 缺少 `jobDesc` 会返回 400。
async fn probe_name_param(session: &HttpSession) -> Result<bool, OperationError> {
    let reply = session
        .get("jobinfo/pageList?offset=0&pagesize=1&jobGroup=-1&triggerStatus=-1&name=__miyo_probe__&executorHandler=&author=")
        .await?;
    if reply.status == 200 && !reply.content_type.contains("text/html") {
        if let Ok(json) = serde_json::from_slice::<Value>(&reply.body) {
            return Ok(json.get("code").and_then(crate::api::parse::json_code) == Some(200));
        }
    }
    Ok(false)
}

/// 让编译器确认 `join_endpoint` 在 API 模块中的预期用途（路径拼接安全由它负责）。
#[allow(dead_code)]
fn _endpoint_shape_check(base: &url::Url) -> bool {
    join_endpoint(base, "jobinfo/pageList").is_ok()
}
