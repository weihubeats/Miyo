//! 真实 Kafka 连接建立、元数据与 Topic Admin 操作（rdkafka）。
//!
//! 元数据 / 建连调用是阻塞的，必须放在 `tokio::task::spawn_blocking` 中执行；
//! AdminClient 的异步请求由 librdkafka 轮询线程驱动，可直接 await。
//! 凭据只进入 librdkafka 配置，不进入错误信息 / 日志 / 响应结构。

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rdkafka::admin::{
    AdminClient, AdminOptions, AlterConfig, ConfigSource, NewPartitions, NewTopic,
    OwnedResourceSpecifier, ResourceSpecifier, TopicReplication, TopicResult,
};
use rdkafka::client::{Client as KafkaClient, DefaultClientContext};
use rdkafka::config::{ClientConfig, FromClientConfig};
use rdkafka::consumer::{BaseConsumer, Consumer, DefaultConsumerContext, StreamConsumer};
use rdkafka::error::KafkaError;
use rdkafka::message::{BorrowedMessage, Header, Headers, Message, OwnedHeaders, Timestamp};
use rdkafka::metadata::Metadata;
use rdkafka::producer::{FutureProducer, FutureRecord};
use rdkafka::types::RDKafkaErrorCode;
use rdkafka::{Offset, TopicPartitionList};
use serde_json::json;

use crate::config::{
    redact_secrets, ResolvedConfig, SaslMechanism, SecretBundle, SecurityProtocol,
};
use crate::protocol::{
    BrokerHealth, BrokerInfo, ClusterHealthData, ClusterMetadataData, ConnectionTestData,
    ConsumeMessage, ErrorCode, MessageHeader, OperationError, PartitionHealthIssue, PartitionInfo,
    ProduceData, ProduceParams, TopicConfigChange, TopicConfigChangeResult, TopicConfigItem,
    TopicMetadata, TopicSummary,
};

const MAX_ISSUE_PARTITIONS: usize = 50;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

const MAX_PRODUCE_TIMEOUT_MS: u64 = 25_000;

pub(crate) struct KafkaMetadata {
    pub brokers: Vec<BrokerInfo>,
    pub latency_ms: u64,
}

/// 同一条运行连接共享的 AdminClient 与 Producer；断开时一起释放。
pub(crate) struct KafkaClients {
    pub admin: Arc<AdminClient<DefaultClientContext>>,
    pub producer: Arc<FutureProducer<DefaultClientContext>>,
}

pub(crate) struct TopicDetailMetadata {
    pub internal: bool,
    pub brokers: Vec<BrokerInfo>,
    pub partitions: Vec<PartitionInfo>,
}

fn build_client_config(resolved: &ResolvedConfig) -> Result<ClientConfig, OperationError> {
    let stored = &resolved.stored;
    let protocol = SecurityProtocol::parse(&stored.security_protocol)?;
    let timeout_ms = stored.timeout_ms;

    let mut config = ClientConfig::new();
    config
        .set("bootstrap.servers", &stored.bootstrap_servers)
        .set("client.id", format!("miyo-kafka-{}", stored.connection_id))
        .set("security.protocol", protocol.as_str())
        .set("socket.connection.setup.timeout.ms", timeout_ms.to_string())
        .set("socket.timeout.ms", timeout_ms.to_string())
        // 查看不存在 Topic 时不得触发 Broker 自动建 Topic；Admin/只读操作保持无副作用。
        .set("allow.auto.create.topics", "false")
        .set("enable.ssl.certificate.verification", "true");

    if protocol.uses_sasl() {
        let raw_mechanism = stored.sasl_mechanism.as_deref().unwrap_or("");
        let mechanism = SaslMechanism::parse(raw_mechanism)?;
        let username = stored.username.as_deref().unwrap_or("");
        let password = resolved.secrets.password.as_deref().unwrap_or("");
        config
            .set("sasl.mechanism", mechanism.as_str())
            .set("sasl.username", username)
            .set("sasl.password", password);
    }

    if protocol.uses_ssl() {
        if let Some(ca) = stored.ca_cert.as_deref().filter(|v| !v.is_empty()) {
            config.set("ssl.ca.pem", ca);
        }
        if let Some(cert) = stored.client_cert.as_deref().filter(|v| !v.is_empty()) {
            config.set("ssl.certificate.pem", cert);
        }
        if let Some(key) = resolved
            .secrets
            .client_key
            .as_deref()
            .filter(|v| !v.is_empty())
        {
            config.set("ssl.key.pem", key);
        }
    }

    Ok(config)
}

fn create_admin_client(
    config: &ClientConfig,
    secrets: &SecretBundle,
) -> Result<AdminClient<DefaultClientContext>, OperationError> {
    AdminClient::from_config(config)
        .map_err(|err| kafka_error("创建 Kafka Admin 客户端失败", err, secrets))
}

fn build_producer_config(resolved: &ResolvedConfig) -> Result<ClientConfig, OperationError> {
    let mut config = build_client_config(resolved)?;
    // 单条发送由 produce 请求的 timeout_ms 控时（上限 25s）；Producer 内部
    // 超时不得更早切断，否则用户选择 10–25s 时会被连接超时提前终止。
    let delivery_timeout_ms = resolved.stored.timeout_ms.max(MAX_PRODUCE_TIMEOUT_MS);
    config
        .set(
            "client.id",
            format!("miyo-kafka-producer-{}", resolved.stored.connection_id),
        )
        // 等待 Broker 确认（all）；发送结果只在 delivery report 成功后返回。
        .set("acks", "all")
        .set("linger.ms", "0")
        .set("socket.timeout.ms", delivery_timeout_ms.to_string())
        .set("delivery.timeout.ms", delivery_timeout_ms.to_string());
    Ok(config)
}

fn create_producer(
    resolved: &ResolvedConfig,
) -> Result<Arc<FutureProducer<DefaultClientContext>>, OperationError> {
    let config = build_producer_config(resolved)?;
    FutureProducer::from_config(&config)
        .map(Arc::new)
        .map_err(|err| kafka_error("创建 Kafka Producer 失败", err, &resolved.secrets))
}

fn kafka_error(context: &str, err: KafkaError, secrets: &SecretBundle) -> OperationError {
    let reason = redact_secrets(&err.to_string(), secrets);
    OperationError::new(ErrorCode::ConnectionFailed, format!("{context}：{reason}"))
}

fn admin_error(context: &str, err: KafkaError, secrets: &SecretBundle) -> OperationError {
    let reason = redact_secrets(&err.to_string(), secrets);
    OperationError::new(ErrorCode::AdminFailed, format!("{context}：{reason}"))
}

fn fetch_metadata(
    client: &KafkaClient<DefaultClientContext>,
    topic: Option<&str>,
    timeout_ms: u64,
    secrets: &SecretBundle,
) -> Result<(Metadata, u64), OperationError> {
    let started = Instant::now();
    let metadata = client
        .fetch_metadata(topic, Duration::from_millis(timeout_ms))
        .map_err(|err| kafka_error("获取集群元数据失败", err, secrets))?;
    Ok((metadata, started.elapsed().as_millis() as u64))
}

fn convert_brokers(metadata: &Metadata) -> Vec<BrokerInfo> {
    let mut brokers: Vec<BrokerInfo> = metadata
        .brokers()
        .iter()
        .map(|broker| BrokerInfo {
            id: broker.id(),
            host: broker.host().to_string(),
            port: broker.port().clamp(0, u16::MAX as i32) as u16,
            rack: None,
            simulated: false,
        })
        .collect();
    brokers.sort_by_key(|broker| broker.id);
    brokers
}

