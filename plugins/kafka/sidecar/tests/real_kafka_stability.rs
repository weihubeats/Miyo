//! Task 9 稳定性验收：断连恢复、长任务 / 大消息 / 批量消息、并发连接隔离、
//! 认证与 TLS 失败清理、协议边界与资源释放。
//!
//! 需要真实 Kafka 的用例在未设置对应环境变量时跳过；完整命令见
//! `plugins/kafka/README.md` 的「测试」节与 Task 9 报告。

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use miyo_sidecar::{
    RestartPolicy, SidecarPluginEvent, SidecarSink, SidecarSpec, Supervisor, SupervisorTiming,
};
use serde_json::{json, Value};
use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::broadcast;

const PLUGIN: &str = "com.miyo.kafka";

fn binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_kafka-sidecar"))
}

#[derive(Default)]
struct RecordingSink {
    logs: Mutex<Vec<(String, String)>>,
}

impl SidecarSink for RecordingSink {
    fn log(&self, _plugin_id: &str, level: &str, message: &str) {
        self.logs
            .lock()
            .unwrap()
            .push((level.to_string(), message.to_string()));
    }

    fn event(&self, _plugin_id: &str, _event: &str, _payload: Value) {}
}

fn fast_supervisor(sink: Arc<RecordingSink>) -> Arc<Supervisor> {
    Arc::new(Supervisor::with_timing(
        sink,
        SupervisorTiming {
            heartbeat_interval: Duration::from_millis(500),
            heartbeat_timeout: Duration::from_secs(2),
            handshake_timeout: Duration::from_secs(5),
            restart_backoff_base: Duration::from_millis(200),
        },
    ))
}

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_env(backend: Option<&str>) -> Vec<(String, String)> {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let base = std::env::temp_dir().join(format!(
        "miyo-kafka-stability-e2e-{}-{}-{}",
        std::process::id(),
        n,
        uuid::Uuid::new_v4().simple()
    ));
    let data = base.join("data");
    let plugin = base.join("plugin");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&plugin).unwrap();
    let mut env = vec![
        // 强制 trace 级日志：验证 stdout 仍只有协议帧（日志全部走 stderr）。
        ("RUST_LOG".to_string(), "trace".to_string()),
        (
            "MIYO_DATA_DIR".to_string(),
            data.to_string_lossy().into_owned(),
        ),
        (
            "MIYO_PLUGIN_DATA_DIR".to_string(),
            plugin.to_string_lossy().into_owned(),
        ),
    ];
    if let Some(backend) = backend {
        env.push((
            miyo_kafka_sidecar::BACKEND_ENV.to_string(),
            backend.to_string(),
        ));
    }
    env
}

async fn start_supervisor(env: Vec<(String, String)>) -> (Arc<Supervisor>, Arc<RecordingSink>) {
    let sink = Arc::new(RecordingSink::default());
    let sup = fast_supervisor(Arc::clone(&sink));
    sup.start(SidecarSpec {
        plugin_id: PLUGIN.into(),
        executable: binary(),
        args: vec![],
        working_dir: None,
        max_memory_mb: Some(256),
        restart_policy: RestartPolicy::OnCrash,
        extra_env: env,
    })
    .await
    .unwrap();
    (sup, sink)
}

async fn call(sup: &Arc<Supervisor>, method: &str, params: Value) -> Value {
    sup.request(PLUGIN, method, params, Duration::from_secs(30))
        .await
        .unwrap_or_else(|err| panic!("{method} transport failed: {err}"))
}

fn assert_ok<'a>(value: &'a Value, context: &str) -> &'a Value {
    assert_eq!(
        value["success"], true,
        "{context} failed: {}",
        value["error"]
    );
    &value["data"]
}

fn assert_error(value: &Value, context: &str, code: &str) {
    assert_eq!(
        value["success"], false,
        "{context} unexpectedly succeeded: {value}"
    );
    assert_eq!(
        value["error"]["code"], code,
        "{context} returned wrong error: {}",
        value["error"]
    );
    assert!(!value["error"]["message"].as_str().unwrap_or("").is_empty());
}

async fn save_config(sup: &Arc<Supervisor>, config: Value) -> String {
    let saved = call(sup, "connection_config_save", json!({ "config": config })).await;
    let saved = assert_ok(&saved, "save connection config");
    saved["config"]["connection_id"]
        .as_str()
        .unwrap()
        .to_string()
}

async fn connect(sup: &Arc<Supervisor>, connection_id: &str) -> Value {
    let connected = call(sup, "connect", json!({ "connection_id": connection_id })).await;
    assert_ok(&connected, "connect").clone()
}

async fn connect_plain(sup: &Arc<Supervisor>, bootstrap: String, name: &str) -> String {
    let id = save_config(
        sup,
        json!({
            "name": name,
            "bootstrap_servers": bootstrap,
            "security_protocol": "PLAINTEXT",
            "timeout_ms": 8000
        }),
    )
    .await;
    connect(sup, &id).await;
    id
}

