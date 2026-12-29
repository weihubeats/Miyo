# XXL-JOB 管理工作台（`com.miyo.xxl-job`）——源码分析与需求分析

> 本文只做分析与方案设计，不包含任何代码改动，也不涉及对真实 XXL-JOB 调度中心的写操作。
> 源码依据：Miyo `weihubeats/miyo`（当前 checkout，含 `docs/plugin/*`、`plugins/kafka/*`、`crates/miyo-sidecar`、`crates/miyo-tauri/src/commands/sidecar.rs`、`frontend/src/plugins/*`）；
> XXL-JOB 官方仓库 `xuxueli/xxl-job` 实际检出的 tag：`2.3.1`、`2.4.2`、`2.5.0`、`3.0.0`、`3.1.0`、`3.2.0`、`3.3.0`、`3.4.2`、`3.5.0`，以及 `main`（`3.5.1-SNAPSHOT`，commit `693d276`）。

---

## 1. 结论摘要

1. **形态选 `ui-sidecar`，不碰 Miyo Core**。XXL-JOB Admin 是 HTTP 服务，认证依赖 Cookie 会话，且要处理多版本接口差异。把这部分逻辑放进独立 Rust Sidecar（独立 Cargo workspace）最合适，复用 Miyo 现有的 Sidecar Supervisor、握手鉴权、崩溃重启、权限门禁、插件数据目录、加密主密钥与打包发布流水线。
2. **Miyo 插件系统 2.0 已经提供了本插件需要的全部宿主能力**：`ui-sidecar` 生命周期、iframe 沙箱、RPC 桥、`plugin_sidecar_request` 通道、事件转发、`plugin_data` KV、插件私有目录、`miyo-secret` AES-256-GCM 主密钥、`.miyo` 打包 / Ed25519 签名 / 版本快照 / 回滚。**不需要新增任何核心命令或修改插件管理器**。
3. **XXL-JOB Admin 没有稳定的公开管理 OpenAPI 可用于本插件**。官方真正的人类管理面是 JSP/模板驱动的表单接口（`/jobinfo/*`、`/jobgroup/*`、`/joblog/*`、`/jobcode/*`），版本间存在多组破坏性差异：
   - 认证：2.3.x–3.1.x 为 `POST /login` + `XXL_JOB_LOGIN_IDENTITY` Cookie；3.2.0 起切换为 xxl-sso：`POST /auth/doLogin` + `xxl_job_login_token` Cookie（3.3.0/3.4.2/3.5.0 已确认）。
   - 任务/执行器写接口：3.3.0 起从 `add/remove`、`save/remove` 改为 `insert/delete`，列表分页从 `start/length + Map{recordsTotal,recordsFiltered,data}` 改为 `offset/pagesize + Response<PageModel{data,total}>`。
   - 任务名字段：3.5.0 起 `XxlJobInfo.jobDesc` 更名为 `name`，`/jobinfo/pageList` 查询参数由 `jobDesc` 改为 `name`。
   - 3.2.0 是混合态：SSO 认证 + 旧的 `add/remove` 接口 + 旧分页响应，说明**不能仅靠版本号硬分支，必须做运行时能力探测**。
4. **Cron 下次执行时间以 Admin 的 `/jobinfo/nextTriggerTime` 为唯一真源**。插件前端可做本地草稿校验与预览，但必须标注「最终以 Admin 计算为准」；本地解析器只作为无网络/语法提示，不臆造 Quartz 语义（官方使用 `CronExpression`，6 个必填字段 + 1 个可选年份，`ScheduleTypeEnum` 仅 `NONE / CRON / FIX_RATE`）。
5. **首版 MVP 建议做「只读管理/诊断工作台」**：多 Admin 实例管理、登录会话、总览、任务列表/详情、执行器列表、调度日志、日志尾部拉取、GLUE 只读查看（含版本备注）、Cron 调试。所有写操作（新增/修改/删除任务、手动触发、启停、杀掉日志、清日志、GLUE 保存、执行器增删改）不进入首版，留到接口兼容性经过真实实例矩阵验证后再放出。

---

## 2. 现有 Miyo 插件架构分析

### 2.1 插件形态与生命周期

- 形态：`ui`（沙箱 iframe）与 `ui-sidecar`（iframe + 常驻 Sidecar 进程）。本插件需要网络访问 XXL-JOB Admin，只能走 `ui-sidecar`，Sidecar 是唯一持有 HTTP 客户端与 Cookie jar 的进程。
- Manifest 真源：`crates/miyo-plugin/src/manifest.rs`，严格校验（`deny_unknown_fields`）；`kind = ui-sidecar` 时必须有 `sidecar{executable, protocol, max_memory_mb, restart_policy}`；`sdk_version` 当前只支持 `1`。
- 生命周期（`docs/plugin/LIFECYCLE.md`，代码锚点 `crates/miyo-tauri/src/commands/plugins.rs`、`crates/miyo-storage/src/repository/plugins.rs`）：
  1. Discover → 2. 获取安装包 → 3. 校验（Manifest / 完整性 / 签名 / 依赖）→ 4. 落盘 `installed` → 5. `enable`（兼容 + SDK + 依赖 DFS + 文件复核）→ 6. 激活（签发会话、注册 nav/route、调用插件 `activate()`）→ 7. 运行期权限门禁 → 8. deactivate → 9. disable（**先停 Sidecar** → 回 `installed` → 吊销会话）→ 10. uninstall（停 Sidecar、归档或清 KV、删安装目录、删行）→ 11. upgrade（版本快照、停 Sidecar、原子换入、`granted = 旧批准 ∩ 新声明`）→ 12. rollback（消费快照换回）。
