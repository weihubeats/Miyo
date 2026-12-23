# 官方插件发布

Miyo 插件有三条发布路径，不要混用。

## 1. 内置插件

例如 Java 调试。清单编译进主程序，随 Miyo `v*` 发版一起升级。没有独立插件 Release。

## 2. 市场示例插件

纯 UI、平台无关的示例插件由主程序 `release.yml` 调用 `scripts/pack_market_plugins.sh`，附件挂在 Miyo 自己的 GitHub Release 上。市场索引下载地址使用 `releases/latest/download/...`，因此 GitHub latest 必须始终指向 Miyo 主程序。

含平台二进制的示例插件如果没有在发版矩阵里先编出 sidecar，打包脚本会跳过。

## 3. 独立官方插件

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

新增一个独立插件时：

1. 在 `.github/plugin-release.json` 增加登记
2. 提供 `plugins/<name>/scripts/package.sh`，支持 `--skip-build`
3. 使用 `<name>-v<version>` tag

不要再为每个插件复制一份 release workflow。

## 签名与 latest

- 官方发布读取 Secret `MIYO_PLUGIN_SIGNING_SEED`，并设置 `MIYO_REQUIRE_SIGNATURE=1`
- 插件 Release 必须 `make_latest: false`
- 发布后 workflow 会确认 `releases/latest` 仍指向 `v*` 主程序 tag
