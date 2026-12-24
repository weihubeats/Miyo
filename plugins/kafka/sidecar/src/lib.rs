//! 独立 Kafka Sidecar 的协议服务端与操作分发。
//!
//! 传输层复用 `miyo_sidecar` 的握手 / 心跳 / 帧编解码；本 crate 只实现
//! Kafka 业务操作与长任务。标准输出仅写协议帧，日志统一写 stderr。

mod config;
mod groups;
mod kafka;
mod lag_history;
pub mod protocol;
pub mod tasks;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use miyo_sidecar::protocol::{host_frame, read_frame, write_frame, FrameError, SidecarFrame};
use miyo_sidecar::SIDECAR_PROTOCOL_VERSION;
use rdkafka::admin::AdminClient;
use rdkafka::client::DefaultClientContext;
use rdkafka::consumer::{Consumer, DefaultConsumerContext, StreamConsumer};
use rdkafka::producer::FutureProducer;
use rdkafka::Message;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{mpsc, watch, Mutex};

use crate::config::{config_not_found, config_view, ConfigStore, ResolvedConfig, SecretBundle};
use crate::protocol::{
    AdminRequestData, AdminRequestParams, BrokerInfo, ClusterHealthParams, ClusterMetadataData,
    ClusterMetadataParams, ConnectParams, ConnectionConfigDeleteParams,
    ConnectionConfigDuplicateParams, ConnectionConfigIdParams, ConnectionConfigInput,
    ConnectionConfigListData, ConnectionConfigSaveData, ConnectionConfigSaveParams,
    ConnectionConfigSetDefaultParams, ConnectionDeleteData, ConnectionInfo,
    ConnectionSetDefaultData, ConnectionStatusParams, ConnectionTestData, ConnectionTestParams,
    ConsumeMessage, ConsumeStartData, ConsumeStartParams, ConsumeStateData, ConsumeStopParams,
    ConsumerGroupDetailParams, ConsumerGroupListParams, ConsumerGroupOverviewParams,
    DisconnectData, DisconnectParams, ErrorCode, HealthData, LagHistoryClearParams,
    LagHistoryGetParams, LagHistorySampleNowParams, LagHistoryWatchParams, LagSampleStatus,
    MessageConsumersData, MessageConsumersParams, Operation, OperationError, OperationResponse,
    ProduceParams, TaskCancelData, TaskCancelParams, TopicAddPartitionsData,
    TopicAddPartitionsParams, TopicConfigUpdateData, TopicConsumersData, TopicConsumersParams,
    TopicCreateData, TopicCreateParams, TopicDeleteData, TopicDeleteParams, TopicDetailData,
    TopicDetailParams, TopicListData, TopicListParams, TopicMessageSearchData,
    TopicMessageSearchParams, TopicMetadata, TopicUpdateConfigParams,
};
use crate::tasks::{TaskControl, TaskRegistry};

pub const SIDECAR_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const PROTOCOL_VERSION: u32 = SIDECAR_PROTOCOL_VERSION;
/// 仅测试/验收使用：显式开启 simulated 后端，默认使用真实 rdkafka 后端。
pub const BACKEND_ENV: &str = "MIYO_KAFKA_SIDECAR_BACKEND";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendMode {
    /// 真实 Kafka 客户端（rdkafka）：连接、元数据、测试连接。
    Real,
    /// 禁用 Kafka 操作（仅协议 / 配置测试用）。
    Unavailable,
    /// 仅用于验证 IPC、长任务与取消语义的模拟后端（所有结果带 `simulated:true`）。
    Simulated,
}

impl BackendMode {
    pub fn from_env() -> Self {
        match std::env::var(BACKEND_ENV).as_deref() {
            Ok("simulated") => Self::Simulated,
            Ok("unavailable") => Self::Unavailable,
            _ => Self::Real,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Real => "rdkafka",
            Self::Unavailable => "unavailable",
            Self::Simulated => "simulated",
        }
    }
}

/// 运行选项：生产环境由环境变量提供插件数据目录；测试可显式注入临时目录。
#[derive(Debug, Clone)]
pub struct ServerOptions {
    pub mode: BackendMode,
    pub plugin_data_dir: PathBuf,
    /// Some 时使用显式 master.key 所在目录；None 时沿用 `miyo_secret` 的
    /// 进程级解析（`MIYO_DATA_DIR` / 默认数据目录），保留历史迁移逻辑。
    pub data_dir: Option<PathBuf>,
}

impl ServerOptions {
    pub fn from_env(mode: BackendMode) -> Self {
        let plugin_data_dir = std::env::var_os("MIYO_PLUGIN_DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                miyo_secret::data_dir()
                    .join("plugin-data")
                    .join("com.miyo.kafka")
                    .join("data")
            });
        Self {
            mode,
            plugin_data_dir,
            data_dir: None,
        }
    }
}

pub type OperationResult = Result<Value, OperationError>;

#[derive(Debug, thiserror::Error)]
pub enum ServeError {
    #[error("等待 sidecar 握手超时")]
    HandshakeTimeout,
    #[error("sidecar 握手无效：{0}")]
    BadHandshake(String),
    #[error(transparent)]
    Frame(#[from] FrameError),
}

struct ConnectionRuntime {
    info: ConnectionInfo,
    admin: Option<Arc<AdminClient<DefaultClientContext>>>,
    producer: Option<Arc<FutureProducer<DefaultClientContext>>>,
    timeout_ms: u64,
    /// 仅用于错误信息脱敏与后续元数据调用；不进入响应或日志。
    secrets: SecretBundle,
    /// 真实连接保存的完整解析配置，用于为消费任务创建独立调试 Consumer。
    resolved: Option<ResolvedConfig>,
}

/// 业务运行时：连接配置存储 + 运行连接表 + 任务登记 + 向 stdout 写帧的通道。
pub struct Runtime {
    mode: BackendMode,
    tx: mpsc::Sender<SidecarFrame>,
    tasks: TaskRegistry,
    configs: ConfigStore,
    lag_history: Arc<lag_history::LagHistoryStore>,
    connections: Mutex<HashMap<String, ConnectionRuntime>>,
    started: Instant,
    next_connection: AtomicU64,
    sampler_active: AtomicBool,
    sampler_shutdown: AtomicBool,
}

impl Runtime {
    fn new(mode: BackendMode, tx: mpsc::Sender<SidecarFrame>, options: ServerOptions) -> Self {
        let configs = ConfigStore::open(&options.plugin_data_dir, options.data_dir.as_deref());
        let lag_history = Arc::new(lag_history::LagHistoryStore::open(&options.plugin_data_dir));
        Self {
            mode,
            tx,
            tasks: TaskRegistry::new(),
            configs,
            lag_history,
            connections: Mutex::new(HashMap::new()),
            started: Instant::now(),
            next_connection: AtomicU64::new(1),
            sampler_active: AtomicBool::new(false),
            sampler_shutdown: AtomicBool::new(false),
        }
    }

    /// 启动独立后台采样任务：每 5s 检查一次，仅对「已连接 + 已关注 + 到达间隔」的集群采样。
    /// 单飞互斥；所有 Admin 调用与文件写入都在 `spawn_blocking` 上执行，不阻塞 RPC 主循环。
    fn start_lag_sampler(self: &Arc<Self>) {
        let runtime = Arc::clone(self);
        tokio::spawn(async move {
            let mut ticker =
                tokio::time::interval(Duration::from_millis(lag_history::SAMPLER_TICK_MS));
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                ticker.tick().await;
                if runtime.sampler_shutdown.load(Ordering::Relaxed) {
                    break;
                }
                if runtime
                    .sampler_active
                    .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                    .is_err()
                {
                    continue;
                }
                runtime.run_sampler_tick(lag_history::now_ms()).await;
                runtime.sampler_active.store(false, Ordering::Release);
            }
        });
    }

    async fn run_sampler_tick(&self, now_ms: i64) {
        if self.mode != BackendMode::Real {
            return;
        }
        let targets = self.lag_history.sampling_targets();
        for target in targets {
            if self.sampler_shutdown.load(Ordering::Relaxed) {
                break;
            }
            if let Some(last) = target.last_sample_at_ms {
                let required =
                    lag_history::backoff_ms(target.sample_interval_ms, target.consecutive_failures);
                if now_ms.saturating_sub(last) < required as i64 {
                    continue;
                }
            }
            let connection = {
                let guard = self.connections.lock().await;
                guard.get(&target.connection_id).and_then(|runtime| {
                    if runtime.info.state != "connected" {
                        return None;
                    }
                    Some((
                        runtime.admin.clone(),
                        runtime.timeout_ms,
                        runtime.secrets.clone(),
                    ))
                })
            };
            let Some((Some(admin), timeout_ms, secrets)) = connection else {
                continue;
            };
            let history = Arc::clone(&self.lag_history);
            let connection_id = target.connection_id.clone();
            let group_ids = target.group_ids.clone();
            let _ = tokio::task::spawn_blocking(move || {
                let mut sampled = 0usize;
                let mut failed = 0usize;
                let mut first_error: Option<String> = None;
                let mut write_error: Option<String> = None;
                for group_id in &group_ids {
                    match groups::consumer_group_detail(&admin, group_id, timeout_ms, &secrets) {
                        Ok(detail) => {
                            let sample =
                                lag_history::sample_from_detail(&detail, lag_history::now_ms());
                            if let Err(err) =
                                history.record_sample(&connection_id, group_id, sample, now_ms)
                            {
                                write_error = Some(err.message);
                                failed += 1;
                            } else {
                                sampled += 1;
                            }
                        }
                        Err(err) => {
                            failed += 1;
                            if first_error.is_none() {
                                first_error = Some(err.message);
                            }
                        }
                    }
                }
                let error = first_error.or(write_error);
                let status = LagSampleStatus {
                    at_ms: now_ms,
                    ok: failed == 0,
                    sampled_groups: sampled,
                    failed_groups: failed,
                    error,
                };
                let _ = history.record_status(&connection_id, status);
            })
            .await;
        }
    }

    pub fn mode(&self) -> BackendMode {
        self.mode
    }

    async fn runtime_infos(&self) -> HashMap<String, ConnectionInfo> {
        let entries: Vec<(String, ConnectionInfo)> = {
            let guard = self.connections.lock().await;
            guard
                .iter()
                .map(|(id, runtime)| (id.clone(), runtime.info.clone()))
                .collect()
        };
        let mut out = HashMap::new();
        for (id, mut info) in entries {
            info.active_consumers = self.tasks.active_task_ids_for_connection(&id).await.len();
            out.insert(id, info);
        }
        out
    }

    async fn health(&self) -> OperationResult {
        let infos = self.runtime_infos().await;
        let connections = infos
            .values()
            .filter(|info| info.state == "connected")
            .count();
        let data = HealthData {
            status: "ok".to_string(),
            sidecar_version: SIDECAR_VERSION.to_string(),
            protocol_version: PROTOCOL_VERSION,
            backend: self.mode.as_str().to_string(),
            real_kafka: self.mode == BackendMode::Real,
            simulated: self.mode == BackendMode::Simulated,
            uptime_ms: self.started.elapsed().as_millis() as u64,
            active_tasks: self.tasks.active_count().await,
            connections,
            operations: Operation::ALL
                .iter()
                .map(|op| op.method().to_string())
                .collect(),
            config_store_error: self.configs.load_error(),
        };
        to_value(data)
    }

    fn ensure_simulated(&self, op: Operation) -> Result<(), OperationError> {
        if self.mode == BackendMode::Simulated {
            Ok(())
        } else {
            Err(OperationError::not_implemented(op.method()))
        }
    }

    async fn release_connection(&self, connection_id: &str) -> Option<ConnectionRuntime> {
        let removed = self.connections.lock().await.remove(connection_id);
        if let Some(runtime) = &removed {
            let admin = runtime.admin.clone();
            let producer = runtime.producer.clone();
            if admin.is_some() || producer.is_some() {
                let _ = tokio::task::spawn_blocking(move || {
                    drop(admin);
                    drop(producer);
                })
                .await;
            }
        }
        removed
    }

    async fn disconnect_runtime(&self, connection_id: &str) -> (Option<ConnectionRuntime>, usize) {
        let removed = self.release_connection(connection_id).await;
        let cancelled_tasks = self.tasks.cancel_for_connection(connection_id).await;
        (removed, cancelled_tasks)
    }

