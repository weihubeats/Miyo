# Miyo 架构

**语言 / Language**：[简体中文](ARCHITECTURE.md) · [English](en/ARCHITECTURE.md)

本文档反映**当前 main 分支代码**（Tauri 2 迁移之后），取代 `docs/SPEC.md` 中旧的 Dioxus 架构章节。若文档与代码不一致，以代码为准，并请更新本文档。当前应用版本 **0.0.90**（`frontend/src-tauri/tauri.conf.json`）。

## 1. 总览

![Miyo 系统架构](imags/architecture.webp)

（可编辑源文件：[imags/architecture.svg](imags/architecture.svg)）

```mermaid
graph TB
    subgraph WebView["Layer 1 · 前端 WebView（Vue 3 + TS）"]
        UI[domains/ 视图<br/>API 调试 / 集成测试 / 实时 / AI 测试 / 插件]
        ST[Pinia stores<br/>workspace / locale / theme / plugins]
        SDK[plugin SDK + iframe 宿主<br/>PluginManager / hostBridge]
    end

    subgraph Cmd["Layer 2 · Tauri 插件 miyo（crates/miyo-tauri）"]
        IPC[289 个 plugin:miyo|* 命令<br/>命令层编排 / 门禁 / 审计]
        EV[事件推送<br/>miyo:load-progress / miyo:sidecar-lifecycle ...]
    end

    subgraph Domain["Layer 3 · 领域层（纯 Rust 库，24 个 workspace crate）"]
        Core[miyo-core / miyo-storage]
        Net[miyo-http / miyo-grpc / miyo-oauth / miyo-mock / miyo-test]
        INT[miyo-openapi / miyo-codegen / miyo-backup / miyo-sync / miyo-secret]
        PLG[miyo-plugin / miyo-sidecar / miyo-sign]
        AI[miyo-agent / miyo-mcp / miyo-ai]
        JV[miyo-java / miyo-java-attach]
        TSK[miyo-tasks / miyo-cli / miyo-demo / miyo-smoke]
    end

    subgraph Proc["进程外组件"]
        Sidecar[插件 Sidecar 进程<br/>Kafka / XXL-JOB（stdio 协议）]
        Jvm[目标 JVM<br/>调用时临时注入 Attach Agent]
        Mcp[miyo-mcp<br/>独立 stdio MCP 进程]
        Agents[外部 AI 客户端 / HTTP Agent]
    end

    DB[(miyo.db<br/>SQLite + 44 个迁移)]

    UI --> ST --> IPC
    SDK --> IPC
    IPC --> Domain
    Domain --> DB
    IPC <-->|stdio 4 字节长度前缀 JSON| Sidecar
    Sidecar -->|rdkafka / Admin HTTP| Ext[Kafka / XXL-JOB Admin]
    JV <-->|回环 IPC + Token| Jvm
    Mcp -->|127.0.0.1 + Bearer| IPC
    Agents -->|127.0.0.1:4110~4129| IPC
    Agents -->|stdio| Mcp
    Domain -->|事件| EV --> ST
```

三层：

| 层 | 形态 | 位置 |
|---|---|---|
| Layer 1 · 前端 | Vue 3 + TypeScript（Vite + Tailwind 4 + Pinia） | `frontend/src/`（按 `domains/` 分域） |
| Layer 2 · 命令层 | Tauri 2 插件 `miyo`（`Builder::new("miyo")`，暴露 `plugin:miyo\|*` 命令） | `crates/miyo-tauri/`（独立 workspace） |
| Layer 3 · 领域层 | 纯库 crate，不依赖 UI 框架 | 其余 `crates/` |

前端与后端经 **Tauri IPC**（`invoke('plugin:miyo|command', args)`）通信；领域 crate 之间经 **路径依赖**（纯 Rust）直接调用，不走 IPC。插件 Sidecar、`miyo-mcp`、Java Attach Agent 都是独立进程，边界见 §9。

## 2. 技术栈（实际依赖清单）

