# Miyo

[![Release](https://img.shields.io/github/v/release/weihubeats/Miyo?include_prereleases&sort=semver)](https://github.com/weihubeats/Miyo/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/weihubeats/Miyo/ci.yml?branch=main)](https://github.com/weihubeats/Miyo/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-lightgrey)](https://github.com/weihubeats/Miyo/releases)

> Miyo 是一个本地优先的**开发者综合调试工作台**——从 API 调试、自动化测试到业务流程编排与跨系统调试。无需账号，Apache-2.0 开源。

**下载**：[Releases](https://github.com/weihubeats/Miyo/releases) · **官网**：[weihubeats.github.io/Miyo](https://weihubeats.github.io/Miyo/zh/) · **文档**：[中文文档中心](https://weihubeats.github.io/Miyo/zh/docs/) · **语言**：[English](README.md) · 简体中文

## 核心价值

- **本地优先** — 核心调试、测试与 Mock 在本机运行；项目数据保存在本地 SQLite 数据库，敏感值使用 AES-256-GCM 加密。
- **一条连续工作流** — 请求、环境、测试用例、业务流程、测试套件与运行分析在一个工作台内完成。
- **跨系统调试** — 内置 Java 实时调试，并通过 Kafka 与 XXL-JOB 插件工作台扩展到消息与调度系统。
- **无需账号、开源** — 安装后即可使用，不要求注册登录；项目使用 Apache-2.0 许可。

## 核心工作流

```text
API 调试
    ↓
环境变量与请求管理
    ↓
测试用例与断言
    ↓
多接口业务流程编排
    ↓
测试套件与批量执行
    ↓
失败分析 / CI / AI 辅助
```

## 关键能力

- **API 调试** — HTTP、GraphQL、gRPC、WebSocket 与 SSE；支持环境、变量、认证与 cURL 导入。
- **自动化测试** — 接口测试用例、断言、变量提取、压测与执行历史。
- **业务流程测试** — 场景工作流编辑器、集成测试运行、测试套件与批量执行及报告。
- **Mock 与实时调试** — 本地 Mock Server（规则与故障注入）以及 WebSocket / SSE 调试。
- **AI 开发者工作流** — AI 自动化测试工作区（Beta）、Agent 控制面与 MCP Server 集成。
- **跨系统调试** — 内置 Java 实时调试，以及 Kafka 与 XXL-JOB 插件。

## 当前截图

截图来自当前界面，使用示例数据。

![Miyo 工作区首页](docs/imags/home.webp)

![API 调试工作区](docs/imags/api-home.webp)

![集成测试场景编辑器](docs/imags/integration.webp)

![AI 自动化测试工作区](docs/imags/ai-test.webp)

## 下载

从 [GitHub Releases](https://github.com/weihubeats/Miyo/releases/latest) 下载适用于 Windows、macOS 或 Linux 的最新安装包。应用内支持检查更新。

- Windows：x64 NSIS 安装包
- macOS：aarch64 / x64 dmg
- Linux：`.deb` / `.rpm` / `.AppImage`

## 插件生态

- **Java 调试** 是 Miyo **内置工作台**，随应用提供，无需单独安装。
- **Kafka** 与 **XXL-JOB** 是**独立 `ui-sidecar` 插件**，通过官方签名插件市场与 GitHub Releases 分发。可在插件市场安装，或通过「插件 → 安装本地插件」选择对应平台的 `.miyo` 包安装。

插件版位、最低 Miyo 版本、支持平台、权限与 Release 链接均根据插件 manifest 与市场索引在[插件中心](https://weihubeats.github.io/Miyo/plugins/)实时生成。

## 当前状态

- AI 自动化测试工作区处于 **Beta** 阶段，仍在演进。
- 团队同步当前仅支持 **git 远端**；S3 / 数据库远端为规划中，尚未实现。
- Java 调试是内置工作台；Kafka 与 XXL-JOB 是独立发布的插件。

## 文档

- [中文文档中心](https://weihubeats.github.io/Miyo/zh/docs/)
- [Documentation Center](https://weihubeats.github.io/Miyo/docs/)（English）
- [用户指南](https://weihubeats.github.io/Miyo/docs/user-guide/)
- [Agent / MCP 指南](https://weihubeats.github.io/Miyo/docs/agent/)
- [CLI 测试运行器](https://weihubeats.github.io/Miyo/docs/cli/)
- [插件中心](https://weihubeats.github.io/Miyo/plugins/)
- [更新日志](CHANGELOG.md) · [文档索引](docs/README.md)

## 从源码构建

环境要求：Rust ≥ 1.85，以及用于前端的 Node.js / npm。

```bash
# 开发模式（HMR + 调试）
npm --prefix frontend install
npm --prefix frontend run tauri dev

# 发布构建
scripts/package-tauri.sh
```

详细说明见 [docs/DEPLOY.md](docs/DEPLOY.md)，国内镜像见 [docs/MIRROR_CN.md](docs/MIRROR_CN.md)。

## 贡献

欢迎提交 Issue 与 Pull Request。修改行为或文档前请阅读 [AGENTS.md](AGENTS.md)、[docs/DOC_CHECKLIST.md](docs/DOC_CHECKLIST.md) 以及[架构总览](https://weihubeats.github.io/Miyo/docs/developers/architecture/)。

## 许可

基于 [Apache License 2.0](LICENSE) 发布。根目录 `LICENSE` 文件为准。