    async fn connect(&self, params: ConnectParams) -> OperationResult {
        if params.connection_id.is_none()
            && (params
                .name
                .as_deref()
                .map(str::trim)
                .unwrap_or("")
                .is_empty()
                || params
                    .bootstrap_servers
                    .as_deref()
                    .map(str::trim)
                    .unwrap_or("")
                    .is_empty())
        {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                "connect 需要 connection_id，或同时提供 name 与 bootstrap_servers",
            ));
        }
        match self.mode {
            BackendMode::Unavailable => Err(OperationError::not_implemented("connect")),
            BackendMode::Simulated => self.connect_simulated(params).await,
            BackendMode::Real => self.connect_real(params).await,
        }
    }

    async fn connect_simulated(&self, params: ConnectParams) -> OperationResult {
        if let Some(id) = params.connection_id.as_deref() {
            if let Some(stored) = self.configs.get(id)? {
                let (_, _) = self.disconnect_runtime(id).await;
                let info = ConnectionInfo {
                    connection_id: id.to_string(),
                    name: stored.name,
                    bootstrap_servers: stored.bootstrap_servers,
                    security_protocol: stored.security_protocol,
                    state: "connected".to_string(),
                    brokers: vec![sim_broker()],
                    simulated: true,
                    last_error: None,
                    latency_ms: Some(0),
                    active_consumers: 0,
                    connected_at_ms: Some(unix_ms()),
                };
                self.connections.lock().await.insert(
                    id.to_string(),
                    ConnectionRuntime {
                        info: info.clone(),
                        admin: None,
                        producer: None,
                        timeout_ms: stored.timeout_ms,
                        secrets: SecretBundle::default(),
                        resolved: None,
                    },
                );
                return to_value(info);
            }
        }

        let name = params.name.unwrap_or_default();
        let bootstrap_servers = params.bootstrap_servers.unwrap_or_default();
        if name.trim().is_empty() {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                "连接名称不能为空",
            ));
        }
        if bootstrap_servers.trim().is_empty() {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                "bootstrap_servers 不能为空",
            ));
        }
        let connection_id = params.connection_id.unwrap_or_else(|| {
            format!(
                "conn-{}",
                self.next_connection.fetch_add(1, Ordering::Relaxed)
            )
        });
        if connection_id.trim().is_empty() {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                "connection_id 不能为空",
            ));
        }
        if self.connections.lock().await.contains_key(&connection_id) {
            return Err(OperationError::new(
                ErrorCode::ConnectionExists,
                format!("连接已存在：{connection_id}"),
            ));
        }
        // 注意：凭据字段（password / ssl.client_key）只在校验阶段使用，
        // 绝不进入 ConnectionInfo 或日志。
        let info = ConnectionInfo {
            connection_id: connection_id.clone(),
            name,
            bootstrap_servers,
            security_protocol: params.security_protocol,
            state: "connected".to_string(),
            brokers: vec![sim_broker()],
            simulated: true,
            last_error: None,
            latency_ms: Some(0),
            active_consumers: 0,
            connected_at_ms: Some(unix_ms()),
        };
        self.connections.lock().await.insert(
            connection_id,
            ConnectionRuntime {
                info: info.clone(),
                admin: None,
                producer: None,
                timeout_ms: params.timeout_ms.unwrap_or(10_000),
                secrets: SecretBundle::default(),
                resolved: None,
            },
        );
        to_value(info)
    }

    fn resolve_connect_config(
        &self,
        params: &ConnectParams,
    ) -> Result<(String, ResolvedConfig), OperationError> {
        if let Some(id) = params.connection_id.as_deref() {
            if self.configs.get(id)?.is_some() {
                return Ok((id.to_string(), self.configs.resolve_saved(id)?));
            }
            if params.name.is_some() && params.bootstrap_servers.is_some() {
                let input = connect_params_to_input(params)?;
                let resolved = self.configs.resolve_draft(None, &input)?;
                return Ok((id.to_string(), resolved));
            }
            return Err(config_not_found(id));
        }
        let input = connect_params_to_input(params)?;
        let id = format!(
            "conn-{}",
            self.next_connection.fetch_add(1, Ordering::Relaxed)
        );
        let resolved = self.configs.resolve_draft(None, &input)?;
        Ok((id, resolved))
    }

    async fn connect_real(&self, params: ConnectParams) -> OperationResult {
        let (connection_id, resolved) = self.resolve_connect_config(&params)?;

        // 重新连接同一配置前先释放旧实例与消费任务，避免旧连接泄漏。
        if self.connections.lock().await.contains_key(&connection_id) {
            let _ = self.disconnect_runtime(&connection_id).await;
        }

        let name = resolved.stored.name.clone();
        let bootstrap_servers = resolved.stored.bootstrap_servers.clone();
        let security_protocol = resolved.stored.security_protocol.clone();
        let timeout_ms = resolved.stored.timeout_ms;
        let secrets = resolved.secrets.clone();
        let resolved_for_blocking = resolved.clone();
        let connect_result =
            tokio::task::spawn_blocking(move || kafka::open_connection(&resolved_for_blocking))
                .await
                .map_err(|err| {
                    OperationError::new(
                        ErrorCode::Internal,
                        format!("Kafka 连接任务异常终止：{err}"),
                    )
                })?;

        match connect_result {
            Ok((clients, metadata)) => {
                let info = ConnectionInfo {
                    connection_id: connection_id.clone(),
                    name,
                    bootstrap_servers,
                    security_protocol,
                    state: "connected".to_string(),
                    brokers: metadata.brokers,
                    simulated: false,
                    last_error: None,
                    latency_ms: Some(metadata.latency_ms),
                    active_consumers: 0,
                    connected_at_ms: Some(unix_ms()),
                };
                self.connections.lock().await.insert(
                    connection_id,
                    ConnectionRuntime {
                        info: info.clone(),
                        admin: Some(clients.admin),
                        producer: Some(clients.producer),
                        timeout_ms,
                        secrets,
                        resolved: Some(resolved),
                    },
                );
                to_value(info)
            }
            Err(error) => {
                // 保留错误状态供 UI 展示具体失败原因，但不保留半成品客户端。
                let info = ConnectionInfo {
                    connection_id: connection_id.clone(),
                    name,
                    bootstrap_servers,
                    security_protocol,
                    state: "error".to_string(),
                    brokers: Vec::new(),
                    simulated: false,
                    last_error: Some(error.message.clone()),
                    latency_ms: None,
                    active_consumers: 0,
                    connected_at_ms: None,
                };
                self.connections.lock().await.insert(
                    connection_id,
                    ConnectionRuntime {
                        info,
                        admin: None,
                        producer: None,
                        timeout_ms,
                        secrets: SecretBundle::default(),
                        resolved: None,
                    },
                );
                Err(error)
            }
        }
    }

    async fn disconnect(&self, params: DisconnectParams) -> OperationResult {
        let config_exists = self.configs.get(&params.connection_id)?.is_some();
        let (removed, cancelled_tasks) = self.disconnect_runtime(&params.connection_id).await;
        if removed.is_none() && !config_exists {
            return Err(OperationError::new(
                ErrorCode::ConnectionNotFound,
                format!("连接不存在：{}", params.connection_id),
            ));
        }
        to_value(DisconnectData {
            connection_id: params.connection_id,
            disconnected: removed.is_some(),
            cancelled_tasks,
            simulated: self.mode == BackendMode::Simulated,
        })
    }

    async fn list_connections(&self) -> OperationResult {
        let infos = self.runtime_infos().await;
        let mut list: Vec<ConnectionInfo> = infos.into_values().collect();
        list.sort_by(|a, b| a.connection_id.cmp(&b.connection_id));
        to_value(list)
    }

    async fn connection_status(&self, params: ConnectionStatusParams) -> OperationResult {
        let infos = self.runtime_infos().await;
        if let Some(info) = infos.get(&params.connection_id) {
            return to_value(info.clone());
        }
        let stored = self
            .configs
            .get(&params.connection_id)?
            .ok_or_else(|| config_not_found(&params.connection_id))?;
        to_value(disconnected_info(
            &stored,
            self.mode == BackendMode::Simulated,
        ))
    }

    async fn connection_config_list(&self) -> OperationResult {
        let list = self.configs.list()?;
        let default_id = self.configs.default_id()?;
        let mut infos = self.runtime_infos().await;
        let connections = list
            .iter()
            .map(|stored| {
                config_view(
                    stored,
                    default_id.as_deref(),
                    infos.remove(&stored.connection_id),
                )
            })
            .collect();
        to_value(ConnectionConfigListData {
            connections,
            default_connection_id: default_id,
        })
    }

    async fn connection_config_get(&self, params: ConnectionConfigIdParams) -> OperationResult {
        let stored = self
            .configs
            .get(&params.connection_id)?
            .ok_or_else(|| config_not_found(&params.connection_id))?;
        let default_id = self.configs.default_id()?;
        let mut infos = self.runtime_infos().await;
        to_value(config_view(
            &stored,
            default_id.as_deref(),
            infos.remove(&params.connection_id),
        ))
    }

    async fn connection_config_save(&self, params: ConnectionConfigSaveParams) -> OperationResult {
        let had_runtime = match params.connection_id.as_deref() {
            Some(id) => self.connections.lock().await.contains_key(id),
            None => false,
        };
        let saved = self
            .configs
            .save(params.connection_id.as_deref(), params.config)?;
        if had_runtime {
            let _ = self.disconnect_runtime(&saved.connection_id).await;
        }
        let default_id = self.configs.default_id()?;
        let default_flag = default_id.clone();
        let view = config_view(
            &saved,
            default_flag.as_deref(),
            if had_runtime {
                None
            } else {
                self.runtime_infos().await.remove(&saved.connection_id)
            },
        );
        to_value(ConnectionConfigSaveData {
            config: view,
            disconnected: had_runtime,
        })
    }

    async fn connection_config_delete(
        &self,
        params: ConnectionConfigDeleteParams,
    ) -> OperationResult {
        let stored = self
            .configs
            .get(&params.connection_id)?
            .ok_or_else(|| config_not_found(&params.connection_id))?;
        let active_tasks = self
            .tasks
            .active_task_ids_for_connection(&stored.connection_id)
            .await;
        if !params.force && !active_tasks.is_empty() {
            return Err(OperationError::new(
                ErrorCode::ConnectionInUse,
                format!(
                    "连接仍有 {} 个运行中的 Consumer 任务，请先停止后再删除，或确认强制删除",
                    active_tasks.len()
                ),
            )
            .with_details(json!({
                "active_consumers": active_tasks.len(),
                "task_ids": active_tasks,
            })));
        }
        let (removed, cancelled_tasks) = self.disconnect_runtime(&stored.connection_id).await;
        let _deleted = self.configs.delete(&stored.connection_id)?;
        self.lag_history.remove_connection(&stored.connection_id);
        to_value(ConnectionDeleteData {
            connection_id: stored.connection_id,
            deleted: true,
            disconnected: removed.is_some(),
            cancelled_tasks,
        })
    }

    async fn connection_config_duplicate(
        &self,
        params: ConnectionConfigDuplicateParams,
    ) -> OperationResult {
        let copy = self.configs.duplicate(&params.connection_id, params.name)?;
        let default_id = self.configs.default_id()?;
        to_value(config_view(&copy, default_id.as_deref(), None))
    }

    async fn connection_config_set_default(
        &self,
        params: ConnectionConfigSetDefaultParams,
    ) -> OperationResult {
        let default_id = self.configs.set_default(params.connection_id.as_deref())?;
        to_value(ConnectionSetDefaultData {
            default_connection_id: default_id,
        })
    }

    async fn connection_test(&self, params: ConnectionTestParams) -> OperationResult {
        match self.mode {
            BackendMode::Unavailable => Err(OperationError::not_implemented("connection_test")),
            BackendMode::Simulated => {
                let id = params.connection_id;
                if let Some(id) = id.as_deref() {
                    if self.configs.get(id)?.is_none() {
                        return Err(config_not_found(id));
                    }
                }
                to_value(ConnectionTestData {
                    ok: true,
                    connection_id: id,
                    latency_ms: 0,
                    brokers: vec![sim_broker()],
                    topic_count: 1,
                    simulated: true,
                })
            }
            BackendMode::Real => {
                let (connection_id, resolved) = if let Some(input) = params.config {
                    let id = params.connection_id.clone();
                    let resolved = self.configs.resolve_draft(id.as_deref(), &input)?;
                    (id, resolved)
                } else if let Some(id) = params.connection_id {
                    let resolved = self.configs.resolve_saved(&id)?;
                    (Some(id), resolved)
                } else {
                    return Err(OperationError::new(
                        ErrorCode::InvalidRequest,
                        "connection_test 需要 connection_id 或 config",
                    ));
                };
                let id_for_meta = connection_id.clone();
                let test_result = tokio::task::spawn_blocking(move || {
                    kafka::test_connection(&resolved, id_for_meta)
                })
                .await
                .map_err(|err| {
                    OperationError::new(ErrorCode::Internal, format!("连接测试任务异常终止：{err}"))
                })?;
                to_value(test_result?)
            }
        }
    }

    async fn require_connection(&self, connection_id: &str) -> Result<(), OperationError> {
        if self.connections.lock().await.contains_key(connection_id) {
            Ok(())
        } else {
            Err(OperationError::new(
                ErrorCode::ConnectionNotFound,
                format!("连接不存在：{connection_id}"),
            ))
        }
    }

    async fn cluster_metadata(&self, params: ClusterMetadataParams) -> OperationResult {
        match self.mode {
            BackendMode::Unavailable => Err(OperationError::not_implemented("cluster_metadata")),
            BackendMode::Simulated => {
                self.require_connection(&params.connection_id).await?;
                let topics = if params.topics.is_empty() {
                    vec!["simulated-topic".to_string()]
                } else {
                    params.topics
                };
                let topics = topics
                    .into_iter()
                    .map(|name| TopicMetadata {
                        name,
                        partitions: 1,
                        replication_factor: 1,
                    })
                    .collect();
                to_value(ClusterMetadataData {
                    cluster_id: Some("simulated-cluster".to_string()),
                    brokers: vec![sim_broker()],
                    topics,
                    simulated: true,
                })
            }
            BackendMode::Real => {
                let runtime = {
                    let guard = self.connections.lock().await;
                    guard.get(&params.connection_id).and_then(|runtime| {
                        runtime.admin.clone().map(|admin| {
                            (
                                admin,
                                runtime.timeout_ms,
                                runtime.secrets.clone(),
                                runtime.info.clone(),
                            )
                        })
                    })
                };
                let Some((admin, timeout_ms, secrets, info)) = runtime else {
                    let maybe_error = {
                        let guard = self.connections.lock().await;
                        guard
                            .get(&params.connection_id)
                            .map(|runtime| runtime.info.clone())
                    };
                    if let Some(info) = maybe_error {
                        return Err(OperationError::new(
                            ErrorCode::ConnectionFailed,
                            info.last_error
                                .unwrap_or_else(|| "连接未处于已连接状态".to_string()),
                        ));
                    }
                    return Err(OperationError::new(
                        ErrorCode::ConnectionNotFound,
                        format!("连接未建立：{}", params.connection_id),
                    ));
                };
                let _ = info;
                let topics_filter = params.topics;
                let data = tokio::task::spawn_blocking(move || {
                    kafka::cluster_metadata(&admin, timeout_ms, &topics_filter, &secrets)
                })
                .await
                .map_err(|err| {
                    OperationError::new(
                        ErrorCode::Internal,
                        format!("获取集群元数据任务异常终止：{err}"),
                    )
                })??;
                to_value(data)
            }
        }
    }

    async fn cluster_health(&self, params: ClusterHealthParams) -> OperationResult {
        self.require_real_backend(Operation::ClusterHealth)?;
        let (admin, timeout_ms, secrets) =
            self.require_real_connection(&params.connection_id).await?;
        let data = tokio::task::spawn_blocking(move || {
            kafka::cluster_health(&admin, timeout_ms, &secrets)
        })
        .await
        .map_err(|err| {
            OperationError::new(
                ErrorCode::Internal,
                format!("读取集群健康快照任务异常终止：{err}"),
            )
        })??;
        to_value(data)
    }

    fn require_real_backend(&self, op: Operation) -> Result<(), OperationError> {
        if self.mode == BackendMode::Real {
            Ok(())
        } else {
            Err(OperationError::not_implemented(op.method()))
        }
    }

    async fn require_real_connection(
        &self,
        connection_id: &str,
    ) -> Result<(Arc<AdminClient<DefaultClientContext>>, u64, SecretBundle), OperationError> {
        let guard = self.connections.lock().await;
        let Some(runtime) = guard.get(connection_id) else {
            return Err(OperationError::new(
                ErrorCode::ConnectionNotFound,
                format!("连接未建立：{connection_id}"),
            ));
        };
        if let Some(admin) = runtime.admin.clone() {
            return Ok((admin, runtime.timeout_ms, runtime.secrets.clone()));
        }
        Err(OperationError::new(
            ErrorCode::ConnectionFailed,
            runtime
                .info
                .last_error
                .clone()
                .unwrap_or_else(|| "连接未处于已连接状态".to_string()),
        ))
    }

    async fn require_real_producer(
        &self,
        connection_id: &str,
    ) -> Result<(Arc<FutureProducer<DefaultClientContext>>, u64, SecretBundle), OperationError>
    {
        let guard = self.connections.lock().await;
        let Some(runtime) = guard.get(connection_id) else {
            return Err(OperationError::new(
                ErrorCode::ConnectionNotFound,
                format!("连接未建立：{connection_id}"),
            ));
        };
        if let Some(producer) = runtime.producer.clone() {
            return Ok((producer, runtime.timeout_ms, runtime.secrets.clone()));
        }
        Err(OperationError::new(
            ErrorCode::ConnectionFailed,
            runtime
                .info
                .last_error
                .clone()
                .unwrap_or_else(|| "Producer 未就绪，请重新连接集群".to_string()),
        ))
    }

    async fn require_real_consumer_config(
        &self,
        connection_id: &str,
    ) -> Result<(ResolvedConfig, u64), OperationError> {
        let guard = self.connections.lock().await;
        let Some(runtime) = guard.get(connection_id) else {
            return Err(OperationError::new(
                ErrorCode::ConnectionNotFound,
                format!("连接未建立：{connection_id}"),
            ));
        };
        if let Some(resolved) = runtime.resolved.clone() {
            if runtime.admin.is_some() {
                return Ok((resolved, runtime.timeout_ms));
            }
        }
        Err(OperationError::new(
            ErrorCode::ConnectionFailed,
            runtime
                .info
                .last_error
                .clone()
                .unwrap_or_else(|| "Consumer 需要真实 Kafka 连接，请重新连接集群".to_string()),
        ))
    }

    async fn topic_list(&self, params: TopicListParams) -> OperationResult {
        self.require_real_backend(Operation::TopicList)?;
        let (admin, timeout_ms, secrets) =
            self.require_real_connection(&params.connection_id).await?;
        let topics = tokio::task::spawn_blocking(move || {
            kafka::list_topics_metadata(&admin, timeout_ms, &secrets)
        })
        .await
        .map_err(|err| {
            OperationError::new(
                ErrorCode::Internal,
                format!("读取 Topic 列表任务异常终止：{err}"),
            )
        })??;
        to_value(TopicListData { topics })
    }

    async fn topic_detail(&self, params: TopicDetailParams) -> OperationResult {
        self.require_real_backend(Operation::TopicDetail)?;
        let topic = validate_topic_name(&params.topic)?;
        let (admin, timeout_ms, secrets) =
            self.require_real_connection(&params.connection_id).await?;
        let admin_meta = admin.clone();
        let topic_meta = topic.clone();
        let secrets_meta = secrets.clone();
        let meta = tokio::task::spawn_blocking(move || {
            kafka::topic_detail_metadata(&admin_meta, &topic_meta, timeout_ms, &secrets_meta)
        })
        .await
        .map_err(|err| {
            OperationError::new(
                ErrorCode::Internal,
                format!("读取 Topic 详情任务异常终止：{err}"),
            )
        })??;
        let configs = kafka::topic_configs(&admin, &topic, timeout_ms, &secrets).await?;
        to_value(TopicDetailData {
            name: topic,
            internal: meta.internal,
            brokers: meta.brokers,
            partitions: meta.partitions,
            configs,
        })
    }

    async fn topic_create(&self, params: TopicCreateParams) -> OperationResult {
        self.require_real_backend(Operation::TopicCreate)?;
        if !params.confirm {
            return Err(confirmation_required("创建 Topic"));
        }
        let name = validate_topic_name(&params.name)?;
        if params.partitions < 1 {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                "Partition 数量必须大于等于 1",
            ));
        }
        if params.replication_factor < 1 {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                "Replication Factor 必须大于等于 1",
            ));
        }
        let mut configs = BTreeMap::new();
        for (key, value) in params.configs {
            let key = key.trim();
            if key.is_empty() {
                return Err(OperationError::new(
                    ErrorCode::InvalidRequest,
                    "配置项名称不能为空",
                ));
            }
            if value.is_empty() {
                return Err(OperationError::new(
                    ErrorCode::InvalidRequest,
                    format!("配置项「{key}」的值不能为空"),
                ));
            }
            configs.insert(key.to_string(), value);
        }
        let (admin, timeout_ms, secrets) =
            self.require_real_connection(&params.connection_id).await?;
        let topic = kafka::create_topic(
            &admin,
            &name,
            params.partitions,
            params.replication_factor,
            &configs,
            timeout_ms,
            &secrets,
        )
        .await?;
        to_value(TopicCreateData {
            topic,
            partitions: params.partitions,
            replication_factor: params.replication_factor,
            config_count: configs.len(),
        })
    }

    async fn topic_update_config(&self, params: TopicUpdateConfigParams) -> OperationResult {
        self.require_real_backend(Operation::TopicUpdateConfig)?;
        if !params.confirm {
            return Err(confirmation_required("修改 Topic 配置"));
        }
        let topic = validate_topic_name(&params.topic)?;
        if params.changes.is_empty() {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                "至少提交一个配置变更",
            ));
        }
        let (admin, timeout_ms, secrets) =
            self.require_real_connection(&params.connection_id).await?;
        let outcome =
            kafka::alter_topic_configs(&admin, &topic, &params.changes, timeout_ms, &secrets)
                .await?;
        to_value(TopicConfigUpdateData {
            topic,
            applied: outcome.applied,
            status: outcome.status,
            verified: outcome.verified,
            results: outcome.results,
        })
    }

    async fn topic_add_partitions(&self, params: TopicAddPartitionsParams) -> OperationResult {
        self.require_real_backend(Operation::TopicAddPartitions)?;
        if !params.confirm {
            return Err(confirmation_required("增加 Partition"));
        }
        let topic = validate_topic_name(&params.topic)?;
        if params.new_partition_count < 1 {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                "新的 Partition 数量必须大于等于 1",
            ));
        }
        let (admin, timeout_ms, secrets) =
            self.require_real_connection(&params.connection_id).await?;
        let admin_meta = admin.clone();
        let topic_meta = topic.clone();
        let secrets_meta = secrets.clone();
        let meta = tokio::task::spawn_blocking(move || {
            kafka::topic_detail_metadata(&admin_meta, &topic_meta, timeout_ms, &secrets_meta)
        })
        .await
        .map_err(|err| {
            OperationError::new(
                ErrorCode::Internal,
                format!("读取 Topic 分区任务异常终止：{err}"),
            )
        })??;
        let current = meta.partitions.len() as i32;
        if params.new_partition_count <= current {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                format!("新的 Partition 数量必须大于当前数量（当前 {current}）"),
            ));
        }
        let _ = kafka::add_topic_partitions(
            &admin,
            &topic,
            params.new_partition_count,
            timeout_ms,
            &secrets,
        )
        .await?;
        to_value(TopicAddPartitionsData {
            topic,
            previous_partitions: current,
            new_partitions: params.new_partition_count,
        })
    }

    async fn topic_delete(&self, params: TopicDeleteParams) -> OperationResult {
        self.require_real_backend(Operation::TopicDelete)?;
        if !params.confirm {
            return Err(confirmation_required("删除 Topic"));
        }
        let topic = validate_topic_name(&params.topic)?;
        if topic.starts_with("__") {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                "内部 Topic 由 Kafka 管理，禁止通过插件删除",
            ));
        }
        if params.confirm_topic.trim() != topic {
            return Err(OperationError::new(
                ErrorCode::ConfirmationRequired,
                "删除 Topic 必须输入完整 Topic 名称确认",
            ));
        }
        let (admin, timeout_ms, secrets) =
            self.require_real_connection(&params.connection_id).await?;
        // 删除前确认 Topic 真实存在，避免 librdkafka 对不存在 Topic 的删除
        // 返回幂等成功而掩盖当前状态。
        let admin_meta = admin.clone();
        let topic_meta = topic.clone();
        let secrets_meta = secrets.clone();
        let _ = tokio::task::spawn_blocking(move || {
            kafka::topic_detail_metadata(&admin_meta, &topic_meta, timeout_ms, &secrets_meta)
        })
        .await
        .map_err(|err| {
            OperationError::new(
                ErrorCode::Internal,
                format!("检查 Topic 是否存在任务异常终止：{err}"),
            )
        })??;
        let _ = kafka::delete_topic(&admin, &topic, timeout_ms, &secrets).await?;
        to_value(TopicDeleteData {
            topic,
            deleted: true,
        })
    }

    async fn consumer_group_list(&self, params: ConsumerGroupListParams) -> OperationResult {
        self.require_real_backend(Operation::ConsumerGroupList)?;
        let (admin, timeout_ms, secrets) =
            self.require_real_connection(&params.connection_id).await?;
        let data = tokio::task::spawn_blocking(move || {
            groups::list_consumer_groups(&admin, timeout_ms, &secrets)
        })
        .await
        .map_err(|err| {
            OperationError::new(
                ErrorCode::Internal,
                format!("查询 Consumer Group 列表任务异常终止：{err}"),
            )
        })??;
        to_value(data)
    }

    async fn consumer_group_detail(&self, params: ConsumerGroupDetailParams) -> OperationResult {
        self.require_real_backend(Operation::ConsumerGroupDetail)?;
        let group_id = params.group_id.trim().to_string();
        if group_id.is_empty() {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                "Consumer Group ID 不能为空",
            ));
        }
        let (admin, timeout_ms, secrets) =
            self.require_real_connection(&params.connection_id).await?;
        let data = tokio::task::spawn_blocking(move || {
            groups::consumer_group_detail(&admin, &group_id, timeout_ms, &secrets)
        })
        .await
        .map_err(|err| {
            OperationError::new(
                ErrorCode::Internal,
                format!("查询 Consumer Group 详情任务异常终止：{err}"),
            )
        })??;
        to_value(data)
    }

    async fn consumer_group_overview(
        &self,
        params: ConsumerGroupOverviewParams,
    ) -> OperationResult {
        self.require_real_backend(Operation::ConsumerGroupOverview)?;
        let (admin, timeout_ms, secrets) =
            self.require_real_connection(&params.connection_id).await?;
        let group_ids = params.group_ids;
        let limit = params.limit;
        let offset = params.offset.unwrap_or(0);
        let data = tokio::task::spawn_blocking(move || {
            groups::consumer_group_overview(&admin, timeout_ms, &secrets, &group_ids, limit, offset)
        })
        .await
        .map_err(|err| {
            OperationError::new(
                ErrorCode::Internal,
                format!("汇总 Consumer Group 概览任务异常终止：{err}"),
            )
        })??;
        to_value(data)
    }

    async fn lag_history_watch(&self, params: LagHistoryWatchParams) -> OperationResult {
        self.require_real_backend(Operation::LagHistoryWatch)?;
        if self.configs.get(&params.connection_id)?.is_none() {
            return Err(OperationError::new(
                ErrorCode::ConnectionNotFound,
                format!("连接配置不存在：{}", params.connection_id),
            ));
        }
        let history = Arc::clone(&self.lag_history);
        let data = tokio::task::spawn_blocking(move || {
            history.set_watch(
                &params.connection_id,
                params.group_ids,
                params.sample_interval_ms,
                params.retention_ms,
            )
        })
        .await
        .map_err(|err| {
            OperationError::new(
                ErrorCode::Internal,
                format!("更新 Lag 关注列表任务异常终止：{err}"),
            )
        })??;
        to_value(data)
    }

    async fn lag_history_get(&self, params: LagHistoryGetParams) -> OperationResult {
        self.require_real_backend(Operation::LagHistoryGet)?;
        if self.configs.get(&params.connection_id)?.is_none() {
            return Err(OperationError::new(
                ErrorCode::ConnectionNotFound,
                format!("连接配置不存在：{}", params.connection_id),
            ));
        }
        let history = Arc::clone(&self.lag_history);
        let data = tokio::task::spawn_blocking(move || {
            history.get_data(
                &params.connection_id,
                params.group_id.as_deref(),
                params.range_ms,
                lag_history::now_ms(),
            )
        })
        .await
        .map_err(|err| {
            OperationError::new(
                ErrorCode::Internal,
                format!("读取 Lag 历史任务异常终止：{err}"),
            )
        })??;
        to_value(data)
    }

    async fn lag_history_sample_now(&self, params: LagHistorySampleNowParams) -> OperationResult {
        self.require_real_backend(Operation::LagHistorySampleNow)?;
        let (admin, timeout_ms, secrets) =
            self.require_real_connection(&params.connection_id).await?;
        let history = Arc::clone(&self.lag_history);
        let connection_id = params.connection_id.clone();
        let group_id = params.group_id.clone();
        let data = tokio::task::spawn_blocking(move || {
            let targets: Vec<String> = match group_id {
                Some(id) => vec![id],
                None => history
                    .sampling_targets()
                    .into_iter()
                    .find(|target| target.connection_id == connection_id)
                    .map(|target| target.group_ids)
                    .unwrap_or_default(),
            };
            // 单次立即采样受 25s RPC 上限约束，最多即时采 10 个 Group，其余由后台任务覆盖。
            let targets: Vec<String> = targets.into_iter().take(10).collect();
            let mut sampled = 0usize;
            let mut failed = 0usize;
            let mut first_error: Option<String> = None;
            for id in &targets {
                match groups::consumer_group_detail(&admin, id, timeout_ms, &secrets) {
                    Ok(detail) => {
                        let at_ms = lag_history::now_ms();
                        let sample = lag_history::sample_from_detail(&detail, at_ms);
                        match history.record_sample(&connection_id, id, sample, at_ms) {
                            Ok(()) => sampled += 1,
                            Err(err) => {
                                failed += 1;
                                if first_error.is_none() {
                                    first_error = Some(err.message);
                                }
                            }
                        }
                    }
                    Err(err) => {
                        failed += 1;
                        if first_error.is_none() {
                            first_error = Some(err.message);
                        }
                    }
                }
            }
            let status = LagSampleStatus {
                at_ms: lag_history::now_ms(),
                ok: failed == 0,
                sampled_groups: sampled,
                failed_groups: failed,
                error: first_error,
            };
            history.record_status(&connection_id, status.clone())?;
            Ok::<_, OperationError>(status)
        })
        .await
        .map_err(|err| {
            OperationError::new(
                ErrorCode::Internal,
                format!("立即采样 Lag 任务异常终止：{err}"),
            )
        })??;
        to_value(data)
    }

    async fn lag_history_clear(&self, params: LagHistoryClearParams) -> OperationResult {
        self.require_real_backend(Operation::LagHistoryClear)?;
        let history = Arc::clone(&self.lag_history);
        let connection_id = params.connection_id.clone();
        tokio::task::spawn_blocking(move || {
            history.clear(&connection_id, params.group_id.as_deref())
        })
        .await
        .map_err(|err| {
            OperationError::new(
                ErrorCode::Internal,
                format!("清理 Lag 历史任务异常终止：{err}"),
            )
        })??;
        to_value(json!({ "cleared": true, "connection_id": params.connection_id }))
    }

    async fn topic_consumers(&self, params: TopicConsumersParams) -> OperationResult {
        self.require_real_backend(Operation::TopicConsumers)?;
        let topic = validate_topic_name(&params.topic)?;
        let (admin, timeout_ms, secrets) =
            self.require_real_connection(&params.connection_id).await?;
        let data = tokio::task::spawn_blocking(move || {
            groups::topic_consumer_groups(&admin, &topic, timeout_ms, &secrets)
        })
        .await
        .map_err(|err| {
            OperationError::new(
                ErrorCode::Internal,
                format!("查询 Topic Consumer Groups 任务异常终止：{err}"),
            )
        })??;
        to_value(TopicConsumersData {
            topic: data.topic,
            groups: data.groups,
            simulated: false,
            queried_at_ms: data.queried_at_ms,
            partial: data.partial,
            failed_group_count: data.failed_group_count,
            error: data.error,
        })
    }

    async fn message_consumers(&self, params: MessageConsumersParams) -> OperationResult {
        self.require_real_backend(Operation::MessageConsumers)?;
        let topic = validate_topic_name(&params.topic)?;
        if params.partition < 0 {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                "Partition 必须 >= 0",
            ));
        }
        if params.offset < 0 {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                "Message Offset 必须 >= 0",
            ));
        }
        let (admin, timeout_ms, secrets) =
            self.require_real_connection(&params.connection_id).await?;
        let data = tokio::task::spawn_blocking(move || {
            groups::message_consumer_status(
                &admin,
                &topic,
                params.partition,
                params.offset,
                timeout_ms,
                &secrets,
            )
        })
        .await
        .map_err(|err| {
            OperationError::new(
                ErrorCode::Internal,
                format!("查询消息消费状态任务异常终止：{err}"),
            )
        })??;
        to_value(MessageConsumersData {
            topic: data.topic,
            partition: data.partition,
            offset: data.offset,
            groups: data.groups,
            simulated: false,
            queried_at_ms: data.queried_at_ms,
        })
    }

    async fn topic_message_search(&self, params: TopicMessageSearchParams) -> OperationResult {
        self.require_real_backend(Operation::TopicMessageSearch)?;
        let topic = validate_topic_name(&params.topic)?;
        let (resolved, _timeout_ms) = self
            .require_real_consumer_config(&params.connection_id)
            .await?;
        let partition = params.partition;
        let message_id = params.message_id;
        let offset_mode = params.offset_mode;
        let start_offset = params.start_offset;
        let max_records = params.max_records.unwrap_or(100);
        let timeout_ms = params.timeout_ms.unwrap_or(8_000);
        let topic_for_query = topic.clone();
        let offset_mode_for_query = offset_mode.clone();
        let result = tokio::task::spawn_blocking(move || {
            kafka::search_topic_messages(
                &resolved,
                &topic_for_query,
                partition,
                message_id.as_deref(),
                &offset_mode_for_query,
                start_offset,
                max_records,
                timeout_ms,
            )
        })
        .await
        .map_err(|err| {
            OperationError::new(
                ErrorCode::Internal,
                format!("检索 Topic 消息任务异常终止：{err}"),
            )
        })??;
        let matched = result.messages.len();
        let queried = kafka::timestamp_ms(rdkafka::message::Timestamp::now()).unwrap_or(0);
        to_value(TopicMessageSearchData {
            topic,
            offset_mode,
            partitions: result.partitions,
            messages: result.messages,
            scanned: result.scanned,
            matched,
            truncated: result.truncated,
            simulated: false,
            queried_at_ms: queried,
        })
    }

    async fn admin_request(&self, params: AdminRequestParams) -> OperationResult {
        self.require_connection(&params.connection_id).await?;
        let _ = params.request;
        to_value(AdminRequestData {
            accepted: true,
            simulated: true,
        })
    }

    async fn produce(&self, params: ProduceParams) -> OperationResult {
        self.require_real_backend(Operation::Produce)?;
        let topic = validate_topic_name(&params.topic)?;
        if let Some(format) = params.value_format.as_deref() {
            if !matches!(format, "json" | "text" | "raw") {
                return Err(OperationError::new(
                    ErrorCode::InvalidRequest,
                    format!("不支持的消息格式：{format}"),
                ));
            }
        }
        if let Some(partition) = params.partition {
            if partition < -1 {
                return Err(OperationError::new(
                    ErrorCode::InvalidRequest,
                    "partition 必须为 >= 0 的整数，或留空 / -1 表示由 Kafka 自动分配",
                ));
            }
        }
        for header in &params.headers {
            if header.key.trim().is_empty() {
                return Err(OperationError::new(
                    ErrorCode::InvalidRequest,
                    "Header 名称不能为空",
                ));
            }
        }
        let (producer, default_timeout_ms, secrets) =
            self.require_real_producer(&params.connection_id).await?;
        let requested_timeout = params.timeout_ms.unwrap_or(default_timeout_ms);
        if !(1_000..=25_000).contains(&requested_timeout) {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                "发送超时时间必须在 1000–25000 毫秒之间",
            ));
        }
        let mut normalized = params;
        normalized.topic = topic;
        let result =
            kafka::produce_message(&producer, &normalized, requested_timeout, &secrets).await?;
        to_value(result)
    }

    async fn consume_start(&self, params: ConsumeStartParams) -> OperationResult {
        match self.mode {
            BackendMode::Simulated => self.consume_start_simulated(params).await,
            BackendMode::Real => self.consume_start_real(params).await,
            BackendMode::Unavailable => Err(OperationError::not_implemented("consume_start")),
        }
    }

    async fn consume_start_simulated(&self, params: ConsumeStartParams) -> OperationResult {
        self.require_connection(&params.connection_id).await?;
        if params.topics.is_empty() {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                "topics 不能为空",
            ));
        }
        let task_id = self.tasks.next_task_id("consume");
        let (cancel_tx, mut cancel_rx) = watch::channel(false);
        let (control_tx, mut control_rx) = mpsc::unbounded_channel::<TaskControl>();
        let interval = Duration::from_millis(params.poll_interval_ms.unwrap_or(1000).max(10));
        let runtime_tx = self.tx.clone();
        let task_id_for_task = task_id.clone();
        let connection_id = params.connection_id.clone();
        let topics = params.topics.clone();
        let topic = topics[0].clone();
        let topic_for_task = topic.clone();
        let join = tokio::spawn(async move {
            let _ = runtime_tx
                .send(event_frame(
                    "task.started",
                    json!({
                        "task_id": task_id_for_task,
                        "task_type": "consume",
                        "connection_id": connection_id,
                        "topics": topics,
                        "topic": topic_for_task,
                        "offset_mode": "earliest",
                        "group_id": null,
                        "auto_commit": false,
                        "manual_assign": true,
                        "simulated": true,
                    }),
                ))
                .await;
            let mut batch_seq = 0u64;
            let mut paused = false;
            loop {
                tokio::select! {
                    _ = tokio::time::sleep(interval), if !paused => {
                        batch_seq += 1;
                        let topic = topics[(batch_seq as usize - 1) % topics.len()].clone();
                        let batch = json!({
                            "task_id": task_id_for_task,
                            "connection_id": connection_id,
                            "topic": topic,
                            "partition": 0,
                            "offset": batch_seq,
                            "messages": [{
                                "partition": 0,
                                "offset": batch_seq,
                                "key": null,
                                "value": format!("simulated-message-{batch_seq}"),
                                "timestamp_ms": unix_ms(),
                            }],
                            "simulated": true,
                        });
                        if runtime_tx
                            .send(event_frame("consume.batch", batch))
                            .await
                            .is_err()
                        {
                            break;
                        }
                        let progress = json!({
                            "task_id": task_id_for_task,
                            "connection_id": connection_id,
                            "batches": batch_seq,
                            "simulated": true,
                        });
                        if runtime_tx.send(event_frame("task.progress", progress)).await.is_err() {
                            break;
                        }
                    }
                    cmd = control_rx.recv() => {
                        match cmd {
                            Some(TaskControl::Pause) => {
                                if !paused {
                                    paused = true;
                                    let _ = runtime_tx
                                        .send(event_frame(
                                            "consume.state",
                                            json!({
                                                "task_id": task_id_for_task,
                                                "connection_id": connection_id,
                                                "state": "paused",
                                                "simulated": true,
                                            }),
                                        ))
                                        .await;
                                }
                            }
                            Some(TaskControl::Resume) => {
                                if paused {
                                    paused = false;
                                    let _ = runtime_tx
                                        .send(event_frame(
                                            "consume.state",
                                            json!({
                                                "task_id": task_id_for_task,
                                                "connection_id": connection_id,
                                                "state": "running",
                                                "simulated": true,
                                            }),
                                        ))
                                        .await;
                                }
                            }
                            None => break,
                        }
                    }
                    changed = cancel_rx.changed() => {
                        if changed.is_err() || *cancel_rx.borrow() {
                            let _ = runtime_tx
                                .send(event_frame(
                                    "task.cancelled",
                                    json!({
                                        "task_id": task_id_for_task,
                                        "connection_id": connection_id,
                                        "reason": "cancelled",
                                        "simulated": true,
                                    }),
                                ))
                                .await;
                            break;
                        }
                    }
                }
            }
        });
        self.tasks
            .insert(
                task_id.clone(),
                params.connection_id,
                cancel_tx,
                Some(control_tx),
                join,
            )
            .await;
        to_value(ConsumeStartData {
            task_id,
            state: "running".to_string(),
            simulated: true,
            topic,
            offset_mode: "earliest".to_string(),
            partitions: vec![0],
            group_id: None,
            auto_commit: false,
            manual_assign: true,
            max_messages: 0,
            max_duration_ms: 0,
            end_timestamp_ms: None,
        })
    }

    async fn consume_start_real(&self, params: ConsumeStartParams) -> OperationResult {
        if params.topics.len() != 1 {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                "首版真实消费一次只支持选择一个 Topic；请清空其他 Topic 后重试",
            ));
        }
        let topic = validate_topic_name(&params.topics[0])?;
        if let Some(partition) = params.partition {
            if partition < 0 {
                return Err(OperationError::new(
                    ErrorCode::InvalidRequest,
                    "Partition 必须为 >= 0 的整数；留空表示全部分区",
                ));
            }
        }
        let offset_mode = params
            .offset_mode
            .as_deref()
            .unwrap_or("earliest")
            .to_string();
        if !matches!(
            offset_mode.as_str(),
            "earliest" | "latest" | "offset" | "timestamp"
        ) {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                format!("不支持的 Offset 定位方式：{offset_mode}"),
            ));
        }
        if offset_mode == "offset" {
            if params.partition.is_none() {
                return Err(OperationError::new(
                    ErrorCode::InvalidRequest,
                    "Offset 定位必须指定 Partition",
                ));
            }
            if params.start_offset.unwrap_or(-1) < 0 {
                return Err(OperationError::new(
                    ErrorCode::InvalidRequest,
                    "Offset 定位必须提供 >= 0 的 start_offset",
                ));
            }
        }
        if offset_mode == "timestamp" && params.start_timestamp_ms.unwrap_or(0) <= 0 {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                "时间定位必须提供有效的 start_timestamp_ms",
            ));
        }
        if let Some(end_timestamp) = params.end_timestamp_ms {
            if end_timestamp <= 0 {
                return Err(OperationError::new(
                    ErrorCode::InvalidRequest,
                    "结束时间必须是有效的毫秒时间戳",
                ));
            }
            if let Some(start_timestamp) = params.start_timestamp_ms {
                if end_timestamp <= start_timestamp {
                    return Err(OperationError::new(
                        ErrorCode::InvalidRequest,
                        "结束时间必须晚于起始时间",
                    ));
                }
            }
        }
        let max_messages = params.max_messages.unwrap_or(1_000);
        if !(1..=50_000).contains(&max_messages) {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                "最大消费条数必须在 1–50000 之间",
            ));
        }
        let max_duration_ms = params.max_duration_ms.unwrap_or(60_000);
        if !(1_000..=3_600_000).contains(&max_duration_ms) {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                "最大运行时间必须在 1000–3600000 毫秒之间",
            ));
        }

        let (resolved, timeout_ms) = self
            .require_real_consumer_config(&params.connection_id)
            .await?;
        let secrets = resolved.secrets.clone();
        let task_id = self.tasks.next_task_id("consume");
        let group_id = format!("miyo-kafka-debug-{}-{}", params.connection_id, task_id);
        let group_id_for_setup = group_id.clone();
        let setup_timeout_ms = timeout_ms.clamp(1_000, 8_000);
        let topic_for_setup = topic.clone();
        let offset_mode_for_setup = offset_mode.clone();
        let start_offset = params.start_offset;
        let start_timestamp_ms = params.start_timestamp_ms;
        let end_timestamp_ms = params.end_timestamp_ms;
        let partition = params.partition;
        let setup = tokio::task::spawn_blocking(move || {
            let consumer = kafka::create_stream_consumer(&resolved, &group_id_for_setup)?;
            let assignment = kafka::assign_consumer(
                &consumer,
                &topic_for_setup,
                partition,
                &offset_mode_for_setup,
                start_offset,
                start_timestamp_ms,
                end_timestamp_ms,
                setup_timeout_ms,
                &resolved.secrets,
            )?;
            Ok::<_, OperationError>((consumer, assignment))
        })
        .await
        .map_err(|err| {
            OperationError::new(
                ErrorCode::Internal,
                format!("Consumer 初始化任务异常终止：{err}"),
            )
        })??;
        let (consumer, assignment) = setup;
        let partitions = assignment.partitions.clone();
        let (cancel_tx, cancel_rx) = watch::channel(false);
        let (control_tx, control_rx) = mpsc::unbounded_channel::<TaskControl>();
        let runtime_tx = self.tx.clone();
        let connection_id = params.connection_id.clone();
        let task_id_for_task = task_id.clone();
        let topic_for_task = topic.clone();
        let group_id_for_task = group_id.clone();
        let offset_mode_for_task = offset_mode.clone();
        let join = tokio::spawn(run_real_consume_task(
            consumer,
            assignment,
            ConsumeTaskInfo {
                task_id: task_id_for_task,
                connection_id,
                topic: topic_for_task,
                group_id: Some(group_id_for_task),
                offset_mode: offset_mode_for_task,
            },
            max_messages,
            max_duration_ms,
            end_timestamp_ms,
            secrets,
            runtime_tx,
            cancel_rx,
            control_rx,
        ));
        self.tasks
            .insert(
                task_id.clone(),
                params.connection_id,
                cancel_tx,
                Some(control_tx),
                join,
            )
            .await;
        to_value(ConsumeStartData {
            task_id,
            state: "running".to_string(),
            simulated: false,
            topic,
            offset_mode,
            partitions,
            group_id: Some(group_id),
            auto_commit: false,
            manual_assign: true,
            max_messages,
            max_duration_ms,
            end_timestamp_ms,
        })
    }

    async fn consume_pause(&self, params: ConsumeStopParams) -> OperationResult {
        if self.mode == BackendMode::Unavailable {
            return Err(OperationError::not_implemented("consume_pause"));
        }
        match self
            .tasks
            .control(&params.task_id, TaskControl::Pause)
            .await
        {
            Some(true) => to_value(ConsumeStateData {
                task_id: params.task_id,
                state: "paused".to_string(),
                simulated: self.mode == BackendMode::Simulated,
            }),
            Some(false) | None => Err(OperationError::new(
                ErrorCode::TaskNotFound,
                format!("任务不存在、已结束或不支持暂停：{}", params.task_id),
            )),
        }
    }

    async fn consume_resume(&self, params: ConsumeStopParams) -> OperationResult {
        if self.mode == BackendMode::Unavailable {
            return Err(OperationError::not_implemented("consume_resume"));
        }
        match self
            .tasks
            .control(&params.task_id, TaskControl::Resume)
            .await
        {
            Some(true) => to_value(ConsumeStateData {
                task_id: params.task_id,
                state: "running".to_string(),
                simulated: self.mode == BackendMode::Simulated,
            }),
            Some(false) | None => Err(OperationError::new(
                ErrorCode::TaskNotFound,
                format!("任务不存在、已结束或不支持继续：{}", params.task_id),
            )),
        }
    }

    async fn cancel_task(&self, task_id: &str) -> OperationResult {
        if !self.tasks.cancel(task_id).await {
            return Err(OperationError::new(
                ErrorCode::TaskNotFound,
                format!("任务不存在或已结束：{task_id}"),
            ));
        }
        to_value(TaskCancelData {
            task_id: task_id.to_string(),
            cancelled: true,
        })
    }

    async fn dispatch(&self, op: Operation, params: Value) -> OperationResult {
        match op {
            Operation::Health => self.health().await,
            Operation::Connect => {
                let params: ConnectParams = parse_params(params, op)?;
                self.connect(params).await
            }
            Operation::Disconnect => {
                let params: DisconnectParams = parse_params(params, op)?;
                self.disconnect(params).await
            }
            Operation::ListConnections => {
                let _: Value = parse_params(params, op)?;
                self.list_connections().await
            }
            Operation::ConnectionStatus => {
                let params: ConnectionStatusParams = parse_params(params, op)?;
                self.connection_status(params).await
            }
            Operation::ConnectionConfigList => {
                let _: Value = parse_params(params, op)?;
                self.connection_config_list().await
            }
            Operation::ConnectionConfigGet => {
                let params: ConnectionConfigIdParams = parse_params(params, op)?;
                self.connection_config_get(params).await
            }
            Operation::ConnectionConfigSave => {
                let params: ConnectionConfigSaveParams = parse_params(params, op)?;
                self.connection_config_save(params).await
            }
            Operation::ConnectionConfigDelete => {
                let params: ConnectionConfigDeleteParams = parse_params(params, op)?;
                self.connection_config_delete(params).await
            }
            Operation::ConnectionConfigDuplicate => {
                let params: ConnectionConfigDuplicateParams = parse_params(params, op)?;
                self.connection_config_duplicate(params).await
            }
            Operation::ConnectionConfigSetDefault => {
                let params: ConnectionConfigSetDefaultParams = parse_params(params, op)?;
                self.connection_config_set_default(params).await
            }
            Operation::ConnectionTest => {
                let params: ConnectionTestParams = parse_params(params, op)?;
                self.connection_test(params).await
            }
            Operation::ClusterMetadata => {
                let params: ClusterMetadataParams = parse_params(params, op)?;
                self.cluster_metadata(params).await
            }
            Operation::ClusterHealth => {
                let params: ClusterHealthParams = parse_params(params, op)?;
                self.cluster_health(params).await
            }
            Operation::TopicList => {
                let params: TopicListParams = parse_params(params, op)?;
                self.topic_list(params).await
            }
            Operation::TopicDetail => {
                let params: TopicDetailParams = parse_params(params, op)?;
                self.topic_detail(params).await
            }
            Operation::TopicCreate => {
                let params: TopicCreateParams = parse_params(params, op)?;
                self.topic_create(params).await
            }
            Operation::TopicUpdateConfig => {
                let params: TopicUpdateConfigParams = parse_params(params, op)?;
                self.topic_update_config(params).await
            }
            Operation::TopicAddPartitions => {
                let params: TopicAddPartitionsParams = parse_params(params, op)?;
                self.topic_add_partitions(params).await
            }
            Operation::TopicDelete => {
                let params: TopicDeleteParams = parse_params(params, op)?;
                self.topic_delete(params).await
            }
            Operation::AdminRequest => {
                let params: AdminRequestParams = parse_params(params, op)?;
                self.ensure_simulated(op)?;
                self.admin_request(params).await
            }
            Operation::Produce => {
                let params: ProduceParams = parse_params(params, op)?;
                self.produce(params).await
            }
            Operation::ConsumeStart => {
                let params: ConsumeStartParams = parse_params(params, op)?;
                self.consume_start(params).await
            }
            Operation::ConsumeStop => {
                let params: ConsumeStopParams = parse_params(params, op)?;
                self.cancel_task(&params.task_id).await
            }
            Operation::ConsumePause => {
                let params: ConsumeStopParams = parse_params(params, op)?;
                self.consume_pause(params).await
            }
            Operation::ConsumeResume => {
                let params: ConsumeStopParams = parse_params(params, op)?;
                self.consume_resume(params).await
            }
            Operation::TaskCancel => {
                let params: TaskCancelParams = parse_params(params, op)?;
                self.cancel_task(&params.task_id).await
            }
            Operation::ConsumerGroupList => {
                let params: ConsumerGroupListParams = parse_params(params, op)?;
                self.consumer_group_list(params).await
            }
            Operation::ConsumerGroupDetail => {
                let params: ConsumerGroupDetailParams = parse_params(params, op)?;
                self.consumer_group_detail(params).await
            }
            Operation::ConsumerGroupOverview => {
                let params: ConsumerGroupOverviewParams = parse_params(params, op)?;
                self.consumer_group_overview(params).await
            }
            Operation::LagHistoryWatch => {
                let params: LagHistoryWatchParams = parse_params(params, op)?;
                self.lag_history_watch(params).await
            }
            Operation::LagHistoryGet => {
                let params: LagHistoryGetParams = parse_params(params, op)?;
                self.lag_history_get(params).await
            }
            Operation::LagHistorySampleNow => {
                let params: LagHistorySampleNowParams = parse_params(params, op)?;
                self.lag_history_sample_now(params).await
            }
            Operation::LagHistoryClear => {
                let params: LagHistoryClearParams = parse_params(params, op)?;
                self.lag_history_clear(params).await
            }
            Operation::TopicConsumers => {
                let params: TopicConsumersParams = parse_params(params, op)?;
                self.topic_consumers(params).await
            }
            Operation::TopicMessageSearch => {
                let params: TopicMessageSearchParams = parse_params(params, op)?;
                self.topic_message_search(params).await
            }
            Operation::MessageConsumers => {
                let params: MessageConsumersParams = parse_params(params, op)?;
                self.message_consumers(params).await
            }
        }
    }

    async fn shutdown(&self) {
        self.sampler_shutdown.store(true, Ordering::Relaxed);
        for _ in 0..20 {
            if !self.sampler_active.load(Ordering::Acquire) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        let _ = self.tasks.shutdown_all().await;
        let runtimes: Vec<ConnectionRuntime> = {
            let mut guard = self.connections.lock().await;
            guard.drain().map(|(_, runtime)| runtime).collect()
        };
        let admins: Vec<Arc<AdminClient<DefaultClientContext>>> = runtimes
            .iter()
            .filter_map(|runtime| runtime.admin.clone())
            .collect();
        let producers: Vec<Arc<FutureProducer<DefaultClientContext>>> = runtimes
            .iter()
            .filter_map(|runtime| runtime.producer.clone())
            .collect();
        if !admins.is_empty() || !producers.is_empty() {
            let _ = tokio::task::spawn_blocking(move || {
                drop(admins);
                drop(producers);
            })
            .await;
        }
    }
}

