# Miyo 冒烟测试 / 手动验收流程（SMOKE_TEST）

> 对应应用版本 **0.0.90**。自动化补充见 `crates/miyo-smoke/tests/smoke_test.rs` 与各 crate 单测 / 集成测试（`cargo test --workspace`）。本清单在发布前由人工逐项勾选。

## 0. 术语与环境

- **数据目录**：macOS `~/Library/Application Support/Miyo`、Windows `%APPDATA%\Miyo`、Linux `~/.local/share/Miyo`；开发构建为 `Miyo-dev`。
- 关键文件：`miyo.db`、`master.key`、`agent-port`、`agent-token`、`snapshots/`、`logs/miyo.log`、`reports/`、`exports/`。
- 启动开发版：`npm --prefix frontend run tauri dev`；发布验证使用对应平台安装包。

## 1. 基础链路：脏启动与主界面

1. 首次启动进入首页空状态，无报错；已有旧库时迁移成功并保留数据。
2. 创建项目 → Toast「项目创建成功」，卡片出现；创建接口、文件夹，标题栏多项目标签可切换。
3. 顶栏工作台切换器展示 API 调试 / 集成测试 / 实时调试 / AI 自动化测试 / 插件中心 与已启用插件。
4. `Ctrl/⌘+K` 打开全局命令面板，可跳转接口 / 场景 / 设置。
5. 深浅主题切换生效；关闭后重启保持上次主题与环境选择。

**自动化对应**：`miyo-storage` 迁移测试、`miyo-smoke` 基础链路。

## 2. API 调试与导入导出

1. 新建接口发送 `https://httpbin.org/get`：状态 200、耗时 / 大小 / 响应头 / JSON 视图正确。
2. 地址栏粘贴 cURL，自动回填方法 / URL / Header / Body / Basic Auth。
3. 配置页签依次为 Params / Headers / Body / Auth / Path / 脚本 / Examples / Code；二级视图为 调试 / 设计 / 文档预览 / 测试用例 / Mock。
4. 环境变量 `{{base_url}}` 与内置变量解析正确；环境切换后请求地址更新。
5. 导入 OpenAPI 3.0 / Swagger 2.0 / Postman v2.1 成功并生成目录树；导出 OpenAPI 再导入无丢失。
6. 代码生成输出 cURL / JS / Java / Go / Rust / Python / PHP，含变量替换与认证头。
7. GraphQL 视图发送 Query 正确区分 `data` / `errors`；WebSocket 与 SSE 实时调试可收发 / 断线提示，弹出窗口正常。

**自动化对应**：`openapi_export_import_and_backup`、`full_user_flow`。

## 3. Mock Server

1. 设置页启动 Mock：默认 `http://127.0.0.1:4010`，端口占用时自动递增。
2. `curl -i http://127.0.0.1:4010/api/hello` 返回 200；未匹配路径返回 404 JSON。
3. 配置 Mock 规则（方法 / 路径 / Header / Body 条件），优先级高于响应示例；模板变量 `{{params.id}}`、`{{mock.uuid}}` 生效。
4. 设置延迟与故障注入，响应符合配置；修改后热重载生效。
5. 停止 Mock 后再次请求连接失败。

**自动化对应**：`full_user_flow` 中真实 Mock 启停。

## 4. 测试用例、历史与压测

1. 接口二级视图「测试用例」新建用例，配置状态码 / JSONPath 断言与提取规则。
2. 运行单个用例与全部用例；通过 / 失败状态及失败原因正确；请求 Body 内查找高亮可用。
3. 测试历史可见逐条结果与历史对比。
4. 压测：设置并发与总请求数运行，显示成功 / 失败、QPS、平均耗时、P50/P90/P99 与错误样例，可取消。
5. `miyo-cli` 无头运行备份集合并输出 JUnit 报告。

**自动化对应**：`run_endpoint`、断言与测试结果落库单测。

## 5. 集成测试场景

1. 进入集成测试，新建场景与多级目录，添加多个接口步骤并配置提取规则。
2. 前一步提取变量通过 `{{var}}` 传入后续步骤；逐步断言生效。
3. 单场景 / 矩阵行 / 目录批量运行，可取消；运行结果展示每步请求、响应、变量与断言详情。
4. 运行历史按场景 / 目录 / 环境 / 状态筛选，可对比两次运行并导出 CSV / JSON。
5. 失败运行触发 AI 失败分析（需已配置模型）返回根因与修复草稿。

