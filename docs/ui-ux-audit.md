# Miyo 全局 UI/UX 审计报告（基线）

> 审计对象：`weihubeats/Miyo`（commit `a1c9b2412`，工作区检出）  
> 审计日期：2027-01-02  
> 定位：为后续全产品级设计体系重构建立**基线**，本次**不修改任何 UI 代码**。  
> 运行方式：`vite.e2e.config.ts`（生产页面 + Tauri IPC 内存 Mock）+ Playwright / 系统 Chrome。  
> 基线截图：`docs/imags/ui-ux-audit/`（共 113 张，含 110 张自动化截图 + 3 张补充验证截图）。

## 审计范围与方法

**已阅读的架构与规范文件**

- `AGENTS.md`、`docs/design-system.md`、`docs/ui-consistency-audit.md`、`docs/ui-ux-refinement.md`、`docs/E2E_TESTING.md`
- `frontend/src/App.vue`、`frontend/src/style.css`（2025 行，Token 单源）
- `frontend/src/theme/{types,presets,apply}.ts`、`frontend/src/stores/theme.ts`
- `frontend/src/components/ui/*`（26 个公共组件）、`frontend/src/components/navigation/*`
- `frontend/src/domains/*`、`frontend/src/router/index.ts`
- `frontend/src/domains/workspace/components/SettingsDialog.vue` 及 `components/settings/*`
- `frontend/src/plugins/{manager.ts,host/*}` 与插件导航注册

**页面覆盖（全部来自真实路由注册 + 运行时插件导航，而非猜测）**

| 类别 | 路由 / 入口 | 截图覆盖 |
| --- | --- | --- |
| 项目首页（Dashboard） | `/projects`（含空数据） | 1440/1280/1024，深/浅，minimal/soft，8 主题 |
| API 调试工作区 | `/workspace`（打开接口 `查询用户列表`） | 1440/1280/1024，深/浅，minimal/soft，8 主题 |
| 集成测试 | `/integration` | 1440/1280/1024，深/浅，minimal/soft |
| 实时调试（WebSocket / SSE） | `/realtime` | 1440/1280/1024，深/浅，minimal/soft |
| GraphQL 调试 | `/graphql` | 1440/1280/1024，深/浅，minimal/soft |
| AI 自动化测试 | `/ai-test` | 1440/1280/1024，深/浅，minimal/soft |
| 插件中心（已安装 / 市场） | `/plugins`、`/plugins?tab=market` | 1440/1280/1024，深/浅，minimal/soft |
| 插件工作台 | `/p/com-miyo-kafka`（运行时注册路由） | 见 §8「待验证」 |
| 环境管理 | 设置 → 环境管理（`EnvWorkspace` 内嵌） | 1440 深/浅 |
| 设置中心 | 9 个页签：通用 / 网络 / AI / MCP / 快捷键 / 自增序列 / 数据备份 / 环境 / 日志 | 1440 深/浅 |
| 日志 | 设置 → 日志 | 1440 深/浅 |
| 弹窗 | 新建项目、导入为项目 | 1440 深 |
| 自定义主题 | 渐变主题、背景图主题 | 1440 深 |

**自动化量化指标（110 张截图，逐张实测，结果存于审计过程 `report.json`）**

- 横向溢出：所有被测页面在 1440 / 1280 / 1024 宽度下 `scrollWidth - clientWidth ≤ 1`，**未发现页面级横向滚动条**。
- 可见文本被截断：仅 2 类——AI 测试上下文里的接口路径（`/orders/{{orderId}}` 被省略）与环境管理中的 Base URL；其余页面未发现非预期截断。
- 按钮尺寸为 0 / 极小：仅 `CustomNumberInput` 的原生 `增加/减少` 内部按钮（正常）。
- 无名称的可访问控件（无 text / aria-label / title 的 button）：7 个核心页面 **0 个**。
- 单页 10px 及以下中文字：集成测试「业务目录」、插件中心「内置」等 5 处（Token `--fs-2xxs` 合法但字号偏小，见 Issue 9）。
- 控制台错误：仅 2 条来自浏览器 Mock 的响应字段缺失（MCP 页签渲染错误、`base_url` 空值），详见 §8 / §11「待验证」。

**主题对比度实测（WCAG 相对亮度，浏览器 `getComputedStyle` 解析后计算）**

| 主题 | text1/card | text2/card | text3/card | accent/card | accent/app | 实心主按钮白字 |
| --- | --- | --- | --- | --- | --- | --- |
| light（极简浅色） | 16.23 | 7.54 | 4.86 | 5.09 | 4.63 | 5.09 |
| dark（石墨深色） | 13.65 | 7.23 | 5.06 | 6.33 | 7.35 | 5.15 |
| ocean（海盐蓝） | 12.42 | 6.69 | 5.01 | 5.34 | 6.15 | 4.72 |
| ocean-light（海盐浅蓝） | 15.40 | 7.45 | 4.80 | 5.43 | 4.90 | 5.43 |
| forest-dark（森林深绿） | 13.29 | 7.63 | 4.56 | 6.98 | 7.90 | 5.33 |
| forest（森林浅绿） | 14.95 | 7.46 | 4.66 | 4.67 | **4.06** | 4.67 |
| sand（暖沙） | 14.92 | 7.62 | **4.28** | 4.59 | **4.08** | 4.66 |
| lavender（紫雾） | 15.03 | 7.99 | 5.05 | **3.58** | **3.19** | 5.47 |

> 实心主按钮（`--grad-primary`）白字全部 ≥ 4.5，符合既定设计；问题集中在**强调色当文字**与个别三级文本。

---

## 1. 产品整体设计评价