async fn create_topic(sup: &Arc<Supervisor>, connection_id: &str, topic: &str, partitions: i64) {
    let created = call(
        sup,
        "topic_create",
        json!({
            "connection_id": connection_id,
            "name": topic,
            "partitions": partitions,
            "replication_factor": 1,
            "confirm": true
        }),
    )
    .await;
    assert_ok(&created, "create topic");
}

async fn produce(
    sup: &Arc<Supervisor>,
    connection_id: &str,
    topic: &str,
    key: &str,
    value: &str,
    timeout_ms: u64,
) -> Value {
    call(
        sup,
        "produce",
        json!({
            "connection_id": connection_id,
            "topic": topic,
            "key": key,
            "value": value,
            "value_format": "text",
            "headers": [],
            "timeout_ms": timeout_ms
        }),
    )
    .await
}

fn event_task_id(event: &SidecarPluginEvent) -> &str {
    event
        .payload
        .get("task_id")
        .and_then(Value::as_str)
        .unwrap_or("")
}

fn messages_from(payload: &Value) -> Vec<Value> {
    payload["messages"].as_array().cloned().unwrap_or_default()
}

async fn collect_until_terminal(
    rx: &mut broadcast::Receiver<SidecarPluginEvent>,
    task_id: &str,
    timeout: Duration,
) -> (Vec<Value>, Value, String) {
    let fut = async {
        let mut messages = Vec::new();
        loop {
            let event = rx.recv().await.expect("event broadcast closed");
            if event.plugin_id != PLUGIN || event_task_id(&event) != task_id {
                continue;
            }
            match event.event.as_str() {
                "consume.batch" => messages.extend(messages_from(&event.payload)),
                "task.finished" | "task.cancelled" | "task.error" => {
                    return (messages, event.payload, event.event);
                }
                _ => {}
            }
        }
    };
    tokio::time::timeout(timeout, fut)
        .await
        .expect("consume run did not reach a terminal event before timeout")
}

async fn collect_messages(
    rx: &mut broadcast::Receiver<SidecarPluginEvent>,
    task_id: &str,
    expected: usize,
    timeout: Duration,
) -> Vec<Value> {
    let fut = async {
        let mut messages = Vec::new();
        while messages.len() < expected {
            let event = rx.recv().await.expect("event broadcast closed");
            if event.plugin_id != PLUGIN || event_task_id(&event) != task_id {
                continue;
            }
            if event.event == "consume.batch" {
                messages.extend(messages_from(&event.payload));
            }
            if matches!(
                event.event.as_str(),
                "task.error" | "task.finished" | "task.cancelled"
            ) {
                panic!("consume ended early: {} {}", event.event, event.payload);
            }
        }
        messages
    };
    tokio::time::timeout(timeout, fut)
        .await
        .expect("did not receive expected messages before timeout")
}

async fn assert_no_batch_briefly(
    rx: &mut broadcast::Receiver<SidecarPluginEvent>,
    task_id: &str,
    duration: Duration,
) {
    let fut = async {
        loop {
            let event = rx.recv().await.expect("event broadcast closed");
            if event.plugin_id == PLUGIN
                && event_task_id(&event) == task_id
                && event.event == "consume.batch"
            {
                return event.payload;
            }
            if event.plugin_id == PLUGIN
                && event_task_id(&event) == task_id
                && matches!(
                    event.event.as_str(),
                    "task.error" | "task.finished" | "task.cancelled"
                )
            {
                panic!(
                    "consume ended unexpectedly: {} {}",
                    event.event, event.payload
                );
            }
        }
    };
    if let Ok(payload) = tokio::time::timeout(duration, fut).await {
        panic!("received unexpected consume.batch: {payload}");
    }
}

fn ssl_ca() -> Option<String> {
    std::env::var("MIYO_KAFKA_TEST_CA_FILE")
        .ok()
        .and_then(|path| std::fs::read_to_string(path).ok())
}

/// 可控 TCP 代理：`block()` 切断所有在途连接并拒绝新连接，`unblock()` 恢复。
/// 需要 Kafka 额外监听器把 advertised 地址指向本代理端口，否则客户端会绕过代理。
struct TcpProxy {
    blocked: Arc<AtomicBool>,
    shutdown: broadcast::Sender<()>,
}

impl TcpProxy {
    async fn start(addr: &str, target: String) -> Self {
        let listener = TcpListener::bind(addr).await.expect("bind proxy listener");
        let blocked = Arc::new(AtomicBool::new(false));
        let (shutdown, _) = broadcast::channel::<()>(16);
        let proxy_blocked = Arc::clone(&blocked);
        let proxy_shutdown = shutdown.clone();
        tokio::spawn(async move {
            loop {
                let Ok((mut client, _)) = listener.accept().await else {
                    break;
                };
                let target = target.clone();
                let blocked = Arc::clone(&proxy_blocked);
                let mut rx = proxy_shutdown.subscribe();
                if blocked.load(Ordering::Relaxed) {
                    let _ = client.shutdown().await;
                    continue;
                }
                tokio::spawn(async move {
                    let Ok(mut upstream) = TcpStream::connect(&target).await else {
                        return;
                    };
                    tokio::select! {
                        _ = tokio::io::copy_bidirectional(&mut client, &mut upstream) => {}
                        _ = rx.recv() => {}
                    }
                });
            }
        });
        Self { blocked, shutdown }
    }

