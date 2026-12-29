# XXL-JOB 管理工作台（`com.miyo.xxl-job`）——技术架构设计

> 目标：在**不修改 Miyo 既有核心架构、不重复实现插件管理系统、不修改 Kafka 插件**的前提下，按 Miyo 插件系统 2.0 的 `ui-sidecar` 形态新增一个只读优先的 XXL-JOB 调度管理工作台。
> 配套文档：`ANALYSIS.md`（源码分析）、`API-COMPATIBILITY.md`（Admin 接口映射与版本差异）、`IMPLEMENTATION-PLAN.md`（实施与测试计划）。

---

## 1. 总体架构

```mermaid
graph TB
    subgraph WebView["Miyo WebView（宿主）"]
        PM[PluginManager<br/>生命周期 / Sidecar 状态]
        HOST[PluginIframeHost<br/>sandbox iframe + RPC 桥]
        SDK[Plugin SDK 2.0<br/>storage/events/commands]
        UI[XXL-JOB UI<br/>单文件 index.html<br/>Vue 3 + Vite]
    end

    subgraph Core["Miyo Core（零改动）"]
        CMD[commands/sidecar.rs<br/>plugin_sidecar_*]
        SUP[miyo-sidecar Supervisor<br/>握手/心跳/崩溃恢复/进程组]
        SEC[miyo-secret<br/>master.key AES-256-GCM]
        STORE[plugin_data / plugin_logs<br/>plugin-data 目录]
    end

    subgraph Sidecar["xxl-job-sidecar（独立 Cargo workspace）"]
        PROTO[stdio 协议循环<br/>req/res/evt/log]
        CFG[配置存储<br/>admins.json + secrets_enc]
        CLIENT[Admin HTTP Client<br/>reqwest + Cookie jar（内存）]
        AUTH[认证 / 会话管理]
        ADP[版本适配器<br/>legacy / sso / v33 / v35]
        CRON[Cron 调试<br/>调用 Admin nextTriggerTime]
    end

    ADMIN[(XXL-JOB Admin<br/>HTTP/HTTPS)]
    EXEC[(XXL-JOB Executor)]

    UI -->|postMessage RPC v1| HOST --> SDK --> CMD --> SUP
    UI -->|plugin_sidecar_request| CMD
    SUP -->|stdio 长度前缀 JSON| PROTO
    PROTO --> AUTH --> CLIENT
    PROTO --> CFG --> SEC
    PROTO --> ADP --> CLIENT
    PROTO --> CRON
    CLIENT -->|HTTPS / HTTP| ADMIN
    ADMIN -->|logDetailCat 等服务端转发| EXEC
```

关键边界（不可跨越）：

- **只有 Sidecar 访问网络**。UI iframe 只与宿主通信，不直接 fetch XXL-JOB；`std.network` 在 Miyo 权限目录里是「登记恒拒」，本插件不声明也不需要它。
- **只有 Sidecar 接触管理员密码与 Cookie**。凭据加密落盘，Cookie 只存在 Sidecar 进程内存（不落盘、不进事件、不进日志、不进 iframe）。
- **Miyo Core 与 Kafka 插件零改动**。只新增 `plugins/xxl-job/` 目录与 `docs/xxl-job/` 文档，并在 `.github/plugin-release.json` 登记发布条目（属于发布配置，不涉及核心代码）。
- **不直接连接 XXL-JOB 数据库**、不实现调度引擎、不复用执行器注册协议。

---

## 2. 插件目录结构（预计新增）

