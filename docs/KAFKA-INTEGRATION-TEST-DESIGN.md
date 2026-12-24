# Kafka 消息验证能力设计方案（Miyo 集成测试中间件适配器）

> 状态：**设计评审稿 / 待确认**，本文不包含代码实现。
> 目标：让 Kafka 插件成为 Miyo 集成测试中的一种消息中间件适配器，支持在场景步骤中等待并断言 Kafka 消息，而不让 Miyo Core 依赖 Kafka Sidecar 内部 Rust 实现。

---

## 一、现有架构勘察结论

### 1.1 集成测试执行链路

| 层 | 关键文件 | 现状 |
|---|---|---|
| 核心模型 | `crates/miyo-core/src/model.rs` | `ScenarioStep` 是三态互斥：`endpoint_id`（引用接口）/ `request`（内联 HTTP）/ `java_invocation`（Java 方法调用），共同承载 `extract`、`assertions`、`condition`、`loop`、`wait_ms`、`parallel`、`retry`、`group`。`Scenario` 含 `setup` / `teardown` / `variables` / `data_sets`。 |
| 步骤物化 | `crates/miyo-test/src/materialize.rs` | `materialize_step()` 是 tauri IPC 与 agent 控制面共用的纯函数，做全局参数补缺、幂等键、提取/断言/条件/循环解析，输出 `ScenarioStepInput`。 |
| 执行引擎 | `crates/miyo-test/src/runner.rs` | `run_scenario` / `run_scenario_lifecycle` 串行执行；`ScenarioOptions` 携带 `cancel: CancellationToken`、`stop_on_failure` 与 **`java_invoke: Option<Arc<JavaInvokeFn>>`**。`java_round()` 把 Java 调用结果**合成为 `StepResponse`**，随后与 HTTP 共用 `assert.rs` / `extract.rs` 管线。 |
| 宿主入口 | `crates/miyo-tauri/src/commands/scenarios.rs` | `java_hook_for(&state)` 先查 `repo::is_plugin_enabled(&db, JAVA_DEBUG_PLUGIN_ID)`，启用才注入 hook；未注入时 Java 步骤报「插件未启用」，其余步骤照常。进度事件 `miyo:scenario-progress` 逐步下发 `EndpointResult`。 |
| 控制面 | `crates/miyo-agent/src/server.rs` | 同样构造 `ScenarioOptions`，经 `java_hook::java_invoke_hook` 注入 hook，带 watchdog + `AbortOnDrop`。 |
| 前端 | `frontend/src/domains/integration/` | `WorkflowEditor.vue`（4276 行）编辑态 `EditorStep.kind = 'inline' | 'ref'`；`ScenarioStepCard.vue` 展示步骤；`useScenarioRun.ts` 消费 `miyo:scenario-progress`；`RunResultView.vue` 展示响应/断言/变量。前端 `ScenarioStep` 已镜像 `java_invocation` 字段（`frontend/src/types/miyoApi.d.ts:1316`）。 |

**关键发现**：集成测试已经存在「宿主按插件启用态注入能力 hook → 执行引擎协议无关调用 → 合成响应复用断言/提取」的成熟范式（`JavaInvokeFn`）。Kafka 消息验证应**沿用该范式**，而不是新造一套并行执行器。

### 1.2 插件与 IPC 架构

