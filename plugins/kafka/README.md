# Kafka 调试插件（`com.miyo.kafka`）

Miyo 的外部 `ui-sidecar` 插件。当前版本（0.1.3）提供 Kafka 多集群连接管理、真实 Topic 管理、消息生产、调试消费、Consumer Group 只读观察、Topic 维度消费者查询，以及按业务 messageId / Partition+Offset 的消息检索与消费进度推断；0.1.3 统一自定义下拉选择组件并修复 Topic 消费者查询与 Group 保留逻辑。默认使用独立 Sidecar 中的 `rdkafka` 客户端连接 Kafka，连接配置与运行实例分离；断连期间调试消费任务保持运行并自动重连，Consumer 在停止 / 完成 / 异常退出路径上显式释放。

**文档入口**：[安装、升级与卸载](docs/INSTALLATION.md) · [配置与安全](docs/CONFIGURATION.md) · [排错与已知限制](docs/TROUBLESHOOTING.md) · [发布流程](docs/RELEASE.md) · [正式发布检查清单](docs/RELEASE_CHECKLIST.md) · [变更记录](CHANGELOG.md)。

**已支持：**

- 连接配置 CRUD、复制、设为默认、测试连接、连接 / 断开、状态查询、Broker 与 Topic 元数据；
- 安全协议 `PLAINTEXT`、`SSL`、`SASL_PLAINTEXT`、`SASL_SSL`；
- SASL 机制 `SASL/PLAIN`、`SASL/SCRAM-SHA-256`、`SASL/SCRAM-SHA-512`；
- TLS CA 证书、客户端证书、客户端私钥（PEM 内存加载）；
- 连接超时 1000–20000 ms；
- 密码与客户端私钥使用 `miyo-secret` 的 AES-256-GCM 加密落盘，明文不进入响应、日志或磁盘；
- 多集群切换；删除连接时若存在运行中的 Consumer 任务会返回 `CONNECTION_IN_USE`，需显式确认强制删除；
- 真实 Kafka Topic 管理：Topic 列表 / 搜索 / 刷新、详情、Partition 与 Leader / Replica / ISR、配置项查看、创建 Topic、修改配置、增加 Partition、删除 Topic；
- Topic 变更默认锁定（`adminUnlocked=false`），后端要求显式 `confirm=true`；删除必须二次确认并提交与 Topic 名称完全一致的 `confirm_topic`。
- 真实 Kafka Producer 消息生产：选择集群与 Topic、Key / Value 分编辑、JSON / Text / Raw、Headers 动态增删、Partition 指定、发送超时、发送结果与历史、连续发送与停止、消息模板保存复用；
- 消息编辑器支持 JSON 语法高亮、格式化、实时校验、大文本降级高亮与发送前最终消息结构预览；发送结果展示成功状态、Topic、Partition、Offset、Timestamp、Key、消息大小与错误信息。
- 真实 Kafka 调试消费者：选择集群、Topic、Partition；支持 Earliest / Latest / 指定 Offset / 时间范围定位；支持实时消费、暂停 / 继续 / 停止、搜索过滤、消息详情、复制、导出 JSON / CSV、最大消费条数与最大运行时间。
- 消费消息列表使用虚拟滚动，前端最多保留 2000 条消息；Sidecar 按批（最多 50 条或约 100ms）推送流式事件，并通过事件通道背压避免消费过快压垮 UI。
- Consumer Group 只读观察：查询真实 Consumer Group 列表与状态；查看 Group 详情、成员信息、成员分配的 Partition、已提交 Offset、Log End Offset、Consumer Lag 与消费进度；查询过程不加入 Group、不提交或重置 Offset。
- Topic 消费者查询：Topic 详情「消费者」视图按 Topic 过滤 Consumer Groups，展示 Group 状态、成员与分配的 Partition、Committed Offset、LEO、Lag；历史已提交但当前空闲的 Group 仍可查看。
- 消息查询与消费进度推断：Topic 详情「消息查询」支持按 Partition + Offset 精确定位、读取最新 / 最早消息，并按业务 messageId 在 Key / Header / Value 中做有上限的子串匹配；选中消息后展示各 Consumer Group 的 committed offset 与该消息 Offset 的关系，并明确标记这是提交位点推断而非逐条业务处理结果。
- 工作台 UI：顶部集群切换与连接状态、左侧当前集群摘要 + 集群 / Topic / Consumer Group 可折叠列表、右侧独立工作区标签（概览 / Topic / 消息生产 / 消息消费 / Consumer Groups，集群管理与插件设置在侧栏底部）；窄窗口（<900px）左侧栏变为抽屉。
- 多 Topic 标签：左侧选择 Topic 或通过快速跳转打开独立 Topic 工作区，最多保留 8 个 Topic 标签，可关闭与切换；生产与消费工作区使用独立 Tab，消息生产草稿与消息消费会话在切换工作区后保留，消费任务继续运行并在顶部栏、侧栏和消费工作区显示状态。
- 体验统一：全局二次确认弹窗（Cluster 删除、Topic 创建 / 配置 / 加分区 / 删除、消息模板删除共用；删除 Topic 仍需输入完整名称）；共享加载 / 空 / 错误状态组件与设计变量；长 JSON 消息详情支持全屏放大阅读与复制；支持深色、浅色、跟随系统主题快捷切换并持久化。
- 键盘快捷键：`⌘/Ctrl+K` 快速跳转（工作区 / 集群 / Topic / Consumer Group）、`⌘/Ctrl+B` 折叠侧栏、`⌘/Ctrl+1–7` 切换工作区、`?` 打开快捷键面板、`Esc` 关闭弹窗 / 快速跳转或退出消息详情放大；输入框聚焦时不抢占普通字符按键。

**Topic 管理、消息生产与 Consumer Group 查询不提供假数据**：只在真实 `rdkafka` 后端且集群已连接时执行；`simulated` / `unavailable` 后端对 Topic 管理、`produce`、`consumer_group_list` / `consumer_group_detail`、`topic_consumers`、`topic_message_search`、`message_consumers` 返回 `NOT_IMPLEMENTED`，UI 未连接集群时显示连接引导而不是样例 Topic、假发送结果或假 Group 数据。

**首版未启用 `SASL/GSSAPI`**：需要 Kerberos/GSSAPI 运行时依赖，跨平台构建与部署成本高；配置接口会明确返回 `UNSUPPORTED_SASL_MECHANISM`，不会静默降级。仅测试 IPC 时可通过 `MIYO_KAFKA_SIDECAR_BACKEND=simulated` 启用模拟后端，所有模拟结果带 `simulated: true`。

