# Project Hub 视觉与交互精修记录

日期：2026-01-02

## 一、代码版本确认

```text
git status -sb
## main...origin/main

git log -1 --oneline
4563dd9c test(e2e): 使用可键盘聚焦按钮验证焦点环
```

- 当前工作树保留了此前未提交的首页 Project Hub 改造，没有执行 reset / checkout / 覆盖。
- 已确认实际生效文件为：
  - `frontend/src/domains/workspace/views/ProjectList.vue`
  - `frontend/src/domains/workspace/components/projectlist/projectlist/ProjectCard.vue`
  - `frontend/src/domains/workspace/components/projectlist/projectlist/ProjectListRow.vue`

## 二、实际修改文件

- `frontend/src/domains/workspace/components/projectlist/projectlist/ProjectCard.vue`
  - 弱化默认边框与底色，卡片默认更接近主工作区表面，hover 才提亮
  - 移除卡片可见更新时间，更新时间改为卡片 Tooltip
  - 无零值统计时不渲染 `0 APIs / 0 场景` 装饰
  - 当前项目显示「当前」文字 + 细选中描边，不再依赖单独小圆点
  - 最近失败显示克制的红色「失败」状态提示，保留详情 title
  - 描述 2 行截断，名称提高到 14px，元信息使用等宽数字
  - hover / focus 才显示 `⋯`，触屏 `@media (hover: none)` 下改为常显
- `frontend/src/domains/workspace/components/projectlist/projectlist/ProjectListRow.vue`
  - 列表行名称、当前状态提示、失败状态提示同步中文化
  - 当前行增加「当前」标签
  - 操作菜单保持 hover / focus 显示，触屏下常显
  - 键盘焦点与操作按钮事件保持独立
- `frontend/src/domains/workspace/views/ProjectList.vue`
  - Grid 从拉伸 flex 方案校准为 `auto-fill + minmax(min(100%, 280px), 1fr)`：
    - 1650 / 1440 下卡片统一 339px，4 列自然铺满内容宽度
    - 1280 下统一 302px，1024 下统一 324px
    - 1 个项目保持 339px 左对齐，不铺满整行
    - 3 个项目左对齐，4 个项目正好形成均衡 4 列
  - 团队分组增加 `team-body` 折叠动画、`inert` 防隐藏内容被键盘聚焦
  - 团队头高度、标题底部边框与组间距收紧
  - 团队数量文案中文化
  - 移除常驻底部 Dropzone
  - 工具栏右侧新增「导入项目」入口，继续打开现有 ImportDialog
  - 仅在真实拖动文件进入窗口 / 读取中显示覆盖工作区的 Dropzone 状态
  - 团队操作区补充触屏常显规则
- `frontend/src/i18n/zh.ts`、`frontend/src/i18n/en.ts`
  - 中文环境统一：`项目`、`接口`、`场景`、`请求`、`当前`、`失败`
  - 列表列头与团队项目数中文化
  - 新增 `pcard.updatedAt`、`pcard.statusFailed`、`projectlist.teamProjectCount`
- `frontend/src/e2e/mockBackend.ts`
  - 最近活动由 mock 请求历史派生
- `frontend/tests/e2e/11-project-hub.spec.ts`
  - 新增首页 Project Hub 回归，覆盖导入入口
- `frontend/src/domains/workspace/views/ProjectList.spec.ts`
  - 更新折叠动画与本地化标题断言
- `docs/imags/project-hub-polish/`：修改前后截图
- 本报告：`docs/project-hub-visual-polish.md`

## 三、视觉变化

### 修改前

![修改前列表](imags/project-hub-polish/before-list-1440.png)

![修改前 Grid](imags/project-hub-polish/before-grid-1440.png)

### 修改后

![修改后列表](imags/project-hub-polish/after-list-1440.png)

![修改后 Grid](imags/project-hub-polish/after-grid-1440.png)

