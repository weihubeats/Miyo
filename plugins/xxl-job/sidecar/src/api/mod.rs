//! XXL-JOB Admin API 适配层。
//!
//! `XxlJobAdminClient` 统一封装认证后的 HTTP 会话与 API Profile；
//! 子模块按任务 / 执行器 / 日志 / GLUE 暴露规范化操作，屏蔽不同版本
//! 路径、参数名、分页与响应包装差异。

mod parse;
pub mod profile;

use std::sync::Arc;

use serde_json::Value;

use crate::auth::HttpSession;
use crate::error::OperationError;

pub use profile::{
    ApiFamily, ApiProfile, ExecutorTitleField, JobNameField, JobWriteStyle, Pagination,
    VersionDetector,
};

pub(crate) use parse::parse_enveloped;

pub use self::dashboard::{overview as dashboard_overview, DashboardOverview};
pub use self::executor::{ExecutorApi, ExecutorListQuery};
pub use self::glue::GlueApi;
pub use self::job::{JobApi, JobListQuery, PageResult};
pub use self::log::{LogApi, LogListQuery};

pub mod dashboard;
pub mod executor;
pub mod glue;
pub mod job;
pub mod log;

/// 认证后的 Admin 客户端：共享同一 HTTP 会话（Cookie jar 只在内存）。
#[derive(Clone)]
pub struct XxlJobAdminClient {
    pub(crate) session: Arc<HttpSession>,
    pub(crate) profile: ApiProfile,
}

impl XxlJobAdminClient {
    pub fn new(session: Arc<HttpSession>, profile: ApiProfile) -> Self {
        Self { session, profile }
    }

    pub fn profile(&self) -> &ApiProfile {
        &self.profile
    }

    pub fn jobs(&self) -> JobApi<'_> {
        JobApi::new(self)
    }

    pub fn executors(&self) -> ExecutorApi<'_> {
        ExecutorApi::new(self)
    }

    pub fn logs(&self) -> LogApi<'_> {
        LogApi::new(self)
    }

    pub fn glue(&self) -> GlueApi<'_> {
        GlueApi::new(self)
    }

    pub(crate) async fn get_json(
        &self,
        relative_with_query: &str,
    ) -> Result<Value, OperationError> {
        let reply = self.session.get(relative_with_query).await?;
        parse_enveloped(&reply)
    }

    pub(crate) async fn post_form_json(
        &self,
        relative: &str,
        fields: &[(String, String)],
    ) -> Result<Value, OperationError> {
        let pairs: Vec<(&str, &str)> = fields
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let reply = self.session.post_form(relative, &pairs).await?;
        parse_enveloped(&reply)
    }
}

pub(crate) fn encode_query(pairs: &[(String, String)]) -> String {
    url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(pairs.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .finish()
}

pub(crate) fn page_params(profile: &ApiProfile, offset: u64, limit: u64) -> Vec<(String, String)> {
    match profile.pagination {
        Pagination::StartLength => vec![
            ("start".to_string(), offset.to_string()),
            ("length".to_string(), limit.to_string()),
        ],
        Pagination::OffsetPagesize => vec![
            ("offset".to_string(), offset.to_string()),
            ("pagesize".to_string(), limit.to_string()),
        ],
    }
}

/// 将扁平的 JSON 对象转换为表单字段（null 跳过；对象 / 嵌套数组拒绝）。
pub(crate) fn value_to_form(value: &Value) -> Result<Vec<(String, String)>, OperationError> {
    let Some(map) = value.as_object() else {
        return Err(OperationError::invalid("表单参数必须是 JSON 对象"));
    };
    let mut out = Vec::new();
    for (key, val) in map {
        match val {
            Value::Null => {}
            Value::String(s) => out.push((key.clone(), s.clone())),
            Value::Number(n) => out.push((key.clone(), n.to_string())),
            Value::Bool(b) => out.push((key.clone(), b.to_string())),
            Value::Array(arr) => {
                let joined = arr
                    .iter()
                    .map(|v| match v {
                        Value::String(s) => s.clone(),
                        Value::Number(n) => n.to_string(),
                        Value::Bool(b) => b.to_string(),
                        _ => String::new(),
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                out.push((key.clone(), joined));
            }
            Value::Object(_) => {
                return Err(OperationError::invalid(format!(
                    "字段 {key} 不支持嵌套对象"
                )))
            }
        }
    }
    Ok(out)
}

/// 兼容新旧任务名字段：输出统一为 `name`，并保留原始 `jobDesc` 可用于展示。
pub(crate) fn normalize_job(value: Value) -> Value {
    let Some(mut obj) = value.as_object().cloned() else {
        return value;
    };
    if !obj.contains_key("name") {
        if let Some(job_desc) = obj.get("jobDesc").cloned() {
            obj.insert("name".to_string(), job_desc);
        }
    }
    Value::Object(obj)
}
