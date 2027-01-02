# Miyo 文档索引

> 在线文档中心：[中文文档中心](https://weihubeats.github.io/Miyo/zh/docs/) · [English docs](https://weihubeats.github.io/Miyo/docs/)。
> 英文索引见 [en/README.md](en/README.md)。
> 事实源说明：`SPEC.md` 为 M0–M16 历史规范（已冻结）；当前架构以 `ARCHITECTURE.md` 为准；版本变化看仓库根 `CHANGELOG.md`。
> 插件版本与最低 Miyo 版本以 `plugins/*/manifest.json` 与 `docs/market/index.json` 为准，不在文档中重复维护。

## 用户指南

- [USER_GUIDE.md](USER_GUIDE.md)：用户指南总入口（中文）
- [guides/](guides/)：按主题拆分的操作指南（快速开始、项目管理、API 调试、环境与认证、自动化测试、集成测试、测试套件、Mock 与实时调试、AI 工作区、Java 调试、插件管理、Kafka、XXL-JOB、备份与同步、故障排查）
- [AGENT.md](AGENT.md)：AI Agent / MCP 集成
- [PLUGINS.md](PLUGINS.md)：插件与工作台总览
- [MIGRATION.md](MIGRATION.md)：从 Apifox / Postman 迁移
- [CLI.md](CLI.md)：`miyo-cli` 无头测试运行器

## 插件文档

- [plugin/MARKETPLACE.md](plugin/MARKETPLACE.md)：插件市场索引、签名与官方条目
- [plugins/kafka/README.md](../plugins/kafka/README.md)：Kafka 调试插件
- [plugins/xxl-job/README.md](../plugins/xxl-job/README.md)：XXL-JOB 管理工作台插件

## 开发者文档

- [ARCHITECTURE.md](ARCHITECTURE.md)：架构总览
- [PLUGIN-SYSTEM.md](PLUGIN-SYSTEM.md)：插件系统
- [plugin/MANIFEST.md](plugin/MANIFEST.md)、[plugin/SDK.md](plugin/SDK.md)、[plugin/LIFECYCLE.md](plugin/LIFECYCLE.md)、[plugin/PERMISSIONS.md](plugin/PERMISSIONS.md)、[plugin/SIDECAR.md](plugin/SIDECAR.md)、[plugin/TESTING.md](plugin/TESTING.md)、[plugin/RELEASE.md](plugin/RELEASE.md)
- [MCP-INTEGRATION.md](MCP-INTEGRATION.md)：MCP 工具注册与权限矩阵
- [JAVA-DEBUG.md](JAVA-DEBUG.md)：Java 方法实时调试架构
- [DEPLOY.md](DEPLOY.md)、[RELEASE.md](RELEASE.md)、[UPDATER.md](UPDATER.md)：构建、发布与更新
- [SMOKE_TEST.md](SMOKE_TEST.md)、[E2E_TESTING.md](E2E_TESTING.md)、[developers/TEST-STRATEGY.md](developers/TEST-STRATEGY.md)：测试
- [DOC_CHECKLIST.md](DOC_CHECKLIST.md)：文档质量检查清单
- [MIRROR_CN.md](MIRROR_CN.md)：国内镜像说明

## 历史归档

`SPEC.md`、`TAURI_MIGRATION.md`、`MILESTONES.md`、`PROGRESS.md`、`docs/arch/`、`docs/plugin/{AUDIT,OPTIMIZATION,ROADMAP}.md`、`docs/xxl-job/{ANALYSIS,IMPLEMENTATION-PLAN}.md` 等历史资料已归档，仅供追溯，不代表当前行为。
