# Project Hub UI/UX 最终视觉与交互复核

复核日期：2026-01-02

## 结论

- 首页已收口为“专业开发者项目浏览器”：默认 List 模式、紧凑顶部导航、轻量团队 Section Header、无多余圆角卡片。
- 1440×900、1280×800、1024×768 三档宽度均无横向滚动条；顶栏固定 44px，工具栏保持单行，按钮不被裁切。
- 8 套内置主题 + Studio / Minimal / Soft 三种风格下，首页信息层级一致，文字与主按钮对比度均达标。
- 首页新增 Playwright 回归 9 条，覆盖首次打开、视图切换、搜索、团队筛选、创建、菜单、团队折叠、项目切换、最近活动与空状态。

## 修改文件

- `frontend/src/domains/workspace/views/ProjectList.vue`
  - 当前项目激活态回填（`getActiveProject`），列表/卡片选中态可见
  - Windows 窗口控制区右侧留白修正，消除 1024px 下 4px 横向溢出
  - 默认 List 模式、列表列头与团队空组处理
- `frontend/src/domains/workspace/components/projectlist/projectlist/ProjectListRow.vue`
  - 6 列项目浏览器行、44px 行高、轻量分隔线
  - 鼠标 hover / 键盘 focus 操作入口、菜单定位
  - 行级键盘事件 `.self` 限定，避免 Enter 冒泡覆盖操作按钮
- `frontend/src/domains/workspace/components/projectlist/projectlist/ProjectCard.vue`
  - Grid 卡片精简：无零值装饰、无重复状态文字
  - 当前项目轻量圆点与弱强调描边、失败状态小圆点
- `frontend/src/e2e/mockBackend.ts`
  - `list_recent_activities` 从 mock 请求历史派生，支持 E2E 最近活动验证
- `frontend/tests/e2e/11-project-hub.spec.ts`
  - 新增 Project Hub 端到端回归 9 条
- `frontend/tests/e2e/01-api-debug.spec.ts`、`tests/e2e/10-shell-navigation.spec.ts`
  - 对齐默认 List 模式与首页激活态契约
- `frontend/src/i18n/zh.ts`、`frontend/src/i18n/en.ts`
  - 列表列头与紧凑统计标签
- `docs/imags/project-hub-review/`：最终复核截图
- 本报告：`docs/project-hub-ui-review.md`

## 首屏与响应式结果

| 视口 | 顶栏 | 工具栏 | 横向滚动 | 可见项目行 | 首屏项目列表起点 |
| --- | ---: | ---: | --- | ---: | --- |
| 1440×900 | 44px | 36px（未换行） | 无 | 11 行 | 顶部约 180px 内 |
| 1280×800 | 44px | 36px（未换行） | 无 | 9 行 | 顶部约 180px 内 |
| 1024×768 | 44px | 36px（未换行） | 无 | 8 行 | 顶部约 170px 内 |

- 新建 API 项目主按钮在三档宽度下均完整可见，未裁切。
- 1440px 宽屏项目列表使用全部可用宽度；空项目团队不占用列表骨架。
- 截图：`imags/project-hub-review/home-1440.png`、`home-1280.png`、`home-1024.png`。

## 团队分组检查

- 单项目 / 3 项目 / 4 项目 / 12 项目团队：分组头、项目数与列表/网格排列正常。
- 10 个以上项目：100 项目列表基准下仍按团队归组、单行 44px，无横向溢出。
- 空团队：不再渲染无意义的列表列头，仅显示紧凑空态。
- 折叠团队：折叠后列表消失，`localStorage` 保留折叠状态。
- 搜索状态：只保留命中团队分组，不显示空组占位；折叠组内有命中时临时展开。
- 团队头保留同步、配置、快速新建、折叠按钮，操作区在 hover/focus 时出现。

截图：`imags/ui-ux-home/hub-list-teams.png`、`imags/project-hub-review/state-search-collapsed-1440.png`。

## 列表细节

- 长项目名：单行省略，不撑宽列；长描述：单行省略，不影响行高与横向宽度。
- 项目失败状态：行/卡片显示红色小状态点，title 提供失败详情。
- 当前激活状态：行左侧 accent 细线 + 弱选中底色 + 圆点；卡片为圆点 + 弱强调描边。
- Hover / Focus：行与卡片背景切换；`⋯` 仅在 hover / focus-within 时显示。
- 键盘访问：Tab 可聚焦行内操作按钮，Enter 可打开菜单；行级 Enter/Space 仅在自身元素上触发打开，避免吞掉内部按钮键盘事件。
- 菜单位置：列表最后一行菜单仍位于视口内（实测 rect: top 741 / bottom 839，视口高 900）。
- 截图：`state-list-1440.png`、`state-menu-1440.png`、`state-empty-1440.png`。