| 模块 | 技术 |
|---|---|
| 桌面壳 | Tauri 2（`tauri` crate + `@tauri-apps/api` v2） |
| 前端 | Vue 3.5（`<script setup>`）+ TypeScript |
| 构建 | Vite + `@vitejs/plugin-vue` + Tailwind CSS 4（CSS-first，无 config 文件） |
| 状态 | Pinia（setup stores：`workspace` / `locale` / `theme` / 插件 |
| 路由 | vue-router（历史模式，单窗口 SPA；插件路由运行时动态注册） |
| 图表 | chart.js + vue-chartjs（压测结果） |
| IPC 封装 | `composables/useMiyoApi.ts`（类型安全 + 错误映射） |
| 异步运行时 | Tokio |
| 本地数据库 | SQLite + SQLx（`runtime-tokio-rustls` / `sqlite` / `migrate`，44 个迁移） |
| HTTP / gRPC / WS | reqwest（rustls/cookies/multipart/stream）+ tonic（gRPC）+ tokio-tungstenite |
| Mock Server | axum 0.8（路径语法 `{param}`） |
| OpenAPI | openapiv3 2.0（导入 / 导出） |
| 加密 / 签名 | aes-gcm（`miyo-secret`，AES-256-GCM，`master.key`）+ Ed25519（插件签名） |
| 断言 / Mock 模板 | jsonpath-rust、fake、rand |
| MCP | `miyo-mcp`（stdio JSON-RPC，48 个工具 + resources / prompts） |
| 日志 | tracing + tracing-subscriber |
| 文件对话框 | rfd |
| 插件后端 | `miyo-plugin`（校验/验签/依赖）+ `miyo-sidecar`（Supervisor，stdio 协议） |
| Java 调试 | `java/miyo-java-agent`（字节码注入）+ `miyo-attach-launcher`（一次性 Attach） |

## 3. Workspace 布局

```text
miyo/
├── Cargo.toml                   # 根 workspace：24 个纯库 crate，不含 tauri（版本 0.0.1 为占位）
├── crates/
│   ├── miyo-core/               # 领域模型、错误、变量引擎（{{name}}）、路径/数据目录
│   ├── miyo-storage/            # SQLx 迁移（migrations/ 44 个）、仓储、数据库初始化与自检
│   ├── miyo-http/               # reqwest 请求构建/发送、cURL 解析、WS 客户端
│   ├── miyo-grpc/               # gRPC 反射与调用
│   ├── miyo-openapi/            # OpenAPI 3.x / Swagger 2.0 导入导出
│   ├── miyo-mock/               # axum Mock Server（端口从 4010 探测）
│   ├── miyo-test/               # 断言 / 提取 / 场景运行器 / 测试套件批次 / 压测
│   ├── miyo-backup/             # JSON 备份 / 恢复（ID 全量重映射）
│   ├── miyo-secret/             # AES-256-GCM（环境变量值、master.key）
│   ├── miyo-codegen/            # 多语言客户端代码生成
│   ├── miyo-oauth/              # OAuth2 四种授权流程
│   ├── miyo-sign/               # Ed25519 插件 / 市场签名
│   ├── miyo-plugin/             # 插件清单校验、.miyo 解包、完整性、权限目录、依赖解析
│   ├── miyo-sidecar/            # 常驻 Sidecar Supervisor（握手 / 心跳 / 重启 / 平台限额）
│   ├── miyo-agent/              # Agent 控制面（回环 HTTP + Bearer）与统一工具注册表
│   ├── miyo-mcp/                # MCP Server 二进制（stdio）
│   ├── miyo-ai/                 # 内置 AI 测试工作区：OpenAI 兼容客户端与 Agent 循环
│   ├── miyo-java/               # Java 调试业务模型
│   ├── miyo-java-attach/        # Attach 2.0 编排（launcher 一次性进程 / Agent 会话）
│   ├── miyo-tasks/              # 后台任务注册表（运行中的场景 / 批次取消）
│   ├── miyo-sync/               # 团队同步：git 远端快照推拉（S3 / DB 规划中）
│   ├── miyo-cli/                # 无头测试运行器 miyo-cli（JUnit 输出）
│   ├── miyo-demo/               # 电商 Demo 数据与服务
│   └── miyo-smoke/              # 端到端冒烟测试
├── crates/miyo-tauri/           # 独立 workspace：Tauri 2 插件包装（§4）
├── frontend/                    # Vue 3 前端（§5）+ src-tauri/（应用壳）
├── plugins/                     # 独立发布的 ui-sidecar 插件源码
│   ├── kafka/                   # com.miyo.kafka 0.1.3（rdkafka Sidecar + Vue UI）
│   └── xxl-job/                 # com.miyo.xxl-job 0.0.1（Admin HTTP Sidecar + Vue UI）
├── java/                        # Java 调试 Agent / launcher / 示例工程
├── scripts/                     # 打包、签名、发布、官网文档生成脚本
├── website/                     # 中英双语静态落地页（GitHub Pages，docs 页由 CI 生成）
└── docs/                        # 文档（中英双语 + 专项文档）
```

