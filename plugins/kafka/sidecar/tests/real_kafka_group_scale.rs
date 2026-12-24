//! 真实 Kafka Consumer Group 规模验收与性能记录（10 / 100 / 1000+ Groups）。
//!
//! 默认无 `MIYO_KAFKA_TEST_BOOTSTRAP` 时跳过；验收时设置环境变量：
//! `MIYO_KAFKA_TEST_BOOTSTRAP=127.0.0.1:19092 cargo test --manifest-path plugins/kafka/sidecar/Cargo.toml --test real_kafka_group_scale -- --nocapture`
//!
//! 会打印 `SCALE_METRICS {json}`，记录列表 / 概览耗时、IPC 次数、响应大小与 Sidecar RSS。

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
        "miyo-kafka-group-scale-e2e-{}-{}-{}",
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
    let bytes = serde_json::to_vec(&response)
        .map(|value| value.len())
        .unwrap_or(0);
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

async fn sidecar_rss_kb(sup: &Arc<Supervisor>) -> Option<u64> {
    let status = sup.status().await;
    let session = status.into_iter().find(|item| item.plugin_id == PLUGIN)?;
    let output = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &session.pid.to_string()])
        .output()
        .ok()?;
    String::from_utf8_lossy(&output.stdout).trim().parse().ok()
}

#[tokio::test]
async fn real_kafka_consumer_group_scale_metrics() {
    let Ok(bootstrap) = std::env::var("MIYO_KAFKA_TEST_BOOTSTRAP") else {
        eprintln!("跳过真实 Kafka Group 规模验收：未设置 MIYO_KAFKA_TEST_BOOTSTRAP");
        return;
    };
    let label =
        std::env::var("MIYO_KAFKA_TEST_SCALE_LABEL").unwrap_or_else(|_| "unknown".to_string());
    let min_groups: usize = std::env::var("MIYO_KAFKA_TEST_MIN_GROUPS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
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
                    "name": "local-kafka-group-scale",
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

    let rss_before = sidecar_rss_kb(&sup).await;

    // IPC 1：轻量 Group 列表（只应调用一次 ListConsumerGroups）。
    let (list_response, list_elapsed, list_bytes) = call(
        &sup,
        "consumer_group_list",
        json!({ "connection_id": connection_id }),
    )
    .await;
    let list_ok = list_response["success"] == true;
    let list_count = if list_ok {
        list_response["data"]["groups"]
            .as_array()
            .map(|items| items.len())
            .unwrap_or(0)
    } else {
        0
    };
    if min_groups > 0 && list_ok {
        assert!(
            list_count >= min_groups,
            "expected >= {min_groups} groups, got {list_count}"
        );
    }

    // IPC 2：Group 概览（当前实现会尝试汇总所有 Group；优化前后对比）。
    let (overview_response, overview_elapsed, overview_bytes) = call(
        &sup,
        "consumer_group_overview",
        json!({ "connection_id": connection_id }),
    )
    .await;
    let overview_ok = overview_response["success"] == true;
    let overview_data = &overview_response["data"];
    let overview_count = if overview_ok {
        overview_data["groups"]
            .as_array()
            .map(|items| items.len())
            .unwrap_or(0)
    } else {
        0
    };
    let overview_failed_groups = if overview_ok {
        overview_data["groups"]
            .as_array()
            .map(|items| items.iter().filter(|item| !item["error"].is_null()).count())
            .unwrap_or(0)
    } else {
        0
    };
    let rss_after = sidecar_rss_kb(&sup).await;

    let progressive_enabled = std::env::var("MIYO_KAFKA_TEST_PROGRESSIVE")
        .map(|value| value == "1")
        .unwrap_or(false);
    let progressive = if progressive_enabled && list_ok {
        let group_ids: Vec<String> = list_response["data"]["groups"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item["group_id"].as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let batches: Vec<Vec<String>> = group_ids.chunks(100).map(|chunk| chunk.to_vec()).collect();
        let started = Instant::now();
        let mut batch_times = Vec::with_capacity(batches.len());
        let mut total_bytes = 0usize;
        let mut returned = 0usize;
        let mut failed_groups = 0usize;
        let mut all_ok = true;
        for batch in &batches {
            let (response, elapsed, bytes) = call(
                &sup,
                "consumer_group_overview",
                json!({ "connection_id": connection_id, "group_ids": batch }),
            )
            .await;
            batch_times.push(elapsed.as_millis() as u64);
            total_bytes += bytes;
            if response["success"] == true {
                let groups = response["data"]["groups"].as_array();
                returned += groups.map(|items| items.len()).unwrap_or(0);
                failed_groups += groups
                    .map(|items| items.iter().filter(|item| !item["error"].is_null()).count())
                    .unwrap_or(0);
            } else {
                all_ok = false;
            }
        }
        Some(json!({
            "ipc": batches.len(),
            "batches": batches.len(),
            "ok": all_ok,
            "count": returned,
            "failed_groups": failed_groups,
            "elapsed_ms": started.elapsed().as_millis(),
            "max_batch_ms": batch_times.into_iter().max().unwrap_or(0),
            "response_bytes": total_bytes,
        }))
    } else {
        None
    };

    let topic_consumers = if let Ok(topic) = std::env::var("MIYO_KAFKA_TEST_TOPIC") {
        let (response, elapsed, bytes) = call(
            &sup,
            "topic_consumers",
            json!({ "connection_id": connection_id, "topic": topic }),
        )
        .await;
        Some(json!({
            "ipc": 1,
            "ok": response["success"] == true,
            "count": response["data"]["groups"].as_array().map(|items| items.len()).unwrap_or(0),
            "partial": response["data"]["partial"].as_bool().unwrap_or(false),
            "failed_group_count": response["data"]["failed_group_count"].as_u64().unwrap_or(0),
            "elapsed_ms": elapsed.as_millis(),
            "response_bytes": bytes,
            "error": response["error"]["message"],
        }))
    } else {
        None
    };

    let metrics = json!({
        "label": label,
        "list": {
            "ipc": 1,
            "ok": list_ok,
            "count": list_count,
            "elapsed_ms": list_elapsed.as_millis(),
            "response_bytes": list_bytes,
        },
        "overview": {
            "ipc": 1,
            "ok": overview_ok,
            "count": overview_count,
            "failed_groups": overview_failed_groups,
            "partial": overview_data["partial"].as_bool().unwrap_or(false),
            "elapsed_ms": overview_elapsed.as_millis(),
            "response_bytes": overview_bytes,
            "error_code": overview_response["error"]["code"],
            "error_message": overview_response["error"]["message"],
        },
        "ipc_total": 2,
        "progressive": progressive,
        "topic_consumers": topic_consumers,
        "rss_before_kb": rss_before,
        "rss_after_kb": rss_after,
        "failure_rate": if overview_ok {
            if overview_count == 0 { 0.0 } else { overview_failed_groups as f64 / overview_count as f64 }
        } else {
            1.0
        },
    });
    println!("SCALE_METRICS {}", serde_json::to_string(&metrics).unwrap());
    let logs = sink.logs.lock().unwrap().clone();
    for line in logs
        .iter()
        .filter(|line| line.contains("概览查询完成") || line.contains("查询完成"))
    {
        println!("SCALE_LOG {line}");
    }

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