```
plugins/xxl-job/
├── manifest.json                     # id: com.miyo.xxl-job；kind: ui-sidecar
├── index.html                        # 构建产物：单文件 UI（Blob URL 加载）
├── README.md                         # 用户向说明
├── docs/                             # 安装 / 配置 / 排错 / 发布说明
├── scripts/
│   └── package.sh                    # 构建 UI + sidecar，生成平台 .miyo
├── sidecar/                          # 独立 Cargo workspace（不进入根 workspace）
│   ├── Cargo.toml
│   ├── src/
│   │   ├── main.rs                   # 启动、stderr 日志
│   │   ├── lib.rs                    # serve / dispatch / Runtime 状态
│   │   ├── protocol.rs               # Requirement/Result/ErrorCode/超时
│   │   ├── config.rs                 # admins.json 持久化 + 加密凭据
│   │   ├── admin_client.rs           # reqwest 客户端 + Cookie jar + 超时
│   │   ├── auth.rs                   # legacy / xxl-sso 登录/退出/失效判定
│   │   ├── adapters.rs               # 版本族接口路径/字段/信封适配
│   │   ├── models.rs                 # XxlJobInfo / Group / Log / LogResult 等
│   │   ├── cron.rs                   # 仅本地草稿校验；结论以 Admin 为准
│   │   └── redact.rs                 # 脱敏工具（密码 / Cookie / 敏感字段）
│   └── tests/
│       ├── protocol_contract.rs      # 操作枚举 / 信封 / 错误码
│       ├── config_secrets.rs         # 加密落盘 / 不回显 / 脱敏
│       ├── adapter_contract.rs       # 以录制 JSON 固件验证 5 个版本族
│       └── mock_admin.rs             # 本地 mock Admin 端到端
└── ui/                               # 独立 Node 工程
    ├── package.json
    ├── vite.config.ts
    ├── index.html
    ├── tsconfig.json
    ├── scripts/{inline.mjs,check.mjs}
    └── src/
        ├── main.ts
        ├── App.vue                   # 工作台 shell：实例切换、侧栏、Tab
        ├── rpc.ts                    # 宿主 RPC 客户端（postMessage）
        ├── sidecar.ts                # plugin_sidecar_request 封装与事件订阅
        ├── api.ts                    # Sidecar 操作的类型化封装
        ├── stores/
        │   ├── instances.ts          # 多 Admin 实例列表/当前实例
        │   ├── session.ts            # 登录态、失效提示
        │   ├── jobs.ts
        │   ├── groups.ts
        │   └── logs.ts
        ├── sections/
        │   ├── OverviewSection.vue
        │   ├── JobsSection.vue
        │   ├── GroupsSection.vue
        │   ├── ScheduleLogsSection.vue
        │   ├── ExecLogsSection.vue
        │   ├── GlueSection.vue
        │   ├── CronSection.vue
        │   └── InstancesSection.vue
        ├── components/
        │   ├── StatePanel.vue        # 加载 / 空 / 错误
        │   ├── ConfirmDialog.vue     # 预留（首版只读，少用）
        │   └── ...
        └── styles.css
```

> 本仓库目前没有任何 `plugins/xxl-job/` 代码；以上均为规划。首个实施阶段只创建文档与骨架，不触碰 Miyo Core。

---

## 3. Manifest 设计

```json
{
  "id": "com.miyo.xxl-job",
  "name": "XXL-JOB 管理工作台",
  "description": "多 XXL-JOB Admin 实例的任务、执行器、调度日志、执行日志与 GLUE 只读管理工作台，支持 Cron 调试与版本自适应。",
  "version": "0.1.0",
  "authors": ["Miyo"],
  "icon": "server",
  "kind": "ui-sidecar",
  "entry": "index.html",
  "min_app_version": "0.0.86",
  "sdk_version": 1,
  "sidecar": {
    "executable": "bin/xxl-job-sidecar",
    "protocol": 1,
    "max_memory_mb": 256,
    "restart_policy": "on-crash"
  },
  "platforms": ["macos-arm64", "macos-x64", "linux-x64", "windows-x64"],
  "nav": [
    {
      "id": "main",
      "label": "XXL-JOB 管理",
      "icon": "server",
      "route": "/p/com-miyo-xxl-job",
      "order": 46
    }
  ],
  "permissions": [
    "std.storage",
    "std.events",
    "runtime.process.start",
    "runtime.process.stop"
  ]
}
```

- `sidecar.protocol=1` 是 Miyo stdio 帧协议版本，不是插件应用协议版本；应用层方法的兼容版本由 `health` 中的 `api_version` 表达（首版为 1）。
- `platforms` 在 `package.sh` 打包时按构建宿主平台覆盖为单平台（复用 Kafka 做法），避免把单平台二进制误标为全平台。
- 不声明 `std.network`（宿主未实现）；不申请任何 java/database 权限。

---

## 4. Sidecar 内部设计

### 4.1 启动与协议循环

- `main.rs`：初始化 `tracing_subscriber` 到 stderr；`serve(stdin, stdout, mode)`；stdout 仅输出协议帧（长度前缀 + JSON）。这与 Kafka Sidecar 完全一致，避免日志污染协议。
- `lib.rs::serve`：读取 stdin 的 `hello` 握手、回 `hello_ack`（回显 token）、循环处理 `req` / `ping`，`req` 经 `Operation::parse(method)` 分发；`evt` 用于推送（首版暂无必须的长任务，保留能力）。
- 生命周期：`MIYO_DATA_DIR` / `MIYO_PLUGIN_DATA_DIR` 由宿主注入；Sidecar 不自行寻找数据目录（测试可显式传入路径）。

### 4.2 业务信封与错误码

