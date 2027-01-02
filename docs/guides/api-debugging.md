# API 调试

> 从请求编辑、响应查看，到 GraphQL、WebSocket、SSE、代码生成与导入导出。

## 请求编辑

- 地址栏支持方法（HTTP 方法 + `GRPC`）、路径、Base URL 解析与发送；支持 `Ctrl/⌘+Enter` 发送、`Ctrl/⌘+S` 保存。
- 请求地址栏可直接粘贴 cURL：自动识别方法 / URL / Header / Body / Basic Auth 并回填当前接口。
- 配置页签：**Params / Headers / Body / Auth / Path（路径变量）/ 脚本 / Examples / Code**。
- Body 支持 none / form-data / x-www-form-urlencoded / raw（JSON、Text 等）/ binary / GraphQL，各模式独立保存内容；JSON 支持格式化 / 压缩 / 复制。
- Auth 支持 None / Basic / Bearer / API Key / OAuth2（授权码、客户端凭证、密码、隐式）；令牌自动附加。
- 接口编辑器的二级视图：**调试 / 设计 / 文档预览 / 测试用例 / Mock**（旧版的「Tests」页签已下线，断言在「测试用例」中维护；前置 / 后置脚本在配置页「脚本」中编辑）。

## 响应查看

- 响应区展示状态码、耗时、大小、响应头与正文；JSON 自动美化，支持树形 / 原始视图。
- 响应区左侧「请求」页签展示本次实际发出的请求（渲染后的 URL、Query、请求头、Cookie、Body），仅临时展示。
- 支持响应查找、全屏 / 最大化、下载响应体到本地；请求历史支持关键字与状态筛选、重发、删除。

## GraphQL 与实时调试

- **GraphQL**：工作台入口 / 路由 `/graphql`，输入地址、Query、Variables、OperationName 发送；区分 `data` 与 `errors`；可保存为目录树接口或生成代码。
- **实时调试**：路由 `/realtime`，支持独立弹出窗口。
  - WebSocket：收发文本帧 / Ping、自动重连开关、消息日志上限 500 条。
  - SSE：按事件帧解析（event/data/id），展示 `Last-Event-ID` 续传位点。

## 代码生成与导入导出

- 地址栏「生成代码」：cURL / JavaScript (fetch) / Java / Go / Rust / Python / PHP，输出渲染后请求（含变量替换与认证头）。
- 导入：OpenAPI 3.0 / 3.1 / Swagger 2.0 / Postman Collection v2.1（JSON 或 YAML）、cURL、多语言代码片段；3.1 归一化为 3.0 子集，`webhooks` 会被忽略。
- 导出：OpenAPI、Markdown 文档、项目 JSON 备份。

---

## 相关功能和下一步

[环境与认证](environments-auth.md) · [API 自动化测试](api-automated-testing.md)