> `crates/miyo-tauri` 被排除在根 workspace 之外（tauri 依赖重，避免拖慢主仓构建），经路径依赖引用 `miyo-*` crate。`links = "miyo"` 固定权限命名空间前缀，必须与 `Builder::new("miyo")` 一致。

## 4. miyo-tauri 命令层

- 入口：`crates/miyo-tauri/src/lib.rs` 的 `plugin::init()`；命令按模块拆在 `src/commands/`（40+ 文件：`project` / `folder` / `endpoint` / `environment` / `request` / `history` / `mock` / `mock_rule` / `run_history` / `scenarios` / `test_case` / `test_suites` / `plugins` / `sidecar` / `agent` / `ai` / `java_attach` / `java_debug` / `sync` / `backup` / `settings` / …），共 **289** 个 `#[tauri::command]`。
- `setup` 流程：`miyo_storage::db::init_db(...)`（创建目录 + 迁移前快照 + 完整性自检）→ `app.manage(AppState::new(db))` 持有连接池与活动上下文 → 拉起 Agent 控制面 → 超时初始化插件运行时。
- `AppState`：`SqlitePool` + 活动项目/环境 `RwLock` + Mock 状态 `Mutex` + 任务注册表。
- 错误约定：命令统一返回 `Result<T, CommandError>`；序列化为 `{ code, message }`（`VALIDATION` / `NOT_FOUND` / `DECRYPT` / `IO` / `PLUGIN_DISABLED` / …）；前端 `useMiyoApi.call()` 转成携带 `code` 的 `Error`。
- 事件推送：`AppHandle.emit(...)` 如 `miyo:load-progress`、`miyo:sidecar-lifecycle`、`miyo:plugin-sidecar-event`。
- **命令契约三处同步**（AGENTS.md 硬规则）：`build.rs` 的 `COMMANDS` 清单、`lib.rs` 的 `generate_handler!`、`permissions/default.toml` 的 `allow-xxx`；`permissions_consistency` 单测会拦截漏改。

## 5. 核心业务模块关系

```mermaid
graph LR
    EP[接口 Endpoint] --> REQ[发送链路<br/>miyo-http]
    EP --> TC[测试用例 TestCase]
    EP --> MOCK[响应示例 / Mock 规则]
    SC[集成测试场景 Scenario] -->|步骤引用| EP
    SC -->|extract/assert| MT[miyo-test 运行器]
    TC --> MT
    SUITE[测试套件 Suite] -->|引用场景| SC
    BATCH[批次 Batch] -->|批量执行| SC
    MT --> RH[执行历史 run_history / scenario_runs]
    BATCH --> RH
    AIW[AI 测试工作区] -->|工具调用| AG[miyo-agent 统一工具注册表]
    AG --> EP
    AG --> SC
    AG --> RH
    MCP[miyo-mcp] --> AG
    PLG[插件 com.miyo.kafka / xxl-job] -->|Sidecar req/evt| SB[miyo-sidecar]
```

