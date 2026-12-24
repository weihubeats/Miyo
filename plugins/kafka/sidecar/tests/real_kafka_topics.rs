//! 真实 Kafka Topic 管理验收（不 mock Kafka，不使用假 Topic）。
//!
//! 默认无 `MIYO_KAFKA_TEST_BOOTSTRAP` 时跳过；验收时设置环境变量：
//! `MIYO_KAFKA_TEST_BOOTSTRAP=127.0.0.1:19092 cargo test --manifest-path plugins/kafka/sidecar/Cargo.toml --test real_kafka_topics -- --nocapture`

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

fn temp_env() -> (Vec<(String, String)>, PathBuf) {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let base = std::env::temp_dir().join(format!(
        "miyo-kafka-topics-e2e-{}-{}-{}",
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

fn assert_error(value: &Value, context: &str, code: &str) -> String {
    assert_eq!(
        value["success"], false,
        "{context} unexpectedly succeeded: {value}"
    );
    assert_eq!(
        value["error"]["code"], code,
        "{context} returned wrong error: {}",
        value["error"]
    );
    let message = value["error"]["message"].as_str().unwrap_or("").to_string();
    assert!(
        !message.is_empty(),
        "{context} returned empty error message"
    );
    message
}

fn config_item<'a>(detail: &'a Value, name: &str) -> Option<&'a Value> {
    detail["configs"]
        .as_array()?
        .iter()
        .find(|item| item["name"] == name)
}

async fn wait_until_topic_missing(
    sup: &Arc<Supervisor>,
    plugin: &str,
    connection_id: &str,
    topic: &str,
) {
    let mut last = Value::Null;
    for _ in 0..20 {
        last = call(
            sup,
            plugin,
            "topic_detail",
            json!({ "connection_id": connection_id, "topic": topic }),
        )
        .await;
        if last["success"] == false && last["error"]["code"] == "TOPIC_NOT_FOUND" {
            return;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    panic!("Topic {topic} 删除后仍然存在：{last}");
}

#[tokio::test]
async fn real_kafka_topic_crud_config_and_partitions() {
    let Ok(bootstrap) = std::env::var("MIYO_KAFKA_TEST_BOOTSTRAP") else {
        eprintln!("跳过真实 Kafka Topic 验收：未设置 MIYO_KAFKA_TEST_BOOTSTRAP");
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
    assert_eq!(health["simulated"], false);

    let saved = call(
        &sup,
        plugin,
        "connection_config_save",
        json!({
            "config": {
                "name": "local-kafka-topic-admin",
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

    // 1. 真实 Topic 列表与不存在 Topic 的错误。
    let listed = call(
        &sup,
        plugin,
        "topic_list",
        json!({ "connection_id": connection_id }),
    )
    .await;
    let listed = assert_ok(&listed, "topic list");
    assert!(listed["topics"].is_array());
    let missing = call(
        &sup,
        plugin,
        "topic_detail",
        json!({ "connection_id": connection_id, "topic": "miyo-definitely-missing-topic" }),
    )
    .await;
    assert_error(&missing, "detail missing topic", "TOPIC_NOT_FOUND");

    // 2. 真实创建：未显式确认被拒绝；确认后携带配置创建。
    let unique = format!("miyo-task4-{}", uuid::Uuid::new_v4().simple());
    let create_params = json!({
        "connection_id": connection_id,
        "name": unique,
        "partitions": 3,
        "replication_factor": 1,
        "configs": {
            "retention.ms": "120000",
            "cleanup.policy": "compact",
            "segment.bytes": "1048576"
        }
    });
    let mut unconfirmed = create_params.clone();
    unconfirmed["confirm"] = json!(false);
    let rejected = call(&sup, plugin, "topic_create", unconfirmed).await;
    assert_error(&rejected, "create without confirm", "CONFIRMATION_REQUIRED");

    let mut confirmed = create_params.clone();
    confirmed["confirm"] = json!(true);
    let created = call(&sup, plugin, "topic_create", confirmed.clone()).await;
    let created = assert_ok(&created, "create topic");
    assert_eq!(created["topic"], unique);
    assert_eq!(created["partitions"], 3);
    assert_eq!(created["replication_factor"], 1);
    assert_eq!(created["config_count"], 3);

    // 重复创建必须返回 Broker 真实错误。
    let duplicate = call(&sup, plugin, "topic_create", confirmed).await;
    assert_eq!(duplicate["success"], false);
    assert!(
        duplicate["error"]["code"] == "TOPIC_ALREADY_EXISTS"
            || duplicate["error"]["code"] == "ADMIN_FAILED",
        "unexpected duplicate error: {}",
        duplicate["error"]
    );
    let duplicate_message = duplicate["error"]["message"].as_str().unwrap_or("");
    assert!(!duplicate_message.is_empty());
    assert!(
        duplicate["error"]["details"]["broker_error"]
            .as_str()
            .is_some_and(|msg| !msg.is_empty()),
        "missing broker_error details: {}",
        duplicate["error"]
    );

    // 3. 列表与详情：分区、Leader、Replica、ISR、配置项。
    let listed = call(
        &sup,
        plugin,
        "topic_list",
        json!({ "connection_id": connection_id }),
    )
    .await;
    let listed = assert_ok(&listed, "topic list after create");
    let summary = listed["topics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["name"] == unique)
        .unwrap_or_else(|| panic!("created topic {unique} missing from list"));
    assert_eq!(summary["partitions"], 3);
    assert_eq!(summary["replication_factor"], 1);
    assert_eq!(summary["internal"], false);

    let detail = call(
        &sup,
        plugin,
        "topic_detail",
        json!({ "connection_id": connection_id, "topic": unique }),
    )
    .await;
    let detail = assert_ok(&detail, "topic detail");
    assert_eq!(detail["name"], unique);
    let partitions = detail["partitions"].as_array().unwrap();
    assert_eq!(partitions.len(), 3);
    for (idx, partition) in partitions.iter().enumerate() {
        assert_eq!(partition["id"], idx);
        assert!(partition["leader"].as_i64().is_some());
        assert_eq!(partition["replicas"].as_array().unwrap().len(), 1);
        assert_eq!(partition["isr"].as_array().unwrap().len(), 1);
        // 真实 Metadata 无错误时不返回 error；不伪造 offline_replicas 字段。
        assert!(partition.get("error").is_none());
        assert!(partition.get("offline_replicas").is_none());
    }
    assert!(!detail["brokers"].as_array().unwrap().is_empty());
    let retention = config_item(detail, "retention.ms").expect("retention.ms config missing");
    assert_eq!(retention["value"], "120000");
    assert_eq!(retention["source"], "DYNAMIC_TOPIC");
    let cleanup = config_item(detail, "cleanup.policy").expect("cleanup.policy config missing");
    assert_eq!(cleanup["value"], "compact");
    let segment = config_item(detail, "segment.bytes").expect("segment.bytes config missing");
    assert_eq!(segment["value"], "1048576");

    // 4. 修改配置：未确认拒绝；保留未修改的动态配置，重置一个，新增一个。
    let update_params = json!({
        "connection_id": connection_id,
        "topic": unique,
        "changes": [
            { "name": "retention.ms", "value": "300000" },
            { "name": "cleanup.policy", "value": null },
            { "name": "max.message.bytes", "value": "2097152" }
        ]
    });
    let mut unconfirmed = update_params.clone();
    unconfirmed["confirm"] = json!(false);
    let rejected = call(&sup, plugin, "topic_update_config", unconfirmed).await;
    assert_error(&rejected, "update without confirm", "CONFIRMATION_REQUIRED");

    let mut confirmed = update_params.clone();
    confirmed["confirm"] = json!(true);
    let updated = call(&sup, plugin, "topic_update_config", confirmed).await;
    let updated = assert_ok(&updated, "update config");
    assert_eq!(updated["topic"], unique);
    assert_eq!(updated["applied"].as_array().unwrap().len(), 3);
    // 保存后必须重新读取 Broker 配置并逐项确认生效。
    assert_eq!(updated["status"], "success");
    assert_eq!(updated["verified"], true);
    let change_results = updated["results"].as_array().unwrap();
    assert_eq!(change_results.len(), 3);
    for result in change_results {
        assert_eq!(result["status"], "applied");
        assert_eq!(result["verified"], true);
    }
    let retention_result = change_results
        .iter()
        .find(|item| item["name"] == "retention.ms")
        .expect("retention.ms result missing");
    assert_eq!(retention_result["before"], "120000");
    assert_eq!(retention_result["after"], "300000");
    assert_eq!(retention_result["after_source"], "DYNAMIC_TOPIC");

    let detail = call(
        &sup,
        plugin,
        "topic_detail",
        json!({ "connection_id": connection_id, "topic": unique }),
    )
    .await;
    let detail = assert_ok(&detail, "detail after config update");
    let retention = config_item(detail, "retention.ms").unwrap();
    assert_eq!(retention["value"], "300000");
    assert_eq!(retention["source"], "DYNAMIC_TOPIC");
    let max_bytes = config_item(detail, "max.message.bytes").unwrap();
    assert_eq!(max_bytes["value"], "2097152");
    assert_eq!(max_bytes["source"], "DYNAMIC_TOPIC");
    // 旧版 AlterConfigs 是整资源替换；未提交的 segment.bytes 不得被重置。
    let segment = config_item(detail, "segment.bytes").unwrap();
    assert_eq!(segment["value"], "1048576");
    assert_eq!(segment["source"], "DYNAMIC_TOPIC");
    // cleanup.policy 重置为 Broker 默认后不再属于动态覆盖。
    let cleanup = config_item(detail, "cleanup.policy").unwrap();
    assert!(
        cleanup["source"] != "DYNAMIC_TOPIC",
        "reset config should no longer be dynamic: {cleanup}"
    );
    assert_eq!(cleanup["value"], "delete");

    // 5. 增加 Partition：不大于当前值被拒绝；确认后真实扩容。
    let rejected = call(
        &sup,
        plugin,
        "topic_add_partitions",
        json!({
            "connection_id": connection_id,
            "topic": unique,
            "new_partition_count": 3,
            "confirm": true
        }),
    )
    .await;
    assert_error(&rejected, "add partitions not greater", "INVALID_REQUEST");

    let rejected = call(
        &sup,
        plugin,
        "topic_add_partitions",
        json!({
            "connection_id": connection_id,
            "topic": unique,
            "new_partition_count": 5,
            "confirm": false
        }),
    )
    .await;
    assert_error(
        &rejected,
        "add partitions without confirm",
        "CONFIRMATION_REQUIRED",
    );

    let added = call(
        &sup,
        plugin,
        "topic_add_partitions",
        json!({
            "connection_id": connection_id,
            "topic": unique,
            "new_partition_count": 5,
            "confirm": true
        }),
    )
    .await;
    let added = assert_ok(&added, "add partitions");
    assert_eq!(added["previous_partitions"], 3);
    assert_eq!(added["new_partitions"], 5);
    let detail = call(
        &sup,
        plugin,
        "topic_detail",
        json!({ "connection_id": connection_id, "topic": unique }),
    )
    .await;
    let detail = assert_ok(&detail, "detail after add partitions");
    assert_eq!(detail["partitions"].as_array().unwrap().len(), 5);

    // 6. 删除 Topic：未确认、名称不匹配均拒绝；正确确认后删除。
    let rejected = call(
        &sup,
        plugin,
        "topic_delete",
        json!({
            "connection_id": connection_id,
            "topic": unique,
            "confirm": false,
            "confirm_topic": unique
        }),
    )
    .await;
    assert_error(&rejected, "delete without confirm", "CONFIRMATION_REQUIRED");
    let rejected = call(
        &sup,
        plugin,
        "topic_delete",
        json!({
            "connection_id": connection_id,
            "topic": unique,
            "confirm": true,
            "confirm_topic": "wrong-topic-name"
        }),
    )
    .await;
    assert_error(
        &rejected,
        "delete with wrong confirm_topic",
        "CONFIRMATION_REQUIRED",
    );
    let deleted = call(
        &sup,
        plugin,
        "topic_delete",
        json!({
            "connection_id": connection_id,
            "topic": unique,
            "confirm": true,
            "confirm_topic": unique
        }),
    )
    .await;
    let deleted = assert_ok(&deleted, "delete topic");
    assert_eq!(deleted["topic"], unique);
    assert_eq!(deleted["deleted"], true);
    wait_until_topic_missing(&sup, plugin, &connection_id, &unique).await;

    let listed = call(
        &sup,
        plugin,
        "topic_list",
        json!({ "connection_id": connection_id }),
    )
    .await;
    let listed = assert_ok(&listed, "topic list after delete");
    assert!(
        listed["topics"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["name"] != unique),
        "deleted topic still present in list"
    );
    let missing = call(
        &sup,
        plugin,
        "topic_delete",
        json!({
            "connection_id": connection_id,
            "topic": unique,
            "confirm": true,
            "confirm_topic": unique
        }),
    )
    .await;
    assert_error(&missing, "delete missing topic", "TOPIC_NOT_FOUND");
    let internal = call(
        &sup,
        plugin,
        "topic_delete",
        json!({
            "connection_id": connection_id,
            "topic": "__miyo-internal-topic",
            "confirm": true,
            "confirm_topic": "__miyo-internal-topic"
        }),
    )
    .await;
    assert_error(&internal, "delete internal topic", "INVALID_REQUEST");

    // 7. 断开并释放资源，清理连接配置。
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
    let configs = call(&sup, plugin, "connection_config_list", json!({})).await;
    let configs = assert_ok(&configs, "config list");
    assert_eq!(configs["connections"].as_array().unwrap().len(), 0);
    sup.stop(plugin).await.unwrap();
}