| 层 | 关键文件 | 现状 |
|---|---|---|
| 清单 | `plugins/kafka/manifest.json` | `id: com.miyo.kafka`，`kind: ui-sidecar`，`sdk_version: 1`，`sidecar.protocol: 1`，`max_memory_mb: 256`，`restart_policy: on-crash`，权限 `std.storage` / `std.events` / `runtime.process.start` / `runtime.process.stop`。 |
| Sidecar 传输 | `crates/miyo-sidecar/src/protocol.rs` | v1 stdio 帧：4 字节小端长度前缀 + UTF-8 JSON，上限 8 MiB；`hello/hello_ack`（一次性 token 走 stdin 握手，不经 argv）、`ping/pong`、`req/res`、`evt`、`log`。 |
| Supervisor | `crates/miyo-sidecar/src/supervisor.rs` | `Supervisor::request(plugin_id, method, params, timeout)`；`subscribe_events()` 广播 `SidecarPluginEvent{plugin_id, event, payload}`；`subscribe_lifecycle()` 广播 `Started/Stopped/Crashed/Restarting/RestartFailed/RestartBlocked/Abandoned`；崩溃重启门禁复查插件启用态；主动 stop 时进程组 kill + 清空挂起请求。默认 `REQUEST_TIMEOUT = 30s`。 |
| 宿主 RPC 命令 | `crates/miyo-tauri/src/commands/sidecar.rs` | `plugin_sidecar_request(id, method, params)` 校验方法名 `[A-Za-z0-9._-]{1..64}` 并检查 `runtime.process.start` 权限后透传 Supervisor；`build_supervisor()` 将 `evt` 经 `miyo:plugin-sidecar-event` 转发 WebView（**Rust 侧 hook 可直接订阅 `subscribe_events()`，无需经过 WebView**）。 |
| Kafka 协议 | `plugins/kafka/sidecar/src/protocol.rs`、`lib.rs` | 37 个操作方法；业务信封 `{success, data?, error?}` 放在 `res.result`（`res.ok=true`），稳定错误码 `ErrorCode`；长任务不占请求通道，通过 `evt` 推送 `task.started` / `consume.batch` / `task.progress` / `task.finished` / `task.cancelled` / `task.error`。 |
| 权限目录 | `crates/miyo-plugin/src/permission.rs`、`frontend/src/plugins/permissions.ts` | 封闭权限集合 + 前后端镜像；**目前没有通用的「插件能力注册表 / 扩展点」机制**，能力注册实际由「manifest 权限声明 + 宿主命令门禁 + 宿主 hook 注入」三者组成。 |

### 1.3 现有 Kafka 消费与 Offset 安全基线（可直接复用）

- `plugins/kafka/sidecar/src/kafka.rs:831` `build_consumer_config()`：`enable.auto.commit=false`、`enable.auto.offset.store=false`、`auto.offset.reset=earliest`、`queued.min.messages=1000`、`fetch.wait.max.ms=100`。
- `plugins/kafka/sidecar/src/lib.rs:1786`：调试消费使用唯一 `group.id = miyo-kafka-debug-{connection_id}-{task_id}` + `manual_assign=true`，`ConsumeStartData` 显式回传 `auto_commit:false, manual_assign:true`。
- `plugins/kafka/sidecar/src/lib.rs:2255` `release_stream_consumer()`：`rd_kafka_consumer_close` 同步关闭 + `unassign()` + drop；`tasks.rs` `TaskRegistry::cancel()` 4s 协作取消后强制 abort；`shutdown_all()` 在 `serve()` EOF 时调用（`lib.rs:2792`）。
- `kafka.rs:1208` `search_topic_messages()` 已实现 `fetch_watermarks` + 手动 `assign` + 按业务 `messageId`（Key/Header/Value 子串）检索的有界扫描，是本次设计的直接参考实现。
- `plugins/kafka/sidecar/Cargo.toml` 是**独立 Cargo workspace**（`[workspace]`），`rdkafka` 不进入 Miyo 根 workspace；但它已依赖 `miyo-sidecar`（路径依赖），因此把稳定 IPC 契约放在 `miyo-sidecar` 是零新增依赖、双向可见的最佳位置。

---

## 二、架构决策与边界

### 2.1 依赖方向（硬约束）

```
miyo-core          (模型：ScenarioMessageExpect，纯 serde/ts-rs)
   ▲
miyo-test          (执行引擎：MessageWaitFn hook + message_round，无插件/Supervisor 依赖)
   ▲
miyo-sidecar       (稳定 IPC 契约：contracts::kafka_message，纯 serde；Supervisor)
   ▲
miyo-tauri / miyo-agent  (宿主装配：kafka_hook_for → Supervisor::request)
   ▲
plugins/kafka/sidecar   (独立 workspace，rdkafka 实现契约；不进 Core 依赖)
```

- **Miyo Core 不依赖 Kafka Sidecar 内部实现**：`miyo-core`/`miyo-test` 既无 `rdkafka`，也无 `miyo-kafka-sidecar` 依赖，甚至不依赖 `miyo-sidecar`；契约类型由 `miyo-sidecar::contracts::kafka_message` 持有，宿主适配器完成「核心模型 → 契约参数 → 引擎响应」映射。
- **插件卸载隔离**：`kafka_hook_for()` 在插件未安装/未启用时返回 `None`。含 `message_expect` 的步骤产出明确的 failed 行，HTTP/Java/其他步骤与全部场景功能不受任何影响；无编译期耦合、无启动期副作用。
- **能力注册沿用现有机制**：v1 不新增权限，复用 `com.miyo.kafka` 启用态 + `runtime.process.start` 权限（`plugin_sidecar_request` 同口径）+ 宿主 hook 注入。若后续需要独立收权，可在 Phase 5 增加封闭权限 `kafka.message.wait`（需同步 `permission.rs`、前端镜像与 manifest 版本升级）。

