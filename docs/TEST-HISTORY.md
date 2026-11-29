# 执行历史、批次报告与失败分析

本文说明 Miyo 集成测试的执行历史、批次报告、两次运行对比、失败分类与导出能力。

## 1. 数据来源与保留策略

| 数据 | 表 | 说明 |
| --- | --- | --- |
| 单场景执行记录 | `scenario_runs` | 每次 `run_scenario` / 矩阵行 / 批次明细完成落一行，`id` 即运行 id |
| 批次 | `test_run_batches` | 一次套件 / 勾选 / 目录批量执行的汇总 |
| 批次明细 | `test_run_batch_items` | 批次内每个场景的结果，`execution_record_id` 关联单场景记录 |

- **不复制响应正文**：历史复用 `scenario_runs.results_json` 中已有的响应快照（单条正文超 64KB 截断并标记 `history_truncated`），批次与历史页只读摘要列。
- **历史不可变**：重试 / 重跑 / 重新执行都会生成新的 `run_id`；同一 `run_id` 仅用于取消后重跑覆盖自身，不覆盖其他运行。
- **保留条数**：每场景保留最近 `SCENARIO_RUN_KEEP = 20` 条（`prune_scenario_runs`），历史页跨场景分页。
- **快照字段**：`scenario_name` / `folder_id` 为运行当时快照，场景改名 / 移动目录后历史仍可读。

迁移：`crates/miyo-storage/migrations/0037_run_history.sql`（快照 / 触发方式 / 批次关联 / 失败分类字段与索引）、`0038_run_started_at.sql`（开始时间列，旧行从 `meta_json.startedAt` 回填）、`0039_run_failure_step.sql`（失败步骤位次 / 名称列，存量失败行从 `results_json` 回填；失败分类筛选索引）。

## 2. 统一执行历史页

入口：集成测试 → **执行历史** 页签。

筛选维度：

- 场景；
- 目录（含子目录；支持「未分类」）；
- 测试套件（该套件批次或当前属于该套件的场景）；
- 执行批次；
- 执行环境；
- 执行状态（成功 / 失败 / 取消）；
- 失败分类（八类，见第 5 节；仅失败行有值）；
- 修复状态（已修复 = 失败后同场景已有成功运行；仍失败 = 至今没有成功运行）；
- 执行时间范围（全部 / 24 小时 / 7 天 / 30 天 / 自定义起止时刻）。

列表列：场景名、所属业务目录、环境、状态、耗时、开始时间、完成时间、触发方式（手动 / 矩阵 / 批次）、批次编号。

统计条：当前筛选下的总运行数、成功、失败、取消、成功率。

成功率趋势：统计条下方按相同筛选口径分桶渲染堆叠柱（成功 / 失败 / 取消占比），
`run_history_trend` 命令返回桶级计数（空桶不返回）。时间范围「最近 24 小时」按小时
分桶（`MM-DD HH:00`），其余按 UTC 日分桶（`YYYY-MM-DD`，横轴显示 MM-DD）；「全部
时间」封顶最近 30 天。悬浮展示各桶的计数与成功率明细。

分页：服务端分页（`page` / `page_size`，默认 20），只读摘要列。

行操作：

- 点击行 / 详情按钮 → 打开该次单场景执行记录；
- 批次编号 → 打开批次详情；
- 勾选同一场景两条记录 → 进入对比；
- 失败行显示失败分类与**失败步骤定位**（`第 N 步 · 名称`，落库于
  `scenario_runs.failed_step_index / failed_step_name`，与批次明细同口径）；
  若之后同场景已有成功运行，标记「已修复」。

## 3. 批次报告

批次详情展示：

- 总体：总场景数、成功、失败、跳过、取消、成功率、总耗时；
- 明细：场景名、结果、耗时、**失败步骤（位次 + 名称）**、失败分类、错误原因；
- 行操作：查看该场景执行记录、单场景重试；
- 报告导出：CSV / JSON。

失败步骤与分类在批次执行时写入 `test_run_batch_items`，报告不需要回读完整 `results_json`。

## 4. 两次执行对比

历史页勾选同一场景的两条记录后对比（汇总行 + 可展开明细）：

汇总（按步骤位次逐行）：

- 场景 / 步骤执行状态；
- 总耗时；
- 每步耗时，明显变慢（>20% 且 >50ms）给出性能变化提示；
- HTTP 状态码；
- 断言通过数；
- 响应状态 / 大小 / 正文是否变化（diff 按全文比较）；
- 变量提取数量与变化个数。

点击步骤行展开明细：

