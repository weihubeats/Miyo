# 插件市场方案

> 实现：`docs/market/index.json`（官方静态索引，编译期嵌入）+
> `plugin_market_index` 命令 + PluginsView 市场页签。

## 设计原则

按任务书要求：「市场暂时先使用官方静态索引，不引入复杂服务端架构」。

- **本期**：编译期嵌入的静态 JSON（`include_str!`），零网络依赖、零服务端；
- **路线图**：设置项 `plugin.market.url` 指向远端索引（同 schema），签名验证
  后合并展示；分发即 GitHub Releases 的 .miyo 附件——不做服务端。

## 功能矩阵

| 功能 | 状态 | 说明 |
|---|---|---|
| 官方插件 | ✅ | 内置目录（编译期嵌入 manifest）+ 索引条目合并展示 |
| 第三方插件 | ✅ | 索引条目（无内置目录命中时：复制下载地址 + 获取引导） |
| 搜索 | ✅ | 名称 / ID / 描述（大小写不敏感） |
| 分类 | ✅ | debuggers / examples / tools…（索引 category 字段驱动） |
| 版本 | ✅ | 已安装版本与目录版本比对（更新按钮） |
| 作者 / 描述 | ✅ | 卡片展示 |
| 权限清单 | ✅ | 安装前风险着色 chips（最小知情） |
| 更新日志 | ✅ | 索引 changelog 字段（详情抽屉概览） |
| 下载和安装 | ✅ | 复制下载 URL → 本地 .miyo 检视安装（签名信任流）；内置命中直接安装 |
| 启用 / 禁用 / 卸载 | ✅ | 已安装页签（builtin/local 同规则） |
| 更新 | ✅ | builtin：plugin_update_builtin；local：从 .miyo 包更新（检视流） |
| 回滚 | ✅ | 本地包：版本历史 + 备份目录换回（确认弹窗 / 详情页） |
| 配置 | ✅ | config_schema 驱动表单（会话凭证保护） |
| 日志 | ✅ | 级别过滤 + audit 置顶 |
| 权限管理 | ✅ | 批准快照复选框 + 收权即时生效 + 审计 |
| 运行状态 | ✅ | 激活耗时/次数 + Sidecar（PID/版本/重启数） |
| 签名状态 | ✅ | official/foreign/unsigned 三级徽章 |
| 文件完整性 | ✅ | files_verified + 最近校验时间 + 手动校验按钮 |
| 加载耗时 | ✅ | activate ms 计量 |
| 最近错误 | ✅ | error 态现场 + 恢复按钮 |

## 索引 schema（docs/market/index.json）

```json
{
  "version": 1,
  "updated_at": "2026-11-19",
  // 可选：Ed25519 签名（官方 keyring 验证；存在但验证失败 = 索引被篡改，宿主硬失败）
  "signature": "<128 hex>",
  "plugins": [
    {
      "id": "com.example.hello-world",
      "name": "Hello World 示例",
      "version": "0.1.0",
      "authors": ["Miyo Examples"],
      "description": "…",
      "category": "examples",
      "permissions": ["std.storage", "…"],
      "min_app_version": "0.0.60",
      "sdk_version": 1,
      "changelog": "…",
      "download_url": "https://github.com/…",
      // 可选：卡片 / 详情图标（IconName 或 data:image/* 内联品牌图标）
      "icon": "data:image/svg+xml;base64,…",
      // 可选：按平台下载（含原生二进制的插件）。键与 manifest.platforms 同口径
      // （macos-arm64 / macos-x64 / linux-x64 / windows-x64 等）；宿主通过
      // plugin_market_index 下发当前平台键，前端优先取 downloads[platform]，
      // 缺失时回退 download_url；均无则标记「当前平台不支持」。
      "downloads": {
        "macos-arm64": "https://github.com/…",
        "macos-x64": "https://github.com/…",
        "linux-x64": "https://github.com/…",
        "windows-x64": "https://github.com/…"
      }
    }
  ]
}
```

**签名流程**：`MIYO_PLUGIN_SIGNING_SEED=<seed> node scripts/sign_plugin.mjs sign-index docs/market/index.json`
（payload = 去除 `signature` 键后的规范化 JSON，键名字典序递归排序；与 Rust
`miyo_plugin::market::verify_market_index` 同口径）。信任级：unsigned（随应用
静态分发，现状）/ official（签名命中 keyring，市场页展示「官方签名索引」徽章）；
signed-but-foreign（验证失败）一律硬失败拒绝展示。

新增官方插件：改 `docs/market/index.json` +（如随应用内置）在
`crates/miyo-plugin/builtins/` 加目录 + 前端 `builtinModules.ts` 注册 loader。

## 官方市场条目（当前）

| 插件 ID | 名称 | 版本 | 分发方式 |
|---|---|---|---|
| `com.miyo.java-debug` | Java 方法调试 | 0.1.0 | 内置目录（随应用打包） |
| `com.miyo.kafka` | Kafka 调试 | 0.1.3 | 独立四平台 `.miyo` Release（`kafka-v0.1.3`） |
| `com.miyo.xxl-job` | XXL-JOB 管理工作台 | 0.0.1 | 独立四平台 `.miyo` Release（`xxl-job-v0.0.1`） |

外部插件（Kafka / XXL-JOB）在市场页按当前宿主平台解析 `downloads[platform]`：
命中时走「远程安装」（下载 → 检视 → 权限确认 → 安装 → 启用），缺失当前平台地址时
展示「当前平台不支持」并禁用安装按钮；无内置 catalog 命中时仍提供复制真实下载地址
与本地 `.miyo` 检视安装。所有市场分发生效前由宿主校验 Ed25519 签名，篡改索引直接
拒绝展示。