| 模块 | 关键 crate | 说明 |
|---|---|---|
| 项目 / 目录 / 接口 / 环境 | `miyo-storage`、`miyo-core` | 项目归属环境、单一 `base_url`、变量解析优先级 环境 > 项目 > 内置 |
| 请求执行 | `miyo-http`、`miyo-oauth`、`miyo-grpc` | 请求构建、Auth、Cookie 回放、代理、超时、流式下载、WS/SSE |
| Mock | `miyo-mock` | 端口探测、规则优先、模板变量、延迟/故障注入、热重载 |
| 测试用例 / 压测 | `miyo-test`（assert / extract / load） | 多用例、断言、提取、并发压测分位耗时 |
| 集成测试 | `miyo-test::runner`、`miyo-tasks` | 场景生命周期（setup / main / teardown）、链路变量、阶段进度、取消 |
| 测试套件 / 批次 | `miyo-test::batch`、`miyo-tasks` | 串行/并发、失败策略、暂停恢复、`interrupted` 崩溃恢复 |
| AI 测试工作区 | `miyo-ai`、`miyo-agent` | OpenAI 兼容模型、流式对话、工具调用与副作用审批 |
| 插件 | `miyo-plugin`、`miyo-sidecar`、`miyo-sign` | 清单校验、生命周期、Sidecar 监督、签名市场 |
| Java 调试 | `miyo-java`、`miyo-java-attach` | 进程发现、Attach、类/Bean/方法浏览、风险分级调用 |

## 6. 前端结构

```text
frontend/
├── src/
│   ├── main.ts / App.vue           # 应用入口 + 全局错误边界 + 主题/语言初始化
│   ├── router/index.ts             # 静态核心路由：/projects /workspace /graphql /realtime
│   │                               #               /integration /plugins /ai-test
│   │                               # 插件路由由 PluginManager 激活时动态 addRoute
│   ├── domains/                    # 按业务域组织（视图 / 组件 / composable / store / spec）
│   │   ├── workspace/              # 项目首页 ProjectList、工作区 WorkspaceView、顶栏/侧栏/标签
│   │   ├── endpoint/               # 接口编辑器（Params/Headers/Body/Auth/Path/脚本/Examples/Code）、
│   │   │                           # ResponsePanel、GraphQLView、RealtimeView
│   │   ├── environment/            # 环境管理器、环境变量编辑
│   │   ├── test-case/              # TestCasesPanel、TestCaseDrawer、压测与历史
│   │   ├── integration/            # 场景库、工作流编辑器、执行结果、测试套件、执行历史
│   │   ├── mock/                   # Mock 规则、状态、日志
│   │   ├── load-test/              # 压测面板与图表
│   │   ├── agent/                  # AI 测试工作区 AiTestView（会话/对话/产物区）
│   │   ├── java-debug/             # Java 实时调试工作台
│   │   └── plugins/                # 插件中心 PluginsView（市场/已安装/详情/权限）
│   ├── plugins/                    # PluginManager / PluginRegistry / hostBridge / PluginSDK / RPC 沙箱
│   ├── components/ + components/ui # 共享组件与基础控件
│   ├── composables/                # useMiyoApi / useToast / useProgress / useTheme
│   ├── stores/                     # workspace / locale / theme
│   ├── i18n/                       # zh.ts（真源） / en.ts（键集 1:1）
│   ├── constants / theme / utils
│   ├── e2e/                        # E2E 模式内存假后端（vite.e2e.config.ts 别名替换 IPC）
│   └── types/generated/            # miyo-core 导出的 TS 绑定（CI 防漂移）
└── src-tauri/                      # Tauri 应用壳：tauri.conf.json / capabilities / icons
    └── tests/e2e/                  # Playwright 浏览器模式回归（01-api-debug … 06-theme-viewport）
```

UI 规范：`src/style.css` 定义设计令牌（`--bg-* / --text-* / --accent`）与深浅两套变量，组件只引用令牌；主题绑定 `<html data-theme>`。

## 7. 界面总览

### 首页（/projects）

![Miyo 首页（当前版本）](imags/home.webp)

- 顶栏：品牌 + **工作台切换器** + 项目标签 + 环境选择器 + 文档/Mock/工具入口 + 设置/反馈。
- 主区：项目卡片网格、统计与快速开始、新建项目、拖拽导入。

### 工作区（/workspace）

![Miyo 工作区（当前版本）](imags/api-home.webp)

- 顶栏：工作台切换器直达 API 调试 / 集成测试 / 实时调试 / AI 自动化测试 / 插件中心 / 已启用插件。
- 侧边栏：目录树（文件夹 / 接口 / 场景多级目录，多选批量操作、右键菜单）+ 请求历史。
- 请求编辑区：方法（含 `GRPC`）+ URL（支持 `{{变量}}`，地址栏可粘贴 cURL）→ 保存 / 发送 / 生成代码；
  配置页签 **Params / Headers / Body / Auth / Path / 脚本 / Examples / Code**；
  二级视图 **调试 / 设计 / 文档预览 / 测试用例 / Mock**（旧版独立 Tests / Docs 页签已下线）。