fn convert_topics(metadata: &Metadata, topics_filter: Option<&[String]>) -> Vec<TopicMetadata> {
    let filter: Option<HashSet<&str>> = topics_filter
        .filter(|topics| !topics.is_empty())
        .map(|topics| topics.iter().map(String::as_str).collect());

    let mut topics: Vec<TopicMetadata> = metadata
        .topics()
        .iter()
        .filter(|topic| {
            filter
                .as_ref()
                .map(|names| names.contains(topic.name()))
                .unwrap_or(true)
        })
        .map(|topic| {
            let replicas = topic
                .partitions()
                .first()
                .map(|partition| partition.replicas().len())
                .unwrap_or(0);
            TopicMetadata {
                name: topic.name().to_string(),
                partitions: topic.partitions().len() as i32,
                replication_factor: replicas as i32,
            }
        })
        .collect();
    topics.sort_by(|a, b| a.name.cmp(&b.name));
    topics
}

/// 建立真实连接并拉取一次元数据，确保网络 / 认证 / TLS 配置可用。
pub(crate) fn open_connection(
    resolved: &ResolvedConfig,
) -> Result<(KafkaClients, KafkaMetadata), OperationError> {
    let config = build_client_config(resolved)?;
    let admin = create_admin_client(&config, &resolved.secrets)?;
    let producer = create_producer(resolved)?;
    let (metadata, latency_ms) = fetch_metadata(
        admin.inner(),
        None,
        resolved.stored.timeout_ms,
        &resolved.secrets,
    )?;
    let brokers = convert_brokers(&metadata);
    if brokers.is_empty() {
        return Err(OperationError::new(
            ErrorCode::ConnectionFailed,
            "Kafka 返回的 Broker 列表为空，无法确认连接成功",
        ));
    }
    Ok((
        KafkaClients {
            admin: Arc::new(admin),
            producer,
        },
        KafkaMetadata {
            brokers,
            latency_ms,
        },
    ))
}

/// 一次性测试连接：建立临时客户端并立即释放，不写入运行时连接表。
pub(crate) fn test_connection(
    resolved: &ResolvedConfig,
    connection_id: Option<String>,
) -> Result<ConnectionTestData, OperationError> {
    let config = build_client_config(resolved)?;
    let admin = create_admin_client(&config, &resolved.secrets)?;
    let started = Instant::now();
    let (metadata, _) = fetch_metadata(
        admin.inner(),
        None,
        resolved.stored.timeout_ms,
        &resolved.secrets,
    )?;
    let latency_ms = started.elapsed().as_millis() as u64;
    let brokers = convert_brokers(&metadata);
    let topics = convert_topics(&metadata, None);
    if brokers.is_empty() {
        return Err(OperationError::new(
            ErrorCode::ConnectionFailed,
            "Kafka 返回的 Broker 列表为空，无法确认连接成功",
        ));
    }
    Ok(ConnectionTestData {
        ok: true,
        connection_id,
        latency_ms,
        brokers,
        topic_count: topics.len(),
        simulated: false,
    })
}

/// 使用已有真实连接拉取最新元数据。
pub(crate) fn cluster_metadata(
    admin: &AdminClient<DefaultClientContext>,
    timeout_ms: u64,
    topics_filter: &[String],
    secrets: &SecretBundle,
) -> Result<ClusterMetadataData, OperationError> {
    let (metadata, _) = fetch_metadata(admin.inner(), None, timeout_ms, secrets)?;
    let brokers = convert_brokers(&metadata);
    let topics = convert_topics(&metadata, Some(topics_filter));
    Ok(ClusterMetadataData {
        cluster_id: None,
        brokers,
        topics,
        simulated: false,
    })
}

/// 单次 Metadata 拉取聚合 Broker / Partition / ISR 健康快照。
///
/// 只基于 Kafka Metadata 事实字段（leader / replicas / isr / error）计算，
/// 不读取 Broker 内部 JMX 指标，也不推断 Metadata 中不存在的 Broker。
pub(crate) fn cluster_health(
    admin: &AdminClient<DefaultClientContext>,
    timeout_ms: u64,
    secrets: &SecretBundle,
) -> Result<ClusterHealthData, OperationError> {
    let (metadata, _) = fetch_metadata(admin.inner(), None, timeout_ms, secrets)?;

    let mut brokers: Vec<BrokerHealth> = metadata
        .brokers()
        .iter()
        .map(|broker| BrokerHealth {
            id: broker.id(),
            host: broker.host().to_string(),
            port: broker.port().clamp(0, u16::MAX as i32) as u16,
            rack: None,
            leader_partitions: 0,
            replica_partitions: 0,
            in_sync_replicas: 0,
        })
        .collect();
    brokers.sort_by_key(|broker| broker.id);
    let broker_index: HashMap<i32, usize> = brokers
        .iter()
        .enumerate()
        .map(|(index, broker)| (broker.id, index))
        .collect();

    let mut topic_count = 0usize;
    let mut internal_topic_count = 0usize;
    let mut partition_count = 0usize;
    let mut healthy_partitions = 0usize;
    let mut offline_partitions = 0usize;
    let mut under_replicated_partitions = 0usize;
    let mut issues: Vec<PartitionHealthIssue> = Vec::new();

    for topic in metadata.topics() {
        topic_count += 1;
        let internal = topic.name().starts_with("__");
        if internal {
            internal_topic_count += 1;
        }
        let topic_error = topic
            .error()
            .map(|err| RDKafkaErrorCode::from(err).to_string());
        for partition in topic.partitions() {
            partition_count += 1;
            let leader = (partition.leader() >= 0).then_some(partition.leader());
            let replicas: Vec<i32> = partition.replicas().to_vec();
            let isr: Vec<i32> = partition.isr().to_vec();
            let partition_error = partition
                .error()
                .map(|err| RDKafkaErrorCode::from(err).to_string());
            let error = partition_error.or_else(|| topic_error.clone());
            let leader_online = leader
                .map(|id| broker_index.contains_key(&id))
                .unwrap_or(false);
            let offline = !leader_online || error.is_some();
            let under_replicated = isr.len() < replicas.len();

            if offline {
                offline_partitions += 1;
            }
            if under_replicated {
                under_replicated_partitions += 1;
            }
            if !offline && !under_replicated {
                healthy_partitions += 1;
            }

            if let Some(leader_id) = leader {
                if let Some(index) = broker_index.get(&leader_id) {
                    brokers[*index].leader_partitions += 1;
                }
            }
            for replica in &replicas {
                if let Some(index) = broker_index.get(replica) {
                    brokers[*index].replica_partitions += 1;
                }
            }
            for member in &isr {
                if let Some(index) = broker_index.get(member) {
                    brokers[*index].in_sync_replicas += 1;
                }
            }

            if offline || under_replicated {
                issues.push(PartitionHealthIssue {
                    topic: topic.name().to_string(),
                    partition: partition.id(),
                    leader,
                    replicas,
                    isr,
                    offline,
                    under_replicated,
                    error,
                });
            }
        }
    }

    issues.sort_by(|a, b| {
        b.offline
            .cmp(&a.offline)
            .then(b.under_replicated.cmp(&a.under_replicated))
            .then(a.topic.cmp(&b.topic))
            .then(a.partition.cmp(&b.partition))
    });
    let issue_partition_count = issues.len();
    let issue_partitions_truncated = issues.len() > MAX_ISSUE_PARTITIONS;
    issues.truncate(MAX_ISSUE_PARTITIONS);

    Ok(ClusterHealthData {
        cluster_id: None,
        brokers,
        topic_count,
        internal_topic_count,
        partition_count,
        healthy_partitions,
        offline_partitions,
        under_replicated_partitions,
        issue_partition_count,
        issue_partitions: issues,
        issue_partitions_truncated,
        simulated: false,
        queried_at_ms: now_ms(),
    })
}