Miyo 的视觉基底已经明显高于普通 Tauri 工具：深色工程风 + 低饱和强调色 + 8 套携带色相的中性色板，整体观感克制、信息密度合理，IDE 语汇统一（顶栏 44px、hairline 描边、代码井底、方法色徽章）。从公共组件、主题引擎、键盘导航与焦点管理的完整度看，**这不是一个需要推倒重来的 UI**，而是一套「基础很好、收口不彻底」的设计系统。

做得好的部分（本轮验证、建议保留，不要为了重构重写）：

- **Token 体系完整**：`style.css` 同时覆盖颜色、字号、圆角、密度、z-index 阶梯、焦点环，`docs/design-system.md` 与实现一一对应；组件内极少出现硬编码色值（`frontend/src/domains` 内非 fallback 的 hex 仅 `WindowControls` 的 Windows 关闭按钮红，属于平台语义色）。
- **多主题与自定义主题**：`[data-theme]` 二值基调 + `[data-theme-id]` 身份 + `[data-style]` 风格的正交模型正确；`index.html` 内联预置防首帧闪烁；切换时 `theme-switching` 守卫类双 rAF 移除，实测无颜色过渡闪烁。
- **公共交互能力**：`Modal` / `Drawer` 具备焦点陷阱、escStack 分层关闭、body 锁滚、关闭还焦点；`Tabs` 支持方向键；`CustomSelect` 有 listbox 语义；`prefers-reduced-motion` 对持续动画降级为脉冲而非冻结。
- **响应式底线**：在 1440 / 1280 / 1024 三档宽度、深/浅与三种风格下，7 个主页面均无横向溢出，顶栏、卡片、表格没有塌陷或挤压到不可用。

当前整体最突出的「设计体系感缺口」有三块：

1. **Tailwind preflight 被跳过，但缺少等价的 button / form reset**：导致个别裸 `<button>` 恢复浏览器默认灰底（见 Issue 1），这是本轮最容易在真实截图里一眼看出的瑕疵，也是后续新组件反复踩坑的风险源。
2. **主题的「可读性护栏」只在主按钮上做了，强调色文字与部分浅色主题没有做**：紫雾、暖沙与森林浅绿在 accent/text-3 上越过 WCAG AA 下限（见 Issue 3）。
3. **页面与页面之间仍存在两套导航心智**（Dashboard 常驻侧栏 vs 工作台顶栏 WorkbenchSwitcher），且「工作台 / 返回 / 项目选择」在集成测试顶栏与其它工作台顶栏的排布略有权重差异；这不是错误，但在全产品级重构前应先把导航信息架构抽象成一套与页面无关的壳层。

---

## 2. 当前设计系统问题

> 本章只列「已验证、且属于设计系统层」的问题；已有完善的 token 与组件不再复述。

### Issue 1（P1）设置页两行入口呈现为浏览器默认灰色按钮

- **问题名称**：裸 `<button>` 无样式 reset，深色主题下显示灰色 UA 按钮底
- **所在页面**：设置 → 通用设置（「快捷键」跳转行、「关于 Miyo」行）
- **对应源码**：`frontend/src/domains/workspace/components/SettingsDialog.vue:1080`、`:1098`
- **具体表现**：两行原本应融入卡片的透明点击行，在深色主题下渲染成整块深灰（实测计算样式 `background: rgb(107,107,107)`、`border-style: outset`），与周围 `.miyo-card` 的深色表面形成明显割裂；浅色主题下则为浅灰（UA `buttonface`）。截图：`docs/imags/ui-ux-audit/settings-theme-appearance-dark-1440.png`。
- **为什么不合理**：项目在 `style.css` 中明确跳过 Tailwind preflight（避免破坏现有 `miyo-*` 类），但没有提供等价的 `button` 基线 reset；只要出现裸 `<button class="flex ...">`，就会恢复各平台 UA 默认外观。同时该行没有 hover / focus 的可见反馈（只有全局 focus-visible 描边），与产品里其余可点击卡片的交互语言不一致。
- **修改建议**：二选一，但建议两者都做——① 在 `style.css` 基础层为 `button` 提供 reset（`font: inherit; color: inherit; background: transparent; border: 0;`）并让 `.miyo-btn` 等显式覆盖；② 这两行改用统一的 `.miyo-card-row` / `.miyo-btn-ghost` 语义类，补齐 hover（`--bg-hover`）与按压态。不要只修这两处，否则同类写法会持续出现。
- **优先级**：P1

### Issue 2（P1）快捷键默认绑定重复且语义歧义

- **问题名称**：⌘/Ctrl+K 同时绑定「打开命令面板」与「聚焦项目搜索」；两套「新建接口」绑定同文案不同键位
- **所在页面**：设置 → 快捷键；Dashboard；Workspace
- **对应源码**：`frontend/src/composables/useShortcuts.ts:59-77`（`workspace.quick-search` 与 `dashboard.search-focus` 均为 `ctrl + k`）、`:93-106`（`editor.new-request-t` 与 `editor.new-request-n` 共用 description `shortcut.newRequest`）
- **具体表现**：截图中设置页并列显示「打开命令面板（搜索接口 / 场景 / 环境 / 历史） ⌘/Ctrl+K」与「聚焦项目搜索 ⌘/Ctrl+K」；编辑器分组里出现两行完全相同的「新建接口」，键位分别为 ⌘/Ctrl+T 与 ⌘/Ctrl+N。截图：`docs/imags/ui-ux-audit/settings-shortcuts-dark-1440.png`。
- **为什么不合理**：虽然两条 ⌘K 分别只在 Dashboard（`ProjectList.vue:395`）与 Workspace（`WorkspaceView.vue:87`）注册，当前不会同时命中，但同一快捷键在不同页面执行不同动作且设置页并列展示，会直接误导用户；两个「新建接口」无法从文案区分行为，用户也无从判断保留哪个。设置页允许自定义，但未提示冲突。
- **修改建议**：将「聚焦项目搜索」改成独立键位（或合并为：在 Dashboard 也走同一个命令面板动作，⌘K 全局语义固定为「搜索/跳转」）；为两个新建入口给出可区分的描述（如「新建接口（快速模板）」/「新建接口（默认）」）或在 UI 上合并为一个入口。设置页录制时增加「与 xxx 重复」的冲突提示。
- **优先级**：P1