fn connect_params_to_input(
    params: &ConnectParams,
) -> Result<ConnectionConfigInput, OperationError> {
    let name = params
        .name
        .clone()
        .ok_or_else(|| OperationError::new(ErrorCode::InvalidRequest, "连接名称不能为空"))?;
    let bootstrap_servers = params.bootstrap_servers.clone().ok_or_else(|| {
        OperationError::new(ErrorCode::InvalidRequest, "bootstrap_servers 不能为空")
    })?;
    Ok(ConnectionConfigInput {
        name,
        bootstrap_servers,
        security_protocol: params.security_protocol.clone(),
        sasl_mechanism: params.sasl_mechanism.clone(),
        username: params.username.clone(),
        password: params.password.clone(),
        ssl: params.ssl.clone(),
        timeout_ms: params.timeout_ms,
    })
}

fn disconnected_info(stored: &config::StoredConnection, simulated: bool) -> ConnectionInfo {
    ConnectionInfo {
        connection_id: stored.connection_id.clone(),
        name: stored.name.clone(),
        bootstrap_servers: stored.bootstrap_servers.clone(),
        security_protocol: stored.security_protocol.clone(),
        state: "disconnected".to_string(),
        brokers: Vec::new(),
        simulated,
        last_error: None,
        latency_ms: None,
        active_consumers: 0,
        connected_at_ms: None,
    }
}

