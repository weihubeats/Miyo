# Miyo Plugins & Developer Workbenches

Miyo ships **Java live method debugging** (`com.miyo.java-debug`) as a built-in workbench, and offers a **Kafka dashboard** (`com.miyo.kafka`) plus an **XXL-JOB management workbench** (`com.miyo.xxl-job`) as independent `ui-sidecar` plugins. All three follow Miyo's local-first principles: no cloud account, credentials stay on your machine, and destructive actions require explicit confirmation.

> Plugins are distributed through the signed plugin market; lifecycle (install → enable → update / roll back → disable → uninstall) and permission confirmation are documented in [PLUGIN-SYSTEM.md](../PLUGIN-SYSTEM.md) and [plugin/MARKETPLACE.md](../plugin/MARKETPLACE.md).

> The screenshots below use fictional sample data to show the real plugin UI layout; cluster names, topics and message payloads are examples only.

![Plugin center · official signed market](../imags/plugins.webp)

## Java Live Method Debugging (Attach 2.0)

**What it does**: discover local JVMs, dynamically inject a debugging Agent, browse loaded classes / Spring Beans / methods and invoke them via controlled reflection — **zero source changes**, no SDK dependency, no `pom.xml` / `build.gradle` edits, no restart.

**Where to find it**: Miyo sidebar → "Java 方法调试" (Java method debugging) → "本地进程 (Attach)" mode by default.

![Java live debugging workbench](../imags/java-debug.webp)

### Key capabilities

| Capability | Details |
| --- | --- |
| Local JVM discovery | OS process scan + Attach Listener cross-check; sanitized command lines and JVM args; JDK version, uptime and attachability shown per process |
| Consent-based Agent injection | High-risk action with a confirmation dialog; `miyo-attach-launcher.jar` attaches via the JDK Attach API and injects `miyo-java-agent.jar`; the Agent listens on loopback only with token auth |
| Class / Bean / method browser | Business-code-first classification (application / Spring Bean / dependency / JDK / unknown), search and filtering, Spring context and Bean listing |
| Controlled reflective invocation | Per-method risk levels (`safe` / `instance` / `destructive` / `blocked`), Bean / static / new-instance resolution, schema-driven form + JSON argument editors, one-click "save to project" and "save as test case" |
| Safety model | Injection consent + token auth + blacklists + assignability checks; extra confirmation for dangerous calls; Agent can be unloaded (loaded classes cannot — honest semantics) |
| Compatibility | Keeps the v1 "Runtime SDK" mode for legacy projects and remote debugging; history, integration-test Java steps and MCP Java tools share one execution pipeline |

### Quick start

1. Start any local Java / Spring Boot application — no dependencies or JVM flags needed.
2. Open "Java 方法调试" in Miyo and wait for the process list to refresh (5s polling), or enter a PID manually.
3. Click "连接" on the target process, review the injection consent dialog and confirm; the top bar shows `已连接` with the PID.
4. Locate a class in the middle browser by category / keyword, pick a method, fill in arguments and run; the right pane shows the JSON result, exception stack and elapsed time.

For the full architecture, Agent protocol v2, classification algorithm, Spring strategy ladder, compatibility matrix and known limits, see **[docs/JAVA-DEBUG.md](../JAVA-DEBUG.md)** (Chinese).

## Kafka Dashboard Plugin (`com.miyo.kafka`)

**What it does**: an independently released and upgraded `ui-sidecar` plugin with a bundled `rdkafka` native sidecar — no Java, Kafka CLI or librdkafka installation required. Current version, minimum Miyo version and platform availability are shown in the plugin center from the market index and plugin manifest.

![Kafka plugin overview](../imags/kafka-overview.webp)

### Key capabilities

| Workspace | Details |
| --- | --- |
| Overview | Cluster Broker / Topic / Partition / Consumer Group health, under-replicated & offline partition alerts, recent activity and Sidecar runtime status |
| Clusters | Multi-cluster connection CRUD, duplicate, set default, test connection and switch; `PLAINTEXT` / `SSL` / `SASL_PLAINTEXT` / `SASL_SSL`, `SASL/PLAIN`, `SCRAM-SHA-256/512`, PEM CA & client certificates |
| Topics | Search, partitions with Leader / Replica / ISR, config inspection, create topic, update configs, add partitions, delete topic (read-only by default; dangerous ops require explicit unlock and exact topic-name confirmation) |
| Produce | Key / Value / Headers editors, JSON / Text / Raw formats, batch import & send, delivery report showing Partition, Offset and duration |
| Consume | Dedicated debug Consumer Group (**never commits offsets; does not affect business groups**), `earliest` / `latest` / offset / timestamp start positions, pause / resume / stop, running state preserved across tabs |
| Consumer Groups | Read-only member assignment, committed offsets, LEO and Lag; Group / Topic / Partition lag diagnostics and history (batched loading for 1300+ group clusters) |
| Message search | Look up Topic messages by business `messageId` or `Partition + Offset`, inspect consumers and infer consumption progress |
| Brokers | Online brokers, rack and leader-partition distribution, healthy vs. problematic partitions |