## 目录

```
plugins/kafka/
├── manifest.json              # kind: ui-sidecar；声明 Sidecar 可执行文件/协议/权限
├── index.html                 # 构建产物：单文件 UI，供宿主 Blob URL 加载
├── scripts/package.sh         # 构建 UI + release Sidecar，按宿主平台生成 .miyo
├── sidecar/                   # 独立 Cargo workspace（不进入 Miyo Core 依赖）
│   ├── Cargo.toml
│   ├── src/main.rs            # stdio 服务入口；日志只写 stderr
│   ├── src/lib.rs             # 协议循环、操作分发、运行连接表
│   ├── src/protocol.rs        # 参数/结果类型、错误码、操作超时
│   ├── src/config.rs          # 连接配置持久化 + 凭据加密 + 脱敏
│   ├── src/kafka.rs           # rdkafka AdminClient、元数据、Topic Admin、Producer / Consumer 操作
│   ├── src/groups.rs          # Consumer Group 只读 Admin 查询（状态 / 成员 / Offset / LEO / Lag）
│   ├── src/tasks.rs           # 长任务登记、取消、按连接/进程回收
│   └── tests/
│       ├── supervisor_ipc.rs  # 真实 Supervisor + 真实二进制端到端（模拟后端）
│       ├── real_kafka.rs      # 真实 Kafka 连接 / 断开 / 重连验收
│       ├── real_kafka_topics.rs # 真实 Kafka Topic 创建 / 查询 / 配置 / 分区 / 删除验收
│       ├── real_kafka_producer.rs # 真实 Producer 发送 + 真实 Consumer 验收
│       ├── real_kafka_consumer.rs # 真实 Consumer 实时消费 / 暂停继续 / 停止 / Offset 定位验收
│       └── real_kafka_consumer_groups.rs # 真实运行中 Consumer Group 状态 / 成员 / Offset / LEO / Lag 验收
└── ui/
    ├── src/App.vue            # 工作台 shell：顶部集群切换、左侧栏、工作区标签、快捷键与命令面板
    ├── src/confirm.ts         # 全局统一确认弹窗状态
    ├── src/consumeStatus.ts   # 当前消费任务运行状态（跨 Tab 展示）
    ├── src/connections.ts     # 连接配置 / 状态共享 Store 与多集群切换
    ├── src/topics.ts          # Topic 管理 API 类型与 Sidecar 调用封装
    ├── src/topicInsights.ts   # Topic 消费者 / 消息检索 / 消息消费进度 API 类型与 Sidecar 调用封装
    ├── src/produce.ts         # Producer API 与消息格式工具
    ├── src/consume.ts         # Consumer API 类型与 Sidecar 调用封装
    ├── src/groups.ts          # Consumer Group 只读查询 API 类型与展示辅助
    ├── src/messageTemplates.ts # 消息模板持久化（插件 KV）
    ├── src/sections/OverviewSection.vue # 工作台概览 / 当前集群状态 / 使用路径
    ├── src/sections/ClustersSection.vue # 集群连接管理 UI
    ├── src/sections/TopicsSection.vue   # Topic 列表 / 详情 / 管理 UI（支持工作台嵌入模式；详情含概览 / 消费者 / 消息查询）
    ├── src/sections/TopicConsumersPanel.vue # Topic 详情「消费者」视图：Consumer Group、成员分配、Offset / LEO / Lag
    ├── src/sections/TopicMessagesPanel.vue  # Topic 详情「消息查询」视图：messageId / 位点检索与单条消息消费状态
    ├── src/sections/ProduceSection.vue  # 消息生产工作台 UI
    ├── src/sections/ConsumeSection.vue  # 消息消费工作台 UI
    ├── src/sections/GroupsSection.vue   # Consumer Group 只读观察工作台 UI（支持工作台嵌入模式）
    ├── src/components/ConfirmDialog.vue # 统一二次确认弹窗
    ├── src/components/StatePanel.vue    # 统一加载 / 空 / 错误状态
    ├── src/components/EmptyPanel.vue    # 未连接引导空状态
    ├── src/components/JsonCodeEditor.vue # JSON 高亮编辑器
    ├── src/sidecar.ts         # SDK 通信示例：health RPC + 事件/状态订阅
    ├── src/rpc.ts             # iframe postMessage RPC 与事件帧
    ├── scripts/inline.mjs     # 将 Vite 产物内联为单文件
    ├── scripts/check.mjs      # 清单与产物约束校验
    └── package.json
```

`sidecar/` 是独立 Cargo workspace，Kafka 客户端不会进入 Miyo 根 workspace；Kafka 插件也不依赖 Miyo Core 的插件实现。`ui/` 是独立 Node 构建目录。

## 工作区与页面

| 工作区 | 当前状态 |
|---|---|
| 概览 | **已实现**：当前集群连接状态、Broker、安全协议、活跃消费任务、Sidecar 状态；Topic / Consumer Group 数量与快捷入口 |
| Kafka 集群（侧栏底部 / 快速跳转） | **已实现**：配置新建 / 编辑 / 复制 / 删除、设默认、测试连接、连接 / 断开、状态与 Broker/Topic 元数据、多集群切换 |
| Topic（独立工作区 + 多标签） | **已实现**：左侧 Topic 列表与工作区多标签切换；真实 Topic 详情、Partition / Leader / Replica / ISR、配置项、创建、修改配置、增加 Partition、删除（默认锁定 + 二次确认）；详情内提供「概览与配置 / 消费者 / 消息查询」视图 |
| 消息生产（独立 Tab） | **已实现**：真实 Producer 发送、JSON / Text / Raw、Key / Value、Headers、Partition、超时、结果与历史、连续发送 / 停止、消息模板、发送前预览；切换工作区后保留草稿 |
| 消息消费（独立 Tab） | **已实现**：手动 Assign 调试 Consumer、Earliest / Latest / Offset / 时间范围定位、实时消费、暂停 / 继续 / 停止、搜索过滤、消息详情（支持全屏放大阅读）、复制、导出 JSON / CSV、虚拟滚动、最大条数 / 最大运行时间；切换 Tab 后任务继续运行并显示全局状态 |
| Consumer Groups（只读） | **已实现**：左侧 Group 列表与搜索；详情、Coordinator、成员与分配 Partition、已提交 Offset、Log End Offset、Consumer Lag、消费进度；不提供 Offset 重置 |
| 插件设置（侧栏底部 / 快速跳转） | 设置持久化 + Topic 管理安全开关（默认关闭）+ **Sidecar 通信自检**（健康检查、后端能力、最近事件） |