- `ui-sidecar` 激活顺序（`frontend/src/plugins/manager.ts`、`docs/plugin/SIDECAR.md`）：先 `plugin_sidecar_start`，成功后再注册导航与 iframe；失败进 `error` 并回收半激活资源。前端停用 / 卸载时先 `plugin_sidecar_stop`，后端停用 / 卸载命令再次兜底停止，重启门禁对已停用插件 fail-closed。
- 侧栏入口由 `manifest.nav` 声明，路由是 `/p/<id-dashed>` 形态（Kafka 为 `/p/com-miyo-kafka`）；第三方 iframe 通过 `PluginIframeHost.vue` 用 Blob URL + `sandbox="allow-scripts"` 加载，opaque origin。

### 2.2 Sidecar 协议与 Supervisor

- 传输：stdio，4 字节小端长度前缀 + UTF-8 JSON，单帧 ≤ 8 MiB（`crates/miyo-sidecar/src/protocol.rs`）。**没有本地端口、没有命名管道**。
- 帧：宿主 → sidecar：`hello`（stdin 下发一次性 token）、`ping`、`req`；sidecar → 宿主：`hello_ack`（token 必须回显）、`pong`、`res`、`evt`、`log`。
- Supervisor（`crates/miyo-sidecar/src/supervisor.rs`）：
  - 握手超时 15s；心跳 10s / 判死 30s；
  - 崩溃退避重启 1s→2s→4s→8s→16s，1 小时 >5 次放弃（`on-crash`）；
  - 总实例 ≤ 8、单插件 1 个；`req` 默认超时 30s（`REQUEST_TIMEOUT`）；
  - 进程组退出清理、kill_on_drop、最小环境变量；Linux/macOS/Windows 的隔离能力差异见 `docs/plugin/SIDECAR.md`；
  - 生命周期事件经 `miyo:sidecar-lifecycle` 转发为前端 `sidecar.status`；业务 `evt` 经 `miyo:plugin-sidecar-event` 转发到 `${pluginId}:sidecar.event`。
- 命令面（`crates/miyo-tauri/src/commands/sidecar.rs`）：`plugin_sidecar_start`（需 `runtime.process.start`）、`plugin_sidecar_stop`（需 `runtime.process.stop`）、`plugin_sidecar_request`（需 `runtime.process.start`，方法名字符白名单）、`plugin_sidecar_status`（宿主视图，不经 SDK 暴露）。
- 前端调用路径（`plugins/kafka/ui/src/sidecar.ts`、`rpc.ts`）：`callHost('commands.invoke', { command: 'plugin_sidecar_request', args: { id, method, params } })`；宿主返回业务信封 `{success,data,error}`（Kafka 模式：业务错误放 `res.ok=true` 的 `res.result` 里，避免被 Supervisor 压平成文本）。前端请求超时 35s，配合 Supervisor 30s 窗口；支持 `AbortSignal` 发送 `cancel` 帧（放弃等待，宿主结果到达后不再回发）。

### 2.3 权限与 SDK

- 权限目录封闭（`crates/miyo-plugin/src/permission.rs`，18 项）：`std.*`（storage/log/notify/events/clipboard/env）、`runtime.process.start/stop`、`java.*`、被登记但恒拒的 `std.network` / `std.files.*` / `database.*`。
- 本插件需要的权限（与 Kafka 相同族）：
  - `std.storage`（插件 KV 偏好，会话凭证由 SDK 自动携带）
  - `std.events`（订阅 `sidecar.event` / `sidecar.status`）
  - `runtime.process.start`（启动 Sidecar + 调用 `plugin_sidecar_request`）
  - `runtime.process.stop`（停用 / 卸载前停止 Sidecar）
- 注意：`std.network` 当前**没有宿主能力**，Sidecar 自身的网络访问不经过该权限；这是「原生能力只能在 Sidecar 进程中实现」的设计结果，文档与 UI 不应宣称主进程具备网络权限。
- SDK 2.0：`storage / logger / notify / events / env / commands / config / clipboard / ui`；`commands.invoke` 白名单 + granted 快照双闸；插件数据 `plugin_data_*` / `record_log` 走 `plugin_session_create` 签发的会话凭证（12h TTL，停用/卸载/error 即吊销）。

