# Kafka 插件排错

## 快速定位

1. 先看插件顶部 Sidecar 状态（运行中 / 重启中 / 异常 / 已停止）与宿主插件详情中的最近错误；
2. 打开「插件设置 → Sidecar 通信自检」，确认 `health` 返回 `real_kafka: true` 且无 `config_store_error`；
3. 核对连接状态：`connection_config_list` / `connection_status` 中 `state` 应为 `connected`；
4. 查看 Sidecar stderr 日志（Miyo 插件日志页面），日志不包含密码或私钥明文。

## 常见问题

### Sidecar 启动失败或反复重启

- 确认安装包平台与当前系统 / CPU 架构一致（`manifest.platforms`），Windows 需要 `bin/kafka-sidecar.exe` 可执行权限；
- 检查应用数据目录是否可写，以及 `{data_dir}/plugins/com.miyo.kafka/bin/` 是否被杀毒软件隔离；
- `restart_policy=on-crash` 在 1 小时内重启超过 5 次会放弃恢复，修复环境后在插件详情中手动重启 Sidecar；
- 停用 / 卸载后的 Sidecar 不会被崩溃重启复活。若界面显示 `restart_blocked`，重新启用插件即可。

### 连接测试失败

| 错误码 | 常见原因 | 处理 |
|---|---|---|
| `CONNECTION_FAILED` | Broker 地址不可达、DNS / 网络不通、认证失败、TLS 校验失败 | 先用 `nc` / `openssl s_client` 确认网络与端口；核对协议、用户名、密码、CA 证书；检查 Broker 的 `advertised.listeners` 客户端可访问 |
| `UNSUPPORTED_SECURITY_PROTOCOL` | 协议不在四种支持范围 | 改用 `PLAINTEXT` / `SSL` / `SASL_PLAINTEXT` / `SASL_SSL` |
| `UNSUPPORTED_SASL_MECHANISM` | 使用了 `SASL/GSSAPI` 等未支持机制 | 改用 `PLAIN` / `SCRAM-SHA-256` / `SCRAM-SHA-512`；GSSAPI 当前不支持 |
| `SECRET_STORE_ERROR` | `master.key` 不可用、权限不足、`connections.json` 损坏或主密钥不匹配 | 确认数据目录可写、`master.key` 存在且与数据库同一数据目录；损坏时备份并删除 `connections.json` 后重新填写凭据 |
| `CONFIG_NOT_FOUND` | 配置 ID 不存在（可能已被删除或 Sidecar 数据目录切换） | 刷新连接列表，确认 `MIYO_DATA_DIR` 未指向其他目录 |

TLS 失败时优先确认：

- `SSL` / `SASL_SSL` 是否选择了正确 CA；自签名 CA 需要粘贴完整 PEM 证书链；
- Broker 证书是否包含客户端访问使用的 Host（`advertised.listeners` 中的地址 / SAN）；
- 客户端证书与私钥是否匹配（需要双向 TLS 时），私钥编辑留空表示保留原值，输入 `""` 才会清除。

### 认证通过但连接后马上断开

- Kafka 会向客户端返回 `advertised.listeners`；Docker / 云环境常见问题是 Broker 对外 advertised 地址为容器名或内网 IP，宿主机无法访问。请让 `advertised.listeners` 指向客户端可达地址；
- 多 Broker 集群中任意一个 advertised 地址不可达都会导致元数据请求或消费失败；检查全部 Broker。

### 消费任务自动结束

- 达到 `max_messages` 或 `max_duration_ms` 会返回 `task.finished`，这是正常结束；
- 用户点击停止、切换集群或断开连接会返回 `task.cancelled` 并释放 Consumer；
- 收到 `task.error` 且错误码为 `CONSUME_FAILED` 时，检查 Topic 是否存在、Partition 是否有效、Offset 是否已被日志清理（`OffsetOutOfRange`）；网络中断（`AllBrokersDown` / `BrokerTransportFailure`）属于可恢复错误，不应结束任务；
- 长时间消费无消息时查看 `health.active_tasks`，确认任务仍在运行；Kafka `auto.offset.reset` 仅对无有效起始 Offset 生效，本插件手动 Assign 后不会自动提交 Offset。

