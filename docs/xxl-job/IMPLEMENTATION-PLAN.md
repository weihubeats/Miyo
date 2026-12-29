# XXL-JOB 管理工作台（`com.miyo.xxl-job`）——实施计划与测试计划

> 本次任务只产出设计方案（文档），不实现代码。本文给出从零到可发布的分阶段路线、每阶段的验收口径、测试计划、风险与 MVP 边界。

---

## 1. 实施原则

1. **先只读、后写操作**：首版只实现查询、诊断与 Cron 调试；任何会改变调度状态或任务内容的操作不进入首版。
2. **只做插件目录内的增量**：新增 `plugins/xxl-job/`、`docs/xxl-job/`；不修改 `crates/`、`frontend/src/`、`plugins/kafka/`。唯一仓库级配置新增是在 `.github/plugin-release.json` 追加一条发布条目（如果实施阶段需要发布流水线）。
3. **以真实 Admin 源码为契约**：adapter 首版覆盖 `ANALYSIS.md` / `API-COMPATIBILITY.md` 中已核对的 5 个版本族；无法识别的 Admin 诚实报错，不猜接口。
4. **不做假数据**：不用 mock / simulated 数据冒充真实管理端数据；测试用 mock Admin 只存在于 `tests/`。
5. **宿主能力优先**：Sidecar 启动停止、握手、心跳、崩溃恢复、插件数据加密主密钥、iframe 沙箱、权限门禁全部复用 Miyo 现有实现。

---

## 2. 分阶段实施顺序

### Phase 0：骨架与契约（预计 0.5–1 天）

**交付物**

- `plugins/xxl-job/manifest.json`（按 `ARCHITECTURE.md` §3，待 `package.sh` 补全 `files`/签名）
- `plugins/xxl-job/ui/` 最小 Vite + Vue 骨架，单文件构建通过
- `plugins/xxl-job/sidecar/` 独立 Cargo workspace，实现 `hello` + `health` 操作
- `plugins/xxl-job/scripts/package.sh` 与 `ui/scripts/{inline.mjs,check.mjs}`
- `plugins/xxl-job/docs/` 占位（README / 安装 / 配置 / 排错）
- Sidecar 协议契约：`Operation` 枚举、`OperationResponse` 信封、错误码列表

**验收**

- 独立 `cargo test` / `npm run build` 通过；
- 用 Miyo 现有插件安装流程能把本地 `.miyo` 装上（开发目录安装即可），启用后 Sidecar 启动并返回 `health`；
- 不修改任何核心文件；Kafka 插件测试不受影响。

### Phase 1：实例配置与认证（预计 1–2 天）

**交付物**

- `admins.json` 持久化（AES-256-GCM 加密 `password`，0600 写盘，编辑留空保留、显式清空才清除）
- `admin.list/get/save/delete/test`、`session.login/status/logout`
- 认证策略：`legacy /login`（Cookie `XXL_JOB_LOGIN_IDENTITY`）与 `sso /auth/doLogin`（Cookie `xxl_job_login_token`），自动探测与回退
- 会话失效识别（302/HTML/401/403/JSON 业务失败）与 `SESSION_EXPIRED`
- 日志/错误脱敏（密码、Cookie、Set-Cookie）
- UI：多实例管理页、登录/重连、Sidecar 运行态展示

**验收**

- 用 mock Admin 验证：密码不回显；`admins.json` 无明文密码；Cookie 不落盘；
- 用真实 Admin（至少 2.4.2 与 3.3.0 各一）验证登录成功、错误密码返回 `AUTH_FAILED`、重启 Sidecar 后会话为空并可重新登录；
- 普通用户访问管理员接口得到 `PERMISSION_DENIED` 而不是崩溃；
- 停用插件后 Sidecar 进程退出，重新启用需要重新登录。

**测试重点**

- `config_secrets.rs`：加密/解密 roundtrip、遗留无密码实例、解密失败返回 `SECRET_STORE_ERROR`；
- `adapter_contract.rs`：legacy / sso 登录成功与失败响应解析（录制固件）；
- 安全：确保响应 JSON / 日志序列化中检索不到密码与 Cookie 值。

### Phase 2：只读查询与适配器（预计 2–3 天）