延续 Kafka 的 `OperationResponse` 设计，所有业务结果放在 `res.ok=true` 的 `res.result`：

```json
{
  "success": true,
  "data": {},
  "error": null
}
```

失败：

```json
{
  "success": false,
  "data": null,
  "error": {
    "code": "SESSION_EXPIRED",
    "message": "Admin 登录态已失效，请重新登录",
    "retryable": false,
    "details": { "instance_id": "adm-1", "http_status": 302 }
  }
}
```

稳定错误码（首版）：

| 错误码 | 含义 | 可重试 |
|---|---|---|
| `INVALID_REQUEST` | 参数校验失败 | 否 |
| `INSTANCE_NOT_FOUND` | 实例不存在 | 否 |
| `INSTANCE_EXISTS` | 实例 ID/名称冲突 | 否 |
| `ADMIN_UNREACHABLE` | 网络不可达 / DNS / 连接拒绝 | 是 |
| `ADMIN_TIMEOUT` | 连接或响应超时 | 是 |
| `ADMIN_HTTP_ERROR` | 非预期 HTTP 状态 | 部分可重试 |
| `SESSION_EXPIRED` | 未登录或会话失效 | 否（需重新登录） |
| `AUTH_FAILED` | 用户名/密码错误 | 否 |
| `PERMISSION_DENIED` | Admin 返回权限不足（如普通用户访问管理员接口） | 否 |
| `API_INCOMPATIBLE` | 当前 Admin 版本无法识别 / 字段不兼容 | 否 |
| `CONFIRMATION_REQUIRED` | 预留：未来写操作缺确认 | 否 |
| `NOT_FOUND` | 任务 / 日志 / 执行器 ID 不存在 | 否 |
| `SECRET_STORE_ERROR` | 主密钥不可用 / 配置损坏 | 否 |
| `NOT_IMPLEMENTED` | 首版未开放的能力（写操作） | 否 |
| `INTERNAL` | 内部错误（已脱敏） | 视情况 |

### 4.3 应用层操作（Sidecar 方法）设计

所有方法名遵循 `domain.action` 风格，字符白名单允许 `.`，与 `plugin_sidecar_request` 的方法名校验兼容。每个方法都有明确的参数校验与超时（统一 15–20s，留出 Supervisor 30s 余量）。前端封装只调用下面列出的方法，不直接拼 HTTP。

#### 实例管理

| 方法 | 参数 | 返回 | 超时 |
|---|---|---|---|
| `health` | `{}` | `{status, sidecar_version, api_version, protocol_version, uptime_ms, instances, authenticated_instances, operations[]}` | 5s |
| `admin.list` | `{}` | `{instances: AdminInstanceView[]}`（不含密码） | 5s |
| `admin.get` | `{instance_id}` | `AdminInstanceView`（不含密码） | 5s |
| `admin.save` | `{instance_id?, name, base_url, username, password?, auth_type?, timeout_ms?, insecure_tls?: false}` | `AdminInstanceView` | 10s |
| `admin.delete` | `{instance_id, confirm: true}` | `{deleted: true, session_released: true}` | 10s |
| `admin.test` | `{instance_id}` 或内联 draft 参数 | `{reachable, auth, detected_variant, server_hint?}` | 20s |

`AdminInstanceView`：

```ts
interface AdminInstanceView {
  instance_id: string
  name: string
  base_url: string            // 仅 http/https，已规范化（末尾无 /）
  username: string
  has_password: boolean
  auth_type: 'auto' | 'legacy' | 'sso'   // 探测后写入
  timeout_ms: number
  insecure_tls: boolean
  has_session: boolean        // 只表示 Sidecar 内存中是否有 Cookie
  created_at_ms: number
  updated_at_ms: number
}
```

- `password` 编辑语义与 Kafka 一致：`undefined`/缺省 = 保留原值，`""` = 清除（但保存实例时必须重新设置），非空 = 替换。
- `admin.test` 若传内联参数，不落盘；只用于“新增实例”弹窗中的登录验证。
- 所有返回都**不含**密码明文、Cookie、Set-Cookie 原文。

#### 会话管理

| 方法 | 参数 | 返回 |
|---|---|---|
| `session.login` | `{instance_id}`（使用已保存的加密凭据） | `{authenticated: true, auth_type, variant, session_hint}` |
| `session.status` | `{instance_id}` | `{authenticated: bool, auth_type, variant, last_error?}` |
| `session.logout` | `{instance_id}` | `{authenticated: false}`（调用 Admin 登出并清空内存 Cookie） |

> 登录失败不在响应中泄露密码或 Cookie。失败次数不需要客户端限流（MVP 不做自动重试/爆破），但 Sidecar 不自动重试登录。