    fn block(&self) {
        self.blocked.store(true, Ordering::Relaxed);
        let _ = self.shutdown.send(());
    }

    fn unblock(&self) {
        self.blocked.store(false, Ordering::Relaxed);
    }
}

#[cfg(unix)]
fn rss_kb(pid: u32) -> Option<u64> {
    let output = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse::<u64>()
        .ok()
}

#[tokio::test]
async fn trace_logs_do_not_pollute_stdout_and_secrets_stay_out_of_logs() {
    let sink = Arc::new(RecordingSink::default());
    let sup = fast_supervisor(Arc::clone(&sink));
    sup.start(SidecarSpec {
        plugin_id: PLUGIN.into(),
        executable: binary(),
        args: vec![],
        working_dir: None,
        max_memory_mb: Some(256),
        restart_policy: RestartPolicy::OnCrash,
        extra_env: temp_env(Some("simulated")),
    })
    .await
    .unwrap();

    // trace 日志 + 业务错误同时存在时，stdout 帧流必须保持可解析。
    let unknown = call(&sup, "no_such_operation", json!({})).await;
    assert_error(&unknown, "unknown method", "METHOD_NOT_FOUND");
    let secret = "kafka-password-never-logged";
    let connected = call(
        &sup,
        "connect",
        json!({
            "name": "logcheck",
            "bootstrap_servers": "127.0.0.1:9092",
            "password": secret
        }),
    )
    .await;
    assert_ok(&connected, "simulated connect");
    let health = call(&sup, "health", json!({})).await;
    let health = assert_ok(&health, "health after trace logs");
    assert_eq!(health["backend"], "simulated");

    let logs = sink.logs.lock().unwrap().clone();
    assert!(
        !logs.iter().any(|(_, message)| message.contains(secret)),
        "sidecar 日志不得包含密码明文：{logs:?}"
    );
    sup.stop(PLUGIN).await.unwrap();
}

#[tokio::test]
async fn unreachable_broker_fails_cleanly_without_leaking_connection_state() {
    let (sup, _sink) = start_supervisor(temp_env(None)).await;
    let secret = "unreachable-secret-never-logged";
    let id = save_config(
        &sup,
        json!({
            "name": "unreachable",
            "bootstrap_servers": "127.0.0.1:1",
            "security_protocol": "SASL_PLAINTEXT",
            "sasl_mechanism": "PLAIN",
            "username": "alice",
            "password": secret,
            "timeout_ms": 1000
        }),
    )
    .await;
    let started = Instant::now();
    let tested = call(&sup, "connection_test", json!({ "connection_id": id })).await;
    assert_error(&tested, "unreachable connection_test", "CONNECTION_FAILED");
    assert!(
        !tested.to_string().contains(secret),
        "错误响应不得包含密码：{tested}"
    );
    assert!(
        started.elapsed() < Duration::from_secs(12),
        "失败路径应及时返回"
    );
    let connected = call(&sup, "connect", json!({ "connection_id": id })).await;
    assert_error(&connected, "unreachable connect", "CONNECTION_FAILED");
    assert!(!connected.to_string().contains(secret));
    let disconnected = call(&sup, "disconnect", json!({ "connection_id": id })).await;
    assert_ok(&disconnected, "disconnect error-state connection");
    let health = call(&sup, "health", json!({})).await;
    let health = assert_ok(&health, "health after failed connect");
    assert_eq!(health["connections"], 0);
    assert_eq!(health["active_tasks"], 0);
    sup.stop(PLUGIN).await.unwrap();
}

