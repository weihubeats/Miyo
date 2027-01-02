# Miyo Architecture

**Language / 语言**：[简体中文](../ARCHITECTURE.md) · English

This document reflects the **current `main` branch** (post Tauri 2 migration) and replaces the old Dioxus architecture chapter in `docs/SPEC.md`. If the code and this document disagree, the code wins — and please update this document. Current app version **0.0.90** (`frontend/src-tauri/tauri.conf.json`).

## 1. Overview

![Miyo system architecture](../imags/architecture.webp)

(Editable source: [imags/architecture.svg](../imags/architecture.svg))

```mermaid
graph TB
    subgraph WebView["Layer 1 · Frontend WebView (Vue 3 + TS)"]
        UI[domains/ views<br/>API debug / Integration / Realtime / AI Test / Plugins]
        ST[Pinia stores<br/>workspace / locale / theme / plugins]
        SDK[plugin SDK + iframe host<br/>PluginManager / hostBridge]
    end

    subgraph Cmd["Layer 2 · Tauri plugin miyo (crates/miyo-tauri)"]
        IPC[289 plugin:miyo|* commands<br/>orchestration / gating / audit]
        EV[Events<br/>miyo:load-progress / miyo:sidecar-lifecycle ...]
    end

    subgraph Domain["Layer 3 · Domain crates (24 pure-Rust workspace crates)"]
        Core[miyo-core / miyo-storage]
        Net[miyo-http / miyo-grpc / miyo-oauth / miyo-mock / miyo-test]
        INT[miyo-openapi / miyo-codegen / miyo-backup / miyo-sync / miyo-secret]
        PLG[miyo-plugin / miyo-sidecar / miyo-sign]
        AI[miyo-agent / miyo-mcp / miyo-ai]
        JV[miyo-java / miyo-java-attach]
        TSK[miyo-tasks / miyo-cli / miyo-demo / miyo-smoke]
    end

    subgraph Proc["Out-of-process components"]
        Sidecar[Plugin sidecar process<br/>Kafka / XXL-JOB (stdio protocol)]
        Jvm[Target JVM<br/>Attach Agent injected on demand]
        Mcp[miyo-mcp<br/>stdio MCP process]
        Agents[External AI clients / HTTP agents]
    end

    DB[(miyo.db<br/>SQLite + 44 migrations)]

    UI --> ST --> IPC
    SDK --> IPC
    IPC --> Domain
    Domain --> DB
    IPC <-->|stdio, length-prefixed JSON| Sidecar
    Sidecar -->|rdkafka / Admin HTTP| Ext[Kafka / XXL-JOB Admin]
    JV <-->|loopback IPC + token| Jvm
    Mcp -->|127.0.0.1 + Bearer| IPC
    Agents -->|127.0.0.1:4110~4129| IPC
    Agents -->|stdio| Mcp
    Domain -->|events| EV --> ST
```

Three layers:

| Layer | Form | Location |
|---|---|---|
| Layer 1 · Frontend | Vue 3 + TypeScript (Vite + Tailwind 4 + Pinia) | `frontend/src/` (grouped by `domains/`) |
| Layer 2 · Command layer | Tauri 2 plugin `miyo` (`Builder::new("miyo")`, exposes `plugin:miyo\|*` commands) | `crates/miyo-tauri/` (standalone workspace) |
| Layer 3 · Domain layer | Pure library crates, no UI-framework dependency | the rest of `crates/` |

Frontend and backend talk over **Tauri IPC** (`invoke('plugin:miyo|command', args)`); domain crates call each other via **path dependencies** (plain Rust), never through IPC. Plugin sidecars, `miyo-mcp` and the Java attach agent are separate processes — their boundaries are described in §9.

## 2. Tech stack (actual dependency list)

