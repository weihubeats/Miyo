# Kafka 插件安装、升级与卸载

## 支持环境

| 平台 | 包内 Sidecar | 说明 |
|---|---|---|
| macOS 12+ | `bin/kafka-sidecar`（arm64 / x64 分别打包） | 使用系统 WebKit；Sidecar 为独立原生进程 |
| Windows 10/11 x64 | `bin/kafka-sidecar.exe` | Sidecar 运行在 Job Object 内，随 Miyo 退出终止 |
| Linux x64 | `bin/kafka-sidecar` | 需要可用的 glibc 用户态；OpenSSL 随 Sidecar 静态构建 |

- 最低 Miyo 版本：`0.0.86`（见 `plugins/kafka/manifest.json` 的 `min_app_version`）。官方签名依赖该版本起内置的插件签名公钥 #2。
- 插件自带 Kafka 客户端（`rdkafka` / librdkafka），**不需要**用户另外安装 Java、Kafka CLI 或 librdkafka。
- `com.miyo.kafka-<version>-<platform>.miyo` 是单平台包；不要把 macOS 包安装到 Windows 或 Linux，也不要混用 arm64 与 x64 包。安装器会按 `manifest.platforms` 校验。

## 官方插件独立分发

Kafka 插件与 Miyo 主程序独立构建、独立发布、独立升级：

- 插件版本只由 `plugins/kafka/manifest.json` 的 `version` 管理；
- 发布 tag 使用 `kafka-v<version>`，由共用 workflow [`.github/workflows/plugin-release.yml`](../../../.github/workflows/plugin-release.yml) 按平台构建并发布 GitHub Release；该 Release 不占用 GitHub latest；
- 发布包必须由 `MIYO_PLUGIN_SIGNING_SEED` 对应的官方 Ed25519 密钥签名；流水线设置 `MIYO_REQUIRE_SIGNATURE=1`，缺少密钥会直接失败；
- 发布产物同时提供 `SHA256SUMS.txt`，安装前可核对；
- Kafka 客户端依赖只存在于 `plugins/kafka/sidecar/Cargo.toml` 的独立 workspace 中，不会进入 Miyo 根 workspace 或核心安装包。

## 安装

### 从官方发布包安装

1. 打开 Miyo 的插件管理页，选择「安装本地插件」并选中对应平台的 `.miyo` 文件；
2. 检查页会显示插件 ID、版本、签名信任级与文件完整性结果；
3. 官方签名包可直接确认安装；未签名或第三方签名包必须显式勾选信任；
4. 安装完成后点击「启用」。启用时前端先启动 Sidecar，握手成功后才注册导航与沙箱 iframe；Sidecar 启动失败时插件进入 `error` 状态，不会留下可导航但无后端的半激活页面。

### 本地构建安装包

```bash
cd plugins/kafka/ui
npm ci
cd ..
./scripts/package.sh
```

产物位于 `plugins/kafka/packages/com.miyo.kafka-<version>-<platform>.miyo`。未设置 `MIYO_PLUGIN_SIGNING_SEED` 时产物为未签名包，仅适合本地验收；官方发布必须签名。`--skip-build` 可跳过 UI / Sidecar 构建，直接打包已有产物。

## 启用、停用与 Sidecar 生命周期

- **启用**：启动 `bin/kafka-sidecar`，通过 stdin 完成 `hello / hello_ack` 握手（token 不进入 argv），随后注册插件工作台。
- **停用**：停止 Sidecar 进程组，取消全部消费任务并释放运行连接；连接配置保留；停用状态等价于 `installed`，不会自动重启。
- **Sidecar 异常退出**：`restart_policy: on-crash` 按 1s → 2s → 4s → 8s → 16s 退避重启；1 小时内超过 5 次重启后放弃恢复并在界面显示错误。停用 / 卸载后的崩溃重启会被生命周期门禁阻止。
- **Miyo 退出**：Supervisor 终止全部 Sidecar 进程组（Unix）或关闭 Job Object（Windows），避免僵尸进程和孤儿进程。
- **插件数据**：连接配置保存在 `{data_dir}/plugin-data/com.miyo.kafka/data/connections.json`；`MIYO_DATA_DIR` 未设置时 `{data_dir}` 为系统数据目录下的 `Miyo`（开发构建为 `Miyo-dev`），Windows 为 Roaming 数据目录，macOS 为 `~/Library/Application Support/Miyo`，Linux 为 `~/.local/share/Miyo`。

