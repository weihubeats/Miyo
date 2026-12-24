//! Kafka Sidecar 对外操作协议。
//!
//! 传输层复用 `miyo_sidecar::protocol` 的 `req/res/evt` 帧；本模块定义
//! Kafka 操作参数、结果信封与稳定错误码。连接、元数据与 Topic Admin
//! 操作默认走真实 `rdkafka` 后端；simulated 仅用于 IPC / 长任务联调。

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Kafka Sidecar 支持的操作方法。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Health,
    Connect,
    Disconnect,
    ListConnections,
    ConnectionStatus,
    ConnectionConfigList,
    ConnectionConfigGet,
    ConnectionConfigSave,
    ConnectionConfigDelete,
    ConnectionConfigDuplicate,
    ConnectionConfigSetDefault,
    ConnectionTest,
    ClusterMetadata,
    ClusterHealth,
    TopicList,
    TopicDetail,
    TopicCreate,
    TopicUpdateConfig,
    TopicAddPartitions,
    TopicDelete,
    AdminRequest,
    Produce,
    ConsumeStart,
    ConsumeStop,
    ConsumePause,
    ConsumeResume,
    TaskCancel,
    ConsumerGroupList,
    ConsumerGroupDetail,
    ConsumerGroupOverview,
    LagHistoryWatch,
    LagHistoryGet,
    LagHistorySampleNow,
    LagHistoryClear,
    TopicConsumers,
    TopicMessageSearch,
    MessageConsumers,
}

impl Operation {
    pub const ALL: [Operation; 37] = [
        Operation::Health,
        Operation::Connect,
        Operation::Disconnect,
        Operation::ListConnections,
        Operation::ConnectionStatus,
        Operation::ConnectionConfigList,
        Operation::ConnectionConfigGet,
        Operation::ConnectionConfigSave,
        Operation::ConnectionConfigDelete,
        Operation::ConnectionConfigDuplicate,
        Operation::ConnectionConfigSetDefault,
        Operation::ConnectionTest,
        Operation::ClusterMetadata,
        Operation::ClusterHealth,
        Operation::TopicList,
        Operation::TopicDetail,
        Operation::TopicCreate,
        Operation::TopicUpdateConfig,
        Operation::TopicAddPartitions,
        Operation::TopicDelete,
        Operation::AdminRequest,
        Operation::Produce,
        Operation::ConsumeStart,
        Operation::ConsumeStop,
        Operation::ConsumePause,
        Operation::ConsumeResume,
        Operation::TaskCancel,
        Operation::ConsumerGroupList,
        Operation::ConsumerGroupDetail,
        Operation::ConsumerGroupOverview,
        Operation::LagHistoryWatch,
        Operation::LagHistoryGet,
        Operation::LagHistorySampleNow,
        Operation::LagHistoryClear,
        Operation::TopicConsumers,
        Operation::TopicMessageSearch,
        Operation::MessageConsumers,
    ];

    pub fn parse(method: &str) -> Option<Self> {
        match method {
            "health" => Some(Self::Health),
            "connect" => Some(Self::Connect),
            "disconnect" => Some(Self::Disconnect),
            "list_connections" => Some(Self::ListConnections),
            "connection_status" => Some(Self::ConnectionStatus),
            "connection_config_list" => Some(Self::ConnectionConfigList),
            "connection_config_get" => Some(Self::ConnectionConfigGet),
            "connection_config_save" => Some(Self::ConnectionConfigSave),
            "connection_config_delete" => Some(Self::ConnectionConfigDelete),
            "connection_config_duplicate" => Some(Self::ConnectionConfigDuplicate),
            "connection_config_set_default" => Some(Self::ConnectionConfigSetDefault),
            "connection_test" => Some(Self::ConnectionTest),
            "cluster_metadata" => Some(Self::ClusterMetadata),
            "cluster_health" => Some(Self::ClusterHealth),
            "topic_list" => Some(Self::TopicList),
            "topic_detail" => Some(Self::TopicDetail),
            "topic_create" => Some(Self::TopicCreate),
            "topic_update_config" => Some(Self::TopicUpdateConfig),
            "topic_add_partitions" => Some(Self::TopicAddPartitions),
            "topic_delete" => Some(Self::TopicDelete),
            "admin_request" => Some(Self::AdminRequest),
            "produce" => Some(Self::Produce),
            "consume_start" => Some(Self::ConsumeStart),
            "consume_stop" => Some(Self::ConsumeStop),
            "consume_pause" => Some(Self::ConsumePause),
            "consume_resume" => Some(Self::ConsumeResume),
            "task_cancel" => Some(Self::TaskCancel),
            "consumer_group_list" => Some(Self::ConsumerGroupList),
            "consumer_group_detail" => Some(Self::ConsumerGroupDetail),
            "consumer_group_overview" => Some(Self::ConsumerGroupOverview),
            "lag_history_watch" => Some(Self::LagHistoryWatch),
            "lag_history_get" => Some(Self::LagHistoryGet),
            "lag_history_sample_now" => Some(Self::LagHistorySampleNow),
            "lag_history_clear" => Some(Self::LagHistoryClear),
            "topic_consumers" => Some(Self::TopicConsumers),
            "topic_message_search" => Some(Self::TopicMessageSearch),
            "message_consumers" => Some(Self::MessageConsumers),
            _ => None,
        }
    }

