# 配置说明

XXL-JOB 插件没有独立的配置文件，所有配置都在 Miyo 插件界面内完成，并由 Sidecar 写入插件数据目录。本文列出可配置项、持久化位置、限制和校验规则。

## Admin 实例字段

| 字段 | 必填 | 默认值 | 说明与校验 |
|---|---|---|---|
| 实例名称 | 是 | — | 最长 64 字符；仅作展示，不影响请求。 |
| Admin 地址 | 是 | — | `http` 或 `https`；保留自定义 Context Path（如 `/custom/xxl-job`），去掉末尾 `/`。不允许用户名 / 密码、查询参数、片段、反斜杠、空白、`.` / `..` 路径段；拼接固定接口时校验不得越出原 origin。 |
| 用户名 | 是 | — | 1–128 字符。 |
| 密码 | 新增必填 | — | 由 `miyo-secret` 以 AES-256-GCM 加密保存；界面与响应只返回 `has_password`。编辑时留空表示保留旧密码；不能通过配置接口读取明文。 |
| XXL-JOB 版本 | 否 | `auto` | `auto` 或 `2.3`–`3.5`。`auto` 时登录先尝试 xxl-sso 再回退旧版登录，并在可用时探测登录 Cookie 名。显式版本仍保留运行时回退。 |
| 请求超时 | 否 | 15000 ms | 允许 1000–15000 ms。作用于连接与单次 HTTP 请求；响应体读取同样受客户端超时控制。 |
| HTTPS 校验证书 | 否 | 开启 | 关闭后客户端接受无效证书，界面会给出风险提示；仅用于自签名开发环境。 |
| 自定义 CA | 否 | 空 | PEM 文本，最大 64 KiB，必须包含 `BEGIN CERTIFICATE`；作为额外根证书加入，不替代系统信任库。 |
| 默认实例 | 否 | 第一个实例 | 用于界面启动时自动选中；同一时刻只有一个默认实例。 |
| 生产实例 | 否 | 关闭 | 纯安全标记，不改变 Admin API 行为。开启后界面持续显示生产标识，并在启停任务、保存 GLUE、回滚、触发、删除执行器 / 任务、终止日志等高风险操作上展示生产警示或额外确认。复制实例会继承该标记；改名或切换标记不会使现有会话失效。 |

### 校验失败时

- 地址或字段不合法时，保存请求被 Sidecar 拒绝并返回可读错误，原配置不被修改。
- 重复实例名不禁止（不同 Admin 可能同名环境），删除、编辑一律使用不可见的 `instance_id`，不使用名称定位。

## 持久化位置

| 内容 | 位置 | 说明 |
|---|---|---|
| 实例配置（非敏感字段 + 密文） | `{MIYO_PLUGIN_DATA_DIR}/admins.json` | 原子写；Unix 下权限 0600；密码字段为 `secrets_enc` 密文，`has_password` 仅为提示。 |
| 主密钥 | `{Miyo 数据目录}/master.key` | 与 Miyo 宿主共享，由 `miyo-secret` 管理（兼容 `MIYO_DATA_DIR` 覆盖）。`master.key` 丢失后旧密文无法解密，用户需要重新输入各实例密码。 |
| 插件 KV 存储 | `{MIYO_PLUGIN_DATA_DIR}/plugin-store.json` | 通过 `storage.get/set/delete/keys` 访问；键必须以 `xxl.` 开头，单键值 ≤ 1 MiB，总计 ≤ 4 MiB，最多 512 键；原子写，Unix 0600。 |
| 界面设置 | KV 键 `xxl.ui.settings` | `autoRefreshSec`（`0` 关闭，否则 `15/30/60` 秒）与 `locale`（`auto/zh/en`）；非法值回退默认。 |
| 登录 Cookie | 仅 Sidecar 内存 | 不落盘。每个 Admin 实例独立 Cookie Jar，退出 Sidecar / 重启 Miyo 后需重新登录。 |
| Sidecar 运行时数据 | Sidecar 内存 | 当前会话、当前连接、GLUE 历史缓存（页面级）不持久化；插件卸载 / 停用即释放。 |

