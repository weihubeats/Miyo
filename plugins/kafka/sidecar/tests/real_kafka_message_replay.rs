//! 真实 Kafka 消息回放验收：查询历史消息 → 保留 Key / Value / Headers 重新生产到目标 Topic。
//! 回放走现有 `produce` RPC 与真实 FutureProducer delivery report，不修改原消息。
//!
//! 验收时设置：
//! `MIYO_KAFKA_TEST_BOOTSTRAP=127.0.0.1:19092 cargo test --manifest-path plugins/kafka/sidecar/Cargo.toml --test real_kafka_message_replay -- --nocapture`

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use miyo_sidecar::{RestartPolicy, SidecarSink, SidecarSpec, Supervisor, SupervisorTiming};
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

fn temp_env() -> Vec<(String, String)> {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let base = std::env::temp_dir().join(format!(
        "miyo-kafka-replay-e2e-{}-{}-{}",
        std::process::id(),
        n,
        uuid::Uuid::new_v4().simple()
    ));
    let data = base.join("data");
    let plugin = base.join("plugin");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&plugin).unwrap();
    vec![
        (
            "MIYO_DATA_DIR".to_string(),
            data.to_string_lossy().into_owned(),
        ),
        (
            "MIYO_PLUGIN_DATA_DIR".to_string(),
            plugin.to_string_lossy().into_owned(),
        ),
    ]
}

async fn call(sup: &Arc<Supervisor>, plugin: &str, method: &str, params: Value) -> Value {
    sup.request(plugin, method, params, Duration::from_secs(30))
        .await
        .unwrap_or_else(|err| panic!("{method} transport failed: {err}"))
}

fn assert_ok(value: Value, context: &str) -> Value {
    assert_eq!(
        value["success"], true,
        "{context} failed: {}",
        value["error"]
    );
    value["data"].clone()
}