- 响应面板：状态码 / 耗时 / 大小 / 响应头 / 格式化 JSON 树 / Raw / 请求快照 / 下载。

### 其它工作台（截图见 README 与官网）

| 路由 | 界面 | 截图 |
|---|---|---|
| `/integration` | 集成测试（场景库 / 工作流编辑器 / 测试套件 / 执行历史） | `imags/integration.webp` |
| `/ai-test` | AI 自动化测试工作区 | `imags/ai-test.webp` |
| `/realtime` | 实时调试（WebSocket / SSE，可弹出独立窗口） | `imags/realtime.webp` |
| `/graphql` | GraphQL 调试视图 | `imags/graphql.webp` |
| `/plugins` | 插件中心（市场 / 已安装 / 权限 / 日志） | `imags/plugins.webp` |

## 8. 关键数据流

### 8.1 发送请求

```text
前端 EndpointEditor（发送）
  → useMiyoApi.executeRequest({ spec, environment_id, project_id })
  → IPC invoke('plugin:miyo|execute_request')
  → miyo-tauri commands::request::execute_request
  → miyo-core 变量引擎解析 {{name}}（环境 > 项目 > 内置变量）
  → miyo-http 构建 reqwest 请求（Auth / Body / Headers / Cookie / 代理 / 超时）
  → 目标服务器
  ← 响应 → miyo-http 解析（状态 / 头 / 体 / 耗时 / 大小）
  ← 同时写入 miyo-storage request_histories
  ← 返回 ExecuteResponse（含实际发出的 RequestSnapshot，仅临时展示，不落库）
  ← → 前端 ResponsePanel 渲染响应与「请求」页签
```

请求可随时取消（`cancel_request`，Abort 令牌）；下载模式流式落盘；超时链路 `spec.timeout_ms → 全局设置 → 300s` 三重兜底（前后端一致）。

### 8.2 Mock Server

```text
设置页 / 顶栏「启动 Mock」
  → mock_start → miyo-mock::start（4010 起探测空闲端口）
  → axum 服务路由：
     优先匹配 Mock 规则（method + path + headers + query + body 模板）
     兜底返回接口的「响应示例」
  模板变量：{{params.*}} {{query.*}} {{headers.*}} {{mock.uuid|email|name|word|timestamp|int}}
  延迟 delay_ms / 故障注入 fault_rate_pct + fault_status / 修改后热重载
```

### 8.3 OAuth2

```text
Auth 面板「授权」
  → oauth_authorize：启动本地回调端口，系统浏览器打开授权端点
  → 回调捕获 code → oauth_access_token：换取并存储令牌
  → 发送时自动附加 Authorization 头 / cookie
```

### 8.4 集成测试运行链路

```mermaid
sequenceDiagram
    participant UI as 集成测试 / 测试套件视图
    participant CMD as miyo-tauri scenarios / test_suites
    participant TASK as miyo-tasks 任务注册表
    participant RUN as miyo-test::runner
    participant HTTP as miyo-http
    participant DB as SQLite

    UI->>CMD: run_scenario(run_id)
    CMD->>TASK: 注册可取消任务
    CMD->>RUN: run_scenario_lifecycle(setup → main → teardown)
    loop 每个步骤
        RUN->>HTTP: 解析 {{变量}} 后发送请求
        HTTP-->>RUN: 状态 / 响应体 / 耗时
        RUN->>RUN: 断言 + extract 提取写入变量表
        RUN-->>UI: 进度事件（phase / done / total）
    end
    RUN-->>CMD: ScenarioRunResult（分步结果 / 变量）
    CMD->>DB: 写入 scenario_runs / run_history
    UI->>CMD: 执行历史 / 对比 / 导出（CSV / JSON）
    UI->>CMD: cancel_scenario_run（可选）
```

