//! 真实 Kafka 连接验收（不 mock Kafka）。
//!
//! 默认无 `MIYO_KAFKA_TEST_BOOTSTRAP` 时跳过，方便无 Kafka 环境执行 `cargo test`；
//! 验收时设置环境变量后运行：
//! `MIYO_KAFKA_TEST_BOOTSTRAP=127.0.0.1:19092 cargo test --manifest-path plugins/kafka/sidecar/Cargo.toml --test real_kafka -- --nocapture`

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
        "miyo-kafka-real-e2e-{}-{}-{}",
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
async fn real_kafka_connect_disconnect_reconnect_and_config_lifecycle() {
    let Ok(bootstrap) = std::env::var("MIYO_KAFKA_TEST_BOOTSTRAP") else {
        eprintln!("跳过真实 Kafka 验收：未设置 MIYO_KAFKA_TEST_BOOTSTRAP");
        return;
    };
    let sink = Arc::new(RecordingSink::default());
    let sup = fast_supervisor(sink.clone());
    let plugin = "com.miyo.kafka";
    let (env, plugin_dir) = temp_env();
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
    assert_eq!(health["connections"], 0);

    // 1. 新建 PLAINTEXT 连接配置（保存后自动成为默认）。
    let saved = call(
        &sup,
        plugin,
        "connection_config_save",
        json!({
            "config": {
                "name": "local-kafka",
                "bootstrap_servers": bootstrap,
                "security_protocol": "PLAINTEXT",
                "timeout_ms": 5000
            }
        }),
    )
    .await;
    let saved = assert_ok(&saved, "save config");
    let conn_id = saved["config"]["connection_id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(saved["config"]["is_default"], true);
    assert_eq!(saved["config"]["runtime"], Value::Null);

    // 2. 测试连接：真实拉取元数据，不建立持久运行实例。
    let tested = call(
        &sup,
        plugin,
        "connection_test",
        json!({ "connection_id": conn_id }),
    )
    .await;
    let tested = assert_ok(&tested, "test connection");
    assert_eq!(tested["ok"], true);
    assert_eq!(tested["simulated"], false);
    assert!(!tested["brokers"].as_array().unwrap().is_empty());
    assert!(tested["latency_ms"].as_u64().unwrap() < 30_000);

    // 3. 连接 → 状态 → Broker 元数据。
    let connected = call(&sup, plugin, "connect", json!({ "connection_id": conn_id })).await;
    let connected = assert_ok(&connected, "connect");
    assert_eq!(connected["state"], "connected");
    assert_eq!(connected["simulated"], false);
    let brokers = connected["brokers"].as_array().unwrap();
    assert!(!brokers.is_empty());
    assert_eq!(brokers[0]["simulated"], false);
    let expected_port: u16 = bootstrap
        .rsplit(':')
        .next()
        .and_then(|p| p.parse().ok())
        .unwrap_or(0);
    assert!(brokers.iter().any(|b| b["port"] == expected_port));

    let status = call(
        &sup,
        plugin,
        "connection_status",
        json!({ "connection_id": conn_id }),
    )
    .await;
    let status = assert_ok(&status, "status");
    assert_eq!(status["state"], "connected");
    assert_eq!(status["active_consumers"], 0);
    assert!(!status["brokers"].as_array().unwrap().is_empty());

    let metadata = call(
        &sup,
        plugin,
        "cluster_metadata",
        json!({ "connection_id": conn_id, "topics": [] }),
    )
    .await;
    let metadata = assert_ok(&metadata, "metadata");
    assert_eq!(metadata["simulated"], false);
    assert!(!metadata["brokers"].as_array().unwrap().is_empty());

    let listed = call(&sup, plugin, "connection_config_list", json!({})).await;
    let listed = assert_ok(&listed, "list configs");
    assert_eq!(listed["connections"][0]["runtime"]["state"], "connected");
    let health = call(&sup, plugin, "health", json!({})).await;
    assert_eq!(assert_ok(&health, "health")["connections"], 1);

    // 4. 断开 → 资源释放 → 状态回到未连接 → 重新连接。
    let disconnected = call(
        &sup,
        plugin,
        "disconnect",
        json!({ "connection_id": conn_id }),
    )
    .await;
    let disconnected = assert_ok(&disconnected, "disconnect");
    assert_eq!(disconnected["disconnected"], true);
    assert_eq!(disconnected["cancelled_tasks"], 0);
    let health = call(&sup, plugin, "health", json!({})).await;
    assert_eq!(
        assert_ok(&health, "health after disconnect")["connections"],
        0
    );
    let status = call(
        &sup,
        plugin,
        "connection_status",
        json!({ "connection_id": conn_id }),
    )
    .await;
    assert_eq!(
        assert_ok(&status, "status after disconnect")["state"],
        "disconnected"
    );

    let reconnected = call(&sup, plugin, "connect", json!({ "connection_id": conn_id })).await;
    assert_eq!(assert_ok(&reconnected, "reconnect")["state"], "connected");
    let disconnected = call(
        &sup,
        plugin,
        "disconnect",
        json!({ "connection_id": conn_id }),
    )
    .await;
    assert_ok(&disconnected, "disconnect again");

    // 5. 复制 / 设为默认 / 删除。
    let copied = call(
        &sup,
        plugin,
        "connection_config_duplicate",
        json!({ "connection_id": conn_id, "name": "local-kafka-copy" }),
    )
    .await;
    let copied = assert_ok(&copied, "duplicate");
    let copy_id = copied["connection_id"].as_str().unwrap().to_string();
    assert_ne!(copy_id, conn_id);
    let defaulted = call(
        &sup,
        plugin,
        "connection_config_set_default",
        json!({ "connection_id": copy_id }),
    )
    .await;
    assert_eq!(
        assert_ok(&defaulted, "set default")["default_connection_id"],
        copy_id
    );
    let deleted = call(
        &sup,
        plugin,
        "connection_config_delete",
        json!({ "connection_id": copy_id }),
    )
    .await;
    assert_ok(&deleted, "delete copy");

    // 6. 连接仍运行时删除：后端释放客户端并移除配置。
    let connected = call(&sup, plugin, "connect", json!({ "connection_id": conn_id })).await;
    assert_ok(&connected, "connect for delete");
    let deleted = call(
        &sup,
        plugin,
        "connection_config_delete",
        json!({ "connection_id": conn_id }),
    )
    .await;
    let deleted = assert_ok(&deleted, "delete running config");
    assert_eq!(deleted["disconnected"], true);
    let health = call(&sup, plugin, "health", json!({})).await;
    assert_eq!(assert_ok(&health, "health after delete")["connections"], 0);

    // 7. 失败原因可读，且不包含密码 / 私钥。
    let bad = call(
        &sup,
        plugin,
        "connection_config_save",
        json!({
            "config": {
                "name": "unreachable",
                "bootstrap_servers": "127.0.0.1:1",
                "security_protocol": "PLAINTEXT",
                "timeout_ms": 1000
            }
        }),
    )
    .await;
    let bad = assert_ok(&bad, "save unreachable");
    let bad_id = bad["config"]["connection_id"].as_str().unwrap().to_string();
    let failed = call(&sup, plugin, "connect", json!({ "connection_id": bad_id })).await;
    assert_eq!(failed["success"], false);
    assert_eq!(failed["error"]["code"], "CONNECTION_FAILED");
    assert!(!failed["error"]["message"].as_str().unwrap().is_empty());
    let listed = call(&sup, plugin, "connection_config_list", json!({})).await;
    let listed = assert_ok(&listed, "list after failure");
    let bad_entry = listed["connections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["connection_id"] == bad_id)
        .unwrap();
    assert_eq!(bad_entry["runtime"]["state"], "error");
    assert!(bad_entry["runtime"]["last_error"].as_str().is_some());
    let deleted = call(
        &sup,
        plugin,
        "connection_config_delete",
        json!({ "connection_id": bad_id }),
    )
    .await;
    assert_ok(&deleted, "delete unreachable");

    // 8. SASL 错误凭据失败：凭据不落明文、不进响应与日志。
    let secret = "s3cret-password-never-log";
    let sasl = call(
        &sup,
        plugin,
        "connection_config_save",
        json!({
            "config": {
                "name": "bad-sasl",
                "bootstrap_servers": bootstrap,
                "security_protocol": "SASL_PLAINTEXT",
                "sasl_mechanism": "SCRAM-SHA-256",
                "username": "alice",
                "password": secret,
                "timeout_ms": 1500
            }
        }),
    )
    .await;
    let sasl = assert_ok(&sasl, "save sasl config");
    let sasl_id = sasl["config"]["connection_id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(sasl["config"]["has_password"], true);
    assert!(sasl["config"].get("password").is_none());
    assert!(!sasl.to_string().contains(secret));

    let raw = std::fs::read_to_string(plugin_dir.join("connections.json")).unwrap();
    assert!(!raw.contains(secret));
    assert!(raw.contains("secrets_enc"));

    let failed = call(&sup, plugin, "connect", json!({ "connection_id": sasl_id })).await;
    assert_eq!(failed["success"], false);
    assert_eq!(failed["error"]["code"], "CONNECTION_FAILED");
    assert!(!failed.to_string().contains(secret));

    let deleted = call(
        &sup,
        plugin,
        "connection_config_delete",
        json!({ "connection_id": sasl_id }),
    )
    .await;
    assert_ok(&deleted, "delete sasl config");

    // 9. 首版明确拒绝 GSSAPI，而不是静默降级。
    let rejected = call(
        &sup,
        plugin,
        "connection_config_save",
        json!({
            "config": {
                "name": "gssapi",
                "bootstrap_servers": bootstrap,
                "security_protocol": "SASL_PLAINTEXT",
                "sasl_mechanism": "GSSAPI",
                "username": "alice",
                "password": "pw",
                "timeout_ms": 2000
            }
        }),
    )
    .await;
    assert_eq!(rejected["success"], false);
    assert_eq!(rejected["error"]["code"], "UNSUPPORTED_SASL_MECHANISM");

    tokio::time::sleep(Duration::from_millis(150)).await;
    {
        let logs = sink.logs.lock().unwrap();
        assert!(
            logs.iter().all(|line| !line.contains(secret)),
            "日志中出现了 SASL 密码：{logs:?}"
        );
        assert!(
            logs.iter().all(|line| !line.contains("BEGIN PRIVATE KEY")),
            "日志中出现了私钥内容"
        );
    }

    sup.stop(plugin).await.unwrap();
}

#[tokio::test]
async fn real_kafka_ssl_and_sasl_matrix() {
    let Ok(ssl_bootstrap) = std::env::var("MIYO_KAFKA_TEST_SSL_BOOTSTRAP") else {
        eprintln!("跳过 SSL/SASL 真实验收：未设置 MIYO_KAFKA_TEST_SSL_BOOTSTRAP");
        return;
    };
    let Ok(ca_file) = std::env::var("MIYO_KAFKA_TEST_CA_FILE") else {
        eprintln!("跳过 SSL/SASL 真实验收：未设置 MIYO_KAFKA_TEST_CA_FILE");
        return;
    };
    let ca_cert = std::fs::read_to_string(&ca_file).expect("读取 CA 证书失败");
    let sasl_user = std::env::var("MIYO_KAFKA_TEST_SASL_USER").unwrap_or_else(|_| "alice".into());
    let sasl_password =
        std::env::var("MIYO_KAFKA_TEST_SASL_PASSWORD").unwrap_or_else(|_| "alice-secret".into());

    let sink = Arc::new(RecordingSink::default());
    let sup = fast_supervisor(sink);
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

    // SSL + 自签 CA（CA 证书通过 ssl.ca.pem 传入，落盘配置保存 PEM 文本）。
    let saved = call(
        &sup,
        plugin,
        "connection_config_save",
        json!({
            "config": {
                "name": "ssl",
                "bootstrap_servers": ssl_bootstrap,
                "security_protocol": "SSL",
                "ssl": { "ca_cert": ca_cert },
                "timeout_ms": 5000
            }
        }),
    )
    .await;
    let saved = assert_ok(&saved, "save ssl config");
    let ssl_id = saved["config"]["connection_id"]
        .as_str()
        .unwrap()
        .to_string();
    let tested = call(
        &sup,
        plugin,
        "connection_test",
        json!({ "connection_id": ssl_id }),
    )
    .await;
    assert_ok(&tested, "ssl test connection");
    let connected = call(&sup, plugin, "connect", json!({ "connection_id": ssl_id })).await;
    let connected = assert_ok(&connected, "ssl connect");
    assert_eq!(connected["state"], "connected");
    assert_eq!(connected["security_protocol"], "SSL");
    assert!(!connected["brokers"].as_array().unwrap().is_empty());
    let disconnected = call(
        &sup,
        plugin,
        "disconnect",
        json!({ "connection_id": ssl_id }),
    )
    .await;
    assert_ok(&disconnected, "ssl disconnect");
    let deleted = call(
        &sup,
        plugin,
        "connection_config_delete",
        json!({ "connection_id": ssl_id }),
    )
    .await;
    assert_ok(&deleted, "delete ssl config");

    // SASL_PLAINTEXT / SASL_SSL × PLAIN / SCRAM-SHA-256 / SCRAM-SHA-512。
    let mut cases: Vec<(String, String)> = Vec::new();
    if let Ok(bootstrap) = std::env::var("MIYO_KAFKA_TEST_SASL_BOOTSTRAP") {
        cases.push(("SASL_PLAINTEXT".into(), bootstrap));
    }
    if let Ok(bootstrap) = std::env::var("MIYO_KAFKA_TEST_SASL_SSL_BOOTSTRAP") {
        cases.push(("SASL_SSL".into(), bootstrap));
    }
    assert!(!cases.is_empty(), "至少配置一个 SASL bootstrap");

    for (protocol, bootstrap) in cases {
        for mechanism in ["PLAIN", "SCRAM-SHA-256", "SCRAM-SHA-512"] {
            let name = format!("{protocol}-{mechanism}");
            let ssl = if protocol == "SASL_SSL" {
                json!({ "ca_cert": ca_cert })
            } else {
                Value::Null
            };
            let saved = call(
                &sup,
                plugin,
                "connection_config_save",
                json!({
                    "config": {
                        "name": name,
                        "bootstrap_servers": bootstrap,
                        "security_protocol": protocol,
                        "sasl_mechanism": mechanism,
                        "username": sasl_user,
                        "password": sasl_password,
                        "ssl": ssl,
                        "timeout_ms": 5000
                    }
                }),
            )
            .await;
            let saved = assert_ok(&saved, &format!("save {name}"));
            let id = saved["config"]["connection_id"]
                .as_str()
                .unwrap()
                .to_string();
            assert_eq!(saved["config"]["has_password"], true);
            assert!(!saved.to_string().contains(&sasl_password));

            let tested = call(
                &sup,
                plugin,
                "connection_test",
                json!({ "connection_id": id }),
            )
            .await;
            assert_ok(&tested, &format!("test {name}"));

            let connected = call(&sup, plugin, "connect", json!({ "connection_id": id })).await;
            let connected = assert_ok(&connected, &format!("connect {name}"));
            assert_eq!(connected["state"], "connected", "{name}");
            assert_eq!(connected["security_protocol"], protocol, "{name}");
            assert!(
                !connected["brokers"].as_array().unwrap().is_empty(),
                "{name}"
            );
            assert!(!connected.to_string().contains(&sasl_password), "{name}");

            let metadata = call(
                &sup,
                plugin,
                "cluster_metadata",
                json!({ "connection_id": id, "topics": [] }),
            )
            .await;
            assert_ok(&metadata, &format!("metadata {name}"));

            let disconnected =
                call(&sup, plugin, "disconnect", json!({ "connection_id": id })).await;
            assert_ok(&disconnected, &format!("disconnect {name}"));

            let deleted = call(
                &sup,
                plugin,
                "connection_config_delete",
                json!({ "connection_id": id }),
            )
            .await;
            assert_ok(&deleted, &format!("delete {name}"));
        }
    }

    sup.stop(plugin).await.unwrap();
}