### Issue 3（P2）基础层缺少 `button` reset 的连带风险

- **问题名称**：跳过 preflight 后，表单原生控件的 UA 外观未统一收敛
- **所在页面**：全站（潜在）
- **对应源码**：`frontend/src/style.css`（`@import "tailwindcss/utilities.css"` 跳过 preflight；无全局 `button` / `input[type=...]` 基础规则）
- **具体表现**：本轮自动化扫描「按钮计算背景为 UA 色 / 边框为 outset」只命中设置页 2 处（Issue 1），`CustomNumberInput` 自绘了步进按钮所以正常；但该基线缺失是结构性的。
- **为什么不合理**：新页面或新组件一旦写 Tailwind 类布局而忘记挂 `.miyo-btn`，会重现 Issue 1；该类问题在开发环境默认亮色下不明显，在深色主题或 WebKit 下观感很差。
- **修改建议**：在 `style.css` 的 base 层显式写入最小表单 reset，并补一条 Vitest / Playwright 回归断言（渲染典型控件，检查不存在 UA 背景色）。这是设计体系重构时最优先的一步。
- **优先级**：P2

---

## 3. 主题系统问题

### Issue 4（P1）紫雾、暖沙、森林浅绿的强调色文字未达 WCAG AA

- **问题名称**：浅色主题 accent 当正文颜色时对比度不足（紫雾最低 3.19:1）
- **所在页面**：全站（激活导航项、链接、Tab 选中态、状态指示文字、表单 focus 等所有 `color: var(--accent)` 消费点）
- **对应源码**：`frontend/src/style.css:886-911`（`[data-theme-id='lavender']` 的 `--accent: #8b74e2`）、`:797-817`（sand `--accent: #a5652f`）、`:708` 起（forest），以及 `--text-3`（sand `#857767`）
- **具体表现**（实测，见前表）：紫雾主题 `accent/card 3.58`、`accent/app 3.19`、白字在 `--primary` 上 3.69；暖沙 `accent/app 4.08`、`text-3/card 4.28`；森林浅绿 `accent/app 4.06`；深色三套主题 `--danger` 在卡片上 4.22–4.34。
- **为什么不合理**：accent 在 12–13px 的导航/链接/标签文字上大量使用，属于小号正文字号，AA 需要 ≥ 4.5:1；文字对比度在暖色/紫色浅底上最容易掉线。主按钮已通过加深的 `--grad-primary` 解决了白字问题，说明体系已有双轨意识，但 `--accent` 作为文字用途没有同口径收口。
- **修改建议**：保留 `--accent` 为装饰/描边色用于非文本，新增 `--accent-text`（或让 `--accent` 直接取满足 4.5:1 的加深档，hover 再深一档）并在所有 `color: var(--accent)` 消费点切换；`sand` 的 `--text-3` 加深一档；给 8 个主题补一条自动对比度校验（可复用本次探针脚本）到 CI。
- **优先级**：P1

### Issue 5（P1）自定义背景图模式下文字可读性无护栏，且侧栏不跟随自定义底色

- **问题名称**：背景图/渐变模式下，非卡片区域文字直接压在图片上；自定义颜色未覆盖侧边栏令牌
- **所在页面**：自定义主题（Dashboard / 工作区）
- **对应源码**：`frontend/src/theme/apply.ts:149`（image 模式只把 `--bg-app` 置 transparent 并按 `cardOpacity` 降低 `--bg-panel/--bg-card` 不透明度）、`:86` 的 `COLOR_KEYS` 未包含 `--sidebar-bg / --sidebar-border / --sidebar-search-bg`
- **具体表现**：以 0.6 卡片不透明度 + 高对比度测试图验证（`docs/imags/ui-ux-audit/custom-image-projects-1440.png`）：卡片尚可读，但筛选栏输入框、空状态文案、项目列表区文字直接叠在明暗交替的图片上，出现不可读；左侧 Dashboard 侧栏仍是基础主题的纯色，与主区渐变/图片形成明显拼缝（`custom-gradient-projects-1440.png`）。
- **为什么不合理**：设计系统允许用户放任意图片，却只给卡片降不透明度，没有默认遮罩或文字承载层保障；同时 `--sidebar-*` 属于独立令牌族，被自定义覆盖清单遗漏，导致主题「只改了一半」。
- **修改建议**：在 `apply.ts` 的 image/gradient 分支给页面背景叠加默认半透明 scrim（或提供 `background.dim` 滑杆并设置合理默认），为非卡片区域提供可选 surface；将 `--sidebar-bg/--sidebar-border/--sidebar-search-bg` 纳入托管变量或由 `colors.bg` 派生；在主题编辑器里增加对比度提示（当前是否可读）。
- **优先级**：P1

### Issue 6（P2）极简浅色与紫雾色过于接近

