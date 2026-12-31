# Miyo 文档索引

> 英文索引见 [en/README.md](en/README.md)。
> 事实源说明：`SPEC.md` 为 M0–M16 历史规范（已冻结）；Tauri 迁移后的架构以
> `ARCHITECTURE.md` 为准；版本变化看仓库根 `CHANGELOG.md`。

## 面向用户

| 文档 | 说明 |
| --- | --- |
| [USER_GUIDE.md](USER_GUIDE.md) / [en/USER_GUIDE.md](en/USER_GUIDE.md) | 用户手册（17 节：初次启动 / 项目 / API 调试 / 环境 / 自动化测试 / 集成测试 / 测试套件 / Mock / 实时调试 / AI 测试 / Java 调试 / 插件 / Kafka / XXL-JOB / Agent / 备份同步 / FAQ，中英双语） |
| [AGENT.md](AGENT.md) / [en/AGENT.md](en/AGENT.md) | AI Agent 集成（MCP / HTTP 控制面，中英双语） |
| [PLUGINS.md](PLUGINS.md) / [en/PLUGINS.md](en/PLUGINS.md) | 插件与开发者工作台：Java 实时调试 + Kafka + XXL-JOB（含截图与市场说明，中英双语） |
| [JAVA-DEBUG.md](JAVA-DEBUG.md) | Java 方法实时调试 2.0 架构与实测 |
| [../plugins/kafka/README.md](../plugins/kafka/README.md) | Kafka 调试插件说明与文档入口 |
| [../plugins/xxl-job/README.md](../plugins/xxl-job/README.md) | XXL-JOB 管理工作台插件说明与文档入口 |
| [plugin/MARKETPLACE.md](plugin/MARKETPLACE.md) | 插件市场索引规范、签名与官方条目 |
| [MIGRATION.md](MIGRATION.md) / [en/MIGRATION.md](en/MIGRATION.md) | Apifox / Postman 迁移（中英双语） |
| [../CHANGELOG.md](../CHANGELOG.md) | 版本变化速览 |

## 面向开发者 / 运维

| 文档 | 说明 |
| --- | --- |
| [ARCHITECTURE.md](ARCHITECTURE.md) / [en/ARCHITECTURE.md](en/ARCHITECTURE.md) | 架构总览（Tauri 2 + Vue 3，含架构图，中英双语） |
| [PLUGIN-SYSTEM.md](PLUGIN-SYSTEM.md) | 插件系统（Core + Plugin 架构：Manifest / SDK / 权限 / 沙箱 / 开发指南） |
| [SPEC.md](SPEC.md) | 历史开发规范（已冻结，仅追溯用） |
| [TAURI_MIGRATION.md](TAURI_MIGRATION.md) | Dioxus → Tauri 迁移记录 |
| [DEPLOY.md](DEPLOY.md) | 打包部署 |
| [RELEASE.md](RELEASE.md) | 版本升级与发版流程 |
| [UPDATER.md](UPDATER.md) | 自动更新说明 |
| [SMOKE_TEST.md](SMOKE_TEST.md) | 手动验收清单（基础链路 / Mock / 测试 / 套件 / AI 测试 / 插件） |
| [NAVIGATION.md](NAVIGATION.md) | 顶栏工作台切换器与导航规范 |
| [PLUGIN-SYSTEM.md](PLUGIN-SYSTEM.md) | 插件系统（Core + Plugin 架构：Manifest / SDK / 权限 / 沙箱 / 开发指南） |
| [SCENARIO-FOLDERS.md](SCENARIO-FOLDERS.md) | 集成测试场景目录（多级文件夹 / 批量操作 / 删除策略 / 备份同步） |
| [TEST-SUITES.md](TEST-SUITES.md) | 测试套件与批量执行（执行策略 / 暂停恢复 / 崩溃恢复 / 报告重跑） |
| [TEST-HISTORY.md](TEST-HISTORY.md) | 执行历史 / 批次报告 / 两次对比 / 失败分类 / 导出 |
| [ECOM-DEMO.md](ECOM-DEMO.md) | 电商业务 Demo（Demo API / seed / 套件 / 变量传递） |
| [MIRROR_CN.md](MIRROR_CN.md) | 国内镜像说明 |
| [MILESTONES.md](MILESTONES.md) / [PROGRESS.md](PROGRESS.md) | 里程碑总览 / 开发进度记录 |
| [DOC_CHECKLIST.md](DOC_CHECKLIST.md) | 文档质量检查清单（版本 / 功能一致性 / 中英对应 / 链接 / 截图 / 许可） |

## 官网

- `website/index.html`（English，默认）/ `website/zh/index.html`（中文）：
  静态落地页，随仓库版本同步更新；通过 GitHub Pages 自动部署。
  旧地址 `/en/` 会跳转到英文首页。
