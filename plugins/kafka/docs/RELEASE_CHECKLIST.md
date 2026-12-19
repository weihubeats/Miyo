# Kafka 插件正式发布检查清单

状态基于 Task 9 与 v0.1.1 本机验收（macOS arm64）；标为「待 CI」的项目必须在 `kafka-v*` tag 首次发布前由 GitHub Actions 原生 runner 完成。

## 1. 功能与稳定性

- [x] 连接配置 CRUD、复制、默认连接、测试连接、连接 / 断开、重连
- [x] Topic 列表 / 详情 / 创建 / 配置修改 / 增加 Partition / 删除
- [x] Producer 发送 JSON / Text / Raw、Headers、Partition、超时与确认
- [x] Consumer 手动 Assign、Earliest / Latest / Offset / 时间范围、暂停 / 继续 / 停止
- [x] Consumer Group 只读列表 / 详情 / 成员 / Offset / LEO / Lag
- [x] Topic 维度消费者列表 / 成员分配 / Committed Offset / LEO / Lag（`topic_consumers`，含空闲历史 Group）
- [x] 消息检索：Partition + Offset 精确定位、最新 / 最早消息、业务 messageId 子串匹配（`topic_message_search`）
- [x] 单条消息在各 Consumer Group 中的提交进度推断：`consumed` / `pending` / `behind` / `unknown`（`message_consumers`）
- [x] Kafka 断连后自动重连并继续消费（代理断开恢复验收）
- [x] 长运行消费任务保持活跃，停止耗时 < 2s
- [x] 900 KB 大消息完整生产 / 消费；超过 Broker 限制与 8 MiB 协议帧被拒绝且不崩溃
- [x] 1000 条消息、32 并发 produce、3 分区消费无丢失 / 重复
- [x] 双连接（PLAINTEXT + SSL）并发消费与连接隔离
- [x] 不可达 Broker、错误 SASL 密码、非法 TLS CA 干净失败并可恢复
- [x] 重复连接不泄漏；断开连接取消其全部 Consumer 任务
- [x] 10 轮连接 / 消费 / 断开浸泡：`connections=0`、`active_tasks=0`、RSS 增长在阈值内
- [x] Consumer 退出路径（完成 / 取消 / 事件通道关闭 / 异常）显式释放
- [x] Task 取消超时后 abort 并等待任务结束
- [x] Sidecar 启动 / 主动停止 / 崩溃重启 / 放弃恢复 / 重启门禁
- [x] 进程组清理无僵尸；Windows Job Object 路径由 `miyo-sidecar` CI 覆盖
- [x] `RUST_LOG=trace` 下 stdout 协议帧不被日志污染
- [x] 插件安装 / 升级 / 回滚 / 卸载清理测试
- [x] 连续两次升级成功，回滚恢复上一版 Sidecar 二进制
- [x] 真实 `.miyo` 包经宿主 `install_impl` 校验安装后，使用包内 Sidecar 完成握手、`health` 与主动停止
- [x] 真实 Miyo dev 桌面应用（WKWebView）加载已安装 Kafka 插件，Sidecar 启动 / 握手成功，退出应用后 Sidecar 回收；`MIYO_DEV_KEEP_DB=1` 重启后插件保留并再次拉起
- [ ] Windows / Linux 原生 runner 的 Sidecar 测试与打包冒烟（待 CI）
- [ ] 真实 Miyo 桌面 UI 中手动点击插件管理页完成安装 / 升级 / 回滚 / 卸载走查（本机无辅助功能自动化权限）

## 2. 安全