#[tokio::test]
async fn invalid_tls_certificate_and_bad_sasl_credentials_fail_cleanly_and_recover() {
    let Ok(ssl_bootstrap) = std::env::var("MIYO_KAFKA_TEST_SSL_BOOTSTRAP") else {
        eprintln!("跳过 TLS 异常验收：未设置 MIYO_KAFKA_TEST_SSL_BOOTSTRAP");
        return;
    };
    let Some(ca_cert) = ssl_ca() else {
        eprintln!("跳过 TLS 异常验收：未设置 MIYO_KAFKA_TEST_CA_FILE");
        return;
    };
    let (sup, sink) = start_supervisor(temp_env(None)).await;

    // 1) 非法 CA PEM：librdkafka 配置失败，不保留半成品客户端。
    let bad_id = save_config(
        &sup,
        json!({
            "name": "bad-ca",
            "bootstrap_servers": ssl_bootstrap,
            "security_protocol": "SSL",
            "ssl": { "ca_cert": "-----BEGIN CERTIFICATE-----\nnot-a-real-cert\n-----END CERTIFICATE-----" },
            "timeout_ms": 3000
        }),
    )
    .await;
    let bad = call(&sup, "connect", json!({ "connection_id": bad_id })).await;
    assert_error(&bad, "invalid CA connect", "CONNECTION_FAILED");
    let health = call(&sup, "health", json!({})).await;
    let health = assert_ok(&health, "health after bad CA");
    assert_eq!(health["active_tasks"], 0);
    assert!(health["config_store_error"].is_null());

    // 2) 正确 CA 重新连接成功——失败配置可恢复。
    let good_id = save_config(
        &sup,
        json!({
            "name": "good-ca-recovery",
            "bootstrap_servers": ssl_bootstrap,
            "security_protocol": "SSL",
            "ssl": { "ca_cert": ca_cert },
            "timeout_ms": 5000
        }),
    )
    .await;
    let good = call(&sup, "connect", json!({ "connection_id": good_id })).await;
    assert_ok(&good, "valid CA connect");
    let disconnected = call(&sup, "disconnect", json!({ "connection_id": good_id })).await;
    assert_ok(&disconnected, "disconnect SSL");

    // 3) SASL 错误密码：不泄露密码，修正密码后可恢复。
    let Ok(sasl_bootstrap) = std::env::var("MIYO_KAFKA_TEST_SASL_BOOTSTRAP") else {
        eprintln!("跳过 SASL 认证失败验收：未设置 MIYO_KAFKA_TEST_SASL_BOOTSTRAP");
        sup.stop(PLUGIN).await.unwrap();
        return;
    };
    let wrong = "wrong-password-never-logged";
    let sasl_id = save_config(
        &sup,
        json!({
            "name": "sasl-recovery",
            "bootstrap_servers": sasl_bootstrap,
            "security_protocol": "SASL_PLAINTEXT",
            "sasl_mechanism": "PLAIN",
            "username": "alice",
            "password": wrong,
            "timeout_ms": 3000
        }),
    )
    .await;
    let failed = call(&sup, "connect", json!({ "connection_id": sasl_id })).await;
    assert_error(&failed, "wrong SASL password", "CONNECTION_FAILED");
    assert!(
        !failed.to_string().contains(wrong),
        "认证失败信息不得包含密码：{failed}"
    );
    let fixed = call(
        &sup,
        "connection_config_save",
        json!({
            "connection_id": sasl_id,
            "config": {
                "name": "sasl-recovery",
                "bootstrap_servers": sasl_bootstrap,
                "security_protocol": "SASL_PLAINTEXT",
                "sasl_mechanism": "PLAIN",
                "username": "alice",
                "password": "alice-secret",
                "timeout_ms": 5000
            }
        }),
    )
    .await;
    assert_ok(&fixed, "fix SASL password");
    let recovered = call(&sup, "connect", json!({ "connection_id": sasl_id })).await;
    assert_ok(&recovered, "SASL connect after password fix");
    let disconnected = call(&sup, "disconnect", json!({ "connection_id": sasl_id })).await;
    assert_ok(&disconnected, "disconnect SASL");
    let logs = sink.logs.lock().unwrap().clone();
    assert!(
        !logs
            .iter()
            .any(|(_, message)| message.contains(wrong) || message.contains("alice-secret")),
        "Sidecar 日志不得包含 SASL 密码：{logs:?}"
    );
    sup.stop(PLUGIN).await.unwrap();
}