- **问题名称**：8 个内置主题中存在视觉距离不足的配色
- **所在页面**：设置 → 主题外观（主题选择卡）
- **对应源码**：`frontend/src/theme/presets.ts:24-33`；`frontend/src/style.css:332`（light）与 `:886`（lavender）
- **具体表现**：light `--bg-app #f3f4f9` / accent `#6757ea`（HSL 色相 230° / 247°）；lavender `--bg-app #efedf9` / accent `#8b74e2`（250° / 253°）。两者都是「近白淡紫底 + 紫色强调」，主视觉几乎同族；ocean 与 ocean-light、forest-dark 与 forest 虽为深浅成对，但至少明暗对比明确。
- **为什么不合理**：用户选择主题卡时难以区分差异，后续维护两套几乎相同的 Token 也会放大对比度问题（紫雾恰好是最难的配色）。
- **修改建议**：要么合并 light 与 lavender（保留一个更中性的浅色基线），要么把 lavender 的底色/强调向更明确的紫罗兰冷调拉开（如背景更偏紫、accent 收深），同时用对比度校验兜底。
- **优先级**：P2

### Issue 7（P2）三种视觉风格差异偏弱，且消费面有限

- **问题名称**：studio / minimal / soft 的差异主要集中在少量卡片/按钮 Token
- **所在页面**：全站
- **对应源码**：`frontend/src/style.css:987-1033`；实测风格 Token 对比：minimal 去掉 card 边框/阴影并改按钮底；soft `--radius-shift: 2px` + card/input 混入 6% accent + 更强阴影
- **具体表现**：截图对比 `projects-dark-{studio,minimal,soft}-1440.png`，三者整体轮廓与信息层级高度一致；仓库内 `.miyo-card` 仅 15 处，而 `bg-card/bg-panel` 硬类 138 处，意味着大量表面不消费 `--card-*` 风格 Token，风格切换只在少数容器上生效。
- **为什么不合理**：三个风格在设置页预览图中被描述为「IDE 质感 / 极简 / 柔和」，实际切换后页面性格变化不明显，用户会怀疑功能未生效；同时风格体系与半边 Token 的局部性，会在重构时产生维护债务。
- **修改建议**：重构时要么收窄为 2 档（studio / soft）并诚实描述，要么把表面层（表格、列表行、弹窗、顶栏、页签）统一纳入风格 Token 的消费范围；不要为了视觉差异而扩大改动面。
- **优先级**：P2

### Issue 8（P2）小号中文字号偏小

- **问题名称**：10px 中文标签（`--fs-2xxs`）在多个页面用于中国字短标签
- **所在页面**：集成测试（「业务目录」及计数）、插件中心（「内置」）、搜索快捷键提示（「⌘K」）等
- **对应源码**：`frontend/src/style.css` 的 `--fs-2xxs: 10px`；`frontend/src/components/ui/Tabs.vue`、集成 `ScenarioFolderTree.vue` 等使用 `text-2xxs`
- **具体表现**：自动化扫描到 5 处 ≤10px 文本节点；截图中「业务目录」在 1440 下已偏小，中文笔画较密时辨识成本明显高于英文。
- **为什么不合理**：`--fs-2xxs` 对英文微徽章合适，但中文在 10px 下几乎达到可读性下限；设计体系没有区分「中文标签」与「拉丁徽章」的字号策略。
- **修改建议**：中文标注最低 11px（`--fs-xxs`），仅对纯拉丁缩写/快捷键保留 10px；或在重构时给 `--fs-2xxs` 增加中文字体 fallback 的视觉补偿（加粗/字距）。
- **优先级**：P2

---

## 4. 页面级问题清单

### Issue 9（P1）GraphQL 调试在 1024×768 下响应区完全在首屏之外，发送后无自动定位

- **问题名称**：响应不可见 / 编辑器固定高度，缺少分区缩放
- **所在页面**：GraphQL 调试 `/graphql`
- **对应源码**：`frontend/src/domains/endpoint/views/GraphQLView.vue:774`（`.hl-wrap { height: 300px }`）、`:906`（`.gql-resp { height: 420px }`）、`:281`（`send()` 未在响应后滚动或聚焦响应区）、`:671`（`.gql-body` 内部滚动）
- **具体表现**：1024×768 实测（截图 `graphql-dark-studio-1024.png`，探针：文档高度=视口高度 768，内部滚动容器里两个 300px 编辑器占满首屏），点击发送后响应区位于可视区下方；1440×900 时响应仅露出一条空态文字，真正返回后 420px 的 ResponsePanel 同样需要滚动才能看到。`send()` 没有任何 `scrollIntoView` / 滚动行为。
- **为什么不合理**：调试器的核心闭环是「发送即见响应」；把响应埋在首屏之下会直接拉长每次验证路径，且没有「运行后自动切到结果」的反馈。
- **修改建议**：发送成功后自动把响应区滚入视野（或把状态条固定在顶栏右侧/底部），并给 GraphQL 的双编辑器 + 响应区做可拖拽 SplitPanes（复用现成 `SplitPanes`），高度不再写死 300/420。
- **优先级**：P1

### Issue 10（P2）Dashboard 首屏「新建项目」入口重复，空闲状态留白偏大

- **问题名称**：多处并列同一主行动；欢迎区/最近活动占位密度低
- **所在页面**：项目首页 `/projects`（含空数据）
- **对应源码**：`frontend/src/domains/workspace/views/ProjectList.vue` 的欢迎卡 / 快速开始 / 工具栏 / `EmptyState`；项目卡组件 `ProjectCard.vue`
- **具体表现**：空数据时首屏同时出现「+ 新建项目（快速开始）」「+ 新建 API 项目（工具栏）」「+ 新建 API 项目（空状态）」，以及「导入项目」两处入口；非空时页面下半部（1440×900 约 30%）整片留白，最近活动卡片在无历史时只有「暂无活动」一行却占整行宽度。截图：`projects-dark-studio-1440.png`、`projects-empty-dark-1440.png`。
- **为什么不合理**：重复 CTA 会稀释主行动；大面积空白让开发者工具首页显得「没加载完」，也浪费了可展示的快捷入口/最近接口空间。
- **修改建议**：空数据时只保留空状态一个主 CTA（快速开始退为次要文本链接）；「最近活动」为空时改为单行紧凑提示，把垂直空间留给常用项目；非空数据时可把「最近活动」与项目网格合并成更紧凑的节奏。
- **优先级**：P2

