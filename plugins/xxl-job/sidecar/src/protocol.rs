//! 插件应用层协议：操作集合、参数 / 结果类型与超时。

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 应用层协议版本（与 manifest.sidecar.protocol 的传输协议版本独立）。
pub const API_VERSION: u32 = 1;

/// Sidecar 支持的操作方法（实例管理与通用基础能力）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Health,
    StorageGet,
    StorageSet,
    StorageDelete,
    StorageKeys,
    AdminList,
    AdminGet,
    AdminSave,
    AdminDelete,
    AdminDuplicate,
    AdminSetDefault,
    AdminTest,
    SessionLogin,
    SessionLogout,
    SessionStatus,
    DashboardOverview,
    JobList,
    JobGet,
    JobInsert,
    JobUpdate,
    JobDelete,
    JobStart,
    JobStop,
    JobTrigger,
    JobNextTriggerTime,
    ExecutorList,
    ExecutorRegistry,
    ExecutorMeta,
    ExecutorInsert,
    ExecutorUpdate,
    ExecutorDelete,
    LogList,
    LogStatus,
    LogGet,
    LogMeta,
    LogExecDetail,
    LogKill,
    GlueGet,
    GlueSave,
    GlueHistory,
    GlueRollback,
    DebugCrash,
}

impl Operation {
    pub const ALL: [Operation; 42] = [
        Operation::Health,
        Operation::StorageGet,
        Operation::StorageSet,
        Operation::StorageDelete,
        Operation::StorageKeys,
        Operation::AdminList,
        Operation::AdminGet,
        Operation::AdminSave,
        Operation::AdminDelete,
        Operation::AdminDuplicate,
        Operation::AdminSetDefault,
        Operation::AdminTest,
        Operation::SessionLogin,
        Operation::SessionLogout,
        Operation::SessionStatus,
        Operation::DashboardOverview,
        Operation::JobList,
        Operation::JobGet,
        Operation::JobInsert,
        Operation::JobUpdate,
        Operation::JobDelete,
        Operation::JobStart,
        Operation::JobStop,
        Operation::JobTrigger,
        Operation::JobNextTriggerTime,
        Operation::ExecutorList,
        Operation::ExecutorRegistry,
        Operation::ExecutorMeta,
        Operation::ExecutorInsert,
        Operation::ExecutorUpdate,
        Operation::ExecutorDelete,
        Operation::LogList,
        Operation::LogStatus,
        Operation::LogGet,
        Operation::LogMeta,
        Operation::LogExecDetail,
        Operation::LogKill,
        Operation::GlueGet,
        Operation::GlueSave,
        Operation::GlueHistory,
        Operation::GlueRollback,
        Operation::DebugCrash,
    ];

    pub fn parse(method: &str) -> Option<Self> {
        match method {
            "health" => Some(Self::Health),
            "storage.get" => Some(Self::StorageGet),
            "storage.set" => Some(Self::StorageSet),
            "storage.delete" => Some(Self::StorageDelete),
            "storage.keys" => Some(Self::StorageKeys),
            "admin.list" => Some(Self::AdminList),
            "admin.get" => Some(Self::AdminGet),
            "admin.save" => Some(Self::AdminSave),
            "admin.delete" => Some(Self::AdminDelete),
            "admin.duplicate" => Some(Self::AdminDuplicate),
            "admin.set_default" => Some(Self::AdminSetDefault),
            "admin.test" => Some(Self::AdminTest),
            "session.login" => Some(Self::SessionLogin),
            "session.logout" => Some(Self::SessionLogout),
            "session.status" => Some(Self::SessionStatus),
            "dashboard.overview" => Some(Self::DashboardOverview),
            "job.list" => Some(Self::JobList),
            "job.get" => Some(Self::JobGet),
            "job.insert" => Some(Self::JobInsert),
            "job.update" => Some(Self::JobUpdate),
            "job.delete" => Some(Self::JobDelete),
            "job.start" => Some(Self::JobStart),
            "job.stop" => Some(Self::JobStop),
            "job.trigger" => Some(Self::JobTrigger),
            "job.next_trigger_time" => Some(Self::JobNextTriggerTime),
            "executor.list" => Some(Self::ExecutorList),
            "executor.registry" => Some(Self::ExecutorRegistry),
            "executor.meta" => Some(Self::ExecutorMeta),
            "executor.insert" => Some(Self::ExecutorInsert),
            "executor.update" => Some(Self::ExecutorUpdate),
            "executor.delete" => Some(Self::ExecutorDelete),
            "log.list" => Some(Self::LogList),
            "log.status" => Some(Self::LogStatus),
            "log.get" => Some(Self::LogGet),
            "log.meta" => Some(Self::LogMeta),
            "log.exec_detail" => Some(Self::LogExecDetail),
            "log.kill" => Some(Self::LogKill),
            "glue.get" => Some(Self::GlueGet),
            "glue.save" => Some(Self::GlueSave),
            "glue.history" => Some(Self::GlueHistory),
            "glue.rollback" => Some(Self::GlueRollback),
            "debug.crash" => Some(Self::DebugCrash),
            _ => None,
        }
    }