### 发送消息失败

- `PRODUCE_FAILED` 且 Broker 错误为 `message size too large`：消息超过 Topic / Broker 的 `max.message.bytes`，需调整 Broker / Topic 配置或减小消息；
- `REQUEST_TIMEOUT`：网络或 Broker 确认超时；消息可能已被 Broker 写入，不能假设超时即未发送；
- `TOPIC_NOT_FOUND`：目标 Topic 不存在或客户端无权限；插件关闭了 `allow.auto.create.topics`，查看或发送不会隐式创建 Topic；
- `NOT_IMPLEMENTED`：当前 Sidecar 为 `simulated` / `unavailable` 后端，不是真实 Kafka。

### Consumer Group 查询失败

- `GROUP_NOT_FOUND`：Group 从未存在或已过期；Kafka 4.x 对不存在的 Group 可能返回 `Dead` 且无成员，Sidecar 会复查列表后返回该错误；
- Group 详情只读，不提供 Offset 重置 / 提交 / 删除；
- 查询需要访问 Group Coordinator 与各分区 Leader，Broker 权限不足时返回 `ADMIN_FAILED`。

### Topic 消费者 / 消息查询

- 「消费者」为空：只显示在本 Topic 上有成员分配或已提交 Offset 的 Group；确认业务 Consumer 已订阅该 Topic 并至少提交过一次 Offset；
- 业务 messageId 搜索不到：Kafka 没有内置全局 messageId，插件只在 Key、Header 与 Value 中做子串匹配，且只扫描最近 `max_records`（1–500）条窗口或 8 秒内的消息；增大最大条数、切换最早消息 / 指定 Partition 与 Offset，或改用「精确 Offset（单条）」；
- 精确 Offset 返回 `INVALID_REQUEST`：该 Offset 已小于当前最早 Offset，消息可能已被 `retention.ms` / `retention.bytes` 清理；
- 消息显示「无法判断」：该 Group 在此 Partition 没有 committed Offset；Kafka 不保存逐条消费确认，不能凭消息本身判断是否被业务处理；
- 消息显示「已提交覆盖」只表示 Group 的 committed offset 大于该消息 Offset，不证明业务处理成功，也不代表当前活跃成员正在处理该条消息。

### 卸载后仍有文件

正常卸载会删除安装目录和 `.rollback-com.miyo.kafka`。若仍看到 `plugin-data/com.miyo.kafka/`：

- 卸载时选择了「保留插件数据」（默认）——这是预期行为，重新安装会恢复 KV；
- 需要彻底清除时重新卸载并选择「不保留插件数据」，或确认 Miyo 已退出后删除该目录；
- `.staging-*` 是异常中断的安装 / 更新暂存目录，宿主会在超过 1 小时后由后续安装 / 更新清理。

## 已知限制

- 真实调试消费一次只支持一个 Topic；不支持业务 Consumer Group 订阅 / Rebalance、Offset 提交或重置；
- Consumer Group 页面只读；
- 不支持 `SASL/GSSAPI`（Kerberos）；
- Sidecar 协议单帧上限 8 MiB；Kafka 消息大小上限由 Broker / Topic 配置决定；
- macOS 没有内存硬限（`RLIMIT_AS` 在 Darwin 不可用），仅 Linux / Windows 强制执行 256 MB 上限；
- UI 仅保留最近 2000 条消费消息用于展示，超出部分不进入列表但消费统计仍继续；
- 本地开发构建可能生成未签名 `.miyo`，只适合开发验收；官方发布包由 CI 使用官方 Ed25519 密钥签名；
- Windows / macOS / Linux 的安装包由对应平台原生 runner 构建，不做跨平台交叉打包。