### 2.4 数据目录、加密与清理

- Sidecar 启动环境变量（`crates/miyo-tauri/src/commands/sidecar.rs::sidecar_extra_env`）：
  - `MIYO_DATA_DIR`：Miyo 数据目录，侧车可用 `miyo-secret::ensure_master_key()` 复用 `{data_dir}/master.key`；
  - `MIYO_PLUGIN_DATA_DIR`：`{data_dir}/plugin-data/<plugin_id>/data`，懒创建，随 `keepData=false` 卸载清理。
- `miyo-secret`（`crates/miyo-secret/src/lib.rs`）：AES-256-GCM，格式 `base64(12B nonce):base64(ciphertext||tag)`，密钥文件 0600；`encrypt/decrypt/ensure_master_key`。
- Kafka 的实践（`plugins/kafka/sidecar/src/config.rs`）：配置落 `{MIYO_PLUGIN_DATA_DIR}/connections.json`（0600 写入），敏感字段统一放 `secrets_enc`；接口只返回 `has_password` / `has_client_key`；敏感结构体不实现 `Debug`；错误消息返回前按敏感值脱敏。
- 插件数据隔离（`docs/plugin/LIFECYCLE.md`）：
  - KV：`plugin_data`（卸载级联，`keepData=true` 时归档到 `plugin_data_archive`，重装还原）；
  - 文件：`{data_dir}/plugin-data/<id>/{data,cache,tmp}`；
  - 日志：`plugin_logs` 滚动 200 条/插件，卸载保留（审计口径）；
  - 卸载 `keepData=false` 时还会清理 manifest `storage_keys` 声明的 localStorage 前缀（本插件不需要 localStorage 持久化）。

### 2.5 前端宿主与通信

- `PluginManager`（pinia）维护插件注册表、active nav、激活计数、Sidecar 运行态；`PluginIframeHost.vue` 读取 `index.html` → 注入宿主主题 → 把内联脚本改写为 `data:` 外链（CSP 不允许 inline）→ Blob URL → sandbox iframe → `HostRpcBridge`。
- 宿主 RPC 方法白名单（`frontend/src/plugins/host/protocol.ts`）：`storage.get/set/delete/keys`、`log.write`、`notify.show`、`config.get/set`、`env.map`、`commands.invoke`、`events.emit/subscribe`（12 个）；帧大小上限 1,000,000 字符、JSON 深度 16、并发 20、订阅 32、熔断 30s 内 50 错开 60s。
- 插件 UI 打包为**单文件 `index.html`**（Vite 构建 + `scripts/inline.mjs` 内联 JS/CSS），因为 Blob URL 无法相对引用包内资源；Kafka UI 有 `scripts/check.mjs` 做清单与产物约束校验。

### 2.6 独立构建、打包、发布、升级/回滚

- Sidecar 是独立 Cargo workspace（`plugins/kafka/sidecar/Cargo.toml`），不进入根 workspace 依赖；UI 是独立 Node 构建目录（`plugins/kafka/ui/`）。
- 打包脚本（`plugins/kafka/scripts/package.sh`）：`npm run build` → `cargo build --release --bin kafka-sidecar` → 仅暂存运行时文件（manifest、index.html、bin）→ 写平台与可执行路径到 manifest → 调 `scripts/pack_plugin.sh` → 调 `scripts/sign_plugin.mjs sign` 生成 `files` 全量清单与 Ed25519 签名（如果 CI 提供了 `MIYO_PLUGIN_SIGNING_SEED`，`MIYO_REQUIRE_SIGNATURE=1` 时缺签名直接失败）→ 产物 `com.miyo.kafka-<version>-<platform>.miyo`。
- 发布流水线（`.github/workflows/plugin-release.yml` + `.github/plugin-release.json`）：tag 规则 `*-v*`，按 `plugin-release.json` 解析 `tag_prefix`、`dir`、`ui_dir`、`sidecar_manifest`、`sidecar_bin`、`package_script`、`packages_dir`、`docs`；多平台矩阵构建；发布 GitHub Release（不得占用 latest）；生成 `SHA256SUMS.txt`。新增插件只需在 `plugin-release.json` 追加一项，不复制 workflow。
- 升级 / 回滚完全由宿主插件管理系统承担：更新时快照入 `plugin_versions`、旧目录保留为 `.rollback-<id>`；回滚是消费式（回滚后快照删除）；`granted_permissions` 收敛为「旧批准 ∩ 新声明」。**插件自身不实现升级/回滚逻辑**。

### 2.7 Kafka 插件解剖（可复用模式）

目录：

```
plugins/kafka/
├── manifest.json          # ui-sidecar；nav / permissions / sidecar / platforms 等
├── index.html             # 构建产物（单文件 UI）
├── scripts/package.sh
├── sidecar/               # 独立 Cargo workspace
│   └── src/{main,lib,protocol,config,tasks,kafka,groups,lag_history}.rs
└── ui/                    # 独立 Node 工程
    ├── src/{App.vue, rpc.ts, sidecar.ts, ...}
    ├── src/sections/*.vue
    ├── scripts/{inline.mjs,check.mjs}
    └── vite.config.ts
```