fn topic_not_found(topic: &str) -> OperationError {
    OperationError::new(ErrorCode::TopicNotFound, format!("Topic 不存在：{topic}"))
}

fn topic_error_code(code: RDKafkaErrorCode) -> ErrorCode {
    match code {
        RDKafkaErrorCode::UnknownTopic | RDKafkaErrorCode::UnknownTopicOrPartition => {
            ErrorCode::TopicNotFound
        }
        RDKafkaErrorCode::TopicAlreadyExists => ErrorCode::TopicAlreadyExists,
        RDKafkaErrorCode::TopicAuthorizationFailed
        | RDKafkaErrorCode::ClusterAuthorizationFailed
        | RDKafkaErrorCode::GroupAuthorizationFailed
        | RDKafkaErrorCode::TransactionalIdAuthorizationFailed
        | RDKafkaErrorCode::DelegationTokenAuthorizationFailed => ErrorCode::PermissionDenied,
        RDKafkaErrorCode::InvalidConfig | RDKafkaErrorCode::InvalidRequest => {
            ErrorCode::ConfigValidationFailed
        }
        _ => ErrorCode::AdminFailed,
    }
}

fn topic_code_error(
    action: &str,
    topic: &str,
    code: RDKafkaErrorCode,
    secrets: &SecretBundle,
) -> OperationError {
    let broker_error = redact_secrets(&code.to_string(), secrets);
    let error_code = topic_error_code(code);
    if error_code == ErrorCode::TopicNotFound {
        return topic_not_found(topic);
    }
    OperationError::new(
        error_code,
        format!("{action} Topic「{topic}」失败：{broker_error}"),
    )
    .with_details(json!({ "topic": topic, "broker_error": broker_error }))
}

fn topic_result_ok(
    action: &str,
    topic: &str,
    results: Vec<TopicResult>,
    secrets: &SecretBundle,
) -> Result<String, OperationError> {
    match results.into_iter().next() {
        Some(Ok(name)) => Ok(name),
        Some(Err((name, code))) => Err(topic_code_error(action, &name, code, secrets)),
        None => Err(OperationError::new(
            ErrorCode::AdminFailed,
            format!("{action} Topic「{topic}」失败：Broker 未返回结果"),
        )),
    }
}

pub(crate) fn list_topics_metadata(
    admin: &AdminClient<DefaultClientContext>,
    timeout_ms: u64,
    secrets: &SecretBundle,
) -> Result<Vec<TopicSummary>, OperationError> {
    let (metadata, _) = fetch_metadata(admin.inner(), None, timeout_ms, secrets)?;
    let mut topics: Vec<TopicSummary> = metadata
        .topics()
        .iter()
        .map(|topic| {
            let replication_factor = topic
                .partitions()
                .first()
                .map(|partition| partition.replicas().len() as i32)
                .unwrap_or(0);
            TopicSummary {
                name: topic.name().to_string(),
                partitions: topic.partitions().len() as i32,
                replication_factor,
                internal: topic.name().starts_with("__"),
                error: topic
                    .error()
                    .map(|err| RDKafkaErrorCode::from(err).to_string()),
            }
        })
        .collect();
    topics.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(topics)
}

pub(crate) fn topic_detail_metadata(
    admin: &AdminClient<DefaultClientContext>,
    topic: &str,
    timeout_ms: u64,
    secrets: &SecretBundle,
) -> Result<TopicDetailMetadata, OperationError> {
    let (metadata, _) = fetch_metadata(admin.inner(), Some(topic), timeout_ms, secrets)?;
    let Some(meta_topic) = metadata.topics().iter().find(|t| t.name() == topic) else {
        return Err(topic_not_found(topic));
    };
    if let Some(err) = meta_topic.error() {
        let code = RDKafkaErrorCode::from(err);
        if topic_error_code(code) == ErrorCode::TopicNotFound {
            return Err(topic_not_found(topic));
        }
        return Err(topic_code_error("读取", topic, code, secrets));
    }
    // 注意：librdkafka 0.40 的 rd_kafka_metadata_partition 只暴露
    // id / err / leader / replicas / isrs；Metadata v5+ 协议中的 OfflineReplicas
    // 字段在 librdkafka 解析时被忽略，无法获得真实 offline replica 列表。
    // 因此这里不伪造 offline_replicas，前端只展示并识别真实字段可证明的状态。
    let mut partitions: Vec<PartitionInfo> = meta_topic
        .partitions()
        .iter()
        .map(|partition| PartitionInfo {
            id: partition.id(),
            leader: (partition.leader() >= 0).then_some(partition.leader()),
            replicas: partition.replicas().to_vec(),
            isr: partition.isr().to_vec(),
            error: partition
                .error()
                .map(|err| RDKafkaErrorCode::from(err).to_string()),
        })
        .collect();
    partitions.sort_by_key(|partition| partition.id);
    Ok(TopicDetailMetadata {
        internal: topic.starts_with("__"),
        brokers: convert_brokers(&metadata),
        partitions,
    })
}

async fn describe_topic_configs(
    admin: &AdminClient<DefaultClientContext>,
    topic: &str,
    timeout_ms: u64,
    secrets: &SecretBundle,
) -> Result<Vec<TopicConfigItem>, OperationError> {
    let opts = AdminOptions::new().request_timeout(Some(Duration::from_millis(timeout_ms)));
    let specifiers = [ResourceSpecifier::Topic(topic)];
    let results = admin
        .describe_configs(specifiers.iter(), &opts)
        .await
        .map_err(|err| admin_error("读取 Topic 配置失败", err, secrets))?;
    let Some(result) = results.into_iter().next() else {
        return Err(OperationError::new(
            ErrorCode::AdminFailed,
            format!("读取 Topic「{topic}」配置失败：Broker 未返回结果"),
        ));
    };
    let resource = match result {
        Ok(resource) => resource,
        Err(code) => return Err(topic_code_error("读取配置", topic, code, secrets)),
    };
    let mut configs: Vec<TopicConfigItem> = resource
        .entries
        .into_iter()
        .map(|entry| TopicConfigItem {
            name: entry.name,
            value: if entry.is_sensitive {
                None
            } else {
                entry.value
            },
            source: config_source_str(&entry.source).to_string(),
            is_read_only: entry.is_read_only,
            is_default: entry.is_default,
            is_sensitive: entry.is_sensitive,
        })
        .collect();
    configs.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(configs)
}

pub(crate) async fn topic_configs(
    admin: &AdminClient<DefaultClientContext>,
    topic: &str,
    timeout_ms: u64,
    secrets: &SecretBundle,
) -> Result<Vec<TopicConfigItem>, OperationError> {
    describe_topic_configs(admin, topic, timeout_ms, secrets).await
}

fn config_source_str(source: &ConfigSource) -> &'static str {
    match source {
        ConfigSource::Unknown => "UNKNOWN",
        ConfigSource::DynamicTopic => "DYNAMIC_TOPIC",
        ConfigSource::DynamicBroker => "DYNAMIC_BROKER",
        ConfigSource::DynamicDefaultBroker => "DYNAMIC_DEFAULT_BROKER",
        ConfigSource::StaticBroker => "STATIC_BROKER",
        ConfigSource::Default => "DEFAULT",
    }
}