### Issue 11（P2）1024 宽度下首页工具栏折行后视觉断链

- **问题名称**：筛选工具与右侧操作在两个行段，右侧组孤悬
- **所在页面**：项目首页 `/projects`（1024×768）
- **对应源码**：`frontend/src/domains/workspace/views/ProjectList.vue` 工具栏容器
- **具体表现**：截图 `projects-dark-studio-1024.png`：第一行是搜索/筛选/排序/计数，第二行右对齐地掉出「网格切换 / 团队管理 / 新建 API 项目」，行间距和断点没有视觉关联；同时「3 个项目 · 1 个分组」停在第一行中间。
- **为什么不合理**：工具栏折行本身可接受，但折行后的分组缺乏对齐逻辑，看起来像布局溢出而非有意响应式。
- **修改建议**：在窄于 ~1100px 时把「新建」拆为单独一行的主按钮条，或将筛选器折叠为单行 + 更多菜单；明确折行分区与间距。
- **优先级**：P2

### Issue 12（P2）AI 测试上下文中的接口路径被截断且无悬停提示

- **问题名称**：长路径 `{{orderId}}` 等被省略，无 title/Tooltip
- **所在页面**：AI 自动化测试 `/ai-test`（左侧「项目上下文」）
- **对应源码**：`frontend/src/domains/agent/components/ai/ai/ContextPanel.vue:150`（`.ctx-row-path` 无 `title`），样式在 `:379`
- **具体表现**：实测文本截断对象为 `/orders/{{orderId}}`（截图中显示为 `/orders/{{orde…`）；扫描指标 `clipped: ["/orders/{{orderId}}"]`（深浅主题均出现）。行本身有 `title`，但内容是「快捷生成用例」，不是完整路径。
- **为什么不合理**：接口调试工具里路径是识别接口的关键上下文；截断后无法确认 `{orderId}` 这类变量路径，且 title 被占用。
- **修改建议**：给 `.ctx-row-path` 加独立 title 或使用全局 `v-tooltip-overflow`，或允许两行显示。
- **优先级**：P2

### Issue 13（P2）集成测试 / 实时调试首屏空态缺少引导

- **问题名称**：有项目但无场景 / 无连接时，主区域是整块空画布
- **所在页面**：集成测试 `/integration`、实时调试 `/realtime`
- **对应源码**：`frontend/src/domains/integration/views/IntegrationView.vue`、`frontend/src/domains/endpoint/views/RealtimeView.vue`、场景库 `ScenarioLibrary` 区域
- **具体表现**：集成测试有 1 条场景时，右侧详情区为空且无「选择场景 / 新建步骤」提示（`integration-dark-studio-1440.png`）；实时调试连接前左右两栏只有各一行空态文案（`realtime-dark-studio-1440.png`），空态占比超过 80%。
- **为什么不合理**：这属于引导问题而非美观问题：首次使用者不知道该点哪；但同时也要注意，空态在开发工具里属于常态，不能堆太多装饰。
- **修改建议**：集成测试详情区给一个轻量「选择左侧场景，或点击 + 新建场景」提示 + 主按钮；实时调试保留现有两段空态即可，仅在顶部 URL 行加清晰聚焦态/示例地址。
- **优先级**：P2

### Issue 14（P2）项目卡只有单击与「…」菜单，没有右键菜单/双击进入

- **问题名称**：交互惯例不统一（项目卡 vs 场景树 vs 页签）
- **所在页面**：项目首页 `/projects`
- **对应源码**：`frontend/src/domains/workspace/components/projectlist/projectlist/ProjectCard.vue:105`（仅 `@click="emit('open')"`；无 `contextmenu` / `dblclick`）；而 `ScenarioFolderTree.vue:834`、`EndpointTree.vue:1167`、`TabBar.vue:315` 均有右键菜单
- **具体表现**：右键项目卡不出现菜单（浏览器原生菜单），双击也只是触发两次 `open`；在场景树/接口树/编辑器页签里右键都有上下文菜单。
- **为什么不合理**：同一产品里「右键打开更多操作」在列表树可用、在项目卡不可用，会让用户产生操作不一致感；列表视图同理。
- **修改建议**：为项目卡 / 列表行复用现有 `Menu` 挂 `@contextmenu.prevent`，动作与「…」菜单保持同源。
- **优先级**：P2

### Issue 15（P2）集成测试顶栏信息层级与其它工作台不同

- **问题名称**：核心 Tab 与项目选择/环境控件挤在同一条 44px 顶栏
- **所在页面**：集成测试 `/integration`
- **对应源码**：`frontend/src/domains/integration/views/IntegrationView.vue` 顶栏；`frontend/src/components/navigation/PageHeader.vue`
- **具体表现**：`integration-dark-studio-1024.png` 中顶栏依次是「集成测试 / 工作台 / 返回 / [场景库|测试套件|执行历史] / 项目下拉 / 无环境」，在 1024 宽度下已经比较拥挤；而 Workspace 顶栏是品牌 + 工作台 + 项目标签 + 环境；插件中心是品牌 + 工作台 + 返回 + 页签。三者的「项目上下文」位置不一致。
- **为什么不合理**：全产品级重构会统一壳层，现在各工作台各自排布，一致性成本高；用户跨工作台时目标位置会漂移。
- **修改建议**：重构时定义「工作台顶栏规范」：左区（返回 + 工作台切换 + 标题）、中区（页面/业务导航）、右区（项目 + 环境 + 全局操作），各工作台只替换中区插槽；本轮基线不动。
- **优先级**：P2

