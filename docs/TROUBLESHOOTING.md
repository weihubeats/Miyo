# Miyo 排障

本页汇总常见问题入口；更完整的功能说明见用户手册与插件文档。

## 安装与启动

- macOS 提示「已损坏，无法打开」：这是 Gatekeeper 对未公证应用的拦截。执行 `xattr -cr /Applications/Miyo.app` 后右键 → 打开。
- Windows SmartScreen 警告：选择「更多信息 → 仍要运行」。安装包暂无代码签名证书。
- 环境变量显示乱码：数据目录的 `master.key` 丢失导致无法解密，可使用备份 JSON 恢复。
- dev 构建看不到正式版数据：dev 使用隔离的 `Miyo-dev` 数据目录，可用备份 JSON 在两侧互导。

## Agent / MCP

- MCP 报 `spawn ENOENT`：`miyo-mcp` 二进制不在 PATH。安装包内自带该二进制，请在客户端配置中使用包内绝对路径（macOS 为 `/Applications/Miyo.app/Contents/MacOS/miyo-mcp`）。

## 插件

- Kafka 插件连接与消费排障：[plugins/kafka/docs/TROUBLESHOOTING.md](../plugins/kafka/docs/TROUBLESHOOTING.md)
- XXL-JOB 插件排障：[plugins/xxl-job/docs/TROUBLESHOOTING.md](../plugins/xxl-job/docs/TROUBLESHOOTING.md)

## 反馈问题

应用顶栏的「反馈」按钮可以生成本机诊断报告，将报告附到 GitHub Issues 即可。


## 常见问题（FAQ）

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
