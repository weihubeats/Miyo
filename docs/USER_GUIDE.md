# Miyo 用户使用手册

**语言 / Language**：[简体中文](USER_GUIDE.md) · [English](en/USER_GUIDE.md)

面向最终用户。**不需要安装 Rust、不需要任何命令行知识**，下载安装包后双击即可使用。

- 文档对应版本：**0.0.90**（以应用「关于」页或 `frontend/src-tauri/tauri.conf.json` 为准；版本变化见 [CHANGELOG.md](../CHANGELOG.md)）
- 支持平台：Windows 10/11、macOS 11+、Linux（常用桌面环境）
- 产品定位：本地优先的**开发者综合调试工具**——API 调试、集成测试与业务流程编排、测试套件与批量执行、实时调试、Mock、AI 自动化测试、Agent / MCP 与插件工作台

---

## 1. 初次启动

### 1.1 安装

| 平台 | 安装包 | 说明 |
| --- | --- | --- |
| Windows | `Miyo_<版本>_x64-setup.exe`（NSIS） | SmartScreen 提示时点「更多信息 → 仍要运行」 |
| macOS | `Miyo_<版本>_aarch64.dmg` / `x64.dmg` | 未公证，首次右键应用 →「打开」；若提示「已损坏」执行 `xattr -cr /Applications/Miyo.app` |
| Linux | `.deb` / `.rpm` / `.AppImage` | 依赖系统 WebKit/GTK 库（webkit2gtk-4.1、gtk-3） |