fn confirmation_required(action: &str) -> OperationError {
    OperationError::new(
        ErrorCode::ConfirmationRequired,
        format!("{action} 需要显式确认（confirm=true）"),
    )
}

fn validate_topic_name(raw: &str) -> Result<String, OperationError> {
    if raw.trim().is_empty() {
        return Err(OperationError::new(
            ErrorCode::InvalidRequest,
            "Topic 名称不能为空",
        ));
    }
    if raw != raw.trim() {
        return Err(OperationError::new(
            ErrorCode::InvalidRequest,
            "Topic 名称不能包含首尾空白",
        ));
    }
    Ok(raw.to_string())
}

fn parse_params<T: DeserializeOwned>(params: Value, op: Operation) -> Result<T, OperationError> {
    serde_json::from_value(params).map_err(|e| {
        OperationError::new(
            ErrorCode::InvalidRequest,
            format!("{} 请求参数无效：{e}", op.method()),
        )
    })
}

fn to_value<T: Serialize>(value: T) -> OperationResult {
    serde_json::to_value(value)
        .map_err(|e| OperationError::new(ErrorCode::Internal, format!("响应序列化失败：{e}")))
}

fn sim_broker() -> BrokerInfo {
    BrokerInfo {
        id: 0,
        host: "simulated-broker".to_string(),
        port: 9092,
        rack: None,
        simulated: true,
    }
}