| Module | Technology |
|---|---|
| Desktop shell | Tauri 2 (`tauri` crate + `@tauri-apps/api` v2) |
| Frontend | Vue 3.5 (`<script setup>`) + TypeScript |
| Build | Vite + `@vitejs/plugin-vue` + Tailwind CSS 4 (CSS-first, no config file) |
| State | Pinia (setup stores: `workspace` / `locale` / `theme` / plugins) |
| Router | vue-router (history mode, single-window SPA; plugin routes registered at runtime) |
| Charts | chart.js + vue-chartjs (load-test results) |
| IPC wrapper | `composables/useMiyoApi.ts` (typed calls + error mapping) |
| Async runtime | Tokio |
| Local database | SQLite + SQLx (`runtime-tokio-rustls` / `sqlite` / `migrate`, 44 migrations) |
| HTTP / gRPC / WS | reqwest (rustls / cookies / multipart / stream) + tonic (gRPC) + tokio-tungstenite |
| Mock server | axum 0.8 (path syntax `{param}`) |
| OpenAPI | openapiv3 2.0 (import / export) |
| Crypto / signing | aes-gcm (`miyo-secret`, AES-256-GCM, `master.key`) + Ed25519 (plugin signing) |
| Assertions / mock templates | jsonpath-rust, fake, rand |
| MCP | `miyo-mcp` (stdio JSON-RPC, 48 tools + resources / prompts) |
| Logging | tracing + tracing-subscriber |
| File dialogs | rfd |
| Plugin backend | `miyo-plugin` (validation / signatures / dependencies) + `miyo-sidecar` (supervisor, stdio protocol) |
| Java debugging | `java/miyo-java-agent` (bytecode injection) + `miyo-attach-launcher` (one-shot attach) |

## 3. Workspace layout

```text
miyo/
├── Cargo.toml                   # root workspace: 24 pure library crates, no tauri (0.0.1 is a placeholder)
├── crates/
│   ├── miyo-core/               # domain models, errors, variable engine ({{name}}), paths / data dirs
│   ├── miyo-storage/            # SQLx migrations (44), repositories, DB init & integrity checks
│   ├── miyo-http/               # reqwest request build/send, cURL parsing, WS client
│   ├── miyo-grpc/               # gRPC reflection & invocation
│   ├── miyo-openapi/            # OpenAPI 3.x / Swagger 2.0 import & export
│   ├── miyo-mock/               # axum mock server (port probing from 4010)
│   ├── miyo-test/               # assertions / extraction / scenario runner / suite batches / load tests
│   ├── miyo-backup/             # JSON backup / restore (full ID remapping)
│   ├── miyo-secret/             # AES-256-GCM (env values, master.key)
│   ├── miyo-codegen/            # multilingual client code generation
│   ├── miyo-oauth/              # OAuth2 four flows
│   ├── miyo-sign/               # Ed25519 plugin / market signing
│   ├── miyo-plugin/             # manifest validation, .miyo unpacking, integrity, permissions, deps
│   ├── miyo-sidecar/            # long-running sidecar supervisor (handshake / heartbeat / restart)
│   ├── miyo-agent/              # agent control plane (loopback HTTP + Bearer) and unified tool registry
│   ├── miyo-mcp/                # MCP server binary (stdio)
│   ├── miyo-ai/                 # in-app AI test workspace: OpenAI-compatible client + agent loop
│   ├── miyo-java/               # Java debugging domain models
│   ├── miyo-java-attach/        # Attach 2.0 orchestration (one-shot launcher / agent sessions)
│   ├── miyo-tasks/              # background task registry (cancelling running scenarios / batches)
│   ├── miyo-sync/               # team sync: git remote snapshot push/pull (S3 / DB planned)
│   ├── miyo-cli/                # headless test runner miyo-cli (JUnit output)
│   ├── miyo-demo/               # e-commerce demo data & service
│   └── miyo-smoke/              # end-to-end smoke tests
├── crates/miyo-tauri/           # standalone workspace: Tauri 2 plugin wrapper (§4)
├── frontend/                    # Vue 3 frontend (§5) + src-tauri/ (app shell)
├── plugins/                     # independently released ui-sidecar plugins
│   ├── kafka/                   # com.miyo.kafka 0.1.3 (rdkafka sidecar + Vue UI)
│   └── xxl-job/                 # com.miyo.xxl-job 0.0.1 (Admin HTTP sidecar + Vue UI)
├── java/                        # Java debug agent / launcher / example projects
├── scripts/                     # packaging, signing, release, website doc generator
├── website/                     # bilingual static landing pages (GitHub Pages; docs pages generated in CI)
└── docs/                        # documentation (bilingual + dedicated guides)
```

