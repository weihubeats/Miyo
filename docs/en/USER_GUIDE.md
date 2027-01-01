# Miyo User Guide

**Language**: [English](USER_GUIDE.md) · [简体中文](../USER_GUIDE.md)

For end users. **No Rust toolchain and no command-line knowledge required** — download the installer and double-click to run.

- Documentation tracks the app release (the app's About page or `frontend/src-tauri/tauri.conf.json` is authoritative; see [CHANGELOG.md](../../CHANGELOG.md) for changes)
- Supported platforms: Windows 10/11, macOS 11+, Linux (common desktop environments)
- Product positioning: a local-first **developer debugging workbench** — API debugging, integration test orchestration, test suites and batch runs, realtime debugging, Mock, AI test automation, Agent / MCP and plugin workbenches

The manual is split into focused topic guides. Pick the guide you need:

## Getting Started

- [Getting Started](../guides/en/getting-started.md): install, first launch, create a project and send your first API request
- [Project Management](../guides/en/project-management.md): projects, teams, endpoint catalogs, project switching and shortcuts

## Core Workbenches

- [API Debugging](../guides/en/api-debugging.md): request editor, response viewer, GraphQL, WebSocket, SSE, code generation and import / export
- [Environments & Authentication](../guides/en/environments-auth.md): environments, variables, base URLs, auth, cookies, proxy and TLS
- [API Automated Testing](../guides/en/api-automated-testing.md): test cases, assertions, extractors, load testing, history and CLI
- [Integration Testing](../guides/en/integration-testing.md): scenario library, workflow editor, step execution, variable extraction, assertions and run history
- [Test Suites](../guides/en/test-suites.md): suite management, batch and parallel execution, retries, pause / resume, crash recovery and reports
- [Mock & Realtime](../guides/en/mock-realtime.md): Mock Server, Mock rules, templates, fault injection, WebSocket and SSE

## AI & Integrations

- [AI Test Workspace](../guides/en/ai-test-workspace.md): AI configuration, sessions, tool calls, approvals, artifacts and failure analysis
- [Agent & MCP](AGENT.md): MCP Server, HTTP control plane, client configuration, security and permissions
- [Java Debug](../guides/en/java-debug.md): Attach, Runtime SDK, method invocation and Java integration steps
- [Plugin Management](../guides/en/plugin-management.md): plugin market, local installation, signatures, permissions, update / rollback and uninstall
- [Kafka Workbench](../guides/en/kafka.md)
- [XXL-JOB Workbench](../guides/en/xxl-job.md)

## Data & Troubleshooting

- [Backup & Sync](../guides/en/backup-sync.md): backup, restore and git team sync
- [Troubleshooting](TROUBLESHOOTING.md): common issues, FAQ and error handling

## More documentation

- [Plugins & Workbenches](PLUGINS.md)
- [Agent Integration](AGENT.md)
- [Migration Guide](MIGRATION.md)
- [CLI Test Runner](CLI.md)
- [Changelog](../../CHANGELOG.md)