**自动化对应**：场景 CRUD、运行器与历史查询单测。

## 6. 测试套件与批量执行

1. 集成测试 →「测试套件」，新建套件并加入多个场景（同一场景可被多个套件引用）。
2. 配置串行 / 并行（1–50）、失败策略（继续 / 停止 / 重试 / 跳过）、跳过禁用场景。
3. 启动批次全量通过；运行中暂停 / 恢复 / 取消可用。
4. 失败项重试与整批重跑可用；批次报告含失败步骤、失败分类与耗时，可导出。
5. 强制退出应用后重启，遗留批次标记 `interrupted`，可恢复或重跑。

**自动化对应**：`0036_test_suites.sql` 数据模型、批次状态机与崩溃恢复测试。

## 7. AI 自动化测试工作区

1. 设置 → AI 模型填入 OpenAI 兼容配置并「测试连接」成功。
2. 进入 `/ai-test`：新建会话、流式输出、工具调用卡与副作用审批卡展示正确；拒绝审批不执行。
3. 生成场景草稿 / 用例草稿 / 覆盖率报告后，右侧产物区可展开并跳转对应操作。
4. 会话可搜索、切换、删除；重启后历史仍在。

**自动化对应**：AI 测试工作区组件单测与 Agent 工具权限测试。

## 8. 插件：Java 调试 / Kafka / XXL-JOB

1. **插件中心**：市场页签展示官方签名索引条目（Java 调试 0.1.0、Kafka 0.1.3、XXL-JOB 0.0.1），签名校验通过；可远程安装、查看权限并启用。
2. **本地安装**：选择 `.miyo` 包检查manifest、签名信任级与权限；启用后导航出现，停用 / 卸载释放资源。
3. **Java 调试**：发现本机 Java 进程 → 确认后 Attach → 浏览类 / Bean / 方法 → 调用并查看返回值；保存为测试用例可用。
4. **Kafka**：配置连接 → 测试连接 → Topics 查看 / 生产 / 独立 Group 消费（不提交 Offset）→ Consumer Groups Lag 与消息检索。
5. **XXL-JOB**：添加 Admin 实例并登录 → 总览 / 任务列表 / 手动触发 → GLUE 保存前 diff 与历史回滚 → Cron 调试。
6. 插件 Sidecar 崩溃后可自动重启；停用后端口与资源释放。

**自动化对应**：`crates/miyo-plugin` 市场与签名测试、各插件 Sidecar 测试。

## 9. 备份、团队同步与更新

1. 设置 → 数据与备份：导出项目 JSON，再导入恢复为新项目（ID 重映射、不覆盖现有数据）。
2. 团队同步仅提供 git 远端：配置后可推送 / 拉取快照，拉取前有差异与本地备份；S3 / 数据库入口不出现。
3. 数据目录可更改（重启生效）；`snapshots/` 保留升级前快照。
4. 关于页版本与 `frontend/src-tauri/tauri.conf.json` 一致；检查更新流程可达。

## 10. Agent / MCP 与诊断

1. 应用启动后 `agent-port` / `agent-token` 存在；Bearer 鉴权，未带令牌返回 401。
2. 设置 → MCP 服务一键配置客户端后，客户端可见 48 个工具；停用单个工具后 MCP 列表消失且控制面返回 403。
3. 调用 `save_curl` / `run_scenario` / `get_run_result` 成功，桌面端侧栏与历史实时刷新。
4. 顶栏「反馈」生成本机诊断报告，含环境、操作步骤与最近日志。

## 11. 验收标准

- [ ] `cargo test --workspace` 全绿；
- [ ] `npm --prefix frontend run lint`、`npm --prefix frontend run build` 通过；
- [ ] `miyo.log` 出现发送请求 / 保存接口 / 启动 Mock / 运行测试等关键日志；
- [ ] 第 1–10 节每一步结果与预期一致；
- [ ] 中英文 README / 用户手册所述版本、下载链接与插件能力与实际一致。