fn admin_option_timeout(timeout_ms: u64, operation: bool) -> AdminOptions {
    let mut opts = AdminOptions::new().request_timeout(Some(Duration::from_millis(timeout_ms)));
    if operation {
        opts = opts.operation_timeout(Some(Duration::from_millis(timeout_ms)));
    }
    opts
}

pub(crate) async fn create_topic(
    admin: &AdminClient<DefaultClientContext>,
    name: &str,
    partitions: i32,
    replication_factor: i32,
    configs: &BTreeMap<String, String>,
    timeout_ms: u64,
    secrets: &SecretBundle,
) -> Result<String, OperationError> {
    let mut new_topic = NewTopic::new(
        name,
        partitions,
        TopicReplication::Fixed(replication_factor),
    );
    for (key, value) in configs {
        new_topic = new_topic.set(key.as_str(), value.as_str());
    }
    let opts = admin_option_timeout(timeout_ms, true);
    let results = admin
        .create_topics([&new_topic], &opts)
        .await
        .map_err(|err| admin_error("创建 Topic 失败", err, secrets))?;
    topic_result_ok("创建", name, results, secrets)
}

pub(crate) struct TopicConfigUpdateOutcome {
    pub applied: Vec<String>,
    pub status: String,
    pub verified: bool,
    pub results: Vec<TopicConfigChangeResult>,
}

fn classify_config_error_code(code: RDKafkaErrorCode) -> Option<&'static str> {
    match code {
        RDKafkaErrorCode::TopicAuthorizationFailed
        | RDKafkaErrorCode::ClusterAuthorizationFailed
        | RDKafkaErrorCode::GroupAuthorizationFailed
        | RDKafkaErrorCode::TransactionalIdAuthorizationFailed
        | RDKafkaErrorCode::DelegationTokenAuthorizationFailed => Some("permission_denied"),
        RDKafkaErrorCode::InvalidConfig | RDKafkaErrorCode::InvalidRequest => {
            Some("validation_failed")
        }
        _ => None,
    }
}

fn config_change_matches(change: &TopicConfigChange, entry: &TopicConfigItem) -> bool {
    if entry.name != change.name.trim() {
        return false;
    }
    match change.value.as_deref() {
        None | Some("") => entry.source != "DYNAMIC_TOPIC",
        Some(expected) => {
            entry.source == "DYNAMIC_TOPIC"
                && !entry.is_sensitive
                && entry.value.as_deref() == Some(expected)
        }
    }
}

fn config_change_result(
    change: &TopicConfigChange,
    before: Option<&TopicConfigItem>,
    after: Option<&TopicConfigItem>,
    readback_ok: bool,
) -> TopicConfigChangeResult {
    let name = change.name.trim().to_string();
    let is_sensitive = before.is_some_and(|entry| entry.is_sensitive)
        || after.is_some_and(|entry| entry.is_sensitive);
    let before_value = before
        .filter(|entry| !entry.is_sensitive)
        .and_then(|entry| entry.value.clone());
    let after_value = after
        .filter(|entry| !entry.is_sensitive)
        .and_then(|entry| entry.value.clone());
    let after_source = after.map(|entry| entry.source.clone());
    let is_reset = matches!(change.value.as_deref(), None | Some(""));
    let matched = after.is_some_and(|entry| config_change_matches(change, entry));
    let message = if matched {
        None
    } else if !readback_ok || after.is_none() {
        Some("写入请求已结束，但重新读取 Broker 配置失败，无法确认该项是否生效".to_string())
    } else if is_reset {
        Some("Broker 读回仍为 Topic 动态覆盖，恢复默认未生效".to_string())
    } else if is_sensitive {
        Some("敏感配置值不可读，无法通过读回校验确认生效".to_string())
    } else if let Some(entry) = after {
        if entry.source != "DYNAMIC_TOPIC" {
            Some(format!(
                "Broker 读回来源为 {}，未生效为 Topic 动态覆盖",
                entry.source
            ))
        } else {
            Some(format!(
                "Broker 读回值与提交值不一致（当前：{}）",
                entry.value.as_deref().unwrap_or("—")
            ))
        }
    } else {
        None
    };
    TopicConfigChangeResult {
        name,
        status: if matched { "applied" } else { "failed" }.to_string(),
        message,
        before: before_value,
        after: after_value,
        after_source,
        verified: matched,
        is_sensitive,
    }
}

fn summarize_update_status(results: &[TopicConfigChangeResult]) -> &'static str {
    if results.is_empty() {
        return "failed";
    }
    let applied = results
        .iter()
        .filter(|result| result.status == "applied")
        .count();
    if applied == results.len() {
        return "success";
    }
    if applied > 0 {
        return "partial_failed";
    }
    if results
        .iter()
        .all(|result| result.status == "validation_failed")
    {
        return "validation_failed";
    }
    if results
        .iter()
        .all(|result| result.status == "permission_denied")
    {
        return "permission_denied";
    }
    "failed"
}

