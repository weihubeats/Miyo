# Kafka 插件配置说明

## 连接配置字段

在插件「Kafka 集群」页新建或编辑连接，Sidecar 持久化以下字段：

| 字段 | 说明 |
|---|---|
| `name` | 连接名称，必填 |
| `bootstrap_servers` | Kafka Bootstrap Servers，例如 `127.0.0.1:9092` 或 `broker-a:9092,broker-b:9092` |
| `security_protocol` | `PLAINTEXT`、`SSL`、`SASL_PLAINTEXT`、`SASL_SSL` |
| `sasl_mechanism` | `PLAIN`、`SCRAM-SHA-256`、`SCRAM-SHA-512`（SASL 协议必填） |
| `username` / `password` | SASL 用户名与密码；密码不回显，编辑时留空表示保留原值 |
| `ssl.ca_cert` / `ssl.client_cert` | PEM 文本，用于服务端证书校验 / 客户端证书认证 |
| `ssl.client_key` | PEM 客户端私钥；不回显，编辑时留空表示保留原值 |
| `timeout_ms` | 连接 / 元数据等待时间，1000–20000 ms |
| `is_default` | 默认连接标记，仅影响 UI 初始选择 |

## 凭据与证书安全

- `password` 与 `client_key` 由 Sidecar 使用 `miyo-secret` 的 AES-256-GCM 加密后写入 `connections.json` 的 `secrets_enc` 字段；主密钥位于 `{data_dir}/master.key`（Unix 权限 0600）。
- `ca_cert` 与 `client_cert` 是公开证书文本，直接保存在 `connections.json`；配置文件在 Unix 上使用 0600 权限，并由宿主数据目录权限保护。它们不是私钥，但仍建议限制数据目录访问。
- 配置接口只返回 `has_password` / `has_client_key` 布尔值，不返回明文。错误消息在进入响应、事件或日志前会按密码 / 私钥值脱敏；Kafka 认证失败信息不会包含密码。
- Sidecar 普通日志（`tracing`）写 stderr，不写 stdout；stdout 只承载 4 字节长度前缀 + JSON 协议帧，避免日志污染协议。
- 修改或删除连接配置会先释放旧的 `AdminClient` / `FutureProducer` 并取消该连接名下的消费任务；`keepData=false` 卸载会删除插件数据目录，包括 `connections.json`。
- 连接配置参数与错误类型不实现 `Debug`，避免调试输出意外打印密码或私钥。

## 消费行为

- 每次消费使用独立调试 Group `miyo-kafka-debug-<connection_id>-<task_id>`，手动 Assign 分区，`enable.auto.commit=false`、`enable.auto.offset.store=false`，**不提交 Offset**，不影响业务 Consumer Group。
- 支持 `earliest`、`latest`、`offset`（必须指定 Partition）、`timestamp` 起始定位；可设置 `end_timestamp_ms` 按分区 Offset 边界结束。
- 单个消费任务限制：`max_messages` 1–50000，`max_duration_ms` 1000–3600000 ms；达到上限、暂停 / 继续 / 停止、断开连接或关闭 Sidecar 都会释放 Consumer。
- 网络抖动、Broker 切换或 `AllBrokersDown` 等可恢复错误不会结束任务：Sidecar 短暂退避后等待 librdkafka 自动重连并继续消费；认证失败、Offset 越界、Topic 不存在等错误仍会返回 `task.error`。
- 前端最多保留 2000 条消息用于展示，超出后丢弃最早消息但继续统计总消费条数。

## 消息与协议限制

| 限制 | 值 | 说明 |
|---|---|---|
| Sidecar 协议单帧 | 8 MiB | 超过后在 Supervisor 发送前拒绝；日志仍走 stderr |
| Producer 发送超时 | 1000–25000 ms | `acks=all`，等待 delivery report |
| Topic / Broker 消息大小 | 由 Kafka `message.max.bytes` / `max.message.bytes` 决定 | 超过 Broker 上限返回 `PRODUCE_FAILED`，不会导致 Sidecar 退出 |
| Sidecar 内存声明 | 256 MB | Linux 使用 `RLIMIT_AS`、Windows 使用 Job Object 内存上限；macOS 不设内存硬限（系统不支持 `RLIMIT_AS`） |

大于 256 KiB 的 JSON 在编辑器中关闭实时高亮但仍可完整发送；发送前预览仅截断展示，不截断实际 payload。

## 插件 KV

消息模板等偏好保存在插件私有 KV（键 `kafka.message.templates.v1` 等），不保存任何 Kafka 凭据。插件卸载时按「保留插件数据」选项归档或删除。

## 环境变量

Sidecar 由宿主启动，普通用户无需手动设置；开发与验收可用：

| 变量 | 用途 |
|---|---|
| `MIYO_DATA_DIR` | 覆盖 Miyo 数据目录；Sidecar 的 `connections.json` 与 `master.key` 位于其下 |
| `MIYO_PLUGIN_DATA_DIR` | 插件私有数据目录（宿主注入） |
| `MIYO_KAFKA_SIDECAR_BACKEND` | `simulated` 仅用于 IPC 联调，不代表真实 Kafka 能力 |
| `RUST_LOG` | Sidecar stderr 日志级别；不会写入 stdout |
