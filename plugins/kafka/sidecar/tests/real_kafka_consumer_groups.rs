//! 真实 Kafka Consumer Group 验收：运行中的 Consumer Group 状态、成员分配、提交 Offset、LEO、Lag 与进度。
//!
//! 默认无 `MIYO_KAFKA_TEST_BOOTSTRAP` 时跳过；验收时设置环境变量：
//! `MIYO_KAFKA_TEST_BOOTSTRAP=127.0.0.1:19092 cargo test --manifest-path plugins/kafka/sidecar/Cargo.toml --test real_kafka_consumer_groups -- --nocapture`

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use miyo_sidecar::{RestartPolicy, SidecarSink, SidecarSpec, Supervisor, SupervisorTiming};
use rdkafka::consumer::{CommitMode, Consumer, StreamConsumer};
use rdkafka::ClientConfig;
use serde_json::{json, Value};
use tokio::sync::oneshot;

const PLUGIN: &str = "com.miyo.kafka";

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
        "miyo-kafka-groups-e2e-{}-{}-{}",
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

fn partition_row<'a>(detail: &'a Value, topic: &str, partition: i64) -> &'a Value {
    detail["offsets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["topic"] == topic && row["partition"] == partition)
        .unwrap_or_else(|| panic!("missing offset row for {topic}[{partition}]: {detail}"))
}

fn has_assigned_partition(detail: &Value, topic: &str, partition: i64) -> bool {
    detail["members"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|member| member["assigned_partitions"].as_array().unwrap())
        .any(|assigned| assigned["topic"] == topic && assigned["partition"] == partition)
}

async fn produce(
    sup: &Arc<Supervisor>,
    connection_id: &str,
    topic: &str,
    partition: i64,
    seq: i64,
) {
    let produced = call(
        sup,
        PLUGIN,
        "produce",
        json!({
            "connection_id": connection_id,
            "topic": topic,
            "key": format!("k-{seq}"),
            "value": json!({ "seq": seq }).to_string(),
            "value_format": "json",
            "headers": [{ "key": "seq", "value": seq.to_string() }],
            "partition": partition,
            "timeout_ms": 10000
        }),
    )
    .await;
    let produced = assert_ok(&produced, "produce group test message");
    assert_eq!(produced["partition"], partition);
}