关键模式：

- `main.rs` 只做启动和日志（只写 stderr，stdout 独占协议）；`lib.rs::serve` 驱动 stdio 协议循环；
- 业务操作集中在 `Operation` 枚举 + `dispatch`，统一 `OperationResponse {success,data,error}` 信封；
- 连接配置与运行实例分离，配置持久化在插件私有目录并加密敏感字段；运行连接只在内存；
- 长任务（消费）采用「`start` 立即返回 task_id → 事件推进 → `task_cancel/stop` 独立短 RPC」；本插件 MVP 不需要长任务，但日志拉取/轮询可以复用该模型；
- 前端 `rpc.ts` / `sidecar.ts` 提供通用 RPC 封装；`confirm.ts` + `ConfirmDialog.vue` 提供统一危险操作二次确认（本插件首版会复用「双重确认」思路，但仅用于未来的写操作；首版全部只读）。

### 2.8 Java Debug 插件（生命周期参考）

- `com.miyo.java-debug` 是内置插件（`crates/miyo-plugin/builtins/java-debug/manifest.json`），不是 ui-sidecar；前端为 `frontend/src/domains/java-debug/plugin.ts` + 懒加载视图，`activate` 注册导航与路由，`deactivate` 调 store 的 `dispose()`。
- 后端 `java_*` 命令加插件状态门禁（未安装 / 未启用拒绝），MCP / 场景 hook 同源门禁。
- 对本插件的启示：**停用即释放全部资源**（取消轮询、释放 HTTP 客户端/会话、注销 UI 注册）；状态查询与启用态由宿主统一兜底。Java 插件没有 Sidecar，本插件不照搬其内置形态，只复用其生命周期约束。

### 2.9 现有 Miyo 插件架构复用清单

| 能力 | Miyo 现有实现 | XXL-JOB 插件如何复用 | 需要修改 Core？ |
|---|---|---|---|
| Manifest 校验 / 兼容性 / 依赖 | `crates/miyo-plugin`（`manifest.rs` / `compat.rs` / `permission.rs` / `deps.rs`） | 写一份 `plugins/xxl-job/manifest.json`，同 2.0 规则 | 否 |
| 插件安装包 / 签名 / 完整性 | `package.rs`、`scripts/pack_plugin.sh`、`scripts/sign_plugin.mjs` | 复用打包与签名流程 | 否 |
| 状态机 / 权限审批 / 会话凭证 | `miyo-storage/repository/plugins.rs`、`plugin_session_create` | 声明 `std.storage`、`std.events`、`runtime.process.*` | 否 |
| Sidecar 监督 | `crates/miyo-sidecar`（握手 / 心跳 / 崩溃重启 / 进程组清理 / 事件转发） | manifest `sidecar.protocol=1`、`restart_policy=on-crash` | 否 |
| Sidecar 通信 | stdio 帧 + `plugin_sidecar_request` | 定义本插件自己的操作集合（见 ARCHITECTURE） | 否 |
| 私钥 / 凭据加密 | `miyo-secret`（AES-256-GCM，共享 `master.key`） | Admin 密码 / 可选密码存储加密到插件私有配置文件 | 否 |
| 私有数据目录 | `MIYO_PLUGIN_DATA_DIR` | 保存 `admins.json`（含加密凭据）与 UI 偏好 | 否 |
| 插件日志 | `plugin_logs` / `sidecar.log` 帧 | Sidecar 只写脱敏日志到 stderr / log 帧 | 否 |
| 沙箱 UI 宿主 / RPC | `PluginIframeHost.vue`、`host/protocol.ts`、`host/bridge.ts` | 单文件 Vue UI，经 SDK RPC | 否 |
| 事件总线 / 主题同步 | `sidecar.status`、`sidecar.event`、`host.theme` | 展示 Sidecar 状态/崩溃重启；监听主题 | 否 |
| 更新 / 回滚 / 版本历史 | `plugin_versions`、`update_impl`、`rollback_impl` | 宿主自动提供 | 否 |
| 独立插件发布 | `.github/plugin-release.json`、`plugin-release.yml` | 新增一条 `xxl-job` 配置 + 自己的 `package.sh` | 否（仅配置登记） |
| 危险操作确认 UI | Kafka `ConfirmDialog.vue` + `confirm.ts` 模式 | 首版只读不启用；后续写操作复用该交互模式（在插件内自建） | 否 |
| Java Debug 生命周期 | 门禁 + `deactivate` 释放 | 作为生命周期约束参考 | 否 |

---

## 3. XXL-JOB 官方源码分析

### 3.1 认证与会话

**2.3.1 / 2.4.2 / 2.5.0 / 3.0.0 / 3.1.0（旧认证）**

