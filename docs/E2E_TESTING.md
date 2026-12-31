# 前端端到端回归测试（E2E）

## 方案

选择 **Playwright 浏览器模式 + Tauri IPC 内存后端**，不引入额外的大型测试依赖：

- 页面、Pinia store、`useMiyoApi`、组件树全部使用生产代码；
- 仅在 `vite.e2e.config.ts` 中把 `@tauri-apps/api/{core,event,path,window,webview}` 别名到 `src/e2e/mock*.ts`；
- `src/e2e/mockBackend.ts` 提供内存状态与事件总线，命令名、参数与返回结构贴近 Rust 侧；
- 失败时自动保留 `frontend/test-results/` 下的截图、trace 与 JSON 报告，并生成 `frontend/playwright-report/`。

## 运行

```bash
cd frontend
npm run test:e2e           # npx playwright test
npm run test:e2e:report    # 查看 HTML 报告
```

浏览器使用系统 Chrome（`channel: 'chrome'`），本地无需下载浏览器。CI 在 `frontend` job 中运行同一命令，并上传 Playwright 报告与 `test-results` 工件。

## 已自动化

| 组别 | 覆盖内容 |
| --- | --- |
| 基础设施 | 测试环境初始化 / 内存状态重置与 seed、Tauri `invoke` mock、事件 bus（含异步事件注入）、失败截图 / trace / JSON + HTML 报告 |
| 第一组 API 调试 | 创建项目；加载环境与接口；发送请求并断言 200 / JSON 响应；历史落库；历史面板展示；恢复并重发（历史条数 2）；项目创建后数据持久化 |
| 第二组 集成测试 | 两步场景运行与分步结果 / 变量链路；执行历史落库与重新打开；失败步骤、失败分类、失败计数 |
| 第三组 测试套件 | 套件批量并行执行、总场景数 / 通过数 / 状态 / 报告可见；失败批次记录失败项与错误 |
| 第四组 AI 测试 | 项目 A/B 切换与上下文隔离；流式对话落历史；工具调用卡片；副作用审批卡批准；停止生成触发取消 |
| 第五组 插件 | 插件中心已安装列表、签名市场标签页、市场条目展示；启用 / 停用后状态更新 |
| 第七组 主题与尺寸 | 深 / 浅主题、1366 / 1440 / 1920 / 800 宽度下项目页无横向溢出；工作区页深 / 浅主题无横向溢出 |

## 仍需人工验证

以下流程依赖真实文件选择器、真实 Sidecar 进程或真实网络请求，当前 Playwright 浏览器 mock 无法给出等价保证，保留在 `docs/SMOKE_TEST.md`：

- 环境创建 / 编辑弹窗（外层原生窗口）与全局变量设置对话框；
- 集成测试的「中止 / 取消」与失败后重跑、矩阵运行；
- 测试套件重复启动、暂停 / 恢复 / 取消、异常退出后的 `interrupted` 恢复入口；
- AI 失败分析、场景草稿保存 / 应用 / 撤销、修复建议应用与撤销；
- 本地 `.miyo` 包检视、权限逐项确认、安装 / 启用 / 卸载与插件动态路由清理；
- Sidecar 启动失败提示与崩溃重启。

## 受真实环境限制

- **WKWebView / WebView2**：Playwright 使用 Chromium。WKWebView 下 flex 按钮子元素 `display: block` 塌缩等 WebKit 特异性问题仍需在 macOS 桌面版与 Windows WebView2 验证；
- **真实 Tauri 事件与文件系统**：`dialog` 文件选择、数据目录、原生 `screencapture` 不纳入浏览器 E2E；
- **真实 HTTP / WebSocket / SSE / gRPC / Java Attach / Kafka / XXL-JOB 链路**：由 Rust 集成测试、插件 Sidecar 测试与 `SMOKE_TEST.md` 覆盖。