    pub fn method(self) -> &'static str {
        match self {
            Self::Health => "health",
            Self::Connect => "connect",
            Self::Disconnect => "disconnect",
            Self::ListConnections => "list_connections",
            Self::ConnectionStatus => "connection_status",
            Self::ConnectionConfigList => "connection_config_list",
            Self::ConnectionConfigGet => "connection_config_get",
            Self::ConnectionConfigSave => "connection_config_save",
            Self::ConnectionConfigDelete => "connection_config_delete",
            Self::ConnectionConfigDuplicate => "connection_config_duplicate",
            Self::ConnectionConfigSetDefault => "connection_config_set_default",
            Self::ConnectionTest => "connection_test",
            Self::ClusterMetadata => "cluster_metadata",
            Self::ClusterHealth => "cluster_health",
            Self::TopicList => "topic_list",
            Self::TopicDetail => "topic_detail",
            Self::TopicCreate => "topic_create",
            Self::TopicUpdateConfig => "topic_update_config",
            Self::TopicAddPartitions => "topic_add_partitions",
            Self::TopicDelete => "topic_delete",
            Self::AdminRequest => "admin_request",
            Self::Produce => "produce",
            Self::ConsumeStart => "consume_start",
            Self::ConsumeStop => "consume_stop",
            Self::ConsumePause => "consume_pause",
            Self::ConsumeResume => "consume_resume",
            Self::TaskCancel => "task_cancel",
            Self::ConsumerGroupList => "consumer_group_list",
            Self::ConsumerGroupDetail => "consumer_group_detail",
            Self::ConsumerGroupOverview => "consumer_group_overview",
            Self::LagHistoryWatch => "lag_history_watch",
            Self::LagHistoryGet => "lag_history_get",
            Self::LagHistorySampleNow => "lag_history_sample_now",
            Self::LagHistoryClear => "lag_history_clear",
            Self::TopicConsumers => "topic_consumers",
            Self::TopicMessageSearch => "topic_message_search",
            Self::MessageConsumers => "message_consumers",
        }
    }

    /// 单次短 RPC 的 Sidecar 内部超时。长任务在 `consume_start` 后立即返回，
    /// 由 task 事件推进，不受此限制；取消通过独立的 `task_cancel` 完成。
    pub fn timeout(self) -> Duration {
        match self {
            Self::Health => Duration::from_secs(5),
            Self::Connect => Duration::from_secs(25),
            Self::Disconnect => Duration::from_secs(10),
            Self::ListConnections => Duration::from_secs(5),
            Self::ConnectionStatus => Duration::from_secs(5),
            Self::ConnectionConfigList => Duration::from_secs(5),
            Self::ConnectionConfigGet => Duration::from_secs(5),
            Self::ConnectionConfigSave => Duration::from_secs(10),
            Self::ConnectionConfigDelete => Duration::from_secs(10),
            Self::ConnectionConfigDuplicate => Duration::from_secs(5),
            Self::ConnectionConfigSetDefault => Duration::from_secs(5),
            Self::ConnectionTest => Duration::from_secs(25),
            Self::ClusterMetadata => Duration::from_secs(20),
            Self::ClusterHealth => Duration::from_secs(20),
            Self::TopicList => Duration::from_secs(20),
            Self::TopicDetail => Duration::from_secs(20),
            Self::TopicCreate => Duration::from_secs(25),
            Self::TopicUpdateConfig => Duration::from_secs(25),
            Self::TopicAddPartitions => Duration::from_secs(25),
            Self::TopicDelete => Duration::from_secs(25),
            Self::AdminRequest => Duration::from_secs(25),
            Self::Produce => Duration::from_secs(25),
            Self::ConsumeStart => Duration::from_secs(10),
            Self::ConsumeStop => Duration::from_secs(5),
            Self::ConsumePause => Duration::from_secs(5),
            Self::ConsumeResume => Duration::from_secs(5),
            Self::TaskCancel => Duration::from_secs(5),
            Self::ConsumerGroupList => Duration::from_secs(20),
            Self::ConsumerGroupDetail => Duration::from_secs(20),
            Self::ConsumerGroupOverview => Duration::from_secs(20),
            Self::LagHistoryWatch => Duration::from_secs(10),
            Self::LagHistoryGet => Duration::from_secs(10),
            Self::LagHistorySampleNow => Duration::from_secs(25),
            Self::LagHistoryClear => Duration::from_secs(10),
            Self::TopicConsumers => Duration::from_secs(20),
            Self::TopicMessageSearch => Duration::from_secs(20),
            Self::MessageConsumers => Duration::from_secs(20),
        }
    }
}