#### 只读数据接口

| 方法 | 参数 | 返回（规范化模型） | 对应 Admin 接口 |
|---|---|---|---|
| `overview.get` | `{instance_id}` | `{groups_count, jobs_count, running_jobs, stopped_jobs, recent_logs, admin_variant}`（按可用接口聚合；不可用时字段为 null 并附 `warnings[]`） | `/jobgroup/pageList` + `/jobinfo/pageList` + `/joblog/pageList`（各自可失败） |
| `jobs.list` | `{instance_id, job_group?, trigger_status?, keyword?, executor_handler?, author?, page:{offset,pagesize}}` | `{items: JobView[], total: number, page}` | `/jobinfo/pageList` |
| `groups.list` | `{instance_id, appname?, title?, page:{offset,pagesize}}` | `{items: GroupView[], total}` | `/jobgroup/pageList` |
| `logs.list` | `{instance_id, job_group, job_id?, log_status?, filter_time?, page:{offset,pagesize}}` | `{items: LogView[], total}` | `/joblog/pageList` |
| `log.tail` | `{instance_id, log_id, from_line_num?}` | `{log_id, from_line_num, to_line_num, log_content, is_end, content_encoding?: 'text'}` | `/joblog/logDetailCat` |
| `glue.get` | `{instance_id, job_id}` | `{job: JobView, glue_type, glue_source, glue_remark, glue_updatetime}` | 从 `/jobinfo/pageList` 取对应任务（没有单独的 JSON 接口） |
| `cron.next` | `{instance_id, schedule_type, schedule_conf}` | `{times: string[], computed_by: 'admin'}` | `/jobinfo/nextTriggerTime` |
| `cron.validate_local`（可选，本地） | `{schedule_type, schedule_conf}` | `{valid, issues[], note: 'local_hint_only'}` | 不访问 Admin |

规范化视图 `JobView`（内部统一，兼容 2.x `jobDesc` 与 3.5 `name`）：

```ts
interface JobView {
  id: number
  job_group: number
  name: string                // 2.x–3.4 取 jobDesc；3.5+ 取 name
  author: string
  alarm_email: string
  schedule_type: string       // NONE | CRON | FIX_RATE（原始值保留）
  schedule_conf: string
  trigger_status: number      // 0 停止 / 1 运行
  trigger_last_time: number
  trigger_next_time: number
  executor_route_strategy: string
  executor_handler: string
  executor_param: string
  executor_block_strategy: string
  executor_timeout: number
  executor_fail_retry_count: number
  glue_type: string
  glue_source?: string        // 仅详情或明确请求时返回；列表默认剥离，避免大响应
  glue_remark?: string
  glue_updatetime?: string
  child_job_id: string
  add_time?: string
  update_time?: string
  misfire_strategy?: string
}
```

`LogView`：

```ts
interface LogView {
  id: number
  job_group: number
  job_id: number
  executor_address: string
  executor_handler: string
  executor_param: string
  executor_sharding_param?: string
  executor_fail_retry_count?: number
  trigger_time: string | number
  trigger_code: number
  trigger_msg: string
  handle_time?: string | number
  handle_code: number
  handle_msg: string
  alarm_status?: number
}
```

- `log.tail` 的响应可能包含 HTML 转义后的文本（Admin 会做 XSS 转义），前端以纯文本渲染（不要 `v-html`）。
- 所有返回模型只保留界面需要的字段；未知字段忽略，缺失字段给 `null`/空串并在 `warnings` 中提示（不猜测）。
- 对单次响应体设上限（建议 2 MiB，与 Supervisor 8 MiB 帧上限留余量），超限返回 `API_INCOMPATIBLE` 并提示筛选更精确的条件。

### 4.4 关键时序

**激活（ui-sidecar）**：

```mermaid
sequenceDiagram
    participant M as PluginManager
    participant S as Supervisor
    participant X as xxl-job-sidecar
    participant A as XXL-JOB Admin
    M->>S: plugin_sidecar_start(com.miyo.xxl-job)
    S->>X: spawn (env: MIYO_DATA_DIR, MIYO_PLUGIN_DATA_DIR)
    S->>X: hello(token, protocol=1)
    X-->>S: hello_ack(token, sidecar_version)
    S-->>M: status started
    M->>X: plugin_sidecar_request(health)
    X-->>M: {success:true, data:{...}}
    M->>M: 注册 nav / route / iframe
    M->>X: admin.list
    X-->>M: instances（不含密码）
```

**登录与查询**：