**交付物**

- 版本适配器：`legacy`（`Map` + `start/length` + `jobDesc`）、`sso-v33`（`Response<PageModel>` + `offset/pagesize` + `jobDesc`）、`sso-v35`（`name`）
- 操作：`jobs.list`、`groups.list`、`logs.list`、`log.tail`、`glue.get`、`cron.next`
- 规范化视图 `JobView` / `GroupView` / `LogView` / `LogTail`（缺失字段宽容处理）
- 响应大小上限、超时、1 次只读重试（仅可重试错误）
- UI 区块：调度总览、任务管理、执行器管理、调度日志、执行日志、GLUE 只读、Cron 调试

**验收**

- 5 个版本族的 mock/真实 Admin 上所有只读操作通过（见 §4 测试矩阵）；
- 3.3/3.4 上 `logs.list` 在 `jobId=0` 时得到明确错误并引导选择任务（不伪造）；
- 任务名在 3.5 上正确显示（`name` 映射到统一 `JobView.name`）；
- `log.tail` 分页/增量拉取正确，`isEnd` 后停止；执行器离线时展示真实错误；
- Cron 调试结果来自 Admin，并标注「由 Admin 计算」。

**测试重点**

- 用录制 JSON 固件覆盖 4 种响应形态（旧 Map、旧 ReturnT、新 PageModel、新 Response）；
- 参数映射测试：`offset/pagesize` vs `start/length`、`jobDesc` vs `name`；
- 敏感字段不进日志；
- 响应过大 / 超时 / 断网 / 302 登录页 的错误路径。

### Phase 3：体验与稳定性打磨（预计 1–2 天）

**交付物**

- 统一状态组件（加载 / 空 / 错误 / 未登录）、键盘快捷键与主题（跟随宿主深浅色）
- 页面内状态按实例隔离；切换实例清空数据并重新拉取
- Sidecar 崩溃恢复后的 UI 提示与「重新登录 / 重试」入口
- Sidecar 自检面板：版本、实例数、活跃会话数、最近错误（脱敏）
- UI 文档与安装/配置/排错文档

**验收**

- 断网 / Sidecar 被杀 / Admin 重启 / 会话过期 四类场景均有可读提示与恢复路径；
- UI 在窄屏（≤900px）与深/浅主题下可用（参照 Kafka 的检查口径）；
- 插件卸载 `keepData=false` 清理插件数据目录，`keepData=true` 保留并可在重装后读到实例列表（密码仍需重新输入或正常解密）。

### Phase 4：打包、签名、发布与版本矩阵验收（预计 1 天）

**交付物**

- `plugins/xxl-job/scripts/package.sh` 完整产物：`com.miyo.xxl-job-<version>-<platform>.miyo`
- `.github/plugin-release.json` 追加条目，`xxl-job-v0.1.0` tag 可触发多平台 Release
- 插件文档（安装 / 配置 / 安全 / 排错 / 已知限制）
- 真实版本矩阵验收记录（见 §4.1；覆盖不了的版本明确写入已知限制）

**验收**

- 签名包安装后启用、Sidecar 启动、只读工作台可用；
- 升级到下一个版本号时，宿主回滚能力可用（插件无需额外代码）；
- `npm run check`、`cargo clippy`、前端 typecheck/test 通过。

### Phase 5（后续，不阻塞 0.1.0）：写操作与增强

- 任务创建 / 修改 / 删除、启停、执行器 CRUD、GLUE 保存；
- 日志 kill / clearLog（需管理员二次确认，禁止批量无确认执行）；
- 手动触发（高风险，明确“会真实触发调度”，默认关闭或独立确认）；
- 实时日志跟随（按 Sidecar 长任务模型：start → task_id → evt → cancel）；
- 敏感操作审计：只记录操作元信息（实例 id、动作、对象 id、结果），不记录参数内容。

写操作的进入条件：至少通过 Phase 2 的版本矩阵，且每个写接口都有明确的确认 UI、后端 `confirm=true` 门禁与真实 Admin 回归测试。

---

## 3. 里程碑与估算