测试套件批次（`run_test_suite_batch`）在场景运行器之上编排：串行 / 并发（1–50）、失败策略（继续 / 停止 / 重试 / 跳过未开始项）、暂停 / 恢复 / 取消；批次状态与逐项结果落 `test_run_batches` / `test_run_batch_items`，应用异常退出后遗留批次启动时标记 `interrupted`，可恢复或重跑。详见 [TEST-SUITES.md](TEST-SUITES.md)。

### 8.5 AI Agent 数据流

```text
外部 AI 客户端（Claude Code / Cursor / OpenCode）
  ├─ stdio MCP → miyo-mcp 进程 ─┐
  └─ HTTP + Bearer ────────────┤
                                ▼
          miyo-agent 控制面（仅 127.0.0.1:4110~4129，token 0600）
            ├─ 统一工具注册表（48 个工具：read / write / execute 分级 + 工具级开关）
            ├─ 权限矩阵校验（服务端逐调用）+ 敏感变量脱敏（__MIYO_REDACTED__）
            └─ 分发到与桌面端相同的命令/领域层 → SQLite → UI 实时刷新
```

应用内 AI 测试工作区（`/ai-test`）走同一套工具注册表，但模型调用由 `miyo-ai` 直接发起（OpenAI 兼容 Base URL / API Key / 模型名）：流式输出 → 工具调用 → **有副作用的工具先出审批卡，用户确认后才执行** → 产物（场景草稿 / 用例草稿 / 修复建议 / 覆盖率报告 / 依赖图）入会话。详见 [AGENT.md](AGENT.md)、[MCP-INTEGRATION.md](MCP-INTEGRATION.md)。

## 9. 插件体系：生命周期与 Sidecar 通信

插件体系 2.0 的完整规格在 `docs/plugin/`（[ARCHITECTURE](plugin/ARCHITECTURE.md) / [LIFECYCLE](plugin/LIFECYCLE.md) / [SIDECAR](plugin/SIDECAR.md) / [MANIFEST](plugin/MANIFEST.md) / [PERMISSIONS](plugin/PERMISSIONS.md) / [SIGNING](plugin/SIGNING.md) / [MARKETPLACE](plugin/MARKETPLACE.md)），这里只给主线。

### 9.1 生命周期（12 阶段）

```mermaid
stateDiagram-v2
    [*] --> installed: install（检视 / 验签 / 权限确认）
    installed --> enabled: enable（依赖 / 兼容 / 完整性校验）
    enabled --> installed: disable（先停 sidecar）
    enabled --> error: 激活或运行失败
    error --> enabled: 重新 enable
    installed --> [*]: uninstall（可选保留数据）
    enabled --> [*]: uninstall
```

阶段：Discover（市场索引）→ Install（本地 `.miyo` / 远程 URL / 内置）→ Validate（Manifest 严格解析 + integrity + Ed25519 验签 + 兼容 / SDK / 依赖检查）→ 落盘（staging 原子 rename）→ Enable（DFS 依赖检查）→ Initialize（会话凭证 + SDK ctx + 动态路由 / 导航）→ Activate / Execute（RPC 白名单 + 权限逐调用 + 熔断）→ Deactivate → Disable → Uninstall（可选保留数据归档）→ Upgrade（快照入 `plugin_versions`，滚动 10 条）→ Rollback。停用即回 `installed`，没有独立的 `disabled` 状态。

### 9.2 Sidecar 通信（`sidecar.protocol = 1`）

```mermaid
sequenceDiagram
    participant Host as 宿主 miyo-sidecar Supervisor
    participant SC as 插件 Sidecar 进程
    Host->>Host: spawn（env_clear + 白名单；token 经 stdin）
    Host->>SC: hello {token, protocol}
    SC-->>Host: hello_ack {token 回显, version}
    Host->>SC: ping（10s）
    SC-->>Host: pong
    Host->>SC: req {id, method, params}
    SC-->>Host: res {ok, result / error}
    SC-->>Host: evt（长任务进度 / 批次）
    SC-->>Host: log → plugin_logs
```

