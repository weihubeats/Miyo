# Miyo 当前性能基线报告

生成时间：2027-01-02（本地基线运行）
环境：Apple M1（8 核）、16 GB RAM、macOS 24.6.0 arm64、Node v22.23.4
数据规模（lightweight）：Endpoints 1000 / Scenarios 100 / AI Messages 1000 /
Workflow Steps 50 / Request History 1000。
原始结果：`perf/results/frontend-lightweight.json`、`perf/results/backend-lightweight.json`。

> 基线尚未经过多次长时间采样，p95 仅用于发现明显回归；阈值文件
> `perf/thresholds.json` 基于本次基线给出长尾倍数与绝对安全下限，禁止为了让 CI
> 通过而放宽阈值。大型 `stress` 数据集由同一脚本按需生成后运行。

## 前端（ms，除标注外）

| 指标 | 次数 | P50 | P95 | 最大 | 规模 / 备注 |
| --- | ---: | ---: | ---: | ---: | --- |
| 应用冷启动 `app.cold_start` | 1 | 157.3 | 157.3 | 157.3 | 首帧；DOM 71 |
| 工作台首次加载 `workspace.first_load` | 1 | 5.7 | 5.7 | 5.7 | 1000 接口 |
| 项目切换 `workspace.project_switch` | 1 | 5.7 | 5.7 | 5.7 | 同上 |
| EndpointTree 首次渲染 `endpoint_tree.first_render` | 1 | 36.0 | 36.0 | 36.0 | DOM 1766 |
| QuickSearch 响应 `quicksearch.response` | 1 | 1.6 | 1.6 | 1.6 | 1000 接口，10 命中 |
| ScenarioLibrary 筛选 `scenario_library.filter` | 2 | 0.2 | 0.5 | 0.5 | 100 场景 |
| WorkflowEditor 输入延迟 `workflow_editor.input_latency` | 1 | 10.9 | 10.9 | 10.9 | 下一帧延迟 |
| AI Chat 首次显示 `ai_chat.first_display` | 1 | 4.0 | 4.0 | 4.0 | — |
| AI Chat 历史分页 `ai_chat.history_paging` | 2 | 0.7 | 1.0 | 1.0 | 1000 条消息 |
| 大型 JSON 渲染 `json_block.render` | 1 | 0.752 | 0.752 | 0.752 | 2000 项嵌套对象 |
| IPC 数据体积 `ipc.payload_bytes`（bytes） | 22 | 47 | 6416 | 6416 | 请求+响应体积 |

## 后端（ms）

| 指标 | 次数 | P50 | P95 | 最大 | 行数 / 字节 |
| --- | ---: | ---: | ---: | ---: | --- |
| SQLite 接口摘要 `sqlite.endpoints.list_summaries` | 20 | 1.025 | 10.658 | 10.660 | 1000 行 |
| SQLite 接口全量 `sqlite.endpoints.list_full` | 20 | 3.835 | 32.949 | 32.952 | 1000 行 |
| SQLite 接口分页 `sqlite.endpoints.list_paged` | 20 | 3.171 | 4.641 | 4.647 | 100 行 |
| SQLite 请求历史 `sqlite.history.list` | 10 | 1.977 | 2.160 | 2.160 | 200 行 |
| SQLite AI 消息分页 `sqlite.ai_messages.page_before` | 20 | 0.444 | 0.686 | 0.687 | 50 行 |
| Agent API `agent.api.request` | 5 | 0.149 | 2.261 | 2.261 | — |
| MCP 工具执行 `mcp.tool.execute` | 5 | 1.756 | 8.040 | 8.040 | — |
| HTTP 请求 `http.request` | 5 | 0.253 | 0.886 | 0.886 | 4020 bytes |
| 响应解析 `http.response_parse` | 5 | 2.038 | 2.231 | 2.231 | 46020 bytes |
| 请求序列化 `http.response_serialize` | 5 | 0.127 | 0.145 | 0.145 | 4063 bytes |
| 批量调度（串行）`batch.schedule.serial` | 2 | 0.422 | 0.620 | 0.620 | 200 项 |
| 批量调度（并行）`batch.schedule.parallel` | 2 | 0.095 | 0.356 | 0.356 | 200 项 |

## 结论与下一步

- 基线显示当前核心查询与前端交互均处于毫秒级；没有发现需要立即阻断的退化。
- 单次前端指标（冷启动、首次渲染）只有 1 个样本，p95 与最大值同值，后续建议用
  `MIYO_PERF_PRESET=stress` 与多次重复运行补充长尾样本。
- 后续每次优化提取两份 JSON 做 `compare-perf.mjs` 对比；只有基线数据存在后才调整
  `perf/thresholds.json`，禁止为通过 CI 放宽阈值。