---

## 5. 交互问题清单

**补充观察**：Realtime 的连接结果位于独立面板，受与 Issue 9 相同的布局结构影响（待真实连接复测）；不再单独计数。

### Issue 16（P2）Toast 覆盖工作台顶栏

- **问题名称**：全局错误/成功 Toast 固定在顶部居中，压住顶栏/设置弹窗标题区
- **所在页面**：全站
- **对应源码**：`frontend/src/components/ui/ToastHost.vue`
- **具体表现**：截图中全局错误 Toast（Mock 环境字段缺失时）出现在顶部居中，正好覆盖工作区页签与设置弹窗上缘（`settings-sequences-dark-1440.png` 等），在 1024 宽度下更贴近标题；`--z-toast: 1000` 保证其在最上层，但位置未避让顶栏。
- **为什么不合理**：阻断性的顶部 toast 会遮挡标题与关闭按钮；而这类错误在设置页里连续出现时阅读体验更差。
- **修改建议**：错误 Toast 在桌面端改为右上角堆叠（或顶部下方 + 不覆盖 44px 顶栏），或给顶栏预留 toast offset；保留底部输入提示的布局不变。
- **优先级**：P2

### 已验证良好（无需修改）

- **焦点提示**：全局 `:where(:focus-visible)` 零特异性 2px 焦点环，输入框有 accent 描边 + tint 光晕；`Tabs` / `Menu` / `CustomSelect` 均带 focus-visible 样式。
- **Modal / Drawer 关闭**：Esc 经 escStack 分层、点击遮罩、关闭按钮都走 `guardClose`；设置弹窗 `guardSettingsClose` 与 App 的窗口关闭守卫都覆盖未保存数据（代码与既有单测可见）。
- **Loading / Disabled / 提交防重**：共享 `Spinner`、按钮 `busy`/`disabled`、`aria-busy` 使用广泛；未发现需 additive 的缺口。
- **Dropdown / Popover 定位**：`WorkbenchSwitcher` 依据视口自动上下翻转；`CustomSelect` pop 有滚动移出处理；本轮未发现被遮挡。
- **可访问名称**：7 个核心页面没有匿名 icon button；`Modal` 有 aria-label/title。
- **主题切换防闪烁**：`theme-switching` 守卫类 + `index.html` 预解析，已验证。

> 未验证的交互（真实桌面端）：Tauri 原生标题栏/拖拽区、文件选择器、真实网络流式响应、WebKit 下的按钮塌缩（历史已知点）。见 §11。

---

## 6. 响应式问题

本轮在 **1440×900 / 1280×800 / 1024×768** 三档、深/浅主题与 3 种风格下完成 110 张截图 + DOM 度量：

- **无横向溢出**：所有页面的 `scrollWidth - clientWidth ≤ 1`；未出现横向滚动条或内容被裁出右边界。
- **1024 下的压力点**（均为可接受的降级，P2 或以下）：
  - 首页工具栏折行后的分组对齐（Issue 11）；
  - Workspace 地址栏被压缩，主机名 `api.example.test` 被截断（输入框已预留 90px 给历史/复制/清空按钮，无重叠，属于可接受截断，未单列）；
  - AI 测试在 1024 时左侧上下文面板收起（交互式折叠，不算缺陷），但窄聊天列中出现接口路径截断且无提示（Issue 12）；
  - GraphQL 响应区不可见（Issue 9，属于交互闭环缺口，而非单纯溢出）。
- **已做对的部分**：`PageHeader` 描述在 1080 以下隐藏；`SplitPanes` 窄容器自动堆叠；卡片网格 1024 下自动 2 列且不挤压；插件市场、设置对话框在 1024 下仍完整可操作；`8px` 滚动条在深/浅主题统一。
- **待验证**：800px 以下（移动/极窄窗）超出本轮三种分辨率；WKWebView / WebView2 未测（见 §11）。

---

## 7. 公共组件问题

- **整体评价**：公共组件覆盖度与完成度好（`Modal` / `Drawer` / `Tabs` / `CustomSelect` / `Menu` / `SegmentedControl` / `StatusBadge` / `Spinner` / `EmptyState` / `Skeleton` / `Tooltip` / `SplitPanes` / `CollapsibleSection` 等），都遵循同一 Token 与焦点/层级约束；本轮**没有发现需要推翻重构的公共组件**。
- **Issue 1 的根因层**：公共组件层缺少「原生 button / form 基线 reset」这一底层约定，导致页面一旦绕过 `.miyo-btn` 就掉回 UA 样式（见 §2 Issue 1、Issue 3）。应在设计系统重构前先补基础层，而不是在每个页面单独打补丁。
- **风格 Token 消费不完整**（见 Issue 7）：`--card-*` / `--btn-*` / `--input-*` 的消费集中在 `.miyo-card` / `.miyo-btn` / `.miyo-input` 三个类上，但项目内仍有大量 `bg-card` / `bg-panel` 的工具类表面，导致 minimal/soft 无法作用于它们。重构时建议在 `@theme` / 组件层为「panel / card / list-row / table-header」定义语义类，而不是靠页面自行拼 Tailwind 色类。
- **`miyo-*` 兼容别名仍占大量 CSS**：属于历史资产，不构成 bug，但重构成本要注意。

---

## 8. 插件 UI 一致性问题

**本轮做到的验证**