- **传输**：stdio，4 字节小端长度前缀 + UTF-8 JSON 帧，单帧上限 8 MiB；不监听端口、不使用命名管道。
- **安全**：token 经 stdin 下发并在 `hello_ack` 回显校验（不经 argv，`ps` 不可见）；`env_clear` + 最小环境变量；可执行文件须在包内并通过文件清单校验。
- **监督**：心跳 10s（距最后 pong 30s 判死）；`on-crash` 指数退避 1s→16s，1 小时窗口 >5 次放弃并置 `error`；总实例上限 8、单插件 1；停用 / 卸载后重启门禁阻止复活。
- **隔离边界（诚实标注）**：Linux `setsid` + `RLIMIT_AS`/`RLIMIT_NOFILE`；macOS `setsid` + `RLIMIT_NOFILE`（Darwin 不支持 `RLIMIT_AS`）；Windows Job Object（内存上限 + `TerminateJobObject`）。这是**进程级隔离与资源限额**，不是安全沙箱（无 seccomp / seatbelt / AppContainer）。
- **长任务模型**：`req` 只做短 RPC；消费 / 批处理等走「启动返回 task_id → `evt` 推进进度 → 独立取消 RPC」，宿主停用 / 卸载时终止进程组。
- Kafka（`com.miyo.kafka` 0.1.3）与 XXL-JOB（`com.miyo.xxl-job` 0.0.1）是两个官方 `ui-sidecar` 插件；Java 调试为内置工作台，Attach 走一次性 launcher 进程而非本模块。

## 10. 数据存储边界

| 项 | 位置 | 说明 |
|---|---|---|
| 主数据库 | `{data_dir}/miyo.db` | SQLite 单文件；SQLx 迁移 44 个（`001`–`044`），**已应用的迁移文件不可修改** |
| 数据目录 | macOS `~/Library/Application Support/Miyo`、Windows `%APPDATA%\Miyo`、Linux `~/.local/share/Miyo`；dev 为 `Miyo-dev` | `MIYO_DATA_DIR` > `data_dir.txt` > 默认目录 |
| 加密密钥 | `{data_dir}/master.key` | 环境变量值、插件凭据等 AES-256-GCM 加密；丢失则无法解密 |
| 升级快照 | `{data_dir}/snapshots/` | 迁移前自动快照，保留 5 份 |
| 日志 | `{data_dir}/logs/miyo.log` | 关键操作 `tracing::info`；反馈报告附最后 500 行 |
| 报告 / 导出 | `{data_dir}/reports/`、`{data_dir}/exports/` | 诊断报告、导出物 |
| Agent 凭证 | `{data_dir}/agent-port`（纯数字）、`{data_dir}/agent-token`（0600） | 控制面实际端口与 Bearer token；dev / 正式各一套 |
| 插件数据 | DB `plugin_data` / `plugin_data_archive` / `plugin_logs`；文件 `{data_dir}/plugin-data/<id>/{data,cache,tmp}` | 行级隔离；卸载级联，`keepData` 时归档 |
| 插件安装目录 | 受管 `plugins_root` 内 | 卸载只允许删该目录内路径；版本快照 `plugin_versions` |
| Java 调试 | `java_projects` / `java_invocations` 表 + `{data_dir}/java` 组件 | 调用审计滚动 200 条 |
| 团队同步 | git 远端快照 + `{data_dir}/sync/backups/` | 本地 SQLite 始终为唯一真源；S3 / 数据库远端规划中 |

## 11. 安全与权限边界

- **本地优先**：无账号、无云端；网络出站仅发生在请求执行、Mock、Agent 控制面（回环）、插件 Sidecar（Kafka / XXL-JOB Admin）与更新检查。
- **凭证保护**：环境变量值与插件密码 / 私钥 AES-256-GCM 加密，密钥不出本机；插件配置接口只返回 `has_password`。
- **控制面**：仅绑定 `127.0.0.1`（Host 头须为 127.0.0.1 / localhost / ::1），所有路由要求 Bearer token；写操作按工具分级、可逐工具停用，运行历史与 `get_environment` 脱敏敏感变量（`__MIYO_REDACTED__`）。
- **插件权限**：Manifest 声明封闭权限集（`std.*` / `runtime.process.*` / `java.*` 等），安装时逐项确认（High 权限单独勾选）；后端按 granted 快照逐调用强制，SDK 层只是防御纵深第一道。
- **Java Attach**：注入前需用户确认；Agent 仅监听回环地址并做 token 鉴权；危险类黑名单两端双保险；方法按风险分级，并发 / 速率 / 超时限额。
- **前端 XSS / 豁免**：插件 UI 运行在 sandbox iframe 中，经加固 RPC 桥与宿主通信。
- **初始化**：数据库迁移前快照 + 完整性自检；`reset_dev_database` 仅 dev 构建执行。