> `crates/miyo-tauri` is excluded from the root workspace (the tauri dependency is heavy and would slow main-repo builds); it references `miyo-*` crates via path dependencies. `links = "miyo"` fixes the permission namespace prefix and must match `Builder::new("miyo")`.

## 4. miyo-tauri command layer

- Entry point: `plugin::init()` in `crates/miyo-tauri/src/lib.rs`; commands are split across `src/commands/` (40+ files: `project` / `folder` / `endpoint` / `environment` / `request` / `history` / `mock` / `mock_rule` / `run_history` / `scenarios` / `test_case` / `test_suites` / `plugins` / `sidecar` / `agent` / `ai` / `java_attach` / `java_debug` / `sync` / `backup` / `settings` / …) — **289** `#[tauri::command]` functions in total.
- `setup` flow: `miyo_storage::db::init_db(...)` (create dirs + pre-migration snapshot + integrity check) → `app.manage(AppState::new(db))` holding the pool and active context → start the agent control plane → initialise the plugin runtime.
- `AppState`: `SqlitePool` + active project/environment `RwLock` + mock state `Mutex` + task registry.
- Error convention: every command returns `Result<T, CommandError>`; serialized as `{ code, message }` (`VALIDATION` / `NOT_FOUND` / `DECRYPT` / `IO` / `PLUGIN_DISABLED` / …); the frontend `useMiyoApi.call()` turns them into `Error`s carrying `code`.
- Events: `AppHandle.emit(...)` such as `miyo:load-progress`, `miyo:sidecar-lifecycle`, `miyo:plugin-sidecar-event`.
- **Command contract synced in three places** (AGENTS.md rule): `build.rs` `COMMANDS` list, `lib.rs` `generate_handler!`, and `permissions/default.toml` `allow-xxx`; the `permissions_consistency` unit test catches omissions.

## 5. Core module relationships

```mermaid
graph LR
    EP[Endpoint] --> REQ[Request pipeline<br/>miyo-http]
    EP --> TC[Test cases]
    EP --> MOCK[Response examples / Mock rules]
    SC[Integration scenario] -->|steps reference| EP
    SC -->|extract / assert| MT[miyo-test runner]
    TC --> MT
    SUITE[Test suite] -->|references| SC
    BATCH[Batch] -->|batch execution| SC
    MT --> RH[Run history<br/>run_history / scenario_runs]
    BATCH --> RH
    AIW[AI test workspace] -->|tool calls| AG[miyo-agent unified registry]
    AG --> EP
    AG --> SC
    AG --> RH
    MCP[miyo-mcp] --> AG
    PLG[Plugins com.miyo.kafka / xxl-job] -->|sidecar req/evt| SB[miyo-sidecar]
```