### 2.2 为什么采用「两段式请求 + 权威轮询降级」

`Supervisor::REQUEST_TIMEOUT = 30s`，而消息等待超时可达 300s；Kafka 插件 README 也明确规定「长任务不占用请求通道，通过 `evt` 推进」。因此不采用单个长时间 `req/res`，而是：

1. `message.wait.start`（短 RPC，<10s）注册有界等待任务，立即返回 `wait_id` / `task_id` 与起始位点快照；
2. Sidecar 通过 `evt` 推送 `message.wait.matched / timeout / failed / cancelled`；
3. 宿主直接订阅 `Supervisor::subscribe_events()`（不经 WebView），以 `wait_id` 关联；
4. 提供 `message.wait.get` 作为**权威状态拉取**：覆盖 broadcast `Lagged`、事件丢失、Sidecar 换代等场景；
5. `message.wait.cancel` 用于取消、超时、宿主 drop 时的资源释放。

### 2.3 不提交业务 Offset 的硬保证

| 保障 | 做法 |
|---|---|
| 无消费者组身份 | 等待任务使用**独立构建配置**：不设置 `group.id`（standalone consumer，仅手动 `assign`），不调用 `subscribe()`，不参与 Rebalance。契约响应回传 `group_id: null`；宿主 hook 校验 `auto_commit == false && manual_assign == true && group_id.is_none()`，否则拒绝该结果（纵深防御）。 |
| 关闭自动提交与位点存储 | `enable.auto.commit=false`、`enable.auto.offset.store=false`；任务代码不出现任何 `commit*` / `store_offset` 调用。 |
| 读隔离 | `isolation.level=read_committed`（默认，可配），避免匹配到未提交事务消息。 |
| 资源释放 | `TaskRegistry::cancel()`（4s 协作 + abort）→ `release_stream_consumer()`；任何终态（matched/timeout/failed/cancelled）、断链、Sidecar EOF、插件停用/卸载均触发释放；并发等待上限 16、单连接活跃任务上限复用 `active_task_ids_for_connection`。 |

---

## 三、核心模型与接口契约

### 3.1 场景步骤配置（`miyo-core::model::ScenarioMessageExpect`）

`ScenarioStep` 增加第四态互斥字段 `message_expect: Option<ScenarioMessageExpect>`（与 `endpoint_id` / `request` / `java_invocation` 互斥；`#[serde(default, skip_serializing_if = "Option::is_none")]`，旧数据零影响）：

```rust
pub struct ScenarioMessageExpect {
    /// Kafka 已保存连接 ID（支持 {{var}}）
    pub connection_id: String,
    /// Topic 名称（支持 {{var}}）
    pub topic: String,
    /// 等待超时（毫秒；1000..=300000，缺省 15000）
    #[serde(default = "default_wait_timeout_ms")]
    pub timeout_ms: u64,
    /// 指定 Partition；留空 = 全部分区
    #[serde(default)]
    pub partition: Option<i32>,
    /// 起始位点定位（默认 step_start）
    #[serde(default)]
    pub start: MessageStart,
    /// 匹配条件（key / headers / messageId）
    #[serde(default)]
    pub match_criteria: MessageMatchCriteria,
    /// 资源上限（统一缺省值）
    #[serde(default)]
    pub limits: MessageWaitLimits,
    /// 是否自动注入 kafka.topic / kafka.partition / kafka.offset / kafka.key /
    /// kafka.timestamp_ms / kafka.message_id 为后续步骤变量（默认 true）
    #[serde(default = "default_true")]
    pub metadata_vars: bool,
}

pub struct MessageStart {
    /// step_start（默认：启动等待时取各分区 LEO，避免命中历史消息）
    /// | earliest | offset | timestamp
    #[serde(default = "default_step_start")]
    pub mode: String,
    #[serde(default)] pub start_offset: Option<i64>,
    #[serde(default)] pub start_timestamp_ms: Option<i64>,
}

pub struct MessageMatchCriteria {
    #[serde(default)] pub key: Option<String>,             // 支持 {{var}}
    #[serde(default = "default_exact")] pub key_mode: String, // exact | contains | regex
    #[serde(default)] pub headers: Vec<MessageHeaderMatch>,  // 全部满足（AND）
    #[serde(default)] pub message_id: Option<String>,        // 业务 messageId，支持 {{var}}
    #[serde(default)] pub message_id_locations: Vec<String>, // 有序查找位置，见 3.3
    #[serde(default = "default_exact")] pub message_id_mode: String, // exact | contains
}

pub struct MessageHeaderMatch {
    pub key: String,                                   // 支持 {{var}}
    pub value: String,                                 // 支持 {{var}}
    #[serde(default = "default_exact")] pub mode: String, // exact | contains | regex
    #[serde(default)] pub key_case_sensitive: bool,    // 默认 false（Header 名大小写不敏感）
}

pub struct MessageWaitLimits {
    #[serde(default = "default_max_scan")] pub max_scan_messages: u32,  // 默认 5000，上限 50000
    #[serde(default = "default_max_value_bytes")] pub max_value_bytes: usize, // 默认 262144 (256 KiB)
    #[serde(default = "default_poll_ms")] pub poll_interval_ms: u64,    // 默认 100
}
```