顶部栏的 Sidecar 状态反映宿主 Supervisor 生命周期（运行中 / 重启中 / 异常 / 已停止）；顶部集群选择器与左侧「当前集群」摘要同时显示连接状态。异常退出后插件宿主页提供重启入口。

## 工作台 UI 与交互

- **布局**：桌面端为顶部栏 + 左侧 268px 导航 + 右侧工作区；左侧包含当前集群摘要、可折叠的 Kafka 集群 / Topic / Consumer Group 列表（列表独立滚动并有筛选框）及底部 Kafka 集群 / 插件设置入口。`<900px` 时左侧栏变为抽屉，顶部提供开关按钮；`≤640px` 时顶部栏自动换行，390px 宽度下页面无横向溢出。
- **多 Topic 切换**：点击左侧 Topic 列表、快速跳转或 Topic 标签打开 Topic 详情工作区；最多保留 8 个 Topic 标签，支持关闭当前标签后自动回到相邻标签。Topic 详情工作区不再内嵌第二份侧边列表。
- **生产 / 消费独立 Tab**：工作区标签切换时保留消息生产草稿与消息消费会话（Vue `KeepAlive`）；消费任务事件订阅与状态在后台继续，顶部栏消费状态胶囊、左侧当前集群摘要、消费工作区 sticky 状态条同步显示运行状态、Topic、已接收条数、耗时与暂停 / 继续 / 停止操作。切换 Kafka 集群前若存在运行中消费任务，会弹出统一确认并先停止任务、释放 Consumer。
- **统一确认弹窗**：`components/ConfirmDialog.vue` + `src/confirm.ts` 提供全局唯一确认请求；支持标题、说明、详情、危险样式、`requireText` 输入完整名称确认（删除 Topic 使用）、确认按钮 loading 与错误展示。Cluster 删除、Topic 管理操作、消息模板删除均已迁移；业务错误保留 Sidecar 错误码。
- **统一状态**：`components/StatePanel.vue` 提供加载 / 空 / 错误三种状态与统一图标、边框、错误色；未连接引导沿用 `EmptyPanel.vue`；所有状态使用深 / 浅主题 CSS 变量。长错误信息与 Broker 地址支持换行显示。
- **消息阅读**：消费消息列表继续保持虚拟滚动与最多 2000 条内存上限；详情沿用分栏，新增「放大阅读」全屏模式（支持滚动与复制完整消息），支持格式化 JSON / Raw 切换；`Esc` 退出放大。
- **主题**：顶部主题按钮在跟随系统 / 浅色 / 深色之间切换并写入插件设置；所有新增组件使用 `styles.css` 的 CSS 变量，无 `:global(html[data-theme=…])` 覆盖。
- **快捷键**：

| 快捷键 | 行为 |
|---|---|
| `⌘/Ctrl+K` | 打开快速跳转：搜索并切换工作区、集群、Topic、Consumer Group；↑ ↓ 选择，Enter 打开 |
| `⌘/Ctrl+B` | 折叠 / 展开左侧栏（窄窗口为打开 / 关闭抽屉） |
| `⌘/Ctrl+1–7` | 依次切换：概览 / Topic / 消息生产 / 消息消费 / Consumer Groups / Kafka 集群 / 插件设置 |
| `?` | 打开快捷键面板 |
| `Esc` | 关闭统一确认弹窗、快速跳转、快捷键面板，或退出消息详情放大 |

  输入框、文本域、下拉框或 contenteditable 聚焦时，普通字符与数字快捷键不会触发；`⌘/Ctrl+K`、`⌘/Ctrl+B` 始终可用。

## 连接配置与安全

连接配置由 Sidecar 保存在插件私有数据目录 `{plugin-data}/connections.json`，宿主启动 Sidecar 时注入：

- `MIYO_DATA_DIR`：与宿主共享同一数据目录，Sidecar 通过 `miyo-secret` 复用 `master.key`；
- `MIYO_PLUGIN_DATA_DIR`：`{data_dir}/plugin-data/com.miyo.kafka/data`，随插件卸载清理（`keepData=false`）；卸载同时清理安装目录与 `.rollback-com.miyo.kafka` 回滚备份。

配置文件只保存非敏感字段和 `secrets_enc`：

```
secrets_enc = miyo_secret::encrypt(master_key, JSON { password?, client_key? })
```

- `password`、`client_key` 在配置接口中只返回 `has_password` / `has_client_key` 布尔标记，不回显明文；
- 编辑时密码 / 私钥留空表示保留原值，显式清除或替换才会变更；
- 连接失败信息在返回前会用密码 / 私钥值脱敏；Rust 参数与错误类型刻意不实现 `Debug`，避免日志误打；
- 运行连接（`rdkafka::AdminClient` + `FutureProducer`）只存在 Sidecar 内存，断开 / 删除 / 配置编辑 / Sidecar 退出即释放。

## 消息生产

消息生产使用同一运行连接上的 `rdkafka::FutureProducer`，不阻塞 UI 或 Sidecar 请求循环：

- **真实 Producer 与确认**：Producer 配置 `acks=all`、`linger.ms=0`；`FutureProducer` 异步发送并等待 delivery report（ack）后才返回 `ProduceData`，包含 Topic、实际 Partition、Offset、Timestamp、Key、字节数与 Header 数量。
- **超时与连续发送**：`produce` 支持 `timeout_ms`（1000–25000 ms），超时返回 `REQUEST_TIMEOUT`；UI 的「连续发送」按条数 / 间隔串行调度，可随时「停止连续发送」，停止后不再发起新消息，当前等待确认的消息仍受发送超时约束。Kafka 一旦接收消息无法由客户端撤回，超时后消息可能仍被 Broker 写入，这是 Kafka Producer 的语义边界。
- **Producer 生命周期**：Producer 随真实连接创建，断开连接、删除连接配置、编辑配置重连或 Sidecar 退出时与 AdminClient 一起释放。
- **消息编辑器**：JSON 使用轻量高亮编辑器（合法或非法 JSON 均可继续编辑），支持格式化与实时校验；超过 256 KiB 自动关闭实时高亮但保留完整发送；Text / Raw 原样按 UTF-8 发送。Key 与 Value 独立编辑；Headers 可动态添加 / 删除；可指定 Partition（留空 / -1 为自动分配）。
- **发送前预览**：展示集群、Topic、Partition、格式、Key、Value（超长截断展示）、Headers、字节数与超时。
- **发送结果**：展示是否成功、Topic、Partition、Offset、Timestamp、Key、消息大小、错误信息（含 Sidecar 错误码与 Broker 错误文本）；默认保留最近 100 条历史。
- **消息模板**：保存在插件私有 KV 的 `kafka.message.templates.v1`，包含 Topic、格式、Key、Value、Headers、Partition 与超时；不保存任何 Kafka 凭据。