| Module | Key crates | Notes |
|---|---|---|
| Projects / folders / endpoints / environments | `miyo-storage`, `miyo-core` | project-scoped environments, single `base_url`, resolution order environment > project > built-ins |
| Request execution | `miyo-http`, `miyo-oauth`, `miyo-grpc` | request build, auth, cookie replay, proxy, timeout, streamed download, WS / SSE |
| Mock | `miyo-mock` | port probing, rules first, template vars, delay / fault injection, hot reload |
| Test cases / load testing | `miyo-test` (assert / extract / load) | multi-case, assertions, extraction, concurrency × percentile latency |
| Integration testing | `miyo-test::runner`, `miyo-tasks` | scenario lifecycle (setup / main / teardown), chained variables, phase progress, cancellation |
| Test suites / batches | `miyo-test::batch`, `miyo-tasks` | serial / parallel, failure policy, pause / resume, `interrupted` crash recovery |
| AI test workspace | `miyo-ai`, `miyo-agent` | OpenAI-compatible model, streaming chat, tool calls + side-effect approval |
| Plugins | `miyo-plugin`, `miyo-sidecar`, `miyo-sign` | manifest validation, lifecycle, sidecar supervision, signed market |
| Java debugging | `miyo-java`, `miyo-java-attach` | process discovery, attach, class / bean / method browsing, risk-graded invocation |

## 6. Frontend structure

```text
frontend/
├── src/
│   ├── main.ts / App.vue           # entry + error boundary + theme/locale init
│   ├── router/index.ts             # static core routes: /projects /workspace /graphql /realtime
│   │                               #                     /integration /plugins /ai-test
│   │                               # plugin routes added/removed dynamically by PluginManager
│   ├── domains/                    # grouped by business domain (views / components / composables / stores / specs)
│   │   ├── workspace/              # ProjectList, WorkspaceView, top bar / sidebar / tabs
│   │   ├── endpoint/               # editor (Params/Headers/Body/Auth/Path/Scripts/Examples/Code),
│   │   │                           # ResponsePanel, GraphQLView, RealtimeView
│   │   ├── environment/            # environment manager and variables
│   │   ├── test-case/              # TestCasesPanel, TestCaseDrawer, load test & history
│   │   ├── integration/            # scenario library, workflow editor, results, suites, run history
│   │   ├── mock/                   # mock rules, status, logs
│   │   ├── load-test/              # load test panel & charts
│   │   ├── agent/                  # AI test workspace AiTestView (sessions / chat / artifacts)
│   │   ├── java-debug/             # Java live debugging workbench
│   │   └── plugins/                # PluginsView (market / installed / details / permissions)
│   ├── plugins/                    # PluginManager / PluginRegistry / hostBridge / PluginSDK / RPC sandbox
│   ├── components/ + components/ui # shared components and base widgets
│   ├── composables/                # useMiyoApi / useToast / useProgress / useTheme
│   ├── stores/                     # workspace / locale / theme
│   ├── i18n/                       # zh.ts (source of truth) / en.ts (1:1 keys)
│   ├── constants / theme / utils
│   ├── e2e/                        # E2E-mode in-memory fake backend (vite.e2e.config.ts aliases IPC)
│   └── types/generated/            # TS bindings exported from miyo-core (CI drift check)
└── src-tauri/                      # Tauri app shell: tauri.conf.json / capabilities / icons
    └── tests/e2e/                  # Playwright browser-mode regression (01-api-debug … 06-theme-viewport)
```

UI conventions: `src/style.css` defines design tokens (`--bg-* / --text-* / --accent`) and dark/light variable sets; components only reference tokens; the theme binds `<html data-theme>`.

## 7. UI overview

### Dashboard (/projects)

![Miyo dashboard (current version)](../imags/home.webp)

- Top bar: brand + **workbench switcher** + project tabs + environment selector + docs / mock / tools entry + settings / feedback.
- Main area: project card grid, stats and quick start, create-project, drag-and-drop import.

### Workspace (/workspace)

![Miyo workspace (current version)](../imags/api-home.webp)

- Top bar: workbench switcher to API Debug / Integration Test / Realtime Debug / AI Test Automation / Plugin Center / enabled plugin workbenches.
- Sidebar: tree (folders / endpoints / scenario folders with multi-level folders, multi-select batch ops, context menus) + request history.
- Request editor: method (including `GRPC`) + URL (supports `{{variables}}`, paste-to-import cURL) → save / send / generate code;
  config tabs **Params / Headers / Body / Auth / Path / Scripts / Examples / Code**;
  secondary views **Debug / Design / Docs preview / Test Cases / Mock** (the old standalone Tests / Docs tabs are gone).