> **变量渲染与 Blocked 判定**：`step_var_refs()` 与执行期渲染需覆盖 `message_expect` 中所有模板字段（connection_id / topic / key / headers / message_id / start），复用 `miyo_core::collect_var_refs` 与 `render_template`，保证前序 HTTP 提取的 `{{orderId}}` 可用于匹配条件。

### 3.2 稳定 IPC 契约（`miyo-sidecar::contracts::kafka_message`，协议版本 1）

传输：`miyo-sidecar` v1 `req/res/evt`；业务信封 `{ success: bool, data?: ..., error?: { code, message, retryable, details? } }`。

#### 方法 1：`message.wait.start`

请求 `params`：

```json
{
  "wait_id": "8f2c...",
  "connection_id": "conn-prod",
  "topic": "order-created",
  "partition": null,
  "timeout_ms": 15000,
  "start": {
    "mode": "step_start",
    "start_offset": null,
    "start_timestamp_ms": null
  },
  "match": {
    "key": null,
    "key_mode": "exact",
    "headers": [
      {"key": "eventType", "value": "OrderCreated", "mode": "exact", "key_case_sensitive": false}
    ],
    "message_id": "ORD-20261223-001",
    "message_id_locations": ["header:messageId", "json:$.messageId", "json:$.message_id", "key"],
    "message_id_mode": "exact"
  },
  "limits": {"max_scan_messages": 5000, "max_value_bytes": 262144, "poll_interval_ms": 100}
}
```

响应 `data`：

```json
{
  "wait_id": "8f2c...",
  "task_id": "wait-1766...-1",
  "state": "waiting",
  "resolved_start_offsets": {"0": 12345, "1": 678},
  "partitions": [0, 1],
  "isolation_level": "read_committed",
  "auto_commit": false,
  "manual_assign": true,
  "group_id": null,
  "simulated": false
}
```

#### 方法 2：`message.wait.get`（权威状态拉取）

请求：`{"wait_id": "8f2c..."}`；响应：`WaitSnapshot`（见下）。等待不存在返回 `TASK_NOT_FOUND`，已结束的任务在 TTL（默认 60s）内仍可查询，便于事件滞后恢复。

#### 方法 3：`message.wait.cancel`

请求：`{"wait_id": "8f2c..."}`；响应：`{"wait_id": "8f2c...", "cancelled": true, "released": true}`。幂等；对已完成任务返回已结束快照。

#### 统一状态快照 `WaitSnapshot`

```json
{
  "wait_id": "8f2c...",
  "task_id": "wait-...",
  "state": "matched | timeout | cancelled | failed | waiting",
  "topic": "order-created",
  "message": {
    "topic": "order-created",
    "partition": 2,
    "offset": 987,
    "timestamp_ms": 1766470000000,
    "key": "ORD-20261223-001",
    "value": "{\"messageId\":\"ORD-20261223-001\",\"status\":\"CREATED\"}",
    "headers": [{"key": "messageId", "value": "ORD-20261223-001"}],
    "value_bytes": 57,
    "message_id": "ORD-20261223-001",
    "message_id_source": "header:messageId"
  },
  "match_details": [
    {"criteria": "message_id", "key": "messageId", "expected": "ORD-...", "actual": "ORD-...", "mode": "exact", "matched": true},
    {"criteria": "header", "key": "eventType", "expected": "OrderCreated", "actual": "OrderCreated", "mode": "exact", "matched": true}
  ],
  "scanned": 12,
  "truncated": false,
  "elapsed_ms": 1432,
  "error": {"code": "WAIT_TIMEOUT", "message": "等待 15000ms 内未匹配到满足条件的消息；已扫描 5000 条（truncated=true）"},
  "auto_commit": false,
  "manual_assign": true,
  "group_id": null,
  "simulated": false
}
```