## 主题兼容

使用同一套 `style.css` 语义 Token，无 scoped CSS 覆盖 `html[data-theme]`。

| 主题/风格 | 标题对比度 | 次级描述对比度 | 主按钮对比度 |
| --- | ---: | ---: | ---: |
| Graphite Dark | 15.86 | 5.88 | 5.15 |
| Ocean | 15.86 | 5.88 | 5.07 |
| Forest Dark | 15.86 | 5.88 | 5.33 |
| Light | 14.77 | 4.83 | 5.09 |
| Ocean Light | 14.77 | 4.83 | 5.43 |
| Forest | 14.77 | 4.83 | 5.26 |
| Sand | 14.77 | 4.83 | 5.95 |
| Lavender | 14.77 | 4.83 | 5.93 |
| Minimal（深色） | 15.86 | 5.88 | 5.15 |
| Soft（深色） | 15.86 | 5.88 | 5.15 |

主题截图：`imags/project-hub-review/theme-*.png`。

## 跨平台检查

- **macOS（Chromium，macOS UA）**：`data-platform=macos`，顶栏左侧预留 88px，品牌起点 80px，无溢出；交通灯区域未被品牌遮挡。
- **Windows（Chromium，Windows UA）**：渲染 3 个自绘窗口控制按钮，顶栏 44px；修正负 margin 后 1024px 无横向溢出。
- **Chromium**：三档视口、主题、团队分组与 E2E 用例全部通过。
- **WebKit（Playwright WebKit 27.2）**：1440×900 与 1024×768 下列表行高 44px、顶栏 44px、无横向溢出，List/Grid 切换正常。
- **未在真实 Tauri 窗口内验证**：macOS 原生交通灯、Windows WebView2 以及窗口拖拽的 OS 级行为仍需打包后在两端复验；当前仅验证了 CSS 预留区、窗口控制 DOM 与平台 UA 布局。

截图：`imags/project-hub-review/platform-macos-1024.png`、`platform-windows-1024.png`、`webkit-1440.png`、`webkit-1024.png`。

## 自动化回归

最终执行结果：

- `npm run lint`：通过（0 errors，56 warnings，均为既有测试文件 `any` 警告）
- `npm run typecheck`：通过
- `npm run test`：218 个测试文件，1813 条通过
- `npm run build`：通过
- Playwright：`06-theme-viewport`、`07-ui-consistency`、`09-design-system`、`10-shell-navigation`、`11-project-hub` 共 **19 passed**
- Project Hub 新用例覆盖：
  - 首页首次打开（默认 List、标题/统计/导航）
  - List / Grid 切换与 localStorage 持久化
  - 搜索与搜索空态
  - 团队筛选、团队折叠
  - 项目创建、项目菜单与复制
  - 工作区 ProjectTabs 项目切换
  - 最近活动默认折叠与展开
  - 长名称截断、激活态、hover/focus 操作与键盘访问
  - 空项目状态

## 性能基准

本机 Chromium 1440×900，Mock 内存后端，默认 List 首次渲染至 `.proj-row` 可见：

| 项目数 | 首屏渲染 | DOM 节点数 |
| ---: | ---: | ---: |
| 4 | 150ms | 273 |
| 12 | 134ms | 377 |
| 50 | 202ms | 871 |
| 100 | 197ms | 1521 |
| 500 | 290ms | 6721 |
| 1000 | 397ms | 13221 |

未引入新的深 watch；列表行只依赖 props 与已有响应式统计。1000 行仍可接受，未额外引入虚拟滚动。

## 剩余问题

1. 1000 行以上若继续增长到数千行，建议再评估虚拟列表；当前 1000 行渲染和滚动基准正常。
2. 真实 Tauri 宿主下的 macOS / Windows 原生窗口拖拽与 Windows WebView2 交互动画未在本环境执行，需桌面端复验。
3. WebKit 仅做了布局与视图切换脚本验证，尚未跑完整 Playwright 主题与交互全量套件。
4. `ProjectList.vue` 仍保留少量早期首页历史样式选择器，不影响当前渲染，也未在本次收口中扩大清理范围。