/// 稳定错误码（业务结果信封内，不会因宿主错误模型扁平化而丢失）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    InvalidRequest,
    MethodNotFound,
    RequestTimeout,
    NotImplemented,
    ConnectionExists,
    ConnectionNotFound,
    ConnectionFailed,
    ConnectionInUse,
    ConfigNotFound,
    UnsupportedSecurityProtocol,
    UnsupportedSaslMechanism,
    SecretStoreError,
    ConfirmationRequired,
    TopicNotFound,
    TopicAlreadyExists,
    PermissionDenied,
    ConfigValidationFailed,
    AdminFailed,
    ProduceFailed,
    ConsumeFailed,
    GroupNotFound,
    TaskNotFound,
    TaskAlreadyFinished,
    Cancelled,
    Internal,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OperationError {
    pub code: ErrorCode,
    pub message: String,
    #[serde(default)]
    pub retryable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
}

impl OperationError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            retryable: false,
            details: None,
        }
    }

    pub fn retryable(mut self, retryable: bool) -> Self {
        self.retryable = retryable;
        self
    }

    pub fn with_details(mut self, details: Value) -> Self {
        self.details = Some(details);
        self
    }

    pub fn timeout(method: &str) -> Self {
        Self::new(
            ErrorCode::RequestTimeout,
            format!("Kafka sidecar 操作超时：{method}"),
        )
        .retryable(true)
    }

    pub fn not_implemented(method: &str) -> Self {
        Self::new(
            ErrorCode::NotImplemented,
            format!("{method} 将在后续任务实现；当前版本支持连接管理与 Broker 信息"),
        )
    }
}

/// `req` 帧 `result` 字段的统一业务信封。
///
/// 业务成功 / 失败都放在 `ok=true` 的 `res.result` 中，确保 code 不被宿主
/// Supervisor 的错误文本扁平化；`ok=false` 只用于传输/协议级异常。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OperationResponse {
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<OperationError>,
}

impl OperationResponse {
    pub fn success<T: Serialize>(data: T) -> Self {
        Self {
            success: true,
            data: Some(serde_json::to_value(data).unwrap_or(Value::Null)),
            error: None,
        }
    }

