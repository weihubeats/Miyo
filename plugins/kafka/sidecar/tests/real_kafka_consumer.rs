//! 真实 Kafka 消费者验收：实时消费、暂停 / 继续 / 停止、Offset / 时间定位与不提交 Offset 的调试语义。
//!
//! 默认无 `MIYO_KAFKA_TEST_BOOTSTRAP` 时跳过；验收时设置环境变量：
//! `MIYO_KAFKA_TEST_BOOTSTRAP=127.0.0.1:19092 cargo test --manifest-path plugins/kafka/sidecar/Cargo.toml --test real_kafka_consumer -- --nocapture`

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use miyo_sidecar::{
    RestartPolicy, SidecarPluginEvent, SidecarSink, SidecarSpec, Supervisor, SupervisorTiming,
};
use serde_json::{json, Value};
use tokio::sync::broadcast;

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
        "miyo-kafka-consumer-e2e-{}-{}-{}",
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

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

fn event_task_id(event: &SidecarPluginEvent) -> &str {
    event
        .payload
        .get("task_id")
        .and_then(Value::as_str)
        .unwrap_or("")
}

fn messages_from(payload: &Value) -> Vec<Value> {
    payload["messages"].as_array().cloned().unwrap_or_default()
}

struct ConsumeRun {
    messages: Vec<Value>,
    states: Vec<String>,
    terminal_event: String,
    terminal: Value,
}

async fn collect_until_terminal(
    rx: &mut broadcast::Receiver<SidecarPluginEvent>,
    task_id: &str,
    timeout: Duration,
) -> ConsumeRun {
    let fut = async {
        let mut messages = Vec::new();
        let mut states = Vec::new();
        loop {
            let event = rx.recv().await.expect("event broadcast closed");
            if event.plugin_id != PLUGIN || event_task_id(&event) != task_id {
                continue;
            }
            match event.event.as_str() {
                "consume.batch" => messages.extend(messages_from(&event.payload)),
                "consume.state" => {
                    if let Some(state) = event.payload["state"].as_str() {
                        states.push(state.to_string());
                    }
                }
                "task.finished" | "task.cancelled" | "task.error" => {
                    return ConsumeRun {
                        messages,
                        states,
                        terminal_event: event.event,
                        terminal: event.payload,
                    };
                }
                _ => {}
            }
        }
    };
    tokio::time::timeout(timeout, fut)
        .await
        .expect("consume run did not reach a terminal event before timeout")
}

async fn wait_for_event(
    rx: &mut broadcast::Receiver<SidecarPluginEvent>,
    task_id: &str,
    event_name: &str,
    timeout: Duration,
) -> Value {
    let fut = async {
        loop {
            let event = rx.recv().await.expect("event broadcast closed");
            if event.plugin_id != PLUGIN
                || event_task_id(&event) != task_id
                || event.event != event_name
            {
                continue;
            }
            return event.payload;
        }
    };
    tokio::time::timeout(timeout, fut)
        .await
        .unwrap_or_else(|_| panic!("did not receive {event_name} for {task_id}"))
}

async fn collect_messages(
    rx: &mut broadcast::Receiver<SidecarPluginEvent>,
    task_id: &str,
    expected: usize,
    timeout: Duration,
) -> Vec<Value> {
    let fut = async {
        let mut messages = Vec::new();
        while messages.len() < expected {
            let event = rx.recv().await.expect("event broadcast closed");
            if event.plugin_id != PLUGIN || event_task_id(&event) != task_id {
                continue;
            }
            if event.event == "consume.batch" {
                messages.extend(messages_from(&event.payload));
            }
            if matches!(
                event.event.as_str(),
                "task.error" | "task.finished" | "task.cancelled"
            ) {
                panic!("consume ended early: {} {}", event.event, event.payload);
            }
        }
        messages
    };
    tokio::time::timeout(timeout, fut)
        .await
        .expect("did not receive expected messages before timeout")
}

async fn assert_no_batch_briefly(
    rx: &mut broadcast::Receiver<SidecarPluginEvent>,
    task_id: &str,
    duration: Duration,
) {
    let fut = async {
        loop {
            let event = rx.recv().await.expect("event broadcast closed");
            if event.plugin_id == PLUGIN
                && event_task_id(&event) == task_id
                && event.event == "consume.batch"
            {
                return event.payload;
            }
        }
    };
    if let Ok(payload) = tokio::time::timeout(duration, fut).await {
        panic!("received unexpected consume.batch while paused: {payload}");
    }
}