```mermaid
sequenceDiagram
    participant UI as XXL-JOB UI
    participant H as Host RPC
    participant X as Sidecar
    participant A as XXL-JOB Admin
    UI->>H: commands.invoke(plugin_sidecar_request, session.login)
    H->>X: req session.login {instance_id}
    X->>X: 解密凭据（AES-GCM）
    X->>A: POST /auth/doLogin 或 POST /login
    A-->>X: Set-Cookie: xxl_job_login_token / XXL_JOB_LOGIN_IDENTITY
    X->>X: Cookie 存内存 jar（不落盘）
    X-->>UI: {authenticated:true, auth_type, variant}
    UI->>X: jobs.list {page}
    X->>A: GET /jobinfo/pageList?...（Cookie 头）
    A-->>X: JSON 响应（旧 Map / 新 Response<PageModel>）
    X->>X: 适配器归一化为 JobView[]
    X-->>UI: {items,total}
```

**停用 / 卸载**：

1. 前端 `deactivate`：停止页面内轮询/定时器，断开事件订阅；
2. 前端调用 `plugin_sidecar_stop`（后端再次校验启用/权限并停进程组）；
3. Sidecar 退出即释放所有内存 Cookie / HTTP 连接；
4. 卸载时若 `keepData=false`，宿主删除 `plugin-data/com.miyo.xxl-job/`（含管理员配置）；`keepData=true` 时保留目录（配置仍在，密码仍加密）。

### 4.5 超时、取消与并发

- **超时分层**：
  - Supervisor `REQUEST_TIMEOUT` = 30s；
  - 本 Sidecar 每个操作内部超时 ≤ 20s（登录 / 测试 20s，查询 15s，日志尾部 15s）；
  - 前端 RPC 请求超时 35s（与 Kafka 对齐）；
  - 连接超时单独设置（默认 5s，最大 20s，随实例配置）。
- **取消**：Miyo 当前的 `cancel` 帧语义是「插件放弃等待，宿主结果到达后不回发响应」，`plugin_sidecar_request` 底层并不强行中断 HTTP。因此：
  - 本插件的短查询以「前端可放弃等待 + Sidecar 自身超时」作为取消语义；
  - 不做本地长连接 / 流式日志；`log.tail` 是一次性拉取，通过 `fromLineNum` 增量拉取（用户手动或前端显式轮询），避免在 Sidecar 内管理长任务；
  - 未来若要做实时日志跟随，再按 Kafka 的 `start → task_id → evt → task_cancel` 长任务模型扩展（协议预留，MVP 不需要）。
- **并发**：Sidecar 对同一实例的 Cookie jar 加互斥保护；不同实例完全独立（每个实例独立 jar、独立锁，或粗粒度按实例锁）。登录与查询并发时登录持锁，避免出现 Cookie 竞态。
- **重试**：对幂等只读 GET 可在网络层做 1 次重试（仅可重试错误码）；**登录与写操作绝不自动重试**（首版没有写操作）。

---

## 5. 配置与数据模型

### 5.1 文件布局（插件私有数据目录）

```
{MIYO_PLUGIN_DATA_DIR}/
├── admins.json          # 非敏感字段 + secrets_enc（0600）
└── cache/               # （预留）非敏感展示缓存，可随时删除
```

`admins.json`（版本 1）：

```json
{
  "version": 1,
  "default_instance_id": "adm-1",
  "instances": [
    {
      "instance_id": "adm-1",
      "name": "生产调度",
      "base_url": "https://xxl-job.example.com/xxl-job-admin",
      "username": "admin",
      "auth_type": "auto",
      "detected_variant": null,
      "timeout_ms": 5000,
      "insecure_tls": false,
      "has_password": true,
      "secrets_enc": "<base64(nonce):base64(ciphertext||tag)>",
      "created_at_ms": 1767000000000,
      "updated_at_ms": 1767000000000
    }
  ]
}
```

- `secrets_enc` 解密后为 JSON `{ "password": "..." }`，由 `miyo-secret` 使用宿主共享 `master.key` 加密；配置文件权限 0600（与 Kafka 相同的原子写 + 临时文件 + rename）。
- `auth_type`：`auto | legacy | sso`；`detected_variant`：探测结果（如 `legacy-2x` / `sso-v32` / `sso-v33` / `sso-v35`），仅作为加速提示，**每次会话仍可重新探测**（避免用户升级 Admin 后失效）。
- **不存 Cookie**。Cookie 只在内存中；Sidecar 重启或插件禁用后需要重新登录（可以用已保存凭据自动重新登录，取决于用户是否同意自动重连；MVP 建议显式点击/自动一次尝试，失败提示输入密码）。

### 5.2 插件 KV（可选）