- Response pane: status / duration / size / headers / pretty JSON tree / Raw / sent-request snapshot / download.

### Other workbenches (screenshots in README and on the website)

| Route | UI | Screenshot |
|---|---|---|
| `/integration` | Integration tests (scenario library / workflow editor / test suites / run history) | `imags/integration.webp` |
| `/ai-test` | AI test automation workspace | `imags/ai-test.webp` |
| `/realtime` | Realtime debugging (WebSocket / SSE, pop-out window) | `imags/realtime.webp` |
| `/graphql` | GraphQL debugging view | `imags/graphql.webp` |
| `/plugins` | Plugin center (market / installed / permissions / logs) | `imags/plugins.webp` |

## 8. Key data flows

### 8.1 Sending a request

```text
Frontend EndpointEditor (Send)
  → useMiyoApi.executeRequest({ spec, environment_id, project_id })
  → IPC invoke('plugin:miyo|execute_request')
  → miyo-tauri commands::request::execute_request
  → miyo-core variable engine resolves {{name}} (environment > project > built-ins)
  → miyo-http builds the reqwest request (Auth / Body / Headers / Cookie / proxy / timeout)
  → target server
  ← response → miyo-http parses (status / headers / body / duration / size)
  ← also written to miyo-storage request_histories
  ← ExecuteResponse returned (with the actually-sent RequestSnapshot; display-only, never persisted)
  ← → frontend ResponsePanel renders response and the Request tab
```

Requests can be cancelled anytime (`cancel_request`, abort token); downloads stream to disk; timeout follows `spec.timeout_ms → global setting → 300s` consistently on both sides.

### 8.2 Mock server

```text
Settings / top-bar "Start Mock"
  → mock_start → miyo-mock::start (port probing from 4010)
  → axum routing:
     mock rules first (method + path + headers + query + body template)
     fallback: the endpoint's saved "response examples"
  template vars: {{params.*}} {{query.*}} {{headers.*}} {{mock.uuid|email|name|word|timestamp|int}}
  delay_ms / fault_rate_pct + fault_status / hot reload after edits
```

### 8.3 OAuth2

```text
Auth panel "Authorize"
  → oauth_authorize: starts a local callback port, opens the authorize URL in the system browser
  → callback captures the code → oauth_access_token: exchanges & stores the token
  → send attaches the Authorization header / cookies automatically
```

### 8.4 Integration test run chain

```mermaid
sequenceDiagram
    participant UI as Integration / Suite views
    participant CMD as miyo-tauri scenarios / test_suites
    participant TASK as miyo-tasks registry
    participant RUN as miyo-test::runner
    participant HTTP as miyo-http
    participant DB as SQLite

    UI->>CMD: run_scenario(run_id)
    CMD->>TASK: register cancellable task
    CMD->>RUN: run_scenario_lifecycle(setup → main → teardown)
    loop each step
        RUN->>HTTP: send request after resolving {{variables}}
        HTTP-->>RUN: status / body / duration
        RUN->>RUN: assertions + extract into variable table
        RUN-->>UI: progress events (phase / done / total)
    end
    RUN-->>CMD: ScenarioRunResult (per-step results / variables)
    CMD->>DB: write scenario_runs / run_history
    UI->>CMD: history / compare / export (CSV / JSON)
    UI->>CMD: cancel_scenario_run (optional)
```

Test suite batches (`run_test_suite_batch`) orchestrate the scenario runner: serial / parallel (1–50), failure policy (continue / stop / retry / skip not-started), pause / resume / cancel; batch state and per-item results are stored in `test_run_batches` / `test_run_batch_items`; batches left behind by a crash are marked `interrupted` on startup and can be resumed or rerun. See [TEST-SUITES.md](../TEST-SUITES.md).

