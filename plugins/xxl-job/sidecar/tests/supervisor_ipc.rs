//! XXL-JOB Sidecar 与 Miyo `miyo-sidecar` Supervisor 的端到端 IPC 验收：
//! 握手、健康检查、私有存储、崩溃重启、主动停止。

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use miyo_sidecar::{
    NoopSink, RestartPolicy, SidecarLifecycle, SidecarSpec, Supervisor, SupervisorTiming,
};
use serde_json::json;

fn binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_xxl-job-sidecar"))
}

fn fast_supervisor() -> Arc<Supervisor> {
    Arc::new(Supervisor::with_timing(
        Arc::new(NoopSink),
        SupervisorTiming {
            heartbeat_interval: Duration::from_millis(200),
            heartbeat_timeout: Duration::from_millis(600),
            handshake_timeout: Duration::from_secs(3),
            restart_backoff_base: Duration::from_millis(100),
        },
    ))
}

fn temp_env() -> Vec<(String, String)> {
    let base = std::env::temp_dir().join(format!(
        "miyo-xxl-job-sidecar-e2e-{}-{}",
        std::process::id(),
        uuid::Uuid::new_v4().simple()
    ));
    let data = base.join("data");
    let plugin = base.join("plugin");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&plugin).unwrap();
    vec![
        (
            "MIYO_XXL_JOB_SIDECAR_TEST_MODE".to_string(),
            "1".to_string(),
        ),
        ("MIYO_XXL_JOB_SIDECAR_LOG".to_string(), "debug".to_string()),
        (
            "MIYO_PLUGIN_DATA_DIR".to_string(),
            plugin.to_string_lossy().into_owned(),
        ),
        (
            "MIYO_DATA_DIR".to_string(),
            data.to_string_lossy().into_owned(),
        ),
    ]
}

fn spec(plugin_id: &str, policy: RestartPolicy) -> SidecarSpec {
    SidecarSpec {
        plugin_id: plugin_id.into(),
        executable: binary(),
        args: vec![],
        working_dir: None,
        max_memory_mb: Some(128),
        restart_policy: policy,
        extra_env: temp_env(),
    }
}

#[tokio::test]
async fn supervisor_runs_xxl_job_sidecar_and_recovers_from_crash() {
    let sup = fast_supervisor();
    let mut lifecycle = sup.subscribe_lifecycle();
    let plugin = "com.miyo.xxl-job";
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

    let health = sup
        .request(plugin, "health", json!({}), Duration::from_secs(5))
        .await
        .unwrap();
    assert_eq!(health["success"], true);
    assert_eq!(health["data"]["status"], "ok");
    assert_eq!(health["data"]["protocol_version"], 1);
    assert_eq!(health["data"]["api_version"], 1);
    assert_eq!(health["data"]["storage_ok"], true);

    let admin_list = sup
        .request(plugin, "admin.list", json!({}), Duration::from_secs(5))
        .await
        .unwrap();
    assert_eq!(admin_list["success"], true);
    assert_eq!(admin_list["data"]["instances"], json!([]));

    let saved = sup
        .request(
            plugin,
            "storage.set",
            json!({"key": "xxl.ui.prefs", "value": {"pageSize": 30}}),
            Duration::from_secs(5),
        )
        .await
        .unwrap();
    assert_eq!(saved["success"], true);
    let fetched = sup
        .request(
            plugin,
            "storage.get",
            json!({"key": "xxl.ui.prefs"}),
            Duration::from_secs(5),
        )
        .await
        .unwrap();
    assert_eq!(fetched["data"]["value"]["pageSize"], 30);

    // 仅测试模式可用的 debug.crash：验证 Supervisor 的崩溃重启与重启后续接。
    let _ = sup
        .request(plugin, "debug.crash", json!({}), Duration::from_secs(2))
        .await;

    let mut restarted_pid = None;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while tokio::time::Instant::now() < deadline {
        let event = tokio::time::timeout(Duration::from_secs(2), lifecycle.recv())
            .await
            .unwrap()
            .unwrap();
        if let SidecarLifecycle::Started { pid, .. } = event {
            if pid != first_pid {
                restarted_pid = Some(pid);
                break;
            }
        }
    }
    assert!(restarted_pid.is_some(), "sidecar 应在崩溃后重启并换代");

    let health2 = sup
        .request(plugin, "health", json!({}), Duration::from_secs(5))
        .await
        .unwrap();
    assert_eq!(health2["success"], true);
    assert_eq!(health2["data"]["status"], "ok");

    // 私有存储内容在重启后仍可读取（插件私有数据目录持久化）。
    let fetched2 = sup
        .request(
            plugin,
            "storage.get",
            json!({"key": "xxl.ui.prefs"}),
            Duration::from_secs(5),
        )
        .await
        .unwrap();
    assert_eq!(fetched2["data"]["value"]["pageSize"], 30);

    sup.stop(plugin).await.unwrap();
    assert!(
        sup.status().await.iter().all(|s| s.plugin_id != plugin),
        "停止后不应残留 sidecar 实例"
    );
}