只存纯 UI 偏好（不存任何凭据/会话/敏感内容），例如：

- `xxl.ui.prefs.v1`：上次选中的实例、列表每页条数、侧栏折叠、主题、列宽；
- `xxl.cron.history.v1`：用户主动保存的 Cron 示例（可选，最多 50 条，不含任务参数）；
- `xxl.log.filter.v1`：最近筛选条件。

### 5.3 内存模型（Sidecar）

- `InstanceRuntime`：
  - `config: StoredAdmin`
  - `cookie_jar: Jar`（仅内存；按实例隔离）
  - `variant: Variant`（探测得到；可能为 `Unknown`）
  - `last_error: Option<String>`
- `Runtime`：
  - `instances: BTreeMap<String, InstanceRuntime>`（由 `admins.json` 加载）
  - `active_requests`：约定在 Future 内完成，无需全局取消表（真实耗时限制在 HTTP 客户端的 timeout 上）
- **进程退出即全部释放**；停用/卸载时进程被杀，无需额外清理持久化资源。

---

## 6. 版本兼容架构

详细接口差异见 `API-COMPATIBILITY.md`。这里给出插件侧策略：

### 6.1 适配器分层

```
AdminClient (HTTP, cookies, timeout, redaction)
  └── AuthStrategy: LegacyLogin | SsoLogin
  └── ApiAdapter: LegacyApi (2.x–3.2) | V33Api (3.3–3.4) | V35Api (3.5+)
```

- **认证探测**：先请求 Admin 根路径或已知接口判断是否为 XXL-JOB；登录时尝试：
  1. 若用户明确选了认证方式，直接用该方式；
  2. `auto` 时先尝试 `sso`（`POST /auth/doLogin`），若返回 404/非预期 HTML，再尝试 `legacy`（`POST /login`）；两者的成功判定都要看「Set-Cookie + 后续受保护接口可访问」，不能只看 HTTP 200；
  3. 成功登录后调用一次轻量探测（如 `/jobinfo/pageList?offset=0&pagesize=1&jobGroup=-1&triggerStatus=-1&jobDesc=&executorHandler=&author=`，失败再按旧参数重试）来判断 `LegacyApi` / `V33Api` / `V35Api`。
- **API 适配器职责**：
  - 参数映射：`start/length` ↔ `offset/pagesize`、`jobDesc` ↔ `name`、`id` ↔ `ids[]`；
  - 路径映射：`add/remove` ↔ `insert/delete`、`save/remove` ↔ `insert/delete`；
  - 信封解包：`ReturnT{content}` 或 `Response{data}`，以及列表 `Map{recordsTotal,data}` 或 `PageModel{total,data}`；
  - 错误映射：业务 code、权限错误、未登录重定向；统一抛出稳定错误码。
- **降级原则**：若某个适配器调用失败（字段缺失 / 404 / 非 JSON / `API_INCOMPATIBLE`），不要把错误吞掉或编造数据；展示明确错误，并提供「重新探测」；无法识别的版本默认只读展示已有字段，写操作（未来）禁止。
- **版本检测不做硬编码版本号猜测**：XXL-JOB Admin 没有稳定的版本暴露接口（本次源码检查未见受支持的版本端点；不假设存在），所以只用接口行为探测。

### 6.2 Cron 模块边界

- `cron.next` 永远是调用 Admin 的 `/jobinfo/nextTriggerTime`；返回 `times` 直接展示，标注「Admin 计算，使用服务器时区」。
- `cron.validate_local` 仅做格式与字段范围粗检（秒/分/时/日/月/周/年，支持 `* , - /` 等），用于输入即时反馈；不承诺与 Quartz 的 `L/W/#` 扩展完全一致，遇到不支持语法明确提示「请以 Admin 结果为准」。
- `FIX_RATE` 展示为「固定间隔（秒）」并可用算术预览（秒数校验 1–86400 之类，具体上限以 Admin 校验为准）；不自行计算 Cron 调度。

---

## 7. 安全设计

### 7.1 凭据存储

- 管理员密码用 `miyo-secret::encrypt(master_key, json)`（AES-256-GCM，随机 nonce）后写入 `admins.json` 的 `secrets_enc`；`master.key` 由 Miyo 主数据目录持有（0600），Sidecar 通过宿主注入的 `MIYO_DATA_DIR` 复用。
- 配置文件非敏感字段可见，但密码字段只以 `has_password` 形式对外暴露；任何 `admin.list/get/save` 响应都不含明文或密文。
- 敏感结构体不实现 `Debug`，避免 tracing 误打；错误信息返回前按密码、Cookie、Authorization 等值做脱敏（复用 Kafka 的 `sensitive_values` 思路）。
- 主密钥不可用 / 解密失败：返回 `SECRET_STORE_ERROR`，提示重新填写密码，不尝试回退明文。