### 8.5 AI agent data flow

```text
External AI clients (Claude Code / Cursor / OpenCode)
  ├─ stdio MCP → miyo-mcp process ─┐
  └─ HTTP + Bearer ────────────────┤
                                    ▼
          miyo-agent control plane (loopback only 127.0.0.1:4110~4129, token 0600)
            ├─ unified registry (48 tools: read / write / execute tiers + per-tool switches)
            ├─ permission matrix enforced server-side + secret redaction (__MIYO_REDACTED__)
            └─ dispatches to the same commands/domain layer as the desktop UI → SQLite → UI refreshes live
```

The in-app AI test workspace (`/ai-test`) shares the same tool registry, but the model call is issued by `miyo-ai` directly (OpenAI-compatible Base URL / API key / model): streaming output → tool calls → **side-effecting tools pause on an approval card until the user confirms** → artifacts (scenario draft / test-case draft / fix suggestion / coverage report / dependency graph) attach to the session. See [AGENT.md](AGENT.md) and [MCP-INTEGRATION.md](../MCP-INTEGRATION.md).

## 9. Plugin system: lifecycle and sidecar communication

The full 2.0 specification lives in `docs/plugin/` ([ARCHITECTURE](../plugin/ARCHITECTURE.md) / [LIFECYCLE](../plugin/LIFECYCLE.md) / [SIDECAR](../plugin/SIDECAR.md) / [MANIFEST](../plugin/MANIFEST.md) / [PERMISSIONS](../plugin/PERMISSIONS.md) / [SIGNING](../plugin/SIGNING.md) / [MARKETPLACE](../plugin/MARKETPLACE.md)); this is the main line.

### 9.1 Lifecycle (12 stages)

```mermaid
stateDiagram-v2
    [*] --> installed: install (inspect / verify signature / confirm permissions)
    installed --> enabled: enable (deps / compatibility / integrity)
    enabled --> installed: disable (stop sidecar first)
    enabled --> error: activation or runtime failure
    error --> enabled: re-enable
    installed --> [*]: uninstall (optionally keep data)
    enabled --> [*]: uninstall
```

Stages: Discover (market index) → Install (local `.miyo` / remote URL / builtin) → Validate (strict Manifest parse + integrity + Ed25519 signature + compat / SDK / dependency checks) → write to disk (staging + atomic rename) → Enable (DFS dependency check) → Initialize (session credentials + SDK ctx + dynamic routes / nav) → Activate / Execute (RPC whitelist + per-call permission + circuit breaker) → Deactivate → Disable → Uninstall (optional data archive) → Upgrade (snapshot into `plugin_versions`, rolling 10) → Rollback. Disabling returns to `installed`; there is no separate `disabled` state.

### 9.2 Sidecar communication (`sidecar.protocol = 1`)

```mermaid
sequenceDiagram
    participant Host as miyo-sidecar supervisor
    participant SC as Plugin sidecar process
    Host->>Host: spawn (env_clear + whitelist; token via stdin)
    Host->>SC: hello {token, protocol}
    SC-->>Host: hello_ack {echoed token, version}
    Host->>SC: ping (10s)
    SC-->>Host: pong
    Host->>SC: req {id, method, params}
    SC-->>Host: res {ok, result / error}
    SC-->>Host: evt (long-task progress / batches)
    SC-->>Host: log → plugin_logs
```

