# 主题系统（颜色 · 风格 · 密度 · 字体）

Miyo 的主题由四个**互相独立**的维度组成，配置版本为 v2（`localStorage` 键 `miyo.theme.config`）：

| 维度 | 配置字段 | 取值 | 落点 |
| --- | --- | --- | --- |
| 颜色主题 | `current` / `lastLight` / `lastDark` / `custom` | 8 个内置主题 + 自定义 | `<html data-theme>` + `<html data-theme-id>`（浅色/深色块 + 强调色块；自定义走内联变量） |
| 界面风格 | `style` | `studio` / `minimal` / `soft` | `<html data-style>`（`style.css` 的 `[data-style]` Token 块 + 组件级选择器） |
| 界面密度 | `density` | `compact` / `comfortable` / `relaxed` | `<html data-density>` + `--density` 系数（`--h-*`、`--row-h*`、`--sp-*`、`--topbar-h`） |
| 界面字体 | `font` | `default` / `system` | `--font-ui`（只影响 UI，代码区固定 `--font-mono` = JetBrains Mono） |

## 三种视觉风格

- **Studio（开发者工作台）**：实体卡片 + hairline 描边、低圆角、无阴影；按钮 / 输入为实底描边控件。
- **Minimal（极简）**：面板与页面底色合并（`--bg-panel: var(--bg-app)`），卡片透明无描边，按钮 / 输入无边框、扁平导航、无阴影。
- **Soft（柔和）**：卡片使用 `--bg-elevated` 抬升表面，弱描边 + `--shadow-sm` 轻阴影，控件圆角与输入表面更明显（不使用 accent 染色）。

三种风格覆盖：页面容器、Sidebar、Topbar、Panel、Card、Button、Input、Select、Tabs、Table、Menu、Modal、Drawer、Empty State、状态标签与代码编辑器容器（通过 `--card-*` / `--input-*` / `--btn-*` / `--sidebar-*` / `--topbar-bg` / `--bg-panel` 等语义 Token）。风格不改变布局结构与业务功能。

## 内置颜色主题

8 个内置主题共用深/浅中性表面，只改变强调色与交互反馈色。已收敛重复色相：

- 深色：`dark`（石墨靛紫）、`ocean`（海盐蓝）、`forest-dark`（森林绿）
- 浅色：`light`（极简靛蓝）、`ocean-light`（海盐浅蓝）、`forest`（森林浅绿）、`sand`（暖沙）、`lavender`（紫罗兰，已与默认靛蓝拉开色相）

## Mini Workbench 预览

`ThemeCard.vue` 与 `StyleCard.vue` 共用 `MiniWorkbench.vue`，渲染真实的迷你工作台（Sidebar、Topbar、GET/POST、URL 输入、发送/保存按钮、Params/Headers/Body 页签、200 OK 与 JSON 响应、选中态）。

- 预览只消费全局语义 Token，与真实组件同源；
- 颜色主题卡在预览子树写 `data-theme` + `data-theme-id`，直接命中 `style.css` 主题块；自定义主题通过内联 `previewVars` 注入；
- 风格卡在预览子树写 `data-style`，展示当前颜色主题 × 目标风格的组合；
- 作用域属性只存在于预览节点，不会泄漏到真实应用。

## 迁移与兼容

- 读取 v1 配置（`version: 1`）自动升级：`custom.density` / `custom.font` 提升为顶层 `density` / `font`；
- 旧密度值 `default → comfortable`、`cozy → relaxed`；
- 旧 `custom` 的颜色、背景图、圆角、字号缩放、卡片透明度全部保留；
- 导出配置为 v2；非法版本/结构导入仍整体拒绝，字段级未知值宽松回退；
- 启动时立即整理并落盘规范化配置，旧版 `miyo.theme.mode` 三键迁移保持不变。