struct ConsumeTaskInfo {
    task_id: String,
    connection_id: String,
    topic: String,
    group_id: Option<String>,
    offset_mode: String,
}

async fn flush_consume_batch(
    tx: &mpsc::Sender<SidecarFrame>,
    info: &ConsumeTaskInfo,
    batch: &mut Vec<ConsumeMessage>,
    batches: &mut u64,
) -> bool {
    if batch.is_empty() {
        return true;
    }
    let messages = std::mem::take(batch);
    *batches += 1;
    let payload = json!({
        "task_id": info.task_id,
        "connection_id": info.connection_id,
        "topic": info.topic,
        "group_id": info.group_id,
        "offset_mode": info.offset_mode,
        "manual_assign": true,
        "auto_commit": false,
        "batch_seq": *batches,
        "messages": messages,
        "simulated": false,
    });
    tx.send(event_frame("consume.batch", payload)).await.is_ok()
}

#[allow(clippy::too_many_arguments)]
async fn send_consume_progress(
    tx: &mpsc::Sender<SidecarFrame>,
    info: &ConsumeTaskInfo,
    state: &str,
    consumed: u64,
    batches: u64,
    elapsed_ms: u64,
    max_messages: u64,
    max_duration_ms: u64,
) -> bool {
    tx.send(event_frame(
        "task.progress",
        json!({
            "task_id": info.task_id,
            "connection_id": info.connection_id,
            "state": state,
            "consumed": consumed,
            "batches": batches,
            "elapsed_ms": elapsed_ms,
            "max_messages": max_messages,
            "max_duration_ms": max_duration_ms,
            "simulated": false,
        }),
    ))
    .await
    .is_ok()
}