## 消息消费

消息消费使用独立调试 Consumer（手动 Assign，不订阅业务 Consumer Group，不提交 Offset）：

- **Offset 与时间定位**：支持 `earliest`、`latest`、`offset`（必须指定 Partition）与 `timestamp`；时间定位通过 Kafka `offsets_for_times` 解析起始 Offset，可选 `end_timestamp_ms` 解析每分区结束 Offset，只消费早于结束时间的消息。时间戳不是跨分区严格单调，因此结束时间按每分区 Offset 边界执行。
- **独立调试语义**：每次消费任务使用独立调试 `group.id`（`miyo-kafka-debug-{connection}-{task}`），Consumer 配置 `enable.auto.commit=false`、`enable.auto.offset.store=false`，手动 Assign 分区，不调用 subscribe / commit，不影响任何业务 Consumer Group 的 Offset；UI 在消费设置区明确展示该策略与当前调试 Group ID。
- **实时流式消费**：Sidecar 中每个消费任务运行独立 `rdkafka::StreamConsumer`；消息按批（最多 50 条或约 100ms）通过 `consume.batch` 事件推送，批次间受事件通道背压，不阻塞 Sidecar 请求循环与 UI 主线程。
- **暂停 / 继续 / 停止**：暂停时调用 librdkafka `pause` 停止拉取并等待当前批次刷新；继续时 `resume`；停止时协作式取消任务、刷新批次并释放 Consumer。最大消费条数（1–50000，UI 1–10000）或最大运行时间（1s–1h，UI 1–3600s）达到后自动结束并释放 Consumer；断开连接 / 关闭插件也会取消该连接名下全部消费任务。
- **资源释放注意**：手动 Assign 调试 Consumer 的关闭由 Sidecar 在 blocking 线程中显式调用 librdkafka close 后 drop，避免 `rdkafka` Consumer Drop 在 Tokio 工作线程中阻塞或卡住定时器。任务结束后从事件循环移除，`active_tasks` / 连接占用随之清理。
- **内存与 UI 性能**：前端消息列表虚拟滚动，仅渲染可见行；最多保留 2000 条消息（超出丢弃最早消息，总消费数继续统计）；支持按 Key / Value / Headers / Offset 或全部字段搜索过滤。
- **消息详情与导出**：详情展示 Topic、Partition、Offset、Timestamp、Key、Value、Headers、大小；Value 支持格式化 JSON 与 Raw 切换；支持复制 Key / Value / 完整消息 JSON；支持导出当前筛选结果为 JSON / CSV。
- **首版边界**：真实消费一次只支持一个 Topic（协议保留 `topics` 数组兼容模拟后端）；结束时间过滤按每分区 Offset 边界实现，不保证跨分区全局时间顺序；真实 Kafka 行为通过 Sidecar 协议验收，工作台 UI 通过本地 mock host + Chrome CDP 对桌面 / 平板 / 390px 窄屏与深 / 浅主题进行截图走查（见仓库 `bohrium/kafka-plugin-task8-walkthrough/` 与 Task 8 报告）。

## Consumer Group 观察

Consumer Group 页面是纯只读观察工具，查询通过真实连接上的 `AdminClient` 事件接口执行，不加入 Group，也不改变业务 Group 状态：

- **查询能力**：`consumer_group_list` 返回 Group ID、状态、类型与 simple consumer group 标记；`consumer_group_detail` 返回 Group 状态、Coordinator、Partition Assignor、成员信息、每个成员的分配 Partition、每分区已提交 Offset、Log End Offset（LEO）、Consumer Lag 与汇总进度。
- **Lag 计算**：对已提交 Offset 与成员分配的分区并集查询 Kafka `ListOffsets`（latest）得到 LEO；`lag = max(LEO - committed_offset, 0)`。未提交 Offset 的分区 `committed_offset=null`、`lag=null`；分区级查询错误保留在 `error` 字段，不会伪造 0 Lag。
- **消费进度**：详情汇总已提交/分配/提交分区数、合计 Committed Offset、合计 LEO、合计 Lag 与 `progress_percent = clamp(合计 Committed / 合计 LEO * 100, 0, 100)`；该进度是分区汇总近似值，精确状态以分区表为准。LEO 为 0 或没有提交 Offset 时进度显示 `—`。
- **成员与分配**：成员来自 `DescribeConsumerGroups`，包含 Member ID、Client ID、Host、Group Instance ID 与分配 Partition；Empty / Dead Group 没有活跃成员，但已提交 Offset 仍可查询。
- **不存在 Group**：Kafka 4.x 对从未存在或已不存在的 Group 可能返回 `state=Dead` 且无错误；Sidecar 通过列表确认不存在后返回 `GROUP_NOT_FOUND`，不把缺失 Group 伪装成空详情。
- **只读限制**：本任务不提供 Offset 重置 / 提交 / 删除 Group 等写操作；查询使用 `ListConsumerGroups`、`DescribeConsumerGroups`、`ListConsumerGroupOffsets` 与 `ListOffsets`，不会调用 AlterConsumerGroupOffsets、DeleteGroups 或 Offset 提交接口。
- **性能与边界**：详情查询会为 Group 涉及的分区并集发送一次 ListOffsets 请求，并受连接超时与 20s 操作超时约束；成员 / Offset 数量很大时 UI 显示分区表并支持按 Topic / Partition 搜索与只看 Lag > 0。查询不轮询，需手动刷新；首次进入页面自动加载列表并选中第一个 Group。

## Topic 消费者与消息查询

Topic 详情内的「消费者」与「消息查询」视图用于把 Topic、单条消息与 Consumer Group 的提交进度关联起来：

