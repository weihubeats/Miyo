# Miyo 插件与开发者工作台

Miyo 内置 **Java 方法实时调试**（`com.miyo.java-debug`），并通过独立的 `ui-sidecar` 插件体系提供 **Kafka 调试工作台**（`com.miyo.kafka`）与 **XXL-JOB 管理工作台**（`com.miyo.xxl-job`）。三者都遵循 Miyo 的本地优先原则：不依赖云端账号，凭据留在本地，敏感操作有明确确认与权限边界。

> 插件通过官方签名插件市场分发与安装；生命周期（安装 → 启用 → 更新 / 回滚 → 停用 → 卸载）与权限确认详见 [PLUGIN-SYSTEM.md](PLUGIN-SYSTEM.md) 与 [plugin/MARKETPLACE.md](plugin/MARKETPLACE.md)。

> 以下截图使用示例数据展示界面布局，均为真实插件界面渲染；连接信息、Topic 与消息内容为虚构样例。

![插件中心 · 官方签名市场](imags/plugins.png)

## Java 方法实时调试（Attach 2.0）

**定位**：不修改目标应用源码、不引入 SDK、不改 `pom.xml` / `build.gradle`、不重启进程，即可发现本机 JVM、动态注入调试 Agent，浏览已加载类 / Spring Bean / 方法并受控反射调用。

**入口**：Miyo 左侧导航「Java 方法调试」→ 默认「本地进程（Attach）」模式。

![Java 方法实时调试工作台](imags/java-debug.png)

### 核心能力

| 能力 | 说明 |
| --- | --- |
| 自动发现本机 Java 进程 | OS 进程扫描 + Attach Listener 交叉，脱敏命令行与 JVM 参数，标注 JDK 版本、运行时长、可 Attach 状态 |
| 用户确认后注入 Agent | 高危动作二次确认；`miyo-attach-launcher.jar` 通过 JDK Attach API 短进程注入 `miyo-java-agent.jar`，Agent 仅在回环地址监听并使用 token 鉴权 |
| 类 / Bean / 方法浏览 | 已加载类按业务代码优先分类（业务 / Spring Bean / 三方依赖 / JDK / 未识别），支持搜索、过滤、Spring 上下文与 Bean 清单 |
| 受控反射调用 | 方法带风险分级（`safe` / `instance` / `destructive` / `blocked`），支持 Bean / 静态 / 新建实例三种解析路径；参数结构chema 与表单 / JSON 双编辑；一键「保存到项目」与「保存为测试用例」 |
| 安全边界 | 注入确认 + token 鉴权 + 黑名单 + 可赋值性校验；危险操作需显式确认；Agent 可卸载（类不可卸载，语义诚实） |
| 兼容模式 | 保留 v1「Runtime SDK」入口，供已接入 SDK 的旧项目或远程调试使用；调试历史、集成测试 Java 步骤与 MCP Java 工具共用同一执行链路 |

### 快速上手

1. 启动任意本机 Java / Spring Boot 应用（无需添加任何依赖或启动参数）。
2. 在 Miyo 打开「Java 方法调试」，等待进程列表自动刷新（5s 轮询），或直接输入 PID。
3. 点击目标进程的「连接」，阅读注入确认说明后确认；顶部状态条显示 `已连接` 与 PID。
4. 在中间类浏览器按分类 / 关键字定位类，选择方法后填写参数并执行，右侧查看返回结果、异常堆栈与执行耗时。

完整架构、Agent 协议 v2、分类算法、Spring 策略梯子、兼容性矩阵与已知限制见 **[docs/JAVA-DEBUG.md](JAVA-DEBUG.md)**。

## Kafka 调试工作台（`com.miyo.kafka`）

**定位**：独立发布、独立升级的 `ui-sidecar` 插件，内置 `rdkafka` 原生 Sidecar，不需要额外安装 Java、Kafka CLI 或 librdkafka。最低 Miyo 版本 **0.0.86**，当前版本 **0.1.3**。

![Kafka 插件概览](imags/kafka-overview.png)

### 核心能力

