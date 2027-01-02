# 前端端到端回归测试（E2E）

## 方案

选择 **Playwright 浏览器模式 + Tauri IPC 内存后端**，不引入额外的大型测试依赖：

- 页面、Pinia store、`useMiyoApi`、组件树全部使用生产代码；
- 仅在 `vite.e2e.config.ts` 中把 `@tauri-apps/api/{core,event,path,window,webviewWindow}` 与 `@tauri-apps/plugin-dialog` 别名到 `src/e2e/mock*.ts`；
- `src/e2e/mockBackend.ts` 提供内存状态、事件总线、延迟执行/取消/批次状态机与插件/Sidecar 模拟，命令名、参数与返回结构贴近 Rust 侧，状态写入 `localStorage` 以支持刷新后的恢复场景；
- 失败时自动保留 `frontend/test-results/` 下的截图、trace 与 JSON 报告，并生成 `frontend/playwright-report/`。

## 运行

```bash
cd frontend
npm run typecheck
npm run test:e2e           # npx playwright test
npm run test:e2e:report    # 查看 HTML 报告
```

浏览器使用系统 Chrome（`channel: 'chrome'`），本地无需下载浏览器。CI 的 `frontend-e2e` job 运行同一套命令，并上传 Playwright 报告与 `test-results` 工件。

## 已自动化

当前 24 个用例全部通过（2026-12-31 本地实跑 44.1s）。

| 组别 | 覆盖内容 |
| --- | --- |
| 基础设施 | 测试环境初始化 / 内存状态重置与 seed、Tauri `invoke` mock、事件 bus（含异步事件注入）、对话框路径模拟、失败截图 / trace / JSON + HTML 报告 |
| 第一组 API 调试 | 创建项目；加载环境与接口；发送请求并断言 200 / JSON 响应；历史落库；历史面板展示；恢复并重发（历史条数 2）；项目表单校验与列表持久化；历史删除后 UI 同步 |
| 第二组 集成测试 | 两步场景运行与分步结果 / 变量链路；执行历史落库与重新打开；失败步骤、失败分类、失败计数；运行中止写入取消状态；刷新页面重开恢复最近一次运行结果 |
| 第三组 测试套件 | 套件批量执行、实时进度与批次报告；失败批次记录失败项并可重试；暂停 → 继续 → 取消批次；取消运行中的批次并保留为已取消；重复启动；异常终止批次展示中断状态并支持整批重跑 |
| 第四组 AI 测试 | 项目 A/B 切换与上下文隔离；流式对话落历史；工具调用卡片与副作用审批；停止生成触发取消；场景草稿保存 → 失败分析 → 修复建议应用与撤销 |
| 第五组 插件 | 插件中心已安装列表与签名市场入口；启用 / 停用状态更新；本地 `.miyo` 包检视 → High 权限确认 → 安装启用 → 动态路由 → 停用清理 → 卸载；未签名插件显式信任确认；Sidecar 启动失败提示与激活回滚 |
| 第七组 主题与尺寸 | 深 / 浅主题在 1366 / 1440 / 1920 / 窄窗（800）下关键页面（项目、工作区、集成测试、AI 测试、插件中心、实时调试）无横向溢出；多个页面在 1440 / 1024 / 800 宽度下不溢出 |

## 仍需人工验证

以下流程依赖真实文件选择器、真实 Sidecar 进程、真实网络请求或平台渲染差异，当前 Playwright 浏览器 mock 无法给出等价保证，保留在 `docs/SMOKE_TEST.md`：

- 原生文件选择器与真实 `.miyo` 包签名 / 校验链路（浏览器 mock 走模拟路径与结果）；
- 真实 Sidecar 进程启动、崩溃重启、资源监控与外部二进制依赖；
- 真实 HTTP / WebSocket / SSE / gRPC 请求与流式响应体验；
- Java Attach、Kafka、XXL-JOB 等依赖真实外部服务的插件链路；
- 真实 Tauri 数据目录迁移、旧库兼容与恢复入口；
- **WKWebView / WebView2 视觉与交互回归**（Chromium E2E 无法覆盖 WebKit 特有布局塌缩等问题）。

## 受真实环境限制

- **WKWebView / WebView2**：Playwright 使用 Chromium。WKWebView 下 flex 按钮子元素 `display: block` 塌缩等 WebKit 特异性问题仍需在 macOS 桌面版与 Windows WebView2 验证；
- **真实 Tauri 事件与文件系统**：`dialog` 文件选择、数据目录、原生 `screencapture` 不纳入浏览器 E2E；
- **真实 HTTP / WebSocket / SSE / gRPC / Java Attach / Kafka / XXL-JOB 链路**：由 Rust 集成测试、插件 Sidecar 测试与 `SMOKE_TEST.md` 覆盖。