fn headers_of(message: &Value) -> Vec<(String, String)> {
    message["headers"]
        .as_array()
        .map(|list| {
            list.iter()
                .map(|h| {
                    (
                        h["key"].as_str().unwrap_or("").to_string(),
                        h["value"].as_str().unwrap_or("").to_string(),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

#[tokio::test]
async fn real_kafka_message_replay_reproduces_to_target_topic_without_changing_source() {
    let Ok(bootstrap) = std::env::var("MIYO_KAFKA_TEST_BOOTSTRAP") else {
        eprintln!("跳过真实 Kafka 消息回放验收：未设置 MIYO_KAFKA_TEST_BOOTSTRAP");
        return;
    };
    let sink = Arc::new(RecordingSink::default());
    let sup = fast_supervisor(sink.clone());
    let plugin = "com.miyo.kafka";
    sup.start(SidecarSpec {
        plugin_id: plugin.into(),
        executable: binary(),
        args: vec![],
        working_dir: None,
        max_memory_mb: Some(256),
        restart_policy: RestartPolicy::OnCrash,
        extra_env: temp_env(),
    })
    .await
    .unwrap();

    let health = assert_ok(call(&sup, plugin, "health", json!({})).await, "health");
    assert_eq!(health["backend"], "rdkafka");
    assert_eq!(health["real_kafka"], true);

    let saved = assert_ok(
        call(
            &sup,
            plugin,
            "connection_config_save",
            json!({
                "config": {
                    "name": "local-kafka-replay",
                    "bootstrap_servers": bootstrap,
                    "security_protocol": "PLAINTEXT",
                    "timeout_ms": 8000
                }
            }),
        )
        .await,
        "save config",
    );
    let connection_id = saved["config"]["connection_id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_ok(
        call(
            &sup,
            plugin,
            "connect",
            json!({ "connection_id": connection_id }),
        )
        .await,
        "connect",
    );

    let suffix = uuid::Uuid::new_v4().simple();
    let source_topic = format!("miyo-replay-src-{suffix}");
    let target_topic = format!("miyo-replay-dst-{suffix}");
    for topic in [&source_topic, &target_topic] {
        assert_ok(
            call(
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
            .await,
            "create topic",
        );
    }

    // 1. 在源 Topic 的 Partition 1 生产一条带 Headers 的 JSON 消息，作为待回放原始消息。
    let original_key = "order-replay-001";
    let original_value = r#"{"orderId":"R-001","amount":42.5,"status":"PAID"}"#;
    let original_headers = [
        ("trace-id", "trace-replay-001"),
        ("source", "miyo-replay-test"),
    ];
    let sent = assert_ok(
        call(
            &sup,
            plugin,
            "produce",
            json!({
                "connection_id": connection_id,
                "topic": source_topic,
                "key": original_key,
                "value": original_value,
                "value_format": "json",
                "headers": original_headers
                    .iter()
                    .map(|(k, v)| json!({ "key": k, "value": v }))
                    .collect::<Vec<_>>(),
                "partition": 1,
                "timeout_ms": 10000
            }),
        )
        .await,
        "produce original message",
    );
    assert_eq!(sent["partition"], 1);
    let original_offset = sent["offset"].as_i64().unwrap();
    let original_timestamp = sent["timestamp_ms"].as_i64().unwrap();

    // 2. 通过 Topic 消息查询精确定位这条消息，取得完整 Key / Value / Headers。
    let found = assert_ok(
        call(
            &sup,
            plugin,
            "topic_message_search",
            json!({
                "connection_id": connection_id,
                "topic": source_topic,
                "partition": 1,
                "offset_mode": "offset",
                "start_offset": original_offset,
                "max_records": 1,
                "timeout_ms": 8000
            }),
        )
        .await,
        "topic_message_search",
    );
    let messages = found["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 1);
    let original = &messages[0];
    assert_eq!(original["topic"], source_topic);
    assert_eq!(original["partition"], 1);
    assert_eq!(original["offset"], original_offset);
    assert_eq!(original["key"], original_key);
    assert_eq!(original["value"], original_value);
    assert_eq!(
        headers_of(original),
        vec![
            ("trace-id".to_string(), "trace-replay-001".to_string()),
            ("source".to_string(), "miyo-replay-test".to_string()),
        ]
    );

    // 3. 回放：保留原始 Key / Value / Headers 到目标 Topic，不指定分区（由 Kafka 分配）。
    let replayed = assert_ok(
        call(
            &sup,
            plugin,
            "produce",
            json!({
                "connection_id": connection_id,
                "topic": target_topic,
                "key": original["key"],
                "value": original["value"],
                "value_format": "json",
                "headers": original["headers"],
                "partition": null,
                "timeout_ms": 10000
            }),
        )
        .await,
        "replay to target topic",
    );
    assert_eq!(replayed["topic"], target_topic);
    assert_ne!(replayed["topic"], source_topic);
    assert_eq!(replayed["key"], original_key);
    assert_eq!(replayed["simulated"], false);
    assert!(replayed["partition"].as_i64().unwrap() >= 0);
    assert!(replayed["offset"].as_i64().unwrap() >= 0);
    assert!(replayed["timestamp_ms"].as_i64().unwrap() > 0);
    let replayed_partition = replayed["partition"].as_i64().unwrap();
    let replayed_offset = replayed["offset"].as_i64().unwrap();

    // 4. 通过真实消息查询确认目标 Topic 上的回放消息内容与原始一致。
    let replayed_found = assert_ok(
        call(
            &sup,
            plugin,
            "topic_message_search",
            json!({
                "connection_id": connection_id,
                "topic": target_topic,
                "partition": replayed_partition,
                "offset_mode": "offset",
                "start_offset": replayed_offset,
                "max_records": 1,
                "timeout_ms": 8000
            }),
        )
        .await,
        "search replayed message",
    );
    assert_eq!(replayed_found["messages"].as_array().unwrap().len(), 1);
    let replayed_msg = &replayed_found["messages"][0];
    assert_eq!(replayed_msg["key"], original_key);
    assert_eq!(replayed_msg["value"], original_value);
    assert_eq!(headers_of(replayed_msg), headers_of(original));

    // 5. 指定原始 Partition 回放：原样落到目标 Topic 的 Partition 1。
    let pinned = assert_ok(
        call(
            &sup,
            plugin,
            "produce",
            json!({
                "connection_id": connection_id,
                "topic": target_topic,
                "key": original["key"],
                "value": original["value"],
                "value_format": "json",
                "headers": original["headers"],
                "partition": 1,
                "timeout_ms": 10000
            }),
        )
        .await,
        "replay pinning original partition",
    );
    assert_eq!(pinned["partition"], 1);
    assert_eq!(pinned["key"], original_key);
    assert_eq!(pinned["simulated"], false);

    // 6. 原消息未被修改：源 Topic 的 Key / Value / Headers / Timestamp / Offset 全部保持原样。
    let source_after = assert_ok(
        call(
            &sup,
            plugin,
            "topic_message_search",
            json!({
                "connection_id": connection_id,
                "topic": source_topic,
                "partition": 1,
                "offset_mode": "offset",
                "start_offset": original_offset,
                "max_records": 1,
                "timeout_ms": 8000
            }),
        )
        .await,
        "verify source unchanged",
    );
    let unchanged = &source_after["messages"].as_array().unwrap()[0];
    assert_eq!(unchanged["key"], original_key);
    assert_eq!(unchanged["value"], original_value);
    assert_eq!(unchanged["timestamp_ms"], original_timestamp);
    assert_eq!(headers_of(unchanged), headers_of(original));

    // 7. 回放目标不存在时返回真实错误，不伪造 delivery report。
    let missing = call(
        &sup,
        plugin,
        "produce",
        json!({
            "connection_id": connection_id,
            "topic": format!("miyo-replay-missing-{suffix}"),
            "key": original_key,
            "value": original_value,
            "value_format": "json",
            "headers": [],
            "partition": null,
            "timeout_ms": 1000
        }),
    )
    .await;
    assert_eq!(missing["success"], false);
    assert!(!missing["error"]["message"]
        .as_str()
        .unwrap_or("")
        .is_empty());

    // 清理测试 Topic。
    for topic in [&target_topic, &source_topic] {
        let _ = call(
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
    }
}