- 登录：`POST /login`，表单参数 `userName`、`password`、`ifRemember`（`on` 表示记住）。成功返回 `ReturnT<String>`（`code=200`），并通过 `Set-Cookie` 下发明文 Cookie `XXL_JOB_LOGIN_IDENTITY`；值是对 `XxlJobUser` JSON 的十六进制编码，服务端校验密码 MD5 与数据库用户一致（`LoginService.ifLogin`）。
- 登出：`POST /logout`。
- 未登录访问受保护接口：`PermissionInterceptor` 直接 `302` 到 `/toLogin`（响应可能是 HTML 页面，不是 JSON）。
- 密码校验算法：2.4.2 `LoginService` 使用 `DigestUtils.md5DigestAsHex(password)`；3.3.0 改为 `Sha256Tool.sha256(password)`。**插件不自行做密码哈希，只把明文通过 HTTPS/HTTP 表单提交给登录接口。**

**3.2.0 起（xxl-sso）**

- 登录：`POST /auth/doLogin`，参数同为 `userName`、`password`、`ifRemember`；Cookie 名为 `xxl_job_login_token`（`application.properties`：`xxl-sso.token.key=xxl_job_login_token`），令牌由 xxl-sso 管理（默认 7 天，可配置）；响应是 `Response<String>`（`code/msg/data`）。
- 登出：`POST /auth/logout`。
- 其他：`/auth/login` 是登录页（HTML），`/auth/updatePwd` 改密；`@XxlSso(role = Consts.ADMIN_ROLE)` 控制管理员接口（任务组写操作、执行器管理等）。
- 未登录访问受保护接口：由 `XxlSsoWebInterceptor` 处理（登录页 `/auth/login` 或 401/302 重定向；具体行为依 xxl-sso 版本而变，插件以「响应类型 / 状态码 / JSON 信封」联合判断，不能只信状态码）。
- 3.3.0/3.4.2/3.5.0 检视确认：`LoginController` 在 `.../framework/controller` 或 `.../controller/base` 下，路径均为 `/auth/*`。

> 安全含义：旧版 Cookie 内容携带用户对象 JSON 且是服务端有效凭证（明文可被解码），插件**绝不能**把 Cookie 暴露给前端 iframe、日志或磁盘；新版本 Cookie 是 SSO token，同样按 bearer 级敏感数据处理。

### 3.2 管理接口清单（按实际 Controller 源码）

> 所有“管理接口”都位于 `xxl-job-admin`，路径前缀默认为 `/xxl-job-admin`（部署时 `server.servlet.context-path` 可能不同，插件需保存用户填写的 Base URL 并自动兼容带/不带 context path）。

#### 任务管理 `/jobinfo`（`JobInfoController`）

| 操作 | 2.x / 3.0–3.1 / 3.2 | 3.3.0–3.4.2 | 3.5.0 / main | 参数/说明 |
|---|---|---|---|---|
| 列表 | `GET/POST /jobinfo/pageList` | 同左 | 同左 | 旧：`start,length,jobGroup,triggerStatus,jobDesc,executorHandler,author`；3.3+：`offset,pagesize,...,jobDesc,...`；3.5+：`...name,...`（`jobDesc` 字段名改为 `name`） |
| 新增 | `/jobinfo/add`（表单绑定 `XxlJobInfo`） | `/jobinfo/insert` | `/jobinfo/insert` | 需要 jobGroup 权限；管理员/普通用户权限由登录态决定 |
| 修改 | `/jobinfo/update` | 同左 | 同左 | 同上 |
| 删除 | `/jobinfo/remove`（`id`） | `/jobinfo/delete`（`ids[]`，只允许单个） | 同 3.3 | 3.3+ 参数为数组 `ids[]`，只接受 1 个 id |
| 停止 | `/jobinfo/stop`（`id`） | `/jobinfo/stop`（`ids[]`，单个） | 同 3.3 | |
| 启动 | `/jobinfo/start`（`id`） | `/jobinfo/start`（`ids[]`，单个） | 同 3.3 | |
| 手动触发 | `/jobinfo/trigger`（`id,executorParam,addressList`） | 同左 | 同左 | 会实际触发调度，**本插件首版不提供** |
| 下次触发时间 | `/jobinfo/nextTriggerTime`（`scheduleType,scheduleConf`） | 同左 | 同左 | 返回未来 5 次 `yyyy-MM-dd HH:mm:ss` 字符串；Cron 由 `CronExpression` 计算 |
| 页面 | `/jobinfo?jobGroup=` | 同左 | 同左 | HTML 视图，供浏览器使用，插件不解析 |

#### 执行器管理 `/jobgroup`（`JobGroupController`）