- `message` 仅在 `state=matched` 时存在；`match_details` 记录**所有已求值条件**的期望/实际/结果，供 UI 展示「匹配结果和失败原因」。
- `error` 仅在 `timeout / cancelled / failed` 时存在；超时原因必须含 `timeout_ms` 与 `scanned` / `truncated`，避免误判为「没有消息」。

#### 事件（`evt` 帧）

| event | payload |
|---|---|
| `message.wait.matched` | `WaitSnapshot`（`state=matched`） |
| `message.wait.timeout` | `WaitSnapshot`（`state=timeout`） |
| `message.wait.failed` | `WaitSnapshot`（`state=failed`） |
| `message.wait.cancelled` | `WaitSnapshot`（`state=cancelled`） |

宿主通过 `Supervisor::subscribe_events()` 过滤 `plugin_id == "com.miyo.kafka"`、`event.starts_with("message.wait.")` 且 `payload.wait_id == 当前 wait_id`。

#### 错误码（复用 + 增量）

复用 `INVALID_REQUEST`、`METHOD_NOT_FOUND`、`REQUEST_TIMEOUT`、`NOT_IMPLEMENTED`、`CONNECTION_NOT_FOUND`、`CONNECTION_FAILED`、`TOPIC_NOT_FOUND`、`CONSUME_FAILED`、`TASK_NOT_FOUND`、`CANCELLED`、`INTERNAL`；**新增两个只读增量码**（字符串枚举，向后兼容）：`WAIT_TIMEOUT`、`WAIT_CANCELLED`。

### 3.3 业务 messageId 的确定性解析规则

Kafka 无内置 messageId。为消除歧义，按 `message_id_locations` 数组**顺序取第一个非空值**：

- `header:<name>`：Header 名大小写不敏感匹配（如 `header:messageId`、`header:X-Message-Id`）；
- `json:<jsonpath>`：Value 按 JSON 解析后取 JSONPath（默认 `$.messageId`、`$.message_id`）；
- `key`：Kafka 消息 Key；
- 结果写入 `message.message_id` 与 `message.message_id_source`，并在 `metadata_vars=true` 时注入 `{{kafka.message_id}}`。

比较模式 `exact`（默认）或 `contains`；`message_id` 为 `null` 时不启用该维度。这与现有 `topic_message_search` 的「Key/Header/Value 子串检索」保持语义兼容但更严格，适合断言。

### 3.4 执行引擎 hook（`miyo-test::runner`）

```rust
pub struct MessageWaitRequest {
    /// 适配器标识，v1 固定 "kafka"；预留 RabbitMQ/Pulsar 等
    pub adapter: String,
    /// 已渲染的 ScenarioMessageExpect（JSON，保证 miyo-test 不依赖 miyo-core 新类型亦可，
    /// 但通常在 miyo-core 中直接定义强类型）
    pub config: ScenarioMessageExpect,
    pub timeout_ms: u64,
}
pub struct MessageWaitResponse {
    /// "matched" | "timeout" | "cancelled" | "failed"
    pub status: String,
    pub message: Option<serde_json::Value>,
    pub match_details: Vec<serde_json::Value>,
    pub scanned: usize,
    pub truncated: bool,
    pub error: Option<String>,
    pub duration_ms: Option<f64>,
    pub simulated: bool,
}
pub type MessageWaitFn = dyn Fn(MessageWaitRequest)
    -> Pin<Box<dyn Future<Output = Result<MessageWaitResponse, String>> + Send>> + Send + Sync;
```

`ScenarioOptions` 增加 `message_wait: Option<Arc<MessageWaitFn>>`；构造 `message_round()` 与 `java_round()` 对称：

