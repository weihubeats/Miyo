# Miyo

[![Release](https://img.shields.io/github/v/release/weihubeats/Miyo?include_prereleases&sort=semver)](https://github.com/weihubeats/Miyo/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/weihubeats/Miyo/ci.yml?branch=main)](https://github.com/weihubeats/Miyo/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-lightgrey)](https://github.com/weihubeats/Miyo/releases)

> Miyo is a local-first **developer debugging workbench** — from API debugging and automated testing to business-flow orchestration and cross-system debugging. No account required. Apache-2.0.

**Download**: [Releases](https://github.com/weihubeats/Miyo/releases) · **Website**: [weihubeats.github.io/Miyo](https://weihubeats.github.io/Miyo/) · **Docs**: [/docs/](https://weihubeats.github.io/Miyo/docs/) · **Language**: English · [简体中文](README.zh-CN.md)

## Core value

- **Local-first** — core debugging, testing and Mock run locally; project data lives in a local SQLite database, with sensitive values encrypted using AES-256-GCM.
- **One continuous workflow** — requests, environments, test cases, business flows, suites and run analysis live in one workbench.
- **Cross-system debugging** — built-in Java live debugging plus Kafka and XXL-JOB plugin workbenches extend Miyo beyond HTTP.
- **No account, open source** — install and start working without sign-up; the project is licensed under Apache-2.0.

## Core workflow

```text
API debugging
    ↓
Environments and request management
    ↓
Test cases and assertions
    ↓
Multi-endpoint business-flow orchestration
    ↓
Test suites and batch runs
    ↓
Failure analysis / CI / AI assistance
```

## Key capabilities

- **API debugging** — HTTP, GraphQL, gRPC, WebSocket and SSE; environments, variables, auth and cURL import.
- **Automated testing** — per-endpoint test cases, assertions, variable extractors, load testing and execution history.
- **Business-flow testing** — scenario workflow editor, integration test runs, test suites and batch execution with reports.
- **Mock & realtime** — local Mock Server with rules and fault injection, plus WebSocket / SSE debugging.
- **AI developer workflow** — AI Test Workspace (Beta), Agent control plane and MCP Server integration.
- **Cross-system debugging** — built-in Java live debugging plus Kafka and XXL-JOB plugins.

## Screenshots

Screenshots are from the current UI with sample data.

![Miyo workspace home](docs/imags/home.webp)

![API debugging workspace](docs/imags/api-home.webp)

![Integration testing scenario editor](docs/imags/integration.webp)

![AI test workspace](docs/imags/ai-test.webp)

## Download

Download the latest installer for Windows, macOS or Linux from [GitHub Releases](https://github.com/weihubeats/Miyo/releases/latest). In-app update checks are supported.

- Windows: x64 NSIS installer
- macOS: aarch64 / x64 dmg
- Linux: `.deb` / `.rpm` / `.AppImage`

## Plugin ecosystem

- **Java debugging** is a **built-in workbench** bundled with Miyo — no separate installation is required.
- **Kafka** and **XXL-JOB** are **independent `ui-sidecar` plugins** distributed through the signed plugin market and GitHub Releases. Install them from the plugin market or via **Plugins → Install local plugin** with the platform-matched `.miyo` package.

Plugin versions, minimum Miyo versions, supported platforms, permissions and release links are generated from the plugin manifest and market index in the [Plugin Center](https://weihubeats.github.io/Miyo/plugins/en/).

## Current status

- AI Test Workspace is in **Beta** and still evolving.
- Team sync currently supports **git remotes only**; S3 / database remotes are planned but not implemented.
- Java Debug is a built-in workbench; Kafka and XXL-JOB are independently released plugins.

## Documentation

- [Documentation Center](https://weihubeats.github.io/Miyo/docs/) (English)
- [中文文档中心](https://weihubeats.github.io/Miyo/zh/docs/)
- [User Guide](https://weihubeats.github.io/Miyo/docs/user-guide/)
- [Agent / MCP Guide](https://weihubeats.github.io/Miyo/docs/en/agent/)
- [CLI Test Runner](https://weihubeats.github.io/Miyo/docs/en/cli/)
- [Plugin Center](https://weihubeats.github.io/Miyo/plugins/en/)
- [Changelog](CHANGELOG.md) · [Documentation index](docs/README.md)

## Build from source

Requirements: Rust ≥ 1.85 and Node.js / npm for the frontend.

```bash
# Development mode (HMR + debugging)
npm --prefix frontend install
npm --prefix frontend run tauri dev

# Release bundle
scripts/package-tauri.sh
```

See [docs/DEPLOY.md](docs/DEPLOY.md) for details and [docs/MIRROR_CN.md](docs/MIRROR_CN.md) for mainland-China crate mirrors.

## Contributing

Issues and pull requests are welcome. Please read [AGENTS.md](AGENTS.md), [docs/DOC_CHECKLIST.md](docs/DOC_CHECKLIST.md) and the [architecture overview](https://weihubeats.github.io/Miyo/docs/en/developers/architecture/) before changing behavior or documentation.

## License

Licensed under the [Apache License 2.0](LICENSE). The root `LICENSE` file is authoritative.