#[tokio::test]
async fn large_message_and_protocol_limits_are_handled_gracefully() {
    let Ok(bootstrap) = std::env::var("MIYO_KAFKA_TEST_BOOTSTRAP") else {
        eprintln!("跳过真实 Kafka 大消息验收：未设置 MIYO_KAFKA_TEST_BOOTSTRAP");
        return;
    };
    let (sup, _sink) = start_supervisor(temp_env(None)).await;
    let mut events = sup.subscribe_events();
    let connection_id = connect_plain(&sup, bootstrap, "large-message").await;
    let topic = format!("miyo-task9-large-{}", uuid::Uuid::new_v4().simple());
    create_topic(&sup, &connection_id, &topic, 1).await;

    // 900 KB 文本小于 Kafka 默认 1 MiB 上限：生产 + 消费均完整保留字节数。
    let payload = "a".repeat(900_000);
    let produced = produce(&sup, &connection_id, &topic, "", &payload, 10_000).await;
    let produced = assert_ok(&produced, "produce 900KB message");
    assert_eq!(produced["value_bytes"], 900_000);

    let started = call(
        &sup,
        "consume_start",
        json!({
            "connection_id": connection_id,
            "topics": [topic],
            "offset_mode": "earliest",
            "max_messages": 1,
            "max_duration_ms": 15000
        }),
    )
    .await;
    let started = assert_ok(&started, "start large message consume");
    let task_id = started["task_id"].as_str().unwrap();
    let (messages, terminal, event) =
        collect_until_terminal(&mut events, task_id, Duration::from_secs(20)).await;
    assert_eq!(event, "task.finished", "{terminal}");
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0]["value_bytes"], 900_000);
    assert_eq!(messages[0]["value"].as_str().unwrap().len(), 900_000);
    let health = call(&sup, "health", json!({})).await;
    let health = assert_ok(&health, "health after large consume");
    assert_eq!(health["active_tasks"], 0);

    // 1.2 MB 大于 Broker 默认 message.max.bytes：错误返回，进程与连接保持可用。
    let too_large = "b".repeat(1_200_000);
    let rejected = produce(&sup, &connection_id, &topic, "", &too_large, 10_000).await;
    assert_eq!(
        rejected["success"], false,
        "broker should reject 1.2MB message"
    );
    assert!(
        matches!(
            rejected["error"]["code"].as_str(),
            Some("PRODUCE_FAILED" | "REQUEST_TIMEOUT")
        ),
        "unexpected error for oversized message: {rejected}"
    );
    let health = call(&sup, "health", json!({})).await;
    assert_ok(&health, "health after oversized message");

    // 超过 Sidecar 8 MiB 帧上限：Supervisor 发送阶段拒绝，Sidecar 不受影响。
    let frame_too_large = "c".repeat(8_600_000);
    let transport = sup
        .request(
            PLUGIN,
            "produce",
            json!({
                "connection_id": connection_id,
                "topic": topic,
                "value": frame_too_large,
                "value_format": "text",
                "headers": [],
                "timeout_ms": 5000
            }),
            Duration::from_secs(10),
        )
        .await;
    assert!(
        transport.is_err(),
        "oversized frame must be rejected before sidecar"
    );
    let health = call(&sup, "health", json!({})).await;
    assert_ok(&health, "health after oversized frame");
    let small = produce(&sup, &connection_id, &topic, "", "still-alive", 10_000).await;
    assert_ok(&small, "produce after oversized attempts");
    sup.stop(PLUGIN).await.unwrap();
}

#[tokio::test]
async fn bulk_messages_with_concurrent_producers_are_consumed_without_loss() {
    let Ok(bootstrap) = std::env::var("MIYO_KAFKA_TEST_BOOTSTRAP") else {
        eprintln!("跳过真实 Kafka 批量消息验收：未设置 MIYO_KAFKA_TEST_BOOTSTRAP");
        return;
    };
    let total = std::env::var("MIYO_KAFKA_TEST_BULK_MESSAGES")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(1000);
    let (sup, _sink) = start_supervisor(temp_env(None)).await;
    let mut events = sup.subscribe_events();
    let connection_id = connect_plain(&sup, bootstrap, "bulk-messages").await;
    let topic = format!("miyo-task9-bulk-{}", uuid::Uuid::new_v4().simple());
    create_topic(&sup, &connection_id, &topic, 3).await;

    // 每批 32 个并发 produce RPC，覆盖 Producer 并发与 Sidecar 请求分发。
    let mut next = 0usize;
    while next < total {
        let end = (next + 32).min(total);
        let mut tasks = tokio::task::JoinSet::new();
        for index in next..end {
            let sup = Arc::clone(&sup);
            let connection_id = connection_id.clone();
            let topic = topic.clone();
            tasks.spawn(async move {
                let value = format!(
                    "{{\"seq\":{index},\"payload\":\"{} \",\"ok\":true}}",
                    "x".repeat(128)
                );
                let sent = sup
                    .request(
                        PLUGIN,
                        "produce",
                        json!({
                            "connection_id": connection_id,
                            "topic": topic,
                            "key": format!("key-{index}"),
                            "value": value,
                            "value_format": "json",
                            "headers": [{ "key": "idx", "value": index.to_string() }],
                            "timeout_ms": 10000
                        }),
                        Duration::from_secs(30),
                    )
                    .await
                    .unwrap_or_else(|err| panic!("produce {index} transport failed: {err}"));
                assert_eq!(
                    sent["success"], true,
                    "produce {index} failed: {}",
                    sent["error"]
                );
            });
        }
        while let Some(result) = tasks.join_next().await {
            result.unwrap();
        }
        next = end;
    }

    let started = call(
        &sup,
        "consume_start",
        json!({
            "connection_id": connection_id,
            "topics": [topic],
            "offset_mode": "earliest",
            "max_messages": total,
            "max_duration_ms": 60_000
        }),
    )
    .await;
    let started = assert_ok(&started, "start bulk consume");
    let task_id = started["task_id"].as_str().unwrap();
    let (messages, terminal, event) =
        collect_until_terminal(&mut events, task_id, Duration::from_secs(75)).await;
    assert_eq!(event, "task.finished", "{terminal}");
    assert_eq!(terminal["reason"], "max_messages");
    assert_eq!(terminal["consumed"], total);
    assert_eq!(messages.len(), total);
    let mut keys: Vec<&str> = messages
        .iter()
        .map(|message| message["key"].as_str().unwrap_or(""))
        .collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), total, "批量消费不得重复或丢消息");
    let health = call(&sup, "health", json!({})).await;
    let health = assert_ok(&health, "health after bulk consume");
    assert_eq!(health["active_tasks"], 0);
    sup.stop(PLUGIN).await.unwrap();
}

