//! Kafka Overview Dashboard 首页 IPC 与耗时对比（真实 Kafka）。
//!
//! 运行：`MIYO_KAFKA_TEST_BOOTSTRAP=127.0.0.1:19092 cargo test --manifest-path plugins/kafka/sidecar/Cargo.toml --test real_kafka_overview_dashboard -- --nocapture`
//!
//! 对比两套首页首屏加载路径：
//! - before（旧版）：`health` + `topic_list` + `consumer_group_list`（Sidebar 拉取全量列表后计数）；
//! - after（新版）：`health` + `cluster_health`（单次 Metadata 聚合统计，不加载全量列表）；
//! - after-lag-on-demand（新版按需点击 Top N 排行）：`consumer_group_list` + 每批 100 个 Group 的渐进概览。
//!
//! 输出 `OVERVIEW_METRICS {json}`。

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use miyo_sidecar::{RestartPolicy, SidecarSink, SidecarSpec, Supervisor, SupervisorTiming};
use serde_json::{json, Value};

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
        "miyo-kafka-overview-e2e-{}-{}-{}",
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

async fn call(sup: &Arc<Supervisor>, method: &str, params: Value) -> (Value, Duration, usize) {
    let started = Instant::now();
    let response = sup
        .request(PLUGIN, method, params, Duration::from_secs(40))
        .await
        .unwrap_or_else(|err| panic!("{method} transport failed: {err}"));
    let elapsed = started.elapsed();
    let bytes = serde_json::to_vec(&response).map(|v| v.len()).unwrap_or(0);
    (response, elapsed, bytes)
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
async fn real_kafka_overview_dashboard_metrics() {
    let Ok(bootstrap) = std::env::var("MIYO_KAFKA_TEST_BOOTSTRAP") else {
        eprintln!("跳过 Overview Dashboard 实测：未设置 MIYO_KAFKA_TEST_BOOTSTRAP");
        return;
    };
    let sink = Arc::new(RecordingSink::default());
    let sup = fast_supervisor(Arc::clone(&sink));
    let spec = SidecarSpec {
        plugin_id: PLUGIN.into(),
        executable: binary(),
        args: vec![],
        working_dir: None,
        max_memory_mb: Some(256),
        restart_policy: RestartPolicy::OnCrash,
        extra_env: temp_env(),
    };
    sup.start(spec).await.unwrap();

    let saved = sup
        .request(
            PLUGIN,
            "connection_config_save",
            json!({
                "config": {
                    "name": "local-kafka-overview",
                    "bootstrap_servers": bootstrap,
                    "security_protocol": "PLAINTEXT",
                    "timeout_ms": 10000
                }
            }),
            Duration::from_secs(15),
        )
        .await
        .unwrap();
    let saved = assert_ok(&saved, "save config");
    let connection_id = saved["config"]["connection_id"]
        .as_str()
        .unwrap()
        .to_string();
    let connected = sup
        .request(
            PLUGIN,
            "connect",
            json!({ "connection_id": connection_id }),
            Duration::from_secs(35),
        )
        .await
        .unwrap();
    assert_ok(&connected, "connect");

    // 新版首页首屏：Sidecar 健康 + 单次 Metadata 聚合健康快照。
    let before = Instant::now();
    let (health_resp, health_ms, health_bytes) = call(&sup, "health", json!({})).await;
    let (cluster_resp, cluster_ms, cluster_bytes) = call(
        &sup,
        "cluster_health",
        json!({ "connection_id": connection_id }),
    )
    .await;
    assert_eq!(health_resp["success"], true, "health failed");
    let after_data = assert_ok(&cluster_resp, "cluster_health");
    let after_first_screen_ms = before.elapsed().as_millis();

    // 旧版首页首屏：Sidecar 健康 + Sidebar 全量 Topic 列表 + Sidebar 全量 Group 列表。
    let before_start = Instant::now();
    let (health_resp2, health_ms2, health_bytes2) = call(&sup, "health", json!({})).await;
    let (topics_resp, topics_ms, topics_bytes) = call(
        &sup,
        "topic_list",
        json!({ "connection_id": connection_id }),
    )
    .await;
    let (groups_resp, groups_ms, groups_bytes) = call(
        &sup,
        "consumer_group_list",
        json!({ "connection_id": connection_id }),
    )
    .await;
    assert_eq!(health_resp2["success"], true, "health failed");
    let topics_data = assert_ok(&topics_resp, "topic_list");
    let groups_data = assert_ok(&groups_resp, "consumer_group_list");
    let before_first_screen_ms = before_start.elapsed().as_millis();

    // 新版按需加载 Consumer Lag Top N：轻量列表 + 100/批渐进概览。
    let group_ids: Vec<String> = groups_data["groups"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item["group_id"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let batches: Vec<Vec<String>> = group_ids.chunks(100).map(|chunk| chunk.to_vec()).collect();
    let on_demand_start = Instant::now();
    let mut on_demand_bytes = groups_bytes;
    let mut ok_batches = 0usize;
    let mut returned_groups = 0usize;
    let mut max_batch_ms = 0u64;
    for batch in &batches {
        let (resp, elapsed, bytes) = call(
            &sup,
            "consumer_group_overview",
            json!({ "connection_id": connection_id, "group_ids": batch }),
        )
        .await;
        on_demand_bytes += bytes;
        max_batch_ms = max_batch_ms.max(elapsed.as_millis() as u64);
        if resp["success"] == true {
            ok_batches += 1;
            returned_groups += resp["data"]["groups"]
                .as_array()
                .map(|v| v.len())
                .unwrap_or(0);
        }
    }
    let on_demand_ms = on_demand_start.elapsed().as_millis();

    let metrics = json!({
        "before": {
            "ipc": 3,
            "health_ms": health_ms2.as_millis(),
            "health_bytes": health_bytes2,
            "topic_list_ms": topics_ms.as_millis(),
            "topic_list_bytes": topics_bytes,
            "topic_count": topics_data["topics"].as_array().map(|v| v.len()).unwrap_or(0),
            "consumer_group_list_ms": groups_ms.as_millis(),
            "consumer_group_list_bytes": groups_bytes,
            "group_count": groups_data["groups"].as_array().map(|v| v.len()).unwrap_or(0),
            "total_ms": before_first_screen_ms,
            "total_bytes": health_bytes2 + topics_bytes + groups_bytes,
        },
        "after": {
            "ipc": 2,
            "health_ms": health_ms.as_millis(),
            "health_bytes": health_bytes,
            "cluster_health_ms": cluster_ms.as_millis(),
            "cluster_health_bytes": cluster_bytes,
            "broker_count": after_data["brokers"].as_array().map(|v| v.len()).unwrap_or(0),
            "topic_count": after_data["topic_count"],
            "partition_count": after_data["partition_count"],
            "total_ms": after_first_screen_ms,
            "total_bytes": health_bytes + cluster_bytes,
        },
        "after_lag_top_n_on_demand": {
            "ipc": 1 + batches.len(),
            "batches": batches.len(),
            "ok_batches": ok_batches,
            "returned_groups": returned_groups,
            "max_batch_ms": max_batch_ms,
            "total_ms": on_demand_ms,
            "total_bytes": on_demand_bytes,
        },
    });
    println!(
        "OVERVIEW_METRICS {}",
        serde_json::to_string(&metrics).unwrap()
    );

    let disconnected = sup
        .request(
            PLUGIN,
            "disconnect",
            json!({ "connection_id": connection_id }),
            Duration::from_secs(15),
        )
        .await
        .unwrap();
    assert_ok(&disconnected, "disconnect");
    sup.stop(PLUGIN).await.unwrap();
}
