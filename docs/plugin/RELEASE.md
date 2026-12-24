# 官方插件发布

Miyo 插件有两条发布路径，不要混用。

## 1. 内置插件

例如 Java 调试。清单编译进主程序，随 Miyo `v*` 发版一起升级。没有独立插件 Release。

## 2. 独立官方插件

带原生 Sidecar、需要和主程序版本解耦的官方插件，走共用 workflow [`.github/workflows/plugin-release.yml`](../../.github/workflows/plugin-release.yml)。

当前登记：

| 插件 | 目录 | tag |
|---|---|---|
| Kafka | `plugins/kafka` | `kafka-v<version>` |

发布步骤：

1. 更新该插件 `manifest.json` 的 `version`
2. 推送 tag，例如 `kafka-v0.1.1`
3. workflow 按 `.github/plugin-release.json` 解析插件，四平台构建、签名、上传
4. 创建 GitHub Release，并设置 `make_latest: false`
5. 同步 `docs/market/index.json`：更新该插件的 `version`、`min_app_version`、`permissions` 与 `downloads` 四平台下载地址（指向 `releases/download/<tag_prefix><version>/<id>-<version>-<platform>.miyo`）；`scripts/plugin_release.test.mjs` 会校验索引与 manifest 一致

新增一个独立插件时：

1. 在 `.github/plugin-release.json` 增加登记
2. 提供 `plugins/<name>/scripts/package.sh`，支持 `--skip-build`
3. 使用 `<name>-v<version>` tag

不要再为每个插件复制一份 release workflow。

## 签名与 latest

- 官方发布读取 Secret `MIYO_PLUGIN_SIGNING_SEED`，并设置 `MIYO_REQUIRE_SIGNATURE=1`
- 插件 Release 必须 `make_latest: false`
- 发布后 workflow 会确认 `releases/latest` 仍指向 `v*` 主程序 tag
