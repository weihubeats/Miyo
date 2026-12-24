//! 真实 Kafka Consumer Lag 历史趋势验收：只读采样、异常增长统计、多集群隔离与重启恢复。
//!
//! 运行：
//! `MIYO_KAFKA_TEST_BOOTSTRAP=127.0.0.1:19092 cargo test --manifest-path plugins/kafka/sidecar/Cargo.toml --test real_kafka_lag_history -- --nocapture`

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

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
        "miyo-kafka-lag-history-{}-{}-{}",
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

async fn produce(
    sup: &Arc<Supervisor>,
    connection_id: &str,
    topic: &str,
    partition: i64,
    seq: i64,
) {
    let response = call(
        sup,
        PLUGIN,
        "produce",
        json!({
            "connection_id": connection_id,
            "topic": topic,
            "key": format!("k-{seq}"),
            "value": json!({ "seq": seq }).to_string(),
            "value_format": "json",
            "partition": partition,
            "timeout_ms": 10000
        }),
    )
    .await;
    assert_ok(response, "produce lag history message");
}

#[tokio::test]
async fn real_kafka_lag_history_samples_stats_isolates_clusters_and_recovers_after_restart() {
    let Ok(bootstrap) = std::env::var("MIYO_KAFKA_TEST_BOOTSTRAP") else {
        eprintln!("跳过真实 Kafka Lag 历史验收：未设置 MIYO_KAFKA_TEST_BOOTSTRAP");
        return;
    };
    let env = temp_env();
    let sink = Arc::new(RecordingSink::default());
    let sup = fast_supervisor(Arc::clone(&sink));
    sup.start(SidecarSpec {
        plugin_id: PLUGIN.into(),
        executable: binary(),
        args: vec![],
        working_dir: None,
        max_memory_mb: Some(256),
        restart_policy: RestartPolicy::OnCrash,
        extra_env: env.clone(),
    })
    .await
    .unwrap();

    let saved = call(
        &sup,
        PLUGIN,
        "connection_config_save",
        json!({
            "config": {
                "name": "local-kafka-lag-history",
                "bootstrap_servers": bootstrap,
                "security_protocol": "PLAINTEXT",
                "timeout_ms": 8000
            }
        }),
    )
    .await;
    let saved = assert_ok(saved, "save config");
    let connection_id = saved["config"]["connection_id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_ok(
        call(
            &sup,
            PLUGIN,
            "connect",
            json!({ "connection_id": connection_id }),
        )
        .await,
        "connect",
    );

    let topic = format!("miyo-lag-history-{}", uuid::Uuid::new_v4().simple());
    let group = format!("miyo-lag-group-{}", uuid::Uuid::new_v4().simple());
    assert_ok(
        call(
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
        .await,
        "create topic",
    );
    for seq in 0..3i64 {
        produce(&sup, &connection_id, &topic, 0, seq).await;
    }

    // 真实 Consumer 加入 Group 并提交 3 条消息，之后保持空闲以产生可控 Lag 增长。
    let consumer: StreamConsumer = ClientConfig::new()
        .set("bootstrap.servers", &bootstrap)
        .set("group.id", &group)
        .set("client.id", "miyo-lag-history-consumer")
        .set("enable.auto.commit", "false")
        .set("auto.offset.reset", "earliest")
        .set("session.timeout.ms", "30000")
        .set("heartbeat.interval.ms", "3000")
        .create()
        .expect("create real lag history consumer");
    consumer.subscribe(&[&topic]).expect("subscribe");
    let (ready_tx, ready_rx) = oneshot::channel::<()>();
    let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
    let consumer_handle = tokio::spawn(async move {
        let mut consumed = 0usize;
        let mut ready_tx = Some(ready_tx);
        loop {
            if consumed >= 3 {
                if let Some(tx) = ready_tx.take() {
                    let _ = tx.send(());
                }
                let _ = stop_rx.await;
                break;
            }
            tokio::select! {
                _ = &mut stop_rx => break,
                message = consumer.recv() => {
                    let message = message.expect("recv lag history message");
                    consumer.commit_message(&message, CommitMode::Sync).expect("commit");
                    consumed += 1;
                }
            }
        }
        let close = tokio::task::spawn_blocking(move || {
            // SAFETY: consumer 在关闭期间仍存活，close 后立即 drop。
            unsafe {
                rdkafka::bindings::rd_kafka_consumer_close(consumer.client().native_ptr());
            }
            drop(consumer);
        });
        let _ = tokio::time::timeout(Duration::from_secs(5), close).await;
    });
    tokio::time::timeout(Duration::from_secs(20), ready_rx)
        .await
        .expect("consumer did not commit 3 messages")
        .expect("ready channel closed");

    // 1) 关注指定 Group（默认不采样任何 Group）。
    let empty = assert_ok(
        call(
            &sup,
            PLUGIN,
            "lag_history_get",
            json!({ "connection_id": connection_id }),
        )
        .await,
        "initial lag history",
    );
    assert_eq!(empty["watched_groups"].as_array().unwrap().len(), 0);
    assert_eq!(empty["groups"].as_array().unwrap().len(), 0);

    assert_ok(
        call(
            &sup,
            PLUGIN,
            "lag_history_watch",
            json!({
                "connection_id": connection_id,
                "group_ids": [group],
                "sample_interval_ms": 300_000
            }),
        )
        .await,
        "watch group",
    );

    // 2) 三次真实采样：Lag 0 → 2 → 5，形成异常增长（仅 p0 有 committed offset）。
    for expected_lag in [0i64, 2, 5] {
        if expected_lag == 2 {
            for seq in 3..5i64 {
                produce(&sup, &connection_id, &topic, 0, seq).await;
            }
        } else if expected_lag == 5 {
            for seq in 5..8i64 {
                produce(&sup, &connection_id, &topic, 0, seq).await;
            }
        }
        let status = assert_ok(
            call(
                &sup,
                PLUGIN,
                "lag_history_sample_now",
                json!({ "connection_id": connection_id, "group_id": group }),
            )
            .await,
            "sample now",
        );
        assert_eq!(status["ok"], true, "status={status}");
        assert_eq!(status["sampled_groups"], 1);
        let history = assert_ok(
            call(
                &sup,
                PLUGIN,
                "lag_history_get",
                json!({ "connection_id": connection_id, "group_id": group }),
            )
            .await,
            "history after sample",
        );
        assert_eq!(
            history["groups"][0]["stats"]["current_lag"], expected_lag,
            "history={history}"
        );
        tokio::time::sleep(Duration::from_millis(1200)).await;
    }

    let history = assert_ok(
        call(
            &sup,
            PLUGIN,
            "lag_history_get",
            json!({ "connection_id": connection_id, "group_id": group }),
        )
        .await,
        "final lag history",
    );
    assert_eq!(history["watched_groups"], json!([group]));
    assert_eq!(history["sample_interval_ms"], 300_000);
    assert_eq!(history["last_sample"]["ok"], true);
    assert!(history["file_size_bytes"].as_u64().unwrap() > 0);
    let series = &history["groups"][0];
    assert_eq!(series["samples"].as_array().unwrap().len(), 3);
    assert_eq!(series["stats"]["sample_count"], 3);
    assert_eq!(series["stats"]["current_lag"], 5);
    assert_eq!(series["stats"]["max_lag"], 5);
    assert_eq!(series["stats"]["delta_lag"], 5);
    assert_eq!(series["stats"]["abnormal_growth"], true);
    assert_eq!(series["stats"]["topics"].as_array().unwrap().len(), 1);
    assert_eq!(series["stats"]["topics"][0]["topic"], topic);
    assert_eq!(series["stats"]["topics"][0]["current_lag"], 5);
    assert_eq!(series["stats"]["partitions"].as_array().unwrap().len(), 2);
    assert_eq!(
        series["samples"][0]["partitions"].as_array().unwrap().len(),
        2
    );

    // 时间范围过滤：极短窗口应只返回最近的少量采样点。
    let narrowed = assert_ok(
        call(
            &sup,
            PLUGIN,
            "lag_history_get",
            json!({ "connection_id": connection_id, "group_id": group, "range_ms": 1500 }),
        )
        .await,
        "range filtered history",
    );
    let narrowed_count = narrowed["groups"][0]["samples"].as_array().unwrap().len();
    assert!(
        narrowed_count >= 1 && narrowed_count < 3,
        "narrowed_count={narrowed_count}"
    );

    // 2.1) 后台采样任务：改为 10s 间隔后，无需任何显式采样 RPC，后台自动追加真实样本。
    assert_ok(
        call(
            &sup,
            PLUGIN,
            "lag_history_watch",
            json!({
                "connection_id": connection_id,
                "group_ids": [group],
                "sample_interval_ms": 10_000
            }),
        )
        .await,
        "switch to 10s interval",
    );
    let mut background_sampled = false;
    let deadline = std::time::Instant::now() + Duration::from_secs(18);
    while std::time::Instant::now() < deadline {
        let current = assert_ok(
            call(
                &sup,
                PLUGIN,
                "lag_history_get",
                json!({ "connection_id": connection_id, "group_id": group }),
            )
            .await,
            "poll background samples",
        );
        if current["groups"][0]["samples"].as_array().unwrap().len() > 3 {
            background_sampled = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(1000)).await;
    }
    assert!(background_sampled, "后台采样任务未在 18s 内追加样本");

    // 3) 多集群隔离：另一个连接看不到本连接的历史与关注列表。
    let other = assert_ok(
        call(
            &sup,
            PLUGIN,
            "connection_config_save",
            json!({
                "config": {
                    "name": "local-kafka-lag-history-other",
                    "bootstrap_servers": bootstrap,
                    "security_protocol": "PLAINTEXT",
                    "timeout_ms": 8000
                }
            }),
        )
        .await,
        "save second config",
    );
    let other_id = other["config"]["connection_id"].as_str().unwrap();
    let isolated = assert_ok(
        call(
            &sup,
            PLUGIN,
            "lag_history_get",
            json!({ "connection_id": other_id }),
        )
        .await,
        "isolated history",
    );
    assert_eq!(isolated["watched_groups"].as_array().unwrap().len(), 0);
    assert_eq!(isolated["groups"].as_array().unwrap().len(), 0);

    // 4) 只读验证：采样不改变 Group 状态、成员与已提交 Offset。
    let detail = assert_ok(
        call(
            &sup,
            PLUGIN,
            "consumer_group_detail",
            json!({ "connection_id": connection_id, "group_id": group }),
        )
        .await,
        "detail after sampling",
    );
    assert_eq!(detail["state"], "Stable");
    assert_eq!(detail["summary"]["member_count"], 1);
    assert_eq!(detail["summary"]["total_committed_offset"], 3);

    // 5) 停止 Sidecar（模拟插件停止），用同一插件数据目录重启，历史与关注列表应恢复。
    sup.stop(PLUGIN).await.unwrap();
    let sup2 = fast_supervisor(Arc::clone(&sink));
    sup2.start(SidecarSpec {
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
    let recovered = assert_ok(
        call(
            &sup2,
            PLUGIN,
            "lag_history_get",
            json!({ "connection_id": connection_id, "group_id": group }),
        )
        .await,
        "history after sidecar restart",
    );
    assert_eq!(recovered["watched_groups"], json!([group]));
    assert!(recovered["groups"][0]["samples"].as_array().unwrap().len() >= 3);
    assert_eq!(recovered["groups"][0]["stats"]["current_lag"], 5);

    // 6) 清理本地历史与 Kafka 资源。
    assert_ok(
        call(
            &sup2,
            PLUGIN,
            "lag_history_clear",
            json!({ "connection_id": connection_id, "group_id": group }),
        )
        .await,
        "clear group history",
    );
    let cleared = assert_ok(
        call(
            &sup2,
            PLUGIN,
            "lag_history_get",
            json!({ "connection_id": connection_id, "group_id": group }),
        )
        .await,
        "history after clear",
    );
    assert_eq!(cleared["watched_groups"].as_array().unwrap().len(), 0);
    assert_eq!(cleared["groups"].as_array().unwrap().len(), 0);

    stop_tx.send(()).unwrap();
    tokio::time::timeout(Duration::from_secs(10), consumer_handle)
        .await
        .expect("consumer did not close in time")
        .expect("consumer task panicked");
    assert_ok(
        call(
            &sup2,
            PLUGIN,
            "connect",
            json!({ "connection_id": connection_id }),
        )
        .await,
        "reconnect after restart",
    );
    assert_ok(
        call(
            &sup2,
            PLUGIN,
            "topic_delete",
            json!({ "connection_id": connection_id, "topic": topic, "confirm": true, "confirm_topic": topic }),
        )
        .await,
        "delete topic",
    );
    for id in [connection_id.as_str(), other_id] {
        assert_ok(
            call(
                &sup2,
                PLUGIN,
                "connection_config_delete",
                json!({ "connection_id": id }),
            )
            .await,
            "delete config",
        );
    }
    sup2.stop(PLUGIN).await.unwrap();
}
