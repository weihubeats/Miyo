# Miyo UI 视觉与交互一致性检查报告

> 范围：核心页面（ProjectList / WorkspaceView / EndpointEditor / IntegrationView /
> AiTestView / PluginsView / JavaDebugView）、Kafka 插件 UI、XXL-JOB 插件 UI。
> 原则：统一基础 Token 与交互反馈，不把所有页面做成同一张皮，不删除业务必要信息。

## 1. 检查结论与修改清单

### 1.1 宿主基础规范

| 检查项 | 发现 | 处理 |
| --- | --- | --- |
| 视觉风格 `soft` 圆角 | 设计文档约定 soft 档 `--radius-shift: 2px`，但 `style.css` 的 `[data-style='soft']` 实际未设置该 token，soft 风格圆角没有变化 | 在 `[data-style='soft']` 补上 `--radius-shift: 2px`，由 E2E 回归断言 |
| 字号 / 圆角 Token | `BatchRunDialog` / `BatchReportPanel` 仍有 13/12/11px 与 `999px` 圆角字面量 | 收敛为 `--fs-sm/xs/xxs` 与 `--radius-pill` |
| 弹窗 / 抽屉 / Esc | 复用共享 `Modal` / `Drawer` + escStack，既有测试覆盖 | 保留 |
| 加载 / 空态 / 错误反馈 | 使用共享 `Spinner` / `EmptyState` / `StatusBadge` / `useToast` | 保留 |
| 加载中防重复提交 | 关键表单按钮已有 busy/loading 禁用，本次未发现新的重复提交缺口 | 保留 |

### 1.2 核心页面

- **ProjectList / WorkspaceView / EndpointEditor / IntegrationView / AiTestView / PluginsView**：
  沿用既有 Design Token、公共按钮/输入框/弹窗和状态组件，未发现新增的第二套样式体系；
  窄窗口与深/浅主题下无可感知横向溢出或纯黑侧边栏回归。
- **JavaDebugView**：复用既有 `miyo-*` 全局类与状态组件，无新增硬编码主题色。
- 如需进一步压缩单文件复杂度，可在后续单独迭代抽取大页面子组件；本次聚焦视觉与交互一致性。

### 1.3 插件 UI（Kafka / XXL-JOB）

| 项目 | 修改 |
| --- | --- |
| 宿主主题注入 | `injectHostTheme(html, mode, style)` 同时注入 `data-host-theme` 与 `data-host-style`；宿主主题/风格切换事件 `host.theme` 同步 `{ mode, style }`；插件 iframe 内只读自己的根属性，不访问宿主 DOM |
| 宿主 RPC 协议 | Kafka / XXL-JOB 的 `onHostTheme` 接收 `(mode, style?)`，兼容旧 payload |
| 语义色对齐 | 两套插件 CSS 的底色、面板、卡片、边框、文本、accent、success/warning/danger 值与 Miyo 深浅基线对齐；保留各插件业务布局与信息层级 |
| 排版 / 尺寸 | 补齐 `--fs-*`、`--h-*`、`--sp-*`、`--radius-shift` 与 `--opacity-disabled`；按钮、输入框、选择器、状态面板改用同一套高度/字号/圆角 |
| iframe 隔离 | 仍通过构建产物内嵌式独立样式隔离，不引入宿主 CSS 文件或跨 iframe DOM 读取 |

## 2. 实际页面截图

截图位于 `docs/imags/ui-consistency/`（Playwright 浏览器模式，真实页面 + 内存 Mock 后端；
插件截图为独立 UI 构建以宿主注入属性启动后的真实界面）：

| 文件 | 覆盖 |
| --- | --- |
| `projects-dark-1440.png` / `projects-light-1440.png` | 项目首页深/浅主题，宽窗口 |
| `projects-dark-800.png` | 项目首页窄窗口（800） |
| `projects-empty-dark-1440.png` | 空数据状态 + 新建项目下一步入口 |
| `workspace-dark-1440.png` / `workspace-light-1440.png` | 工作区 / EndpointEditor 深/浅主题 |
| `integration-dark-1440.png` / `integration-light-1440.png` / `integration-dark-800.png` | 集成测试深/浅、窄窗口 |
| `ai-test-dark-1440.png` / `ai-test-light-1440.png` | AI 测试深/浅 |
| `plugins-dark-1440.png` / `plugins-light-1440.png` | 插件中心深/浅 |
| `kafka-dark-1440.png` / `kafka-light-1440.png` | Kafka 插件深/浅（宿主注入主题） |
| `xxl-job-dark-1440.png` / `xxl-job-light-1440.png` | XXL-JOB 插件深/浅（宿主注入主题） |

## 3. 回归测试

- `frontend/src/plugins/host/themeInjection.spec.ts`：宿主注入深浅 + 风格属性、幂等与缺少 html 标签兜底；
- `frontend/tests/e2e/07-ui-consistency.spec.ts`：深浅主题 + soft 风格 Token、按钮高度圆角、空数据指引、核心页面错误/响应式状态；
- 既有 `06-theme-viewport.spec.ts`：多页面深/浅主题与 1366/1440/1920/800 宽度不横向溢出；
- 插件构建校验：Kafka / XXL-JOB 的 `typecheck`、单元测试与 `vite build` 均通过。

## 4. 受环境限制 / 仍需人工确认

- **WKWebView / WebView2**：Playwright 使用 Chromium，WebKit 特有的 flex 按钮内 block 子元素塌缩等问题仍需在 macOS 桌面版与 Windows WebView2 复验；
- **真实宿主内嵌 iframe**：本次插件截图以独立 Vite 页面 + 注入 `data-host-theme/style` 完成，真实 Tauri 打包后插件 iframe 的加载与 RPC 已由既有宿主测试覆盖，发布前建议做一次真机抽查；
- 插件 UI 中部分历史自绘组件（自定义表格/图表）仍保留较大定制样式，本次未机械重写，以免破坏业务表现。