    pub fn failure(error: OperationError) -> Self {
        Self {
            success: false,
            data: None,
            error: Some(error),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthData {
    pub status: String,
    pub sidecar_version: String,
    pub protocol_version: u32,
    /// `rdkafka`（真实 Kafka 后端）/ `unavailable` / `simulated`。
    pub backend: String,
    pub real_kafka: bool,
    pub simulated: bool,
    pub uptime_ms: u64,
    pub active_tasks: usize,
    pub connections: usize,
    pub operations: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config_store_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrokerInfo {
    pub id: i32,
    pub host: String,
    pub port: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rack: Option<String>,
    pub simulated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionInfo {
    pub connection_id: String,
    pub name: String,
    pub bootstrap_servers: String,
    pub security_protocol: String,
    pub state: String,
    pub brokers: Vec<BrokerInfo>,
    pub simulated: bool,
    #[serde(default)]
    pub last_error: Option<String>,
    #[serde(default)]
    pub latency_ms: Option<u64>,
    #[serde(default)]
    pub active_consumers: usize,
    #[serde(default)]
    pub connected_at_ms: Option<i64>,
}

/// 连接参数（直连 / 测试草稿；包含凭据字段，刻意不实现 `Debug`，避免日志误打）。
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectParams {
    /// 已保存连接 ID；存在时使用持久化配置与加密凭据（忽略内联字段）。
    #[serde(default)]
    pub connection_id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub bootstrap_servers: Option<String>,
    #[serde(default = "default_security_protocol")]
    pub security_protocol: String,
    #[serde(default)]
    pub sasl_mechanism: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub ssl: Option<SslConfig>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

fn default_security_protocol() -> String {
    "PLAINTEXT".to_string()
}

/// TLS 材料：同样不实现 `Debug`。
#[derive(Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SslConfig {
    #[serde(default)]
    pub ca_cert: Option<String>,
    #[serde(default)]
    pub client_cert: Option<String>,
    #[serde(default)]
    pub client_key: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DisconnectParams {
    pub connection_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClusterMetadataParams {
    pub connection_id: String,
    #[serde(default)]
    pub topics: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdminRequestParams {
    pub connection_id: String,
    pub request: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageHeader {
    pub key: String,
    #[serde(default)]
    pub value: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProduceParams {
    pub connection_id: String,
    pub topic: String,
    #[serde(default)]
    pub key: Option<String>,
    pub value: String,
    /// `json` / `text` / `raw`；仅做请求校验，字节按 UTF-8 原样发送。
    #[serde(default)]
    pub value_format: Option<String>,
    #[serde(default)]
    pub headers: Vec<MessageHeader>,
    #[serde(default)]
    pub partition: Option<i32>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConsumeStartParams {
    pub connection_id: String,
    /// 首版真实消费一次只允许一个 Topic；保留数组字段兼容模拟后端与后续扩展。
    pub topics: Vec<String>,
    /// 指定 Partition；留空表示该 Topic 的全部分区。
    #[serde(default)]
    pub partition: Option<i32>,
    /// earliest / latest / offset / timestamp；默认 earliest。
    #[serde(default)]
    pub offset_mode: Option<String>,
    /// offset 模式必填：起始 Offset（>= 0）。
    #[serde(default)]
    pub start_offset: Option<i64>,
    /// timestamp 模式必填：起始时间毫秒（含该时间点之后的消息）。
    #[serde(default)]
    pub start_timestamp_ms: Option<i64>,
    /// 可选：结束时间毫秒（仅消费时间戳早于该时间点的消息）。
    #[serde(default)]
    pub end_timestamp_ms: Option<i64>,
    /// 最大消费条数（1..=50000）；默认 1000。
    #[serde(default)]
    pub max_messages: Option<u64>,
    /// 最大运行时间毫秒（1000..=3600000）；默认 60000。
    #[serde(default)]
    pub max_duration_ms: Option<u64>,
    /// 仅模拟后端使用。
    #[serde(default)]
    pub poll_interval_ms: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConsumeStopParams {
    pub task_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskCancelParams {
    pub task_id: String,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectionConfigInput {
    pub name: String,
    pub bootstrap_servers: String,
    #[serde(default = "default_security_protocol")]
    pub security_protocol: String,
    #[serde(default)]
    pub sasl_mechanism: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    /// None = 编辑时保留原密码；Some("") = 清除；Some(非空) = 设置。
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub ssl: Option<SslConfig>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectionConfigSaveParams {
    #[serde(default)]
    pub connection_id: Option<String>,
    pub config: ConnectionConfigInput,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectionConfigDeleteParams {
    pub connection_id: String,
    #[serde(default)]
    pub force: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectionConfigDuplicateParams {
    pub connection_id: String,
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectionConfigIdParams {
    pub connection_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectionStatusParams {
    pub connection_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectionConfigSetDefaultParams {
    #[serde(default)]
    pub connection_id: Option<String>,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectionTestParams {
    #[serde(default)]
    pub connection_id: Option<String>,
    #[serde(default)]
    pub config: Option<ConnectionConfigInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SslView {
    #[serde(default)]
    pub ca_cert: Option<String>,
    #[serde(default)]
    pub client_cert: Option<String>,
    #[serde(default)]
    pub has_client_key: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionConfigView {
    pub connection_id: String,
    pub name: String,
    pub bootstrap_servers: String,
    pub security_protocol: String,
    #[serde(default)]
    pub sasl_mechanism: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    pub ssl: SslView,
    pub timeout_ms: u64,
    pub is_default: bool,
    pub has_password: bool,
    pub has_client_key: bool,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    #[serde(default)]
    pub runtime: Option<ConnectionInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionConfigListData {
    pub connections: Vec<ConnectionConfigView>,
    pub default_connection_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionConfigSaveData {
    pub config: ConnectionConfigView,
    /// 编辑生效前连接处于运行 / 错误状态并已被释放，需要用户重新连接。
    pub disconnected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionDeleteData {
    pub connection_id: String,
    pub deleted: bool,
    pub disconnected: bool,
    pub cancelled_tasks: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionSetDefaultData {
    pub default_connection_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionTestData {
    pub ok: bool,
    #[serde(default)]
    pub connection_id: Option<String>,
    pub latency_ms: u64,
    pub brokers: Vec<BrokerInfo>,
    pub topic_count: usize,
    pub simulated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisconnectData {
    pub connection_id: String,
    pub disconnected: bool,
    pub cancelled_tasks: usize,
    pub simulated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClusterMetadataData {
    #[serde(default)]
    pub cluster_id: Option<String>,
    pub brokers: Vec<BrokerInfo>,
    pub topics: Vec<TopicMetadata>,
    pub simulated: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClusterHealthParams {
    pub connection_id: String,
}

/// 单个 Broker 在集群 Metadata 中的可见状态与分区承载情况。
///
/// Kafka Metadata 只返回当前在线 Broker；离线 Broker 不会出现在该列表中，
/// 因此这里不伪造 `online` 字段，Broker 健康状态由前端明确标注为 Metadata 可见。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrokerHealth {
    pub id: i32,
    pub host: String,
    pub port: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rack: Option<String>,
    pub leader_partitions: usize,
    pub replica_partitions: usize,
    pub in_sync_replicas: usize,
}

/// 存在健康问题的 Partition（离线或 ISR 少于副本数）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartitionHealthIssue {
    pub topic: String,
    pub partition: i32,
    #[serde(default)]
    pub leader: Option<i32>,
    pub replicas: Vec<i32>,
    pub isr: Vec<i32>,
    pub offline: bool,
    pub under_replicated: bool,
    #[serde(default)]
    pub error: Option<String>,
}

/// 单次 Kafka Metadata 聚合出的集群健康快照。
///
/// 统计口径：
/// - offline：无 Leader、Leader 不在 Metadata Broker 列表，或 Partition/Topic 返回错误；
/// - under_replicated：ISR 数量少于副本数；
/// - healthy：既非 offline 也非 under_replicated。
///
/// offline 与 under_replicated 可能重叠；`issue_partition_count` 是二者并集。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClusterHealthData {
    #[serde(default)]
    pub cluster_id: Option<String>,
    pub brokers: Vec<BrokerHealth>,
    pub topic_count: usize,
    pub internal_topic_count: usize,
    pub partition_count: usize,
    pub healthy_partitions: usize,
    pub offline_partitions: usize,
    pub under_replicated_partitions: usize,
    pub issue_partition_count: usize,
    /// 最多返回前 50 个问题分区，避免大集群响应体膨胀。
    pub issue_partitions: Vec<PartitionHealthIssue>,
    pub issue_partitions_truncated: bool,
    pub simulated: bool,
    pub queried_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopicMetadata {
    pub name: String,
    pub partitions: i32,
    pub replication_factor: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopicListParams {
    pub connection_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopicSummary {
    pub name: String,
    pub partitions: i32,
    pub replication_factor: i32,
    pub internal: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopicListData {
    pub topics: Vec<TopicSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopicDetailParams {
    pub connection_id: String,
    pub topic: String,
}

/// Partition 的真实 Kafka Metadata 字段。
///
/// 当前 rdkafka 0.40 未暴露 OfflineReplicas，故这里刻意不包含 offline_replicas
/// 字段；ISR 少于 Replica 不等同于 Offline Replica，前端不做该推断。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartitionInfo {
    pub id: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leader: Option<i32>,
    pub replicas: Vec<i32>,
    pub isr: Vec<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopicConfigItem {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    pub source: String,
    pub is_read_only: bool,
    pub is_default: bool,
    pub is_sensitive: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopicDetailData {
    pub name: String,
    pub internal: bool,
    pub brokers: Vec<BrokerInfo>,
    pub partitions: Vec<PartitionInfo>,
    pub configs: Vec<TopicConfigItem>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TopicCreateParams {
    pub connection_id: String,
    pub name: String,
    pub partitions: i32,
    pub replication_factor: i32,
    #[serde(default)]
    pub configs: std::collections::BTreeMap<String, String>,
    /// 危险管理操作门禁：必须显式传 true。
    #[serde(default)]
    pub confirm: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopicCreateData {
    pub topic: String,
    pub partitions: i32,
    pub replication_factor: i32,
    pub config_count: usize,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TopicConfigChange {
    pub name: String,
    /// None 或空字符串表示重置为默认；Some(值) 表示设置。
    #[serde(default)]
    pub value: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TopicUpdateConfigParams {
    pub connection_id: String,
    pub topic: String,
    pub changes: Vec<TopicConfigChange>,
    #[serde(default)]
    pub confirm: bool,
}

/// 单个配置项在保存后的实际读回结果。
///
/// `before` / `after` 只对非敏感配置返回值；敏感配置始终为 None，避免读回校验
/// 反过来暴露后端原本隐藏的敏感值。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopicConfigChangeResult {
    pub name: String,
    /// applied / failed / validation_failed / permission_denied
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after_source: Option<String>,
    /// 是否通过重新 DescribeConfigs 读回确认该配置生效。
    pub verified: bool,
    pub is_sensitive: bool,
}

/// Topic 配置修改结果：必须携带保存后重新读取 Broker 的校验结果，
/// 不能仅凭 AlterConfigs 请求返回成功就假定配置已生效。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopicConfigUpdateData {
    pub topic: String,
    pub applied: Vec<String>,
    /// success / partial_failed / validation_failed / permission_denied / failed
    pub status: String,
    /// 是否重新读取 Broker 实际配置并确认全部变更生效。
    pub verified: bool,
    #[serde(default)]
    pub results: Vec<TopicConfigChangeResult>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TopicAddPartitionsParams {
    pub connection_id: String,
    pub topic: String,
    pub new_partition_count: i32,
    #[serde(default)]
    pub confirm: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopicAddPartitionsData {
    pub topic: String,
    pub previous_partitions: i32,
    pub new_partitions: i32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TopicDeleteParams {
    pub connection_id: String,
    pub topic: String,
    #[serde(default)]
    pub confirm: bool,
    #[serde(default)]
    pub confirm_topic: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopicDeleteData {
    pub topic: String,
    pub deleted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminRequestData {
    pub accepted: bool,
    pub simulated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProduceData {
    pub topic: String,
    pub partition: i32,
    pub offset: i64,
    #[serde(default)]
    pub timestamp_ms: Option<i64>,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub key_bytes: usize,
    #[serde(default)]
    pub value_bytes: usize,
    /// Key + Value + Headers 的 UTF-8 字节数，不含 Kafka 协议开销。
    #[serde(default)]
    pub message_bytes: usize,
    #[serde(default)]
    pub header_count: usize,
    pub simulated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsumeStartData {
    pub task_id: String,
    pub state: String,
    pub simulated: bool,
    #[serde(default)]
    pub topic: String,
    #[serde(default)]
    pub offset_mode: String,
    #[serde(default)]
    pub partitions: Vec<i32>,
    #[serde(default)]
    pub group_id: Option<String>,
    #[serde(default)]
    pub auto_commit: bool,
    #[serde(default)]
    pub manual_assign: bool,
    #[serde(default)]
    pub max_messages: u64,
    #[serde(default)]
    pub max_duration_ms: u64,
    #[serde(default)]
    pub end_timestamp_ms: Option<i64>,
}

/// 消费到的单条消息（真实字段；Header 值按 UTF-8 lossy 展示）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsumeMessage {
    pub topic: String,
    pub partition: i32,
    pub offset: i64,
    #[serde(default)]
    pub timestamp_ms: Option<i64>,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub key_bytes: usize,
    #[serde(default)]
    pub value_bytes: usize,
    #[serde(default)]
    pub message_bytes: usize,
    #[serde(default)]
    pub headers: Vec<MessageHeader>,
    #[serde(default)]
    pub header_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsumeStateData {
    pub task_id: String,
    pub state: String,
    pub simulated: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConsumerGroupListParams {
    pub connection_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConsumerGroupDetailParams {
    pub connection_id: String,
    pub group_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsumerGroupSummary {
    pub group_id: String,
    pub state: String,
    pub simple_consumer_group: bool,
    pub group_type: String,
    #[serde(default)]
    pub simulated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsumerGroupListData {
    pub groups: Vec<ConsumerGroupSummary>,
    #[serde(default)]
    pub simulated: bool,
    pub queried_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsumerGroupCoordinator {
    pub id: i32,
    pub host: String,
    pub port: u16,
    #[serde(default)]
    pub rack: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsumerGroupMemberPartition {
    pub topic: String,
    pub partition: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsumerGroupMember {
    pub member_id: String,
    pub client_id: String,
    pub client_host: String,
    #[serde(default)]
    pub group_instance_id: Option<String>,
    #[serde(default)]
    pub assigned_partitions: Vec<ConsumerGroupMemberPartition>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsumerGroupOffset {
    pub topic: String,
    pub partition: i32,
    #[serde(default)]
    pub committed_offset: Option<i64>,
    #[serde(default)]
    pub log_end_offset: Option<i64>,
    #[serde(default)]
    pub lag: Option<i64>,
    #[serde(default)]
    pub assigned: bool,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsumerGroupSummaryStats {
    pub member_count: usize,
    pub partition_count: usize,
    pub assigned_partition_count: usize,
    pub committed_partition_count: usize,
    pub total_committed_offset: i64,
    pub total_log_end_offset: i64,
    pub total_lag: i64,
    #[serde(default)]
    pub progress_percent: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsumerGroupDetailData {
    pub group_id: String,
    pub state: String,
    pub simple_consumer_group: bool,
    pub group_type: String,
    #[serde(default)]
    pub partition_assignor: Option<String>,
    #[serde(default)]
    pub coordinator: Option<ConsumerGroupCoordinator>,
    pub members: Vec<ConsumerGroupMember>,
    pub offsets: Vec<ConsumerGroupOffset>,
    pub summary: ConsumerGroupSummaryStats,
    #[serde(default)]
    pub simulated: bool,
    pub queried_at_ms: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConsumerGroupOverviewParams {
    pub connection_id: String,
    /// 可选：仅汇总指定 Group（UI 分批渐进加载 / 重试失败批次）。
    #[serde(default)]
    pub group_ids: Vec<String>,
    /// 可选：按 group_id 排序分页的数量上限。
    #[serde(default)]
    pub limit: Option<usize>,
    /// 可选：分页偏移量。
    #[serde(default)]
    pub offset: Option<usize>,
}

/// Consumer Group 级 Lag / 成员汇总，供 Dashboard 排行与异常识别使用。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsumerGroupLagSummary {
    pub group_id: String,
    pub state: String,
    pub simple_consumer_group: bool,
    pub group_type: String,
    pub member_count: usize,
    /// 该 Group 涉及的 distinct Topic 数（来自已提交 Offset / 成员分配 / 分区错误）。
    #[serde(default)]
    pub topic_count: usize,
    /// 该 Group 订阅 / 涉及的真实 Topic 名称（来自已提交 Offset / 成员分配 / 分区错误，按名称排序）。
    #[serde(default)]
    pub topics: Vec<String>,
    pub partition_count: usize,
    pub assigned_partition_count: usize,
    pub committed_partition_count: usize,
    /// 成功计算出 Lag 的 Partition 数；为 0 且存在分区时表示 Lag 不可用。
    pub lag_known_partition_count: usize,
    /// 属于该 Group 但没有活跃成员分配的 Partition 数（实时状态，不等于故障）。
    #[serde(default)]
    pub unassigned_partition_count: usize,
    /// 当前 Lag > 0 的 Partition 数（实时状态）。
    #[serde(default)]
    pub lagging_partition_count: usize,
    pub total_committed_offset: i64,
    pub total_log_end_offset: i64,
    pub total_lag: i64,
    pub max_lag: i64,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsumerGroupOverviewData {
    pub groups: Vec<ConsumerGroupLagSummary>,
    #[serde(default)]
    pub simulated: bool,
    pub queried_at_ms: i64,
    /// 集群中 ListConsumerGroups 返回的 Group 总数（可能大于本次返回数量）。
    #[serde(default)]
    pub total_group_count: usize,
    /// 是否存在单个 Group 查询失败或受时间预算截断。
    #[serde(default)]
    pub partial: bool,
    #[serde(default)]
    pub failed_group_count: usize,
}

/// Lag 历史趋势采样：所有数据来自真实 Kafka 只读查询，本地文件持久化。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LagHistoryWatchParams {
    pub connection_id: String,
    pub group_ids: Vec<String>,
    #[serde(default)]
    pub sample_interval_ms: Option<u64>,
    #[serde(default)]
    pub retention_ms: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LagHistoryGetParams {
    pub connection_id: String,
    #[serde(default)]
    pub group_id: Option<String>,
    /// 时间范围（毫秒）；None 表示全部保留期内数据。
    #[serde(default)]
    pub range_ms: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LagHistorySampleNowParams {
    pub connection_id: String,
    #[serde(default)]
    pub group_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LagHistoryClearParams {
    pub connection_id: String,
    /// None 清空该集群全部历史与关注列表；Some 仅删除该 Group 的历史与关注。
    #[serde(default)]
    pub group_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LagPartitionSample {
    pub topic: String,
    pub partition: i32,
    pub committed_offset: Option<i64>,
    pub log_end_offset: Option<i64>,
    pub lag: Option<i64>,
    pub assigned: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LagSample {
    pub at_ms: i64,
    pub total_lag: i64,
    pub max_lag: i64,
    pub lagging_partition_count: usize,
    pub unassigned_partition_count: usize,
    pub member_count: usize,
    pub state: String,
    #[serde(default)]
    pub partitions: Vec<LagPartitionSample>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LagSampleStatus {
    pub at_ms: i64,
    pub ok: bool,
    pub sampled_groups: usize,
    pub failed_groups: usize,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LagHistoryWatchData {
    pub connection_id: String,
    pub watched_groups: Vec<String>,
    pub sample_interval_ms: u64,
    pub retention_ms: u64,
    pub saved: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LagTopicStats {
    pub topic: String,
    pub partition_count: usize,
    pub current_lag: i64,
    pub max_lag: i64,
    pub delta_lag: i64,
    pub growth_per_min: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LagPartitionStats {
    pub topic: String,
    pub partition: i32,
    pub current_lag: i64,
    pub max_lag: i64,
    pub delta_lag: i64,
    pub growth_per_min: f64,
    pub assigned: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LagHistoryStats {
    pub sample_count: usize,
    pub range_ms: u64,
    pub first_at_ms: Option<i64>,
    pub last_at_ms: Option<i64>,
    pub current_lag: Option<i64>,
    pub max_lag: i64,
    pub min_lag: i64,
    pub delta_lag: i64,
    pub growth_per_min: f64,
    pub abnormal_growth: bool,
    pub growth_threshold_per_min: f64,
    /// 与前一采样点相比的增长速率（条/分钟），供前端标红异常增长段。
    pub point_growth_per_min: Vec<f64>,
    pub topics: Vec<LagTopicStats>,
    pub partitions: Vec<LagPartitionStats>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LagHistoryGroupData {
    pub group_id: String,
    pub samples: Vec<LagSample>,
    pub stats: LagHistoryStats,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LagHistoryGetData {
    pub connection_id: String,
    pub watched_groups: Vec<String>,
    pub sample_interval_ms: u64,
    pub retention_ms: u64,
    pub last_sample: Option<LagSampleStatus>,
    pub consecutive_failures: u32,
    pub file_size_bytes: u64,
    #[serde(default)]
    pub storage_error: Option<String>,
    pub groups: Vec<LagHistoryGroupData>,
    pub queried_at_ms: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TopicConsumersParams {
    pub connection_id: String,
    pub topic: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopicConsumerMember {
    pub member_id: String,
    pub client_id: String,
    pub client_host: String,
    #[serde(default)]
    pub group_instance_id: Option<String>,
    /// 该成员在本 Topic 上分配的 Partition。
    #[serde(default)]
    pub assigned_partitions: Vec<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopicConsumerGroup {
    pub group_id: String,
    pub state: String,
    pub simple_consumer_group: bool,
    pub group_type: String,
    /// Group 的总成员数。
    pub member_count: usize,
    /// 正在消费本 Topic 的成员数。
    pub topic_member_count: usize,
    /// 只包含在本 Topic 上有分配的成员。
    pub members: Vec<TopicConsumerMember>,
    /// 只包含本 Topic 的 Partition。
    pub offsets: Vec<ConsumerGroupOffset>,
    pub committed_partition_count: usize,
    pub assigned_partition_count: usize,
    pub total_lag: i64,
    pub max_lag: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopicConsumersData {
    pub topic: String,
    pub groups: Vec<TopicConsumerGroup>,
    #[serde(default)]
    pub simulated: bool,
    pub queried_at_ms: i64,
    /// 是否存在部分 Group 查询失败（其余 Group 仍返回）。
    #[serde(default)]
    pub partial: bool,
    #[serde(default)]
    pub failed_group_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Topic 消息检索：支持按 Partition / Offset 定位与按业务 messageId 过滤。
///
/// Kafka 没有内置 messageId。`message_id` 在 Key、Header 与 Value 中做不区分
/// 大小写的子串匹配；扫描范围受 `max_records` 与 `timeout_ms` 限制，并在展示
/// 的 `scanned` / `truncated` 中明确告知，不做无上限全 Topic 扫描。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TopicMessageSearchParams {
    pub connection_id: String,
    pub topic: String,
    #[serde(default)]
    pub partition: Option<i32>,
    #[serde(default)]
    pub message_id: Option<String>,
    /// latest（每分区最后 N 条）| earliest | offset（必须指定 partition 与 start_offset）
    #[serde(default = "default_message_offset_mode")]
    pub offset_mode: String,
    #[serde(default)]
    pub start_offset: Option<i64>,
    #[serde(default)]
    pub max_records: Option<u32>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

pub fn default_message_offset_mode() -> String {
    "latest".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopicMessageSearchData {
    pub topic: String,
    pub offset_mode: String,
    pub partitions: Vec<i32>,
    pub messages: Vec<ConsumeMessage>,
    /// 实际拉取并检查的消息条数。
    pub scanned: usize,
    pub matched: usize,
    pub truncated: bool,
    #[serde(default)]
    pub simulated: bool,
    pub queried_at_ms: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MessageConsumersParams {
    pub connection_id: String,
    pub topic: String,
    pub partition: i32,
    pub offset: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageConsumerGroup {
    pub group_id: String,
    pub state: String,
    pub simple_consumer_group: bool,
    pub group_type: String,
    #[serde(default)]
    pub committed_offset: Option<i64>,
    #[serde(default)]
    pub log_end_offset: Option<i64>,
    #[serde(default)]
    pub lag: Option<i64>,
    pub assigned: bool,
    #[serde(default)]
    pub members: Vec<TopicConsumerMember>,
    /// consumed：已提交 Offset 覆盖该消息；pending：提交位点等于该消息（尚未提交）；
    /// behind：提交位点落后于该消息；unknown：无提交 Offset / 无记录，无法判断。
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageConsumersData {
    pub topic: String,
    pub partition: i32,
    pub offset: i64,
    pub groups: Vec<MessageConsumerGroup>,
    #[serde(default)]
    pub simulated: bool,
    pub queried_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskCancelData {
    pub task_id: String,
    pub cancelled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthResponse {
    pub health: HealthData,
}