| 里程碑 | 内容 | 预估工作量 |
|---|---|---|
| M0 | Phase 0 骨架、可安装、可启动 | 0.5–1 天 |
| M1 | Phase 1 实例与认证 + 安全测试 | 1–2 天 |
| M2 | Phase 2 只读查询 + 适配器 + 完整 UI | 2–3 天 |
| M3 | Phase 3 体验/稳定性 + 文档 | 1–2 天 |
| M4 | Phase 4 发布与真实矩阵验收 | 1 天 |
| **v0.1.0 合计** | 只读 MVP | 约 5.5–9 天 |

（估算基于复用了 Miyo 全部插件基础设施；如果 UI 需要更复杂的表格/虚拟滚动或大量设计打磨，Phase 2/3 会相应增加。）

---

## 4. 测试计划

### 4.1 真实 Admin 版本矩阵（端到端，可选 Docker）

在本地用官方 Docker 镜像或从源码启动 Admin，至少覆盖：

| 版本 | 认证 | 只读查询 | 备注 |
|---|---|---|---|
| 2.4.2 | legacy `/login` | jobs/groups/logs/logDetailCat/cron | 基线旧版 |
| 3.1.0 | legacy `/login` | 同上 | 3.x 仍在旧认证 |
| 3.2.0 | sso `/auth/doLogin` + 旧 API | 同上 | 混合态关键验证 |
| 3.3.0 或 3.4.2 | sso + v33 API | 同上（logs 要求 jobId） | `jobDesc` |
| 3.5.0 | sso + v35 API | 同上（`name`） | 字段更名验证 |

每个版本验收：登录/登出、错误密码、会话过期（手动清 Cookie 或重启 Admin）、任务列表字段、执行器列表（管理员与普通用户）、日志列表（含 `filterTime` 与 `logStatus`）、`logDetailCat`（执行器在线/离线各一次）、`nextTriggerTime`（合法/非法 Cron、`FIX_RATE`、`NONE`）、轮询并发/超时/断网。

> 如果 CI/本地无法启动多个真实 Admin，则把「真实矩阵」降级为手工验收清单，并用录制响应固件保证代码层契约；文档必须如实写明未验证的版本，不夸大为全版本兼容。

### 4.2 Sidecar 单元与契约测试

| 测试 | 内容 |
|---|---|
| `protocol_contract` | `Operation::parse` / `method` / 超时表；`OperationResponse` 成功/失败信封；未知方法返回 `METHOD_NOT_FOUND` |
| `config_secrets` | `admins.json` 原子写与 0600 权限；密码 AES-GCM 加密；`has_password` 不泄露明文；编辑留空保留；主密钥缺失/损坏 → `SECRET_STORE_ERROR`；脱敏函数过滤密码/Cookie |
| `adapter_contract` | 固件覆盖 4 类响应：旧 `Map`、旧 `ReturnT`、新 `Response<PageModel>`、新 `Response`；字段缺失宽容；`jobDesc`/`name` 归一化；`ids[]` 参数编码（未来写操作） |
| `mock_admin` | 本地轻量 HTTP server 模拟 legacy 与 sso Admin：登录 Set-Cookie、302 登录页、业务失败码、分页、`logDetailCat`、`nextTriggerTime`；验证 timeout 与 1 次重试边界 |
| `redaction` | 密码/Cookie 永远不出现在错误信息/日志/序列化 JSON 中 |

### 4.3 Miyo 侧集成测试

- 复用 `miyo-sidecar` 的 Supervisor 测试模式（参考 `plugins/kafka/sidecar/tests/supervisor_ipc.rs`）验证：真实 `xxl-job-sidecar` 握手、health、请求、进程被杀后崩溃重启、停用后的重启门禁；
- 通过 Miyo 插件管理中心安装本地包：验证 manifest 校验 / 权限清单 / 启用 / 停用 / 卸载 `keepData` 两个分支；
- 验证 uninstall 会停止 Sidecar，销毁会话；`plugin-data/com.miyo.xxl-job/data/admins.json` 在 `keepData=false` 时被清理，在 `keepData=true` 时保留。

### 4.4 前端测试