#[tokio::test]
async fn long_running_consumer_stays_healthy_and_cancels_promptly() {
    let Ok(bootstrap) = std::env::var("MIYO_KAFKA_TEST_BOOTSTRAP") else {
        eprintln!("跳过长时间消费验收：未设置 MIYO_KAFKA_TEST_BOOTSTRAP");
        return;
    };
    let (sup, _sink) = start_supervisor(temp_env(None)).await;
    let mut events = sup.subscribe_events();
    let connection_id = connect_plain(&sup, bootstrap, "long-running").await;
    let topic = format!("miyo-task9-long-{}", uuid::Uuid::new_v4().simple());
    create_topic(&sup, &connection_id, &topic, 1).await;

    let started = call(
        &sup,
        "consume_start",
        json!({
            "connection_id": connection_id,
            "topics": [topic],
            "offset_mode": "earliest",
            "max_messages": 100,
            "max_duration_ms": 600_000
        }),
    )
    .await;
    let started = assert_ok(&started, "start long consume");
    let task_id = started["task_id"].as_str().unwrap().to_string();

    // 跨约 4 秒持续写入 / 读取，中间包含空闲窗口，验证任务不会超时退出。
    for round in 0..4 {
        tokio::time::sleep(Duration::from_millis(800)).await;
        assert_ok(
            &produce(
                &sup,
                &connection_id,
                &topic,
                &format!("long-{round}"),
                "tick",
                10000,
            )
            .await,
            "produce long-running tick",
        );
        let received = collect_messages(&mut events, &task_id, 1, Duration::from_secs(15)).await;
        assert_eq!(received[0]["key"], format!("long-{round}"));
    }
    tokio::time::sleep(Duration::from_millis(1200)).await;
    let health = call(&sup, "health", json!({})).await;
    let health = assert_ok(&health, "health during long consume");
    assert_eq!(health["active_tasks"], 1);

    let started_stop = Instant::now();
    let stopped = call(&sup, "consume_stop", json!({ "task_id": task_id })).await;
    assert_ok(&stopped, "stop long-running consumer");
    let (_, terminal, event) =
        collect_until_terminal(&mut events, &task_id, Duration::from_secs(8)).await;
    assert_eq!(event, "task.cancelled", "{terminal}");
    let cancel_elapsed = started_stop.elapsed();
    assert!(
        cancel_elapsed < Duration::from_secs(2),
        "长任务取消耗时过长：{cancel_elapsed:?}"
    );
    let health = call(&sup, "health", json!({})).await;
    let health = assert_ok(&health, "health after long consume cancel");
    assert_eq!(health["active_tasks"], 0);
    sup.stop(PLUGIN).await.unwrap();
}

