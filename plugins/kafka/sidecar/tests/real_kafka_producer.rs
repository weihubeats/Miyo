//! 真实 Kafka 生产者验收：发送 JSON 消息，并用真实 Kafka Consumer 验证消息存在。
//!
//! 默认无 `MIYO_KAFKA_TEST_BOOTSTRAP` 时跳过；验收时设置环境变量：
//! `MIYO_KAFKA_TEST_BOOTSTRAP=127.0.0.1:19092 cargo test --manifest-path plugins/kafka/sidecar/Cargo.toml --test real_kafka_producer -- --nocapture`

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use miyo_sidecar::{RestartPolicy, SidecarSink, SidecarSpec, Supervisor, SupervisorTiming};
use rdkafka::consumer::{Consumer, StreamConsumer};
use rdkafka::message::{Headers, Message};
use rdkafka::ClientConfig;
use serde_json::{json, Value};

fn binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_kafka-sidecar"))
}

#[derive(Default)]
struct RecordingSink {
    logs: Mutex<Vec<String>>,
}

impl SidecarSink for RecordingSink {
    fn log(&self, _plugin_id: &str, _level: &str, message: &str) {
        self.logs.lock().unwrap().push(message.to_string());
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

fn temp_env() -> (Vec<(String, String)>, PathBuf) {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let base = std::env::temp_dir().join(format!(
        "miyo-kafka-producer-e2e-{}-{}-{}",
        std::process::id(),
        n,
        uuid::Uuid::new_v4().simple()
    ));
    let data = base.join("data");
    let plugin = base.join("plugin");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&plugin).unwrap();
    (
        vec![
            (
                "MIYO_DATA_DIR".to_string(),
                data.to_string_lossy().into_owned(),
            ),
            (
                "MIYO_PLUGIN_DATA_DIR".to_string(),
                plugin.to_string_lossy().into_owned(),
            ),
        ],
        plugin,
    )
}

async fn call(sup: &Arc<Supervisor>, plugin: &str, method: &str, params: Value) -> Value {
    sup.request(plugin, method, params, Duration::from_secs(30))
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

#[tokio::test]
async fn real_kafka_producer_sends_json_and_consumer_observes_message() {
    let Ok(bootstrap) = std::env::var("MIYO_KAFKA_TEST_BOOTSTRAP") else {
        eprintln!("跳过真实 Kafka Producer 验收：未设置 MIYO_KAFKA_TEST_BOOTSTRAP");
        return;
    };
    let sink = Arc::new(RecordingSink::default());
    let sup = fast_supervisor(sink.clone());
    let plugin = "com.miyo.kafka";
    let (env, _plugin_dir) = temp_env();
    let spec = SidecarSpec {
        plugin_id: plugin.into(),
        executable: binary(),
        args: vec![],
        working_dir: None,
        max_memory_mb: Some(256),
        restart_policy: RestartPolicy::OnCrash,
        extra_env: env,
    };
    sup.start(spec).await.unwrap();

    let health = call(&sup, plugin, "health", json!({})).await;
    let health = assert_ok(&health, "health");
    assert_eq!(health["backend"], "rdkafka");
    assert_eq!(health["real_kafka"], true);

    let saved = call(
        &sup,
        plugin,
        "connection_config_save",
        json!({
            "config": {
                "name": "local-kafka-producer",
                "bootstrap_servers": bootstrap,
                "security_protocol": "PLAINTEXT",
                "timeout_ms": 8000
            }
        }),
    )
    .await;
    let saved = assert_ok(&saved, "save config");
    let connection_id = saved["config"]["connection_id"]
        .as_str()
        .unwrap()
        .to_string();
    let connected = call(
        &sup,
        plugin,
        "connect",
        json!({ "connection_id": connection_id }),
    )
    .await;
    assert_ok(&connected, "connect");

    let topic = format!("miyo-task5-{}", uuid::Uuid::new_v4().simple());
    let created = call(
        &sup,
        plugin,
        "topic_create",
        json!({
            "connection_id": connection_id,
            "name": topic,
            "partitions": 2,
            "replication_factor": 1,
            "confirm": true
        }),
    )
    .await;
    assert_ok(&created, "create topic");

    let payload = json!({
        "order_id": "A-1001",
        "amount": 42.5,
        "items": ["kafka", "miyo"],
        "nested": { "ok": true }
    });
    let value = serde_json::to_string(&payload).unwrap();
    let key = "order-A-1001";
    let headers = [
        ("trace-id", "trace-task5-001"),
        ("source", "miyo-producer-test"),
    ];
    let header_bytes: usize = headers.iter().map(|(k, v)| k.len() + v.len()).sum();

    let sent = call(
        &sup,
        plugin,
        "produce",
        json!({
            "connection_id": connection_id,
            "topic": topic,
            "key": key,
            "value": value,
            "value_format": "json",
            "headers": headers
                .iter()
                .map(|(k, v)| json!({ "key": k, "value": v }))
                .collect::<Vec<_>>(),
            "partition": 1,
            "timeout_ms": 10000
        }),
    )
    .await;
    let sent = assert_ok(&sent, "produce json message");
    assert_eq!(sent["topic"], topic);
    assert_eq!(sent["partition"], 1);
    assert!(sent["offset"].as_i64().unwrap() >= 0);
    assert_eq!(sent["key"], key);
    assert_eq!(sent["simulated"], false);
    assert_eq!(sent["key_bytes"], key.len());
    assert_eq!(sent["value_bytes"], value.len());
    assert_eq!(
        sent["message_bytes"],
        key.len() + value.len() + header_bytes
    );
    assert_eq!(sent["header_count"], 2);
    assert!(sent["timestamp_ms"].as_i64().unwrap() > 0);

    // 连续发送两条自动分区消息，验证同一 Producer 可以重复异步发送。
    let mut sent_keys = vec![key.to_string()];
    for idx in 0..2 {
        let key = format!("order-A-100{}", idx + 2);
        let value = serde_json::to_string(&json!({ "seq": idx + 2, "ok": true })).unwrap();
        let sent = call(
            &sup,
            plugin,
            "produce",
            json!({
                "connection_id": connection_id,
                "topic": topic,
                "key": key,
                "value": value,
                "value_format": "json",
                "headers": [],
                "partition": null,
                "timeout_ms": 10000
            }),
        )
        .await;
        let sent = assert_ok(&sent, "consecutive produce");
        assert_eq!(sent["topic"], topic);
        assert!(sent["partition"].as_i64().unwrap() >= 0);
        assert!(sent["offset"].as_i64().unwrap() >= 0);
        assert_eq!(sent["simulated"], false);
        assert_eq!(sent["header_count"], 0);
        sent_keys.push(key);
    }

    // 发送不存在 Topic：Producer 关闭自动建 Topic，必须返回真实错误。
    let missing = call(
        &sup,
        plugin,
        "produce",
        json!({
            "connection_id": connection_id,
            "topic": format!("miyo-missing-{}", uuid::Uuid::new_v4().simple()),
            "key": "missing",
            "value": "{}",
            "value_format": "json",
            "headers": [],
            "timeout_ms": 1000
        }),
    )
    .await;
    assert_eq!(missing["success"], false);
    let missing_code = missing["error"]["code"].as_str().unwrap_or("");
    assert!(
        matches!(
            missing_code,
            "TOPIC_NOT_FOUND" | "PRODUCE_FAILED" | "REQUEST_TIMEOUT"
        ),
        "unexpected produce error: {}",
        missing["error"]
    );
    assert!(!missing["error"]["message"]
        .as_str()
        .unwrap_or("")
        .is_empty());
    if missing_code == "REQUEST_TIMEOUT" {
        assert_eq!(missing["error"]["details"]["timeout_ms"], 1000);
    } else {
        assert!(!missing["error"]["details"]["broker_error"]
            .as_str()
            .unwrap_or("")
            .is_empty());
    }

    // 参数校验：非法超时 / 空 Header 名称在真实 Producer 路径也必须被拒绝，且不发送消息。
    let invalid_timeout = call(
        &sup,
        plugin,
        "produce",
        json!({
            "connection_id": connection_id,
            "topic": topic,
            "key": "invalid",
            "value": "{}",
            "value_format": "json",
            "headers": [],
            "timeout_ms": 0
        }),
    )
    .await;
    assert_eq!(invalid_timeout["success"], false);
    assert_eq!(invalid_timeout["error"]["code"], "INVALID_REQUEST");

    let empty_header = call(
        &sup,
        plugin,
        "produce",
        json!({
            "connection_id": connection_id,
            "topic": topic,
            "key": "invalid",
            "value": "{}",
            "value_format": "json",
            "headers": [{ "key": "", "value": "x" }],
            "timeout_ms": 5000
        }),
    )
    .await;
    assert_eq!(empty_header["success"], false);
    assert_eq!(empty_header["error"]["code"], "INVALID_REQUEST");

    // 真实 Kafka Consumer 验证：3 条消息都真实写入，且第一条 Key/Value/Headers/Partition 正确。
    let consumer: StreamConsumer = ClientConfig::new()
        .set("bootstrap.servers", &bootstrap)
        .set(
            "group.id",
            format!("miyo-task5-consumer-{}", uuid::Uuid::new_v4().simple()),
        )
        .set("auto.offset.reset", "earliest")
        .set("enable.auto.commit", "false")
        .create()
        .expect("create consumer");
    consumer.subscribe(&[&topic]).expect("subscribe topic");

    type ObservedMessage = (i32, Vec<u8>, Option<HashMap<String, Vec<u8>>>);
    let mut observed: HashMap<String, ObservedMessage> = HashMap::new();
    let collect = async {
        while observed.len() < 3 {
            let message = consumer.recv().await.expect("consumer recv");
            let key = message
                .key()
                .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
                .unwrap_or_default();
            let payload = message.payload().unwrap_or_default().to_vec();
            let headers = message.headers().map(|headers| {
                headers
                    .iter()
                    .map(|header| {
                        (
                            header.key.to_string(),
                            header.value.unwrap_or_default().to_vec(),
                        )
                    })
                    .collect::<HashMap<_, _>>()
            });
            observed.insert(key, (message.partition(), payload, headers));
        }
    };
    tokio::time::timeout(Duration::from_secs(15), collect)
        .await
        .expect("consumer did not observe all produced messages");

    for key in &sent_keys {
        assert!(observed.contains_key(key), "consumer missing key {key}");
    }
    let (partition, observed_value, observed_headers) = observed.get(key).unwrap();
    assert_eq!(*partition, 1);
    let observed_payload: Value = serde_json::from_slice(observed_value).unwrap();
    assert_eq!(observed_payload, payload);
    let observed_headers = observed_headers.as_ref().expect("headers missing");
    assert_eq!(
        observed_headers.get("trace-id").map(Vec::as_slice),
        Some(b"trace-task5-001".as_slice())
    );
    assert_eq!(
        observed_headers.get("source").map(Vec::as_slice),
        Some(b"miyo-producer-test".as_slice())
    );

    drop(consumer);

    // 清理 Topic 与连接。
    let deleted = call(
        &sup,
        plugin,
        "topic_delete",
        json!({
            "connection_id": connection_id,
            "topic": topic,
            "confirm": true,
            "confirm_topic": topic
        }),
    )
    .await;
    assert_ok(&deleted, "delete topic");
    let disconnected = call(
        &sup,
        plugin,
        "disconnect",
        json!({ "connection_id": connection_id }),
    )
    .await;
    assert_ok(&disconnected, "disconnect");
    let removed = call(
        &sup,
        plugin,
        "connection_config_delete",
        json!({ "connection_id": connection_id }),
    )
    .await;
    assert_ok(&removed, "delete config");
    sup.stop(plugin).await.unwrap();
}