- Sidecar 错误码到 UI 文案映射；
- 3.3/3.4 日志查询的 `jobId` 必填提示；
- Cron 结果来源标注与错误显示；
- 多实例切换的状态隔离（不串数据）；
- 单文件构建检查（`scripts/check.mjs`）：入口无外链脚本/样式、包含必要页面文案、体积 < 5 MiB；
- 组件测试固定语言（沿用 Miyo 宿主要求；插件 UI 独立，不依赖宿主 i18n store，但提供中英文或固定中文的明确策略，实施时按插件 UI 自身约定执行）。

### 4.5 安全测试清单

- [ ] 登录响应、错误响应、`plugin_logs`、Sidecar stderr 中均无密码与 Cookie 值；
- [ ] `admins.json` 不出现明文密码；文件权限在 Unix 为 0600；
- [ ] 多实例 A 的 Cookie 不会发送到实例 B 的请求；
- [ ] 响应体超限 / 非 JSON / 302 登录页不会导致崩溃；
- [ ] `base_url` 只接受 http(s)，拒绝其他 scheme 与 userinfo；
- [ ] 停用 / 卸载后 Sidecar 进程与内存会话被释放；
- [ ] 插件声明权限仅 4 项，无 `std.network`、无 java/database 权限。

---

## 5. 最合理的 MVP 范围与「不应进入首版」的能力

### 5.1 MVP（v0.1.0）建议范围

**必须有：**

1. 多 Admin 实例管理（CRUD、切换、测试连接；密码加密存储、不回显）；
2. 登录 / 登出 / 会话失效识别；多实例 Cookie 隔离；Sidecar 重启后重新登录；
3. 兼容 5 个版本族（2.3.x/2.4.x/2.5.x、3.0/3.1、3.2、3.3/3.4、3.5+）的只读查询，至少覆盖真实矩阵中的版本；
4. 调度总览（任务/执行器/近日志数量，来自真实接口）；
5. 任务列表与详情（筛选、分页、调度状态、Cron 配置）；
6. 执行器列表（appname、名称、地址类型、地址列表、注册节点）；
7. 调度日志列表（按任务/执行器/状态/时间筛选）；
8. 执行日志尾部查看（`logDetailCat` 增量拉取 + 结束标记）；
9. GLUE 只读查看（`glueType/glueSource/glueRemark/glueUpdatetime`）；
10. Cron 调试（调用 Admin `nextTriggerTime`；`CRON` / `FIX_RATE` / `NONE`）；
11. 统一错误处理、请求超时、响应大小限制、脱敏日志；
12. 独立打包、签名、发布流程（`xxl-job-v<version>`）。

**可以没有：**

- 自动定时刷新（提供手动刷新即可；避免频繁打到 Admin）；
- 本地 Cron 完整解析器（只需要简易语法提示或直接不提供）；
- 本地持久化日志/指标/趋势；
- 复杂权限模型（Admin 返回什么就展示什么）；
- 跨平台之外的额外安装包（跟随插件发布矩阵即可）。

### 5.2 不应放进首版（明确不做）

| 能力 | 原因 |
|---|---|
| 新增 / 修改 / 删除任务 | 写接口在 3.2→3.3 路径更名、3.3 参数变 `ids[]`、3.5 字段更名；误操作影响生产调度，必须先通过完整版本矩阵与确认设计 |
| 启动 / 停止任务调度 | 与调度状态直接相关，错误调用会改变生产任务状态 |
| 手动触发任务（`/jobinfo/trigger`） | 会真实触发执行器，属于「实际调度操作」，约束明确禁止 |
| 杀掉运行中的任务（`/joblog/logKill`） | 影响执行中业务，需要管理员级确认 |
| 清理日志（`/joblog/clearLog`） | 不可逆删除，type=9 会清空全部日志 |
| GLUE 保存（`/jobcode/save`） | 直接更改线上执行代码，高风险；且版本兼容需单独验证 |
| 执行器新增 / 修改 / 删除 | `/jobgroup` 写接口要求管理员角色，且删除最后一个执行器有限制；属于管理写操作 |
| 用户管理 `/user/*` | 涉及账号/权限变更，超出本工台范围 |
| 执行器注册 / 回调 / OpenAPI `/api/*` | 需要执行器 accessToken 或 appname，不是管理员会话；混入会造成凭据模型混乱 |
| 直接连接 XXL-JOB 数据库 | 约束明确禁止；会绕过 Admin 校验并产生版本/表结构耦合 |
| 本地调度引擎 / 任务模拟执行 | 约束明确禁止，也会与真实 Admin 语义冲突 |
| 日志实时跟随（长连接 / 流式） | 首版手动增量拉取已够用；实时跟随需要长任务模型、背压与退出清理，复杂度高 |
| 跨实例批量查询 / 聚合对比 | 会放大对 Admin 的请求量，且不同版本权限模型不同，首版不做 |
| 版本号自动识别与“兼容所有版本”承诺 | XXL-JOB 没有稳定的版本暴露接口；首版只承诺已验证版本族，未知版本诚实降级 |
| 1.x 老版本适配 | 现代官方主线为 2.x/3.x；1.x 的 Controller 可能完全不同，不纳入首版 |