## 12. CI 与发布流程

### 12.1 CI（`.github/workflows/ci.yml`，push main / PR）

| Job | 内容 |
|---|---|
| Test & Check | `cargo fmt --all --check`、`cargo check --workspace`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`；导出 miyo-core TS 绑定并校验 `frontend/src/types/generated` 无漂移；`scripts/plugin_release.test.mjs` |
| Desktop shell compile (windows) | Windows runner 编译 `frontend/src-tauri` 壳（前置构建 dist、`ensure-mcp-bin`、`ensure-java-jars`） |
| Plugin crates (Linux/macOS/Windows) | `cargo test -p miyo-plugin -p miyo-sidecar -p miyo-storage` |
| Java Attach | agent / launcher 单测 + 真实 JVM e2e（`--include-ignored`） |
| Check & Test (miyo-tauri 插件) | 独立 workspace 的检查 / 测试（含权限一致性） |
| Build (Vue 前端 + Tauri 壳) | 前端 lint / 单测 / build，壳检查，Playwright E2E（浏览器模式） |
| Kafka / XXL-JOB plugin（三平台矩阵） | 插件 Sidecar 与 UI 各自 fmt / clippy / test / 构建检查 |

### 12.2 发布

| 工作流 | 触发 | 动作 |
|---|---|---|
| `release.yml` | 推送 `v*` tag 或手动 | 多平台打包（NSIS / dmg / deb / rpm / AppImage），生成 draft GitHub Release；升级应用版本用 `release` 技能（`node scripts/release.mjs`） |
| `plugin-release.yml` | 推送 `kafka-v*` / `xxl-job-v*` tag 或手动 | 四平台插件包 `.miyo` + `SHA256SUMS.txt`，签名后发布，并同步市场索引 |
| `gh-pages.yml` | `website/**`、用户手册 / Agent / 迁移 / 插件文档、`CHANGELOG.md` 等变更 | `node scripts/build_site_docs.mjs` 将 markdown 渲染到 `website/docs/**`，上传并部署 GitHub Pages |
| `gitee-mirror.yml` | push main | 同步到 Gitee 镜像（见 [MIRROR_CN.md](MIRROR_CN.md)） |

发布流程详见 [RELEASE.md](RELEASE.md) 与 [DEPLOY.md](DEPLOY.md)；自动更新见 [UPDATER.md](UPDATER.md)；文档规范见 [DOC_CHECKLIST.md](DOC_CHECKLIST.md)。

## 13. 文档索引

| 文档 | 内容 |
|---|---|
| [README.md](../README.md) / [README.zh-CN.md](../README.zh-CN.md) | 产品介绍、下载、构建 |
| [USER_GUIDE.md](USER_GUIDE.md) / [en/USER_GUIDE.md](en/USER_GUIDE.md) | 最终用户手册（17 节，中英双语） |
| [PLUGINS.md](PLUGINS.md) / [en/PLUGINS.md](en/PLUGINS.md) | 插件与工作台（Java / Kafka / XXL-JOB） |
| [AGENT.md](AGENT.md) / [en/AGENT.md](en/AGENT.md) | AI Agent 集成（MCP / HTTP 控制面） |
| [plugin/ARCHITECTURE.md](plugin/ARCHITECTURE.md) | 插件体系 2.0 详细架构 |
| [TEST-SUITES.md](TEST-SUITES.md) / [TEST-HISTORY.md](TEST-HISTORY.md) | 测试套件与批次 / 执行历史 |
| [SPEC.md](SPEC.md) | 历史规范（已冻结，仅追溯） |
| [TAURI_MIGRATION.md](TAURI_MIGRATION.md) | Dioxus → Tauri 迁移记录 |
| [DEPLOY.md](DEPLOY.md) / [RELEASE.md](RELEASE.md) | 打包部署 / 发版流程 |