- **Topic 消费者**：`topic_consumers` 先用一次 `DescribeConsumerGroups` 批量读取全部 Group 的成员分配，再对每个 Group 只请求本 Topic 分区的 `ListConsumerGroupOffsets`，并用一次 `ListOffsets` 获取本 Topic 各分区 LEO。返回结果只包含在本 Topic 上有成员分配或已提交 Offset 的 Group；空闲 Group 的历史提交进度仍可见。
- **消息定位**：Kafka 没有内置的全局 `messageId`，记录由 `topic + partition + offset` 精确定位。`topic_message_search` 支持 `latest`（收集各分区最后 N 条窗口后按时间排序取最新 N 条）、`earliest` 与 `offset`（单分区单条）三种方式。
- **业务 messageId**：`message_id` 在 Key、Header 与 Value 中做不区分大小写的子串匹配；扫描范围受 `max_records`（1–500）与 `timeout_ms`（默认 8s，最大 15s）限制，响应返回 `scanned` 与 `truncated`，不做无上限全 Topic 扫描。建议生产方把业务唯一 ID 写入 Key 或 Header 以提高可检索性。
- **单条消息的消费进度**：`message_consumers` 用消息所在 Partition 的 committed offset 与消息 Offset 比较：`committed > offset` 返回 `consumed`，`committed == offset` 返回 `pending`，`committed < offset` 返回 `behind`，没有 committed Offset 记录返回 `unknown`。
- **不保证业务处理成功**：Kafka 只保存 Consumer Group 的 committed offset 与当前成员分配，不保存逐条消息的消费确认或业务处理结果；界面明确标注 `consumed` 只表示提交位点已越过该消息，不能证明业务处理成功。`assigned` 表示当前成员正在消费该 Partition，与历史提交进度分开显示。
- **只读与模拟后端**：`topic_consumers`、`topic_message_search`、`message_consumers` 均为只读操作；消息检索使用独立调试 Consumer 手动 Assign，不加入业务 Group、不提交 Offset。`simulated` / `unavailable` 后端统一返回 `NOT_IMPLEMENTED`。

## Topic 管理与安全

Topic 管理使用同一运行连接上的 `rdkafka::AdminClient`，全部结果来自真实 Kafka；Sidecar 关闭 Kafka 客户端的 `allow.auto.create.topics`，查看不存在的 Topic 不会触发自动建 Topic。

- **只读默认可用**：`topic_list`、`topic_detail` 只读取集群元数据与 `DescribeConfigs`；内部 Topic（`__` 开头）在列表默认隐藏，可显式勾选显示。
- **变更默认锁定**：UI 设置项 `adminUnlocked` 默认 `false`，可在右上角或设置页显式启用；启用后仍逐次弹出二次确认。
- **后端门禁**：`topic_create`、`topic_update_config`、`topic_add_partitions`、`topic_delete` 都要求 `confirm: true`，否则返回 `CONFIRMATION_REQUIRED`；`topic_delete` 还要求 `confirm_topic` 与 Topic 名称完全一致，UI 删除确认框会要求手动输入完整名称；内部 Topic（`__` 开头）禁止删除。
- **真实错误**：Broker 返回的 `TopicAlreadyExists`、`InvalidReplicationFactor`、`InvalidConfig`、未知 Topic 等会转成 `ADMIN_FAILED` / `TOPIC_ALREADY_EXISTS` / `TOPIC_NOT_FOUND` 等错误，并将 Broker 错误文本放在 `message` 与 `details.broker_error` 中；UI 在表单与确认框展示。
- **配置修改不误删**：Kafka 旧版 `AlterConfigs` 为整资源替换；Sidecar 先读取当前 `DYNAMIC_TOPIC` 配置，把所有未提交的动态覆盖项原样带入请求，再叠加本次修改，避免只改一项导致其他动态配置被重置。修改成功后等待 `DescribeConfigs` 读回一致再返回。
- **增加 Partition 不可撤销**：后端校验新总数必须大于当前数量；UI 明确提示 Kafka 不支持减少分区。
- **删除不可逆**：UI 明确提示会删除全部分区、消息与配置；确认框要求输入完整 Topic 名称，后端再次校验。删除前会检查 Topic 真实存在，避免幂等删除掩盖已不存在状态。

## Sidecar 协议

传输复用 `miyo-sidecar` v1：stdin/stdout 上 4 字节小端长度前缀 + UTF-8 JSON 帧（上限 8 MiB）。首帧必须为 `hello`，Sidecar 回 `hello_ack`；之后支持 `ping/pong`、`req/res`、`evt`。stdout 只写协议帧，普通日志写 stderr。

业务请求 `req.method` 支持：

| 方法 | 说明 |
|---|---|
| `health` | 版本、协议、后端能力、活跃任务/连接数、配置存储错误 |
| `connection_config_list` | 列出连接配置与当前运行状态 |
| `connection_config_get` | 获取单个连接配置 |
| `connection_config_save` | 新建或编辑连接配置（密码 / 私钥加密） |
| `connection_config_delete` | 删除连接配置；运行中 Consumer 存在时需 `force: true` |
| `connection_config_duplicate` | 复制连接配置（含加密凭据） |
| `connection_config_set_default` | 设置 / 清除默认连接 |
| `connection_test` | 测试已保存配置或未保存草稿，返回延迟 / Broker / Topic 数 |
| `connect` | 按配置 ID 建立真实连接并拉取元数据，返回连接状态与 Broker |
| `disconnect` | 断开连接、取消该连接名下任务、释放 rdkafka 客户端 |
| `connection_status` | 查询单个连接状态；未连接配置返回 `disconnected` |
| `list_connections` | 列出运行连接状态 |
| `cluster_metadata` | 集群 / Broker / Topic 元数据 |
| `topic_list` | 真实 Topic 列表（名称、Partition 数、Replication Factor、内部标记） |
| `topic_detail` | Topic 详情：Broker、Partition、Leader、Replica、ISR、全部配置项与来源 |
| `topic_create` | 创建 Topic（名称、Partition、Replication Factor、配置项）；需 `confirm: true` |
| `topic_update_config` | 修改 / 重置 Topic 配置；需 `confirm: true`，保留未提交动态配置 |
| `topic_add_partitions` | 增加 Partition 总数；需 `confirm: true`，只允许增加 |
| `topic_delete` | 删除 Topic；需 `confirm: true` 且 `confirm_topic` 与 Topic 名称一致 |
| `admin_request` | 通用 Admin 请求（后续任务） |
| `produce` | 真实 Producer 异步发送消息并等待 ack；返回 Partition / Offset / Timestamp / Key / 字节数（当前仅真实后端） |
| `consume_start` | 启动真实调试 Consumer 流式消费任务，返回 `task_id`、Topic、Offset 模式、Assign 分区、调试 Group 与提交策略；模拟后端返回模拟长任务 |
| `consume_stop` | 停止消费任务（协作式取消并释放 Consumer） |
| `consume_pause` | 暂停消费任务（librdkafka pause） |
| `consume_resume` | 继续消费任务（librdkafka resume） |
| `task_cancel` | 取消任意长任务 |
| `consumer_group_list` | 只读列出 Consumer Group 及其状态 / 类型 |
| `consumer_group_detail` | 只读查询 Group 状态、成员、分配、已提交 Offset、LEO、Lag 与进度 |
| `topic_consumers` | 只读查询 Topic 下的 Consumer Groups：状态、成员分配、本 Topic 各分区 Committed Offset / LEO / Lag |
| `topic_message_search` | 只读检索消息：`latest` / `earliest` / `offset` 定位，可选业务 `message_id`（Key / Header / Value 子串），返回消息、扫描条数与截断标记 |
| `message_consumers` | 只读推断某条消息在各 Consumer Group 中的提交进度（`consumed` / `pending` / `behind` / `unknown`） |