- 插件中心（已安装 / 市场）、插件安装→启用→动态路由注册→停用注销的宿主链路已验证；插件导航入口会出现在 Dashboard 侧栏（`Java 方法调试`、`Kafka 调试工作台`），也会出现在 `WorkbenchSwitcher` 的工作台菜单。
- 宿主主题注入查看代码已确认：`frontend/src/plugins/host/themeInjection.ts` 同时注入 `data-host-theme` 与 `data-host-style`；`PluginIframeHost.vue` 监听主题/风格并推送 `host.theme` 事件。
- 历史证据：`docs/imags/ui-consistency/kafka-{dark,light}-1440.png`、`xxl-job-{dark,light}-1440.png`（上一轮一致性审计的独立插件 UI 截图，已对齐宿主语义色；本轮未重新生成）。

**本轮无法验证的部分（不要误读为通过）**

- 通过 UI 安装 Kafka 模拟包并进入 `/p/com-miyo-kafka` 后，插件工作台落在错误态：
  「插件页面加载失败 — Cannot read properties of null (reading 'replace')」。
  该错误发生在浏览器 Mock 环境：Mock 的 `read_text_file`/`install_path` 返回空值（见 `frontend/src/e2e/mockBackend.ts`），并非真实 Tauri 链路。**本轮因此没有拿到可用的插件工作台实时截图**，插件 iframe 内的字体、间距、主题切换、loading/error 态、`data-host-style` 实际消费情况全部**标记为待验证**。
- 在真实桌面构建中，用 `PLUGIN-SYSTEM.md` 的安装路径重新验证：① 宿主深/浅/三风格切换时 iframe 是否即时跟随；② iframe 内部是否出现与宿主不一致的圆角/边框/字号；③ 插件工作台顶栏与宿主 `PageHeader` 是否对齐；④ 插件加载失败/侧车异常时的错误态是否可读。
- 另外：`docs/ui-consistency-audit.md` 已有「插件 UI 主题注入、语义色对齐」的历史结论，但没有覆盖三风格（studio/minimal/soft）与窄分辨率，这两项也列待验证。

---

## 9. 性能相关的 UI 问题

本轮未做正式性能基准；只列与 UI 体验直接相关、可以确认的观察：

- **正向**：`SettingsDialog`、`GraphQLView` 等大页面走懒加载；`GraphQLView` 大响应已有 1MB 解析上限保护；`ResponsePanel` 等复用 `useVirtualList` / 分块；`prefers-reduced-motion` 有全局兜底。相关既有文档（`docs/ui-ux-refinement.md`）与 `frontend/tests/perf/`、`perf/scripts/` 工具仍在。
- **可疑点（待验证）**：`Projects` 首页每次进入会调用 `listProjectQuality`（N 个项目聚合）+ 最近活动；在 100+ 项目时需实测列表渲染与首屏时间。`flake`/`image background` 下 `backdrop` 或多层半透明可能带来滚动合成开销（自定义主题背景图模式）。这两项**没有在本次真实数据量下验证**，列入 §11，不要当作已确认缺陷。
- **本次实测的 UI 性能感知**：首次进入某个懒加载路由时，截图里可以观察到页面处于空白 + 顶部进度条阶段（首次 chunk 拉取延迟，1440 深色下集成测试截图捕获到过渡帧），这是懒加载的代价而非 bug；但建议路由 chunk 首次加载有更明确的整页骨架，避免 1024 下看起来像渲染失败。

---

## 10. 优先级与修改建议

### P0（阻断级）
- 本轮**未发现** P0 级（崩溃 / 数据丢失 / 全页面不可用）的视觉或交互缺陷。仅有的 2 个运行时报错来自浏览器 Mock 的字段缺失（见 §11），需要在真实 Tauri 链路复核后决定是否升级。

### P1（建议在下一轮重构前处理）
1. **Issue 1**：设置页裸 `<button>` 恢复 UA 灰底（`SettingsDialog.vue:1080,1098`）——最容易被用户注意到的可见 bug。
2. **Issue 2**：快捷键默认绑定重复 / 文案歧义（`useShortcuts.ts:59-77,93-106`）。
3. **Issue 4**：紫雾 / 暖沙 / 森林浅绿的 accent 文字与 sand `text-3` 低于 WCAG AA（`style.css:886,797,708`）。
4. **Issue 5**：自定义背景图模式文字可读性无护栏 + 侧栏不跟随自定义色（`theme/apply.ts:86,149`）。
5. **Issue 9**：GraphQL 1024×768 响应区在首屏之外，发送后无自动定位（`GraphQLView.vue:774,906,281`）。

### P2（设计体系重构时一并收口）
6. **Issue 3**：补全局表单/按钮 reset 并加回归断言。
7. **Issue 6**：合并或拉开「极简浅色 / 紫雾」的配色差异。
8. **Issue 7**：三种视觉风格的消费面与差异；若不想扩张，合并为两档并在文案上如实描述。
9. **Issue 8**：中文 10px 标签提至 11px（仅拉丁微徽章保留 10px）。
10. **Issue 10**：Dashboard 空态/首屏 CTA 去重、压缩空白。
11. **Issue 11**：1024 首页工具栏折行分区。
12. **Issue 12**：AI 测试上下文路径截断补 tooltip/两行。
13. **Issue 13**：集成测试详情区空态引导。
14. **Issue 14**：项目卡右键菜单对齐场景树/页签。
15. **Issue 15**：统一各工作台顶栏信息架构（重构目标态）。
16. **Issue 16**：Toast 避让顶栏 / 设置标题区。