- **逐条断言**：按位次配对，两侧通过 / 失败标记（✓ / ✗）与差异高亮，悬浮展示期望值 / 实际值 / 失败原因；
- **变量逐键值**：键并集，`A 值 → B 值`，变化高亮（值来自落库变量池，敏感值已脱敏）；
- **响应正文**：A / B 正文预览（超 1200 字符截断并标记「正文过长，仅展示预览」；diff 判定仍按全文比较）。

## 5. 失败分类

| 分类 | 判定依据 |
| --- | --- |
| HTTP 请求失败 | 请求级错误（发送失败 / 连接错误等） |
| 响应状态码异常 | 状态码类断言失败 |
| 断言失败 | 其他断言失败 |
| 变量提取失败 | 错误信息指向提取 / 变量 |
| 脚本执行异常 | 脚本 / 沙箱 / QuickJS 错误 |
| 环境配置错误 | 环境 / base_url / 未定义变量 / URL 无效 |
| 超时 | 超时 / timeout |
| 其他异常 | 其余无法归类 |

分类实现：`crates/miyo-test/src/failure.rs`（落库，`classify_run` / `first_failed_step`）与 `frontend/src/utils/failureAnalysis.ts`（展示），口径一致。单场景结果页会自动定位首个失败步骤并展示分类；Tauri 前端与 Agent（AI 触发）两条落库链路均写入分类与失败步骤定位。历史页可按分类筛选（`failure_kind` 参数 + 独立索引）。

## 6. 导出

| 导出对象 | 格式 | 内容 |
| --- | --- | --- |
| 单场景执行报告 | Markdown / CSV / JSON | 概览、逐步状态 / 耗时 / 断言 / 提取、请求 / 响应预览（4KB） |
| 批次报告 | CSV / JSON | 批次汇总 + 每场景失败步骤 / 分类 / 错误 / 执行记录 id |
| 执行历史列表 | CSV / JSON | 当前筛选页摘要行 |

导出不包含完整响应正文；完整正文仍在单场景执行记录中按既有截断策略保留。

## 7. 命令与索引

| 命令 | 说明 |
| --- | --- |
| `list_run_history` | 项目执行历史（筛选 + 分页 + 聚合） |
| `run_history_trend` | 成功率趋势（同筛选口径，day / hour 分桶） |
| `get_test_batch` / `list_test_batches` | 批次报告 / 历史列表（支持套件 / 状态筛选 + offset 分页，`list_test_batches_total` 取总数） |
| `get_scenario_run` | 单场景执行详情（含步骤结果与变量池） |

索引（迁移 0037 / 0039）：

- `scenario_runs(finished_at DESC)`、`(batch_id)`、`(environment_id, finished_at DESC)`、`(folder_id, finished_at DESC)`、`(trigger, finished_at DESC)`、`(failure_kind, finished_at DESC)`；
- `test_run_batch_items(execution_record_id)`。

## 8. 测试

- `crates/miyo-storage/tests/run_history_test.rs`：筛选（场景 / 目录子树 / 批次 / 环境 / 状态 / 失败分类 / 修复状态 / 时间）、分页、聚合、成功率趋势分桶、失败步骤定位、失败已修复、历史不可变。
- `crates/miyo-storage/src/repository/test_suites.rs`（内嵌）：批次列表套件筛选 / 总数；批次重跑不覆盖历史。
- `crates/miyo-tauri/src/commands/scenarios.rs::persist_tests`：落库链路端到端（失败分类 + 失败步骤写入执行历史）。
- `crates/miyo-test/src/failure.rs`：失败分类（含 `first_failed_step` 位次 / 名称 / 分类）。
- `frontend/src/utils/*.spec.ts`：历史导出、单场景报告 CSV/JSON、批次报告 CSV/JSON、失败分类。
- `frontend/src/domains/integration/views/ExecutionHistoryView.spec.ts`：历史页筛选（含失败分类 / 修复状态 / 自定义时间范围）/ 分页 / 失败步骤展示 / 打开记录。
- `frontend/src/domains/integration/components/integration/RunCompareModal.spec.ts`：加载竞态 + 展开明细（逐条断言 / 变量值 / 响应正文预览与截断标记）。
- `frontend/src/domains/integration/components/integration/BatchReportPanel.spec.ts`：批次汇总（成功率 / 总耗时）/ 失败明细 / open-run / CSV 导出。

## 9. 相关文档

- [TEST-SUITES.md](TEST-SUITES.md)：测试套件与批量执行。
- [SCENARIO-FOLDERS.md](SCENARIO-FOLDERS.md)：场景目录。