#[tokio::test]
async fn real_kafka_consumer_consumes_pauses_resumes_stops_and_seeks() {
    let Ok(bootstrap) = std::env::var("MIYO_KAFKA_TEST_BOOTSTRAP") else {
        eprintln!("跳过真实 Kafka Consumer 验收：未设置 MIYO_KAFKA_TEST_BOOTSTRAP");
        return;
    };
    let sink = Arc::new(RecordingSink::default());
    let sup = fast_supervisor(sink);
    let mut events = sup.subscribe_events();
    let (env, _) = {
        let env = temp_env();
        (env, ())
    };
    sup.start(SidecarSpec {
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

    let health = call(&sup, PLUGIN, "health", json!({})).await;
    let health = assert_ok(&health, "health");
    assert_eq!(health["backend"], "rdkafka");
    assert_eq!(health["real_kafka"], true);

    let saved = call(
        &sup,
        PLUGIN,
        "connection_config_save",
        json!({
            "config": {
                "name": "local-kafka-consumer",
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

    let topic = format!("miyo-task6-{}", uuid::Uuid::new_v4().simple());
    let created = call(
        &sup,
        PLUGIN,
        "topic_create",
        json!({
            "connection_id": connection_id,
            "name": topic,
            "partitions": 1,
            "replication_factor": 1,
            "confirm": true
        }),
    )
    .await;
    assert_ok(&created, "create topic");

    // 发送 5 条消息，间隔 80ms 以便按时间戳验证范围定位。
    let mut produce_times = Vec::new();
    for index in 0..5i64 {
        produce_times.push(now_ms());
        let sent = call(
            &sup,
            PLUGIN,
            "produce",
            json!({
                "connection_id": connection_id,
                "topic": topic,
                "key": format!("k-{index}"),
                "value": serde_json::to_string(&json!({ "seq": index, "ok": true })).unwrap(),
                "value_format": "json",
                "headers": [{ "key": "idx", "value": index.to_string() }],
                "partition": 0,
                "timeout_ms": 10000
            }),
        )
        .await;
        let sent = assert_ok(&sent, "produce seed message");
        assert_eq!(sent["partition"], 0);
        assert_eq!(sent["offset"], index);
        tokio::time::sleep(Duration::from_millis(80)).await;
    }

    // 1) Earliest 实时消费 5 条并在 max_messages 后自然结束。
    let started = call(
        &sup,
        PLUGIN,
        "consume_start",
        json!({
            "connection_id": connection_id,
            "topics": [topic],
            "offset_mode": "earliest",
            "max_messages": 5,
            "max_duration_ms": 15000
        }),
    )
    .await;
    let started = assert_ok(&started, "start earliest consume");
    let task_id = started["task_id"].as_str().unwrap().to_string();
    assert_eq!(started["simulated"], false);
    assert_eq!(started["manual_assign"], true);
    assert_eq!(started["auto_commit"], false);
    assert_eq!(started["offset_mode"], "earliest");
    assert_eq!(started["partitions"], json!([0]));
    let group_id = started["group_id"].as_str().unwrap().to_string();
    assert!(group_id.starts_with("miyo-kafka-debug-"));
    assert_eq!(started["max_messages"], 5);

    let run = collect_until_terminal(&mut events, &task_id, Duration::from_secs(15)).await;
    assert_eq!(run.terminal_event, "task.finished", "{}", run.terminal);
    assert_eq!(run.terminal["reason"], "max_messages");
    assert_eq!(run.terminal["consumed"], 5);
    assert!(run.states.iter().any(|state| state == "running"));
    assert_eq!(run.messages.len(), 5);
    for (index, message) in run.messages.iter().enumerate() {
        assert_eq!(message["topic"], topic);
        assert_eq!(message["partition"], 0);
        assert_eq!(message["offset"], index as i64);
        assert_eq!(message["key"], format!("k-{index}"));
        let value: Value = serde_json::from_str(message["value"].as_str().unwrap()).unwrap();
        assert_eq!(value["seq"], index as i64);
        assert_eq!(message["headers"][0]["key"], "idx");
        assert_eq!(message["headers"][0]["value"], index.to_string());
        assert_eq!(message["header_count"], 1);
        assert!(message["message_bytes"].as_u64().unwrap() > 0);
        assert!(message["timestamp_ms"].as_i64().unwrap() > 0);
    }

    // 2) Offset 定位 + 暂停 / 不产生新批次 / 继续 / 停止。
    let started = call(
        &sup,
        PLUGIN,
        "consume_start",
        json!({
            "connection_id": connection_id,
            "topics": [topic],
            "partition": 0,
            "offset_mode": "offset",
            "start_offset": 2,
            "max_messages": 100,
            "max_duration_ms": 20000
        }),
    )
    .await;
    let started = assert_ok(&started, "start offset consume");
    let pause_task = started["task_id"].as_str().unwrap().to_string();
    let first = collect_messages(&mut events, &pause_task, 3, Duration::from_secs(10)).await;
    assert_eq!(
        first
            .iter()
            .map(|m| m["offset"].as_i64().unwrap())
            .collect::<Vec<_>>(),
        vec![2, 3, 4]
    );

    let paused = call(
        &sup,
        PLUGIN,
        "consume_pause",
        json!({ "task_id": pause_task }),
    )
    .await;
    let paused = assert_ok(&paused, "pause consume");
    assert_eq!(paused["state"], "paused");
    let paused_event = wait_for_event(
        &mut events,
        &pause_task,
        "consume.state",
        Duration::from_secs(10),
    )
    .await;
    assert_eq!(paused_event["state"], "paused");

    // 暂停期间写入新消息，不应产生 consume.batch。
    let produced_while_paused = call(
        &sup,
        PLUGIN,
        "produce",
        json!({
            "connection_id": connection_id,
            "topic": topic,
            "key": "k-5",
            "value": serde_json::to_string(&json!({ "seq": 5, "ok": true })).unwrap(),
            "value_format": "json",
            "headers": [{ "key": "idx", "value": "5" }],
            "partition": 0,
            "timeout_ms": 10000
        }),
    )
    .await;
    assert_ok(&produced_while_paused, "produce while paused");
    assert_no_batch_briefly(&mut events, &pause_task, Duration::from_millis(700)).await;

    let resumed = call(
        &sup,
        PLUGIN,
        "consume_resume",
        json!({ "task_id": pause_task }),
    )
    .await;
    let resumed = assert_ok(&resumed, "resume consume");
    assert_eq!(resumed["state"], "running");
    let running_event = wait_for_event(
        &mut events,
        &pause_task,
        "consume.state",
        Duration::from_secs(10),
    )
    .await;
    assert_eq!(running_event["state"], "running");
    let after_resume = collect_messages(&mut events, &pause_task, 1, Duration::from_secs(10)).await;
    assert_eq!(after_resume[0]["offset"], 5);
    assert_eq!(after_resume[0]["key"], "k-5");

    let stopped = call(
        &sup,
        PLUGIN,
        "consume_stop",
        json!({ "task_id": pause_task }),
    )
    .await;
    let stopped = assert_ok(&stopped, "stop consume");
    assert_eq!(stopped["cancelled"], true);
    let cancelled = wait_for_event(
        &mut events,
        &pause_task,
        "task.cancelled",
        Duration::from_secs(10),
    )
    .await;
    assert_eq!(cancelled["reason"], "cancelled");
    let health_after_stop = call(&sup, PLUGIN, "health", json!({})).await;
    let health_after_stop = assert_ok(&health_after_stop, "health after stop");
    assert_eq!(health_after_stop["active_tasks"], 0);

    // 停止后继续写入消息，确认已释放的 Consumer 不再产生该任务的批次。
    let produced_after_stop = call(
        &sup,
        PLUGIN,
        "produce",
        json!({
            "connection_id": connection_id,
            "topic": topic,
            "key": "k-after-stop",
            "value": "{\"seq\":99}",
            "value_format": "json",
            "headers": [],
            "partition": 0,
            "timeout_ms": 10000
        }),
    )
    .await;
    assert_ok(&produced_after_stop, "produce after stop");
    assert_no_batch_briefly(&mut events, &pause_task, Duration::from_millis(400)).await;

    // 3) Offset 指定 + 最大条数 3：只消费 2,3,4。
    let started = call(
        &sup,
        PLUGIN,
        "consume_start",
        json!({
            "connection_id": connection_id,
            "topics": [topic],
            "partition": 0,
            "offset_mode": "offset",
            "start_offset": 2,
            "max_messages": 3,
            "max_duration_ms": 15000
        }),
    )
    .await;
    let started = assert_ok(&started, "start offset limited consume");
    let offset_task = started["task_id"].as_str().unwrap().to_string();
    let run = collect_until_terminal(&mut events, &offset_task, Duration::from_secs(15)).await;
    assert_eq!(run.terminal_event, "task.finished", "{}", run.terminal);
    assert_eq!(run.terminal["reason"], "max_messages");
    assert_eq!(
        run.messages
            .iter()
            .map(|m| m["offset"].as_i64().unwrap())
            .collect::<Vec<_>>(),
        vec![2, 3, 4]
    );

    // 4) 时间范围定位：起始时间在消息 1 之前，结束时间在消息 4 之前，只应得到 1,2,3。
    let started = call(
        &sup,
        PLUGIN,
        "consume_start",
        json!({
            "connection_id": connection_id,
            "topics": [topic],
            "partition": 0,
            "offset_mode": "timestamp",
            "start_timestamp_ms": produce_times[1],
            "end_timestamp_ms": produce_times[4],
            "max_messages": 100,
            "max_duration_ms": 10000
        }),
    )
    .await;
    let started = assert_ok(&started, "start timestamp consume");
    assert_eq!(started["end_timestamp_ms"], produce_times[4]);
    let time_task = started["task_id"].as_str().unwrap().to_string();
    let run = collect_until_terminal(&mut events, &time_task, Duration::from_secs(15)).await;
    assert_eq!(run.terminal_event, "task.finished", "{}", run.terminal);
    assert_eq!(run.terminal["reason"], "end_timestamp");
    assert_eq!(
        run.messages
            .iter()
            .map(|m| m["offset"].as_i64().unwrap())
            .collect::<Vec<_>>(),
        vec![1, 2, 3]
    );

    // 5) Latest：启动后新写入的消息可被消费到。
    let started = call(
        &sup,
        PLUGIN,
        "consume_start",
        json!({
            "connection_id": connection_id,
            "topics": [topic],
            "offset_mode": "latest",
            "max_messages": 1,
            "max_duration_ms": 15000
        }),
    )
    .await;
    let started = assert_ok(&started, "start latest consume");
    let latest_task = started["task_id"].as_str().unwrap().to_string();
    let produced_after_latest = call(
        &sup,
        PLUGIN,
        "produce",
        json!({
            "connection_id": connection_id,
            "topic": topic,
            "key": "k-6",
            "value": "{\"seq\":6}",
            "value_format": "json",
            "headers": [],
            "partition": 0,
            "timeout_ms": 10000
        }),
    )
    .await;
    let sent = assert_ok(&produced_after_latest, "produce after latest start");
    let latest_offset = sent["offset"].as_i64().unwrap();
    let run = collect_until_terminal(&mut events, &latest_task, Duration::from_secs(15)).await;
    assert_eq!(run.terminal_event, "task.finished", "{}", run.terminal);
    assert_eq!(run.terminal["reason"], "max_messages");
    assert_eq!(run.messages.len(), 1);
    assert_eq!(run.messages[0]["offset"], latest_offset);
    assert_eq!(run.messages[0]["key"], "k-6");

    // 6) 最大运行时间：无新消息时由 max_duration 自动结束并释放任务。
    let started = call(
        &sup,
        PLUGIN,
        "consume_start",
        json!({
            "connection_id": connection_id,
            "topics": [topic],
            "offset_mode": "latest",
            "max_messages": 100,
            "max_duration_ms": 1000
        }),
    )
    .await;
    let started = assert_ok(&started, "start duration-limited consume");
    let duration_task = started["task_id"].as_str().unwrap().to_string();
    let run = collect_until_terminal(&mut events, &duration_task, Duration::from_secs(8)).await;
    assert_eq!(run.terminal_event, "task.finished", "{}", run.terminal);
    assert_eq!(run.terminal["reason"], "max_duration");
    assert_eq!(run.terminal["consumed"], 0);
    assert_eq!(run.messages.len(), 0);

    // 7) 校验与错误路径。
    let bad_mode = call(
        &sup,
        PLUGIN,
        "consume_start",
        json!({
            "connection_id": connection_id,
            "topics": [topic],
            "offset_mode": "offset"
        }),
    )
    .await;
    assert_error(&bad_mode, "offset without partition", "INVALID_REQUEST");

    let bad_partition = call(
        &sup,
        PLUGIN,
        "consume_start",
        json!({
            "connection_id": connection_id,
            "topics": [topic],
            "partition": 99,
            "offset_mode": "earliest",
            "max_messages": 1
        }),
    )
    .await;
    assert_error(&bad_partition, "invalid partition", "INVALID_REQUEST");

    let missing_topic = call(
        &sup,
        PLUGIN,
        "consume_start",
        json!({
            "connection_id": connection_id,
            "topics": [format!("miyo-missing-{}", uuid::Uuid::new_v4().simple())],
            "offset_mode": "earliest",
            "max_messages": 1
        }),
    )
    .await;
    assert_eq!(missing_topic["success"], false);
    assert!(
        matches!(
            missing_topic["error"]["code"].as_str(),
            Some("TOPIC_NOT_FOUND" | "CONSUME_FAILED")
        ),
        "unexpected missing topic error: {}",
        missing_topic["error"]
    );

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