pub(crate) async fn alter_topic_configs(
    admin: &AdminClient<DefaultClientContext>,
    topic: &str,
    changes: &[TopicConfigChange],
    timeout_ms: u64,
    secrets: &SecretBundle,
) -> Result<TopicConfigUpdateOutcome, OperationError> {
    if changes.is_empty() {
        return Err(OperationError::new(
            ErrorCode::InvalidRequest,
            "至少提交一个配置变更",
        ));
    }
    let current = describe_topic_configs(admin, topic, timeout_ms, secrets).await?;
    let current_by_name: HashMap<String, TopicConfigItem> = current
        .iter()
        .cloned()
        .map(|entry| (entry.name.clone(), entry))
        .collect();
    // Kafka 旧版 AlterConfigs 是整资源替换：必须携带当前所有动态覆盖项，
    // 只把改动项叠加进去，否则未提交的动态配置会被重置为默认值。
    // 敏感动态配置保持原有后端保护：不读取其值，也不在结果中回显。
    let mut desired: BTreeMap<String, String> = current
        .iter()
        .filter(|entry| {
            entry.source == "DYNAMIC_TOPIC" && !entry.is_read_only && !entry.is_sensitive
        })
        .filter_map(|entry| entry.value.clone().map(|value| (entry.name.clone(), value)))
        .collect();

    let mut seen = HashSet::new();
    for change in changes {
        let name = change.name.trim();
        if name.is_empty() {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                "配置项名称不能为空",
            ));
        }
        if !seen.insert(name.to_string()) {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                format!("配置项重复：{name}"),
            ));
        }
        match change.value.as_deref() {
            None | Some("") => {
                desired.remove(name);
            }
            Some(value) => {
                desired.insert(name.to_string(), value.to_string());
            }
        }
    }

    let mut alter = AlterConfig::new(ResourceSpecifier::Topic(topic));
    for (key, value) in &desired {
        alter = alter.set(key.as_str(), value.as_str());
    }
    let opts = admin_option_timeout(timeout_ms, false);
    let results = admin
        .alter_configs([&alter], &opts)
        .await
        .map_err(|err| admin_error("修改 Topic 配置失败", err, secrets))?;
    match results.into_iter().next() {
        Some(Ok(_)) => {
            // AlterConfigs 返回成功不代表最终配置已生效：重新 DescribeConfigs
            // 读回 Broker 实际配置，并逐项对比预期（含恢复默认）后再返回结果。
            let deadline = Instant::now() + Duration::from_secs(2);
            let mut latest: Option<Vec<TopicConfigItem>> = None;
            loop {
                if let Ok(readback) =
                    describe_topic_configs(admin, topic, timeout_ms, secrets).await
                {
                    let all_match = changes.iter().all(|change| {
                        readback
                            .iter()
                            .find(|entry| entry.name == change.name.trim())
                            .is_some_and(|entry| config_change_matches(change, entry))
                    });
                    latest = Some(readback);
                    if all_match {
                        break;
                    }
                }
                if Instant::now() >= deadline {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            let readback_ok = latest.is_some();
            let readback = latest.unwrap_or_default();
            let change_results: Vec<TopicConfigChangeResult> = changes
                .iter()
                .map(|change| {
                    let name = change.name.trim();
                    config_change_result(
                        change,
                        current_by_name.get(name),
                        readback.iter().find(|entry| entry.name == name),
                        readback_ok,
                    )
                })
                .collect();
            let applied: Vec<String> = change_results
                .iter()
                .filter(|result| result.status == "applied")
                .map(|result| result.name.clone())
                .collect();
            let status = summarize_update_status(&change_results).to_string();
            let verified = status == "success";
            Ok(TopicConfigUpdateOutcome {
                applied,
                status,
                verified,
                results: change_results,
            })
        }
        Some(Err((specifier, code))) => {
            let topic_name = match specifier {
                OwnedResourceSpecifier::Topic(name) => name,
                _ => topic.to_string(),
            };
            if let Some(kind) = classify_config_error_code(code) {
                let broker_error = redact_secrets(&code.to_string(), secrets);
                let message = format!("修改 Topic「{topic_name}」配置失败：{broker_error}");
                let change_results: Vec<TopicConfigChangeResult> = changes
                    .iter()
                    .map(|change| {
                        let name = change.name.trim().to_string();
                        let before = current_by_name.get(&name);
                        TopicConfigChangeResult {
                            name,
                            status: kind.to_string(),
                            message: Some(message.clone()),
                            before: before
                                .filter(|entry| !entry.is_sensitive)
                                .and_then(|entry| entry.value.clone()),
                            after: None,
                            after_source: None,
                            verified: false,
                            is_sensitive: before.is_some_and(|entry| entry.is_sensitive),
                        }
                    })
                    .collect();
                let status = summarize_update_status(&change_results).to_string();
                return Ok(TopicConfigUpdateOutcome {
                    applied: Vec::new(),
                    status,
                    verified: false,
                    results: change_results,
                });
            }
            Err(topic_code_error("修改配置", &topic_name, code, secrets))
        }
        None => Err(OperationError::new(
            ErrorCode::AdminFailed,
            format!("修改 Topic「{topic}」配置失败：Broker 未返回结果"),
        )),
    }
}

pub(crate) async fn add_topic_partitions(
    admin: &AdminClient<DefaultClientContext>,
    topic: &str,
    new_partition_count: i32,
    timeout_ms: u64,
    secrets: &SecretBundle,
) -> Result<String, OperationError> {
    let partitions = NewPartitions::new(topic, new_partition_count as usize);
    let opts = admin_option_timeout(timeout_ms, true);
    let results = admin
        .create_partitions([&partitions], &opts)
        .await
        .map_err(|err| admin_error("增加 Partition 失败", err, secrets))?;
    topic_result_ok("增加 Partition", topic, results, secrets)
}

pub(crate) async fn delete_topic(
    admin: &AdminClient<DefaultClientContext>,
    topic: &str,
    timeout_ms: u64,
    secrets: &SecretBundle,
) -> Result<String, OperationError> {
    let opts = admin_option_timeout(timeout_ms, true);
    let results = admin
        .delete_topics(&[topic], &opts)
        .await
        .map_err(|err| admin_error("删除 Topic 失败", err, secrets))?;
    topic_result_ok("删除", topic, results, secrets)
}

fn produce_error(err: KafkaError, secrets: &SecretBundle) -> OperationError {
    let reason = redact_secrets(&err.to_string(), secrets);
    let code = match &err {
        KafkaError::MessageProduction(code) => match code {
            RDKafkaErrorCode::UnknownTopic | RDKafkaErrorCode::UnknownTopicOrPartition => {
                ErrorCode::TopicNotFound
            }
            RDKafkaErrorCode::MessageTimedOut => ErrorCode::RequestTimeout,
            _ => ErrorCode::ProduceFailed,
        },
        _ => ErrorCode::ProduceFailed,
    };
    OperationError::new(code, format!("发送消息失败：{reason}"))
        .with_details(json!({ "broker_error": reason }))
}

/// 网络抖动 / Broker 切换产生的可恢复消费错误：任务保持运行、等待
/// librdkafka 自动重连，而不是直接结束调试消费。认证失败、Offset 越界、
/// Topic 不存在等仍需作为错误返回给用户。
pub(crate) fn is_transient_consume_error(err: &KafkaError) -> bool {
    match err {
        KafkaError::MessageConsumption(code) | KafkaError::MessageConsumptionFatal(code) => {
            matches!(
                code,
                RDKafkaErrorCode::AllBrokersDown
                    | RDKafkaErrorCode::BrokerTransportFailure
                    | RDKafkaErrorCode::NetworkException
                    | RDKafkaErrorCode::RequestTimedOut
                    | RDKafkaErrorCode::OperationTimedOut
                    | RDKafkaErrorCode::LeaderNotAvailable
                    | RDKafkaErrorCode::NotLeaderForPartition
                    | RDKafkaErrorCode::Resolve
                    | RDKafkaErrorCode::QueueFull
            )
        }
        _ => false,
    }
}

pub(crate) fn consume_error(
    context: &str,
    err: KafkaError,
    secrets: &SecretBundle,
) -> OperationError {
    let code = match &err {
        KafkaError::MetadataFetch(RDKafkaErrorCode::UnknownTopicOrPartition)
        | KafkaError::MessageConsumption(RDKafkaErrorCode::UnknownTopicOrPartition)
        | KafkaError::MessageConsumptionFatal(RDKafkaErrorCode::UnknownTopicOrPartition) => {
            ErrorCode::TopicNotFound
        }
        _ => ErrorCode::ConsumeFailed,
    };
    let reason = redact_secrets(&err.to_string(), secrets);
    OperationError::new(code, format!("{context}：{reason}"))
}

fn build_consumer_config(
    resolved: &ResolvedConfig,
    group_id: &str,
) -> Result<ClientConfig, OperationError> {
    let mut config = build_client_config(resolved)?;
    config
        // 独立调试消费者：手动 Assign + 独立调试 group.id；不订阅、不参与
        // Rebalance，且关闭自动提交与自动 Offset 存储，不提交任何 Offset。
        .set("group.id", group_id)
        .set("enable.auto.commit", "false")
        .set("enable.auto.offset.store", "false")
        .set("auto.offset.reset", "earliest")
        .set("enable.partition.eof", "false")
        // 限制 librdkafka 预取队列，配合 UI 内存上限避免高速消费堆积过多消息。
        .set("queued.min.messages", "1000")
        .set("fetch.wait.max.ms", "100");
    Ok(config)
}

pub(crate) fn create_stream_consumer(
    resolved: &ResolvedConfig,
    group_id: &str,
) -> Result<StreamConsumer<DefaultConsumerContext>, OperationError> {
    let config = build_consumer_config(resolved, group_id)?;
    StreamConsumer::from_config(&config).map_err(|err| {
        let reason = redact_secrets(&err.to_string(), &resolved.secrets);
        OperationError::new(
            ErrorCode::ConsumeFailed,
            format!("创建 Kafka Consumer 失败：{reason}"),
        )
    })
}

pub(crate) struct ConsumeAssignment {
    /// 用于 assign 以及 pause / resume 的完整分区列表。
    pub tpl: TopicPartitionList,
    pub partitions: Vec<i32>,
    /// 结束时间定位得到的每分区结束 Offset（消费到该 Offset 之前，不含该 Offset）。
    pub end_offsets: HashMap<i32, i64>,
}

fn resolved_timestamp_offsets(
    consumer: &StreamConsumer<DefaultConsumerContext>,
    topic: &str,
    partitions: &[i32],
    timestamp_ms: i64,
    timeout_ms: u64,
    secrets: &SecretBundle,
    context: &str,
) -> Result<TopicPartitionList, OperationError> {
    let mut timestamps = TopicPartitionList::new();
    for partition in partitions {
        timestamps
            .add_partition_offset(topic, *partition, Offset::Offset(timestamp_ms))
            .map_err(|err| consume_error(context, err, secrets))?;
    }
    consumer
        .offsets_for_times(timestamps, Duration::from_millis(timeout_ms))
        .map_err(|err| consume_error(context, err, secrets))
}

/// 手动 Assign 指定 Topic / Partition 的调试消费者，定位到请求的起始 Offset。
///
/// `offset_mode` 支持 earliest / latest / offset / timestamp；timestamp 通过
/// Kafka `offsets_for_times` 解析到真实 Offset；可选 `end_timestamp_ms` 解析出
/// 每分区结束 Offset，消费循环只接受 Offset 小于结束 Offset 的消息。
#[allow(clippy::too_many_arguments)]
pub(crate) fn assign_consumer(
    consumer: &StreamConsumer<DefaultConsumerContext>,
    topic: &str,
    partition: Option<i32>,
    offset_mode: &str,
    start_offset: Option<i64>,
    start_timestamp_ms: Option<i64>,
    end_timestamp_ms: Option<i64>,
    timeout_ms: u64,
    secrets: &SecretBundle,
) -> Result<ConsumeAssignment, OperationError> {
    let metadata = consumer
        .fetch_metadata(Some(topic), Duration::from_millis(timeout_ms))
        .map_err(|err| consume_error("获取 Topic 元数据失败", err, secrets))?;
    let Some(topic_meta) = metadata.topics().iter().find(|item| item.name() == topic) else {
        return Err(OperationError::new(
            ErrorCode::TopicNotFound,
            format!("Topic 不存在：{topic}"),
        ));
    };
    let mut all_partitions: Vec<i32> = topic_meta
        .partitions()
        .iter()
        .map(|item| item.id())
        .collect();
    all_partitions.sort_unstable();
    if all_partitions.is_empty() {
        return Err(OperationError::new(
            ErrorCode::TopicNotFound,
            format!("Topic 没有可用分区：{topic}"),
        ));
    }
    let partitions = if let Some(selected) = partition {
        if selected < 0 || !all_partitions.contains(&selected) {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                format!(
                    "Partition {selected} 不存在；可用 Partition：{}",
                    all_partitions
                        .iter()
                        .map(i32::to_string)
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            ));
        }
        vec![selected]
    } else {
        all_partitions
    };

    let mut tpl = TopicPartitionList::new();
    match offset_mode {
        "earliest" | "latest" => {
            let offset = if offset_mode == "earliest" {
                Offset::Beginning
            } else {
                Offset::End
            };
            for part in &partitions {
                tpl.add_partition_offset(topic, *part, offset)
                    .map_err(|err| consume_error("设置起始 Offset 失败", err, secrets))?;
            }
        }
        "offset" => {
            if partition.is_none() {
                return Err(OperationError::new(
                    ErrorCode::InvalidRequest,
                    "offset 模式必须指定 Partition；指定 Offset 属于单分区语义",
                ));
            }
            let Some(offset) = start_offset.filter(|value| *value >= 0) else {
                return Err(OperationError::new(
                    ErrorCode::InvalidRequest,
                    "offset 模式必须提供 >= 0 的 start_offset",
                ));
            };
            tpl.add_partition_offset(topic, partitions[0], Offset::Offset(offset))
                .map_err(|err| consume_error("设置起始 Offset 失败", err, secrets))?;
        }
        "timestamp" => {
            let Some(timestamp) = start_timestamp_ms.filter(|value| *value > 0) else {
                return Err(OperationError::new(
                    ErrorCode::InvalidRequest,
                    "timestamp 模式必须提供有效的 start_timestamp_ms",
                ));
            };
            let resolved = resolved_timestamp_offsets(
                consumer,
                topic,
                &partitions,
                timestamp,
                timeout_ms,
                secrets,
                "按起始时间定位 Offset 失败",
            )?;
            for element in resolved.elements() {
                let offset = match element.offset() {
                    Offset::Offset(value) if value >= 0 => Offset::Offset(value),
                    Offset::Beginning => Offset::Beginning,
                    // 时间晚于当前最新消息时 Kafka 返回 -1（Offset::End）：从末尾等待新消息。
                    _ => Offset::End,
                };
                tpl.add_partition_offset(topic, element.partition(), offset)
                    .map_err(|err| consume_error("设置时间定位 Offset 失败", err, secrets))?;
            }
        }
        other => {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                format!("不支持的 Offset 定位方式：{other}"),
            ));
        }
    }

    let mut end_offsets = HashMap::new();
    if let Some(end_timestamp) = end_timestamp_ms {
        if end_timestamp <= 0 {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                "end_timestamp_ms 必须为正整数毫秒时间戳",
            ));
        }
        let resolved = resolved_timestamp_offsets(
            consumer,
            topic,
            &partitions,
            end_timestamp,
            timeout_ms,
            secrets,
            "按结束时间定位 Offset 失败",
        )?;
        for element in resolved.elements() {
            let part = element.partition();
            let end_offset = match element.offset() {
                Offset::Offset(value) if value >= 0 => value,
                Offset::Beginning => {
                    consumer
                        .fetch_watermarks(topic, part, Duration::from_millis(timeout_ms))
                        .map_err(|err| consume_error("读取分区 Watermark 失败", err, secrets))?
                        .0
                }
                // -1（无更晚消息）/ End：截止到当前 High Watermark。
                _ => {
                    consumer
                        .fetch_watermarks(topic, part, Duration::from_millis(timeout_ms))
                        .map_err(|err| consume_error("读取分区 Watermark 失败", err, secrets))?
                        .1
                }
            };
            end_offsets.insert(part, end_offset);
        }
    }

    consumer
        .assign(&tpl)
        .map_err(|err| consume_error("分配 Consumer 分区失败", err, secrets))?;

    Ok(ConsumeAssignment {
        tpl,
        partitions,
        end_offsets,
    })
}

