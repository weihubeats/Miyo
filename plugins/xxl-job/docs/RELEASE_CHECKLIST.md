# 发布检查清单

本清单对应 XXL-JOB 插件 `0.0.1`。`[x]` 表示本机已实际执行并留有结果；`[ ]` 表示需要在发布环境或维护者侧完成。发版前不要跳过任何必需项。

## 版本与文档

- [x] `manifest.json` / `ui/package.json` / `ui/package-lock.json` / `sidecar/Cargo.toml` / `sidecar/Cargo.lock` 版本均为 `0.0.1`
- [x] `CHANGELOG.md` 包含 `0.0.1` 变更，并覆盖安全、稳定性、测试与发布
- [x] `README.md` 与 `docs/INSTALLATION.md` 已更新到 `0.0.1`，文档索引链接有效
- [x] 已提供 `docs/CONFIGURATION.md`、`docs/SECURITY.md`、`docs/API-COMPATIBILITY.md`、`docs/TROUBLESHOOTING.md`、`docs/RELEASE.md`
- [x] `.github/plugin-release.json` 已登记 `xxl-job`（`tag_prefix: xxl-job-v`，打包脚本、sidecar bin、文档目录）
- [x] `.github/workflows/ci.yml` 新增三平台 `xxl-job-plugin` job
- [ ] `docs/market/index.json` 正式市场条目需在首次 Release 发布后按 Release 产物地址更新并重签（当前未改，避免伪造下载地址）

## 本地门禁

- [x] `cargo fmt --manifest-path plugins/xxl-job/sidecar/Cargo.toml -- --check`
- [x] `cargo clippy --manifest-path plugins/xxl-job/sidecar/Cargo.toml --all-targets -- -D warnings`
- [x] `cargo test --manifest-path plugins/xxl-job/sidecar/Cargo.toml -- --test-threads=1`（17 个单测 + 协议 / Mock 适配测试）
- [x] `cd plugins/xxl-job/ui && npm run typecheck`
- [x] `cd plugins/xxl-job/ui && npm test`（16 个 Node 逻辑测试 + 8 个 Vitest 组件测试）
- [x] `cd plugins/xxl-job/ui && npm run check`
- [x] `cd plugins/xxl-job/ui && npm run build`
- [x] 未设置签名种子本地打包成功：`bash plugins/xxl-job/scripts/package.sh --skip-build`，产物 `com.miyo.xxl-job-0.0.1-macos-arm64.miyo`（3.0M，含内置字体）
- [x] 本地 `SHA256SUMS.txt` 已生成：`08778626d39236e515396e53689132edf49542e667d2fcf4eb0f10ca7d35e513  com.miyo.xxl-job-0.0.1-macos-arm64.miyo`

## 测试矩阵

- [x] Rust 单元测试（实例加密 / 校验、Cron、Diff、日志分段、协议、并发与关闭中止）
- [x] Sidecar 协议测试（握手、请求 ID、错误信封、并发上限、stdin 关闭取消在途请求）
- [x] API Mock 测试（多认证模式、版本 Profile、错误分类、空数据、超时、大响应）
- [x] Admin 版本兼容测试（Legacy / V33 / V35 Mock 与现代码路径）
- [x] 前端逻辑单测与组件 / 交互测试（Cron、Diff、ConfirmDialog、ManualTriggerDrawer、CronDebugView）
- [x] UI 宿主模拟全流程（Dashboard、任务、执行器、日志、GLUE、Cron）：`run.mjs`、`tasks-run.mjs`、`executors-run.mjs`、`logs-run.mjs`、`glue-cron-run.mjs` 全部 `errors: []`
- [x] 深浅主题与窄窗口检查：Dashboard 深色 / 420px、任务编辑深色 / 420px、执行器深色 / 820px、日志详情深色 / 420px
- [x] 生产实例标识与高风险确认检查：`29-production-start-confirm.png`、任务编辑生产警示条与 GLUE / 日志生产提示
- [x] 真实 Admin 集成验收（2.4.2 / 3.3.0 / 3.5.0）：
  - [x] `real_admin_optional`（登录 / 会话 / 基础探测）
  - [x] `real_job_crud`（任务查询 / 增改 / 启停 / 触发）
  - [x] `real_executor_management`（执行器查询 / 注册节点 / 关联任务）
  - [x] `real_log_workbench`（真实日志分页 / 执行详情 / 终止；MySQL 容器仅用于测试造数）
  - [x] `real_glue_workbench`（HTML 历史解析 / 保存 / 回滚）
  - [x] `real_cron_debug`（Admin `nextTriggerTime` 校验与版本差异）