fn release_stream_consumer(consumer: StreamConsumer<DefaultConsumerContext>) {
    // BaseConsumer::drop 在 group.id 存在时会走异步 close_queue 并等待 closed；
    // 对手动 Assign 的调试消费者，显式调用 librdkafka 的同步 close 完成清理，
    // 再 drop 时 rdkafka 看到已关闭会跳过重复等待，避免阻塞 Tokio 工作线程。
    let ptr = consumer.client().native_ptr();
    // SAFETY: ptr 来自仍然存活的 Consumer，close 后立即 drop（只释放一次）；
    // 当前函数在 spawn_blocking 线程执行，不在 librdkafka 回调线程中。
    unsafe {
        rdkafka::bindings::rd_kafka_consumer_close(ptr);
    }
    let _ = consumer.unassign();
    drop(consumer);
}

/// 真实调试消费任务：手动 Assign、独立调试 Group、不提交 Offset。
///
/// 消息按批（最多 50 条或约 100ms）推送，批次之间受 Sidecar 事件通道背压；
/// 暂停时调用 librdkafka pause，停止 / 到达上限时立即结束并 drop Consumer。
#[allow(clippy::too_many_arguments)]
async fn run_real_consume_task(
    consumer: StreamConsumer<DefaultConsumerContext>,
    assignment: kafka::ConsumeAssignment,
    info: ConsumeTaskInfo,
    max_messages: u64,
    max_duration_ms: u64,
    end_timestamp_ms: Option<i64>,
    secrets: SecretBundle,
    tx: mpsc::Sender<SidecarFrame>,
    mut cancel_rx: watch::Receiver<bool>,
    mut control_rx: mpsc::UnboundedReceiver<TaskControl>,
) {
    const BATCH_MAX: usize = 50;
    const BATCH_INTERVAL: Duration = Duration::from_millis(100);
    const LOOP_TICK: Duration = Duration::from_millis(50);

    let started = Instant::now();
    let deadline = started + Duration::from_millis(max_duration_ms);
    let assignment_tpl = assignment.tpl;
    let partitions = assignment.partitions;
    let end_offsets = assignment.end_offsets;

    if tx
        .send(event_frame(
            "task.started",
            json!({
                "task_id": info.task_id,
                "task_type": "consume",
                "connection_id": info.connection_id,
                "topic": info.topic,
                "partition_count": partitions.len(),
                "offset_mode": info.offset_mode,
                "group_id": info.group_id,
                "auto_commit": false,
                "manual_assign": true,
                "max_messages": max_messages,
                "max_duration_ms": max_duration_ms,
                "end_timestamp_ms": end_timestamp_ms,
                "simulated": false,
            }),
        ))
        .await
        .is_err()
    {
        // 宿主事件通道已关闭：仍必须显式释放 Consumer，避免在 Tokio 工作
        // 线程 drop 时卡住同步 close，或在退出窗口留下后台消费者。
        let _ = tokio::task::spawn_blocking(move || release_stream_consumer(consumer)).await;
        return;
    }
    let _ = tx
        .send(event_frame(
            "consume.state",
            json!({
                "task_id": info.task_id,
                "connection_id": info.connection_id,
                "state": "running",
                "simulated": false,
            }),
        ))
        .await;

    let mut paused = false;
    let mut consumed = 0u64;
    let mut batches = 0u64;
    // 事件通道关闭（宿主退出 / 写入端断开）后不再发送终态事件，但清理路径
    // 仍必须执行，因此用状态位替代提前 return。
    let mut events_ok = true;
    let mut batch: Vec<ConsumeMessage> = Vec::new();
    let mut last_flush = Instant::now();
    let mut ended_partitions: HashSet<i32> = HashSet::new();
    #[allow(unused_assignments)]
    let mut finish_reason: Option<&'static str> = None;

    'consume: loop {
        if Instant::now() >= deadline {
            finish_reason = Some("max_duration");
            break;
        }
        if consumed >= max_messages {
            finish_reason = Some("max_messages");
            break;
        }
        if !batch.is_empty() && (batch.len() >= BATCH_MAX || last_flush.elapsed() >= BATCH_INTERVAL)
        {
            if !flush_consume_batch(&tx, &info, &mut batch, &mut batches).await {
                events_ok = false;
                finish_reason = Some("error");
                break 'consume;
            }
            last_flush = Instant::now();
            if !send_consume_progress(
                &tx,
                &info,
                if paused { "paused" } else { "running" },
                consumed,
                batches,
                started.elapsed().as_millis() as u64,
                max_messages,
                max_duration_ms,
            )
            .await
            {
                return;
            }
        }

        tokio::select! {
            biased;
            cmd = control_rx.recv() => {
                match cmd {
                    Some(TaskControl::Pause) => {
                        if !paused {
                            if !flush_consume_batch(&tx, &info, &mut batch, &mut batches).await {
                                events_ok = false;
                                finish_reason = Some("error");
                                break 'consume;
                            }
                            if let Err(err) = consumer.pause(&assignment_tpl) {
                                let error = kafka::consume_error("暂停 Consumer 失败", err, &secrets);
                                let sent = tx
                                    .send(event_frame(
                                        "task.error",
                                        json!({
                                            "task_id": info.task_id,
                                            "connection_id": info.connection_id,
                                            "code": error.code,
                                            "message": error.message,
                                            "details": error.details,
                                            "simulated": false,
                                        }),
                                    ))
                                    .await
                                    .is_ok();
                                events_ok = sent;
                                finish_reason = Some("error");
                                break 'consume;
                            }
                            paused = true;
                            let _ = tx
                                .send(event_frame(
                                    "consume.state",
                                    json!({
                                        "task_id": info.task_id,
                                        "connection_id": info.connection_id,
                                        "state": "paused",
                                        "simulated": false,
                                    }),
                                ))
                                .await;
                            let _ = send_consume_progress(
                                &tx,
                                &info,
                                "paused",
                                consumed,
                                batches,
                                started.elapsed().as_millis() as u64,
                                max_messages,
                                max_duration_ms,
                            )
                            .await;
                        }
                    }
                    Some(TaskControl::Resume) => {
                        if paused {
                            if let Err(err) = consumer.resume(&assignment_tpl) {
                                let error = kafka::consume_error("继续 Consumer 失败", err, &secrets);
                                let sent = tx
                                    .send(event_frame(
                                        "task.error",
                                        json!({
                                            "task_id": info.task_id,
                                            "connection_id": info.connection_id,
                                            "code": error.code,
                                            "message": error.message,
                                            "details": error.details,
                                            "simulated": false,
                                        }),
                                    ))
                                    .await
                                    .is_ok();
                                events_ok = sent;
                                finish_reason = Some("error");
                                break 'consume;
                            }
                            paused = false;
                            let _ = tx
                                .send(event_frame(
                                    "consume.state",
                                    json!({
                                        "task_id": info.task_id,
                                        "connection_id": info.connection_id,
                                        "state": "running",
                                        "simulated": false,
                                    }),
                                ))
                                .await;
                        }
                    }
                    None => {
                        finish_reason = Some("cancelled");
                        break 'consume;
                    }
                }
            }
            changed = cancel_rx.changed() => {
                if changed.is_err() || *cancel_rx.borrow() {
                    finish_reason = Some("cancelled");
                    break 'consume;
                }
            }
            _ = tokio::time::sleep(LOOP_TICK) => {}
            result = consumer.recv(), if !paused => {
                match result {
                    Ok(message) => {
                        let partition = message.partition();
                        if ended_partitions.contains(&partition) {
                            continue;
                        }
                        if let Some(end_offset) = end_offsets.get(&partition) {
                            if message.offset() >= *end_offset {
                                ended_partitions.insert(partition);
                                if ended_partitions.len() >= partitions.len() {
                                    finish_reason = Some("end_timestamp");
                                    break 'consume;
                                }
                                continue;
                            }
                        }
                        batch.push(kafka::consume_message(&message));
                        consumed += 1;
                        if consumed >= max_messages {
                            if !flush_consume_batch(&tx, &info, &mut batch, &mut batches).await {
                                events_ok = false;
                                finish_reason = Some("error");
                                break 'consume;
                            }
                            finish_reason = Some("max_messages");
                            break 'consume;
                        }
                        if batch.len() >= BATCH_MAX {
                            if !flush_consume_batch(&tx, &info, &mut batch, &mut batches).await {
                                events_ok = false;
                                finish_reason = Some("error");
                                break 'consume;
                            }
                            last_flush = Instant::now();
                        }
                    }
                    Err(err) => {
                        if kafka::is_transient_consume_error(&err) {
                            // Kafka 断连 / Broker 切换：不终止任务，等待
                            // librdkafka 自动重连；短暂退避防止错误空转。
                            tracing::debug!(
                                task_id = %info.task_id,
                                error = %err,
                                "Consumer 连接暂时不可用，任务保持运行并等待重连"
                            );
                            tokio::time::sleep(Duration::from_millis(250)).await;
                            continue;
                        }
                        let error = kafka::consume_error("读取 Kafka 消息失败", err, &secrets);
                        let _ = tx
                            .send(event_frame(
                                "task.error",
                                json!({
                                    "task_id": info.task_id,
                                    "connection_id": info.connection_id,
                                    "code": error.code,
                                    "message": error.message,
                                    "details": error.details,
                                    "simulated": false,
                                }),
                            ))
                            .await;
                        finish_reason = Some("error");
                        break 'consume;
                    }
                }
            }
        }
    }

    if events_ok
        && !batch.is_empty()
        && !flush_consume_batch(&tx, &info, &mut batch, &mut batches).await
    {
        events_ok = false;
        finish_reason = Some("error");
    }
    let elapsed_ms = started.elapsed().as_millis() as u64;
    if events_ok {
        let _ = send_consume_progress(
            &tx,
            &info,
            if finish_reason == Some("cancelled") {
                "stopped"
            } else {
                "finished"
            },
            consumed,
            batches,
            elapsed_ms,
            max_messages,
            max_duration_ms,
        )
        .await;
        match finish_reason {
            Some("cancelled") => {
                let _ = tx
                    .send(event_frame(
                        "task.cancelled",
                        json!({
                            "task_id": info.task_id,
                            "connection_id": info.connection_id,
                            "reason": "cancelled",
                            "consumed": consumed,
                            "batches": batches,
                            "elapsed_ms": elapsed_ms,
                            "simulated": false,
                        }),
                    ))
                    .await;
            }
            Some("error") => {}
            Some(reason) => {
                let _ = tx
                    .send(event_frame(
                        "task.finished",
                        json!({
                            "task_id": info.task_id,
                            "connection_id": info.connection_id,
                            "reason": reason,
                            "consumed": consumed,
                            "batches": batches,
                            "elapsed_ms": elapsed_ms,
                            "simulated": false,
                        }),
                    ))
                    .await;
            }
            None => {}
        }
    }
    // 终态事件先于阻塞式 close 发出；close + drop 放到 blocking 线程，
    // 避免 librdkafka 的同步清理阻塞 Tokio 工作线程 / 定时器驱动。
    let release = tokio::task::spawn_blocking(move || release_stream_consumer(consumer));
    let _ = tokio::time::timeout(Duration::from_secs(4), release).await;
}