1. 无 hook → `failed_fast("Kafka 消息验证插件未启用（请在插件管理中安装并启用 Kafka 调试插件）")`，不影响其他步骤；
2. `tokio::select! { biased; _ = cancel.cancelled() => ..., resp = hook(req) => ... }`；
3. 将 `MessageWaitResponse` 合成为 `StepResponse`：
   - `status`: `matched=200` / `timeout=408` / `cancelled=499` / `failed=503`
   - `body`: `message.value`（失败/超时为 `error.message` 与诊断摘要）
   - `headers`: Kafka Headers 转 `(String, String)`；`content_type`: JSON 可解析则 `application/json`，否则 `text/plain`
4. 复用 `assert::evaluate` / `assert::evaluate_javascript` 与 `extract::extract_variables`——**`assertions`（`type: jsonpath|body|header|...`）与 `extract`（`from: body|header`）直接作用于消息 Value 和 Headers**，无需新增断言引擎；
5. `EndpointResult` 增加可选字段 `message_result: Option<MessageWaitResult>`（topic / partition / offset / timestamp_ms / key / headers / value / value_bytes / message_id / message_id_source / match_details / scanned / truncated / elapsed_ms / error / simulated / auto_commit / manual_assign），`#[serde(default, skip_serializing_if = "Option::is_none")]` 保持历史结果兼容；
6. `metadata_vars=true` 时把 `kafka.topic`、`kafka.partition`、`kafka.offset`、`kafka.key`、`kafka.timestamp_ms`、`kafka.message_id` 注入 `extracted` 与运行时变量池（数字型写入 `shared.typed`）。

### 3.5 宿主适配器（Rust 侧 hook）

`crates/miyo-tauri/src/commands/scenarios.rs` 新增 `kafka_hook_for(&state)`（agent 控制面共用同一构造器）：

```
门禁：repo::is_plugin_enabled(db, "com.miyo.kafka")
      && miyo_plugin::permission::granted_effective(granted, "runtime.process.start")
```

执行流程：

1. **先订阅** `sidecar.subscribe_events()` 与 `subscribe_lifecycle()`，再发 `message.wait.start`（避免漏事件）；
2. `Supervisor::request("com.miyo.kafka", "message.wait.start", params, REQUEST_TIMEOUT)`；
3. 校验 `auto_commit == false && manual_assign == true && group_id.is_none()`；
4. `tokio::select! { biased; ... }` 监听：
   - `cancel.cancelled()` → `message.wait.cancel` → 返回 `cancelled`
   - `lifecycle.recv()`：若 `Stopped / Crashed / Restarted(不同 pid) / Abandoned / RestartFailed` 命中 `com.miyo.kafka` → 返回明确失败「Kafka 插件进程已退出/重启，等待已中止」（**不自动重试**，避免重复断言或错过消息）
   - `event.recv()`：匹配 `wait_id` 的事件 → 直接返回；`Lagged` → 立即走 `message.wait.get`
   - 周期 `message.wait.get`（如 2s）：兜底事件丢失、校验任务仍在
   - 外层 `timeout_ms + 余量` 到期 → `message.wait.cancel` → 返回 `timeout`
5. **RAII `WaitLease` 守卫**：`Drop` 中 `tokio::spawn` 一次有 3s 上限的 `message.wait.cancel`（fire-and-forget），覆盖 runner 侧 `tokio::select!` 直接丢弃 future 的路径，确保消费监听必然释放。

### 3.6 Kafka Sidecar 实现要点（Phase 2）

- 在 `plugins/kafka/sidecar/src/protocol.rs` 的 `Operation` 增加 `MessageWaitStart / MessageWaitGet / MessageWaitCancel`；`Operation::ALL` 从 37 增至 40；`timeout()` 均为 10s/5s/5s；新增 `WaitRegistry`（复用 `TaskRegistry` 的取消/清理语义 + 结果 TTL 缓存）。
- 新增 `kafka::build_wait_consumer_config()`：**不设置 `group.id`**，其余同 `build_consumer_config`（`enable.auto.commit=false`、`enable.auto.offset.store=false`、`isolation.level=read_committed`、有界预取）。
- `step_start` 定位：`fetch_watermarks` 取每个分区 LEO，从 LEO 开始 `assign`；`offset` / `timestamp` 模式复用 `assign_consumer` 与 `offsets_for_times` 逻辑。
- 匹配循环在 `spawn_blocking` / 专用任务内以 `poll_interval_ms` 有界轮询，逐条校验 `key` → `headers` → `message_id` 并生成 `match_details`；命中即写 `WaitSnapshot`、推 `evt`、通过 `release_stream_consumer` 释放；超时/取消/异常路径同样释放。
- `BackendMode::Simulated` 同步实现有限状态机（可注入模拟消息），明确 `simulated: true`，**不伪造真实 Kafka 结果**，供宿主契约离线测试。
- 契约拒绝任何尝试设置 `auto_commit` / `group_id` / `commit` 的入参；Sidecar 代码中 `message.wait.*` 路径零 `commit` 调用。