安装包从 [GitHub Releases](https://github.com/weihubeats/Miyo/releases) 获取；应用内「关于 → Check for Updates」支持自动更新。

### 1.2 首次启动

首次启动会自动初始化本地 SQLite 数据库（无需联网、无需注册），默认使用系统数据目录中的 `Miyo` 目录（开发构建使用 `Miyo-dev` 隔离）。首页展示统计卡片、项目列表与创建工作区入口：

顶部栏包含：品牌、**工作台切换器**、项目标签、环境选择器、文档 / Mock / 工具入口、设置与反馈。`Ctrl/⌘+K` 可打开全局命令面板。

---

## 2. 项目管理

- 首页「创建项目」，填写名称与基础地址（`base_url`，可在请求中使用 `{{base_url}}`）。
- 项目按团队分组管理（当前团队是项目容器，不做成员权限）；可新建 / 重命名 / 删除团队（含有项目的团队不可删除）。
- 工作区左侧为文件夹 / 接口目录树，支持多选（Ctrl/⌘ 点击、Shift 同层连选）、批量移动 / 删除。
- 删除接口或文件夹后，Toast 提供单级「撤销」（8 秒内有效）。
- 顶栏项目标签支持多项目快速切换，草稿与打开页签跨项目保留。
- 快捷键帮助：`Ctrl+/` 或快捷键列表；可在设置中自定义常用快捷键。

---

## 3. API 调试

### 3.1 请求编辑

- 地址栏支持方法（HTTP 方法 + `GRPC`）、路径、Base URL 解析与发送；支持 `Ctrl/⌘+Enter` 发送、`Ctrl/⌘+S` 保存。
- 请求地址栏可直接粘贴 cURL：自动识别方法 / URL / Header / Body / Basic Auth 并回填当前接口。
- 配置页签：**Params / Headers / Body / Auth / Path（路径变量）/ 脚本 / Examples / Code**。
- Body 支持 none / form-data / x-www-form-urlencoded / raw（JSON、Text 等）/ binary / GraphQL，各模式独立保存内容；JSON 支持格式化 / 压缩 / 复制。
- Auth 支持 None / Basic / Bearer / API Key / OAuth2（授权码、客户端凭证、密码、隐式）；令牌自动附加。
- 接口编辑器的二级视图：**调试 / 设计 / 文档预览 / 测试用例 / Mock**（旧版的「Tests」页签已下线，断言在「测试用例」中维护；前置 / 后置脚本在配置页「脚本」中编辑）。

### 3.2 响应查看

- 响应区展示状态码、耗时、大小、响应头与正文；JSON 自动美化，支持树形 / 原始视图。
- 响应区左侧「请求」页签展示本次实际发出的请求（渲染后的 URL、Query、请求头、Cookie、Body），仅临时展示。
- 支持响应查找、全屏 / 最大化、下载响应体到本地；请求历史支持关键字与状态筛选、重发、删除。

### 3.3 GraphQL 与实时调试

- **GraphQL**：工作台入口 / 路由 `/graphql`，输入地址、Query、Variables、OperationName 发送；区分 `data` 与 `errors`；可保存为目录树接口或生成代码。
- **实时调试**：路由 `/realtime`，支持独立弹出窗口。
  - WebSocket：收发文本帧 / Ping、自动重连开关、消息日志上限 500 条。
  - SSE：按事件帧解析（event/data/id），展示 `Last-Event-ID` 续传位点。

### 3.4 代码生成与导入导出

- 地址栏「生成代码」：cURL / JavaScript (fetch) / Java / Go / Rust / Python / PHP，输出渲染后请求（含变量替换与认证头）。
- 导入：OpenAPI 3.0 / 3.1 / Swagger 2.0 / Postman Collection v2.1（JSON 或 YAML）、cURL、多语言代码片段；3.1 归一化为 3.0 子集，`webhooks` 会被忽略。
- 导出：OpenAPI、Markdown 文档、项目 JSON 备份。

---

## 4. 环境变量

- 环境按项目归属：设置页或顶栏环境管理器中为当前项目新建 / 编辑环境，每个环境包含变量、一个 `base_url`（可含 `{{变量}}`）以及全局变量 / 全局参数。
- 变量写法 `{{name}}` 可用于 URL、Params、Headers、Body、Auth 等任意位置；解析优先级为环境 > 项目 > 内置变量（`$uuid`、`$timestamp`、`$isoTimestamp`、`$randomInt` 等）。
- 环境变量值使用 AES-256-GCM 加密落盘（密钥位于数据目录 `master.key`，**请勿删除**）。
- 顶部环境选择器按项目记住上次激活环境；支持环境导入 / 导出（Miyo 原生 JSON / Postman Environment）。
- 设置页可配置全局 HTTP 代理、TLS 证书选项；Cookie Jar 自动回放登录态，侧栏 Cookie 页可查看 / 按域清理，Headers 页可按请求禁用 Cookie 回放。
- 设置页管理自增序列（`{{$seq}}` 等）、请求超时、主题三档（跟随系统 / 深色 / 浅色）与数据目录。

---

## 5. API 自动化测试

- 接口二级视图「测试用例」（`TestCasesPanel` + `TestCaseDrawer`）支持一个接口维护多个用例：
  - 每个用例拥有独立方法、路径、参数、请求头、Body、断言与提取规则；
  - 列表支持名称 / 方法 / 路径 / Body / 参数与请求头搜索，可按分类筛选；
  - 用例内请求 Body 支持查找高亮（`⌘F/Ctrl+F`）、格式切换与差异对比；
  - 单个运行、全部运行、取消、查看结果与历史。
- 测试断言类型包含状态码、响应体包含、JSONPath、耗时、`graphql_errors`、`length` 等；提取规则把响应值写入变量供后续用例 / 场景使用。
- 压测：在设置 / 工具入口运行并发基准，配置并发数与总请求数，输出成功 / 失败、QPS、平均耗时、P50/P90/P99 与错误样例，可取消。
- 测试历史保留执行结果，可查看逐条明细、失败原因与历史对比。
- 无头 CI：使用 `miyo-cli` 在终端运行备份 / 集合，输出 JUnit 报告，详见 [CLI.md](CLI.md)。

---

## 6. 集成测试

入口：工作台切换器 / 导航「集成测试」（`/integration`）。

- **场景库**：管理项目内的多接口业务流程；场景按目录（含多级文件夹）分类，可搜索、复制、删除、勾选批量执行。
- **工作流编辑器**：按顺序编排接口步骤，配置请求、参数、提取规则（`extract`）与断言；前一步提取的变量通过 `{{var}}` 供后续步骤使用。
- **执行**：支持单场景运行、矩阵行运行、目录批量运行；运行中可取消；结果按步骤展示请求、响应、提取变量与断言明细。
- **执行历史**：统一历史页支持按场景 / 目录 / 套件 / 批次 / 环境 / 状态 / 失败分类 / 时间筛选，展示成功率趋势、失败步骤定位、两次运行对比与 CSV / JSON 报告导出（详见 [TEST-HISTORY.md](TEST-HISTORY.md)）。
- **失败分析**：失败运行可调用 AI 失败分析（需配置 AI 模型）生成根因建议与修复草稿。

---

## 7. 测试套件

入口：集成测试 → 「测试套件」页签。

- 套件是项目级场景集合（保存场景引用、顺序与启用状态，不复制场景内容）；同一场景可被多个套件引用。
- 批量执行配置：串行 / 并行（1–50 并发）、失败处理策略（继续 / 停止 / 重试 / 跳过未开始项）、是否跳过禁用场景；执行环境跟随当前激活环境。
- 批次支持**暂停 / 恢复 / 取消**、失败项重试与整批重跑；批次报告展示各场景结果、失败步骤、失败分类与耗时，可导出 CSV / JSON。
- 应用异常退出后，启动时自动把遗留批次标记为 `interrupted`，可在批次详情中恢复或重跑。
- 详细数据模型与状态机见 [TEST-SUITES.md](TEST-SUITES.md)。

---

## 8. Mock

- 设置页 / 顶栏 Mock 菜单启动 Mock Server：默认监听 `http://127.0.0.1:4010`，端口被占用时自动递增探测。
- 匹配优先级：**Mock 规则**（方法 + 路径 + Header + Body 条件）优先，未命中时回归接口「响应示例」（在接口二级视图 Mock / 文档处维护）。
- 模板变量：`{{params.id}}`、`{{query.name}}`、`{{headers.X-Token}}`、`{{mock.uuid|email|name|word|timestamp|int}}` 等。
- 支持延迟（`delay_ms`）与故障注入（`fault_rate_pct` + `fault_status`）；修改规则或接口后可热重载。
- Mock 状态在顶栏展示，支持启动 / 停止与规则管理。

---

## 9. 实时调试

- WebSocket / SSE 独立工作台（见 3.3）；可弹出独立窗口，窗口内不显示主 Brand / 返回钮，仅保留连接上下文与状态。
- WebSocket 支持发送文本帧、Ping、自动重连、连接历史与收发统计；SSE 支持按帧解析与 `Last-Event-ID`。
- 实时调试路由为 `/realtime`，通过顶栏工作台切换器在核心工作台间切换。

---

## 10. AI 自动化测试工作区

入口：工作台切换器 →「AI 自动化测试」（`/ai-test`，页面带「测试中」标记，功能仍在演进）。

- **前置配置**：设置 → AI 模型，填写 OpenAI 兼容的 Base URL / API Key / 模型名（可选 Temperature、Max Tokens），并可「测试连接」。
- **会话管理**：支持新建会话、完整历史会话列表、搜索、切换与删除（二次确认）；标题省略并带完整提示；会话按项目隔离。
- **对话体验**：流式输出、智能跟随滚动（向上阅读时暂停并显示「回到最新」）、Markdown 与围栏代码块复制、工具调用卡（参数 / 结果摘要、耗时、错误原因、展开查看完整 JSON）、副作用审批卡（风险等级、目标项目 / 对象、后果说明、参数折叠、防重复提交、失败恢复）。
- **AI 工具与产物**：Agent 可按权限调用项目 / 接口 / 场景 / 用例 / 运行分析等工具；右侧产物区统一展示场景草稿、用例草稿、修复方案、失败分析、覆盖率报告与依赖关系，支持收起 / 展开、生成时间与所属会话、跳转对应操作。
- **安全**：有副作用的工具调用会暂停并等待明确批准 / 拒绝；AI 模型配置与密钥只保存在本机。

---

## 11. Java 调试

- 内置工作台 `com.miyo.java-debug`（Java 方法实时调试 Attach 2.0），默认使用「本地进程（Attach）」模式：
  - 自动发现本机 Java 进程（进程扫描 + Attach Listener 交叉校验），用户确认后注入调试 Agent；
  - 浏览已加载类 / Spring Bean / 方法，按风险分级受控反射调用，展示返回值、异常堆栈与耗时；
  - 保留 v1「Runtime SDK」兼容模式；
  - 方法可保存到项目或保存为测试用例，调试历史与集成测试 Java 步骤、MCP Java 工具共用执行链路。
- 详细架构、协议、兼容性与限制见 [JAVA-DEBUG.md](JAVA-DEBUG.md)。

---

## 12. 插件安装和管理

入口：工作台切换器 / 导航「插件中心」（`/plugins`）。

- **市场页签**：从官方静态签名索引发现插件，展示版本、作者、权限清单、兼容性与分类；支持搜索 / 分类筛选、复制下载地址、远程安装（下载 → 检视 → 权限确认 → 安装 → 启用）；当前平台无可用包时显示「当前平台不支持」并禁用安装。
- **已安装页签**：查看运行状态、启用 / 停用、更新、回滚到历史版本、卸载（可选保留或清理数据）；插件生命周期与健康状态（Sidecar PID / 版本 / 重启次数）可见。
- **本地安装**：选择 `.miyo` 包或粘贴 / 拖入远程地址，检视 manifest、签名信任级（官方 / 第三方 / 未签名）与文件完整性后，逐项确认权限（高风险权限需单独勾选）再安装。
- **市场签名索引**：索引使用 Ed25519 签名，宿主验证失败会拒绝展示；签名规则与插件包签名规范见 [plugin/SIGNING.md](plugin/SIGNING.md)、[plugin/MARKETPLACE.md](plugin/MARKETPLACE.md)。
- **插件体系**：插件路由与导航项由运行时注册表动态注册，停用 / 卸载自动回收；插件详情、权限、SDK 与沙箱见 [PLUGIN-SYSTEM.md](PLUGIN-SYSTEM.md)。

---

## 13. Kafka

- 插件 `com.miyo.kafka`（当前 **0.1.3**，要求 Miyo ≥ 0.0.86）为独立发布的 `ui-sidecar` 插件，自带 `rdkafka` Sidecar；可在插件市场远程安装，或从 [kafka-v0.1.3 Release](https://github.com/weihubeats/Miyo/releases/tag/kafka-v0.1.3) 下载平台包本地安装。
- 能力：多集群连接配置（PLAINTEXT / SSL / SASL_PLAINTEXT / SASL_SSL、PLAIN / SCRAM-SHA-256/512）、Topic 管理与配置、消息生产（JSON / Text / Raw、Headers、模板、连续发送）、独立调试消费（Earliest / Latest / Offset / 时间范围、暂停继续、跨 Tab 保持运行、虚拟滚动）、Consumer Group 只读观察（成员、Offset、LEO、Lag）、Topic 消费者与消息检索（业务 messageId / Partition+Offset 与消费进度推断）、Brokers 视图。
- 安全：密码与客户端私钥 AES-256-GCM 加密；调试消费使用独立 Group 且不提交 Offset，不影响业务消费组。
- 完整安装、配置与排错见 [plugins/kafka/README.md](../plugins/kafka/README.md) 及 `plugins/kafka/docs/`。

---

## 14. XXL-JOB

- 插件 `com.miyo.xxl-job`（当前 **0.0.1**，要求 Miyo ≥ 0.0.86）为独立发布的 `ui-sidecar` 插件，所有业务数据来自 XXL-JOB Admin HTTP API，不直连数据库。
- 能力：多 Admin 实例管理（密码 AES-256-GCM 加密）、登录会话适配（旧版 `/login` 与 3.2+ xxl-sso 自动回退）、调度总览、任务管理与手动触发、GLUE 开发工作台（源码编辑 / 差异预览 / 历史版本与回滚）、Cron 调试（Quartz 校验、模板、时区与 DST）、执行器管理、调度 / 执行日志与失败重跑 / 终止。
- 发布与安装：[XXL-JOB 插件 Release](https://github.com/weihubeats/Miyo/releases/tag/xxl-job-v0.0.1) 提供四平台 `.miyo` 与 `SHA256SUMS.txt`，也可在插件市场远程安装。
- 完整安装、配置、安全与排错见 [plugins/xxl-job/README.md](../plugins/xxl-job/README.md)。

---

## 15. Agent / MCP

- Miyo 启动时自动拉起仅绑定 `127.0.0.1` 的 **Agent 控制面**（端口 4110–4129 探测，实际端口以数据目录 `agent-port` 为准），使用 Bearer Token 鉴权（`agent-token`，0600）。
- 推荐使用 **MCP Server**（`miyo-mcp` 随安装包内置）：可让 Claude Code / Cursor / OpenCode 等 AI 客户端调用 48 个工具，覆盖接口导入 / 查询 / 执行、集成场景编排与运行、测试用例、运行分析与环境查询。
- 设置 → MCP 服务支持一键配置全局 AI 客户端、安装 Miyo Skill、按工具单独启停。
- 任意 HTTP 客户端可直接调用 `/agent/*` 路由（详见 [AGENT.md](AGENT.md)）。
- AI 测试工作区使用独立的 OpenAI 兼容模型配置（设置 → AI 模型），与外部 MCP Agent 共用工具权限与脱敏体系。

---

## 16. 备份和团队同步

### 16.1 备份与恢复

- 设置 → 数据与备份：导出当前项目 JSON（接口 / 环境 / Mock / 响应示例 / 测试用例 + 全局设置快照与全局变量 / 参数），经目录选择框保存。
- 导入恢复会创建**全新项目**并重映射全部 ID，不覆盖现有数据；全局配置只补缺失项。
- 数据目录还包含 `snapshots/`（升级前自动快照，保留 5 份）、`logs/`、`exports/`；可更改数据目录（需重启，`MIYO_DATA_DIR` 优先级更高）。

### 16.2 团队同步

- 当前已实现 **git 远端**同步：为团队配置 git 仓库地址后，可推 / 拉项目快照；推前自动脱敏凭证，拉取前展示差异并自动留档本地备份（`sync/backups/`）。
- **S3 与数据库远端当前仍为规划中**，界面不会提供可用入口；不会伪装为已实现功能。
- 同步是显式快照动作，本地 SQLite 始终是唯一真源。

---

## 17. 常见问题

| 问题 | 处理 |
| --- | --- |
| 首次打开被系统拦截 | Windows SmartScreen 点「更多信息 → 仍要运行」；macOS 右键应用 →「打开」；「已损坏」执行 `xattr -cr /Applications/Miyo.app` |
| Linux 启动缺库 | 安装 `webkit2gtk-4.1` / `gtk-3` 对应发行版包 |
| 环境变量显示异常 | 检查数据目录 `master.key` 是否被删除，必要时用备份 JSON 恢复 |
| Mock 端口被占用 | 自动递增端口；或停止占用端口的进程 |
| 导入 OpenAPI 失败 | 支持 OpenAPI 3.0 / 3.1 / Swagger 2.0 / Postman v2.1（JSON/YAML）；3.1 自动归一化，`webhooks` 忽略 |
| 数据库损坏 | 启动时执行完整性检查；可将 `snapshots/` 快照复制回 `miyo.db` 或从备份恢复 |
| 插件不可见 / 无法启用 | 确认已安装并启用、Miyo 版本满足 `min_app_version`、平台受支持；检查签名信任级与权限确认 |
| AI 测试工作区提示未配置 | 设置 → AI 模型填写 OpenAI 兼容配置并测试连接 |
| Agent / MCP 无响应 | 先启动桌面端；确认 `agent-port` / `agent-token` 与客户端配置一致（注意 dev / 正式目录隔离） |
| 请求超时 | 设置页调大全局超时；压测或大文件下载适当放宽 |
| 反馈问题 | 顶栏「反馈」生成本机诊断报告，附到 GitHub Issue |