### 「不要重写」的清单（已有良好实现，重构时保留语义）
- 主题 Token 单源 + `data-theme` / `data-theme-id` / `data-style` 正交模型；
- `theme-switching` 守卫类 + `index.html` 首帧预置；
- Modal / Drawer 的焦点陷阱、escStack、body 锁滚、焦点归还；
- 全局 focus-visible 光环；
- prefers-reduced-motion 全局降级 + 状态脉冲例外；
- 公共组件的 `aria-*` 与命名完整性（本轮 0 匿名按钮）；
- 现有响应式堆叠（SplitPanes 自动上下堆叠、PageHeader 窄屏隐藏副描述）。

---

## 11. 待验证清单（不要当作已确认问题）

1. **真实桌面插件工作台**：浏览器 Mock 下 iframe 加载报 `Cannot read properties of null (reading 'replace')`（安装后进入 `/p/com-miyo-kafka`）；需在真实 Tauri 打包版复测 iframe 页面、三重点样式、主题/风格实时同步、错误态（见 §8）。
2. **设置 → MCP 服务页签在浏览器 Mock 下渲染报错**：`Cannot read properties of undefined (reading 'hasLegacyRustfox')`（`SettingsMcpTab.vue` 模板访问 `integration.skill.hasLegacyRustfox`，Mock 未提供 `skill` 字段）。需确认后端在所有情况下都保证 `skill` 非空；无论后端如何，建议模板侧用可选链/空值守卫，避免部分数据直接白屏。
3. **设置页打开时偶发 Toast**：`Cannot read properties of null (reading 'base_url')`（仅浏览器 Mock 环境，与 `base_url` 字段缺失相关）。真实环境需复测。
4. **WKWebView / WebView2 渲染差异**：本轮 Playwright 为 Chromium，macOS 主窗交通灯 88px 预留、flex 按钮子元素 blockify 塌缩等历史已知 WebKit 问题仍需真机复验。
5. **真实网络 / 流式响应 / 大响应体**：GraphQL 420px 响应面板、Realtime 帧列表、AI 流式输出在真实长内容下的滚动/选择/复制体验。
6. **1024 以下与 800 窄窗**：本轮最低 1024；上一轮 E2E 对 800 做过横向溢出回归，但未以中文真实数据做视觉截图（AI 上下文、设置环境双栏）。
7. **性能**：100+ 项目 Dashboard 首屏、`listProjectQuality` 聚合耗时、背景图模式滚动合成开销；请用现有 perf harness 实测。
8. **设置 → 环境管理在 1024 宽度**：设置左侧栏 + 环境列表 + 变量表共三列，本轮未截 1024 环境页（仅 1440），需补测确认不挤压。
9. **插件三风格（studio/minimal/soft）**：宿主已注入 `data-host-style`，但插件 UI 是否真正消费该属性尚未在真实构建中验证。

---

## 附录 A：基线截图目录（`docs/imags/ui-ux-audit/`）

- **主页面 × 深/浅 × studio**：`projects-*`、`workspace-*`、`integration-*`、`realtime-*`、`graphql-*`、`ai-test-*`、`plugins-*`、`plugins-market-*`、`plugin-workbench-*`（最后一项为 Mock 失败态截图，保留作为复现证据）
- **分辨率**：`*-1440.png`（1440×900）、`*-1280.png`（1280×800）、`*-1024.png`（1024×768）；深/浅均覆 1440 与 1024，深 studio 覆 1440/1280/1024
- **视觉风格**：`*-dark-minimal-1440.png`、`*-dark-soft-1440.png`、`*-light-minimal-1440.png`、`*-light-soft-1440.png`（覆盖 7 个核心页面）
- **8 个内置主题**：`theme-{light,dark,ocean,ocean-light,forest-dark,forest,sand,lavender}-{projects,workspace}-1440.png`
- **设置中心 9 页签**：`settings-{general,network,ai,mcp,shortcuts,sequences,data,environments,logs}-{dark,light}-1440.png`
- **设置主题外观（含灰底 bug 现场）**：`settings-theme-appearance-dark-1440.png`
- **弹窗 / 空态**：`modal-create-project-dark-1440.png`、`modal-import-dark-1440.png`、`projects-empty-dark-1440.png`
- **自定义主题**：`custom-gradient-projects-1440.png`、`custom-image-projects-1440.png`
- **历史插件截图（上一轮）**：`docs/imags/ui-consistency/kafka-{dark,light}-1440.png`、`xxl-job-{dark,light}-1440.png`

## 附录 B：复现方式

```bash
cd frontend
npm ci
npx vite --config vite.e2e.config.ts --host 127.0.0.1 --port 5199 --strictPort
# 另一个终端执行 Playwright（系统 Chrome）
npx playwright test
```

- 本轮截图使用的种子数据：3 个项目（电商后端 API / 支付网关 / 用户中心）、3 个环境、5 个接口（GET/POST/PUT/DELETE）、1 条两步场景「下单链路」。
- 自动化基线脚本（检测横向溢出、文本截断、按钮状态与截断文案）不在仓库提交内，如需回归可直接在 `frontend/tests/e2e/` 下扩展 06-theme-viewport 与 07-ui-consistency；现有 E2E 已覆盖其中大部分断言。

## 附录 C：审计声明

- 本报告中**所有对比度数值、溢出/截断计数、按钮背景色**均来自本轮在真实运行页面上执行的 `getComputedStyle` / `getBoundingClientRect` 度量；截图均来自真实生产组件树 + Tauri IPC 内存 Mock，未使用伪造或手工修改的页面。
- 仅标注「待验证」的条目未做真实环境验证，**不能视为已确认缺陷**。
- 本次仅新增审计文档与基线截图，未修改任何 UI 代码；所有 `docs/imags/ui-ux-audit/*.png` 为本轮基线，后续重构请以其为前后对照。