业务响应统一放在 `res.result`（且传输层 `res.ok=true`）：

```json
{
  "success": true,
  "data": { "...": "..." }
}
```

```json
{
  "success": false,
  "error": {
    "code": "CONNECTION_FAILED",
    "message": "连接 Kafka 失败：...",
    "retryable": false
  }
}
```

错误码：`INVALID_REQUEST`、`METHOD_NOT_FOUND`、`REQUEST_TIMEOUT`、`NOT_IMPLEMENTED`、`CONNECTION_EXISTS`、`CONNECTION_NOT_FOUND`、`CONNECTION_FAILED`、`CONNECTION_IN_USE`、`CONFIG_NOT_FOUND`、`UNSUPPORTED_SECURITY_PROTOCOL`、`UNSUPPORTED_SASL_MECHANISM`、`SECRET_STORE_ERROR`、`CONFIRMATION_REQUIRED`、`TOPIC_NOT_FOUND`、`TOPIC_ALREADY_EXISTS`、`ADMIN_FAILED`、`PRODUCE_FAILED`、`CONSUME_FAILED`、`GROUP_NOT_FOUND`、`TASK_NOT_FOUND`、`TASK_ALREADY_FINISHED`、`CANCELLED`、`INTERNAL`。

`connection_config_delete` 在存在运行中 Consumer 且未指定 `force` 时返回 `CONNECTION_IN_USE`，`details` 包含 `active_consumers` 与 `task_ids`；UI 据此显示强制删除确认。每个操作有内部超时（连接 / 测试、Topic 变更与 Producer 发送 25s，Topic 列表 / 详情 20s，与宿主 30s Supervisor 请求窗口对齐；连接超时上限 20s），长任务不占用请求通道，通过 `evt` 推送 `task.started`、`task.progress`、`consume.batch`、`task.cancelled` 等事件。

### 模拟后端（仅 IPC 联调）

```bash
MIYO_KAFKA_SIDECAR_BACKEND=simulated cargo run \
  --manifest-path plugins/kafka/sidecar/Cargo.toml --bin kafka-sidecar
```

模拟后端用于验证连接登记、长任务事件流、`task_cancel` / `consume_stop`、`disconnect` 取消任务、崩溃重启与资源释放；不会伪装成真实 Kafka，`health.real_kafka=false` 且业务结果携带 `simulated:true`。Topic Admin、`produce` 与真实 Consumer 在模拟 / 禁用后端不会伪装成真实 Kafka 结果；`produce` 返回 `NOT_IMPLEMENTED`，真实 Consume 仅由连接真实后端执行，模拟后端只用于 IPC 长任务联调。

## 与 Miyo 插件 SDK 的通信示例

插件 iframe 以 `commands.invoke('plugin_sidecar_request')` 调用自己的 Sidecar，以 `events.subscribe` 接收事件；完整实现见 [`ui/src/sidecar.ts`](ui/src/sidecar.ts)。

```ts
import { callHost } from './rpc'

// 短 RPC：health / connection_test / connect / disconnect ...
const envelope = await callHost('commands.invoke', {
  command: 'plugin_sidecar_request',
  args: {
    id: 'com.miyo.kafka',
    method: 'health',
    params: {},
  },
})
// envelope = { success: true, data: { protocol_version: 1, real_kafka: true, ... } }

// 长任务事件：宿主把 Sidecar evt 帧转发到 pluginEventBus
await callHost('events.subscribe', { event: 'sidecar.event' })
// 收到 { v: 1, type: 'evt', event: 'sidecar.event', payload: { event: 'consume.batch', payload: ... } }
await callHost('events.subscribe', { event: 'sidecar.status' })
```

内置模块 SDK 对应 `ctx.commands.invoke('plugin_sidecar_request', { id, method, params })` 与 `ctx.events.on('sidecar.event', handler)`；两者受 `runtime.process.start` / `runtime.process.stop` / `std.events` 权限约束。长连接消费必须走 `consume_start` 返回的 `task_id` + 事件流，不得在请求-响应里等待消费结束。`rpc.ts` 的宿主调用超时设为 35s，覆盖 Supervisor 30s 请求窗口与最长 20s 连接超时。

## 安装与打包

```bash
export PATH=/opt/homebrew/bin:/Users/weihubeats/.cargo/bin:$PATH
cd plugins/kafka/ui
npm install           # 首次
cd ..
./scripts/package.sh  # 构建 UI + release sidecar + 按宿主平台写 manifest.platforms
```

产物默认位于 `plugins/kafka/packages/com.miyo.kafka-0.1.3-<platform>.miyo`（例如 `com.miyo.kafka-0.1.3-macos-arm64.miyo`），包内包含：

- `index.html`
- `manifest.json`（注入当前宿主 `platforms` 与平台对应的 sidecar 可执行路径）
- `bin/kafka-sidecar`（Windows 为 `bin/kafka-sidecar.exe`）

未设置 `MIYO_PLUGIN_SIGNING_SEED` 时生成未签名包，安装确认页需要显式勾选信任；签名流程见 [插件签名文档](../../docs/plugin/SIGNING.md)。官方发布流水线设置 `MIYO_REQUIRE_SIGNATURE=1`，缺少私钥时拒绝产出未签名包。`--skip-build` 可跳过 UI/Sidecar 构建，直接打包已有产物；`bin/` 与 `packages/` 是构建产物，不提交源码仓库。打包脚本会拒绝包含 `ui/`、`sidecar/`、`node_modules/`、源码或 source map 的产物。

