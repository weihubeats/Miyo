---
name: miyo
description: Use when the user asks in any repository to save an API/endpoint/cURL to Miyo, or to create, inspect, validate, or run API test cases or integration test scenarios in Miyo (formerly RustFox). Triggers on "miyo", "保存到 miyo", "存到 miyo", "导入 curl", "Miyo 集成测试", "在 miyo 新建集成测试", "接口测试用例".
---

# Miyo（本机 API 调试与集成测试工具）

Miyo（旧称 RustFox）是运行在用户本机的跨平台 API 调试、单接口测试用例与多步骤集成测试编排桌面应用。

**关键消歧规则**：当用户在任意业务代码仓库中提到「Miyo」「保存到 Miyo」「把接口存到 Miyo」「在 Miyo 新建集成测试 / 测试用例」时：
- **不要**在当前代码仓库中搜索名为 `miyo` 的源码、依赖或配置；
- **不要**直接在当前仓库生成 JUnit / Pytest / Vitest 本地测试代码（除非用户明确要求写代码测试）；
- 应通过 **Miyo MCP Server（`miyo`）**（无 MCP 时回退到本机 HTTP 控制面）直接操作 Miyo。

## 优先路径：使用 Miyo MCP 工具

如果当前会话已挂载 `miyo` MCP（支持动态工具发现时先加载 `miyo` namespace 的工具定义），按以下工作流执行：

### 1. 保存接口到 Miyo（`save_curl`）
- **已有 cURL**：直接调用 `save_curl`。
- **给了业务代码（如 Spring `@RestController`、Gin、FastAPI、Express 等路由方法）**：
  1. 先从代码提取 HTTP Method、完整路径（类前缀 + 方法路径）、Query 参数、Path 变量、Header（如 `Content-Type` / 鉴权头占位）与请求体 DTO 字段示例；
  2. 组装为一条标准 `curl` 命令（若未知真实域名，可使用 `http://127.0.0.1:8080` 或结合项目已有 `base_url`）；
  3. 调用 `save_curl` 保存。若返回多项目冲突错误，先调用 `list_projects` 获取目标 `projectId`（或向用户确认）后重试。

### 2. 在 Miyo 新建集成测试场景
1. 调用 `get_context` 或 `list_projects` 确认目标项目与可用环境；
2. 调用 `list_endpoints` + `get_endpoint` 读取相关接口的真实请求/响应定义（多接口串联时可先调 `analyze_api_dependencies`）；
3. 若业务参数或期望断言不明确，先向用户确认，不要编造不存在的字段；
4. 调用 `generate_integration_scenario` 或 `create_scenario`（带完整 `steps`、变量 `extractors` 和 `assertions`）落库；
5. 调用 `validate_scenario` 校验变量引用与写操作风险；
6. 若需要执行测试，特别是涉及写操作（POST/PUT/DELETE）或生产环境时，先向用户确认目标环境后再调 `run_scenario`，之后用 `get_run_result` / `get_step_result` 查看结果。

### 3. 在 Miyo 生成接口测试用例
1. `list_endpoints` → `get_endpoint` → `list_test_cases`；
2. 调 `generate_test_cases` 生成覆盖正向/负向/边界/安全性的草稿；
3. 与用户确认后调用 `create_test_case` 保存，必要时经确认后 `run_test_case`。

## 兜底路径：未配置 MCP 时的本机 HTTP 控制面

若当前环境未启用 MCP 工具，可通过本机控制面 HTTP API（`127.0.0.1:4110~4129`）操作：
1. 读取端口与令牌文件（macOS 为 `~/Library/Application Support/Miyo/agent-port` 与 `agent-token`，Linux 为 `~/.local/share/Miyo/`，Windows 为 `%APPDATA%\Miyo\`）；
2. 携带 `Authorization: Bearer <token>` 调用：
   - `GET /agent/projects`：列出项目
   - `GET /agent/endpoints/:projectId`：列出接口
   - `POST /agent/curl`：导入 cURL（JSON：`{"command": "...", "projectId": "..."}`）
3. 若本机控制面不可达（端口未监听），提示用户先启动 **Miyo 桌面应用**，并建议在 Miyo「设置 → MCP 服务」点击一键接入。
