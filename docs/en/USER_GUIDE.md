# Miyo User Guide

**Language / 语言**：[简体中文](../USER_GUIDE.md) · English

For end users. **No Rust or command-line knowledge required** — download, install and launch.

- Document version: **0.0.90** (see About in the app or `frontend/src-tauri/tauri.conf.json`; per-release changes in [CHANGELOG.md](../../CHANGELOG.md))
- Platforms: Windows 10/11, macOS 11+, Linux (common desktop environments)
- Product positioning: a local-first **developer debugging workbench** — API debugging, integration-test flow orchestration, test suites and batch runs, realtime debugging, Mock Server, AI test automation, Agent / MCP and plugin workbenches

---

## 1. First launch

### 1.1 Install

| Platform | Installer | Notes |
| --- | --- | --- |
| Windows | `Miyo_<version>_x64-setup.exe` (NSIS) | On SmartScreen choose "More info → Run anyway" |
| macOS | `Miyo_<version>_aarch64.dmg` / `x64.dmg` | Not notarized; right-click → Open on first run; if "damaged" run `xattr -cr /Applications/Miyo.app` |
| Linux | `.deb` / `.rpm` / `.AppImage` | Requires system WebKit/GTK (webkit2gtk-4.1, gtk-3) |

Download installers from [GitHub Releases](https://github.com/weihubeats/Miyo/releases). In-app auto-update is available via "About → Check for Updates".

### 1.2 First start

The local SQLite database initializes automatically (no network, no account). The default data directory is `Miyo` under the system data directory (dev builds use an isolated `Miyo-dev` directory). The dashboard shows stat cards, the project list and project creation:

The top bar contains the brand, **workbench switcher**, project tabs, environment selector, docs / Mock / tool entries, settings and feedback. `Ctrl/⌘+K` opens the global command palette.

---

## 2. Project management

- On the dashboard click "Create project" and enter a name and base URL (`base_url`, usable as `{{base_url}}`).
- Projects are grouped by team (teams are project containers; no member roles yet). Teams can be created / renamed / deleted (a team with projects cannot be deleted).
- The workspace sidebar shows the folder / endpoint tree with multi-select (Ctrl/⌘ click, Shift range) and batch move / delete.
- Deleting an endpoint or folder shows a single-level **Undo** action in the toast (8 seconds).
- The top-bar project tabs switch projects quickly; drafts and open tabs survive project switches.
- Shortcut help: `Ctrl+/` or the keyboard icon; common shortcuts can be customized in Settings.

---

## 3. API debugging

### 3.1 Request editing

- The address bar supports methods (HTTP methods + `GRPC`), path, Base URL resolution and send; `Ctrl/⌘+Enter` sends, `Ctrl/⌘+S` saves.
- Pasting a cURL command into the address bar is auto-detected and applied to the current request (method / URL / headers / body / Basic auth).
- Config tabs: **Params / Headers / Body / Auth / Path (path variables) / Scripts / Examples / Code**.
- Body modes: none / form-data / x-www-form-urlencoded / raw (JSON, Text, …) / binary / GraphQL; each mode keeps its own content; JSON supports pretty / minify / copy.
- Auth: None / Basic / Bearer / API Key / OAuth2 (authorization code, client credentials, password, implicit); tokens attach automatically.
- Secondary views in the endpoint editor: **Debug / Design / Docs / Test Cases / Mock**. The old "Tests" tab was retired: assertions live in Test Cases, and pre/post scripts live in the "Scripts" config tab.

### 3.2 Response

- The response area shows status, duration, size, headers and body; JSON is pretty-printed with tree / raw views.
- The "Request" tab next to the response shows the request actually sent (rendered URL, query, headers, cookies, body) and is transient.
- Supports response find, maximize / fullscreen, saving the body to disk; request history supports keyword / status filters, resend and delete.

### 3.3 GraphQL and realtime debugging

- **GraphQL**: route `/graphql`; enter URL, Query, Variables and OperationName; distinguishes `data` and `errors`; save as a tree endpoint or generate code.
- **Realtime debugging**: route `/realtime`, supports a popped-out window.
  - WebSocket: send text frames / Ping, auto-reconnect toggle, message log capped at 500 entries.
  - SSE: parses frames (event/data/id) and shows the `Last-Event-ID` resume position.

### 3.4 Code generation and import / export

- "Export code": cURL / JavaScript (fetch) / Java / Go / Rust / Python / PHP; output is the rendered request (variables substituted, auth headers included).
- Import: OpenAPI 3.0 / 3.1 / Swagger 2.0 / Postman Collection v2.1 (JSON or YAML), cURL and polyglot code snippets; 3.1 is normalized to a 3.0 subset and top-level `webhooks` are dropped.
- Export: OpenAPI, Markdown docs and project JSON backups.

---

## 4. Environments and variables

- Environments are per project: create / edit environments in Settings or the top-bar environment manager. Each environment holds variables, one `base_url` (may contain `{{variables}}`), plus global variables / global params.
- `{{name}}` works in URLs, Params, Headers, Body and Auth; precedence is environment > project > built-in variables (`$uuid`, `$timestamp`, `$isoTimestamp`, `$randomInt`, …).
- Environment values are encrypted at rest with AES-256-GCM (key: `master.key` in the data directory — **do not delete**).
- The top-bar environment selector remembers the active environment per project; environments can be imported / exported (native Miyo JSON / Postman Environment).
- Settings also configure the global HTTP proxy, TLS options, auto-increment sequences (`{{$seq}}`), request timeout, theme (system / dark / light) and data directory.
- Cookie Jar replays login cookies automatically; the sidebar Cookies tab inspects / clears per domain and Headers can disable replay per request.

---

## 5. API automated testing

- The endpoint secondary view "Test Cases" (`TestCasesPanel` + `TestCaseDrawer`) keeps multiple cases per endpoint:
  - each case has its own method, path, params, headers, body, assertions and extractors;
  - list search covers name / method / path / body / params and header keys and values, with category filtering;
  - request body find (`⌘F/Ctrl+F`) highlights matches; format switching and diff comparison are available;
  - run one case, run all, cancel, inspect results and history.
- Assertion types include status, body contains, JSONPath, duration, `graphql_errors`, `length`, etc.; extractors store response values into variables for later cases / scenarios.
- Load testing: configure concurrency and total requests, view success / failure counts, QPS, average latency, P50/P90/P99 and error samples; cancellable.
- Test history keeps results with per-case details, failure reasons and comparison.
- Headless CI: run collections with `miyo-cli` and produce JUnit reports; see [CLI.md](../CLI.md).

---

## 6. Integration testing

Entry: workbench switcher / navigation "Integration Test" (`/integration`).

- **Scenario library**: manage cross-endpoint business flows in the project; scenarios live in nested folders and can be searched, duplicated, deleted and batch-selected.
- **Workflow editor**: arrange endpoint steps in order with requests, extraction rules (`extract`) and assertions; variables extracted by earlier steps are available via `{{var}}`.
- **Runs**: run one scenario, matrix rows or a whole folder; running scenarios can be cancelled; results show per-step requests, responses, extracted variables and assertion details.
- **Execution history**: a unified history page filters by scenario / folder / suite / batch / environment / status / failure category / time, shows success-rate trends, failed-step location, two-run comparison and CSV / JSON report export (see [TEST-HISTORY.md](../TEST-HISTORY.md)).
- **Failure analysis**: failed runs can use the AI failure analysis (when an AI model is configured) for root-cause suggestions and fix drafts.

---

## 7. Test suites

Entry: Integration Test → "Test Suites" tab.

- A suite is a project-level collection of scenario references, order and enabled flags (it does not copy scenario steps); the same scenario can belong to several suites.
- Batch configuration: serial / parallel (1–50 concurrency), failure policy (continue / stop / retry / skip pending), skip disabled scenarios; execution environment follows the active environment.
- Batches support **pause / resume / cancel**, retrying failed items and rerunning the batch; reports show per-scenario results, failed step, failure category and duration, exportable as CSV / JSON.
- After an unexpected app exit, startup marks leftover batches `interrupted`; resume or rerun them from the batch details.
- See [TEST-SUITES.md](../TEST-SUITES.md) for the data model and state machine.

---

## 8. Mock Server

- Start from Settings or the top-bar Mock menu: listens on `http://127.0.0.1:4010`, auto-incrementing when the port is busy.
- Match priority: **Mock rules** (method + path + header + body conditions) first, then the endpoint's saved response examples.
- Template variables: `{{params.id}}`, `{{query.name}}`, `{{headers.X-Token}}`, `{{mock.uuid|email|name|word|timestamp|int}}`, etc.
- Supports delay (`delay_ms`) and fault injection (`fault_rate_pct` + `fault_status`); hot reload applies changes without restart.
- Mock status is shown in the top bar with start / stop and rule management.

---

## 9. Realtime debugging

- WebSocket / SSE workbench (see 3.3); can pop out into its own window without the main brand / back button.
- WebSocket supports text frames, Ping, auto-reconnect, connection history and traffic stats; SSE parses frames and shows `Last-Event-ID`.
- Route `/realtime`, reachable from the header workbench switcher.

---

## 10. AI test automation workspace

Entry: workbench switcher → "AI Test Automation" (`/ai-test`, marked beta/under test).

- **Prerequisite**: Settings → AI model: OpenAI-compatible Base URL / API Key / model name (optional Temperature, Max Tokens) with a connection test.
- **Sessions**: new session, full session list, search, switch and delete (with confirmation); titles truncate with full tooltip; sessions are isolated per project.
- **Chat**: streaming output, smart auto-scroll (pauses when you scroll up and shows a "jump to latest" control), Markdown with copyable fenced code blocks, tool-call cards (args / result summary, duration, error reason, expandable full JSON), side-effect approval cards (risk level, target project / object, consequences, collapsed args, duplicate-submit guard, failure recovery).
- **Tools & artifacts**: the agent can call project / endpoint / scenario / test-case / run-analysis tools; the right panel shows scenario drafts, case drafts, fix proposals, failure analysis, coverage and dependency reports with collapse / expand, generation time and source session, and their action entries.
- **Safety**: side-effect tool calls pause for explicit approve / deny; AI model credentials stay on the local machine.

---

## 11. Java debugging

- Built-in workbench `com.miyo.java-debug` (Java live method debugging, Attach 2.0), default "Local process (Attach)" mode:
  - discovers local Java processes (OS scan + Attach Listener cross-check) and injects the debugging agent after explicit confirmation;
  - browses loaded classes / Spring Beans / methods and invokes them through a risk-graded controlled reflection layer, showing return values, stack traces and timing;
  - keeps the v1 "Runtime SDK" compatibility mode;
  - methods can be saved to the project or as test cases; debug history, integration Java steps and MCP Java tools share one execution pipeline.
- See [JAVA-DEBUG.md](../JAVA-DEBUG.md) for architecture, protocol, compatibility and limits.

---

## 12. Plugin installation and management

Entry: workbench switcher / navigation "Plugin Center" (`/plugins`).

- **Market tab**: discover plugins from the official static signed index with version, authors, permissions, compatibility and category; search / filter, copy download URLs, remote install (download → inspect → permission confirmation → install → enable). If the current platform has no package, the card shows "platform unsupported" and disables install.
- **Installed tab**: runtime state, enable / disable, update, roll back to a previous version, uninstall (optionally keeping data); Sidecar PID / version / restart counters are visible.
- **Local install**: pick a `.miyo` package or remote address, inspect manifest, signature trust (official / foreign / unsigned) and file integrity, confirm each permission (high-risk permissions require a separate checkbox), then install.
- **Signed market index**: the index is Ed25519-signed; the host rejects invalid signatures. See [plugin/SIGNING.md](../plugin/SIGNING.md) and [plugin/MARKETPLACE.md](../plugin/MARKETPLACE.md).
- **Plugin system**: plugin routes and navigation are registered dynamically at runtime and reclaimed on disable / uninstall; see [PLUGIN-SYSTEM.md](../PLUGIN-SYSTEM.md) for SDK, permissions and sandbox.

---

## 13. Kafka

- Plugin `com.miyo.kafka` (current **0.1.3**, requires Miyo ≥ 0.0.86) is an independently released `ui-sidecar` plugin with a bundled `rdkafka` sidecar. Install from the plugin market or download the platform package from [kafka-v0.1.3](https://github.com/weihubeats/Miyo/releases/tag/kafka-v0.1.3).
- Capabilities: multi-cluster connections (PLAINTEXT / SSL / SASL_PLAINTEXT / SASL_SSL, PLAIN / SCRAM-SHA-256/512), Topic management and configs, message producing (JSON / Text / Raw, headers, templates, continuous send), isolated debug consumption (Earliest / Latest / Offset / timestamp, pause / resume, state preserved across tabs, virtual scrolling), read-only Consumer Groups (members, offsets, LEO, Lag), Topic consumers and message search (business messageId / Partition+Offset with consumption progress inference), Brokers view.
- Security: passwords and client keys use AES-256-GCM; debug consumption uses a dedicated Group and never commits offsets.
- Full install / configuration / troubleshooting: [plugins/kafka/README.md](../../plugins/kafka/README.md) and `plugins/kafka/docs/`.

---

## 14. XXL-JOB

- Plugin `com.miyo.xxl-job` (current **0.0.1**, requires Miyo ≥ 0.0.86) is an independently released `ui-sidecar` plugin; all data comes from the XXL-JOB Admin HTTP API, never a direct database connection.
- Capabilities: multi-Admin instance management (passwords AES-256-GCM encrypted), login adaptation (legacy `/login` and 3.2+ xxl-sso with runtime fallback), dashboard, job management and manual trigger, GLUE workbench (source editing / diff preview / history / rollback), Cron debugging (Quartz validation, templates, time zones, DST), executor management, scheduling / execution logs with cancel and re-trigger.
- Releases: [XXL-JOB plugin release](https://github.com/weihubeats/Miyo/releases/tag/xxl-job-v0.0.1) provides four-platform `.miyo` assets and `SHA256SUMS.txt`; also installable from the plugin market.
- Full install / configuration / security / troubleshooting: [plugins/xxl-job/README.md](../../plugins/xxl-job/README.md).

---

## 15. Agent / MCP

- Miyo starts a loopback-only **Agent control plane** (port probing 4110–4129; the actual port is in the data-dir `agent-port` file) protected by a Bearer token (`agent-token`, 0600).
- The recommended **MCP server** (`miyo-mcp`, bundled in installers) exposes **48 tools** to Claude Code / Cursor / OpenCode for endpoint import / lookup / execution, scenario orchestration and runs, test cases, run analysis and environment queries.
- Settings → MCP Service supports one-click global client setup, installing the Miyo Skill and enabling / disabling individual tools.
- Any HTTP client can call `/agent/*` routes directly (see [AGENT.md](AGENT.md)).
- The AI test workspace uses a separate OpenAI-compatible model configuration (Settings → AI model) and shares tool permissions and redaction with the external MCP Agent.

---

## 16. Backup and team sync

### 16.1 Backup and restore

- Settings → Data & Backup exports the current project JSON (endpoints / environments / Mock / examples / test cases + global settings snapshot and global variables / params) through a directory picker.
- Restoring creates a **brand-new project** with all IDs remapped and never overwrites existing data; global settings are merged only for missing keys.
- The data directory also contains `snapshots/` (pre-upgrade snapshots, 5 kept), `logs/` and `exports/`; the data directory can be changed in Settings (restart required; `MIYO_DATA_DIR` takes precedence).

### 16.2 Team sync

- **Git remotes** are implemented: configure a git repository for a team, then push / pull project snapshots; credentials are redacted before push, and pulls show a diff and archive a local backup (`sync/backups/`).
- **S3 and database remotes are still planned** and have no usable entry in the UI; they are not presented as available.
- Sync is an explicit snapshot action; local SQLite remains the single source of truth.

---

## 17. FAQ

| Problem | Fix |
| --- | --- |
| First launch blocked | Windows SmartScreen: "More info → Run anyway"; macOS right-click → Open; if "damaged" run `xattr -cr /Applications/Miyo.app` |
| Linux missing libraries | Install the distribution packages for `webkit2gtk-4.1` / `gtk-3` |
| Environment values look wrong | Check that `master.key` in the data directory is intact; restore from a backup JSON if needed |
| Mock port busy | The port auto-increments; or stop the process occupying it |
| OpenAPI import fails | Supports OpenAPI 3.0 / 3.1 / Swagger 2.0 / Postman v2.1 (JSON/YAML); 3.1 is normalized and `webhooks` are dropped |
| Database corrupted | Startup runs integrity checks; copy a snapshot from `snapshots/` over `miyo.db` or restore from a backup |
| Plugin missing / cannot enable | Verify it is installed and enabled, Miyo meets `min_app_version`, the platform is supported, and check signature trust and permission confirmation |
| AI workspace says not configured | Settings → AI model: fill in the OpenAI-compatible configuration and test the connection |
| Agent / MCP unresponsive | Start the desktop app; verify `agent-port` / `agent-token` match the client (dev and release directories are isolated) |
| Requests time out | Raise the global timeout in Settings; allow more for load tests or large downloads |
| Report a problem | "Feedback" in the top bar generates a local diagnostics report for a GitHub Issue |
