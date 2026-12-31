# 发布流程

XXL-JOB 插件独立于 Miyo 主程序发布，版本号、tag、构建产物与更新日志都由插件目录管理。发布复用仓库的通用插件发布 workflow，不占用 Miyo 的 GitHub `latest`。

## 版本号来源

升级版本时同步更新以下四处，必须保持一致：

| 位置 | 字段 |
|---|---|
| `plugins/xxl-job/manifest.json` | `version` |
| `plugins/xxl-job/ui/package.json` | `version`（并更新 `ui/package-lock.json` 中对应版本） |
| `plugins/xxl-job/sidecar/Cargo.toml` | `package.version`（同时更新 `Cargo.lock` 中 `xxl-job-sidecar` 条目） |
| `plugins/xxl-job/CHANGELOG.md` | 新增该版本的已发布日期与变更 |

`manifest.json` 的 `min_app_version` 仅在真的使用新宿主能力时提升；`platforms` 保持 `macos-arm64`、`macos-x64`、`linux-x64`、`windows-x64`。

## 发布登记

- `.github/plugin-release.json` 已有 `xxl-job` 条目：
  - `tag_prefix`: `xxl-job-v`；
  - `sidecar_bin`: `xxl-job-sidecar`；
  - `package_script`: `plugins/xxl-job/scripts/package.sh`；
  - `packages_dir`: `plugins/xxl-job/packages`；
  - `docs`: `plugins/xxl-job/docs/`。
- 插件 `manifest.json` 的 `id` 为 `com.miyo.xxl-job`，与 `plugin-release.json` 的 `id` 字段用途不同：前者是插件身份，后者用于产物归档命名。

## 本地构建与打包

```bash
# 1. 构建 UI（产出单文件 plugins/xxl-job/index.html）
cd plugins/xxl-job/ui
npm ci
npm run typecheck && npm test && npm run build && npm run check

# 2. 构建 Sidecar release 可执行文件（使用仓库共享 target/）
cd ../../../..
cargo build --release --manifest-path plugins/xxl-job/sidecar/Cargo.toml --bin xxl-job-sidecar

# 3. 打包（加 --skip-build 复用上面两步的产物）
bash plugins/xxl-job/scripts/package.sh --skip-build
```

输出：`plugins/xxl-job/packages/com.miyo.xxl-job-<version>-<platform>.miyo`。

包内只包含运行时必需文件：

- `manifest.json`（平台收窄为当前宿主，`sidecar.executable` 指向实际可执行文件名）；
- `index.html`（单文件 UI，无外部资源）；
- `bin/xxl-job-sidecar`（Windows 为 `.exe`）；
- 若配置了签名种子，还包含 `files` 清单与签名文件（由 `scripts/pack_plugin.sh` 生成）。

`package.sh` 在打包后检查归档不得出现 `ui/`、`sidecar/`、`node_modules/`、`src/`、`dist/`、`tests/` 或 `.map` 文件。

## 签名

- 官方发布必须签名：workflow 注入 `MIYO_PLUGIN_SIGNING_SEED` 并设置 `MIYO_REQUIRE_SIGNATURE=1`，缺少种子时打包直接失败；
- 本地验证可以不打签名；**不要**把签名种子写进仓库、脚本或日志；
- 签名文件由通用 `scripts/pack_plugin.sh` 生成并放入归档，插件安装时会校验；
- 任何本地未签名产物不得当作官方发布包使用，文件名相同不代表来源一致。

## CI 与正式发布

1. 完成 [发布检查清单](RELEASE_CHECKLIST.md) 中的必需项；
2. 推送版本提交到主分支并等待仓库 CI（`.github/workflows/ci.yml`）的 `xxl-job-plugin` 矩阵全部通过（Ubuntu / macOS / Windows：前端类型检查 / 测试 / 构建 / 产物检查、Sidecar fmt / clippy / test / release 构建、未签名打包冒烟）；
3. 打 tag 并推送：

   ```bash
   git tag xxl-job-v0.0.1
   git push origin xxl-job-v0.0.1
   ```

4. `Plugin Release` workflow 触发：
   - `resolve`：解析 tag，校验 manifest / 文档目录 / 打包脚本；
   - `build`：四个平台分别构建 UI 与 Sidecar，使用官方签名种子执行 `package.sh --skip-build`，上传平台产物；
   - `publish`：下载全部产物，生成 `SHA256SUMS.txt`，创建 GitHub Release（`make_latest: false`，不会覆盖 Miyo 主程序的 latest）。
5. 在 Release 页面核对：四个平台 `.miyo` 齐全、`SHA256SUMS.txt` 存在、版本号与 tag 一致、Release 说明中的文档路径正确；
6. 也可在 Actions 页面手动触发 workflow 并填写已推送 tag，用于补发。

`Plugin Release` 末尾会检查 GitHub `releases/latest` 仍指向 Miyo 主程序；若被插件占用则失败，需要人工修正。

## 安装前校验

```bash
# 在同一目录下载所有平台包与 SHA256SUMS.txt
shasum -a 256 -c SHA256SUMS.txt          # macOS
sha256sum -c SHA256SUMS.txt              # Linux
```

Windows 可用 PowerShell：

```powershell
Get-Content SHA256SUMS.txt
Get-FileHash .\com.miyo.xxl-job-0.0.1-windows-x64.miyo -Algorithm SHA256
```

核对哈希后，在 Miyo「插件管理 → 安装本地插件」选择 `.miyo`，确认签名信任级与版本，再启用。

## 独立性与依赖隔离

- `plugins/xxl-job/sidecar` 是独立 Cargo workspace，不加入仓库根 `Cargo.toml` 的 `[workspace] members`；
- `miyo-tauri` / 主程序 Cargo 依赖中没有 `xxl-job-sidecar`，发布构建只按插件自己的 manifest 编译；
- 前端只在 `plugins/xxl-job/ui` 内安装依赖并构建为单文件，不并入 Miyo 主前端依赖树；
- Kafka 插件与 Java 调试插件拥有各自的目录、manifest 与发布登记，本插件不修改它们；
- 升级 XXL-JOB 插件不需要升级或重发 Miyo 主程序（除 `min_app_version` 要求外）。

可在仓库根用以下命令复核（应无输出 / 非零退出表示没有依赖关系）：

```bash
grep -R "xxl-job-sidecar" crates/miyo-tauri/Cargo.toml Cargo.toml
grep -R "plugins/xxl-job" crates frontend/src --include='Cargo.toml' --include='package.json'
```

## 回滚与热修

- 用户侧：Miyo 插件管理保留上一版本作为回滚点，可一键回滚；插件数据（`admins.json`、`plugin-store.json`）在升级 / 回滚时保留；
- 插件发布侧：如新版本存在问题，修复后提升 patch 版本发布新 tag；不要移动或重发已发布的 tag；
- 若需撤销某个 Release，应将其标记为 pre-release 或删除产物，并在 CHANGELOG 中记录原因与受影响版本；
- 数据结构变化（`admins.json` 字段增加）依靠 `#[serde(default)]` 兼容旧文件；回滚到旧版本时不建议保留由新版本写入的字段，但当前新增的 `is_production` 字段在旧版本中会被忽略，不阻止加载。