## 生命周期

- **安装**：校验清单、SDK 与应用版本、Sidecar 配置与平台声明；安装文件后写入 `installed`。
- **启用**：前端先调用 `plugin_sidecar_start` 启动受监督进程（`on-crash` 指数退避重启），成功后再注册导航与沙箱 iframe；Sidecar 启动失败则插件进入 `error`，不会留下可导航但无后端的半激活状态。
- **禁用**：前端在注销导航/路由前调用 `plugin_sidecar_stop`，后端停用命令再次兜底停止；进程组被终止，Sidecar 内部全部连接配置保留、运行连接与长任务释放，崩溃重启门禁也会阻止其复活。
- **卸载**：停用并停止 Sidecar 后删除安装目录、`.rollback-com.miyo.kafka` 回滚备份与插件行；勾选「保留插件数据」时插件私有 KV 归档到 `plugin_data_archive`、文件数据保留，重新安装后恢复；不保留数据时一并删除 `plugin-data/com.miyo.kafka/`。
- **异常退出**：Supervisor 发布 `crashed / restarting / started / restart_failed / restart_blocked / abandoned` 生命周期事件，前端宿主页与插件详情抽屉展示状态；放弃恢复后用户可手动重启 Sidecar。

## 测试

```bash
# Sidecar 单测 + Supervisor 真实二进制端到端（模拟后端）+ 真实 Kafka 验收（未设置环境变量时跳过）
cargo test --manifest-path plugins/kafka/sidecar/Cargo.toml

# 真实 Kafka 验收（需本地或远程 Kafka 可访问）
MIYO_KAFKA_TEST_BOOTSTRAP=127.0.0.1:19092 \
  cargo test --manifest-path plugins/kafka/sidecar/Cargo.toml --test real_kafka -- --nocapture

# 真实 Kafka Topic 管理验收（创建 / 查询 / 配置修改 / 增加分区 / 删除 / 确认门禁）
MIYO_KAFKA_TEST_BOOTSTRAP=127.0.0.1:19092 \
  cargo test --manifest-path plugins/kafka/sidecar/Cargo.toml --test real_kafka_topics -- --nocapture

# 真实 Kafka Producer 验收（发送 JSON / Headers / Partition / 连续发送，并用真实 Consumer 验证）
MIYO_KAFKA_TEST_BOOTSTRAP=127.0.0.1:19092 \
  cargo test --manifest-path plugins/kafka/sidecar/Cargo.toml --test real_kafka_producer -- --nocapture

# 真实 Kafka Consumer 验收（实时消费 / 暂停恢复 / 停止 / Offset 与时间范围定位）
MIYO_KAFKA_TEST_BOOTSTRAP=127.0.0.1:19092 \
  cargo test --manifest-path plugins/kafka/sidecar/Cargo.toml --test real_kafka_consumer -- --nocapture

# 真实 Kafka Consumer Group 验收（运行中 / 停止后的状态、成员分配、Offset、LEO、Lag）
MIYO_KAFKA_TEST_BOOTSTRAP=127.0.0.1:19092 \
  cargo test --manifest-path plugins/kafka/sidecar/Cargo.toml --test real_kafka_consumer_groups -- --nocapture

# 可选：SSL / SASL 协议矩阵真实验收（4 种协议 × PLAIN / SCRAM-SHA-256 / SCRAM-SHA-512）
MIYO_KAFKA_TEST_BOOTSTRAP=127.0.0.1:19092 \
MIYO_KAFKA_TEST_SSL_BOOTSTRAP=127.0.0.1:19094 \
MIYO_KAFKA_TEST_CA_FILE=/path/to/ca-cert.pem \
MIYO_KAFKA_TEST_SASL_BOOTSTRAP=127.0.0.1:19095 \
MIYO_KAFKA_TEST_SASL_SSL_BOOTSTRAP=127.0.0.1:19096 \
MIYO_KAFKA_TEST_SASL_USER=alice \
MIYO_KAFKA_TEST_SASL_PASSWORD=alice-secret \
  cargo test --manifest-path plugins/kafka/sidecar/Cargo.toml --test real_kafka -- --nocapture --test-threads=1

# Task 9 稳定性验收（断连恢复 / 大消息 / 批量消息 / 双连接隔离 / 认证与 TLS 失败 / 资源释放）
MIYO_KAFKA_TEST_BOOTSTRAP=127.0.0.1:19092 \
MIYO_KAFKA_TEST_SSL_BOOTSTRAP=127.0.0.1:19094 \
MIYO_KAFKA_TEST_CA_FILE=/path/to/ca-cert.pem \
MIYO_KAFKA_TEST_SASL_BOOTSTRAP=127.0.0.1:19095 \
MIYO_KAFKA_TEST_SASL_SSL_BOOTSTRAP=127.0.0.1:19096 \
MIYO_KAFKA_TEST_SASL_USER=alice \
MIYO_KAFKA_TEST_SASL_PASSWORD=alice-secret \
MIYO_KAFKA_TEST_PROXY_BOOTSTRAP=127.0.0.1:19100 \
MIYO_KAFKA_TEST_PROXY_TARGET=127.0.0.1:19097 \
  cargo test --manifest-path plugins/kafka/sidecar/Cargo.toml --test real_kafka_stability -- --nocapture --test-threads=1

# 可选资源释放浸泡（10 轮连接 / 消费 / 断开，检查 active_tasks / connections 归零与 RSS 增长）
MIYO_KAFKA_TEST_BOOTSTRAP=127.0.0.1:19092 MIYO_KAFKA_TEST_SOAK=1 MIYO_KAFKA_TEST_SOAK_CYCLES=10 \
  cargo test --manifest-path plugins/kafka/sidecar/Cargo.toml --test real_kafka_stability soak_repeated -- --nocapture

# 宿主 Supervisor（含生命周期广播与主动停止不重启）
cargo test -p miyo-sidecar --test supervisor_e2e

# Tauri 插件包安装 / 启停与 Sidecar 环境注入
cargo test --manifest-path crates/miyo-tauri/Cargo.toml --lib commands::plugins::tests

# 前端 Sidecar 状态与 ui-sidecar 激活/停用
cd frontend && npx vitest run src/plugins/sidecarState.spec.ts src/plugins/manager.spec.ts

# UI 构建与产物校验
cd plugins/kafka/ui && npm run typecheck && npm run build && npm run check
```

