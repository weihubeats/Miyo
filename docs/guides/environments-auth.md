# 环境与认证

> 配置环境、变量、Base URL、认证、Cookie、代理与 TLS。

## 环境变量与认证相关设置

- 环境按项目归属：设置页或顶栏环境管理器中为当前项目新建 / 编辑环境，每个环境包含变量、一个 `base_url`（可含 `{{变量}}`）以及全局变量 / 全局参数。
- 变量写法 `{{name}}` 可用于 URL、Params、Headers、Body、Auth 等任意位置；解析优先级为环境 > 项目 > 内置变量（`$uuid`、`$timestamp`、`$isoTimestamp`、`$randomInt` 等）。
- 环境变量值使用 AES-256-GCM 加密落盘（密钥位于数据目录 `master.key`，**请勿删除**）。
- 顶部环境选择器按项目记住上次激活环境；支持环境导入 / 导出（Miyo 原生 JSON / Postman Environment）。
- 设置页可配置全局 HTTP 代理、TLS 证书选项；Cookie Jar 自动回放登录态，侧栏 Cookie 页可查看 / 按域清理，Headers 页可按请求禁用 Cookie 回放。
- 设置页管理自增序列（`{{$seq}}` 等）、请求超时、主题三档（跟随系统 / 深色 / 浅色）与数据目录。

---

## 相关功能和下一步

[API 调试](api-debugging.md) · [API 自动化测试](api-automated-testing.md)