#[tokio::test]
async fn real_kafka_consumer_group_reports_state_members_offsets_leo_and_lag() {
    let Ok(bootstrap) = std::env::var("MIYO_KAFKA_TEST_BOOTSTRAP") else {
        eprintln!("跳过真实 Kafka Consumer Group 验收：未设置 MIYO_KAFKA_TEST_BOOTSTRAP");
        return;
    };
    let sink = Arc::new(RecordingSink::default());
    let sup = fast_supervisor(sink);
    sup.start(SidecarSpec {
        plugin_id: PLUGIN.into(),
        executable: binary(),
        args: vec![],
        working_dir: None,
        max_memory_mb: Some(256),
        restart_policy: RestartPolicy::OnCrash,
        extra_env: temp_env(),
    })
    .await
    .unwrap();

    let saved = call(
        &sup,
        PLUGIN,
        "connection_config_save",
        json!({
            "config": {
                "name": "local-kafka-groups",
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
        PLUGIN,
        "connect",
        json!({ "connection_id": connection_id }),
    )
    .await;
    assert_ok(&connected, "connect");

    let topic = format!("miyo-groups-{}", uuid::Uuid::new_v4().simple());
    let group = format!("miyo-group-{}", uuid::Uuid::new_v4().simple());
    let created = call(
        &sup,
        PLUGIN,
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

    // 写入 5 + 3 条消息，作为运行中 Consumer Group 的初始 LEO。
    for seq in 0..5i64 {
        produce(&sup, &connection_id, &topic, 0, seq).await;
    }
    for seq in 5..8i64 {
        produce(&sup, &connection_id, &topic, 1, seq).await;
    }

    // 启动真实 Kafka Consumer，订阅 Topic，提交 8 条消息后停止 poll，但保持 Consumer 存活，
    // 使 group 在查询期间维持 Stable 成员状态且 committed offset 不再前进。
    let consumer: StreamConsumer = ClientConfig::new()
        .set("bootstrap.servers", &bootstrap)
        .set("group.id", &group)
        .set("client.id", "miyo-task7-group-consumer")
        .set("enable.auto.commit", "false")
        .set("auto.offset.reset", "earliest")
        .set("session.timeout.ms", "30000")
        .set("heartbeat.interval.ms", "3000")
        .create()
        .expect("create real group consumer");
    consumer
        .subscribe(&[&topic])
        .expect("subscribe real group consumer");
    let (ready_tx, ready_rx) = oneshot::channel::<()>();
    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
    let consumer_handle = tokio::spawn(async move {
        let mut consumed = 0usize;
        let mut ready_tx = Some(ready_tx);
        loop {
            if consumed >= 8 {
                if let Some(tx) = ready_tx.take() {
                    let _ = tx.send(());
                }
                let _ = stop_rx.await;
                break;
            }
            tokio::select! {
                _ = &mut stop_rx => break,
                message = consumer.recv() => {
                    match message {
                        Ok(message) => {
                            consumer
                                .commit_message(&message, CommitMode::Sync)
                                .expect("commit real group message");
                            consumed += 1;
                        }
                        Err(err) => panic!("real group consumer recv failed: {err}"),
                    }
                }
            }
        }
        // 显式 close 后 drop，避免测试结束时 Consumer Drop 等待过久。
        let close = tokio::task::spawn_blocking(move || {
            let ptr = consumer.client().native_ptr();
            // SAFETY: consumer 在关闭期间仍存活，close 后立即 drop。
            unsafe {
                rdkafka::bindings::rd_kafka_consumer_close(ptr);
            }
            drop(consumer);
        });
        let _ = tokio::time::timeout(Duration::from_secs(5), close).await;
    });
    tokio::time::timeout(Duration::from_secs(20), ready_rx)
        .await
        .expect("group consumer did not consume 8 messages in time")
        .expect("group consumer ready channel closed");

    // 等待 Group 进入 Stable（consume 第一条消息后通常已 Stable）。
    let deadline = Instant::now() + Duration::from_secs(15);
    let detail = loop {
        let response = call(
            &sup,
            PLUGIN,
            "consumer_group_detail",
            json!({ "connection_id": connection_id, "group_id": group }),
        )
        .await;
        let data = assert_ok(&response, "detail running group");
        if data["state"] == "Stable" {
            break data.clone();
        }
        if Instant::now() >= deadline {
            panic!("group did not become Stable in time: {data}");
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    };

    // 2) 列表包含该 Group，并报告真实状态 / 类型。
    let listed = call(
        &sup,
        PLUGIN,
        "consumer_group_list",
        json!({ "connection_id": connection_id }),
    )
    .await;
    let listed = assert_ok(&listed, "list consumer groups");
    assert_eq!(listed["simulated"], false);
    assert!(listed["queried_at_ms"].as_i64().unwrap() > 0);
    let group_entry = listed["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["group_id"] == group)
        .unwrap_or_else(|| panic!("running group not found in list: {listed}"));
    assert_eq!(group_entry["state"], "Stable");
    assert_eq!(group_entry["simple_consumer_group"], false);
    assert!(!group_entry["group_type"].as_str().unwrap().is_empty());
    assert_eq!(group_entry["simulated"], false);

    // 3) 运行中 Group 详情：状态、成员、分配、提交 Offset、LEO、Lag、进度。
    assert_eq!(detail["group_id"], group);
    assert_eq!(detail["simulated"], false);
    assert_eq!(detail["simple_consumer_group"], false);
    assert_eq!(detail["summary"]["member_count"], 1);
    assert_eq!(detail["summary"]["assigned_partition_count"], 2);
    assert_eq!(detail["summary"]["committed_partition_count"], 2);
    assert_eq!(detail["summary"]["total_committed_offset"], 8);
    assert_eq!(detail["summary"]["total_log_end_offset"], 8);
    assert_eq!(detail["summary"]["total_lag"], 0);
    let progress = detail["summary"]["progress_percent"].as_f64().unwrap();
    assert!((progress - 100.0).abs() < 0.01, "progress={progress}");
    assert!(detail["coordinator"].is_object());
    assert!(!detail["coordinator"]["host"].as_str().unwrap().is_empty());
    assert!(detail["coordinator"]["port"].as_u64().unwrap() > 0);

    let members = detail["members"].as_array().unwrap();
    assert_eq!(members.len(), 1);
    assert_eq!(members[0]["client_id"], "miyo-task7-group-consumer");
    assert!(!members[0]["member_id"].as_str().unwrap().is_empty());
    assert!(!members[0]["client_host"].as_str().unwrap().is_empty());
    assert!(has_assigned_partition(&detail, &topic, 0));
    assert!(has_assigned_partition(&detail, &topic, 1));

    let p0 = partition_row(&detail, &topic, 0);
    assert_eq!(p0["committed_offset"], 5);
    assert_eq!(p0["log_end_offset"], 5);
    assert_eq!(p0["lag"], 0);
    assert_eq!(p0["assigned"], true);
    assert!(p0["error"].is_null());
    let p1 = partition_row(&detail, &topic, 1);
    assert_eq!(p1["committed_offset"], 3);
    assert_eq!(p1["log_end_offset"], 3);
    assert_eq!(p1["lag"], 0);
    assert_eq!(p1["assigned"], true);
    assert!(p1["error"].is_null());

    // 4) 写入新消息但 Consumer 不再 poll：LEO 增长、committed 不变、Lag 正确。
    for seq in 8..10i64 {
        produce(&sup, &connection_id, &topic, 0, seq).await;
    }
    produce(&sup, &connection_id, &topic, 1, 10).await;
    let detail = call(
        &sup,
        PLUGIN,
        "consumer_group_detail",
        json!({ "connection_id": connection_id, "group_id": group }),
    )
    .await;
    let detail = assert_ok(&detail, "detail group with lag");
    assert_eq!(detail["state"], "Stable");
    assert_eq!(detail["summary"]["total_committed_offset"], 8);
    assert_eq!(detail["summary"]["total_log_end_offset"], 11);
    assert_eq!(detail["summary"]["total_lag"], 3);
    let progress = detail["summary"]["progress_percent"].as_f64().unwrap();
    assert!(
        (72.0..=73.0).contains(&progress),
        "progress={progress}, detail={detail}"
    );
    let p0 = partition_row(detail, &topic, 0);
    assert_eq!(p0["committed_offset"], 5);
    assert_eq!(p0["log_end_offset"], 7);
    assert_eq!(p0["lag"], 2);
    let p1 = partition_row(detail, &topic, 1);
    assert_eq!(p1["committed_offset"], 3);
    assert_eq!(p1["log_end_offset"], 4);
    assert_eq!(p1["lag"], 1);

    // 查询本身不改变 Group 状态 / 成员 / 提交 Offset。
    let again = call(
        &sup,
        PLUGIN,
        "consumer_group_detail",
        json!({ "connection_id": connection_id, "group_id": group }),
    )
    .await;
    let again = assert_ok(&again, "repeat group detail");
    assert_eq!(again["state"], "Stable");
    assert_eq!(again["summary"]["member_count"], 1);
    assert_eq!(again["summary"]["total_committed_offset"], 8);
    assert_eq!(again["summary"]["total_lag"], 3);
    assert_eq!(partition_row(again, &topic, 0)["committed_offset"], 5);

    // 4.0) 概览（只读）：成员数 / Topic 数 / Lag / 无活跃消费者分区数，用于排障工作台列表。
    let overview = call(
        &sup,
        PLUGIN,
        "consumer_group_overview",
        json!({ "connection_id": connection_id }),
    )
    .await;
    let overview = assert_ok(&overview, "consumer group overview with lag");
    assert_eq!(overview["simulated"], false);
    let overview_group = overview["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["group_id"] == group)
        .unwrap_or_else(|| panic!("running group missing from overview: {overview}"));
    assert_eq!(overview_group["state"], "Stable");
    assert_eq!(overview_group["member_count"], 1);
    assert_eq!(overview_group["topic_count"], 1);
    assert_eq!(overview_group["partition_count"], 2);
    assert_eq!(overview_group["assigned_partition_count"], 2);
    assert_eq!(overview_group["unassigned_partition_count"], 0);
    assert_eq!(overview_group["lagging_partition_count"], 2);
    assert_eq!(overview_group["total_lag"], 3);
    assert_eq!(overview_group["max_lag"], 2);

    // 4.1) Topic 下的 Consumer Groups：只返回本 Topic 的成员分配与 Offset。
    let topic_groups = call(
        &sup,
        PLUGIN,
        "topic_consumers",
        json!({ "connection_id": connection_id, "topic": topic }),
    )
    .await;
    let topic_groups = assert_ok(&topic_groups, "topic consumers");
    assert_eq!(topic_groups["topic"], topic);
    let topic_group = topic_groups["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["group_id"] == group)
        .unwrap_or_else(|| panic!("running group missing from topic consumers: {topic_groups}"));
    assert_eq!(topic_group["state"], "Stable");
    assert_eq!(topic_group["member_count"], 1);
    assert_eq!(topic_group["topic_member_count"], 1);
    assert_eq!(topic_group["assigned_partition_count"], 2);
    assert_eq!(topic_group["committed_partition_count"], 2);
    assert_eq!(topic_group["total_lag"], 3);
    assert_eq!(topic_group["max_lag"], 2);
    let topic_members = topic_group["members"].as_array().unwrap();
    assert_eq!(topic_members.len(), 1);
    assert_eq!(topic_members[0]["client_id"], "miyo-task7-group-consumer");
    let topic_p0 = topic_group["offsets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["partition"] == 0)
        .unwrap();
    assert_eq!(topic_p0["committed_offset"], 5);
    assert_eq!(topic_p0["log_end_offset"], 7);
    assert_eq!(topic_p0["lag"], 2);
    assert_eq!(topic_p0["assigned"], true);

    // 4.2) 消息检索：按 Key 中的业务 messageId 过滤，按 Partition + Offset 精确定位。
    let filtered_messages = call(
        &sup,
        PLUGIN,
        "topic_message_search",
        json!({
            "connection_id": connection_id,
            "topic": topic,
            "message_id": "k-8",
            "offset_mode": "latest",
            "max_records": 100
        }),
    )
    .await;
    let filtered_messages = assert_ok(&filtered_messages, "message search by id");
    assert_eq!(filtered_messages["matched"], 1);
    assert_eq!(filtered_messages["truncated"], false);
    let matched = &filtered_messages["messages"][0];
    assert_eq!(matched["partition"], 0);
    assert_eq!(matched["offset"], 5);
    assert_eq!(matched["key"], "k-8");
    assert!(filtered_messages["scanned"].as_u64().unwrap() >= 11);

    let no_match = call(
        &sup,
        PLUGIN,
        "topic_message_search",
        json!({
            "connection_id": connection_id,
            "topic": topic,
            "message_id": "miyo-no-such-message-id",
            "offset_mode": "latest",
            "max_records": 100
        }),
    )
    .await;
    let no_match = assert_ok(&no_match, "message search without match");
    assert_eq!(no_match["matched"], 0);
    assert_eq!(no_match["messages"].as_array().unwrap().len(), 0);
    assert!(no_match["scanned"].as_u64().unwrap() >= 11);

    let earliest = call(
        &sup,
        PLUGIN,
        "topic_message_search",
        json!({
            "connection_id": connection_id,
            "topic": topic,
            "offset_mode": "earliest",
            "max_records": 2
        }),
    )
    .await;
    let earliest = assert_ok(&earliest, "earliest message search");
    assert_eq!(earliest["messages"].as_array().unwrap().len(), 2);
    assert_eq!(earliest["matched"], 2);
    assert_eq!(earliest["truncated"], true);
    assert!(earliest["scanned"].as_u64().unwrap() >= 3);

    let exact_message = call(
        &sup,
        PLUGIN,
        "topic_message_search",
        json!({
            "connection_id": connection_id,
            "topic": topic,
            "partition": 0,
            "offset_mode": "offset",
            "start_offset": 0,
            "max_records": 1
        }),
    )
    .await;
    let exact_message = assert_ok(&exact_message, "message lookup by offset");
    assert_eq!(exact_message["messages"].as_array().unwrap().len(), 1);
    assert_eq!(exact_message["messages"][0]["offset"], 0);
    assert_eq!(exact_message["messages"][0]["key"], "k-0");

    // 4.3) 某条消息在各 Consumer Group 中的提交进度推断。
    let before = call(
        &sup,
        PLUGIN,
        "message_consumers",
        json!({
            "connection_id": connection_id,
            "topic": topic,
            "partition": 0,
            "offset": 4
        }),
    )
    .await;
    let before = assert_ok(&before, "message consumers before commit");
    assert_eq!(before["partition"], 0);
    assert_eq!(before["offset"], 4);
    let before_group = before["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["group_id"] == group)
        .unwrap_or_else(|| panic!("group missing from message consumers: {before}"));
    assert_eq!(before_group["committed_offset"], 5);
    assert_eq!(before_group["status"], "consumed");
    assert_eq!(before_group["assigned"], true);
    assert_eq!(before_group["members"].as_array().unwrap().len(), 1);

    let at_commit = call(
        &sup,
        PLUGIN,
        "message_consumers",
        json!({
            "connection_id": connection_id,
            "topic": topic,
            "partition": 0,
            "offset": 5
        }),
    )
    .await;
    let at_commit = assert_ok(&at_commit, "message consumers at commit");
    let at_group = &at_commit["groups"][0];
    assert_eq!(at_group["group_id"], group);
    assert_eq!(at_group["committed_offset"], 5);
    assert_eq!(at_group["status"], "pending");

    let ahead = call(
        &sup,
        PLUGIN,
        "message_consumers",
        json!({
            "connection_id": connection_id,
            "topic": topic,
            "partition": 0,
            "offset": 6
        }),
    )
    .await;
    let ahead = assert_ok(&ahead, "message consumers ahead of commit");
    let ahead_group = ahead["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["group_id"] == group)
        .unwrap();
    assert_eq!(ahead_group["committed_offset"], 5);
    assert_eq!(ahead_group["status"], "behind");
    assert_eq!(ahead_group["log_end_offset"], 7);
    assert_eq!(ahead_group["lag"], 2);

    // 5) 停止 Consumer：Group 变为 Empty，成员清空，但已提交 Offset 与 Lag 仍可查询。
    stop_tx.send(()).unwrap();
    tokio::time::timeout(Duration::from_secs(10), consumer_handle)
        .await
        .expect("group consumer did not close in time")
        .expect("group consumer task panicked");

    let deadline = Instant::now() + Duration::from_secs(15);
    let empty_detail = loop {
        let response = call(
            &sup,
            PLUGIN,
            "consumer_group_detail",
            json!({ "connection_id": connection_id, "group_id": group }),
        )
        .await;
        let data = assert_ok(&response, "detail stopped group");
        if data["state"] == "Empty" && data["members"].as_array().unwrap().is_empty() {
            break data.clone();
        }
        if Instant::now() >= deadline {
            panic!("group did not become Empty after consumer close: {data}");
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    };
    assert_eq!(empty_detail["summary"]["member_count"], 0);
    assert_eq!(empty_detail["summary"]["assigned_partition_count"], 0);
    assert_eq!(empty_detail["summary"]["committed_partition_count"], 2);
    assert_eq!(empty_detail["summary"]["total_committed_offset"], 8);
    assert_eq!(empty_detail["summary"]["total_log_end_offset"], 11);
    assert_eq!(empty_detail["summary"]["total_lag"], 3);
    let p0 = partition_row(&empty_detail, &topic, 0);
    assert_eq!(p0["committed_offset"], 5);
    assert_eq!(p0["log_end_offset"], 7);
    assert_eq!(p0["lag"], 2);
    assert_eq!(p0["assigned"], false);

    // Topic 消费者在 Group 空闲后仍可见（历史已提交 Offset），但不再有活跃成员分配。
    let topic_groups = call(
        &sup,
        PLUGIN,
        "topic_consumers",
        json!({ "connection_id": connection_id, "topic": topic }),
    )
    .await;
    let topic_groups = assert_ok(&topic_groups, "topic consumers after stop");
    let topic_group = topic_groups["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["group_id"] == group)
        .unwrap_or_else(|| panic!("empty group missing from topic consumers: {topic_groups}"));
    assert_eq!(topic_group["state"], "Empty");
    assert_eq!(topic_group["topic_member_count"], 0);
    assert_eq!(topic_group["assigned_partition_count"], 0);
    assert_eq!(topic_group["committed_partition_count"], 2);
    assert_eq!(topic_group["total_lag"], 3);
    assert_eq!(topic_group["members"].as_array().unwrap().len(), 0);

    let overview = call(
        &sup,
        PLUGIN,
        "consumer_group_overview",
        json!({ "connection_id": connection_id }),
    )
    .await;
    let overview = assert_ok(&overview, "overview after stop");
    let overview_group = overview["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["group_id"] == group)
        .unwrap_or_else(|| panic!("empty group missing from overview: {overview}"));
    assert_eq!(overview_group["state"], "Empty");
    assert_eq!(overview_group["member_count"], 0);
    assert_eq!(overview_group["topic_count"], 1);
    assert_eq!(overview_group["assigned_partition_count"], 0);
    assert_eq!(overview_group["unassigned_partition_count"], 2);
    assert_eq!(overview_group["lagging_partition_count"], 2);
    assert_eq!(overview_group["total_lag"], 3);

    let listed = call(
        &sup,
        PLUGIN,
        "consumer_group_list",
        json!({ "connection_id": connection_id }),
    )
    .await;
    let listed = assert_ok(&listed, "list after stop");
    let group_entry = listed["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["group_id"] == group)
        .unwrap_or_else(|| panic!("empty group not found in list: {listed}"));
    assert_eq!(group_entry["state"], "Empty");

    // 6) 不存在的 Group：返回 GROUP_NOT_FOUND，不伪造空详情。
    let missing = call(
        &sup,
        PLUGIN,
        "consumer_group_detail",
        json!({
            "connection_id": connection_id,
            "group_id": format!("miyo-missing-group-{}", uuid::Uuid::new_v4().simple())
        }),
    )
    .await;
    assert_error(&missing, "missing group detail", "GROUP_NOT_FOUND");

    // 7) 清理。
    let deleted = call(
        &sup,
        PLUGIN,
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
        PLUGIN,
        "disconnect",
        json!({ "connection_id": connection_id }),
    )
    .await;
    assert_ok(&disconnected, "disconnect");
    let removed = call(
        &sup,
        PLUGIN,
        "connection_config_delete",
        json!({ "connection_id": connection_id }),
    )
    .await;
    assert_ok(&removed, "delete config");
    sup.stop(PLUGIN).await.unwrap();
}
