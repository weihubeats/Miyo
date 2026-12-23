# Kafka 插件发布说明

## 版本与 Tag

- 插件版本唯一来源：`plugins/kafka/manifest.json` 的 `version`；
- 发布 tag：`kafka-v<version>`（例如 `kafka-v0.1.0`），与 Miyo 主程序的 `v*` 发布互不干扰；
- 插件 GitHub Release 必须设置 `make_latest: false`，不得占用 `releases/latest`。Miyo 检查更新、Java 组件下载和市场示例包都走 `releases/latest/download`；
- 发布工作流会校验 tag 与 manifest 版本一致，不一致直接失败。

## 构建矩阵

共用 workflow [`.github/workflows/plugin-release.yml`](../../../.github/workflows/plugin-release.yml) 读取 [`.github/plugin-release.json`](../../../.github/plugin-release.json)，在以下原生 runner 上分别构建：

| Runner | 插件平台标记 | 产物 |
|---|---|---|
| `macos-15` | `macos-arm64` | `com.miyo.kafka-<version>-macos-arm64.miyo` |
| `macos-15-intel` | `macos-x64` | `com.miyo.kafka-<version>-macos-x64.miyo` |
| `ubuntu-latest` | `linux-x64` | `com.miyo.kafka-<version>-linux-x64.miyo` |
| `windows-latest` | `windows-x64` | `com.miyo.kafka-<version>-windows-x64.miyo` |

每个平台独立编译 Sidecar，因此每个 `.miyo` 只携带对应平台的 `bin/kafka-sidecar`（Windows 为 `.exe`），并在包内 manifest 中写入 `platforms` 与正确的 `sidecar.executable`。Windows runner 上 Sidecar 必须用默认 shell 构建，不能放进 Git Bash：Git Bash 自带的 perl 缺少 OpenSSL 配置所需模块。

## 签名与完整性

发布工作流要求：

- Secret `MIYO_PLUGIN_SIGNING_SEED` 为官方 Ed25519 种子（64 位 hex）；
- 设置 `MIYO_REQUIRE_SIGNATURE=1`；未配置密钥时 `scripts/pack_plugin.sh` 直接失败，不会产出未签名发布包；
- `pack_plugin.sh` 在打包前生成全文件 `files` 清单与 `signature`，并写入包内 `manifest.json`；
- 发布附件包含 `SHA256SUMS.txt`，安装前可核对下载文件。

本地无密钥时可生成未签名包用于验收，但它不能作为官方发布包。签名信任级与官方公钥 keyring 见 [插件签名文档](../../../docs/plugin/SIGNING.md)。

## 发布步骤

```bash
# 1. 更新 plugins/kafka/manifest.json 版本并验证
cd plugins/kafka/ui && npm ci && npm run typecheck && npm run build && npm run check
cd ..
# 2. 本地检查（未签名）
./scripts/package.sh

# 3. 提交并推送 tag
git tag kafka-v0.1.0
git push origin kafka-v0.1.0
```

推送 tag 后，工作流完成四平台构建、签名、上传，并由 `publish` job 创建 GitHub Release 与 `SHA256SUMS.txt`。该 Release 不会成为 GitHub latest。也可在 GitHub Actions 页面手动触发并填写已推送的 tag。

## 升级与回滚验收

宿主插件生命周期提供：

- 安装 / 更新：`.staging-*` 解包校验 → 停旧 Sidecar → 原子换入 → `.rollback-com.miyo.kafka` 保留旧版本；
- 回滚：`plugin_versions` 快照 + `.rollback-com.miyo.kafka` 原样换回，Sidecar 下次启用时使用旧二进制；
- 卸载：清理安装目录与 `.rollback-com.miyo.kafka`，按 `keepData` 处理插件数据。

本地验证命令：

```bash
cargo test --manifest-path crates/miyo-tauri/Cargo.toml --lib commands::plugins::tests
```

## 依赖隔离检查

```bash
# 主程序 workspace 不应包含 rdkafka
cargo tree --manifest-path frontend/src-tauri/Cargo.toml -i rdkafka
# 只有 Kafka Sidecar 的独立 workspace 包含 rdkafka
cargo tree --manifest-path plugins/kafka/sidecar/Cargo.toml -i rdkafka
```

第一条命令应返回 “did not match any packages”，第二条应列出 `miyo-kafka-sidecar -> rdkafka`。Kafka Sidecar 是独立 Cargo workspace（`plugins/kafka/sidecar/Cargo.toml` 内 `[workspace]`），不会进入 Miyo 核心安装包的依赖图。