- [x] `password` / `client_key` 使用 `miyo-secret` AES-256-GCM 加密落盘
- [x] 连接配置与 Sidecar 数据文件 Unix 权限 0600（打开旧文件时收紧）
- [x] 接口不返回密码 / 私钥明文，仅返回 `has_password` / `has_client_key`
- [x] 错误响应、事件、Sidecar 日志按凭据值脱敏；错误认证日志不含密码
- [x] TLS 证书校验默认开启（`enable.ssl.certificate.verification=true`）
- [x] 查看 / 发送不隐式创建 Topic（`allow.auto.create.topics=false`）
- [x] Consumer 不提交 Offset，不加入业务 Consumer Group；消息检索使用独立调试 Consumer 手动 Assign
- [x] Sidecar 握手 token 经 stdin 下发，不进入 argv
- [x] stdin / stdout 仅承载协议帧；日志写 stderr
- [x] 插件卸载仅删除受管目录内路径，符号链接越界不跟随
- [x] 未支持 `SASL/GSSAPI`，明确返回 `UNSUPPORTED_SASL_MECHANISM`
- [ ] 官方发布私钥 / Secret 配置与签名包验签（待发布流水线）
- [x] `cargo audit` 扫描：Kafka Sidecar 0 漏洞；1 条 `chrono` unmaintained 提示（RUSTSEC-2026-0543，无补丁版本）
- [ ] Miyo 根 workspace 17 项 CVE 公告的供应链修复（主程序依赖，非 Kafka 引入）

## 3. 跨平台与产物

- [x] macOS arm64 本机打包（`com.miyo.kafka-0.1.1-macos-arm64.miyo`，3.84 MB / 3.7 MiB；SHA-256 `0bcf0779dc58c536989886c3f65d2cee38dc8ebc3a4be6c257e09483303b5587`）
- [x] macOS x64 打包工作流已配置（待 CI）
- [x] Linux x64 打包工作流已配置（待 CI）
- [x] Windows x64 打包工作流已配置（待 CI）
- [x] 包内仅 `manifest.json`、`index.html`、`bin/kafka-sidecar(.exe)`，拒绝源码 / `node_modules` / source map
- [x] `package.sh` 按宿主 Rust triple 写入 `platforms` 与 `sidecar.executable`
- [x] 缺少 `MIYO_PLUGIN_SIGNING_SEED` 且 `MIYO_REQUIRE_SIGNATURE=1` 时拒绝打包
- [x] 临时 Ed25519 密钥签名产物具备完整 `files` 清单与 128 位 hex 签名
- [x] 主程序 workspace 依赖树不包含 `rdkafka`；Kafka 仅存在于独立 Sidecar workspace
- [ ] 官方 Secret 的签名包通过 Miyo 官方 keyring 验签并完成安装（待 CI / 发布）

## 4. 文档

- [x] 安装、升级与卸载文档
- [x] 配置、凭据安全、限制文档
- [x] 排错与已知限制文档
- [x] 发布流程、签名、依赖隔离文档
- [x] README 文档入口与 Task 9 测试命令
- [x] 变更记录 `CHANGELOG.md`

## 5. 发布门禁

- [x] `cargo fmt --check`（Kafka Sidecar）
- [x] `cargo clippy --all-targets -- -D warnings`（Kafka Sidecar）
- [x] Kafka Sidecar 全部测试通过（27 项，含真实 Kafka 与 10 轮浸泡）
- [x] 宿主插件命令测试通过（15 项，含真实 `.miyo` 包 Sidecar 握手）
- [x] 宿主 Supervisor e2e 通过（9 项）
- [x] 前端插件测试通过（9 文件 / 66 项）
- [x] Kafka UI `typecheck` / `build` / `check` 通过（v0.1.1，单文件 index.html 364.0 KiB）
- [x] Topic 消费者 / 消息查询 / 消息消费状态：mock host + Chrome CDP 走查（深浅主题、1440/1024/390 宽度，8 张截图，无横向溢出）
- [x] 插件签名工具 `selftest` 通过
- [ ] GitHub Actions 首次 `kafka-plugin-release` 四平台全绿
- [ ] 发布 tag 与 `manifest.version` 一致，`SHA256SUMS.txt` 已生成
- [ ] Release Notes / CHANGELOG 与正式版本一致
