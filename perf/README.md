# Miyo 性能监控与回归测试

这套体系覆盖前端交互、Store、SQLite、Agent API、MCP 工具、HTTP 引擎与批量调度。
所有性能数据只记录固定指标名和数值型元数据（耗时、行数、字节数、DOM 节点、
内存），**不记录 API Key / Cookie / Authorization / 请求体或环境变量明文**。

## 目录

- `perf/scripts/generate-dataset.mjs`：生成独立合成数据集，不写入用户数据库。
- `perf/datasets/`：生成的数据集（默认 gitignore）。
- `frontend/tests/perf/frontend.perf.spec.ts`：Playwright 前端性能 E2E。
- `frontend/src/perf/lightweight.perf.spec.ts`、`frontend/src/utils/perfMetrics.spec.ts`、
  `frontend/src/domains/agent/components/ai/ai/JsonBlock.perf.spec.ts`：普通 CI 的轻量用例。
- `crates/*/tests/perf_*.rs`：Rust 后端性能测试（SQLite / HTTP / 批量调度 / Agent / MCP）。
- `perf/results/`：写作结果（含机器、OS、数据规模、参数和分位数）。
- `perf/thresholds.json`：回归阈值。
- `frontend/src/utils/perfMetrics.ts`、`crates/miyo-core/src/perf.rs`：采集探针。

## 常用命令

```bash
# 1. 生成数据集（默认 lightweight；stress 生成 10000 接口 / 5000 场景 / 5000 消息）
node perf/scripts/generate-dataset.mjs --preset lightweight
node perf/scripts/generate-dataset.mjs --preset stress

# 2. 前端性能 E2E（需先安装 Chrome）
cd frontend && npm run perf:frontend
cd frontend && MIYO_PERF_PRESET=stress npm run perf:frontend

# 3. 后端性能基线 / 压测
cd frontend && npm run perf:backend
cd frontend && MIYO_PERF_PRESET=stress npm run perf:backend

# 4. 比较两次结果（默认读取 perf/thresholds.json；--gate 会在超阈值时退出 1）
node perf/scripts/compare-perf.mjs perf/results/frontend-lightweight.json perf/results/frontend-stress.json
node perf/scripts/compare-perf.mjs before.json after.json --gate
```

## 数据规模与环境变量

前端性能 E2E 读取：

| 变量 | 轻量默认 | 压测 |
| --- | ---: | ---: |
| `MIYO_PERF_ENDPOINTS` | 1000 | 10000 |
| `MIYO_PERF_SCENARIOS` | 100 | 5000 |
| `MIYO_PERF_AI_MESSAGES` | 1000 | 5000 |
| `MIYO_PERF_WORKFLOW_STEPS` | 50 | 1000 |
| `MIYO_PERF_HISTORY` | 1000 | 10000 |

合成数据集生成脚本覆盖同一组规模，且始终只写 `perf/datasets/`。
后端 SQLite 压测使用临时目录中的独立数据库文件（`temp/miyo-perf-tests`），
结束后不写入用户数据库。

## 指标定义

前端通过 `window.__MIYO_PERF__.snapshot()` / `summary()` 导出，每个指标包含
`count`、`min`、`avg`、`p50`、`p95`、`p99`、`max` 和最近一次的
`rows`、`bytes`、`ipcBytes`、`domNodes`、`memoryBytes`。

- `app.cold_start`：应用挂载完成到首帧（`performance.now()`）。
- `workspace.first_load`：工作区首次加载项目数据。
- `workspace.project_switch`：切换项目到新项目数据激活完成。
- `endpoint_tree.first_render`：EndpointTree 根实例挂载到首帧。
- `quicksearch.response`：QuickSearch 接口模糊搜索。
- `scenario_library.filter`：ScenarioLibrary 全量过滤。
- `workflow_editor.input_latency`：编辑输入到下一帧。
- `ai_chat.first_display`：ChatPanel 首次绘制。
- `ai_chat.history_paging`：AI 历史消息上翻分页。
- `json_block.render`：大型 JSON 序列化渲染。
- `ipc.payload_bytes`：E2E IPC 桥统计的请求+响应体积。

后端通过 `MIYO_PERF=1` 启用采集，输出 `MIYO_PERF_OUT` 指定的 JSON；主要指标：
`sqlite.endpoints.*`、`sqlite.history.list`、`sqlite.ai_messages.page_before`、
`agent.api.request`、`mcp.tool.execute`、`http.request`、`http.response_parse`、
`http.request_serialize`、`batch.schedule.*`。

## 定位性能退化

1. 用同一 preset 运行前后两次，保留两份 JSON。
2. 运行 `compare-perf.mjs`，查看 `afterP95`、`afterMax` 与阈值。
3. 对前端退化：在 `perf` 或 `window.__MIYO_PERF__` 中按指标名找到对应数据规模，
   再看 `samples` 的单次分布与 `domNodes` / `memoryBytes`。
4. 对后端退化：按对应 crates 的 `perf_*.rs` 缩小规模复现，检查 SQL 索引或序列化路径。
5. 更新阈值前必须保留基线结果，**禁止为了让 CI 变绿随意放宽阈值**。

## CI 策略

- 普通 `npm test` 只运行轻量单元性能用例，不运行大型 Playwright E2E。
- Playwright 性能矩阵与 Rust 压测由手动或定时任务触发；`MIYO_PERF_PRESET=stress`
  只用于内部/本地压测。
- 采集器本身不影响生产逻辑；未设置 `MIYO_PERF=1` 时后端 `record` 只做一次
  `OnceLock` 读取。
