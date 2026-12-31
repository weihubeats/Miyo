# XXL-JOB 管理工作台（`com.miyo.xxl-job`）

Miyo 的 `ui-sidecar` 插件。当前版本 **0.0.1**。所有业务数据只通过 XXL-JOB Admin HTTP API 获取，不直接连接或查询 XXL-JOB 数据库；执行器在线状态只来自 Admin 注册信息，不探测执行器地址。

**文档入口**：[安装与升级](docs/INSTALLATION.md) · [配置说明](docs/CONFIGURATION.md) · [安全说明](docs/SECURITY.md) · [排错指南](docs/TROUBLESHOOTING.md) · [API 兼容性](docs/API-COMPATIBILITY.md) · [发布流程](docs/RELEASE.md) · [发布检查清单](docs/RELEASE_CHECKLIST.md) · [变更记录](CHANGELOG.md)。

## 当前能力

- **Admin 实例管理**：多实例新增 / 编辑 / 删除 / 复制 / 设为默认 / 测试连接；生产实例标记；密码 AES-256-GCM 加密落盘；Cookie 仅保存在 Sidecar 内存中。
- **认证适配**：旧版 `/login`（`XXL_JOB_LOGIN_IDENTITY`）与 3.2+ xxl-sso `/auth/doLogin`（`xxl_job_login_token`），按版本提示或运行时探测自动回退；会话过期会更新界面状态。
- **调度总览**：基于 Admin 分页 / 日志接口的任务、执行器与日志统计、趋势图、失败排行与最近记录；无法稳定获得的指标显式标注不可用。
- **任务管理**：任务分页、筛选、创建 / 编辑 / 启停 / 删除，手动触发（地址与参数），查看执行日志；Cron 编辑同时使用本地解析与 Admin `nextTriggerTime` 交叉校验。
- **GLUE 开发工作台**：GLUE 任务查询与类型筛选；CodeMirror 6 Java / JavaScript / Python 高亮编辑器（行号、缩进、折叠、搜索）；保存前 diff 预览；历史版本解析、版本对比与回滚；未保存离开拦截。
- **Cron 调试**：独立页面，支持 Quartz 6/7 段校验、常用模板、Admin 权威结果、本地连续执行时间、IANA 时区、DST 处理与错误定位。
- **执行器管理**：服务端分页、AppName / 名称搜索、详情工作台、自动注册节点与手动配置地址区分、关联任务检查、新建 / 编辑 / 复制 / 删除。
- **调度日志 / 执行日志**：分页筛选、失败快速筛选、独立日志详情工作区、分段读取、运行中手动跟踪、取消请求、搜索 / 高亮 / 复制 / 下载；区分终止本次执行、停止调度与重新触发。
- **界面与交互**：中 / 英文界面、深 / 浅主题、窄窗口适配、加载 / 空数据 / 错误状态、危险操作确认与生产实例警示。

## 支持环境

- 插件形态：`ui-sidecar`；Sidecar 协议 `1`；最低 Miyo 版本 `0.0.86`。
- 支持的产物平台：`macos-arm64`、`macos-x64`、`linux-x64`、`windows-x64`。
- 真实 Admin 验收版本：`2.4.2`、`3.3.0`、`3.5.0`（同时按运行时行为适配 2.3.x–3.5.x 的差异）。

## 安装

下载对应平台的 `.miyo` 包与 `SHA256SUMS.txt`，校验后在 Miyo 插件管理中安装。详细步骤、升级、回滚与卸载见 [安装文档](docs/INSTALLATION.md)。

## 数据与安全边界

- 密码由 `miyo-secret` 加密；配置接口只返回 `has_password`，不返回明文。
- Cookie 只在 Sidecar 内存的 reqwest Cookie Jar 中，每个 Admin 实例独立隔离，进程退出即释放。
- TLS 证书校验默认开启；关闭需用户显式选择。Admin 地址仅允许 `http` / `https`，拒绝 userinfo、query、fragment、路径穿越与跨 origin 拼接。
- GLUE 历史版本来自 Admin `/jobcode` HTML 页面解析；回滚通过 `/jobcode/save` 重存历史源码并生成新版本。页面不提供操作人，2.4.x 不提供历史时间，界面与文档均明确披露。
- 插件不申请 `std.network` / database 等权限；网络访问只发生在 Sidecar 进程。Sidecar 单次最多处理 32 个并发请求，宿主关闭 stdin 时会取消在途请求并退出。
- 高风险操作（生产实例启停 / 保存 / 触发 / 删除、GLUE 保存与回滚、日志终止 / 重触发）均要求确认或明确展示生产警示。详见 [安全说明](docs/SECURITY.md)。

## 开发与验证

```bash
# Sidecar：格式、lint、单测 / Mock / 协议测试（真实 Admin 测试默认忽略）
cargo fmt --manifest-path plugins/xxl-job/sidecar/Cargo.toml -- --check
cargo clippy --manifest-path plugins/xxl-job/sidecar/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path plugins/xxl-job/sidecar/Cargo.toml -- --test-threads=1

# 前端：类型检查、逻辑单测、组件 / 交互测试、产物检查与构建
cd plugins/xxl-job/ui
npm ci
npm run typecheck
npm test
npm run build
npm run check

# 打包（未签名；官方发布设置 MIYO_PLUGIN_SIGNING_SEED 与 MIYO_REQUIRE_SIGNATURE=1）
bash plugins/xxl-job/scripts/package.sh
```

真实 Admin 验收（按目标 Admin 版本分别运行，环境变量见 [发布检查清单](docs/RELEASE_CHECKLIST.md)）：

```bash
MIYO_XXL_JOB_TEST_ADMIN_URL='http://127.0.0.1:18080/xxl-job-admin' \
MIYO_XXL_JOB_TEST_ADMIN_USER=admin \
MIYO_XXL_JOB_TEST_ADMIN_PASSWORD=123456 \
cargo test --manifest-path plugins/xxl-job/sidecar/Cargo.toml \
  --test real_glue_workbench -- --ignored --nocapture
```

## 已知限制

- GLUE 历史来自 Admin HTML 页面，最多保留 30 条，页面不提供操作人；2.4.x 的历史条目没有保存时间。回滚会新增记录。
- 本地 Cron 引擎不支持 Quartz 的 `L/W/#` 等扩展语法，这些表达式以 Admin 结果为准；Admin 不返回服务器时区名称。实测 3.3.0 的 `L` 结果与 2.4.2 / 3.5.0 不同，不能在前端硬编码版本规则。
- GLUE 自动格式化暂不提供，避免破坏代码语义。
- 3.3 / 3.4 的日志分页必须指定任务；界面会明确提示并按任务筛选。
- 2.4.x 页面不包含 GLUE 历史时间；更多版本差异见 [API 兼容性](docs/API-COMPATIBILITY.md)。
- Windows / Linux 原生 runner 的构建与冒烟由 CI 覆盖；本机当前验收以 macOS arm64 为主，未完成项见 [发布检查清单](docs/RELEASE_CHECKLIST.md)。

## 许可

Apache-2.0（见仓库根 `LICENSE`）。