fn unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn event_frame(event: &str, payload: Value) -> SidecarFrame {
    SidecarFrame {
        event: Some(event.to_string()),
        payload: Some(payload),
        ..host_frame("evt")
    }
}

async fn run_operation<F>(timeout: Duration, method: &str, fut: F) -> OperationResult
where
    F: std::future::Future<Output = OperationResult>,
{
    match tokio::time::timeout(timeout, fut).await {
        Ok(result) => result,
        Err(_) => Err(OperationError::timeout(method)),
    }
}

async fn handle_request(runtime: &Arc<Runtime>, frame: SidecarFrame) -> SidecarFrame {
    let id = frame.id.unwrap_or_default();
    let method = frame.method.unwrap_or_default();
    let params = frame.params.unwrap_or(Value::Null);

    // 仅 simulated 模式暴露的进程崩溃钩子，用于端到端验证宿主崩溃恢复；
    // 正式后端不存在该入口。
    if method == "debug.crash" && runtime.mode == BackendMode::Simulated {
        std::process::exit(1);
    }

    let response = match Operation::parse(&method) {
        None => OperationResponse::failure(OperationError::new(
            ErrorCode::MethodNotFound,
            format!("未知方法：{method}"),
        )),
        Some(op) => {
            let result =
                run_operation(op.timeout(), op.method(), runtime.dispatch(op, params)).await;
            match result {
                Ok(data) => OperationResponse::success(data),
                Err(error) => OperationResponse::failure(error),
            }
        }
    };
    SidecarFrame {
        id: Some(id),
        ok: Some(true),
        result: Some(serde_json::to_value(response).unwrap_or(Value::Null)),
        ..host_frame("res")
    }
}

/// 运行 stdio 协议服务：先握手，再进入并发请求循环；stdin 关闭时释放任务。
pub async fn serve<R, W>(reader: R, writer: W, mode: BackendMode) -> Result<(), ServeError>
where
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    serve_with_options(reader, writer, ServerOptions::from_env(mode)).await
}

