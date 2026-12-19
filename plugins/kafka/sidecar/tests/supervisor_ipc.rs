//! Kafka Sidecar 与现有 `miyo-sidecar` Supervisor 的端到端 IPC 验收。
//!
//! 不使用 mock 进程：直接拉起本包 bin `kafka-sidecar`，验证握手、健康检查、
//! 模拟长任务与事件、任务取消、崩溃重启和主动停止后的资源释放。

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use miyo_kafka_sidecar::BACKEND_ENV;
use miyo_sidecar::{
    NoopSink, RestartPolicy, SidecarLifecycle, SidecarPluginEvent, SidecarSpec, Supervisor,
    SupervisorTiming,
};
use serde_json::{json, Value};

fn binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_kafka-sidecar"))
}

fn fast_supervisor() -> Arc<Supervisor> {
    Arc::new(Supervisor::with_timing(
        Arc::new(NoopSink),
        SupervisorTiming {
            heartbeat_interval: Duration::from_millis(200),
            heartbeat_timeout: Duration::from_millis(600),
            handshake_timeout: Duration::from_secs(1),
            restart_backoff_base: Duration::from_millis(200),
        },
    ))
}

fn temp_env() -> Vec<(String, String)> {
    let base = std::env::temp_dir().join(format!(
        "miyo-kafka-sidecar-e2e-{}-{}",
        std::process::id(),
        uuid::Uuid::new_v4().simple()
    ));
    let data = base.join("data");
    let plugin = base.join("plugin");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&plugin).unwrap();
    vec![
        (BACKEND_ENV.to_string(), "simulated".to_string()),
        // 强制 trace 日志：验证 stdout 仅承载协议帧、日志全部走 stderr。
        ("RUST_LOG".to_string(), "trace".to_string()),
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

fn spec(plugin_id: &str, policy: RestartPolicy) -> SidecarSpec {
    SidecarSpec {
        plugin_id: plugin_id.into(),
        executable: binary(),
        args: vec![],
        working_dir: None,
        max_memory_mb: Some(256),
        restart_policy: policy,
        extra_env: temp_env(),
    }
}

async fn next_event(
    events: &mut tokio::sync::broadcast::Receiver<SidecarPluginEvent>,
    expected: &str,
) -> Value {
    loop {
        let event = tokio::time::timeout(Duration::from_secs(3), events.recv())
            .await
            .expect("等待 sidecar 事件超时")
            .unwrap();
        if event.event == expected {
            return event.payload;
        }
    }
}

#[tokio::test]
async fn supervisor_runs_kafka_sidecar_ipc_and_recovers_from_crash() {
    let sup = fast_supervisor();
    let mut lifecycle = sup.subscribe_lifecycle();
    let mut events = sup.subscribe_events();
    let plugin = "com.miyo.kafka";
    sup.start(spec(plugin, RestartPolicy::OnCrash))
        .await
        .unwrap();

    let started = tokio::time::timeout(Duration::from_secs(2), lifecycle.recv())
        .await
        .unwrap()
        .unwrap();
    let first_pid = match started {
        SidecarLifecycle::Started { pid, .. } => pid,
        other => panic!("expected Started, got {other:?}"),
    };

    // health 是真实结果；这里开启显式 simulated 后端验证完整 IPC 与长任务，
    // 真实 Kafka 连接由 real_kafka.rs 验收测试覆盖。
    let health = sup
        .request(plugin, "health", json!({}), Duration::from_secs(5))
        .await
        .unwrap();
    assert_eq!(health["success"], true);
    assert_eq!(health["data"]["backend"], "simulated");
    assert_eq!(health["data"]["protocol_version"], 1);
    assert_eq!(health["data"]["real_kafka"], false);

    let connected = sup
        .request(
            plugin,
            "connect",
            json!({
                "name": "local",
                "bootstrap_servers": "127.0.0.1:9092",
                "password": "s3cret-never-logged"
            }),
            Duration::from_secs(5),
        )
        .await
        .unwrap();
    assert_eq!(connected["success"], true);
    let connection_id = connected["data"]["connection_id"]
        .as_str()
        .unwrap()
        .to_string();

    let consume = sup
        .request(
            plugin,
            "consume_start",
            json!({
                "connection_id": connection_id,
                "topics": ["sim-topic"],
                "poll_interval_ms": 25
            }),
            Duration::from_secs(5),
        )
        .await
        .unwrap();
    assert_eq!(consume["success"], true);
    let task_id = consume["data"]["task_id"].as_str().unwrap().to_string();

    let batch = next_event(&mut events, "consume.batch").await;
    assert_eq!(batch["task_id"], task_id);
    assert_eq!(batch["simulated"], true);

    let cancel = sup
        .request(
            plugin,
            "task_cancel",
            json!({ "task_id": task_id }),
            Duration::from_secs(5),
        )
        .await
        .unwrap();
    assert_eq!(cancel["success"], true);
    let cancelled = next_event(&mut events, "task.cancelled").await;
    assert_eq!(cancelled["task_id"], task_id);

    let health = sup
        .request(plugin, "health", json!({}), Duration::from_secs(5))
        .await
        .unwrap();
    assert_eq!(health["data"]["active_tasks"], 0);

    // 非预期退出：Supervisor 必须发布 Crashed / Restarting / Started 换代，
    // 新进程可继续提供 health（连接与任务均已随旧进程释放）。
    let _ = sup
        .request(plugin, "debug.crash", json!({}), Duration::from_secs(5))
        .await;
    let mut saw_crashed = false;
    let mut saw_restarting = false;
    let mut second_pid = None;
    for _ in 0..10 {
        let event = tokio::time::timeout(Duration::from_secs(3), lifecycle.recv())
            .await
            .unwrap()
            .unwrap();
        match event {
            SidecarLifecycle::Crashed { pid, .. } => {
                assert_eq!(pid, first_pid);
                saw_crashed = true;
            }
            SidecarLifecycle::Restarting { attempt, .. } => {
                assert_eq!(attempt, 1);
                saw_restarting = true;
            }
            SidecarLifecycle::Started { pid, restarts, .. } => {
                assert_ne!(pid, first_pid);
                assert_eq!(restarts, 1);
                second_pid = Some(pid);
                break;
            }
            other => panic!("unexpected lifecycle event: {other:?}"),
        }
    }
    assert!(saw_crashed && saw_restarting);
    let _second_pid = second_pid.expect("restarted sidecar must announce Started");

    let health = sup
        .request(plugin, "health", json!({}), Duration::from_secs(5))
        .await
        .unwrap();
    assert_eq!(health["data"]["connections"], 0);
    assert_eq!(health["data"]["active_tasks"], 0);

    // 主动 stop：即使 restart_policy=on-crash 也不得再被重启。
    sup.stop(plugin).await.unwrap();
    loop {
        let event = tokio::time::timeout(Duration::from_secs(3), lifecycle.recv())
            .await
            .unwrap()
            .unwrap();
        if let SidecarLifecycle::Stopped { plugin_id, .. } = event {
            assert_eq!(plugin_id, plugin);
            break;
        }
    }
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert!(sup.status().await.is_empty());
    assert!(lifecycle.try_recv().is_err(), "stop must not restart");
}