> 修改配置文件不是受支持的操作。若文件损坏，Sidecar 会报告读取错误并拒绝覆盖，需先备份并从界面重新创建实例。

## 请求与数据上限

| 项 | 上限 | 说明 |
|---|---|---|
| Sidecar 并发请求 | 32 | 超过后立即返回「Sidecar 并发请求过多，请稍后重试」。宿主关闭 stdin 时取消在途请求并退出。 |
| 常规 Admin 响应体 | 2 MiB | 流式读取，边读边限制；超限返回 `api_incompatible` 错误而不是截断 JSON。 |
| 日志响应体 | 32 MiB | 仅限日志查询接口。 |
| 单段日志读取 | 512 KiB | 更长的日志由界面提示截断，并使用「加载更多日志」分段读取，不一次性拉取全部历史日志。 |
| 插件 KV 单键 / 总量 | 1 MiB / 4 MiB | 见上表。 |
| GLUE 历史版本 | 30 条 | 解析 Admin `/jobcode` 页面；页面本身只保留最近 30 条，插件不会伪造更早版本。 |
| 列表分页 | 页面大小 10 / 20 / 50 / 100（界面选择，默认 20） | 任务、执行器与日志均按页读取；需要全量时由界面逐页加载，不一次性拉取全部历史日志。 |
| Cron 本地连续结果 | 默认展示未来 5–10 次（按页面选择） | 仅作为 Admin `nextTriggerTime` 的交叉校验，最终以 Admin 返回为准。 |

## 生产环境使用建议

1. 给生产实例勾选「生产实例」，名称中继续保留 `[生产]` 等可读前缀；
2. 生产与测试使用不同的 Admin 账号，减少误操作面；
3. 仅在可信内网使用 `http`；跨网络强制 `https` 并保持校验证书开启；
4. 生产环境不要关闭证书校验，不要共享 `master.key` 与实例配置文件；
5. 执行 GLUE 回滚、终止任务、停止调度前先确认目标环境与任务，生产实例下界面会二次提示；
6. 不把插件数据目录（尤其 `admins.json` 与宿主 `master.key`）提交到版本库。

## 环境变量

| 变量 | 使用方 | 作用 |
|---|---|---|
| `MIYO_PLUGIN_DATA_DIR` | 宿主 → Sidecar | 插件私有数据目录，宿主启用插件时注入；缺失时开发模式回退到临时目录。 |
| `MIYO_DATA_DIR` | `miyo-secret` | 覆盖 Miyo 主数据目录（从而决定 `master.key` 位置）。 |
| `MIYO_XXL_JOB_SIDECAR_TEST_MODE` | 测试 / 集成 | 为 `1` 时启用内置 Mock Admin，仅用于协议与界面测试，不会访问真实 Admin。 |
| `MIYO_XXL_JOB_TEST_ADMIN_URL` / `_USER` / `_PASSWORD` | 真实 Admin 测试（`#[ignore]`） | 指向真实 Admin 实例；详见 [发布检查清单](RELEASE_CHECKLIST.md)。 |

普通用户无需配置环境变量。若需修改 `MIYO_DATA_DIR`，应与 Miyo 宿主保持一致，否则 `master.key` 路径变化会导致已有密文无法解密。

## Sidecar 协议与宿主集成

- 协议版本 `1`，入口为 `bin/xxl-job-sidecar`（Windows 为 `bin/xxl-job-sidecar.exe`），宿主通过 stdin/stdout JSONL 帧通信，stderr 仅用于诊断；
- 握手返回 `protocol_version`、`plugin_version`、`permissions` 等字段；宿主以 `on-crash` 策略重启，1 小时最多 5 次；
- 申请的权限仅 `std.storage`、`std.events`、`runtime.process.start`、`runtime.process.stop`。**不申请** `std.network`、数据库或任意文件访问权限；Admin HTTP 由 Sidecar 进程本身发起；
- 备份 / 迁移：复制 `{MIYO_PLUGIN_DATA_DIR}` 与宿主 `master.key` 即可保留实例配置；只复制 `admins.json` 会导致密码无法解密。