pub(crate) fn consume_message(message: &BorrowedMessage<'_>) -> ConsumeMessage {
    let key_bytes = message.key().map(<[u8]>::len).unwrap_or(0);
    let value_bytes = message.payload().map(<[u8]>::len).unwrap_or(0);
    let key = message
        .key()
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned());
    let value = message
        .payload()
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned());
    let headers: Vec<MessageHeader> = message
        .headers()
        .map(|headers| {
            headers
                .iter()
                .map(|header| MessageHeader {
                    key: header.key.to_string(),
                    value: String::from_utf8_lossy(header.value.unwrap_or_default()).into_owned(),
                })
                .collect()
        })
        .unwrap_or_default();
    let header_count = headers.len();
    let header_bytes: usize = headers
        .iter()
        .map(|header| header.key.len() + header.value.len())
        .sum();
    ConsumeMessage {
        topic: message.topic().to_string(),
        partition: message.partition(),
        offset: message.offset(),
        timestamp_ms: timestamp_ms(message.timestamp()),
        key,
        value,
        key_bytes,
        value_bytes,
        message_bytes: key_bytes + value_bytes + header_bytes,
        headers,
        header_count,
    }
}

pub(crate) fn timestamp_ms(timestamp: Timestamp) -> Option<i64> {
    match timestamp {
        Timestamp::NotAvailable => None,
        Timestamp::CreateTime(ms) | Timestamp::LogAppendTime(ms) => Some(ms),
    }
}