#[tokio::test]
async fn two_connections_have_isolated_consumers_and_disconnect_only_cancels_its_own() {
    let Ok(bootstrap) = std::env::var("MIYO_KAFKA_TEST_BOOTSTRAP") else {
        eprintln!("跳过双连接隔离验收：未设置 MIYO_KAFKA_TEST_BOOTSTRAP");
        return;
    };
    let Ok(ssl_bootstrap) = std::env::var("MIYO_KAFKA_TEST_SSL_BOOTSTRAP") else {
        eprintln!("跳过双连接隔离验收：未设置 MIYO_KAFKA_TEST_SSL_BOOTSTRAP");
        return;
    };
    let Some(ca_cert) = ssl_ca() else {
        eprintln!("跳过双连接隔离验收：未设置 MIYO_KAFKA_TEST_CA_FILE");
        return;
    };
    let (sup, _sink) = start_supervisor(temp_env(None)).await;
    let mut events = sup.subscribe_events();
    let plain_id = connect_plain(&sup, bootstrap, "plain-cluster").await;
    let ssl_id = save_config(
        &sup,
        json!({
            "name": "ssl-cluster",
            "bootstrap_servers": ssl_bootstrap,
            "security_protocol": "SSL",
            "ssl": { "ca_cert": ca_cert },
            "timeout_ms": 8000
        }),
    )
    .await;
    connect(&sup, &ssl_id).await;

    let plain_topic = format!("miyo-task9-plain-{}", uuid::Uuid::new_v4().simple());
    let ssl_topic = format!("miyo-task9-ssl-{}", uuid::Uuid::new_v4().simple());
    create_topic(&sup, &plain_id, &plain_topic, 1).await;
    create_topic(&sup, &ssl_id, &ssl_topic, 1).await;

    let start_consumer = |connection_id: String, topic: String| {
        let sup = Arc::clone(&sup);
        async move {
            let started = call(
                &sup,
                "consume_start",
                json!({
                    "connection_id": connection_id,
                    "topics": [topic],
                    "offset_mode": "earliest",
                    "max_messages": 100,
                    "max_duration_ms": 60000
                }),
            )
            .await;
            let started = assert_ok(&started, "start concurrent consume");
            started["task_id"].as_str().unwrap().to_string()
        }
    };
    let plain_task = start_consumer(plain_id.clone(), plain_topic.clone()).await;
    let ssl_task = start_consumer(ssl_id.clone(), ssl_topic.clone()).await;

    for index in 0..2 {
        assert_ok(
            &produce(
                &sup,
                &plain_id,
                &plain_topic,
                &format!("p-{index}"),
                "plain",
                10000,
            )
            .await,
            "produce plain",
        );
        assert_ok(
            &produce(
                &sup,
                &ssl_id,
                &ssl_topic,
                &format!("s-{index}"),
                "ssl",
                10000,
            )
            .await,
            "produce ssl",
        );
    }
    let plain_messages =
        collect_messages(&mut events, &plain_task, 2, Duration::from_secs(15)).await;
    let ssl_messages = collect_messages(&mut events, &ssl_task, 2, Duration::from_secs(15)).await;
    assert_eq!(plain_messages.len(), 2);
    assert_eq!(ssl_messages.len(), 2);

    let disconnected = call(&sup, "disconnect", json!({ "connection_id": plain_id })).await;
    let disconnected = assert_ok(&disconnected, "disconnect plain while both consuming");
    assert_eq!(disconnected["cancelled_tasks"], 1);
    let health = call(&sup, "health", json!({})).await;
    let health = assert_ok(&health, "health after one disconnect");
    assert_eq!(health["connections"], 1);
    assert_eq!(health["active_tasks"], 1);

    // SSL Consumer 不受另一个连接断开影响，仍可继续消费。
    assert_ok(
        &produce(&sup, &ssl_id, &ssl_topic, "s-after", "still-running", 10000).await,
        "produce ssl after other disconnect",
    );
    let more = collect_messages(&mut events, &ssl_task, 1, Duration::from_secs(15)).await;
    assert_eq!(more[0]["key"], "s-after");
    let stopped = call(&sup, "consume_stop", json!({ "task_id": ssl_task })).await;
    assert_ok(&stopped, "stop remaining consumer");
    let _ = collect_until_terminal(&mut events, &ssl_task, Duration::from_secs(10)).await;
    let health = call(&sup, "health", json!({})).await;
    let health = assert_ok(&health, "health after stopping remaining consumer");
    assert_eq!(health["active_tasks"], 0);
    sup.stop(PLUGIN).await.unwrap();
}