### 7.2 Cookie 会话

- Cookie 只存在 Sidecar 内存中的 `reqwest_cookie_store::CookieStore`（或等价自管 jar）；**不写入磁盘、不发送到前端、不写日志、不写入 `plugin_data`**。
- 多实例完全隔离：每个 `instance_id` 独立 Cookie jar；禁止跨实例复用 Cookie；切换实例时前端必须调用 `session.status` / 重新加载，不共享响应。
- 每次请求由 `AdminClient` 自动附加 `Cookie` 头；`Set-Cookie` 的解析由客户端库处理（注意 domain/path 与 `Secure` 属性，避免把生产 Cookie 发送到其他域）。
- Session 失效识别（统一 `SESSION_EXPIRED`）：
  - HTTP 302/303 且 Location 指向登录页（`/toLogin`、`/auth/login`）；
  - HTTP 401/403；
  - 返回 HTML（Content-Type `text/html`）而非 JSON；
  - 返回 JSON 但 `code` 为未登录错误（旧版 `ReturnT` 500 的登录提示 / xxl-sso 特定 code）且响应头显示重定向到登录；
  - 出现 `SESSION_EXPIRED` 后清空该实例内存 Cookie，前端展示「会话已失效，请重新登录」，并**不自动循环重试登录**（避免锁定账号/打爆 Admin）。
- 登出：调用对应版本的 `/logout` 或 `/auth/logout`；无论成功与否都清空内存 Cookie。

### 7.3 传输与 URL

- 只允许 `http://` 与 `https://` 的 `base_url`；拒绝其他 scheme（`file://`、`data:`、`ftp:`）与带用户信息的 URL（`user:pass@host` 不接收，避免日志泄露）。
- 规范化 `base_url`：去掉尾部 `/`；允许带 context path（如 `/xxl-job-admin`）；路径拼接使用 `url` crate 的 `join` 并校验结果仍在同一 origin 下。
- 默认开启 TLS 校验；`insecure_tls` 首版**不提供**（避免 MITM 风险），如未来需要必须显式勾选 + 警告 + 二次确认。
- 重定向：**不自动跟随跨域重定向**；登录成功后的 302 若指向同源 `/` 可由适配层判断为成功，跨源直接视为错误。避免凭据被重定向外带。
- 设置响应体大小上限（建议 2 MiB），超限直接返回错误，不做无限读取。

### 7.4 敏感数据脱敏

- 日志与错误消息过滤：密码、Cookie 值、`Set-Cookie`、`Authorization`、`XXL-JOB-ACCESS-TOKEN` 等；请求日志只记录 `instance_id`、method、路径、状态码、耗时，不记录请求体中的密码。
- 任务参数 / 执行器地址 / GLUE 源码可能包含业务敏感信息：默认只展示在 UI，不进插件日志（`plugin_logs` 只记录操作审计元信息）；导出/复制由用户主动触发，不做后台落盘。
- 前端日志器只写操作级事件（如「已加载 20 条任务」），不写任务参数或源码。

### 7.5 危险操作确认（首版约束）

- 首版不提供任何写操作；Sidecar 对写方法（未来）默认返回 `NOT_IMPLEMENTED`。
- 预留设计（后续版本）：所有写操作要求前端二次确认 + 后端 `confirm: true`；删除类操作要求输入对象名称；`logKill` / `clearLog` 需要管理员明确确认；Sidecar 再次校验 `confirm` 字段，单个操作不提供批量静默执行。
- 即使只读，`log.tail` 拉取日志可能触发 Admin → Executor 的调用（官方语义），属于查询行为，但用户应知道会向执行器发请求；UI 中说明「日志由 Admin 向执行器拉取」。

### 7.6 多实例会话隔离与资源释放

- 每个实例独立 Cookie jar、独立 variant、独立错误态；前端不缓存 `logContent` 到 `localStorage`；切实例清空当前视图状态。
- 插件停用 / 卸载：前端先停轮询、取消未完成 RPC；宿主 `plugin_sidecar_stop` 杀进程组，Sidecar 内存会话随之释放。
- 崩溃恢复由 Supervisor 负责（`on-crash`，1 小时最多 5 次，停用后 fail-closed）；恢复后会话为空，UI 提示重新登录（或用户已启用自动重登时，由前端主动调用一次 `session.login`，失败即提示）。
- 内存上限 256 MB 由 manifest 声明（Linux RLIMIT_AS / Windows Job Object；macOS 无硬限，与 Kafka 的诚实边界一致）。