## 升级与回滚

升级和回滚由 Miyo 插件生命周期统一管理，Kafka 插件沿用同一机制：

1. **升级**：安装新版本 `.miyo`。安装器先解包到 `.staging-*` 并校验全部文件，然后停止运行中的 Sidecar，原子换入新目录；旧版本保留在 `.rollback-com.miyo.kafka/` 作为回滚快照，更新记录写入插件版本历史。
2. **回滚**：在插件详情中执行「回滚到上一版本」。当前目录先移开，`.rollback-com.miyo.kafka/` 原子换回，Sidecar 在下次启用时使用旧二进制；快照使用后删除，防止重复回滚到同一版本。
3. **连续升级**：每次升级前会先移走上一轮 `.rollback-*`，升级成功后再清理临时目录；升级成功后只保留最近一次升级前的版本作为回滚点。
4. **失败保护**：解包、文件清单校验或数据库更新失败时，现有版本目录会恢复，插件不会被半更新；Sidecar 若正在运行，更新前已停止，失败后需手动重新启用。

> 回滚只保留最近一版。需要回退多个版本时，请依次安装对应的已发布 `.miyo`。

## 卸载与文件清理

卸载时宿主先停止 Sidecar，再删除插件行与会话，并清理下列运行时文件：

- 安装目录 `{data_dir}/plugins/com.miyo.kafka/`（含 `index.html`、`manifest.json`、`bin/kafka-sidecar`）；
- 更新留下的回滚备份 `{data_dir}/plugins/.rollback-com.miyo.kafka/`；
- 未完成安装 / 升级遗留的 `.staging-*` 由宿主按存在时间清理（超过 1 小时的孤儿目录在后续安装 / 更新时回收）。

卸载确认框的「保留插件数据」决定用户数据：

| 选项 | 行为 |
|---|---|
| 保留插件数据（默认） | 保留 `{data_dir}/plugin-data/com.miyo.kafka/` 与插件私有 KV 归档；重新安装后恢复 KV |
| 不保留插件数据 | 同时删除 `plugin-data/com.miyo.kafka/`、插件 KV 与归档 |

连接配置文件包含加密凭据；卸载后不会留在安装目录中。需要彻底清除凭据时请选择「不保留插件数据」，并确认 `{data_dir}/plugin-data/com.miyo.kafka/` 已不存在。

## 本地 dev 调试

`npm run tauri dev` 的 debug 构建默认在每次启动前执行 `reset_dev_database()`，删除 dev 数据目录下的数据库并重新写入种子数据。该清理同时会删除 `plugins` 表，因此通过本地包安装的外部插件在普通 dev 重启后会消失；这是 dev 清库的默认行为，不是安装失败。

调试插件时，首次在 dev 应用中安装 `.miyo` 包后，用环境变量保留数据库再重启：

```bash
MIYO_DEV_KEEP_DB=1 npm --prefix frontend run tauri dev
```

设置后跳过本次启动的 dev 清库，已安装插件记录、插件数据与普通 Dev 数据都会保留；需要恢复干净种子数据时去掉该变量重启即可。当前 debug 二进制通过 Vite 的 `http://localhost:5173` 加载前端，插件激活、Sidecar 启动与退出回收均在 Miyo 桌面窗口中执行，不依赖 Chrome 预览。

## 从源码运行 Sidecar（开发）

```bash
MIYO_KAFKA_SIDECAR_BACKEND=simulated cargo run \
  --manifest-path plugins/kafka/sidecar/Cargo.toml --bin kafka-sidecar
```

该入口只用于 IPC 联调；模拟后端不提供真实 Kafka Topic / 消息 / Consumer Group 结果。
