# Mock 与实时调试

> 启动本地 Mock Server，配置规则与故障注入，并调试 WebSocket / SSE。

## Mock Server

- 设置页 / 顶栏 Mock 菜单启动 Mock Server：默认监听 `http://127.0.0.1:4010`，端口被占用时自动递增探测。
- 匹配优先级：**Mock 规则**（方法 + 路径 + Header + Body 条件）优先，未命中时回归接口「响应示例」（在接口二级视图 Mock / 文档处维护）。
- 模板变量：`{{params.id}}`、`{{query.name}}`、`{{headers.X-Token}}`、`{{mock.uuid|email|name|word|timestamp|int}}` 等。
- 支持延迟（`delay_ms`）与故障注入（`fault_rate_pct` + `fault_status`）；修改规则或接口后可热重载。
- Mock 状态在顶栏展示，支持启动 / 停止与规则管理。

---

## 实时调试

- WebSocket / SSE 独立工作台（见 3.3）；可弹出独立窗口，窗口内不显示主 Brand / 返回钮，仅保留连接上下文与状态。
- WebSocket 支持发送文本帧、Ping、自动重连、连接历史与收发统计；SSE 支持按帧解析与 `Last-Event-ID`。
- 实时调试路由为 `/realtime`，通过顶栏工作台切换器在核心工作台间切换。

---

## 相关功能和下一步

[API 调试](api-debugging.md) · [故障排查](../TROUBLESHOOTING.md)