![Kafka Topics workspace](../imags/kafka-topics.webp)

![Kafka Consumer Groups lag view](../imags/kafka-groups.webp)

![Kafka message producer workspace](../imags/kafka-produce.webp)

### Security & isolation

- Connection passwords and client private keys are encrypted at rest with `miyo-secret` **AES-256-GCM**; APIs only return `has_password` / `has_client_key` booleans, so plaintext never reaches responses, logs or disk.
- Debug consumption uses an isolated Group with manual partition assignment and `enable.auto.commit=false` — **no offset commits or rebalances**, so business consumers are untouched.
- The plugin runs as a supervised Sidecar with handshake auth, crash backoff restart and memory limits; stopping or uninstalling cancels all consume tasks and releases connections.

### Install & upgrade

The Kafka plugin is built and released separately from the Miyo core, as a single-platform package `com.miyo.kafka-<version>-<platform>.miyo` (tag `kafka-v<version>`, officially Ed25519-signed with `SHA256SUMS.txt`):

1. Make sure your Miyo version meets the minimum shown in the plugin center, open "Plugins → Install local plugin" and select the `.miyo` package for your OS/architecture.
2. Review signature trust and file integrity, confirm installation, then click "Enable". Sidecar starts and completes its handshake before the navigation entry and sandboxed iframe are registered.
3. Installing a newer package swaps it in atomically and keeps the previous version as a rollback point; use "Roll back to previous version" in plugin details if needed.

Full installation, configuration, troubleshooting and release docs: **[plugins/kafka/README.md](../../plugins/kafka/README.md)** and **[plugins/kafka/docs/INSTALLATION.md](../../plugins/kafka/docs/INSTALLATION.md)**.

## XXL-JOB management workbench (`com.miyo.xxl-job`)

**What it does**: an independently released `ui-sidecar` plugin managing jobs and scheduling through the XXL-JOB Admin HTTP API — **no direct database access**. Current version, minimum Miyo version and platform availability are shown in the plugin center from the market index and plugin manifest.

### Key capabilities

| Capability | Details |
| --- | --- |
| Admin instances | Multiple instance CRUD / duplicate / set default / test connection; production marking; passwords encrypted with AES-256-GCM, cookies only in Sidecar memory |
| Authentication | Legacy `/login` and 3.2+ xxl-sso with automatic fallback; session expiry surfaced in the UI |
| Dashboard | Job / executor / log statistics, trend charts, failure ranking and recent records |
| Job management | Paged filtering, create / edit / start-stop / delete, manual trigger and log viewing; Cron cross-checked against Admin `nextTriggerTime` |
| GLUE workbench | CodeMirror 6 editing, diff before save, history parsing / comparison / rollback, unsaved-leave guard |
| Cron debugging | Quartz 6/7 validation, templates, time zones, DST and local next-run previews |
| Executors & logs | Executor cards / nodes; paged scheduling and execution logs, failure filter, live tracking, terminate / stop scheduling / re-trigger actions |

### Install

- Install from the plugin market, or download the four-platform `.miyo` packages from the plugin center / matching plugin release and verify with `SHA256SUMS.txt`.
- Full install, configuration, security and troubleshooting: [plugins/xxl-job/README.md](../../plugins/xxl-job/README.md).

## Related documents

- [Java live debugging 2.0 architecture & verification](../JAVA-DEBUG.md) (Chinese)
- [Plugin system: manifest / SDK / permissions / sandbox](../PLUGIN-SYSTEM.md)
- [Plugin market & signing](../plugin/MARKETPLACE.md)
- [Kafka plugin installation & configuration](../../plugins/kafka/docs/INSTALLATION.md)
- [XXL-JOB plugin overview](../../plugins/xxl-job/README.md)