---

## 6. 风险与缓解

| 风险 | 影响 | 缓解 |
|---|---|---|
| 未知版本接口不同 | 查询失败或字段缺失 | 运行时探测 + 仅支持已验证族 + 诚实错误 `API_INCOMPATIBLE` |
| 3.3/3.4 `log/pageList` 强制 `jobId` | 无法直接查看全部日志 | UI 引导先选任务；不绕过限制 |
| Admin 版本升级后 `detected_variant` 过期 | 首次查询失败 | 每次登录重新探测；失败时提示「重新探测」 |
| 登录 Cookie 解析差异（legacy 明文 JSON Cookie / sso token） | 会话无法保持 | 只依赖 `Set-Cookie` 与后续接口成功判定；不自行解析/构造 legacy Cookie 内容 |
| 旧版登录密码哈希差异（MD5 vs SHA256） | 若客户端自行哈希会失败 | 插件永远把原密码提交给登录接口，不做哈希 |
| Admin 超时或执行器离线导致 `logDetailCat` 慢 | 前端等待 / 请求堆积 | 每操作超时 ≤20s；前端可放弃等待；不做自动无限重试 |
| 大响应（GLUE 源码） | 超帧 / 内存 | 响应体上限 2 MiB；列表剥离 `glueSource`；按需单任务读取 |
| Sidecar 崩溃重启后会话丢失 | 页面操作失败 | UI 显示重启状态；可重新登录；不自动无限重试 |
| 凭据泄露 | 严重安全事件 | AES-GCM + 主密钥 0600；Cookie 仅内存；日志脱敏；响应不含密码；iframe 不接触凭据 |
| 本机与 Admin 的 TLS 自签名证书 | 无法连接 | 首版不提供 insecure_tls，文档说明需使用受信任证书或本机代理；后续评估显式 CA 导入 |
| 打包/签名失败 | 无法发布 | 复用 Kafka 已验证的 `package.sh` + `plugin-release.yml` 流程；CI 中 `MIYO_REQUIRE_SIGNATURE=1` |

---

## 7. 交付验收清单（v0.1.0）

- [ ] `plugins/xxl-job/manifest.json` 校验通过，`kind=ui-sidecar`，权限仅 4 项，无核心修改
- [ ] `.miyo` 包可在 Miyo 插件管理安装、启用、停用、卸载（含 `keepData` 两分支）
- [ ] Sidecar 握手、心跳、崩溃重启、停用门禁均正常工作
- [ ] 实例密码加密落盘、不回显、不进日志；Cookie 只存内存
- [ ] 登录/会话失效/权限不足/超时/断网/响应过大 均有可读错误
- [ ] 支持 legacy / sso-legacy-api / sso-v33 / sso-v35 的只读查询，真实矩阵中至少 5 个版本通过（无法启动真实 Admin 的版本以固件测试并如实标注）
- [ ] 调度总览、任务、执行器、调度日志、执行日志、GLUE 只读、Cron 调试、多实例管理全部可用
- [ ] 文档（安装、配置与安全、排错、已知限制）随插件发布
- [ ] 无任何实际任务调度操作：代码中不存在 `trigger` / `start` / `stop` / `logKill` / `clearLog` / `jobcode/save` 的调用路径
- [ ] 不直连 XXL-JOB 数据库；不包含调度引擎实现