- **Transport**: stdio, 4-byte little-endian length prefix + UTF-8 JSON frames, 8 MiB max per frame; no listening port, no named pipes.
- **Security**: the token is sent over stdin and echoed in `hello_ack` (never in argv, invisible to `ps`); `env_clear` + minimal environment; the executable must live inside the package and pass the file manifest check.
- **Supervision**: heartbeat 10s (dead when 30s without pong); `on-crash` exponential backoff 1s→16s, more than 5 restarts within an hour → give up and mark `error`; max 8 sidecars total, 1 per plugin; a restart gate blocks disabled/uninstalled plugins from reviving.
- **Isolation boundary (honest)**: Linux `setsid` + `RLIMIT_AS` / `RLIMIT_NOFILE`; macOS `setsid` + `RLIMIT_NOFILE` (Darwin does not support `RLIMIT_AS`); Windows Job Object (memory cap + `TerminateJobObject`). This is **process-level isolation and resource limits**, not a security sandbox (no seccomp / seatbelt / AppContainer).
- **Long-task model**: `req` is short RPC only; consumption / batching use "start → return task_id → `evt` progress → separate cancel RPC"; disabling / uninstalling kills the process group.
- Kafka (`com.miyo.kafka` 0.1.3) and XXL-JOB (`com.miyo.xxl-job` 0.0.1) are the two official `ui-sidecar` plugins; Java debugging is a built-in workbench whose attach launcher is a one-shot process outside this module.

## 10. Data storage boundaries

| Item | Location | Notes |
|---|---|---|
| Main database | `{data_dir}/miyo.db` | Single SQLite file; 44 SQLx migrations (`001`–`044`); **applied migration files must never be modified** |
| Data directory | macOS `~/Library/Application Support/Miyo`, Windows `%APPDATA%\Miyo`, Linux `~/.local/share/Miyo`; dev uses `Miyo-dev` | `MIYO_DATA_DIR` > `data_dir.txt` > default |
| Encryption key | `{data_dir}/master.key` | AES-256-GCM for env values and plugin credentials; losing it makes data undecryptable |
| Upgrade snapshots | `{data_dir}/snapshots/` | Automatic pre-migration snapshots, keep 5 |
| Logs | `{data_dir}/logs/miyo.log` | Key operations at `tracing::info`; feedback reports attach the last 500 lines |
| Reports / exports | `{data_dir}/reports/`, `{data_dir}/exports/` | Diagnostics reports, exports |
| Agent credentials | `{data_dir}/agent-port` (digits only), `{data_dir}/agent-token` (0600) | Actual control-plane port and bearer token; separate sets for dev and release |
| Plugin data | DB `plugin_data` / `plugin_data_archive` / `plugin_logs`; files `{data_dir}/plugin-data/<id>/{data,cache,tmp}` | Row-level isolation; cascade on uninstall, archived when `keepData` |
| Plugin install dir | Inside the managed `plugins_root` | Uninstall may only delete inside that directory; version snapshots in `plugin_versions` |
| Java debugging | `java_projects` / `java_invocations` tables + `{data_dir}/java` components | Invocation audit rolls over 200 rows |
| Team sync | Git remote snapshots + `{data_dir}/sync/backups/` | Local SQLite stays the single source of truth; S3 / database remotes are planned |

## 11. Security and permission boundaries

- **Local-first**: no account, no cloud; outbound network happens only for request execution, Mock, the agent control plane (loopback), plugin sidecars (Kafka / XXL-JOB Admin) and update checks.
- **Credential protection**: env values and plugin passwords / private keys are AES-256-GCM encrypted with a key that never leaves the machine; plugin config APIs return only `has_password`.
- **Control plane**: binds `127.0.0.1` only (Host header must be 127.0.0.1 / localhost / ::1) and requires a bearer token on every route; write tools are tiered and individually switchable; run history and `get_environment` redact secrets (`__MIYO_REDACTED__`).
- **Plugin permissions**: the manifest declares a closed permission set (`std.*` / `runtime.process.*` / `java.*` …), confirmed item by item at install (High permissions ticked separately); the backend enforces granted permissions per call — the SDK layer is only defence in depth.
- **Java attach**: injection requires user confirmation; the agent binds loopback only with token auth; dangerous-class blacklists on both sides; methods are risk-graded with concurrency / rate / timeout limits.
- **Frontend isolation**: plugin UIs run inside a sandbox iframe and talk to the host over a hardened RPC bridge.
- **Initialisation**: pre-migration snapshot + integrity self-check; `reset_dev_database` runs only in dev builds.