/// 带显式运行选项的 stdio 服务入口（测试 / 独立进程用）。
pub async fn serve_with_options<R, W>(
    mut reader: R,
    mut writer: W,
    options: ServerOptions,
) -> Result<(), ServeError>
where
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let mode = options.mode;
    let hello = tokio::time::timeout(Duration::from_secs(15), read_frame(&mut reader))
        .await
        .map_err(|_| ServeError::HandshakeTimeout)??;
    if hello.kind != "hello" {
        return Err(ServeError::BadHandshake(format!(
            "首帧类型应为 hello，实际为 {}",
            hello.kind
        )));
    }
    let params = hello.params.unwrap_or(Value::Null);
    let token = params
        .get("token")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let requested_protocol = params.get("protocol").and_then(Value::as_u64).unwrap_or(0) as u32;
    let accepted = requested_protocol == PROTOCOL_VERSION;
    let ack = SidecarFrame {
        params: Some(json!({
            "token": token,
            "protocol": if accepted { PROTOCOL_VERSION } else { 0 },
            "sidecar_version": SIDECAR_VERSION,
        })),
        ..host_frame("hello_ack")
    };
    write_frame(&mut writer, &ack).await?;
    if !accepted {
        return Err(ServeError::BadHandshake(format!(
            "协议版本不匹配：请求 {requested_protocol}，支持 {PROTOCOL_VERSION}"
        )));
    }

    tracing::info!(
        backend = mode.as_str(),
        version = SIDECAR_VERSION,
        "Kafka sidecar 已完成握手"
    );

    let (tx, mut rx) = mpsc::channel::<SidecarFrame>(1024);
    let (closed_tx, mut closed_rx) = mpsc::channel::<()>(1);
    let mut writer_task = tokio::spawn(async move {
        while let Some(frame) = rx.recv().await {
            if write_frame(&mut writer, &frame).await.is_err() {
                break;
            }
        }
        let _ = closed_tx.send(()).await;
    });

    let runtime = Arc::new(Runtime::new(mode, tx.clone(), options));
    runtime.start_lag_sampler();
    loop {
        let frame = tokio::select! {
            frame = read_frame(&mut reader) => {
                match frame {
                    Ok(frame) => frame,
                    Err(FrameError::Eof) => break,
                    Err(err) => {
                        tracing::warn!(error = %err, "读取宿主帧失败");
                        break;
                    }
                }
            }
            _ = closed_rx.recv() => break,
        };
        match frame.kind.as_str() {
            "ping" => {
                let pong = SidecarFrame {
                    id: frame.id,
                    ..host_frame("pong")
                };
                let _ = tx.send(pong).await;
            }
            "req" => {
                if frame.id.is_none() {
                    tracing::warn!("忽略缺少 id 的 req 帧");
                    continue;
                }
                let runtime = Arc::clone(&runtime);
                let tx = tx.clone();
                tokio::spawn(async move {
                    let response = handle_request(&runtime, frame).await;
                    let _ = tx.send(response).await;
                });
            }
            other => {
                tracing::debug!(kind = other, "忽略未知帧类型");
            }
        }
    }

    runtime.shutdown().await;
    drop(tx);
    if tokio::time::timeout(Duration::from_secs(1), &mut writer_task)
        .await
        .is_err()
    {
        writer_task.abort();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use tokio::io::duplex;

    struct TestClient {
        to_server: tokio::io::DuplexStream,
        from_server: tokio::io::DuplexStream,
        buffered_events: VecDeque<SidecarFrame>,
    }

    impl TestClient {
        async fn send(&mut self, frame: &SidecarFrame) {
            write_frame(&mut self.to_server, frame).await.unwrap();
        }

        async fn read(&mut self) -> SidecarFrame {
            tokio::time::timeout(Duration::from_secs(3), read_frame(&mut self.from_server))
                .await
                .expect("read_frame timeout")
                .unwrap()
        }

        async fn req(&mut self, id: &str, method: &str, params: Value) -> Value {
            self.send(&SidecarFrame {
                id: Some(id.to_string()),
                method: Some(method.to_string()),
                params: Some(params),
                ..host_frame("req")
            })
            .await;
            loop {
                let frame = self.read().await;
                if frame.kind == "res" && frame.id.as_deref() == Some(id) {
                    assert!(frame.ok.unwrap_or(false));
                    return frame.result.unwrap_or(Value::Null);
                }
                if frame.kind == "evt" {
                    self.buffered_events.push_back(frame);
                }
            }
        }
    }

    fn temp_dirs(name: &str) -> (PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!(
            "miyo-kafka-runtime-test-{name}-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4().simple()
        ));
        let plugin = base.join("plugin");
        let data = base.join("data");
        std::fs::create_dir_all(&plugin).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        (plugin, data)
    }

    async fn start_with_options(options: ServerOptions) -> TestClient {
        let (mut client_writer, server_reader) = duplex(1 << 20);
        let (server_writer, mut client_reader) = duplex(1 << 20);
        tokio::spawn(async move {
            let _ = serve_with_options(server_reader, server_writer, options).await;
        });
        write_frame(
            &mut client_writer,
            &SidecarFrame {
                params: Some(json!({
                    "token": "test-token",
                    "protocol": 1,
                })),
                ..host_frame("hello")
            },
        )
        .await
        .unwrap();
        let ack = read_frame(&mut client_reader).await.unwrap();
        assert_eq!(ack.kind, "hello_ack");
        let params = ack.params.unwrap();
        assert_eq!(params["token"], "test-token");
        assert_eq!(params["protocol"], 1);
        TestClient {
            to_server: client_writer,
            from_server: client_reader,
            buffered_events: VecDeque::new(),
        }
    }

    async fn start(mode: BackendMode) -> TestClient {
        let (plugin, data) = temp_dirs(mode.as_str());
        start_with_options(ServerOptions {
            mode,
            plugin_data_dir: plugin,
            data_dir: Some(data),
        })
        .await
    }

    async fn wait_event(client: &mut TestClient, event: &str) -> Value {
        if let Some(pos) = client
            .buffered_events
            .iter()
            .position(|frame| frame.event.as_deref() == Some(event))
        {
            let frame = client.buffered_events.remove(pos).unwrap();
            return frame.payload.unwrap_or(Value::Null);
        }
        loop {
            let frame = client.read().await;
            if frame.kind == "evt" && frame.event.as_deref() == Some(event) {
                return frame.payload.unwrap_or(Value::Null);
            }
            if frame.kind == "evt" {
                client.buffered_events.push_back(frame);
            }
        }
    }

    #[test]
    fn operation_timeouts_are_bounded() {
        for op in Operation::ALL {
            let t = op.timeout();
            assert!(t >= Duration::from_secs(5));
            assert!(t <= Duration::from_secs(25));
        }
    }

    #[tokio::test]
    async fn run_operation_maps_elapsed_to_request_timeout() {
        let result = run_operation(Duration::from_millis(5), "slow", async {
            tokio::time::sleep(Duration::from_millis(50)).await;
            Ok(Value::Null)
        })
        .await;
        let err = result.unwrap_err();
        assert_eq!(err.code, ErrorCode::RequestTimeout);
        assert!(err.retryable);
    }

    #[tokio::test]
    async fn health_is_real_and_other_ops_report_not_implemented() {
        let mut client = start(BackendMode::Unavailable).await;
        let health = client.req("h-1", "health", json!({})).await;
        assert!(health["success"].as_bool().unwrap());
        let data = &health["data"];
        assert_eq!(data["status"], "ok");
        assert_eq!(data["protocol_version"], 1);
        assert_eq!(data["backend"], "unavailable");
        assert_eq!(data["real_kafka"], false);
        assert_eq!(data["simulated"], false);

        let connect = client
            .req(
                "c-1",
                "connect",
                json!({
                    "name": "local",
                    "bootstrap_servers": "127.0.0.1:9092"
                }),
            )
            .await;
        assert!(!connect["success"].as_bool().unwrap());
        assert_eq!(connect["error"]["code"], "NOT_IMPLEMENTED");

        let unknown = client.req("u-1", "nope", json!({})).await;
        assert_eq!(unknown["error"]["code"], "METHOD_NOT_FOUND");

        let bad = client.req("b-1", "connect", json!({})).await;
        assert_eq!(bad["error"]["code"], "INVALID_REQUEST");

        // 响应 ID 原样回显，业务错误不依赖传输层 ok=false。
        client
            .send(&SidecarFrame {
                id: Some("p-1".to_string()),
                ..host_frame("ping")
            })
            .await;
        let pong = client.read().await;
        assert_eq!(pong.kind, "pong");
        assert_eq!(pong.id.as_deref(), Some("p-1"));
    }

    #[tokio::test]
    async fn simulated_long_task_emits_events_and_cancels() {
        let mut client = start(BackendMode::Simulated).await;
        let connected = client
            .req(
                "c-1",
                "connect",
                json!({
                    "name": "sim",
                    "bootstrap_servers": "127.0.0.1:9092",
                    "security_protocol": "SASL_SSL",
                    "username": "user",
                    "password": "s3cret-never-logged"
                }),
            )
            .await;
        assert!(connected["success"].as_bool().unwrap());
        let conn_id = connected["data"]["connection_id"]
            .as_str()
            .unwrap()
            .to_string();
        assert_eq!(connected["data"]["simulated"], true);
        assert!(connected["data"].get("password").is_none());

        let started = client
            .req(
                "s-1",
                "consume_start",
                json!({
                    "connection_id": conn_id,
                    "topics": ["sim-topic"],
                    "poll_interval_ms": 20
                }),
            )
            .await;
        assert!(started["success"].as_bool().unwrap());
        let task_id = started["data"]["task_id"].as_str().unwrap().to_string();

        let batch = wait_event(&mut client, "consume.batch").await;
        assert_eq!(batch["task_id"], task_id);
        assert_eq!(batch["simulated"], true);
        assert_eq!(batch["messages"][0]["value"], "simulated-message-1");

        // 长任务运行期间 ping 仍立即得到 pong（读循环不被阻塞）。
        client
            .send(&SidecarFrame {
                id: Some("p-2".to_string()),
                ..host_frame("ping")
            })
            .await;
        loop {
            let frame = client.read().await;
            if frame.kind == "pong" && frame.id.as_deref() == Some("p-2") {
                break;
            }
            if frame.kind == "evt" {
                client.buffered_events.push_back(frame);
            }
        }

        let cancel = client
            .req("x-1", "task_cancel", json!({ "task_id": task_id }))
            .await;
        assert!(cancel["success"].as_bool().unwrap());
        assert_eq!(cancel["data"]["cancelled"], true);
        let cancelled = wait_event(&mut client, "task.cancelled").await;
        assert_eq!(cancelled["task_id"], task_id);

        let health = client.req("h-2", "health", json!({})).await;
        assert_eq!(health["data"]["active_tasks"], 0);

        let again = client
            .req("x-2", "consume_stop", json!({ "task_id": task_id }))
            .await;
        assert_eq!(again["error"]["code"], "TASK_NOT_FOUND");

        let disconnected = client
            .req("d-1", "disconnect", json!({ "connection_id": conn_id }))
            .await;
        assert!(disconnected["success"].as_bool().unwrap());
        assert_eq!(disconnected["data"]["disconnected"], true);
    }

    #[tokio::test]
    async fn disconnect_cancels_connection_tasks() {
        let mut client = start(BackendMode::Simulated).await;
        let connected = client
            .req(
                "c-2",
                "connect",
                json!({ "name": "sim", "bootstrap_servers": "127.0.0.1:9092" }),
            )
            .await;
        let conn_id = connected["data"]["connection_id"]
            .as_str()
            .unwrap()
            .to_string();
        let started = client
            .req(
                "s-2",
                "consume_start",
                json!({
                    "connection_id": conn_id,
                    "topics": ["sim-topic"],
                    "poll_interval_ms": 20
                }),
            )
            .await;
        let task_id = started["data"]["task_id"].as_str().unwrap().to_string();
        let _ = wait_event(&mut client, "task.started").await;

        let disconnected = client
            .req("d-2", "disconnect", json!({ "connection_id": conn_id }))
            .await;
        assert_eq!(disconnected["data"]["cancelled_tasks"], 1);
        let cancelled = wait_event(&mut client, "task.cancelled").await;
        assert_eq!(cancelled["task_id"], task_id);
        let health = client.req("h-3", "health", json!({})).await;
        assert_eq!(health["data"]["active_tasks"], 0);
    }

    #[tokio::test]
    async fn topic_admin_is_not_exposed_by_simulated_backend() {
        let mut client = start(BackendMode::Simulated).await;
        let connected = client
            .req(
                "c-1",
                "connect",
                json!({ "name": "sim", "bootstrap_servers": "sim:9092" }),
            )
            .await;
        assert_eq!(connected["success"], true);
        let connection_id = connected["data"]["connection_id"].as_str().unwrap();

        // 模拟后端不提供 Topic 假数据；Topic Admin 只走真实 Kafka。
        let list = client
            .req(
                "t-1",
                "topic_list",
                json!({ "connection_id": connection_id }),
            )
            .await;
        assert_eq!(list["success"], false);
        assert_eq!(list["error"]["code"], "NOT_IMPLEMENTED");

        let detail = client
            .req(
                "t-2",
                "topic_detail",
                json!({ "connection_id": connection_id, "topic": "simulated-topic" }),
            )
            .await;
        assert_eq!(detail["success"], false);
        assert_eq!(detail["error"]["code"], "NOT_IMPLEMENTED");

        let create = client
            .req(
                "t-3",
                "topic_create",
                json!({
                    "connection_id": connection_id,
                    "name": "x",
                    "partitions": 1,
                    "replication_factor": 1,
                    "confirm": true
                }),
            )
            .await;
        assert_eq!(create["success"], false);
        assert_eq!(create["error"]["code"], "NOT_IMPLEMENTED");

        let produced = client
            .req(
                "p-1",
                "produce",
                json!({
                    "connection_id": connection_id,
                    "topic": "x",
                    "value": "{}",
                    "value_format": "json",
                    "headers": [],
                    "timeout_ms": 5000
                }),
            )
            .await;
        assert_eq!(produced["success"], false);
        assert_eq!(produced["error"]["code"], "NOT_IMPLEMENTED");

        // 模拟后端也不提供 Consumer Group 假数据。
        let groups = client
            .req(
                "g-1",
                "consumer_group_list",
                json!({ "connection_id": connection_id }),
            )
            .await;
        assert_eq!(groups["success"], false);
        assert_eq!(groups["error"]["code"], "NOT_IMPLEMENTED");

        let group_detail = client
            .req(
                "g-2",
                "consumer_group_detail",
                json!({ "connection_id": connection_id, "group_id": "simulated-group" }),
            )
            .await;
        assert_eq!(group_detail["success"], false);
        assert_eq!(group_detail["error"]["code"], "NOT_IMPLEMENTED");

        let topic_consumers = client
            .req(
                "tc-1",
                "topic_consumers",
                json!({ "connection_id": connection_id, "topic": "x" }),
            )
            .await;
        assert_eq!(topic_consumers["success"], false);
        assert_eq!(topic_consumers["error"]["code"], "NOT_IMPLEMENTED");

        let message_search = client
            .req(
                "ms-1",
                "topic_message_search",
                json!({ "connection_id": connection_id, "topic": "x" }),
            )
            .await;
        assert_eq!(message_search["success"], false);
        assert_eq!(message_search["error"]["code"], "NOT_IMPLEMENTED");

        let message_consumers = client
            .req(
                "mc-1",
                "message_consumers",
                json!({
                    "connection_id": connection_id,
                    "topic": "x",
                    "partition": 0,
                    "offset": 0
                }),
            )
            .await;
        assert_eq!(message_consumers["success"], false);
        assert_eq!(message_consumers["error"]["code"], "NOT_IMPLEMENTED");

        // Dashboard 健康聚合同样只走真实 Kafka，模拟后端不提供假健康数据。
        let cluster_health = client
            .req(
                "ch-1",
                "cluster_health",
                json!({ "connection_id": connection_id }),
            )
            .await;
        assert_eq!(cluster_health["success"], false);
        assert_eq!(cluster_health["error"]["code"], "NOT_IMPLEMENTED");

        let group_overview = client
            .req(
                "go-1",
                "consumer_group_overview",
                json!({ "connection_id": connection_id }),
            )
            .await;
        assert_eq!(group_overview["success"], false);
        assert_eq!(group_overview["error"]["code"], "NOT_IMPLEMENTED");
    }

    #[tokio::test]
    async fn connection_config_crud_and_delete_guard() {
        let mut client = start(BackendMode::Simulated).await;
        let saved = client
            .req(
                "s-1",
                "connection_config_save",
                json!({
                    "config": {
                        "name": "local",
                        "bootstrap_servers": "127.0.0.1:9092",
                        "security_protocol": "SASL_PLAINTEXT",
                        "sasl_mechanism": "SCRAM-SHA-256",
                        "username": "alice",
                        "password": "never-print-me",
                        "timeout_ms": 5000
                    }
                }),
            )
            .await;
        assert!(saved["success"].as_bool().unwrap(), "{saved}");
        let saved_id = saved["data"]["config"]["connection_id"]
            .as_str()
            .unwrap()
            .to_string();
        assert_eq!(saved["data"]["config"]["has_password"], true);
        assert_eq!(saved["data"]["config"]["is_default"], true);
        assert!(saved["data"]["config"].get("password").is_none());

        let list = client.req("l-1", "connection_config_list", json!({})).await;
        assert_eq!(list["data"]["connections"].as_array().unwrap().len(), 1);
        assert_eq!(list["data"]["default_connection_id"], saved_id);

        let copy = client
            .req(
                "cp-1",
                "connection_config_duplicate",
                json!({ "connection_id": saved_id, "name": "local-copy" }),
            )
            .await;
        assert!(copy["success"].as_bool().unwrap());
        assert_eq!(copy["data"]["name"], "local-copy");
        assert_eq!(copy["data"]["has_password"], true);
        let copy_id = copy["data"]["connection_id"].as_str().unwrap().to_string();
        assert_ne!(copy_id, saved_id);

        let defaulted = client
            .req(
                "sd-1",
                "connection_config_set_default",
                json!({ "connection_id": copy_id }),
            )
            .await;
        assert_eq!(defaulted["data"]["default_connection_id"], copy_id);

        // 用已保存配置连接（simulated），启动 Consumer 后删除必须二次确认。
        let connected = client
            .req("c-3", "connect", json!({ "connection_id": saved_id }))
            .await;
        assert!(connected["success"].as_bool().unwrap(), "{connected}");
        assert_eq!(connected["data"]["simulated"], true);
        let started = client
            .req(
                "s-2",
                "consume_start",
                json!({
                    "connection_id": saved_id,
                    "topics": ["sim-topic"],
                    "poll_interval_ms": 50
                }),
            )
            .await;
        assert!(started["success"].as_bool().unwrap());

        let refused = client
            .req(
                "d-1",
                "connection_config_delete",
                json!({ "connection_id": saved_id }),
            )
            .await;
        assert!(!refused["success"].as_bool().unwrap());
        assert_eq!(refused["error"]["code"], "CONNECTION_IN_USE");
        assert_eq!(refused["error"]["details"]["active_consumers"], 1);

        let deleted = client
            .req(
                "d-2",
                "connection_config_delete",
                json!({ "connection_id": saved_id, "force": true }),
            )
            .await;
        assert!(deleted["success"].as_bool().unwrap(), "{deleted}");
        assert_eq!(deleted["data"]["deleted"], true);
        assert_eq!(deleted["data"]["cancelled_tasks"], 1);
        let health = client.req("h-4", "health", json!({})).await;
        assert_eq!(health["data"]["active_tasks"], 0);
        assert_eq!(health["data"]["connections"], 0);

        // 编辑运行中的配置会释放旧实例并提示重连。
        let edit = client
            .req(
                "e-1",
                "connection_config_save",
                json!({
                    "connection_id": copy_id,
                    "config": {
                        "name": "local-copy-edited",
                        "bootstrap_servers": "127.0.0.1:9092",
                        "security_protocol": "SASL_PLAINTEXT",
                        "sasl_mechanism": "SCRAM-SHA-256",
                        "username": "alice",
                        "timeout_ms": 5000
                    }
                }),
            )
            .await;
        assert!(edit["success"].as_bool().unwrap(), "{edit}");
        assert_eq!(edit["data"]["config"]["has_password"], true);
        let again = client.req("l-2", "connection_config_list", json!({})).await;
        let connections = again["data"]["connections"].as_array().unwrap();
        assert_eq!(connections.len(), 1);
        assert_eq!(connections[0]["name"], "local-copy-edited");
    }
}
