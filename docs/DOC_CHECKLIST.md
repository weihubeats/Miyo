# 文档质量检查清单

发布 / 合并文档改动前逐项自查。事实源优先级：**源码 > 配置文件 > 专门文档 > 首页 / README**。

## 1. 版本与事实源

- [ ] 应用版本与 `frontend/src-tauri/tauri.conf.json` 一致（当前 **0.0.90**），README / 用户手册 / 冒烟测试未遗留旧版本号（如 0.0.25）。
- [ ] 插件版本、`min_app_version` 与平台以 `plugins/*/manifest.json` 及 `docs/market/index.json` 为准；两者不一致时插件中心构建报错，不在 README / 手册重复写死版本。
- [ ] 版本变化引用 `CHANGELOG.md`；`SPEC.md` 仅标注为已冻结的历史规范，不作为当前行为依据。
- [ ] Kafka / XXL-JOB 能力描述能在 `plugins/*/README.md` 与源码中找到对应实现。

## 2. 功能状态与代码一致

- [ ] 文档列出的功能均在当前 main 存在（Mock、集成测试、测试套件 / 批次、AI 测试工作区、Java 调试、Kafka、XXL-JOB、MCP / Agent、工作台切换器）。
- [ ] 未实现功能明确标为「规划中」：**S3 / 数据库团队同步**（`crates/miyo-sync` 仅实现 git）、任何未落地的入口不得描述为可用。
- [ ] 编辑器页签与二级视图与 `EndpointEditor.vue` 一致：配置页签 Params / Headers / Body / Auth / Path / 脚本 / Examples / Code；二级视图 调试 / 设计 / 文档预览 / 测试用例 / Mock（旧 Tests 页签已下线）。
- [ ] 插件市场条目与 `docs/market/index.json` 一致；修改索引后已用 `scripts/sign_plugin.mjs sign-index` 重新签名。

## 3. 中英文一致

- [ ] 中英文 README 的定位、特性列表、插件版本、下载链接与功能状态一致。
- [ ] 中英文 USER_GUIDE 总入口与 `docs/guides/` 专题指南逐篇对应，无缺项或仅在单侧新增的内容。
- [ ] 中英文 PLUGINS / AGENT 的版本、链接与能力描述一致。
- [ ] `docs/README.md` 与 `docs/en/README.md` 索引条目互相对应（仅中文的文档明确标注 Chinese）。

## 4. 链接与资产

- [ ] 所有相对 Markdown 链接可解析且目标文件存在（含 README ↔ docs ↔ plugins ↔ docs/en 互链）。
- [ ] 外部下载链接指向真实存在的 Release tag（如 `kafka-v0.1.3`、`xxl-job-v0.0.1`），资产名称与发布产物一致（四平台 `.miyo` + `SHA256SUMS.txt`）。
- [ ] 截图来自当前实际运行版本（`docs/imags/` 下的 `home.png`、`api-home.png`、`integration.png`、`test-suites.png`、`ai-test.png`、`realtime.png`、`graphql.png`、`plugins.png` 均由当前前端 E2E 浏览器模式真实渲染后截取，使用固定样例数据）；不用 AI 生成图或旧图冒充当前界面；`demo-debug.gif` 为旧版录制，不再在 README / 官网引用。
- [ ] 示例数据标注为虚构样例。

## 4.1 官网（website/）

- [ ] `website/index.html` 与 `website/zh/index.html` 的标题、描述、JSON-LD `softwareVersion` / `featureList`、功能卡片、插件介绍与当前版本和 README 一致（`softwareVersion` 由 `frontend/src-tauri/tauri.conf.json` 生成，MCP 48 个工具，含 XXL-JOB）。
- [ ] 官网引用的截图已同步复制到 `website/assets/`（`home.png`、`api-home.png`、`integration.png`、`test-suites.png`、`ai-test.png`、`realtime.png`、`plugins.png`）。
- [ ] 官网到站内文档的锚点与 `node scripts/build_site_docs.mjs` 生成的标题 id 一致（如 `#17-faq`、`#17-常见问题`）；`website/sitemap.xml` 包含生成器注册的全部页面（含 `docs/cli/`）。
- [ ] 官网文档页由 CI（`.github/workflows/gh-pages.yml`）根据 markdown 生成，`website/docs/` 不入库。

## 5. 安全与许可

- [ ] `LICENSE` 为 Apache-2.0，与 README badge、应用「关于」页 `about.copyright`、Cargo / package 元数据一致。
- [ ] 文档不包含令牌、密钥、真实地址等敏感值（只写文件名与获取方式）。
- [ ] 权限边界描述准确：Agent 仅回环 + Bearer；破坏性 / 网络工具默认关闭；插件权限逐项确认。

## 6. 回归验证

- [ ] `cd frontend && npx vitest run`（至少 `locale.spec.ts`、`i18nPattern.spec.ts`）通过。
- [ ] `cd frontend && npx vue-tsc --noEmit` 通过。
- [ ] 文档涉及命令 / 路径时，命令可复制执行、路径真实存在。
- [ ] 改动完成后重跑链接检查脚本，无失效内部链接。