---

## 四、典型场景与步骤编排

以「HTTP 创建订单 → 等待 order-created → 验证订单消息 → 等待支付消费者后续消息 → HTTP 查询订单状态」为例：

| # | 步骤类型 | 关键配置 | 产出变量 |
|---|---|---|---|
| 1 | HTTP `POST /orders` | body `{"bizNo":"{{$uuid}}"}` | `orderId`（extract `$.data.orderId`）、`bizNo` |
| 2 | Kafka 消息等待 | `topic: order-created`, `start.mode: step_start`, `match.message_id: "{{orderId}}"`, `timeout_ms: 15000`, `assertions: [{type: jsonpath, path: $.status, op: eq, expected: CREATED}]` | `kafka.partition`, `kafka.offset`, `kafka.message_id`, `amount` |
| 3 | Kafka 消息等待 | `topic: payment-completed`, `match.key: "{{orderId}}"`, `match.headers: [{key: eventType, value: PaymentCompleted}]`, `timeout_ms: 30000`, `assertions: [{type: jsonpath, path: $.amount, op: eq, expected: "{{amount}}"}]` | `paymentTxnId` |
| 4 | HTTP `GET /orders/{{orderId}}` | `assertions: [{type: jsonpath, path: $.status, op: eq, expected: PAID}]` | — |

- 步骤 2 的 `step_start` 在步骤 1 完成后才解析 LEO，因此不会命中此前测试运行的残留消息；
- 步骤 3 仍可复用步骤 2 提取的变量；
- 任一步超时/断言失败 → `stop_on_failure` 决定后续是否继续；`setup/teardown`、条件、循环、并行、重试等既有执行控制完全复用。

---

## 五、前端 UI 设计

### 5.1 步骤配置

- `EditorStep.kind` 扩展为 `'inline' | 'ref' | 'message'`；新增 `messageExpect: ScenarioMessageExpect | null`（`editorTypes.ts`、`stepToEditor` / `toScenario`、`WorkflowEditor.vue` 的添加步骤菜单与详情面板）。
- 新增 `KafkaMessageExpectEditor.vue`（仅当 `kind === 'message'` 渲染）：
  - **连接与 Topic**：Kafka 连接下拉（通过 `plugin:miyo|plugin_sidecar_request` 调 `connection_config_list`，受 `runtime.process.start` 权限保护；插件未启用时降级为手填连接 ID 并提示安装/启用插件）、Topic 输入框（支持 `{{var}}`）、Partition、起始位点模式（默认 `step_start`，标注「从本步开始时的最新 Offset 等待」）；
  - **超时**：`timeout_ms`（默认 15000，范围 1000–300000）；
  - **匹配条件**：Key（exact/contains/regex）、Headers 列表（key/value/mode）、business messageId + 查找位置（默认 4 项有序）；
  - **Value 断言与提取**：直接复用现有 `AssertionList.vue` / `ExtractList.vue`（body = 消息 Value JSONPath，header = Kafka Header 名），并展示自动注入的 `kafka.*` 元数据变量清单。
- `ScenarioStepCard.vue`：方法徽章 `KAFKA`，副标题展示 `topic`，徽章展示超时、匹配条件数、断言数、提取数；插件未启用显示警告态。
- 类型同步：`frontend/src/types/miyoApi.d.ts` 增补 `ScenarioMessageExpect` / `MessageWaitResult`；`miyo-core` 的 `ts` feature 生成对应 TS 绑定。

### 5.2 执行结果展示

`RunResultView.vue` 在 `selected.message_result` 存在时新增「Kafka 消息」详情区（或独立 Tab）：

- **消息元数据**：Topic / **Partition** / **Offset** / Timestamp / Key / messageId + 来源 / `scanned` / `truncated` / 耗时 / `simulated` 标记；
- **消息内容**：Value 格式化 JSON / 原始文本切换 + Headers 键值表（复用 `ResponsePanel` 的展示能力）；
- **匹配结果表**：逐条列出 `criteria`（key / header / message_id）、期望值、实际值、`matched` 状态；
- **失败原因**：超时（含 `scanned` / `truncated`）、取消、插件未启用、插件进程退出/重启、Kafka 连接错误等，直显在结果行与详情顶部；
- **断言与变量**：继续复用既有「断言」「变量」Tab，`extracted` 含自动注入的 `kafka.*` 变量。