| 操作 | 2.x / 3.0–3.1 / 3.2 | 3.3.0+ | 说明 |
|---|---|---|---|
| 列表 | `/jobgroup/pageList`（`start,length,appname,title`），管理员才有权限 | `/jobgroup/pageList`（`offset,pagesize,appname,title`），`@XxlSso(role=ADMIN_ROLE)` | 旧响应为 `Map{recordsTotal,recordsFiltered,data}`；3.3+ 为 `Response<PageModel{data,total}>` |
| 新增 | `/jobgroup/save` | `/jobgroup/insert` | 旧版 `@PermissionLimit(adminuser=true)` |
| 修改 | `/jobgroup/update` | `/jobgroup/update` | |
| 删除 | `/jobgroup/remove`（`id`） | `/jobgroup/delete`（`ids[]`） | 删除最后一个执行器会被拒绝（`jobgroup_del_limit_1`） |
| 读取单个 | `/jobgroup/loadById`（`id`） | 同左 | 3.4.2 起 `loadById` 对普通用户放开（注释掉了管理员限制，供展示注册节点） |

> `/jobgroup` 的写接口在新版要求管理员角色；插件首版只读，普通账号也可在部分场景查看（3.4+）。

#### 调度日志 `/joblog`（`JobLogController`）

| 操作 | 2.x / 3.0–3.1 / 3.2 | 3.3.0–3.4.2 | 3.5.0 / main | 说明 |
|---|---|---|---|---|
| 列表 | `/joblog/pageList`（`start,length,jobGroup,jobId,logStatus,filterTime`） | `/joblog/pageList`（`offset,pagesize,...`），且 **`jobId < 1` 直接返回失败** | `/joblog/pageList`（同上；移除了 `jobId < 1` 校验） | `filterTime` 格式 `yyyy-MM-dd HH:mm:ss - yyyy-MM-dd HH:mm:ss`；旧版没有 `jobId` 约束 |
| 按执行器查任务 | `/joblog/getJobsByGroup`（`jobGroup`） | 已移除（3.2.0 已注释掉） | 无 | 旧版可用；新版用 `/jobinfo/pageList` 过滤 |
| 日志详情页 | `/joblog/logDetailPage?id=`（HTML） | 同左 | 同左 | 插件不解析 HTML；日志内容走 `logDetailCat` |
| 日志内容 | `/joblog/logDetailCat`（`logId,fromLineNum`） | 同左 | 同左 | Admin 会联系执行器（ExecutorBiz.log）并返回 `LogResult`；包含 `fromLineNum,toLineNum,logContent,isEnd`（旧) / `LogData`（新）等字段；日志内容经过 XSS 转义 |
| 杀掉任务 | `/joblog/logKill`（`id`） | 同左 | 同左 | 写操作，首版不做 |
| 清理日志 | `/joblog/clearLog`（`jobGroup,jobId,type`） | 同左 | 同左 | type 1–9 代表不同清理策略；写操作，首版不做 |

#### GLUE 代码 `/jobcode`（`JobCodeController`）

| 操作 | 各版本 | 说明 |
|---|---|---|
| 编辑页 | `GET /jobcode?jobId=`（HTML） | 页面会检查任务是否为 GLUE 类型；非 GLUE 报错；返回历史代码备份页 |
| 保存 | `POST /jobcode/save`（`id, glueSource, glueRemark`） | 仅保存代码与备份，不直接触发调度；`glueRemark` 长度 4–100；保存后会写入 `xxl_job_log_glue` 备份（保留最近 30 条）。首版只读，不调用该接口 |
| 读取源码 | 没有单独的 JSON GET 接口 | 只能从 `/jobinfo/pageList` 的 `XxlJobInfo.glueSource` / `glueRemark` / `glueType` 获取（列表响应返回完整模型） |

> GLUE 的“读取”实际依赖任务列表返回的 `XxlJobInfo` 字段；如果某些定制版本裁剪了 `glueSource`，插件应在 UI 明确提示“该 Admin 不返回 GLUE 源码”，而不是臆造。

#### 用户与仪表盘（本插件不涉及或只读）

- `/user/*`：用户管理（`/pageList`, `/add|insert`, `/update`, `/remove|delete`, `/updatePwd`），管理端高风险写操作，**不纳入首版**。
- `/chartInfo`：首页图表数据（`startDate,endDate`），不同版本响应结构不同，首版总览可以用任务/日志/执行器列表统计替代，不依赖它。
- `/dashboard`：HTML 页面。
- `/api/{uri}`（`JobApiController` / `OpenApiController`）：执行器注册/回调/回调结果与 OpenAPI（addJob/updateJob/removeJob/startJob/stopJob/triggerJob 等，3.5 新增 OpenAPI），需要 `appname + XXL-JOB-ACCESS-TOKEN`，且 token 是执行器级别的，不是管理员登录会话；**不作为管理面复用**，也不应在首版引入另一套凭据模型。

#### 响应信封与错误