真实 Kafka 验收覆盖：PLAINTEXT 连接 / 状态 / Broker 元数据 / 断开 / 重连、配置复制 / 设为默认 / 删除、运行中删除释放资源、失败原因展示，以及 SASL 错误凭据不落明文 / 不进响应与日志、GSSAPI 明确拒绝；协议矩阵额外真实验证 SSL、SASL_PLAINTEXT、SASL_SSL 与 SASL/PLAIN、SCRAM-SHA-256、SCRAM-SHA-512。

真实 Kafka Topic 管理验收覆盖：创建（带配置）、重复创建的真实 Broker 错误、列表与搜索数据源、详情中的 Partition / Leader / Replica / ISR / 配置项、修改配置并验证未提交动态配置不被重置、重置配置、增加 Partition、删除 Topic、删除确认与名称匹配门禁、删除后列表与详情消失、删除不存在 Topic 的错误。

真实 Kafka Producer 验收覆盖：创建 Topic、发送 JSON 消息（Key、Headers、指定 Partition）、验证 success / Topic / Partition / Offset / Timestamp / Key / 字节数、连续发送两条自动分区消息、发送不存在 Topic 的错误路径，并用真实 Kafka Consumer 拉取验证 3 条消息的 payload、Key、Headers 与 Partition 均真实存在。

真实 Kafka Consumer 验收覆盖：创建 Topic 并写入 5 条带 Key / Headers 的 JSON 消息；Earliest 实时消费至最大条数并验证消息字段；Offset 定位、暂停后写入新消息不产生批次、继续后接收新消息、停止并确认无活动任务；指定 Offset 最大条数消费；时间范围定位（起始 / 结束时间戳）只返回范围内 Offset；Latest 接收启动后新消息；校验非法 Offset 模式、无效 Partition 与不存在 Topic 的错误路径。

真实 Kafka Topic 消费者与消息查询验收覆盖：`topic_consumers` 返回运行中与空闲 Group 的成员分配、Committed Offset、LEO、Lag；`topic_message_search` 按 Key 中的业务 messageId 过滤与按 Partition + Offset 精确定位；`message_consumers` 在消息 Offset 小于 / 等于 / 大于 committed offset 时分别返回 `consumed` / `pending` / `behind`，并校验查询不改变 Group 状态与提交 Offset。

真实 Kafka Consumer Group 验收覆盖：创建 2 分区 Topic，写入 5 + 3 条消息；启动真实 Consumer 组订阅并提交 8 条消息；查询列表与详情验证 `Stable` 状态、成员 Client ID、分配两个 Partition、每分区 Committed Offset / LEO / Lag 与 100% 进度；再写入 3 条消息但不 poll Consumer，验证 LEO 增长、Committed 不变、Lag=3 与进度约 72.7%；重复查询确认 Group 状态 / 成员 / Offset 未变化；关闭 Consumer 后验证 Group 变为 `Empty`、成员清空但已提交 Offset 与 Lag 仍可查询；不存在 Group 返回 `GROUP_NOT_FOUND`。

## 开发

主题只在 iframe 内生效（跟随系统 / 浅色 / 深色），Miyo 宿主主题不会被子插件修改。Consumer Groups 的 Offset 重置 / 提交 / 删除等写操作尚未接入；当前页面只提供只读观察，不提供任何假 Group 或假 Offset 数据。

## Task 9 稳定性与发布验收

- **断连恢复**：通过可控 TCP 代理切断全部 Broker 连接，验证 Consumer 任务不退出、不重启 Sidecar，恢复网络后继续消费断连期间写入的消息；`AllBrokersDown` / `BrokerTransportFailure` 等可恢复错误由任务循环退避等待重连，认证失败与 Offset 越界仍返回 `task.error`。
- **资源释放**：真实 Consumer 在所有退出路径（完成 / 取消 / 事件通道关闭 / 异常）都通过 blocking 线程显式 close 后 drop；任务取消超时后 abort 并等待任务结束；10 轮连接 / 消费 / 断开浸泡测试检查 `health.connections=0`、`active_tasks=0` 与 RSS 无明显增长。
- **大消息与协议边界**：验证 900 KB 消息完整生产与消费、超过 Broker 默认 `message.max.bytes` 的 1.2 MB 消息返回错误而不影响 Sidecar、超过 8 MiB 协议帧在 Supervisor 发送阶段被拒绝。
- **大量消息与并发**：1000 条消息通过 32 并发 produce 写入 3 分区 Topic，再由单个调试 Consumer 以 `max_messages=1000` 消费，验证无丢失、无重复、任务结束后计数归零；两个安全协议连接可同时消费，断开其中一个只取消其自身的 Consumer。
- **认证 / TLS 异常**：非法 CA PEM、错误 SASL 密码均返回 `CONNECTION_FAILED`、不泄露密码、不遗留连接；修正配置后可恢复连接。
- **日志与协议隔离**：`RUST_LOG=trace` 下连续调用未知方法与模拟连接，stdout 协议帧仍可完整解析；Sidecar 日志不含测试密码。
- **跨平台打包**：共用 [`.github/workflows/plugin-release.yml`](../../.github/workflows/plugin-release.yml) 在 macOS arm64 / x64、Linux x64、Windows x64 原生 runner 构建并签名，产物按平台命名；`.github/workflows/ci.yml` 在三平台执行 Kafka Sidecar 单测、Clippy、UI 构建与未签名打包冒烟。
- **依赖隔离**：Kafka Sidecar 是独立 Cargo workspace；主程序 `cargo tree` 不包含 `rdkafka`，根 `Cargo.lock` 不因插件新增 Kafka 依赖。
- **真实包与桌面窗口**：本机 `.miyo` 包经宿主 `install_impl` 解包安装后，以包内 `bin/kafka-sidecar` 完成真实握手与 `health`；当前 dev 桌面窗口（WKWebView）加载已安装插件并拉起 Sidecar，退出 Miyo 后 Sidecar 回收；`MIYO_DEV_KEEP_DB=1` 保留 dev 插件记录并支持重启复现。
- **本地 dev 注意**：debug 构建默认启动前清库，普通 `npm run tauri dev` 会删除已安装外部插件记录；调试插件请使用 `MIYO_DEV_KEEP_DB=1 npm --prefix frontend run tauri dev`。
- **依赖扫描**：`cargo audit` 对 Kafka Sidecar 独立 workspace 报告 0 漏洞、1 条 `chrono` unmaintained 提示；根 workspace 另有 17 项主程序依赖公告，需供应链单独处理。