---

## 六、异常与生命周期矩阵

| 场景 | 行为 | 资源释放 |
|---|---|---|
| 等待超时 | Sidecar 推 `message.wait.timeout` + `WAIT_TIMEOUT` 错误码，含 scanned/truncated；宿主 `message.wait.cancel` 兜底 | `TaskRegistry::cancel` + `release_stream_consumer` |
| 场景取消（CancellationToken） | `tokio::select!` 立即返回 `cancelled`；`WaitLease::drop` 发 `message.wait.cancel` | 同上 |
| 步骤断言失败 | 消息已匹配，hook 已返回；断言管线标 failed，不再消费 | 命中时已同步释放 |
| Sidecar 异常退出 / 崩溃重启 | `SidecarLifecycle::Crashed/Restarting` 命中 → 步骤失败并说明「进程已退出/重启」；**不隐式重试** | 进程退出时 `serve()` EOF → `shutdown_all()`；重启后旧 wait_id 失效 |
| 插件禁用 / 卸载 | `Supervisor::stop` 杀进程组 + 清空挂起请求；重启门禁阻止复活；hook 变 `None` | 进程组 kill + Sidecar `shutdown_all()` |
| `message.wait.get` 事件滞后 | 立即拉取权威快照，不依赖广播可靠性 | 终态后由 TTL 清理 |
| Sidecar 返回 `auto_commit=true` 或非空 `group_id` | 宿主拒绝该结果并报错（契约违约防护） | `message.wait.cancel` |
| 其他测试步骤 | HTTP / Java 步骤完全不经过新 hook | N/A |

---

## 七、分阶段实施与验收计划

> 本阶段**仅提交设计与契约**，待确认后再实施。

| 阶段 | 范围 | 验收 |
|---|---|---|
| **P1 核心契约与引擎** | `miyo-core::model::ScenarioMessageExpect`；`miyo-sidecar::contracts::kafka_message`；`miyo-test` `MessageWaitFn` + `message_round` + `message_result`；`materialize_step` / `step_var_refs` / `render` 扩展 | `cargo test -p miyo-core -p miyo-sidecar -p miyo-test`（mock hook 覆盖匹配、超时、取消、断言、提取、无 hook 降级） |
| **P2 Kafka Sidecar** | `message.wait.start/get/cancel` + `WaitRegistry` + no-group no-commit consumer + simulated 后端 | `cargo test --manifest-path plugins/kafka/sidecar/Cargo.toml`；`--test real_kafka_message_wait -- --nocapture` 验证 offset/匹配/超时/取消、业务 Group Offset 无变化、`health.active_tasks==0` |
| **P3 宿主装配** | `kafka_hook_for`、事件/生命周期订阅、`WaitLease`、tauri + agent 双侧注入 | `cargo test -p miyo-tauri -p miyo-agent`；插件卸载后 HTTP/Java 场景回归 |
| **P4 前端 UI** | `KafkaMessageExpectEditor.vue`、步骤卡片、结果视图、i18n、类型 | `cd frontend && npx vitest run && npx tsc -b && npm run build` |
| **P5 端到端与文档** | 真实订单场景全链路 + 取消/卸载/重启矩阵 + 插件 README 契约更新 | 典型场景 4 步全绿；`consumer_group_detail` 确认调试等待未提交任何业务 Offset |

### 需要确认的设计决策

1. **起始位点默认 `step_start`（取 LEO）** 是否符合预期？若希望「等待场景开始前已产生的消息」，可改为 `earliest` 或 `offset`。
2. **业务 messageId 默认查找顺序**（`header:messageId` → `json:$.messageId` → `json:$.message_id` → `key`）是否覆盖实际业务消息格式？可按需调整或在 UI 暴露编辑。
3. **v1 不新增插件权限**（复用 `runtime.process.start` + 插件启用态）是否可接受？若需要独立授权/收权，将在 P1 同步扩展权限目录与 manifest 版本。
4. **适配器命名**：步骤字段使用通用的 `message_expect`（`adapter: "kafka"`）以便将来扩展 RabbitMQ/Pulsar，还是直接命名 `kafka_wait`？推荐前者。