- **旧版返回**：`ReturnT` 结构 `{code: 200|500, msg, content}`；列表类接口直接返回 `Map{recordsTotal, recordsFiltered, data}`，不包 `ReturnT`。登录成功也是 `ReturnT`。
- **3.3+ 返回**：`Response`（xxl-tool）结构 `{code, msg, data}`；分页为 `Response<PageModel{data: [...], total: n}>`。
- 未登录 / 权限不足：
  - 旧版 `PermissionInterceptor`：HTTP 302 跳 `/toLogin`（Content-Type 为 HTML）；
  - 3.2+ xxl-sso：拦截器返回 401/403 或重定向到 `/auth/login`，也可能返回统一 JSON 失败信封（取决于 xxl-sso 版本与请求是否被识别为 AJAX）；插件必须同时检查状态码、`Content-Type`、Location 和 JSON 字段。
- 业务失败 HTTP 通常仍是 200，需要检查 JSON `code != 200`（`ReturnT` 失败码 500），不能只看 HTTP 状态。
- 时间字段为 `Date` 序列化（`yyyy-MM-dd HH:mm:ss` 或 ISO 字符串，取决于 Spring/Jackson 配置）；`triggerLastTime/triggerNextTime` 是毫秒时间戳。

### 3.3 Cron 与调度类型

- `ScheduleTypeEnum`（2.4.2 `core/scheduler/ScheduleTypeEnum.java`，3.5.0 `business/scheduler/type/ScheduleTypeEnum.java`）只有：`NONE`、`CRON`、`FIX_RATE`（注释掉了 `FIX_DELAY`）。
- `CRON` 由官方 `CronExpression`（Quartz 风格：秒、分、时、日、月、周 + 可选年）计算下一次触发时间；`FIX_RATE` 表示固定间隔秒数。
- `/jobinfo/nextTriggerTime` 会返回 5 个未来时间（字符串），并把 `lastTime` 向前推进；异常时返回失败信封。**插件 Cron 调试的默认路径就是调用该接口**，并在 UI 展示“由 Admin 计算”。
- 本地 Cron 解析仅用于输入提示/即时语法校验（可选用 Rust cron 解析库，但必须与 Quartz 语义足够接近；对 `L`、`W`、`#` 等扩展语法不在本地强行支持，遇到不支持就回退到 Admin 接口并提示）。

### 3.4 版本差异实测汇总

| 版本 | 认证 | 任务/执行器写接口 | 分页形状 | jobinfo 检索字段 | 其他 |
|---|---|---|---|---|---|
| 2.3.1 / 2.4.2 / 2.5.0 | `POST /login`，Cookie `XXL_JOB_LOGIN_IDENTITY` | `add/remove`、`save/remove` | `Map{recordsTotal,recordsFiltered,data}`，参数 `start/length` | `jobDesc` | `getJobsByGroup` 存在 |
| 3.0.0 / 3.1.0 | 同上（`/login`） | 同上 | 同上 | `jobDesc` | |
| 3.2.0 | **`POST /auth/doLogin`**，Cookie `xxl_job_login_token` | 仍是 `add/remove`、`save/remove` | 仍是 `Map` + `start/length` | `jobDesc` | 混合态，不能按版本号猜测 |
| 3.3.0 / 3.4.2 | `/auth/doLogin` | `insert/delete` | `Response<PageModel>`，参数 `offset/pagesize` | `jobDesc` | `/joblog/pageList` 强制 `jobId >= 1` |
| 3.5.0 / main（3.5.1-SNAPSHOT） | `/auth/doLogin` | `insert/delete` | `Response<PageModel>` | **`name`**（`XxlJobInfo.jobDesc` 改名为 `name`） | `/joblog/pageList` 移除 `jobId < 1` 校验；日志 DTO 化 |

> 说明：3.2.0 的接口路径变化见 `xxl-job-admin/src/main/java/com/xxl/job/admin/controller/biz/*` 与 `controller/login/LoginController.java`；3.3.0 的 `insert/delete` 见 `.../controller/biz/JobInfoController.java`；3.5.0 的字段更名见 `XxlJobInfo.java`。上表只列已逐文件核对的版本，其他版本按「运行时探测 + 保守降级」处理。

### 3.5 非功能性约束（来自源码）

- 登录态和权限都在 Admin 服务端，插件只做「凭据持有」与「接口调用」；不直接连 XXL-JOB 数据库（约束）。
- 调度日志内容通过 `logDetailCat` 向执行器拉取，Admin 必须能访问执行器地址；插件不参与 Executor 通信。
- `logDetailCat` 可能因执行器离线/不可达而失败，这是正常业务失败，应展示错误而不是伪造日志。
- 3.3+ 普通用户只能操作授权 jobGroup；`/jobgroup` 管理员接口对普通用户会拒绝。插件应支持「普通用户只读、管理员全量」的界面级权限反馈，但最终以后端返回为准。
- GLUE 源码可能很大，且 `glueSource` 出现在任务列表响应里；插件需要限制响应体大小、做截断/提示，不在日志里输出源码。

---

## 4. 产品设计（目标产品）

### 4.1 定位

