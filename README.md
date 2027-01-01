# Miyo

[![Release](https://img.shields.io/github/v/release/weihubeats/Miyo?include_prereleases&sort=semver)](https://github.com/weihubeats/Miyo/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/weihubeats/Miyo/ci.yml?branch=main)](https://github.com/weihubeats/Miyo/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-lightgrey)](https://github.com/weihubeats/Miyo/releases)

> A ~10 MB, local-first **developer debugging workbench** — API debugging, integration-test flow orchestration, test suites & batch runs, WebSocket / SSE / GraphQL / gRPC, Mock Server, AI test workspace, MCP / Agent, Java live method debugging, and signed plugins (Kafka, XXL-JOB). No account. Apache-2.0.

**Download**: [Releases](https://github.com/weihubeats/Miyo/releases) · **Website & docs**: [weihubeats.github.io/Miyo](https://weihubeats.github.io/Miyo/) · **Language**: English · [简体中文](README.zh-CN.md)

## Why Miyo, in one table

| | Miyo | Postman | Bruno | Insomnia |
| --- | --- | --- | --- | --- |
| Installer | **~10 MB** | ~310 MB | ~433 MB | ~200 MB |
| Account | **Not required** | Sign-in pushed | Not required | Sign-in pushed |
| Built-in mock server | **Yes** | Cloud, limited | — | Yes |
| GUI tests + CI CLI | **Yes (JUnit out)** | Via Newman | Via bruno-cli | — |
| Load testing | **Built-in** | Paid plans | — | — |
| License | **Apache-2.0** | Proprietary | MIT | Proprietary |

Full measured table (cold start, memory, app shell) on the [website](https://weihubeats.github.io/Miyo/).

## Highlights

- **API debugging** — HTTP, WebSocket, SSE, GraphQL, gRPC; environments with `{{variable}}` interpolation; cURL paste-to-import; multi-tab with per-tab drafts
- **Integration testing** — orchestrate cross-endpoint business flows with ordered steps, extracted variables, per-step assertions and execution history
- **Test suites & batch runs** — group scenarios into suites, run in parallel / sequentially, pause / resume, recover after crashes, rerun failed cases and export reports
- **Mock server** — port probing, rules, template variables, delay & fault injection: frontend and backend stop blocking each other
- **API test cases & CI** — per-endpoint multi-case management, assertions, load testing (concurrency / QPS / P50-P99), and a headless `miyo-cli` runner with JUnit output
- **AI test workspace** — configure an OpenAI-compatible model, chat with an agent that calls test tools, streams results and previews scenario / case / coverage / dependency artifacts with side-effect approval
- **Local-first security** — everything in a local SQLite file; secrets AES-256-GCM encrypted with a key that never leaves your machine
- **MCP / Agent integration** — built-in Agent control plane + `miyo-mcp`: save cURLs, manage and run scenarios / test cases from Claude Code / Cursor
- **Java live debugging** — attach to a local JVM with zero source changes, browse classes / Spring Beans and invoke methods safely
- **Signed plugin workbenches** — Kafka debugging and XXL-JOB management via independently released `ui-sidecar` plugins, plus a signed plugin market
- **Team sync** — push project snapshots to a git remote with automatic secret redaction (S3 / DB remotes planned)
- **Import** — OpenAPI 3 / Swagger 2 / Postman v2.1 / cURL; undo delete; shortcut help; dark / light / follow-system theme

## Screenshots

All screenshots below are captured from the current release UI (real components and stores, sample data).

![Miyo dashboard](docs/imags/home.png)

![API debugging workspace](docs/imags/api-home.png)

![Integration testing — scenario workflow](docs/imags/integration.png)

![Test suites and batch runs](docs/imags/test-suites.png)

![AI test automation workspace — side-effect approval](docs/imags/ai-test.png)

## Why Miyo?

### 🪶 10 MB, zero runtime dependencies

Competing tools bundle an entire Chromium/Node.js runtime. Miyo is built with **Rust + Tauri 2 + the system WebView** — no bundled browser engine, no Node sandbox, no JRE. Install and go.

| Dimension | Miyo | Postman | Bruno | Insomnia |
| --- | --- | --- | --- | --- |
| Installer size | **~10 MB** | ~310 MB (Electron) | ~433 MB (Electron) | ~200 MB (Electron) |
| Cold start | **< 1 s** | 2–4 s | 2–5 s | 2–4 s |
| Runtime memory | **~40 MB** | ~500 MB+ | ~300 MB+ | ~200 MB+ |
| App shell | System WebView (no bundled Chromium) | Chromium + Node.js | Chromium + Node.js | Chromium + Node.js |

Same workload: **20–40× smaller** installer, **2–5× faster** startup, an order of magnitude less memory.

### ⚡ Fast, without cutting features

Rust LTO + a single-process model + zero-copy SQLite storage — instant open, search, and send. Requests / Mock / testing / load testing are all built in, with no cloud dependency.

### 🔒 Local-first, your data stays yours

Everything lives in a local `miyo.db`; environment variable values are **AES-256-GCM encrypted** at rest. One-click JSON backup, restore anytime.

## Features

### Requests & editing

- 8 HTTP methods, 6 body types (JSON / Form / x-www-form-urlencoded / Multipart / GraphQL / Text)
- Params / Headers / Body / Auth / Path Variables / Scripts / Examples / Code config tabs, plus Debug / Design / Docs / Test Cases / Mock secondary views; unsaved drafts are flagged automatically
- Paste-to-import cURL: method / URL / headers / body / Basic Auth detected automatically (pasting cURL straight into the address bar parses it into the current request too)
- `{{name}}` variables resolved anywhere (environment > project precedence)

### Auth & security

- API Key / Basic / Bearer / OAuth2 (Authorization Code / Client Credentials / Password / Implicit)
- Tokens attach to requests automatically — no hand-written headers

### Response experience

- Pretty JSON tree / raw / response headers / status / duration / size
- Streaming downloads to disk; request history supports keyword + status search, re-send or delete

### Mock server

- Local axum mock server (port auto-probing from 4010), works fully offline
- **Mock rules** (method + path + header + body matching) take priority; endpoint "response examples" as fallback
- Template variables: `{{params.id}}` `{{headers.X-Token}}` `{{mock.uuid|email|name|word|int}}`

### Automated testing, integration flows & load testing

- Test cases: per-endpoint multi-case management, list search by name / path / body, live find-highlight; edit assertions and extractors in the case drawer
- Integration testing: build multi-step business flows across endpoints, chain extracted variables with `{{var}}`, assert each step, browse run history and failure details
- Test suites: group scenarios, run batch executions with pause / resume / cancellation, crash recovery, reports and failed-case reruns
- Run one endpoint / a folder / the whole project; results and history are kept
- Load testing: concurrency × total requests, with QPS, average latency, P50/P90/P99 and error samples charted via chart.js
- AI test workspace: OpenAI-compatible model configuration, streaming chat with tool calls, side-effect approval cards, scenario / test-case / fix / coverage / dependency artifact previews

### Import / export & collaboration

- OpenAPI 3.x / Swagger 2.0 / Postman Collection v2.1 import and export
- Markdown docs for a single endpoint or the whole project
- Client code generation: cURL / JavaScript / Java / Go / Rust / Python / PHP (variable substitution and auth headers included, syntax highlighted)
- Global command palette (Ctrl/⌘+K): endpoints, scenarios, environments, request history, loaded test cases, actions and enabled plugin commands
- Cross-workbench switcher in the header: API Debug, Integration Test, Realtime Debug, AI Test Automation, Plugin Center and active plugin workbenches

### More

- GraphQL debugging view
- Realtime debugging: WebSocket send/receive / SSE subscribe (pop-out window supported)
- Environment import/export (native / Postman), OpenAPI 3.1 import
- Cookie management (inspect/clear per domain, per-request disable), Mock hot-reload & fault injection
- Undo delete, tree multi-select batch ops, shortcut help (Ctrl+/), in-app log viewer
- Backup (JSON) & restore (full ID remapping, never overwrites existing data)
- Configurable data directory (in-app picker or `MIYO_DATA_DIR`, applied on restart)
- Dark / light / follow-system theme
- Headless test runner (`miyo-cli`): run API collections in CI with JUnit output

## Plugins & developer workbenches

### Java live method debugging (Attach 2.0)

Find local Java processes, inject a debugging Agent **after your confirmation**, browse loaded classes / Spring Beans / methods and invoke them under a controlled reflection engine. The target app needs **zero source changes** — no SDK, no `pom.xml` / `build.gradle` edits, no restart. Risk-graded methods, loopback-only Agent IPC with token auth, and a v1 Runtime SDK compatibility mode for legacy / remote projects.

![Java live debugging workbench](docs/imags/java-debug.png)

Full architecture, protocol and compatibility matrix: **[docs/JAVA-DEBUG.md](docs/JAVA-DEBUG.md)** · website guide: **[Plugins & Workbenches](https://weihubeats.github.io/Miyo/docs/en/plugins/)**.

### Kafka dashboard plugin (`com.miyo.kafka`)

An independently released `ui-sidecar` plugin with its own `rdkafka` native sidecar (no Java / Kafka CLI / librdkafka needed). Requires Miyo ≥ 0.0.86; current version **0.1.3**. Multi-cluster switching, Topics & Brokers management, message Produce / Consume, read-only Consumer Groups with lag diagnostics, and message search by business `messageId` or `Partition + Offset`. Debug consumption uses an isolated Group and **never commits offsets**, so business consumers are unaffected; passwords and client keys are encrypted with AES-256-GCM.

![Kafka dashboard overview](docs/imags/kafka-overview.png)

![Kafka Consumer Groups lag view](docs/imags/kafka-groups.png)

Install the platform-matched `com.miyo.kafka-<version>-<platform>.miyo` from [Kafka plugin releases](https://github.com/weihubeats/Miyo/releases/tag/kafka-v0.1.3) via **Plugins → Install local plugin**, then enable it. Full guide: **[plugins/kafka/README.md](plugins/kafka/README.md)** · website: **[Plugins & Workbenches](https://weihubeats.github.io/Miyo/docs/en/plugins/)**.

### XXL-JOB dashboard plugin (`com.miyo.xxl-job`)

An independently released `ui-sidecar` plugin for XXL-JOB Admin HTTP API management: Admin instances, dashboard, jobs & manual trigger, GLUE workbench, Cron debug, executors and scheduling logs. Requires Miyo ≥ 0.0.86; current version **0.0.1**. Download `com.miyo.xxl-job-0.0.1-<platform>.miyo` from [XXL-JOB plugin releases](https://github.com/weihubeats/Miyo/releases/tag/xxl-job-v0.0.1), or install from the plugin market. Full guide: **[plugins/xxl-job/README.md](plugins/xxl-job/README.md)**.

> Screenshots above show real plugin UIs rendered with fictional sample data.

## AI Agent integration

Miyo ships with a built-in **Agent control plane** (started automatically with the app): a token-protected HTTP API on loopback that lets AI agents (Claude / Cursor / anything that can run commands) save cURL commands as endpoints — no manual copy-paste.

Full guide (`miyo-mcp` setup, client configuration, HTTP API reference, troubleshooting): **[docs/en/AGENT.md](docs/en/AGENT.md)**

### MCP server (recommended)

> **Prerequisite**: MCP needs the `miyo-mcp` binary. Installers since v0.0.10 bundle it, but it is not on PATH — use the absolute path inside the install (macOS: `/Applications/Miyo.app/Contents/MacOS/miyo-mcp`).

For MCP-capable clients such as Claude Code, configure it once in the project `.mcp.json`:

```json
{ "mcpServers": { "miyo": { "command": "/Applications/Miyo.app/Contents/MacOS/miyo-mcp" } } }
```

> A bare `miyo-mcp` works only if the binary is on PATH (Linux .deb install, or a `cargo build --release -p miyo-mcp` copied into `/usr/local/bin`).

Then just ask the AI to save endpoints into Miyo (paste cURL or source code):

```
Save this endpoint to Miyo:
@PostMapping("/orders")
public Result<Long> createOrder(@RequestBody CreateOrderReq req) { ... }
```

Afterwards, say "save this curl to Miyo" in chat. **48 tools** are provided,
covering endpoint import/lookup/execution, scenario orchestration and runs,
test cases and run analysis — the full list is in
[docs/en/AGENT.md](docs/en/AGENT.md) (or ask for `agent_info` in chat).
Representative examples:

| Tool | Description |
| --- | --- |
| `save_curl` | Parse a cURL command and save it as an endpoint (URL split into base_url + path + query) |
| `run_scenario` | Run an integration-test scenario: steps execute in order with chained variables, per-step results returned |
| `get_run_result` | Poll an async scenario run (pair with `run_scenario` `wait=false`; cancel with `cancel_run`) |
| `agent_info` | Control-plane address and token file location |

### Direct HTTP

Any tool that can send HTTP can call the control plane directly:

| Method | Path | Description |
| --- | --- | --- |
| POST | `/agent/curl` | `{command, projectId?, name?, folderId?}` → endpointId |
| GET | `/agent/projects` | List projects |
| GET | `/agent/endpoints/:projectId` | List endpoints |
| GET | `/agent/health` | Liveness probe |
| POST | `/agent/scenarios/:id/run` | Run a scenario (`wait=false` returns runId) |
| GET | `/agent/runs/:id` | Run result / status |
| POST | `/agent/runs/:id/cancel` | Cancel a running scenario |

The route list above is a starter set — the control plane also covers
scenarios / test-cases CRUD and environments; see `docs/en/AGENT.md` or the
`agent_info` tool (which embeds the full route list).
Auth: header `Authorization: Bearer <token>` or `X-Agent-Token`;
the token lives in the `agent-token` file inside the data directory (0600).

> **Don't confuse the two integrations** (common first-contact mistake):
> the **MCP server is a separate stdio process** — it listens on no port, so
> `GET http://127.0.0.1:<port>/mcp` returning 404 is expected. The HTTP
> control plane is a different surface whose routes all live under `/agent/*`.
>
> The port auto-probes starting at `4110`; the **actual** port is whatever is
> written (plain digits, no newline) in the `agent-port` file inside the data
> directory — e.g. macOS: `cat "$HOME/Library/Application Support/Miyo/agent-port"`.
> Dev builds (`tauri dev`) use the `Miyo-dev` directory, so dev and release
> each have their own `agent-port` / `agent-token` pair.

Security: loopback-only binding (Host must be 127.0.0.1 / localhost / ::1);
every route requires the bearer token. Write operations cover scenario and
test-case CRUD plus executions — each tool can be disabled individually in
Miyo → Settings → MCP; sensitive variables are redacted (`__MIYO_REDACTED__`)
in run history and `get_environment` output. Existing `base_url` values are
never overwritten (a conflict returns a warning).

## Download & install

Grab the installer for your platform from [Releases](https://github.com/weihubeats/Miyo/releases):

| Platform | Installer |
| --- | --- |
| Windows | `Miyo_*-x64-setup.exe` (NSIS; on SmartScreen pick "More info → Run anyway") |
| macOS | `Miyo_*-aarch64.dmg` (Apple Silicon) / `Miyo_*-x64.dmg` (Intel) |
| Linux | `.deb` / `.rpm` / `.AppImage` |

> **macOS: "developer can't be verified" on first launch?** The app is ad-hoc signed but not notarized (no paid Apple Developer cert) — right-click the app → Open to proceed. If an older installer instead says the app is "damaged", run `xattr -cr /Applications/Miyo.app` once. See the [user guide](docs/en/USER_GUIDE.md#1-first-launch).

After installing, use "About → Check for Updates" in-app to upgrade (auto-update supported since v0.0.3).

## Building from source (developers)

Prerequisites: Rust toolchain + Node 22.

```bash
cargo build --workspace        # build all backend crates
cargo test --workspace         # run all tests
npm --prefix frontend install
npm --prefix frontend run tauri dev     # dev mode (Vite HMR)
scripts/package-tauri.sh                # package distributables in one step
```

> Architecture, crate layout, IPC and data flow: **[docs/en/ARCHITECTURE.md](docs/en/ARCHITECTURE.md)** (Tauri 2 + Vue 3, with diagrams).

## Documentation

**Website**: [https://weihubeats.github.io/Miyo/](https://weihubeats.github.io/Miyo/) — user guide, migration guide, agent integration and changelog, rendered online.

| Document | Description |
| --- | --- |
| [docs/en/README.md](docs/en/README.md) | Docs index (EN; Chinese-only docs marked) |
| [docs/en/ARCHITECTURE.md](docs/en/ARCHITECTURE.md) | Architecture overview (Tauri 2 + Vue 3, with diagrams) |
| [docs/en/USER_GUIDE.md](docs/en/USER_GUIDE.md) | End-user manual |
| [docs/en/AGENT.md](docs/en/AGENT.md) | AI Agent integration (MCP / HTTP control plane) |
| [docs/en/PLUGINS.md](docs/en/PLUGINS.md) | Plugin workbenches: Java live debugging, Kafka dashboard, XXL-JOB management, market & lifecycle |
| [docs/PLUGINS.md](docs/PLUGINS.md) | 插件与工作台：Java / Kafka / XXL-JOB（中文，含截图） |
| [docs/JAVA-DEBUG.md](docs/JAVA-DEBUG.md) | Java Attach 2.0 architecture (Chinese) |
| [plugins/kafka/README.md](plugins/kafka/README.md) | Kafka plugin overview, install & configuration (Chinese) |
| [plugins/xxl-job/README.md](plugins/xxl-job/README.md) | XXL-JOB management plugin overview (Chinese) |
| [docs/en/MIGRATION.md](docs/en/MIGRATION.md) | Migration from Apifox / Postman |
| [docs/CLI.md](docs/CLI.md) | Headless CLI test runner (Chinese) |
| [docs/TEST-SUITES.md](docs/TEST-SUITES.md) | Test suites & batch runs (Chinese) |
| [docs/TEST-HISTORY.md](docs/TEST-HISTORY.md) | Run history, batch reports & failure analysis (Chinese) |
| [docs/ECOM-DEMO.md](docs/ECOM-DEMO.md) | E-commerce demo: local API, seed & suites (Chinese) |
| [CHANGELOG.md](CHANGELOG.md) | Version highlights (Chinese) |
| [docs/README.md](docs/README.md) | Docs index (Chinese) |
| [docs/SPEC.md](docs/SPEC.md) | Historical spec, frozen (Chinese) |
| [docs/SMOKE_TEST.md](docs/SMOKE_TEST.md) | Manual acceptance checklist (Chinese) |
| [docs/DEPLOY.md](docs/DEPLOY.md) | Release & deployment (Chinese) |
| [docs/MILESTONES.md](docs/MILESTONES.md) | Milestones (Chinese) |
| [docs/PROGRESS.md](docs/PROGRESS.md) | Development progress log (Chinese) |

## License

[Apache-2.0](LICENSE)