修改后：
- 页面标题统一为中文「项目」，统计为「接口 / 场景 / 请求」。
- 列表底部不再常驻一条大虚线 Dropzone；导入入口移入工具栏。
- 当前项目以「当前」文字、左侧选中线和弱背景明确区分。
- 失败状态使用红色「失败」文字 + 圆点，避免仅靠不可解释红点。
- Grid 卡片宽度一致，右侧不再出现无意义大块空轨道。
- 团队头更紧凑，分组间距更小，空组不再出现多余列表表头。
- 卡片更新时间不再重复显示「刚刚」，只保留 Tooltip 信息。

更多截图：

- 1650×925：`imags/project-hub-polish/after-list-1650.png`、`after-grid-1650.png`
- 1440×900：`after-list-1440.png`、`after-grid-1440.png`
- 1280×800：`after-list-1280.png`、`after-grid-1280.png`
- 1024×768：`after-list-1024.png`、`after-grid-1024.png`

## 四、响应式与数据规模矩阵

测试矩阵：项目数 `1 / 3 / 4 / 12 / 50 / 100` × 视口 `1650×925 / 1440×900 / 1280×800 / 1024×768` × 视图 `List / Grid`，共 **48 个组合**。

结果：**0 失败**。

- 顶栏均 44px，工具栏均 36px 且不换行
- 所有视口均无横向滚动
- 所有项目规模下「新建 API 项目」按钮完整可见
- List 行高全部 44px
- Grid 同视口下所有项目卡片宽度一致：
  - 1650 / 1440：339px
  - 1280：302px
  - 1024：324px
- 1 个项目不会拉伸铺满整行；3 个项目保持自然左对齐；4 个项目填满 4 列

## 五、团队分组检查

- 单项目团队：标题 + 一行列表，无额外大卡片包裹。
- 3 / 4 项目团队：列表/网格按组内项目自然排布。
- 10+ 项目团队：100 项目场景下仍均匀换行，无横向溢出。
- 空团队：不渲染列表表头，仅显示紧凑空态。
- 折叠团队：`team-body` 折叠动画执行；折叠后内容通过 `inert` 不可聚焦。
- 搜索状态：仅展示命中团队；折叠组有命中时临时展开，且不改写折叠偏好。
- 团队操作区保留同步、同步配置、快速新建；hover/focus 显示，触屏常显。

## 六、底部导入区改造

- 移除常驻 `.add-card` Dropzone。
- 工具栏新增「导入项目」按钮，点击打开现有 ImportDialog，Postman / Swagger / OpenAPI 导入能力保持不变。
- Tauri `onDragDropEvent` 保留：
  - 文件进入窗口：显示全工作区 Dropzone 覆盖层
  - 文件放下：隐藏拖入态，读取文件期间显示旋转指示与「正在读取文件…」
  - 读取成功后继续打开 ImportDialog
  - 读取失败沿用现有 toast 错误反馈
- 已通过 E2E 验证「导入项目」入口可打开导入弹窗。

## 七、主题检查

主题只使用 `style.css` 语义 Token；未新增 `html[data-theme]` scoped 覆盖。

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

全部组合对比度满足可读性；主题截图仍保存在 `docs/imags/project-hub-review/theme-*.png`。

## 八、自动化回归结果

- `npm run lint`：通过（0 errors，58 warnings 为既有测试文件 any 警告）
- `npm run typecheck`：通过
- `npm run test`：218 个测试文件，1813 条通过
- `npm run build`：通过
- Playwright `10-shell-navigation` + `11-project-hub`：**13 passed**
- 覆盖：默认 List、List/Grid 切换与持久化、搜索、团队筛选、团队折叠、创建、项目菜单、项目切换、最近活动展开、导入入口、长文本/激活态/键盘访问、空状态

## 九、跨平台与剩余问题

- Chromium：三档主要视口、Windows UA、macOS UA 已验证。
- WebKit 27.2：1440 / 1024 布局、List/Grid 切换、行高和顶栏高度验证通过。
- 真实 Tauri 桌面容器中的文件拖入系统级 overlay、原生窗口拖拽与 WebView2/WKWebView 动画仍需打包后复验。
- 当前 1000 行列表首次渲染约 397ms，暂未引入虚拟列表；规模继续增长时建议评估。
- 未删除或跳过任何既有测试；失败项通过修正实现与对齐真实行为解决。