| 工作区 | 说明 |
| --- | --- |
| 概览 | 集群 Broker / Topic / Partition / Consumer Group 健康概览、ISR 不足与离线分区告警、最近活动与 Sidecar 运行状态 |
| 集群管理 | 多集群连接 CRUD、复制、设为默认、测试连接与切换；`PLAINTEXT` / `SSL` / `SASL_PLAINTEXT` / `SASL_SSL`，`SASL/PLAIN`、`SCRAM-SHA-256/512`，PEM CA / 客户端证书 |
| Topics | 按关键字搜索、Partition 与 Leader / Replica / ISR、配置项查看、创建 Topic、修改配置、扩容 Partition、删除 Topic（默认只读锁定，危险操作需显式确认并二次校验 Topic 名） |
| 消息生产 | Key / Value / Headers 分栏编辑，JSON / Text / Raw 格式，批量导入发送，等待真实 Delivery Report 后展示 Partition、Offset 与耗时 |
| 消息消费 | 独立调试 Group（**不提交 Offset，不影响业务 Consumer Group**），支持 `earliest` / `latest` / offset / timestamp 起点、暂停 / 继续 / 停止、跨 Tab 保持运行状态 |
| Consumer Groups | 只读观察成员分配、提交 Offset、LEO 与 Lag；按 Group / Topic / Partition 定位消费积压与 Lag 趋势（1300+ Group 集群分批加载） |
| 消息检索 | 按业务 `messageId` 或 `Partition + Offset` 检索 Topic 消息，查看消费者与消费进度推断 |
| Brokers | 在线 Broker、机架与 Leader 分区分布、健康分区与问题分区 |

![Kafka Topics 工作区](imags/kafka-topics.png)

![Kafka Consumer Groups 消费积压观察](imags/kafka-groups.png)

![Kafka 消息生产工作区](imags/kafka-produce.png)

### 安全与隔离

- 连接密码与客户端私钥以 `miyo-secret` 的 **AES-256-GCM** 加密落盘；接口只返回 `has_password` / `has_client_key` 布尔值，明文不会进入响应、日志或磁盘。
- 调试消费使用独立 Group 并手动 Assign 分区，`enable.auto.commit=false`，**不会提交 Offset 或触发 Rebalance**，不干扰业务消费组。
- 插件以独立 Sidecar 进程运行，受 supervise 握手鉴权、崩溃退避重启与内存上限约束；停用或卸载时释放全部消费任务与连接。

### 安装与升级

Kafka 插件与 Miyo 主程序独立构建发布，按平台分发单平台包 `com.miyo.kafka-<version>-<platform>.miyo`（发布 tag `kafka-v<version>`，官方 Ed25519 签名，附带 `SHA256SUMS.txt`）：

1. 确认 Miyo ≥ 0.0.86，打开「插件管理 → 安装本地插件」，选择对应平台的 `.miyo` 构建包。
2. 检查签名信任级与文件完整性，确认安装后点击「启用」；启用时先启动 Sidecar 并完成握手，再注册导航与沙箱 iframe。
3. 升级安装新包会原子换入并保留上一版本作为回滚点；可在插件详情中「回滚到上一版本」。

安装、配置、排错与发布流程的完整文档见 **[plugins/kafka/README.md](../plugins/kafka/README.md)** 及其 [docs 目录](../plugins/kafka/docs/INSTALLATION.md)。

## XXL-JOB 管理工作台（`com.miyo.xxl-job`）

**定位**：独立发布、独立升级的 `ui-sidecar` 插件，通过 XXL-JOB Admin HTTP API 提供任务与调度管理，**不直连数据库**。最低 Miyo 版本 **0.0.86**，当前版本 **0.0.1**。

### 核心能力

| 能力 | 说明 |
| --- | --- |
| Admin 实例管理 | 多实例增删改 / 复制 / 设为默认 / 测试连接；生产实例标记；密码 AES-256-GCM 加密，Cookie 仅在 Sidecar 内存 |
| 认证适配 | 旧版 `/login` 与 3.2+ xxl-sso 自动回退；会话过期状态可见 |
| 调度总览 | 任务、执行器与日志统计、趋势图、失败排行与最近记录 |
| 任务管理 | 分页筛选、创建 / 编辑 / 启停 / 删除、手动触发、查看日志；Cron 以 Admin `nextTriggerTime` 交叉校验 |
| GLUE 工作台 | CodeMirror 6 源码编辑、保存前 diff、历史版本解析 / 对比 / 回滚、未保存离开拦截 |
| Cron 调试 | Quartz 6/7 段校验、模板、时区与 DST、本地连续执行时间 |
| 执行器与日志 | 执行器卡片 / 节点管理；调度与执行日志分页、失败筛选、运行中跟踪、终止 / 停止调度 / 重触发 |

### 安装

- 在插件市场远程安装，或从 [XXL-JOB 插件 Release](https://github.com/weihubeats/Miyo/releases/tag/xxl-job-v0.0.1) 下载四平台 `.miyo` 包并用 `SHA256SUMS.txt` 校验。
- 详细安装、配置、安全边界与排错见 [plugins/xxl-job/README.md](../plugins/xxl-job/README.md)。

## 相关文档

- [Java 方法实时调试 2.0 架构与实测](JAVA-DEBUG.md)
- [插件系统：Manifest / SDK / 权限 / 沙箱](PLUGIN-SYSTEM.md)
- [插件市场与签名](plugin/MARKETPLACE.md)
- [Kafka 插件安装与配置](../plugins/kafka/docs/INSTALLATION.md)
- [XXL-JOB 插件说明](../plugins/xxl-job/README.md)
