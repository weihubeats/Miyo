# Miyo 用户指南

**语言 / Language**：[简体中文](USER_GUIDE.md) · [English](en/USER_GUIDE.md)

面向最终用户。**不需要安装 Rust、不需要任何命令行知识**，下载安装包后双击即可使用。

- 文档随应用版本同步更新（当前版本以应用「关于」页或 `frontend/src-tauri/tauri.conf.json` 为准；版本变化见 [CHANGELOG.md](../CHANGELOG.md)）
- 支持平台：Windows 10/11、macOS 11+、Linux（常用桌面环境）
- 产品定位：本地优先的**开发者综合调试工具**——API 调试、集成测试与业务流程编排、测试套件与批量执行、实时调试、Mock、AI 自动化测试、Agent / MCP 与插件工作台

本手册已拆分为独立专题指南，请按任务选择：

## 快速开始

- [快速开始](guides/getting-started.md)：安装、首次启动、创建项目与第一个 API 请求
- [项目管理](guides/project-management.md)：项目、团队、接口目录、项目切换与快捷键

## 核心工作台

- [API 调试](guides/api-debugging.md)：请求编辑、响应查看、GraphQL、WebSocket、SSE、代码生成与导入导出
- [环境与认证](guides/environments-auth.md)：环境、变量、Base URL、认证、Cookie、代理与 TLS
- [API 自动化测试](guides/api-automated-testing.md)：测试用例、断言、提取、压测、历史与 CLI
- [集成测试](guides/integration-testing.md)：场景库、工作流编辑器、步骤执行、变量提取、断言与运行历史
- [测试套件](guides/test-suites.md)：套件管理、批量与并行执行、重试、暂停恢复、崩溃恢复与报告
- [Mock 与实时调试](guides/mock-realtime.md)：Mock Server、Mock 规则、模板、故障注入、WebSocket 与 SSE

## AI 与集成

- [AI 自动化测试工作区](guides/ai-test-workspace.md)：AI 配置、会话、工具调用、审批、产物与失败分析
- [Agent 与 MCP](AGENT.md)：MCP Server、HTTP 控制面、客户端配置、安全与权限
- [Java 调试](guides/java-debug.md)：Attach、Runtime SDK、方法调用与 Java 集成步骤
- [插件管理](guides/plugin-management.md)：插件市场、本地安装、签名、权限、更新回滚与卸载
- [Kafka 工作台](guides/kafka.md)
- [XXL-JOB 工作台](guides/xxl-job.md)

## 数据与排障

- [备份与同步](guides/backup-sync.md)：备份恢复与 git 团队同步
- [故障排查](TROUBLESHOOTING.md)：常见问题、FAQ 与错误处理

## 更多文档

- [插件与工作台](PLUGINS.md)
- [Agent 集成](AGENT.md)
- [迁移手册](MIGRATION.md)
- [CLI 测试运行器](CLI.md)
- [更新日志](../CHANGELOG.md)