/// 使用真实 `FutureProducer` 异步发送并等待 delivery report（ack）。
/// 超时只结束本次请求等待，不阻塞 UI / Sidecar 请求循环；Producer 仍属于运行连接。
pub(crate) async fn produce_message(
    producer: &FutureProducer<DefaultClientContext>,
    params: &ProduceParams,
    timeout_ms: u64,
    secrets: &SecretBundle,
) -> Result<ProduceData, OperationError> {
    let key = params.key.as_deref().filter(|value| !value.is_empty());
    let key_bytes = key.map(str::len).unwrap_or(0);
    let value_bytes = params.value.len();
    let header_bytes: usize = params
        .headers
        .iter()
        .map(|header| header.key.len() + header.value.len())
        .sum();
    let message_bytes = key_bytes + value_bytes + header_bytes;
    let header_count = params.headers.len();

    let mut headers = OwnedHeaders::new_with_capacity(header_count);
    for header in &params.headers {
        headers = headers.insert(Header {
            key: header.key.as_str(),
            value: Some(header.value.as_bytes()),
        });
    }

    let mut record: FutureRecord<'_, str, str> =
        FutureRecord::to(&params.topic).payload(params.value.as_str());
    if let Some(key) = key {
        record = record.key(key);
    }
    if let Some(partition) = params.partition.filter(|partition| *partition >= 0) {
        record = record.partition(partition);
    }
    if header_count > 0 {
        record = record.headers(headers);
    }

    let delivery = tokio::time::timeout(
        Duration::from_millis(timeout_ms),
        producer.send(record, Duration::from_millis(0)),
    )
    .await;

    match delivery {
        Err(_) => Err(OperationError::new(
            ErrorCode::RequestTimeout,
            format!("发送消息超时（{timeout_ms} ms）"),
        )
        .with_details(json!({ "topic": params.topic, "timeout_ms": timeout_ms }))),
        Ok(Ok(delivery)) => Ok(ProduceData {
            topic: params.topic.clone(),
            partition: delivery.partition,
            offset: delivery.offset,
            timestamp_ms: timestamp_ms(delivery.timestamp),
            key: key.map(str::to_string),
            key_bytes,
            value_bytes,
            message_bytes,
            header_count,
            simulated: false,
        }),
        Ok(Err((err, _message))) => Err(produce_error(err, secrets)),
    }
}

pub(crate) struct MessageSearchResult {
    pub messages: Vec<ConsumeMessage>,
    pub scanned: usize,
    pub truncated: bool,
    pub partitions: Vec<i32>,
}

fn message_matches_query(message: &ConsumeMessage, query_lower: &str) -> bool {
    let contains = |value: &str| value.to_lowercase().contains(query_lower);
    if message.key.as_deref().is_some_and(contains)
        || message.value.as_deref().is_some_and(contains)
    {
        return true;
    }
    message
        .headers
        .iter()
        .any(|header| contains(&header.key) || contains(&header.value))
}

/// 在有限窗口内检索 Topic 消息（只读；不加入 Consumer Group、不提交 Offset）。
///
/// Kafka 没有内置 messageId：`message_id` 对 Key、Header、Value 做不区分大小写的
/// 子串匹配。`max_records` 同时限制每分区拉取窗口与返回条数；`timeout_ms` 限制
/// 总扫描时间，超出时返回 `truncated=true`，不会无上限扫描整个 Topic。
#[allow(clippy::too_many_arguments)]
pub(crate) fn search_topic_messages(
    resolved: &ResolvedConfig,
    topic: &str,
    partition: Option<i32>,
    message_id: Option<&str>,
    offset_mode: &str,
    start_offset: Option<i64>,
    max_records: u32,
    timeout_ms: u64,
) -> Result<MessageSearchResult, OperationError> {
    let max_records = max_records.clamp(1, 500) as usize;
    let timeout_ms = timeout_ms.clamp(500, 15_000);
    let group_id = format!(
        "miyo-kafka-lookup-{}",
        timestamp_ms(Timestamp::now()).unwrap_or(0)
    );
    let config = build_consumer_config(resolved, &group_id)?;
    let consumer: BaseConsumer = BaseConsumer::from_config(&config).map_err(|err| {
        let reason = redact_secrets(&err.to_string(), &resolved.secrets);
        OperationError::new(
            ErrorCode::ConsumeFailed,
            format!("创建 Kafka 消息检索 Consumer 失败：{reason}"),
        )
    })?;
    let metadata = consumer
        .fetch_metadata(Some(topic), Duration::from_millis(timeout_ms))
        .map_err(|err| consume_error("获取 Topic 元数据失败", err, &resolved.secrets))?;
    let Some(topic_meta) = metadata.topics().iter().find(|item| item.name() == topic) else {
        return Err(OperationError::new(
            ErrorCode::TopicNotFound,
            format!("Topic 不存在：{topic}"),
        ));
    };
    let mut all_partitions: Vec<i32> = topic_meta
        .partitions()
        .iter()
        .map(|item| item.id())
        .collect();
    all_partitions.sort_unstable();
    if all_partitions.is_empty() {
        return Err(OperationError::new(
            ErrorCode::TopicNotFound,
            format!("Topic 没有可用分区：{topic}"),
        ));
    }
    let partitions = match partition {
        Some(selected) if all_partitions.contains(&selected) => vec![selected],
        Some(selected) => {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                format!("Partition {selected} 不存在"),
            ));
        }
        None => all_partitions,
    };
    let mode = offset_mode.trim();
    if mode == "offset" {
        if partition.is_none() {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                "offset 模式必须指定 Partition",
            ));
        }
        if start_offset.is_none_or(|value| value < 0) {
            return Err(OperationError::new(
                ErrorCode::InvalidRequest,
                "offset 模式必须提供 >= 0 的 start_offset",
            ));
        }
    } else if mode != "latest" && mode != "earliest" {
        return Err(OperationError::new(
            ErrorCode::InvalidRequest,
            format!("不支持的消息定位方式：{mode}"),
        ));
    }

    let mut tpl = TopicPartitionList::new();
    let mut high_by_partition: HashMap<i32, i64> = HashMap::new();
    let mut reached: HashSet<i32> = HashSet::new();
    for p in &partitions {
        let (low, high) = consumer
            .fetch_watermarks(topic, *p, Duration::from_millis(timeout_ms.min(5_000)))
            .map_err(|err| {
                consume_error("读取 Partition Watermark 失败", err, &resolved.secrets)
            })?;
        high_by_partition.insert(*p, high);
        let start = match mode {
            "earliest" => Offset::Beginning,
            "latest" => {
                let start = if high > low {
                    (high - max_records as i64).max(low)
                } else {
                    high
                };
                Offset::Offset(start)
            }
            "offset" => Offset::Offset(start_offset.unwrap_or(0)),
            _ => unreachable!(),
        };
        if mode == "latest" && high <= low {
            reached.insert(*p);
        }
        if mode == "offset" {
            let requested = start_offset.unwrap_or(0);
            if requested < low {
                return Err(OperationError::new(
                    ErrorCode::InvalidRequest,
                    format!(
                        "Partition {p} 的 Offset {requested} 已小于当前最早 Offset {low}（消息可能已被保留策略清理）"
                    ),
                ));
            }
            if requested >= high {
                reached.insert(*p);
            }
        }
        tpl.add_partition_offset(topic, *p, start)
            .map_err(|err| consume_error("设置消息检索起始 Offset 失败", err, &resolved.secrets))?;
    }
    if mode == "earliest" {
        for p in &partitions {
            if high_by_partition.get(p).copied().unwrap_or(0) <= 0 {
                reached.insert(*p);
            }
        }
    }
    consumer
        .assign(&tpl)
        .map_err(|err| consume_error("分配消息检索 Partition 失败", err, &resolved.secrets))?;
    let query = message_id.map(str::trim).filter(|value| !value.is_empty());
    let query_lower = query.map(str::to_lowercase);
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    // latest 先收集各分区最后 N 条，再按时间排序并截取全局最新 N 条，避免
    // 结果取决于各分区消息的返回顺序；其他模式直接以 max_records 为上限。
    let collect_limit = if mode == "latest" {
        max_records.saturating_mul(partitions.len().max(1))
    } else {
        max_records
    };
    let mut messages = Vec::new();
    let mut scanned = 0usize;
    let mut truncated = false;
    let mut idle_polls = 0usize;
    while Instant::now() < deadline {
        if reached.len() >= partitions.len() {
            break;
        }
        match consumer.poll(Duration::from_millis(100)) {
            Some(Ok(message)) => {
                idle_polls = 0;
                scanned += 1;
                let partition = message.partition();
                let offset = message.offset();
                if let Some(high) = high_by_partition.get(&partition).copied() {
                    if offset + 1 >= high {
                        reached.insert(partition);
                    }
                }
                let converted = consume_message(&message);
                let matches = query_lower
                    .as_deref()
                    .is_none_or(|needle| message_matches_query(&converted, needle));
                if matches {
                    if messages.len() >= collect_limit {
                        truncated = true;
                        break;
                    }
                    messages.push(converted);
                }
                if scanned >= max_records.max(1) * 50 {
                    truncated = true;
                    break;
                }
            }
            Some(Err(err)) if is_transient_consume_error(&err) => {
                idle_polls += 1;
                if idle_polls >= 10 {
                    truncated = true;
                    break;
                }
            }
            Some(Err(err)) => {
                return Err(consume_error("读取 Topic 消息失败", err, &resolved.secrets));
            }
            None => {
                idle_polls += 1;
                if idle_polls >= 10 && scanned == 0 {
                    break;
                }
            }
        }
    }
    if Instant::now() >= deadline && reached.len() < partitions.len() {
        truncated = true;
    }
    messages.sort_by(|a, b| {
        b.timestamp_ms
            .unwrap_or(0)
            .cmp(&a.timestamp_ms.unwrap_or(0))
            .then(b.partition.cmp(&a.partition))
            .then(b.offset.cmp(&a.offset))
    });
    if messages.len() > max_records {
        messages.truncate(max_records);
        truncated = true;
    }
    Ok(MessageSearchResult {
        messages,
        scanned,
        truncated,
        partitions,
    })
}