#[tokio::test]
async fn proxy_disconnect_recovers_consumer_without_restart() {
    let (Ok(proxy_bootstrap), Ok(target), Ok(direct_bootstrap)) = (
        std::env::var("MIYO_KAFKA_TEST_PROXY_BOOTSTRAP"),
        std::env::var("MIYO_KAFKA_TEST_PROXY_TARGET"),
        std::env::var("MIYO_KAFKA_TEST_BOOTSTRAP"),
    ) else {
        eprintln!(
            "跳过 Broker 断连恢复验收：需设置 MIYO_KAFKA_TEST_BOOTSTRAP、MIYO_KAFKA_TEST_PROXY_BOOTSTRAP 与 MIYO_KAFKA_TEST_PROXY_TARGET"
        );
        return;
    };
    let proxy = TcpProxy::start(&proxy_bootstrap, target.clone()).await;
    let (sup, _sink) = start_supervisor(temp_env(None)).await;
    let mut events = sup.subscribe_events();
    let proxy_id = connect_plain(&sup, proxy_bootstrap, "proxied-cluster").await;
    // 写入侧使用 PLAINTEXT 入口：其 advertised 地址不经过代理，模拟
    // 「Consumer 所在网络中断但 Broker 仍可被其他客户端写入」。
    let direct_id = connect_plain(&sup, direct_bootstrap, "direct-cluster").await;
    let topic = format!("miyo-task9-recover-{}", uuid::Uuid::new_v4().simple());
    create_topic(&sup, &proxy_id, &topic, 1).await;

    assert_ok(
        &produce(&sup, &proxy_id, &topic, "before-cut", "1", 10000).await,
        "produce before cut",
    );
    let started = call(
        &sup,
        "consume_start",
        json!({
            "connection_id": proxy_id,
            "topics": [topic],
            "offset_mode": "earliest",
            "max_messages": 3,
            "max_duration_ms": 45000
        }),
    )
    .await;
    let started = assert_ok(&started, "start consume through proxy");
    let task_id = started["task_id"].as_str().unwrap().to_string();
    let first = collect_messages(&mut events, &task_id, 1, Duration::from_secs(20)).await;
    assert_eq!(first[0]["key"], "before-cut");

    // 切断代理：所有 broker 连接被关闭，客户端短时间内无法拉取消息。
    proxy.block();
    let blocked_at = Instant::now();
    // 直接连接绕开代理写入两条消息：Consumer 断开期间消息仍写入 Broker。
    assert_ok(
        &produce(&sup, &direct_id, &topic, "during-cut-1", "2", 10000).await,
        "produce during cut 1",
    );
    assert_ok(
        &produce(&sup, &direct_id, &topic, "during-cut-2", "3", 10000).await,
        "produce during cut 2",
    );
    assert_no_batch_briefly(&mut events, &task_id, Duration::from_millis(1200)).await;
    assert!(
        blocked_at.elapsed() >= Duration::from_millis(1200),
        "测试期间代理未真正阻断消费"
    );

    // 恢复代理：同一 Sidecar 进程 / 任务应自动重连并继续消费。
    proxy.unblock();
    let (remaining, terminal, event) =
        collect_until_terminal(&mut events, &task_id, Duration::from_secs(40)).await;
    assert_eq!(event, "task.finished", "{terminal}");
    assert_eq!(terminal["reason"], "max_messages");
    assert_eq!(terminal["consumed"], 3);
    assert_eq!(remaining.len(), 2, "断连恢复后应收到断连期间写入的消息");
    let keys: Vec<&str> = remaining
        .iter()
        .map(|message| message["key"].as_str().unwrap_or(""))
        .collect();
    assert!(keys.contains(&"during-cut-1") && keys.contains(&"during-cut-2"));
    let health = call(&sup, "health", json!({})).await;
    let health = assert_ok(&health, "health after reconnect");
    assert_eq!(health["active_tasks"], 0);
    sup.stop(PLUGIN).await.unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn soak_repeated_connect_consume_stop_and_rss() {
    if std::env::var("MIYO_KAFKA_TEST_SOAK").ok().as_deref() != Some("1") {
        eprintln!("跳过资源释放浸泡测试：设置 MIYO_KAFKA_TEST_SOAK=1 启用");
        return;
    }
    let Ok(bootstrap) = std::env::var("MIYO_KAFKA_TEST_BOOTSTRAP") else {
        eprintln!("跳过资源释放浸泡测试：未设置 MIYO_KAFKA_TEST_BOOTSTRAP");
        return;
    };
    let cycles = std::env::var("MIYO_KAFKA_TEST_SOAK_CYCLES")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(10);
    let (sup, _sink) = start_supervisor(temp_env(None)).await;
    let mut events = sup.subscribe_events();
    let connection_id = connect_plain(&sup, bootstrap, "soak").await;
    let topic = format!("miyo-task9-soak-{}", uuid::Uuid::new_v4().simple());
    create_topic(&sup, &connection_id, &topic, 1).await;
    for index in 0..16 {
        assert_ok(
            &produce(
                &sup,
                &connection_id,
                &topic,
                &format!("seed-{index}"),
                "seed",
                10000,
            )
            .await,
            "seed soak message",
        );
    }
    let pid = sup
        .status()
        .await
        .iter()
        .find(|status| status.plugin_id == PLUGIN)
        .unwrap()
        .pid;
    let rss_before = rss_kb(pid);
    let mut rss_samples = Vec::new();

    for cycle in 0..cycles {
        let connected = call(&sup, "connect", json!({ "connection_id": connection_id })).await;
        assert_ok(&connected, &format!("soak connect {cycle}"));
        let started = call(
            &sup,
            "consume_start",
            json!({
                "connection_id": connection_id,
                "topics": [topic],
                "offset_mode": "earliest",
                "max_messages": 4,
                "max_duration_ms": 15000
            }),
        )
        .await;
        let started = assert_ok(&started, &format!("soak consume {cycle}"));
        let task_id = started["task_id"].as_str().unwrap().to_string();
        let (messages, terminal, event) =
            collect_until_terminal(&mut events, &task_id, Duration::from_secs(20)).await;
        if event == "task.finished" {
            assert_eq!(messages.len(), 4, "cycle {cycle}: {terminal}");
        } else {
            assert_eq!(event, "task.cancelled", "cycle {cycle}: {terminal}");
        }
        let disconnected = call(
            &sup,
            "disconnect",
            json!({ "connection_id": connection_id }),
        )
        .await;
        assert_ok(&disconnected, &format!("soak disconnect {cycle}"));
        let health = call(&sup, "health", json!({})).await;
        let health = assert_ok(&health, &format!("soak health {cycle}"));
        assert_eq!(health["connections"], 0, "cycle {cycle} connection leak");
        assert_eq!(health["active_tasks"], 0, "cycle {cycle} task leak");
        rss_samples.push(rss_kb(pid));
    }
    let rss_after = rss_kb(pid);
    println!(
        "soak cycles={cycles} rss_before_kb={rss_before:?} rss_after_kb={rss_after:?} samples={rss_samples:?}"
    );
    if let (Some(before), Some(after)) = (rss_before, rss_after) {
        assert!(
            after <= before + 64 * 1024,
            "Sidecar RSS 增长异常：before={before}KB after={after}KB"
        );
    }
    sup.stop(PLUGIN).await.unwrap();
}