### 7.7 不做的安全承诺（诚实边界）

- Sidecar 是进程级隔离 + 最小环境变量，不是 OS 沙箱；本插件不宣称「进程内运行不可信代码的强隔离」。
- 不代理执行器的注册 / 回调 / 触发；不持有执行的 token；不直接访问 XXL-JOB 数据库。
- 前端 iframe 仍是同进程沙箱 iframe（Miyo 现有边界），其安全性由宿主 RPC 白名单与权限门禁保证。

---

## 8. 构建、打包与发布

1. **开发**：`sidecar/` 独立 `cargo test`；`ui/` 独立 `npm run build` / `npm test` / `vue-tsc`；Sidecar 测试用 mock Admin（本地 HTTP server）即可，不依赖真实 XXL-JOB。
2. **打包**：复制 Kafka 的 `scripts/package.sh` 模式（构建 UI → release Sidecar → 暂存 manifest/index.html/bin → 按宿主平台写 `platforms` 与 `sidecar.executable` → `scripts/pack_plugin.sh` → `scripts/sign_plugin.mjs sign` → 产物 `com.miyo.xxl-job-<version>-<platform>.miyo`）。
3. **发布**：在 `.github/plugin-release.json` 增加：
   ```json
   {
     "id": "xxl-job",
     "tag_prefix": "xxl-job-v",
     "dir": "plugins/xxl-job",
     "release_name": "XXL-JOB 管理工作台插件",
     "ui_dir": "plugins/xxl-job/ui",
     "sidecar_manifest": "plugins/xxl-job/sidecar/Cargo.toml",
     "sidecar_bin": "xxl-job-sidecar",
     "package_script": "plugins/xxl-job/scripts/package.sh",
     "packages_dir": "plugins/xxl-job/packages",
     "docs": "plugins/xxl-job/docs/"
   }
   ```
   然后打 tag `xxl-job-v0.1.0` 触发既有 `plugin-release.yml`（多平台构建 + 签名 + SHA256SUMS + Release）。
4. **升级 / 回滚**：完全交给宿主插件管理（`plugin_versions` 快照 + `.rollback-<id>` + `granted` 交集收敛）。插件侧不需要也不应该实现升级逻辑；数据目录中的 `admins.json` 需支持向后兼容（新增字段带默认值，版本号递增）。

---

## 9. 关键设计决定（ADR 摘要）

| 决定 | 理由 | 代价 |
|---|---|---|
| 用 `ui-sidecar` 而非内置插件 | 任意第三方 HTTP 目标、Cookie 会话、版本适配都应在独立进程；不修改 Core | 多一个独立 Cargo workspace 与打包步骤 |
| Cookie 只存内存 | 避免会话凭证落盘；停用/崩溃即释放 | Sidecar 重启后要重新登录（可自动尝试） |
| 不持久化会话、不代理写操作首版 | 降低误操作和跨版本写接口兼容风险 | 首版不能增删改任务 |
| 以 Admin 的 `nextTriggerTime` 为准 | 避免本地 Cron 实现与 Quartz 语义不一致 | 无网络时 Cron 仅做粗校验 |
| 运行时探测版本族，不硬编码版本号 | 3.2 混合态、3.3/3.5 变化已被源码证实 | 首次连接多几次探测请求 |
| 不新增 Miyo Core 能力 | 约束明确不修改核心架构 / 不重复插件管理系统 | host 侧只有现有 SDK 能力可用（已足够） |

---

## 10. 与约束的对照

| 约束 | 落实方式 |
|---|---|
| 不修改 Miyo 现有核心架构 | 仅新增 `plugins/xxl-job/` 与 `docs/xxl-job/`；不改 `crates/`、不改 `frontend/src/plugins/` |
| 不重复实现插件管理系统 | 复用 manifest、state machine、权限、sidecar supervisor、sandbox iframe、版本回滚 |
| 不修改 Kafka 插件 | 只参考其模式，不触碰 `plugins/kafka/` |
| 不直接连接 XXL-JOB 数据库 | 所有数据经 Admin HTTP API；Sidecar 无数据库依赖 |
| 不自行实现调度引擎 | 只调用 Admin 的只读接口与 nextTriggerTime；不生成/触发任务 |
| 不臆造 XXL-JOB 接口 | 所有接口均来自官方源码，差异见 `API-COMPATIBILITY.md`；未确认的能力返回 `NOT_IMPLEMENTED`/降级提示 |
| 不进行任何实际任务调度操作 | 首版只读；`trigger/start/stop/logKill/clearLog` 等不实现 |