#[cfg(test)]
mod config_update_tests {
    use super::*;

    fn item(name: &str, value: Option<&str>, source: &str, is_sensitive: bool) -> TopicConfigItem {
        TopicConfigItem {
            name: name.to_string(),
            value: value.map(str::to_string),
            source: source.to_string(),
            is_read_only: false,
            is_default: source == "DEFAULT",
            is_sensitive,
        }
    }

    #[test]
    fn classify_permission_and_validation_errors() {
        assert_eq!(
            classify_config_error_code(RDKafkaErrorCode::TopicAuthorizationFailed),
            Some("permission_denied")
        );
        assert_eq!(
            classify_config_error_code(RDKafkaErrorCode::ClusterAuthorizationFailed),
            Some("permission_denied")
        );
        assert_eq!(
            classify_config_error_code(RDKafkaErrorCode::InvalidConfig),
            Some("validation_failed")
        );
        assert_eq!(
            classify_config_error_code(RDKafkaErrorCode::InvalidRequest),
            Some("validation_failed")
        );
        assert_eq!(
            classify_config_error_code(RDKafkaErrorCode::UnknownTopic),
            None
        );
    }

    #[test]
    fn verify_set_and_reset_from_readback() {
        let set = TopicConfigChange {
            name: "retention.ms".to_string(),
            value: Some("300000".to_string()),
        };
        assert!(config_change_matches(
            &set,
            &item("retention.ms", Some("300000"), "DYNAMIC_TOPIC", false)
        ));
        assert!(!config_change_matches(
            &set,
            &item("retention.ms", Some("300000"), "DEFAULT", false)
        ));
        assert!(!config_change_matches(
            &set,
            &item("retention.ms", Some("600000"), "DYNAMIC_TOPIC", false)
        ));

        let reset = TopicConfigChange {
            name: "cleanup.policy".to_string(),
            value: None,
        };
        assert!(config_change_matches(
            &reset,
            &item("cleanup.policy", Some("delete"), "DEFAULT", false)
        ));
        assert!(!config_change_matches(
            &reset,
            &item("cleanup.policy", Some("compact"), "DYNAMIC_TOPIC", false)
        ));
    }

    #[test]
    fn readback_result_redacts_sensitive_values() {
        let change = TopicConfigChange {
            name: "sensitive.config".to_string(),
            value: Some("secret-new".to_string()),
        };
        let before = item("sensitive.config", None, "DYNAMIC_TOPIC", true);
        let after = item("sensitive.config", None, "DYNAMIC_TOPIC", true);
        let result = config_change_result(&change, Some(&before), Some(&after), true);
        assert_eq!(result.status, "failed");
        assert!(result.is_sensitive);
        assert_eq!(result.before, None);
        assert_eq!(result.after, None);
        assert!(result
            .message
            .as_deref()
            .unwrap_or("")
            .contains("敏感配置值不可读"));
    }

    #[test]
    fn summarize_success_partial_and_rejections() {
        let applied = TopicConfigChangeResult {
            name: "a".to_string(),
            status: "applied".to_string(),
            message: None,
            before: None,
            after: Some("1".to_string()),
            after_source: Some("DYNAMIC_TOPIC".to_string()),
            verified: true,
            is_sensitive: false,
        };
        let failed = TopicConfigChangeResult {
            name: "b".to_string(),
            status: "failed".to_string(),
            message: Some("未生效".to_string()),
            before: None,
            after: None,
            after_source: None,
            verified: false,
            is_sensitive: false,
        };
        assert_eq!(
            summarize_update_status(std::slice::from_ref(&applied)),
            "success"
        );
        assert_eq!(
            summarize_update_status(&[applied, failed]),
            "partial_failed"
        );
        let validation = TopicConfigChangeResult {
            name: "c".to_string(),
            status: "validation_failed".to_string(),
            message: Some("Invalid config".to_string()),
            before: None,
            after: None,
            after_source: None,
            verified: false,
            is_sensitive: false,
        };
        assert_eq!(
            summarize_update_status(std::slice::from_ref(&validation)),
            "validation_failed"
        );
        let permission = TopicConfigChangeResult {
            status: "permission_denied".to_string(),
            ..validation
        };
        assert_eq!(summarize_update_status(&[permission]), "permission_denied");
    }
}