## 12. CI and release flow

### 12.1 CI (`.github/workflows/ci.yml`, push to main / PRs)

| Job | Contents |
|---|---|
| Test & Check | `cargo fmt --all --check`, `cargo check --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`; export miyo-core TS bindings and verify `frontend/src/types/generated` has no drift; `scripts/plugin_release.test.mjs` |
| Desktop shell compile (windows) | Build `frontend/src-tauri` shell on a Windows runner (preceded by dist build, `ensure-mcp-bin`, `ensure-java-jars`) |
| Plugin crates (Linux/macOS/Windows) | `cargo test -p miyo-plugin -p miyo-sidecar -p miyo-storage` |
| Java Attach | agent / launcher unit tests + real JVM e2e (`--include-ignored`) |
| Check & Test (miyo-tauri plugin) | standalone workspace checks / tests (including permission consistency) |
| Build (Vue frontend + Tauri shell) | frontend lint / unit tests / build, shell checks, Playwright E2E (browser mode) |
| Kafka / XXL-JOB plugins (3-OS matrix) | fmt / clippy / tests / build checks for plugin sidecar and UI |

### 12.2 Release

| Workflow | Trigger | Action |
|---|---|---|
| `release.yml` | `v*` tag or manual | multi-platform packages (NSIS / dmg / deb / rpm / AppImage) into a draft GitHub Release; bump versions with the `release` skill (`node scripts/release.mjs`) |
| `plugin-release.yml` | `kafka-v*` / `xxl-job-v*` tag or manual | four-platform `.miyo` packages + `SHA256SUMS.txt`, signed and published, and the market index is synced |
| `gh-pages.yml` | changes under `website/**`, user guide / agent / migration / plugin docs, `CHANGELOG.md` … | `node scripts/build_site_docs.mjs` renders markdown into `website/docs/**`, uploads and deploys GitHub Pages |
| `gitee-mirror.yml` | push to main | mirror to Gitee (see [MIRROR_CN.md](../MIRROR_CN.md)) |

See [RELEASE.md](../RELEASE.md) and [DEPLOY.md](../DEPLOY.md) for the release flow, [UPDATER.md](../UPDATER.md) for auto-update, and [DOC_CHECKLIST.md](../DOC_CHECKLIST.md) for documentation rules.

## 13. Documentation index

| Document | Content |
|---|---|
| [README.md](../../README.md) / [README.zh-CN.md](../../README.zh-CN.md) | Product intro, downloads, building |
| [USER_GUIDE.md](USER_GUIDE.md) | End-user manual (English, 17 sections) |
| [PLUGINS.md](PLUGINS.md) | Plugins & workbenches (Java / Kafka / XXL-JOB) |
| [AGENT.md](AGENT.md) | AI agent integration (MCP / HTTP control plane) |
| [ARCHITECTURE.md](../ARCHITECTURE.md) | Architecture overview (Chinese) |
| [plugin/ARCHITECTURE.md](../plugin/ARCHITECTURE.md) | Plugin system 2.0 detailed architecture (Chinese) |
| [TEST-SUITES.md](../TEST-SUITES.md) / [TEST-HISTORY.md](../TEST-HISTORY.md) | Suites & batches / run history (Chinese) |
| [SPEC.md](../SPEC.md) | Historical spec, frozen (Chinese) |
| [TAURI_MIGRATION.md](../TAURI_MIGRATION.md) | Dioxus → Tauri migration record (Chinese) |
| [DEPLOY.md](../DEPLOY.md) / [RELEASE.md](../RELEASE.md) | Packaging / release (Chinese) |