    pub fn method(self) -> &'static str {
        match self {
            Self::Health => "health",
            Self::StorageGet => "storage.get",
            Self::StorageSet => "storage.set",
            Self::StorageDelete => "storage.delete",
            Self::StorageKeys => "storage.keys",
            Self::AdminList => "admin.list",
            Self::AdminGet => "admin.get",
            Self::AdminSave => "admin.save",
            Self::AdminDelete => "admin.delete",
            Self::AdminDuplicate => "admin.duplicate",
            Self::AdminSetDefault => "admin.set_default",
            Self::AdminTest => "admin.test",
            Self::SessionLogin => "session.login",
            Self::SessionLogout => "session.logout",
            Self::SessionStatus => "session.status",
            Self::DashboardOverview => "dashboard.overview",
            Self::JobList => "job.list",
            Self::JobGet => "job.get",
            Self::JobInsert => "job.insert",
            Self::JobUpdate => "job.update",
            Self::JobDelete => "job.delete",
            Self::JobStart => "job.start",
            Self::JobStop => "job.stop",
            Self::JobTrigger => "job.trigger",
            Self::JobNextTriggerTime => "job.next_trigger_time",
            Self::ExecutorList => "executor.list",
            Self::ExecutorRegistry => "executor.registry",
            Self::ExecutorMeta => "executor.meta",
            Self::ExecutorInsert => "executor.insert",
            Self::ExecutorUpdate => "executor.update",
            Self::ExecutorDelete => "executor.delete",
            Self::LogList => "log.list",
            Self::LogStatus => "log.status",
            Self::LogGet => "log.get",
            Self::LogMeta => "log.meta",
            Self::LogExecDetail => "log.exec_detail",
            Self::LogKill => "log.kill",
            Self::GlueGet => "glue.get",
            Self::GlueSave => "glue.save",
            Self::GlueHistory => "glue.history",
            Self::GlueRollback => "glue.rollback",
            Self::DebugCrash => "debug.crash",
        }
    }

    /// 单次短 RPC 的 Sidecar 内部超时（Supervisor 请求通道为 30s）。
    pub fn timeout(self) -> Duration {
        match self {
            Self::Health => Duration::from_secs(5),
            Self::StorageGet | Self::StorageSet | Self::StorageDelete | Self::StorageKeys => {
                Duration::from_secs(5)
            }
            Self::AdminList
            | Self::AdminGet
            | Self::AdminDelete
            | Self::AdminDuplicate
            | Self::AdminSetDefault => Duration::from_secs(5),
            Self::AdminSave => Duration::from_secs(10),
            Self::AdminTest | Self::SessionLogin | Self::SessionStatus | Self::SessionLogout => {
                Duration::from_secs(25)
            }
            Self::JobList
            | Self::JobGet
            | Self::JobInsert
            | Self::JobUpdate
            | Self::JobDelete
            | Self::JobStart
            | Self::JobStop
            | Self::JobTrigger
            | Self::JobNextTriggerTime
            | Self::ExecutorList
            | Self::ExecutorRegistry
            | Self::ExecutorMeta
            | Self::ExecutorInsert
            | Self::ExecutorUpdate
            | Self::ExecutorDelete
            | Self::DashboardOverview
            | Self::LogList
            | Self::LogStatus
            | Self::LogGet
            | Self::LogMeta
            | Self::LogExecDetail
            | Self::LogKill
            | Self::GlueGet
            | Self::GlueSave
            | Self::GlueHistory
            | Self::GlueRollback => Duration::from_secs(25),
            Self::DebugCrash => Duration::from_secs(1),
        }
    }

    /// 仅测试模式可用的操作（正式安装默认拒绝）。
    pub fn test_only(self) -> bool {
        matches!(self, Self::DebugCrash)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthData {
    pub status: String,
    pub sidecar_version: String,
    pub protocol_version: u32,
    pub api_version: u32,
    pub uptime_ms: u64,
    pub storage_ok: bool,
    pub storage_keys: usize,
    pub test_mode: bool,
    pub operations: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub storage_error: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StorageGetParams {
    pub key: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StorageSetParams {
    pub key: String,
    pub value: Value,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StorageDeleteParams {
    pub key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageGetData {
    pub key: String,
    pub value: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageSetData {
    pub key: String,
    pub saved: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageDeleteData {
    pub key: String,
    pub deleted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageKeysData {
    pub keys: Vec<String>,
}

/// 业务方法分发结果。
pub type OperationResult = Result<Value, crate::error::OperationError>;

// ---------------------------------------------------------------------------
// Admin 实例与认证会话
// ---------------------------------------------------------------------------

fn default_true() -> bool {
    true
}

pub fn default_timeout_ms() -> u64 {
    5_000
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct HttpsConfig {
    /// 默认开启 TLS 证书校验；关闭需用户显式选择并承担中间人风险。
    #[serde(default = "default_true")]
    pub verify_tls: bool,
    /// 可选自定义 CA 证书（PEM，公开证书，非私钥）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ca_cert: Option<String>,
}

impl Default for HttpsConfig {
    fn default() -> Self {
        Self {
            verify_tls: true,
            ca_cert: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AuthKind {
    Legacy,
    Sso,
}

impl AuthKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Legacy => "legacy",
            Self::Sso => "sso",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdminSaveParams {
    #[serde(default)]
    pub instance_id: Option<String>,
    pub name: String,
    pub base_url: String,
    pub username: String,
    /// 新增时必填；编辑时缺省 / 空串表示保留旧密码。
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub xxl_job_version: Option<String>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
    #[serde(default)]
    pub https: Option<HttpsConfig>,
    #[serde(default)]
    pub is_default: Option<bool>,
    #[serde(default)]
    pub is_production: Option<bool>,
    #[serde(default)]
    pub environment: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdminIdParams {
    pub instance_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdminTestParams {
    #[serde(default)]
    pub instance_id: Option<String>,
    #[serde(default)]
    pub base_url: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub xxl_job_version: Option<String>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
    #[serde(default)]
    pub https: Option<HttpsConfig>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdminDeleteParams {
    pub instance_id: String,
    /// 删除前必须由调用方显式确认。
    #[serde(default)]
    pub confirm: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdminDuplicateParams {
    pub instance_id: String,
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DashboardOverviewParams {
    pub instance_id: String,
    #[serde(default)]
    pub days: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminInstanceView {
    pub instance_id: String,
    pub name: String,
    pub base_url: String,
    pub username: String,
    pub xxl_job_version: String,
    pub timeout_ms: u64,
    pub https: HttpsConfig,
    pub is_default: bool,
    pub is_production: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<String>,
    pub has_password: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auth_type: Option<AuthKind>,
    pub authenticated: bool,
    pub session_expired: bool,
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminListData {
    pub instances: Vec<AdminInstanceView>,
    pub default_instance_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminSaveData {
    pub instance: AdminInstanceView,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminDeleteData {
    pub instance_id: String,
    pub deleted: bool,
    pub session_released: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminDuplicateData {
    pub instance: AdminInstanceView,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminSetDefaultData {
    pub default_instance_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminTestData {
    pub reachable: bool,
    pub authenticated: bool,
    pub auth_type: AuthKind,
    pub detect_order: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionStatusData {
    pub instance_id: String,
    pub authenticated: bool,
    pub session_expired: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auth_type: Option<AuthKind>,
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionLoginData {
    pub instance_id: String,
    pub authenticated: bool,
    pub auth_type: AuthKind,
}

// ---------------------------------------------------------------------------
// Admin API 适配层参数
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobListParams {
    pub instance_id: String,
    #[serde(default)]
    pub job_group: Option<i64>,
    #[serde(default)]
    pub trigger_status: Option<i64>,
    #[serde(default)]
    pub keyword: Option<String>,
    #[serde(default)]
    pub executor_handler: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub offset: Option<u64>,
    #[serde(default)]
    pub pagesize: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobUpsertParams {
    pub instance_id: String,
    pub job: Value,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstanceTargetParams {
    pub instance_id: String,
    pub id: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobTriggerParams {
    pub instance_id: String,
    pub id: i64,
    #[serde(default)]
    pub executor_param: Option<String>,
    #[serde(default)]
    pub address_list: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobNextTriggerParams {
    pub instance_id: String,
    pub schedule_type: String,
    pub schedule_conf: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExecutorListParams {
    pub instance_id: String,
    #[serde(default)]
    pub appname: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub offset: Option<u64>,
    #[serde(default)]
    pub pagesize: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExecutorUpsertParams {
    pub instance_id: String,
    pub executor: Value,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LogListParams {
    pub instance_id: String,
    pub job_group: i64,
    pub job_id: i64,
    #[serde(default)]
    pub log_status: Option<i64>,
    #[serde(default)]
    pub filter_time: Option<String>,
    #[serde(default)]
    pub offset: Option<u64>,
    #[serde(default)]
    pub pagesize: Option<u64>,
    /// 调度结果过滤：缺失/0 不过滤，1=调度成功，2=调度失败。
    #[serde(default)]
    pub trigger_result: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LogStatusParams {
    pub instance_id: String,
    pub job_group: i64,
    pub job_id: i64,
    pub log_id: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LogExecDetailParams {
    pub instance_id: String,
    pub log_id: i64,
    #[serde(default)]
    pub from_line_num: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GlueGetParams {
    pub instance_id: String,
    pub job_id: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GlueSaveParams {
    pub instance_id: String,
    pub id: i64,
    pub glue_source: String,
    pub glue_remark: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GlueHistoryParams {
    pub instance_id: String,
    pub job_id: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GlueRollbackParams {
    pub instance_id: String,
    pub job_id: i64,
    pub log_id: i64,
}