一个独立的、本地优先的 XXL-JOB 调度管理工作台：连接多个 XXL-JOB Admin 实例，统一浏览任务、执行器、调度日志、执行日志与 GLUE 代码，提供 Cron 调试；凭据本地加密，会话只在 Sidecar 内存中；**首版只读，不做任何实际调度操作**。

### 4.2 核心模块与首版范围

| 模块 | 首版（MVP） | 说明 |
|---|---|---|
| 调度总览 | ✅ 只读 | 当前 Admin 实例概览：执行器数量、任务数（按启停状态）、最近调度日志摘要、Sidecar / 会话状态；数据均由真实接口聚合 |
| 任务管理 | ✅ 只读列表/详情（含筛选、分页） | 查看任务配置、调度状态、下次触发时间、负责人、路由/阻塞策略等；写操作延后 |
| 执行器管理 | ✅ 只读列表 | 查看 appname、名称、地址类型、地址列表、注册节点 |
| 调度日志 | ✅ 列表与筛选 | 按任务/执行器/状态/时间筛选；受 3.3–3.4 `jobId` 必填限制时默认要求先选任务 |
| 执行日志 | ✅ 尾部查看 | 调用 `logDetailCat` 拉取日志行；显示行号范围与是否结束；不伪造执行器输出 |
| GLUE 工作台 | ✅ 只读查看源码与历史（历史仅在 Admin 页面有 HTML，JSON 可用信息以 `pageList` 返回为准） | 展示 `glueType`、`glueSource`、`glueRemark`、`glueUpdatetime`；不保存 |
| Cron 调试 | ✅ 调用 `/jobinfo/nextTriggerTime` | 支持 `CRON` 与 `FIX_RATE`；本地仅做草稿校验提示；展示 Admin 计算的未来 5 次 |
| 多 Admin 实例管理 | ✅ CRUD、切换、测试登录 | 实例隔离：每个实例独立 Cookie / 会话 / 错误态 |

### 4.3 不在首版的产品能力

明确不放进首版（详见 `IMPLEMENTATION-PLAN.md` 第 5 节）：

- 任何写操作：任务新增/修改/删除、启动/停止、手动触发、日志 kill、日志清理、GLUE 保存、执行器新增/修改/删除、用户管理；
- 直接连接 XXL-JOB 数据库 / 自建调度引擎 / 任务模拟执行；
- OpenAPI `/api/*` 凭据模式与执行器 token 管理；
- 本地长期落盘日志/指标/趋势图（MVP 可用前端内存态，避免隐私与存储膨胀）；
- 跨实例批量操作、任务对比、告警、自动巡检；
- 对 1.x 老版本的完整兼容（2.3.x 及以下只做诚实降级）。

---

## 5. 关键风险与假设

| 风险 | 证据 | 应对 |
|---|---|---|
| 版本接口差异导致调用失败 | 3.2/3.3/3.5 三处破坏性变化（见 §3.4） | 运行时能力探测 + 多适配器 + 失败降级为只读并给出可诊断错误 |
| 会话 Cookie / 凭据泄露 | 旧版 Cookie 可解码、管理员凭据高价值 | 凭据 AES-GCM 加密、Cookie 仅 Sidecar 内存、禁止进入日志/事件/iframe、响应脱敏 |
| 未登录被误判为成功 | 旧版返回 302 HTML，新版可能返回 401/302/JSON | 响应解析须支持「非 JSON/HTML 重定向/字段缺失」判定；统一返回 `SESSION_EXPIRED` |
| 任务列表返回大型 GLUE 源码 | `pageList` 返回完整 `XxlJobInfo` | 限制单响应体大小；按需只取必要字段；GLUE 查看单独展示并截断预览 |
| Admin 网络不可达 / 超时 | Sidecar 请求 30s 上限，Admin 可能连执行器超时 | 区分 `ADMIN_TIMEOUT` 与 `ADMIN_UNREACHABLE`；每操作单独超时 ≤20s，前端可放弃等待 |
| 管理接口依赖浏览器 CSRF/SameSite 行为 | Cookie 由 Sidecar 直接发送；跨站策略可能影响 `Set-Cookie` | 由 Sidecar 手动解析并用 `Cookie` 头回传；不使用浏览器 fetch；对 302/Set-Cookie 做好诊断 |
| 不同版本响应序列化差异（Date、DTO） | 3.5 引入 `XxlJobLogDTO`，2.x 使用 `XxlJobLog` | 模型解析使用宽松字段（缺失可为 null），不要把未知字段当错误 |

---

## 6. 验收标准（分析阶段）

- 能明确列出 Miyo 现有可复用能力，且本方案不需要修改 Miyo 核心架构或 Kafka 插件；
- 能给出真实 XXL-JOB Controller / 参数 / 响应差异，且标明已核对版本与未核对范围；
- 能把「只读首版」与「未来写操作」边界说清楚；
- 后续 `ARCHITECTURE.md` 能直接据此落地目录结构、协议与安全设计。