- [x] 插件生命周期与安装 / 升级 / 回滚验收（Miyo 宿主级）：
  - [x] `commands::plugins::tests` 19 项通过（安装、启用、停用、卸载、更新、回滚、失败恢复、数据保留）
  - [x] `xxl_job_real_package_sidecar_handshakes_and_reports_health`：真实 `.miyo` 安装 → 启动 Sidecar → 握手 → `health` / `admin.list` / `admin.save`（生产标记 + 密码不泄漏）→ 停止
  - [x] `xxl_job_sidecar_package_update_and_rollback_replace_binary`：0.0.1 → 0.8.1 → 0.8.2 升级与回滚，Sidecar 二进制同步替换
- [ ] Windows / Linux 原生 runner 的 CI 实际运行（本机为 macOS arm64；本地等价命令已通过，等待远端矩阵）

## 安全核查

- [x] 密码 AES-256-GCM 加密落盘，响应不含 `secrets_enc` 或明文
- [x] Cookie 仅在 Sidecar 内存中，多实例独立 Jar，不落盘、不返回前端
- [x] TLS 默认校验；关闭校验有界面提示；CA 只作附加根证书
- [x] Admin 地址拒绝 userinfo / query / fragment / 反斜杠 / `.` / `..`，只允许 http/https，拼接校验 origin
- [x] 重定向禁用；响应体 2 MiB / 日志 32 MiB / 日志分段 512 KiB 上限
- [x] 日志无请求体、密码、Cookie；网络错误摘要去控制字符并截断
- [x] 生产实例标记贯穿实例存储、复制、界面与危险操作确认
- [x] 危险操作确认覆盖：启停、删除任务 / 执行器、GLUE 保存 / 回滚、手动触发、终止执行、停止调度、未保存离开
- [x] 未引入核心依赖；未修改 Miyo 主程序业务、Kafka 插件或 Java 调试插件

## 发布与签名

- [ ] 配置 `MIYO_PLUGIN_SIGNING_SEED` 并设置 `MIYO_REQUIRE_SIGNATURE=1` 执行官方签名打包
- [ ] 推送版本提交并等待 CI 三平台全部通过
- [ ] 创建并推送 tag `xxl-job-v0.0.1`
- [ ] `Plugin Release` 四平台产物齐全（macos-arm64 / macos-x64 / linux-x64 / windows-x64）
- [ ] Release `SHA256SUMS.txt` 已生成并核对；GitHub `latest` 仍指向 Miyo 主程序
- [ ] 在 Miyo 中完成真实安装包启用与界面冒烟（宿主级测试已覆盖，UI 宿主模拟已覆盖）
- [ ] 首次发布后更新市场索引（如需要）

## 已知非阻塞限制

- GLUE 历史版本最多 30 条，无操作人；2.4.x 无历史时间。
- 本地 Cron 不支持 `L/W/#` 扩展；Admin 不返回服务器时区名称；3.3.0 与 2.4.2 / 3.5.0 对 `0 0 2 L * ?` 的结果不同。
- GLUE 自动格式化不提供。
- 3.3 / 3.4 日志分页必须指定任务。
- 生产标记只做提示与确认，不是 Admin 权限隔离。
