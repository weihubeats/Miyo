<script setup lang="ts">
/**
 * WorkflowEditor：集成测试场景编辑器（编排 | 脚本双视图 + 运行 / 结果面板）。
 *
 * 布局（信息分层，不堆一屏）：
 * - 顶栏：名称 / 分类 / 执行策略 / 保存 / 运行(停止) / 历史 / 比较 / 导出脚本 / 视图切换；
 * - 中列：可拖拽排序的步骤流（方法徽章 + 名称 + 路径 + 六态状态徽章 +
 *   启停 / 复制 / 删除；写操作步骤带「写操作」角标）；
 * - 右栏：选中步骤详情（请求配置 | 变量提取 | 断言 | 变量链路）；
 * - 底部：运行结果 Dock（复用 ScenarioRunReport：请求 / 响应 / 断言 / 提取详情）。
 *
 * 步骤两种形态：内联请求（步骤自持 method/url/spec，导入导出友好）与
 * 接口引用（endpoint_id，配置跟随接口）。运行统一物化为 BuiltRunStep。
 */
import { type Ref, computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { onBeforeRouteLeave, useRouter } from 'vue-router'
import { open as openDialog } from '@tauri-apps/plugin-dialog'
import Sortable from 'sortablejs'
import { useLocaleStore } from '@/stores/locale'
import { useWorkspaceStore } from '@/stores/workspace'
import { useIntegrationStore } from '@/domains/integration/stores/integration'
import { useMiyoApi } from '@/composables/useMiyoApi'
import { useToast } from '@/composables/useToast'
import { useTauriEvent } from '@/composables/useTauriEvent'
import { useOverlayFullscreen } from '@/composables/useOverlayFullscreen'
import {
  useScenarioRun,
  type BuiltRunStep,
  type ScenarioProgressEvent,
} from '@/domains/integration/composables/useScenarioRun'
import type { ValidateIssue, ValidateField } from '@/utils/scenarioValidate'
import { computeFlowGraph, requiredVarsFrom as requiredVarsFromFlow, toFlowSteps } from '@/utils/scenarioFlow'
import { applyPolicy, detectPolicy, OVERRIDE_POLICIES, type OverridePolicy } from '@/utils/overridePolicy'
import { applyStepOverrides, applyUrlOverride } from '@/utils/stepOverrides'
import { envColorClass } from '@/utils/environment'
import { applyPathVars } from '@/utils/pathVariables'
import { formatDateTime } from '@/utils/dateTime'
import CustomSelect from '@/components/ui/CustomSelect.vue'
import Icon from '@/components/ui/Icon.vue'
import IconButton from '@/components/ui/IconButton.vue'
import Menu, { type MenuItem } from '@/components/ui/Menu.vue'
import Modal from '@/components/ui/Modal.vue'
import Tabs, { type TabItem } from '@/components/ui/Tabs.vue'
import SplitPanes from '@/components/ui/SplitPanes.vue'
import ScenarioWorkbenchHeader from '@/domains/integration/components/integration/ScenarioWorkbenchHeader.vue'
import type { NavCrumb } from '@/domains/integration/components/integration/IntegrationNavBar.vue'
import ScenarioStepCard from '@/domains/integration/components/integration/ScenarioStepCard.vue'
import ScenarioPreflight from '@/domains/integration/components/integration/ScenarioPreflight.vue'
import { folderPath } from '@/domains/integration/utils/folderTree'
import ScenarioRunReport from '@/domains/integration/components/scenario/scenario/ScenarioRunReport.vue'
import ScenarioVarsPanel from '@/domains/integration/components/scenario/scenario/ScenarioVarsPanel.vue'
import ExtractList from '@/domains/test-case/components/assertion/assertion/ExtractList.vue'
import AssertionList from '@/domains/test-case/components/assertion/assertion/AssertionList.vue'
import StepRequestEditor from '@/domains/integration/components/integration/StepRequestEditor.vue'
import WorkflowStepControl from '@/domains/integration/components/integration/WorkflowStepControl.vue'
import WorkflowLifecycleEditor from '@/domains/integration/components/integration/WorkflowLifecycleEditor.vue'
import WorkflowScriptEditor from '@/domains/integration/components/integration/WorkflowScriptEditor.vue'
import { coerceExpected } from '@/domains/integration/utils/expectedValue'
import RunResultView from '@/domains/integration/components/integration/RunResultView.vue'
import RunCompareModal from '@/domains/integration/components/integration/RunCompareModal.vue'
import RunHistoryPanel from '@/domains/integration/components/integration/RunHistoryPanel.vue'
import type {
  Endpoint,
  EndpointSummary,
  Scenario,
  ScenarioAssertionRule,
  ScenarioExtractRule,
  ScenarioStep,
  StepCondition,
  StepLoop,
  StepOverrides,
} from '@/types/miyoApi.d'
import type { EditorAssertion, EditorExtract, EditorStep } from '@/domains/integration/components/integration/editorTypes'
import { useScenarioValidation } from '@/domains/integration/composables/useScenarioValidation'
import { useWorkflowScript } from '@/domains/integration/composables/useWorkflowScript'
import { errorText } from '@/utils/errorText'
import { recordPerf } from '@/utils/perfMetrics'

const props = defineProps<{
  scenarioId: string
  /** 返回目标文案（默认返回测试场景；从批次进入为返回批次详情）。 */
  backLabel?: string
  /** 面包屑祖先层级（不含「集成测试」与当前场景名）。 */
  parentCrumbs?: { label: string }[]
}>()
const emit = defineEmits<{ (e: 'back'): void }>()

const router = useRouter()
const t = useLocaleStore().t
const workspace = useWorkspaceStore()
const store = useIntegrationStore()
const api = useMiyoApi()
const toast = useToast()

// ---------- 场景加载与编辑态 ----------
// 编辑态类型共享于 ./editorTypes.ts（校验/脚本视图组合式同样消费）。

function emptyInline(): EditorStep['inline'] {
  return {
    method: 'GET',
    url: '{{base_url}}/',
    spec: {
      params: [],
      headers: [],
      path_variables: [],
      auth: { type: 'none' },
      body: { mode: 'none' },
      timeout_ms: null,
      follow_redirects: true,
      tests: null,
      disable_cookies: false,
    },
  }
}

let stepSeq = 0
function newStepKey(): string {
  stepSeq += 1
  return `step-${Date.now().toString(36)}-${stepSeq}`
}

const scenario = ref<Scenario | null>(null) as Ref<Scenario | null> // `as Ref`：绕开 UnwrapRef 对深嵌套场景类型的 TS2589（运行时行为不变）
const name = ref('')
const description = ref('')
const category = ref('')
const steps = ref<EditorStep[]>([])
const scriptDraft = ref('')
const loading = ref(true)
const saving = ref(false)
/** 最近一次保存是否失败（顶栏保存状态「保存失败」；用户再编辑或保存成功即清除）。 */
const saveError = ref(false)

/** 编辑修订号：所有编辑入口显式 touchDraft()，dirty 只做 O(1) 比较。 */
const draftRevision = ref(0)
const savedRevision = ref(0)
function touchDraft(): void {
  draftRevision.value += 1
  saveError.value = false
}
const dirty = computed(() => scenario.value !== null && draftRevision.value !== savedRevision.value)

/** 编辑区原生 input/change（含子组件 v-model 写入）统一标记修订。 */
function onDraftFieldEvent(): void {
  const start = performance.now()
  touchDraft()
  requestAnimationFrame(() => {
    recordPerf('workflow_editor.input_latency', performance.now() - start, { count: 1 })
  })
}

function onNameUpdate(value: string): void {
  if (value === name.value) return
  name.value = value
  touchDraft()
}

// 左侧目录树操作（重命名 / 移动目录 / 收藏）同步当前正在编辑的场景元信息。
watch(
  () => store.libraryItems.find((x) => x.id === props.scenarioId),
  (item) => {
    if (!item || !scenario.value) return
    scenario.value.folder_id = item.folder_id ?? null
    scenario.value.favorite = !!item.favorite
    if (item.name !== scenario.value.name) {
      const sameName = name.value === scenario.value.name
      scenario.value.name = item.name
      if (sameName) {
        name.value = item.name
      }
    }
  },
)

const scenarioRef = computed(() => (scenario.value ? { id: scenario.value.id, name: scenario.value.name } : null))

/** 所属目录路径（导航栏展示；未分类为空）。 */
const folderName = computed(() =>
  scenario.value?.folder_id ? folderPath(store.folders, scenario.value.folder_id) : '',
)

/** 执行结果页的返回先回场景详情（层级：场景详情 → 执行详情）。 */
const effectiveBackLabel = computed(() => {
  if (props.backLabel) return props.backLabel
  return viewMode.value === 'result'
    ? t('integration.navBackScenario')
    : t('integration.navBackScenarios')
})

/** 返回按钮：结果页 → 编辑页；其余走脏数据确认后回列表 / 批次。 */
function onNavBack(): void {
  if (viewMode.value === 'result' && !props.backLabel) {
    viewMode.value = 'manual'
    return
  }
  requestBack()
}

/** 统一导航层级：批次来源保留完整前缀；普通编辑态外层顶栏已有「集成测试」，此处仅展示目录层级。 */
const navCrumbs = computed<NavCrumb[]>(() => {
  if (props.parentCrumbs?.length) {
    return [{ label: t('integration.title') }, ...props.parentCrumbs]
  }
  if (folderName.value) {
    return folderName.value.split(' / ').map((part) => ({ label: part }))
  }
  return []
})

/** 主视图切换（全局导航栏中部页签）。 */
function switchView(key: string): void {
  if (key === 'manual' || key === 'script' || key === 'result') viewMode.value = key
}

// ---------- 步骤折叠 / 批量选择（纯视图状态，不落库） ----------
const collapsedSteps = ref<Set<string>>(new Set())
function toggleStepCollapsed(key: string): void {
  const next = new Set(collapsedSteps.value)
  if (next.has(key)) next.delete(key)
  else next.add(key)
  collapsedSteps.value = next
}

const batchMode = ref(false)
const checkedSteps = ref<Set<string>>(new Set())
const allStepsChecked = computed(
  () => steps.value.length > 0 && steps.value.every((s) => checkedSteps.value.has(s.key)),
)
function toggleBatchMode(): void {
  if (batchMode.value || checkedSteps.value.size > 0) {
    batchMode.value = false
    checkedSteps.value = new Set()
  } else {
    batchMode.value = true
  }
}
function toggleStepChecked(key: string, checked: boolean): void {
  const next = new Set(checkedSteps.value)
  if (checked) next.add(key)
  else next.delete(key)
  checkedSteps.value = next
}
function toggleCheckAll(): void {
  checkedSteps.value = allStepsChecked.value
    ? new Set()
    : new Set(steps.value.map((s) => s.key))
}
function clearCheckedSteps(): void {
  checkedSteps.value = new Set()
  batchMode.value = false
}
function batchSetEnabled(enabled: boolean): void {
  let changed = false
  for (const s of steps.value) {
    if (checkedSteps.value.has(s.key) && s.enabled !== enabled) {
      s.enabled = enabled
      changed = true
    }
  }
  if (changed) touchDraft()
}
function batchDuplicateSteps(): void {
  const copies: EditorStep[] = []
  for (const s of steps.value) {
    if (!checkedSteps.value.has(s.key)) continue
    const copy: EditorStep = JSON.parse(JSON.stringify(s))
    copy.key = newStepKey()
    copies.push(copy)
  }
  if (!copies.length) return
  steps.value.push(...copies)
  touchDraft()
  clearCheckedSteps()
  selectStep(copies[copies.length - 1]!)
}
function batchRemoveSteps(): void {
  const removed = new Set(checkedSteps.value)
  if (!removed.size) return
  steps.value = steps.value.filter((s) => !removed.has(s.key))
  touchDraft()
  if (selectedKey.value && removed.has(selectedKey.value)) selectedKey.value = null
  clearCheckedSteps()
}

/** 校验问题定位到变量时，变量面板自动展开并过滤该名称。 */
const varFocus = ref<string | null>(null)

// ---------- 校验警告忽略（会话内，不落库） ----------
const ignoredWarnings = ref<Set<string>>(new Set())
function ignoreWarning(key: string): void {
  const next = new Set(ignoredWarnings.value)
  next.add(key)
  ignoredWarnings.value = next
}

// ---------- 顶栏更多菜单 / 添加步骤菜单 / 结果定位 ----------
function openMoreMenu(e: MouseEvent): void {
  menuContext.value = 'more'
  const items: MenuItem[] = [
    { key: 'panel-history', label: t('integration.moreHistory'), icon: 'history' },
    {
      key: 'compare',
      label: t('integration.moreCompare'),
      icon: 'layout-grid',
      disabled: !run.runHistory.value.length,
    },
    { key: 'export-script', label: t('integration.moreExport'), icon: 'download' },
    { key: 'fullscreen', label: editorFullscreen ? t('integration.moreExitFullscreen') : t('integration.moreFullscreen'), icon: 'maximize-2' },
    { key: 'delete-scenario', label: t('scenario.delete'), icon: 'trash', danger: true, dividerBefore: true },
  ]
  menuRef.value?.openAt(e.currentTarget as HTMLElement, items)
}

function openAddStepMenu(e: MouseEvent): void {
  menuContext.value = 'add-step'
  menuRef.value?.openAt(e.currentTarget as HTMLElement, [
    { key: 'request', label: t('integration.addRequestStep'), icon: 'plus' },
    {
      key: 'endpoint',
      label: t('integration.addRefStep'),
      icon: 'file-plus',
      disabled: !workspace.endpoints.length,
    },
    { key: 'condition', label: t('integration.addConditionStep'), icon: 'zap', dividerBefore: true },
    { key: 'loop', label: t('integration.addLoopStep'), icon: 'refresh' },
    { key: 'wait', label: t('integration.addWaitStep'), icon: 'clock' },
    { key: 'script-view', label: t('integration.viewScript'), icon: 'code', dividerBefore: true },
  ])
}

/** 从「添加步骤」菜单打开接口选择（复用现有 add-endpoint 上下文）。 */
function openEndpointMenuFromMenu(): void {
  const btn = document.querySelector<HTMLElement>('[data-add-step-btn]')
  if (btn) openEndpointMenu(btn)
}

/** 从步骤卡片跳到执行结果并定位该步。 */
const resultFocusStep = ref<number | null>(null)
function openStepResult(pos: number): void {
  resultFocusStep.value = pos
  viewMode.value = 'result'
}

// ---------- 辅助面板折叠（小窗口可收起） ----------
// 首次进入时按窗口宽度决定：窄窗口默认收起右侧辅助面板，优先保证步骤可读。
const inspectorCollapsed = ref(typeof window !== 'undefined' && window.innerWidth < 900)
function toggleInspector(): void {
  inspectorCollapsed.value = !inspectorCollapsed.value
}

// ---------- 快捷键（不覆盖系统快捷键：仅组合键 + 阻止默认） ----------
function onGlobalKeydown(e: KeyboardEvent): void {
  if (!(e.metaKey || e.ctrlKey)) return
  const key = e.key.toLowerCase()
  if (key === 's') {
    e.preventDefault()
    if (!saving.value) void save()
  } else if (e.key === 'Enter') {
    // 弹窗打开时不触发运行（避免在确认框背后启动执行）。
    if (confirmRunOpen.value || confirmBackOpen.value || varsFillOpen.value || compareOpen.value || historyPanelOpen.value) {
      return
    }
    e.preventDefault()
    onRunClick()
  }
}

// ---------- 返回列表（脏数据确认） / 删除当前场景 ----------
const confirmBackOpen = ref(false)
const deleteCurrentConfirmOpen = ref(false)

async function confirmDeleteCurrentScenario(): Promise<void> {
  const id = props.scenarioId
  try {
    await api.deleteScenario(id)
    deleteCurrentConfirmOpen.value = false
    store.forgetScenario(id)
  } catch (err) {
    toast.error(t('integration.saveFail'), { message: errorText(err) })
  }
}

/**
 * 返回场景列表：有未保存修改先弹确认（编辑器返回钮与顶栏返回共用此入口）。
 * 保存进行中不弹窗（脏基线未定型，等保存落地后 dirty 自会刷新）。
 */
function requestBack(): void {
  if (saving.value) {
    toast.info(t('integration.saveStateSaving'))
    return
  }
  if (dirty.value) confirmBackOpen.value = true
  else emit('back')
}

// 路由级离开保护（侧边栏 / 其他入口切走）：有未保存修改先弹确认。
onBeforeRouteLeave(() => {
  if (saving.value) return false
  if (!dirty.value) return true
  confirmBackOpen.value = true
  return false
})

/** 保存并返回：保存失败不返回（弹窗保留，用户可改选放弃 / 留下继续编辑）。 */
async function saveAndBack(): Promise<void> {
  if (saving.value) return
  const ok = await save()
  if (!ok) return
  confirmBackOpen.value = false
  emit('back')
}

/** 供宿主（IntegrationView）判定：编辑器态切换项目前是否需要脏确认。 */
function isDirty(): boolean {
  return dirty.value
}

defineExpose({ requestBack, save, saveAndBack, isDirty })

async function load(): Promise<void> {
  loading.value = true
  const pid = store.projectId
  if (!pid) {
    loading.value = false
    return
  }
  try {
    const list = await api.listScenarios(pid)
    if (store.projectId !== pid) return // 竞态：已切项目
    const found = list.find((s) => s.id === props.scenarioId)
    if (!found) {
      toast.warning(t('integration.historyMissing'))
      emit('back')
      return
    }
    applyScenario(found)
    await nextTick()
    savedRevision.value = draftRevision.value
  } catch (err) {
    // 加载失败不再静默吞掉后续初始化：提示后返回列表（此前异常上抛会
    // 跳过 onMounted 的历史恢复 / pendingRunId，且 loading 永久卡 true）。
    toast.error(t('integration.loadFail'), {
      message: errorText(err),
    })
    emit('back')
  } finally {
    loading.value = false
  }
}

/** 后端 Scenario → 编辑态。 */
function applyScenario(s: Scenario): void {
  scenario.value = s
  name.value = s.name
  description.value = s.description
  category.value = s.category
  steps.value = s.steps.map(stepToEditor)
  scriptDraft.value = s.script ?? generateScriptText()
  draftRevision.value = 0
  savedRevision.value = 0
}

function stepToEditor(s: ScenarioStep): EditorStep {
  const inlineReq = s.request
    ? {
        method: s.request.method,
        url: s.request.url,
        spec: s.request.spec,
      }
    : emptyInline()
  return {
    key: newStepKey(),
    enabled: s.enabled,
    kind: s.request ? 'inline' : 'ref',
    endpointId: s.endpoint_id ?? null,
    name: s.name ?? '',
    inline: inlineReq,
    extract: parseExtract(s.extract),
    assertions: parseAssertions(s.assertions),
    condition: (s.condition as StepCondition | null | undefined) ?? null,
    loop: (s.loop as StepLoop | null | undefined) ?? null,
    waitMs: s.wait_ms ?? null,
    parallel: s.parallel ?? false,
    retry: (s.retry as import('@/types/miyoApi.d').StepRetry | null | undefined) ?? null,
    overrides: (s.overrides as StepOverrides | null | undefined) ?? null,
    group: s.group ?? null,
  }
}

function parseExtract(v: unknown): EditorExtract[] {
  if (!Array.isArray(v)) return []
  return v
    .map((r) => r as Partial<ScenarioExtractRule>)
    .filter((r) => r && typeof r.name === 'string')
    .map((r) => ({
      name: r.name ?? '',
      from: r.from === 'header' || r.from === 'cookie' || r.from === 'body_regex' ? r.from : 'body',
      path: typeof r.path === 'string' ? r.path : '',
    }))
}

function parseAssertions(v: unknown): EditorAssertion[] {
  if (!Array.isArray(v)) return []
  return v
    .map((r) => r as Partial<ScenarioAssertionRule>)
    .filter((r) => r && typeof r.type === 'string')
    .map((r) => ({
      name: typeof r.name === 'string' ? r.name : '',
      type: (r.type ?? 'status') as ScenarioAssertionRule['type'],
      path: typeof r.path === 'string' ? r.path : '',
      op: (typeof r.op === 'string' ? r.op : 'eq') as NonNullable<ScenarioAssertionRule['op']>,
      expected: r.expected == null ? '' : String(r.expected),
    }))
}

/** 编辑态 → 后端 Scenario（保存体）。 */
function toScenario(): Scenario {
  const base = scenario.value
  const now = new Date().toISOString()
  const outSteps: ScenarioStep[] = steps.value.map((s) => ({
    endpoint_id: s.kind === 'ref' ? s.endpointId : null,
    enabled: s.enabled,
    extract: s.extract.filter((r) => r.name.trim() && r.path.trim()),
    assertions: s.assertions
      .filter((r) => r.type)
      .map((r) => ({
        name: r.name.trim() || null,
        type: r.type,
        path: r.path.trim() || null,
        op: r.op || null,
        expected: coerceExpected(r.expected),
      })),
    name: s.name.trim() || null,
    request:
      s.kind === 'inline'
        ? { method: s.inline.method, url: s.inline.url, spec: s.inline.spec }
        : null,
    condition: s.condition,
    loop: s.loop,
    wait_ms: s.waitMs,
    parallel: s.parallel,
    overrides:
      s.kind === 'ref' && s.overrides && Object.keys(s.overrides).length > 0 ? s.overrides : null,
    group: s.group?.trim() || null,
  }))
  return {
    id: base?.id ?? crypto.randomUUID(),
    project_id: base?.project_id ?? store.projectId ?? '',
    name: name.value.trim() || t('integration.newName'),
    description: description.value,
    category: category.value.trim(),
    sort_order: base?.sort_order ?? 0,
    steps: outSteps,
    script: scriptDraft.value.trim() ? scriptDraft.value : null,
    folder_id: base?.folder_id ?? null,
    tags: base?.tags ?? [],
    favorite: base?.favorite ?? false,
    setup: base?.setup ?? [],
    teardown: base?.teardown ?? [],
    teardown_enabled: base?.teardown_enabled ?? true,
    data_sets: base?.data_sets ?? [],
    variables: (base?.variables ?? [])
      .map((v) => ({ name: v.name.trim(), value: v.value }))
      .filter((v) => v.name.length > 0),
    created_at: base?.created_at ?? now,
    updated_at: now,
  }
}

async function save(): Promise<boolean> {
  if (saving.value) return false
  saving.value = true
  try {
    const saved = await api.saveScenario(toScenario())
    scenario.value = saved
    savedRevision.value = draftRevision.value
    saveError.value = false
    toast.success(t('integration.saved'))
    void store.loadLibrary(true)
    return true
  } catch (err) {
    // 失败态顶栏常驻（不只 toast 一闪）：用户改任一字段或保存成功才清除。
    saveError.value = true
    toast.error(t('integration.saveFail'), {
      message: errorText(err),
    })
    return false
  } finally {
    saving.value = false
  }
}

// ---------- 步骤增删改 ----------
/** 添加内联步骤；可带预置控制项（条件 / 循环 / 等待：菜单「添加步骤」用）。 */
function addInlineStep(preset?: Partial<Pick<EditorStep, 'condition' | 'loop' | 'waitMs'>>): void {
  steps.value.push({
    key: newStepKey(),
    enabled: true,
    kind: 'inline',
    endpointId: null,
    name: '',
    inline: emptyInline(),
    extract: [],
    assertions: [{ name: '', type: 'status', path: '', op: 'eq', expected: '200' }],
    condition: preset?.condition ?? null,
    loop: preset?.loop ?? null,
    waitMs: preset?.waitMs ?? null,
    parallel: false,
    overrides: null,
    retry: null,
  })
  touchDraft()
  selectStep(steps.value[steps.value.length - 1]!)
}

function addRefStep(ep: EndpointSummary): void {
  steps.value.push({
    key: newStepKey(),
    enabled: true,
    kind: 'ref',
    endpointId: ep.id,
    name: '',
    inline: emptyInline(),
    extract: [],
    assertions: [],
    condition: null,
    loop: null,
    waitMs: null,
    parallel: false,
    overrides: null,
    retry: null,
  })
  touchDraft()
  selectStep(steps.value[steps.value.length - 1]!)
}

function duplicateStep(s: EditorStep): void {
  const idx = steps.value.indexOf(s)
  if (idx === -1) return
  const copy: EditorStep = JSON.parse(JSON.stringify(s))
  copy.key = newStepKey()
  steps.value.splice(idx + 1, 0, copy)
  touchDraft()
  selectStep(copy)
}

/** 引用式步骤的覆盖对象惰性创建（KV 表需要可写目标；空对象落盘前归 null）。 */
function ensureOverrides(s: EditorStep): StepOverrides {
  if (!s.overrides) s.overrides = {}
  return s.overrides
}

// ---------- 覆盖策略三态（继承 / 合并 / 替换） ----------
const POLICY_OPTIONS = computed(() =>
  OVERRIDE_POLICIES.map((p) => ({ value: p, label: t(`integration.policy.${p}`) })),
)

/** 当前步骤的覆盖策略（由 overrides 内容推断，无新增持久化字段）。 */
function stepPolicy(s: EditorStep): OverridePolicy {
  return detectPolicy(endpointOf(s)?.request ?? null, s.overrides)
}

/** 切换策略：inherit → null；merge/replace → 按策略重算 overrides。 */
function onPolicyChange(s: EditorStep, value: string): void {
  const policy = (OVERRIDE_POLICIES as string[]).includes(value) ? (value as OverridePolicy) : 'merge'
  s.overrides = applyPolicy(policy, endpointOf(s)?.request ?? null, s.overrides)
  touchDraft()
}

/** 引用式 → 内联：复制接口当前配置为步骤私有请求（此后与接口解耦）。 */
function convertToInline(s: EditorStep): void {
  const ep = endpointOf(s)
  if (!ep) return
  const spec: import('@/types/miyoApi.d').RequestSpec = JSON.parse(JSON.stringify(ep.request))
  s.inline = { method: ep.method, url: urlTemplateFor(ep), spec }
  s.kind = 'inline'
  s.endpointId = null
  s.overrides = null
  if (!s.name.trim()) s.name = ep.name
  touchDraft()
  selectStep(s)
}

function toggleStepEnabled(s: EditorStep): void {
  s.enabled = !s.enabled
  touchDraft()
}

function removeStep(s: EditorStep): void {
  const idx = steps.value.indexOf(s)
  if (idx === -1) return
  steps.value.splice(idx, 1)
  touchDraft()
  if (selectedKey.value === s.key) selectedKey.value = null
}

// ---------- 选中步骤 + 右栏 ----------
const selectedKey = ref<string | null>(null)
const selectedStep = computed(() => steps.value.find((s) => s.key === selectedKey.value) ?? null)
const selectedEndpoint = computed(() =>
  selectedStep.value?.endpointId
    ? workspace.endpointDetail(selectedStep.value.endpointId)
    : null,
)

function selectStep(s: EditorStep | null): void {
  selectedKey.value = s?.key ?? null
  if (s) detailTab.value = 'request'
}

const detailTabs: TabItem[] = [
  { key: 'request', label: t('integration.tabRequest') },
  { key: 'control', label: t('integration.tabControl') },
  { key: 'extract', label: t('integration.tabExtract') },
  { key: 'assert', label: t('integration.tabAssert') },
  { key: 'vars', label: t('integration.tabVars') },
  { key: 'lifecycle', label: t('integration.lifecycleTab') },
]
const detailTab = ref('request')

// ---------- 提取 / 断言行编辑（行编辑器抽为共享组件；增删经 update 事件回写步骤字段） ----------
const selExtract = computed(() => selectedStep.value?.extract ?? [])
const selAssertions = computed(() => selectedStep.value?.assertions ?? [])

function onExtractRules(rules: ScenarioExtractRule[]): void {
  if (!selectedStep.value) return
  selectedStep.value.extract = rules
  touchDraft()
}

function onAssertionRules(rules: ScenarioAssertionRule[]): void {
  // 共享组件按基类型回抛；行数据源自编辑态（含必填字段），此处按编辑态类型收窄。
  if (!selectedStep.value) return
  selectedStep.value.assertions = rules as EditorAssertion[]
  touchDraft()
}

// ---------- 接口引用：URL 模板 / 展示 ----------
function endpointOf(step: EditorStep): Endpoint | null {
  return step.endpointId ? workspace.endpointDetail(step.endpointId) : null
}

function urlTemplateFor(ep: Endpoint): string {
  const isAbs = /^[a-zA-Z][a-zA-Z0-9+.-]*:\/\//.test(ep.path)
  const path = ep.path.startsWith('/') ? ep.path : `/${ep.path}`
  return isAbs
    ? applyPathVars(ep.path, ep.request.path_variables)
    : `{{base_url}}${applyPathVars(path, ep.request.path_variables)}`
}

/** 步骤卡展示行：方法 / 名称 / 路径。 */
function stepMethod(s: EditorStep): string {
  return s.kind === 'inline' ? s.inline.method : (endpointOf(s)?.method ?? 'GET')
}

function stepPath(s: EditorStep): string {
  return s.kind === 'inline' ? s.inline.url : (endpointOf(s)?.path ?? '')
}

function stepTitle(s: EditorStep): string {
  return s.name.trim() || (s.kind === 'ref' ? (endpointOf(s)?.name ?? '') : '') || t('integration.stepUntitled', { n: steps.value.indexOf(s) + 1 })
}

/** 循环徽章：while 显示「≤上限」，count 显示固定轮数。 */
function loopBadgeCount(l: StepLoop): number {
  return l.mode === 'count' ? (l.count ?? 1) : (l.max_loops ?? 10)
}
function loopBadgeTitle(l: StepLoop): string {
  return l.mode === 'count'
    ? t('integration.loopCountTitle', { n: l.count ?? 1 })
    : t('integration.loopWhileTitle', { n: l.max_loops ?? 10 })
}

/** 写操作方法（副作用提示）。 */
const WRITE_METHODS = new Set(['POST', 'PUT', 'PATCH', 'DELETE'])
function isWriteStep(s: EditorStep): boolean {
  return s.enabled && WRITE_METHODS.has(stepMethod(s).toUpperCase())
}

// ---------- 变量链路 + 运行前校验（纯派生状态，见 composables/useScenarioValidation） ----------
const {
  varChain,
  externalVarNames,
  issues,
  errorCount,
  warnCount,
  stepIssues,
} = useScenarioValidation({
  steps,
  workspace,
  name,
  endpointOf,
  urlTemplateFor,
  stepTitle,
  runVariableNames: computed(() =>
    (scenario.value?.variables ?? []).map((v) => v.name.trim()).filter((name) => name.length > 0),
  ),
})

/**
 * 校验面板展开态（纯视图状态，归宿主）。
 * 不能放进 useScenarioValidation：`savedBaseline = draftSnapshot()` → `toScenario()` →
 * `generateScriptText()` 会读它，那条链路在 setup 里就能被 `await run.run()`
 * 触发（未保存时先落库），早于组合式内部 `const` 初始化 → TDZ「Cannot access
 * uninitialized variable」。
 */
const validateOpen = ref(false)

/** 校验项 → 定位：切到编排视图、选中步骤、切到对应页签、滚动到视口。 */
function gotoIssue(issue: ValidateIssue): void {
  if (issue.stepIndex < 0) {
    viewMode.value = 'manual'
    return
  }
  viewMode.value = 'manual'
  const s = steps.value[issue.stepIndex]
  if (!s) return
  selectStep(s)
  const field: ValidateField = issue.field === 'general' ? 'request' : issue.field
  if (detailTabs.some((x) => x.key === field)) detailTab.value = field
  varFocus.value = issue.subject ?? null
  void nextTick(() => scrollStepIntoView(s.key))
}

// ---------- 工作流连线（变量流向可视化） ----------
// 只读取真正影响变量流向的字段：method / wait / retry / 展示名 / 步骤详情文本
// 变化不会触发图重算；同时不再依赖全量 varScanSteps（变量面板与校验另行计算）。
const flowSteps = computed(() =>
  toFlowSteps(
    steps.value.map((s, i) => {
      const referenceTexts: string[] = []
      if (s.kind === 'inline') {
        referenceTexts.push(s.inline.url)
        for (const kv of [...s.inline.spec.params, ...s.inline.spec.headers]) {
          referenceTexts.push(kv.value)
        }
        if (s.inline.spec.body.mode === 'json' || s.inline.spec.body.mode === 'text') {
          referenceTexts.push(s.inline.spec.body.raw)
        }
      } else {
        const ep = endpointOf(s)
        if (ep) {
          referenceTexts.push(urlTemplateFor(ep))
          for (const kv of [...ep.request.params, ...ep.request.headers]) referenceTexts.push(kv.value)
          if (ep.request.body.mode === 'json' || ep.request.body.mode === 'text') {
            referenceTexts.push(ep.request.body.raw)
          }
        }
      }
      for (const a of s.assertions) referenceTexts.push(a.expected)
      return {
        index: i,
        enabled: s.enabled,
        name: '',
        extracts: s.extract,
        referenceTexts,
        conditionName: s.condition?.name ?? null,
        loopWhileName: s.loop?.while_condition?.name ?? null,
        looping: false,
        parallel: s.parallel,
      }
    }),
  ),
)
const flowGraph = computed(() => computeFlowGraph(flowSteps.value, externalVarNames.value))
/** 步骤下标 → 该步「上一条连线」（入口边 from=-1 挂在首个启用步骤上）。 */
const edgeInto = computed(() => {
  const map = new Map<number, (typeof flowGraph.value.edges)[number]>()
  for (const e of flowGraph.value.edges) map.set(e.to, e)
  return map
})

/** 连线上的变量标签：超过 3 个折叠为 +N。 */
function edgeVarsLabel(e: { vars: string[]; externalVars: string[] }): { shown: string[]; more: number; external: boolean } {
  const all = e.vars
  const shown = all.slice(0, 3)
  return { shown, more: Math.max(0, all.length - shown.length), external: all.length === 0 && e.externalVars.length > 0 }
}

// ---------- 运行（useScenarioRun + 物化） ----------
/** 生命周期步骤 → 运行入参（形状与 steps 元素一致；引用式步骤物化为内联）。 */
function lifecycleStepsPayload(phase: 'setup' | 'teardown') {
  const sc = scenario.value
  if (!sc) return []
  return (sc[phase] ?? [])
    .map((st, i) => {
      if (st.request) {
        return {
          endpoint: {
            id: '00000000-0000-0000-0000-000000000000',
            project_id: sc.project_id || '00000000-0000-0000-0000-000000000000',
            folder_id: null,
            name: st.name || `${phase}-${i + 1}`,
            method: st.request.method as Endpoint['method'],
            path: st.request.url,
            description: '',
            status: 'developing' as const,
            sort_order: 0,
            request: st.request.spec,
            created_at: '1970-01-01T00:00:00Z',
            updated_at: '1970-01-01T00:00:00Z',
          },
          url: st.request.url,
          enabled: st.enabled,
          extract: st.extract ?? [],
          assertions: st.assertions ?? [],
          retry: st.retry ?? null,
        }
      }
      const ep = st.endpoint_id ? workspace.endpointDetail(st.endpoint_id) : null
      if (!ep) return null
      return {
        endpoint: ep,
        url: `{{base_url}}${ep.path.startsWith('/') ? ep.path : `/${ep.path}`}`,
        enabled: st.enabled,
        extract: st.extract ?? [],
        assertions: st.assertions ?? [],
        retry: st.retry ?? null,
      }
    })
    .filter((x): x is NonNullable<typeof x> => x !== null)
}

function buildOneRunStep(s: EditorStep): BuiltRunStep | null {
  if (!s.enabled) return null
  if (s.kind === 'inline') {
    const name = s.name.trim() || t('integration.stepUntitled', { n: steps.value.indexOf(s) + 1 })
    const spec = JSON.parse(JSON.stringify(s.inline.spec))
    return {
      retry: s.retry,
      index: steps.value.indexOf(s),
      endpoint: {
        id: '00000000-0000-0000-0000-000000000000',
        project_id: scenario.value?.project_id || '00000000-0000-0000-0000-000000000000',
        folder_id: null,
        name,
        method: s.inline.method as Endpoint['method'],
        path: s.inline.url,
        description: '',
        status: 'developing',
        sort_order: 0,
        request: spec,
        created_at: '1970-01-01T00:00:00Z',
        updated_at: '1970-01-01T00:00:00Z',
      },
      url: s.inline.url,
      enabled: true,
      extract: s.extract.filter((r) => r.name.trim() && r.path.trim()),
      assertions: s.assertions
        .filter((r) => r.type)
        .map((r) => ({
          type: r.type,
          path: r.path.trim() || null,
          op: r.op || 'eq',
          expected: coerceExpected(r.expected),
        })),
      condition: s.condition,
      loop: s.loop,
      wait_ms: s.waitMs,
      parallel: s.parallel,
    }
  }
  const ep = endpointOf(s)
  if (!ep) return null
  // 引用式：克隆接口配置并应用步骤级参数覆盖（未覆盖项沿用接口）。
  const spec: import('@/types/miyoApi.d').RequestSpec = JSON.parse(JSON.stringify(ep.request))
  try {
    applyStepOverrides(spec, s.overrides)
  } catch (err) {
    toast.error(t('integration.overridesInvalid'), {
      message: errorText(err),
    })
    return null
  }
  return {
    index: steps.value.indexOf(s),
    endpoint: { ...ep, request: spec },
    url: applyUrlOverride(urlTemplateFor(ep), s.overrides),
    enabled: true,
    extract: s.extract.filter((r) => r.name.trim() && r.path.trim()),
    assertions: s.assertions
      .filter((r) => r.type)
      .map((r) => ({
        type: r.type,
        path: r.path.trim() || null,
        op: r.op || 'eq',
        expected: coerceExpected(r.expected),
      })),
    condition: s.condition,
    loop: s.loop,
    wait_ms: s.waitMs,
    parallel: s.parallel,
  }
}

function buildRunSteps(): BuiltRunStep[] {
  const out: BuiltRunStep[] = []
  steps.value.forEach((s) => {
    const built = buildOneRunStep(s)
    if (built) out.push(built)
  })
  return out
}

const menuRef = ref<InstanceType<typeof Menu> | null>(null)
function openMenuAt(anchor: HTMLElement, items: MenuItem[]): void {
  menuRef.value?.openAt(anchor, items)
}

/** 「从接口添加」菜单：列出当前项目接口（方法 + 名称）。 */
function openEndpointMenu(anchor: HTMLElement): void {
  menuContext.value = 'add-endpoint'
  openMenuAt(
    anchor,
    workspace.endpoints.map((ep) => ({
      key: ep.id,
      label: `${ep.method} ${ep.name}`,
      icon: 'file' as const,
    })),
  )
}

const run = useScenarioRun({
  store: workspace,
  api,
  toast,
  t,
  scenario: scenarioRef,
  scenarioId: props.scenarioId,
  buildRunSteps,
  dirty,
  save,
  openMenuAt,
  lifecycleSetup: () => lifecycleStepsPayload('setup'),
  lifecycleTeardown: () => lifecycleStepsPayload('teardown'),
  lifecycleTeardownEnabled: () => scenario.value?.teardown_enabled ?? true,
  runVariables: () => scenario.value?.variables ?? [],
})

// ---------- 脚本视图数据 / 动作（独立组合式） ----------
const {
  generateScriptText,
  regenerateScript,
  applyScriptToSteps,
  exportScript,
  copyScript,
} = useWorkflowScript({
  workspace,
  api,
  toast,
  t,
  scriptDraft,
  steps,
  name,
  stopOnFailure: () => run.stopOnFailure.value,
  endpointOf,
  stepTitle,
  urlTemplateFor,
  newStepKey,
  emptyInline,
})

function onApplyScript(): void {
  applyScriptToSteps()
  touchDraft()
}

const viewMode = ref<'manual' | 'script' | 'result'>('manual')

// 脚本视图的文本编辑通过 v-model:draft 写回；单独监听浅 ref，避免深遍历场景。
watch(scriptDraft, () => touchDraft())

// 引用式步骤运行时 / 变量链路需要完整 RequestSpec：仅按场景引用按需补齐详情。
const referencedEndpointIds = computed(() =>
  [...new Set(steps.value.map((s) => s.endpointId).filter((id): id is string => !!id))],
)
watch(
  () => referencedEndpointIds.value.join('\n'),
  (joined) => {
    if (joined) void workspace.ensureEndpointDetails(joined.split('\n'))
  },
  { immediate: true },
)

watch(viewMode, (v) => {
  if (v === 'script' && !scriptDraft.value.trim()) {
    scriptDraft.value = generateScriptText()
  }
})

// ---------- 写操作确认（副作用提示） ----------
const confirmRunOpen = ref(false)

const writeStepTitles = computed(() =>
  steps.value.filter(isWriteStep).map((s) => `${stepMethod(s)} ${stepTitle(s)}`),
)

/** 环境名含生产语义时追加警示（复用 envColorClass 的命名启发式）。 */
const envProdLike = computed(() => {
  const env = workspace.environments.find((e) => e.id === workspace.activeEnvId)
  return envColorClass(env?.name ?? '') === 'prod'
})

function onRunClick(): void {
  if (run.running.value) {
    void run.stop()
    return
  }
  // 运行前校验：有阻断项先展开面板让用户定位修复（不静默拒绝——面板里有「仍然运行」）。
  if (errorCount.value > 0) {
    validateOpen.value = true
    viewMode.value = viewMode.value === 'script' ? 'manual' : viewMode.value
  }
  if (writeStepTitles.value.length) {
    confirmRunOpen.value = true
    return
  }
  void run.run()
}

function confirmRun(): void {
  confirmRunOpen.value = false
  void run.run()
}

/** 确认放弃未保存修改：直接回列表（不落库）。 */
function discardAndBack(): void {
  confirmBackOpen.value = false
  emit('back')
}

/** 校验面板的「仍然运行」：忽略阻断项。写操作照旧走副作用确认。 */
function forceRun(): void {
  validateOpen.value = false
  if (writeStepTitles.value.length) {
    confirmRunOpen.value = true
    return
  }
  void run.run()
}

// ---------- 手填前置变量（单步 / 从步骤执行且无运行时快照时） ----------
const varsFillOpen = ref(false)
const varsFillValues = ref<Record<string, string>>({})
const varsFillNewName = ref('')
const varsFillTarget = ref<{ from: number; only: boolean } | null>(null)
/** 该步（及后续步骤）真正依赖的变量：必须手填，否则运行会拿到空值。 */
const varsFillRequired = computed(() => (varsFillTarget.value ? requiredVarsFrom(varsFillTarget.value.from) : []))
/** 弹窗里列出的行：依赖变量 ∪ 用户手动添加的。 */
const varsFillMissing = computed(() => {
  const names = [...varsFillRequired.value]
  for (const k of Object.keys(varsFillValues.value)) if (!names.includes(k)) names.push(k)
  return names
})
/** 所有必需变量都填了才允许运行。 */
const varsFillReady = computed(() =>
  varsFillRequired.value.every((n) => (varsFillValues.value[n] ?? '').trim().length > 0),
)

/**
 * 计算某步起真正需要的外部输入：该步（含）之后消费、但不是更早启用步骤提取的变量。
 * 这些正是「无快照时链路断掉」的部分，必须由用户补齐。
 */
function requiredVarsFrom(fromIdx: number): string[] {
  return requiredVarsFromFlow(flowSteps.value, flowGraph.value.definedBy, externalVarNames.value, fromIdx)
}

/** 选「从步骤执行 / 单步执行」：有快照直接跑；否则先弹窗收变量。 */
function requestRunFrom(fromIdx: number, onlyThis: boolean): void {
  const start = buildRunSteps().findIndex((b) => b.index === fromIdx)
  if (start === -1) return
  if (run.varsSnapshots.value[start]) {
    void run.runFrom(fromIdx, onlyThis)
    return
  }
  const required = requiredVarsFrom(fromIdx)
  if (!required.length) {
    // 该步不依赖任何前序产物：直接跑，不会产生隐式空变量。
    void run.runFrom(fromIdx, onlyThis)
    return
  }
  varsFillTarget.value = { from: fromIdx, only: onlyThis }
  varsFillValues.value = Object.fromEntries(required.map((n) => [n, '']))
  varsFillNewName.value = ''
  varsFillOpen.value = true
}

function addVarsFillRow(): void {
  const name = varsFillNewName.value.trim()
  if (!name) return
  if (!(name in varsFillValues.value)) varsFillValues.value[name] = ''
  varsFillNewName.value = ''
}

function confirmVarsFill(): void {
  const target = varsFillTarget.value
  if (!target || !varsFillReady.value) return
  const vars: Record<string, string> = {}
  for (const [k, v] of Object.entries(varsFillValues.value)) {
    if (v.trim()) vars[k] = v
  }
  varsFillOpen.value = false
  varsFillTarget.value = null
  void run.runFrom(target.from, target.only, vars)
}

// ---------- 进度事件（scope 卸载自动解绑 + 晚到竞态兜底，见 useTauriEvent） ----------
useTauriEvent<ScenarioProgressEvent>('miyo:scenario-progress', (p) => {
  run.applyProgressEvent(p)
})
onMounted(async () => {
  await load()
  // 先加载历史列表，再恢复最近一次运行：restoreLatestRun 读 runHistory[0]，
  // 并行调用时列表尚未返回必然空跑（恢复功能整体失效）。
  void run.loadHistory().then(() => run.restoreLatestRun())
  // 列表「执行历史」直达：加载指定运行并进入结果视图（与最近一次恢复
  // 共用恢复序号：只有最新一次请求能落状态，乱序返回不互相覆盖）。
  const pending = store.takePendingRun()
  if (pending) {
    const outcome = await run.restoreRun(pending)
    if (outcome.status === 'applied') {
      viewMode.value = 'result'
    }
  }
})
onBeforeUnmount(() => {
  // 组合式内的在途恢复请求随之失效（卸载后不再写状态）。
  run.dispose()
  sortInstance?.destroy()
  sortInstance = null
  stepResizeObserver?.disconnect()
  stepResizeObserver = null
  if (elapsedTimer != null) window.clearInterval(elapsedTimer)
  window.removeEventListener('resize', syncDetailMax)
  window.removeEventListener('keydown', onGlobalKeydown)
})

onMounted(() => {
  syncDetailMax()
  window.addEventListener('resize', syncDetailMax)
  window.addEventListener('keydown', onGlobalKeydown)
})

// ---------- 大型步骤列表虚拟化 ----------
// 只挂载视口附近的步骤卡（卡片内含按钮 / Popconfirm 等子组件），
// 其余行保留同宽占位，拖拽排序仍可在全量节点上完成。
const stepsViewport = ref<HTMLElement | null>(null)
const stepsEl = ref<HTMLElement | null>(null)
const stepsScrollTop = ref(0)
const stepsViewportHeight = ref(600)
const stepHeights = ref<Record<string, number>>({})
const STEP_HEIGHT_ESTIMATE = 76
const STEP_OVERSCAN_PX = 600
const stepLayout = computed(() => {
  const list = steps.value
  const tops = new Array<number>(list.length)
  let total = 0
  for (let i = 0; i < list.length; i++) {
    tops[i] = total
    total += stepHeights.value[list[i]!.key] ?? STEP_HEIGHT_ESTIMATE
  }
  return { tops, total }
})
const visibleStartIndex = computed(() => {
  const { tops } = stepLayout.value
  const top = stepsScrollTop.value - STEP_OVERSCAN_PX
  let i = 0
  while (i < tops.length && tops[i]! + (stepHeights.value[steps.value[i]!.key] ?? STEP_HEIGHT_ESTIMATE) < top) i++
  return i
})
const visibleEndIndex = computed(() => {
  const { tops } = stepLayout.value
  const bottom = stepsScrollTop.value + stepsViewportHeight.value + STEP_OVERSCAN_PX
  let i = visibleStartIndex.value
  while (i < tops.length && tops[i]! <= bottom) i++
  return i
})
const visibleStepKeys = computed(() => {
  const keys = new Set<string>()
  for (let i = visibleStartIndex.value; i < visibleEndIndex.value; i++) {
    keys.add(steps.value[i]!.key)
  }
  return keys
})
function onStepsScroll(): void {
  if (stepsViewport.value) stepsScrollTop.value = stepsViewport.value.scrollTop
}
let stepResizeObserver: ResizeObserver | null = null
function observeStepRows(): void {
  if (!stepResizeObserver || !stepsEl.value) return
  stepResizeObserver.disconnect()
  const viewport = stepsViewport.value
  if (viewport) {
    stepResizeObserver.observe(viewport)
    stepsViewportHeight.value = viewport.clientHeight || 600
  }
  for (const el of stepsEl.value.querySelectorAll<HTMLElement>('[data-rendered="1"]')) {
    stepResizeObserver.observe(el)
  }
}
function onStepResize(entries: ResizeObserverEntry[]): void {
  let changed = false
  for (const entry of entries) {
    const el = entry.target as HTMLElement
    if (el === stepsViewport.value) {
      const h = el.clientHeight || 600
      if (Math.abs(h - stepsViewportHeight.value) > 0.5) stepsViewportHeight.value = h
      continue
    }
    const key = el.dataset.stepKey
    if (!key) continue
    const h = entry.borderBoxSize?.[0]?.blockSize ?? el.offsetHeight
    if (h > 0 && Math.abs((stepHeights.value[key] ?? 0) - h) > 0.5) {
      stepHeights.value[key] = h
      changed = true
    }
  }
  if (changed) void nextTick(observeStepRows)
}
function scrollStepIntoView(key: string): void {
  const viewport = stepsViewport.value
  const idx = steps.value.findIndex((s) => s.key === key)
  if (!viewport || idx < 0) return
  const top = stepLayout.value.tops[idx] ?? 0
  const height = stepHeights.value[key] ?? STEP_HEIGHT_ESTIMATE
  if (top < viewport.scrollTop) {
    viewport.scrollTop = Math.max(0, top - 16)
  } else if (top + height > viewport.scrollTop + viewport.clientHeight) {
    viewport.scrollTop = top + height - viewport.clientHeight + 16
  }
}

// ---------- 拖拽排序（SortableJS，与旧 ScenarioEditor 同款收口） ----------
let sortInstance: Sortable | null = null
onMounted(() => {
  if (!stepsEl.value) return
  sortInstance = Sortable.create(stepsEl.value, {
    handle: '.wf-drag',
    animation: 150,
    forceFallback: true,
    ghostClass: 'wf-ghost',
    filter: 'button, input, select, textarea',
    onEnd: () => {
      // DOM 顺序 → 数组顺序（data-step-key 稳定键）。
      const before = steps.value.map((s) => s.key).join('\n')
      const order = Array.from(stepsEl.value?.querySelectorAll('[data-step-key]') ?? []).map(
        (el) => (el as HTMLElement).dataset.stepKey ?? '',
      )
      const map = new Map(steps.value.map((s) => [s.key, s]))
      const next: EditorStep[] = []
      for (const key of order) {
        const s = map.get(key)
        if (s) {
          next.push(s)
          map.delete(key)
        }
      }
      const ordered = [...next, ...map.values()]
      if (ordered.map((s) => s.key).join('\n') !== before) {
        steps.value = ordered
        touchDraft()
      }
    },
  })
})

onMounted(() => {
  if (typeof ResizeObserver === 'undefined') return
  stepResizeObserver = new ResizeObserver(onStepResize)
  observeStepRows()
})
watch(
  [visibleStartIndex, visibleEndIndex, () => steps.value.length, viewMode],
  () => void nextTick(observeStepRows),
  { flush: 'post' },
)

// ---------- 脚本视图 ----------

/** 全局导航栏中部页签：编辑 / 脚本 / 执行结果（结果页常驻，空态给运行入口）。 */
const workbenchTabs = computed<TabItem[]>(() => [
  { key: 'manual', label: t('integration.tabEdit') },
  { key: 'script', label: t('integration.viewScript') },
  { key: 'result', label: t('integration.viewResult') },
])

/** 运行完成自动进入结果视图（实时进度仍在 Dock；结果视图是完整复盘）。 */
watch(
  () => run.running.value,
  (now, was) => {
    if (was && !now && run.runResult.value) viewMode.value = 'result'
  },
)

/** 历史菜单选中 → 打开该次运行的结果视图。 */
/** 报告落盘：目录选择一次 + 建议文件名写入（历史菜单导出项的宿主回调）。 */
const reportWriteHook = async (suggestedName: string, content: string): Promise<void> => {
  const dir = await openDialog({ directory: true, title: t('integration.reportExport') })
  if (!dir || Array.isArray(dir)) throw new Error('cancelled')
  const path = await api.joinPath(dir, suggestedName)
  await api.writeTextFile(path, content)
}

async function onHistorySelect(item: MenuItem): Promise<void> {
  await run.onHistorySelect(item, { writeTextFile: reportWriteHook })
  if (run.runIsHistory.value) viewMode.value = 'result'
}

// ---------- 执行历史面板（筛选 × 对比 × 按筛选导出） ----------
const historyPanelOpen = ref(false)

/** 面板里点开某条历史：恢复到结果视图（复用 run.restoreRun 的序号仲裁）。 */
async function onHistoryPanelOpenRun(payload: { scenarioId: string; runId: string }): Promise<void> {
  const outcome = await run.restoreRun(payload.runId)
  if (outcome.status === 'missing') {
    toast.warning(t('integration.historyMissing'))
    void run.loadHistory()
    return
  }
  if (outcome.status === 'applied') viewMode.value = 'result'
}

/** 面板按筛选结果导出报告（HTML / JUnit XML）。 */
async function onHistoryPanelExport(payload: { format: 'html' | 'junit_xml'; runIds: string[] }): Promise<void> {
  if (!payload.runIds.length || !scenario.value) return
  try {
    const { content, suggestedName } = await api.exportScenarioReport({
      scenarioId: props.scenarioId,
      scenarioName: scenario.value.name,
      runIds: payload.runIds,
      format: payload.format,
    })
    await reportWriteHook(suggestedName, content)
    toast.success(t('integration.reportExported'), { message: suggestedName })
  } catch (err) {
    const raw = errorText(err)
    if (raw === 'cancelled') return
    toast.error(t('integration.reportExportFail'), { message: raw })
  }
}

/** 导出执行结果（Markdown / CSV / JSON；目录选择 + 写文件）。 */
async function exportRunReport(payload: {
  format: 'md' | 'csv' | 'json'
  content: string
}): Promise<void> {
  try {
    const dir = await openDialog({ directory: true, title: t('integration.resultExport') })
    if (!dir || Array.isArray(dir)) return
    const base = (name.value.trim() || t('integration.newName')).replace(/[\\/:*?"<>|\s]+/g, '_') || 'run'
    const path = await api.joinPath(dir, `${base}-report.${payload.format}`)
    await api.writeTextFile(path, payload.content)
    toast.success(t('integration.resultExported'), { message: path })
  } catch (err) {
    toast.error(t('integration.exportFail'), {
      message: errorText(err),
    })
  }
}

// ---------- 历史 / 比较 / 运行菜单 ----------
const compareOpen = ref(false)

/** Dock 历史菜单入口：上下文标记为 history，选中项走 run.onHistorySelect。 */
function onHistoryMenu(e: MouseEvent): void {
  menuContext.value = 'history'
  run.openHistoryMenu(e)
}

/** 步骤卡行内菜单：从此步执行 / 仅执行此步。 */
function openStepMenu(e: MouseEvent, s: EditorStep): void {
  menuContext.value = 'step'
  const idx = steps.value.indexOf(s)
  const items: MenuItem[] = [
    { key: 'run-from', label: t('integration.runFromStep'), icon: 'play' as const },
    { key: 'run-only', label: t('integration.runSingleStep'), icon: 'send' as const },
    { key: 'dup', label: t('integration.stepDuplicate'), icon: 'copy' as const },
  ]
  if (run.stepTone(idx)) {
    items.push({
      key: 'view-result',
      label: t('integration.stepViewResult'),
      icon: 'list' as const,
    })
  }
  // 引用式步骤可转内联（复制接口当前配置为步骤私有请求）。
  if (s.kind === 'ref' && endpointOf(s)) {
    items.push({ key: 'to-inline', label: t('integration.toInline'), icon: 'pencil' as const })
  }
  items.push({ key: 'del', label: t('integration.stepDelete'), icon: 'trash' as const, danger: true })
  menuRef.value?.openAt(e.currentTarget as HTMLElement, items)
  pendingMenuStep.value = { step: s, idx }
}

const pendingMenuStep = ref<{ step: EditorStep; idx: number } | null>(null)
/** 当前打开的菜单：'step' 行内 / 'add-endpoint' 引用接口 / 'add-step' 添加步骤 / 'history' 运行历史 / 'more' 顶栏更多。 */
const menuContext = ref<'step' | 'add-endpoint' | 'add-step' | 'history' | 'more'>('step')

function onMenuSelect(item: MenuItem): void {
  if (menuContext.value === 'more') {
    if (item.key === 'panel-history') historyPanelOpen.value = true
    else if (item.key === 'compare') compareOpen.value = true
    else if (item.key === 'export-script') exportScript()
    else if (item.key === 'fullscreen') toggleEditorFullscreen()
    else if (item.key === 'delete-scenario') deleteCurrentConfirmOpen.value = true
    return
  }
  if (menuContext.value === 'add-step') {
    if (item.key === 'request') addInlineStep()
    else if (item.key === 'endpoint') openEndpointMenuFromMenu()
    else if (item.key === 'condition') addInlineStep({ condition: { source: 'var', name: '', op: 'exists', value: null } })
    else if (item.key === 'loop') addInlineStep({ loop: { mode: 'count', count: 3 } })
    else if (item.key === 'wait') addInlineStep({ waitMs: 1000 })
    else if (item.key === 'script-view') switchView('script')
    return
  }
  if (menuContext.value === 'history') {
    // 运行历史项（key = runId）：回读详情并进入结果视图。
    void onHistorySelect(item)
    return
  }
  if (menuContext.value === 'add-endpoint') {
    const ep = workspace.endpoints.find((e) => e.id === item.key)
    if (ep) addRefStep(ep)
    return
  }
  const target = pendingMenuStep.value
  pendingMenuStep.value = null
  if (!target) return
  if (item.key === 'dup') duplicateStep(target.step)
  else if (item.key === 'to-inline') convertToInline(target.step)
  else if (item.key === 'del') removeStep(target.step)
  else if (item.key === 'run-from') requestRunFrom(target.idx, false)
  else if (item.key === 'run-only') requestRunFrom(target.idx, true)
  else if (item.key === 'view-result') openStepResult(target.idx)
}

// ---------- 定位 ----------
/** 引用式步骤跳调试器：进入工作区并聚焦该接口（focus query 复用首页定位链路）。 */
function gotoEndpoint(s: EditorStep): void {
  if (!s.endpointId) return
  void router.push({ path: '/workspace', query: { focus: s.endpointId } })
}

function locateStep(pos: number): void {
  viewMode.value = 'manual'
  const s = steps.value[pos]
  if (s) {
    selectStep(s)
    void nextTick(() => scrollStepIntoView(s.key))
  }
}

/** 连线上的变量 chip 点击 → 定位到定义该变量的步骤卡（scenarioFlow.definedBy）。 */
function locateVarSource(varName: string): void {
  const at = flowGraph.value.definedBy.get(varName)
  if (at !== undefined && at >= 0) locateStep(at)
}

// ---------- 右栏详情宽度（拖拽 + 记忆，SplitPanes widthOn=second） ----------
const DETAIL_WIDTH_KEY = 'miyo.wf-detail-width'
const DETAIL_WIDTH_DEFAULT = 420
const DETAIL_WIDTH_MIN = 320
const DETAIL_WIDTH_MAX = 900

function readDetailWidth(): number {
  try {
    const raw = localStorage.getItem(DETAIL_WIDTH_KEY)
    const n = raw ? Number(raw) : NaN
    if (!Number.isFinite(n)) return DETAIL_WIDTH_DEFAULT
    return Math.min(Math.max(Math.round(n), DETAIL_WIDTH_MIN), DETAIL_WIDTH_MAX)
  } catch {
    return DETAIL_WIDTH_DEFAULT
  }
}
const detailWidth = ref(readDetailWidth())
watch(detailWidth, (w) => {
  try {
    localStorage.setItem(DETAIL_WIDTH_KEY, String(Math.round(w)))
  } catch {
    /* 隐私模式等存储不可用：仅本次会话内生效 */
  }
})
/** 详情栏上限随窗口收缩（1366px 小窗不给拖到挤压流程列表）。 */
const detailMaxWidth = ref(DETAIL_WIDTH_MAX)
function syncDetailMax(): void {
  detailMaxWidth.value = Math.max(DETAIL_WIDTH_MIN + 80, Math.round(window.innerWidth * 0.6))
}

// ---------- 运行跟随：在途步骤自动滚入视口，用户手动滚动即暂停 ----------
const followRun = ref(true)
/** 最小在途位次（并行批内多步在途时跟随最先进入的）。 */
const firstInFlightPos = computed(() => {
  let min = -1
  for (const k of run.inFlight.value.keys()) {
    if (min === -1 || k < min) min = k
  }
  return min
})
watch(firstInFlightPos, (pos) => {
  if (!run.running.value || !followRun.value || pos < 0 || viewMode.value !== 'manual') return
  const stepIdx = run.runStepIndexes.value[pos]
  const s = steps.value[stepIdx]
  if (!s) return
  void nextTick(() => scrollStepIntoView(s.key))
})
/** 新一轮运行开始时恢复跟随；用户滚轮滚动（运行中）暂停到本轮结束。 */
watch(
  () => run.running.value,
  (now, was) => {
    if (now && !was) followRun.value = true
  },
)

// ---------- 在途步骤耗时（本地秒级计时；进度事件不带开始时刻） ----------
const flightStart = ref<Map<number, number>>(new Map())
watch(run.inFlight, (m) => {
  const now = Date.now()
  const next = new Map<number, number>()
  for (const k of m.keys()) next.set(k, flightStart.value.get(k) ?? now)
  flightStart.value = next
})
const elapsedTick = ref(0)
let elapsedTimer: number | null = null
watch(
  () => run.running.value,
  (r) => {
    if (r && elapsedTimer == null) {
      elapsedTimer = window.setInterval(() => {
        elapsedTick.value++
      }, 1000)
    } else if (!r && elapsedTimer != null) {
      window.clearInterval(elapsedTimer)
      elapsedTimer = null
    }
  },
)
/** 在途步骤已用时间文案（mm:ss / Ns）；读 elapsedTick 触发每秒重算。 */
function flightElapsed(pos: number): string {
  void elapsedTick.value
  const start = flightStart.value.get(pos)
  if (start === undefined) return ''
  const sec = Math.max(0, Math.floor((Date.now() - start) / 1000))
  if (sec < 60) return `${sec}s`
  return `${Math.floor(sec / 60)}:${String(sec % 60).padStart(2, '0')}`
}

/** 结果面板运行位次 → 步骤名 / 方法（ScenarioRunReport 占位回调）。 */
function runStepName(pos: number): string {
  const s = steps.value[run.runStepIndexes.value[pos]]
  return s ? stepTitle(s) : ''
}
function runStepMethod(pos: number): string {
  const s = steps.value[run.runStepIndexes.value[pos]]
  return s ? stepMethod(s) : 'GET'
}

// ---------- 编辑器全屏（CSS 覆盖视口；Esc 经 escStack 退出） ----------
const { fullscreen: editorFullscreen, toggle: toggleEditorFullscreen } = useOverlayFullscreen()

// ---------- 左栏折叠（折叠后详情占满全宽；宽度记忆到 localStorage） ----------
const FLOW_COLLAPSED_KEY = 'miyo.wf-flow-collapsed'
const flowCollapsed = ref(((): boolean => {
  try {
    return localStorage.getItem(FLOW_COLLAPSED_KEY) === '1'
  } catch {
    return false
  }
})())
watch(flowCollapsed, (v) => {
  try {
    localStorage.setItem(FLOW_COLLAPSED_KEY, v ? '1' : '0')
  } catch {
    /* 存储不可用：仅本次会话生效 */
  }
})

// ---------- 场景概览（未选中步骤时右栏展示） ----------
const overviewStats = computed(() => {
  const enabled = steps.value.filter((s) => s.enabled).length
  return {
    total: steps.value.length,
    enabled,
    condition: steps.value.filter((s) => s.condition).length,
    loop: steps.value.filter((s) => s.loop).length,
    extract: steps.value.reduce((acc, s) => acc + s.extract.length, 0),
    assert: steps.value.reduce((acc, s) => acc + s.assertions.length, 0),
    datasets: scenario.value?.data_sets?.length ?? 0,
    setup: scenario.value?.setup?.length ?? 0,
    teardown: scenario.value?.teardown?.length ?? 0,
  }
})
const overviewCreatedAt = computed(() =>
  scenario.value?.created_at ? formatDateTime(scenario.value.created_at) : '',
)
const overviewUpdatedAt = computed(() =>
  scenario.value?.updated_at ? formatDateTime(scenario.value.updated_at) : '',
)

</script>

<template>
  <div class="wf-root" :class="{ fullscreen: editorFullscreen }">
    <Menu ref="menuRef" @select="onMenuSelect" />
    <Modal
      v-model:open="confirmRunOpen"
      :title="t('integration.sideEffectConfirmTitle')"
      width="440px"
    >
      <p class="wf-confirm-body">
        {{ t('integration.sideEffectConfirmBody', { n: writeStepTitles.length, methods: writeStepTitles.join('、') }) }}
      </p>
      <p v-if="envProdLike" class="wf-confirm-warn">
        <Icon name="alert-triangle" :size="13" /> {{ t('integration.sideEffectEnvWarning') }}
      </p>
      <template #footer>
        <button class="miyo-btn miyo-btn-sm" type="button" @click="confirmRunOpen = false">
          {{ t('common.cancel') }}
        </button>
        <button class="miyo-btn miyo-btn-sm miyo-btn-primary" type="button" @click="confirmRun">
          <Icon name="play" :size="12" /> {{ t('integration.run') }}
        </button>
      </template>
    </Modal>

    <!-- 返回列表确认：有未保存修改时拦截顶栏 / 编辑器的返回。
         保存并返回 = 先落库，成功才走返回；失败弹窗保留（不得静默丢失改动） -->
    <Modal
      v-model:open="confirmBackOpen"
      :title="t('integration.backDirtyTitle')"
      width="420px"
    >
      <p class="wf-confirm-body">
        {{ t('integration.backDirtyBody') }}
      </p>
      <template #footer>
        <button class="miyo-btn miyo-btn-sm" type="button" @click="confirmBackOpen = false">
          {{ t('integration.backDirtyStay') }}
        </button>
        <button
          class="miyo-btn miyo-btn-sm miyo-btn-danger-solid"
          type="button"
          :disabled="saving"
          @click="discardAndBack"
        >
          {{ t('integration.backDirtyDiscard') }}
        </button>
        <button
          class="miyo-btn miyo-btn-sm miyo-btn-primary"
          type="button"
          :disabled="saving"
          @click="saveAndBack"
        >
          <Icon name="save" :size="12" /> {{ t('integration.backDirtySave') }}
        </button>
      </template>
    </Modal>

    <Modal
      v-model:open="deleteCurrentConfirmOpen"
      :title="t('scenario.delete')"
      width="400px"
    >
      <p class="wf-confirm-body">
        {{ t('integration.confirmDelete', { name: name.trim() || t('integration.newName') }) }}
      </p>
      <template #footer>
        <button class="miyo-btn miyo-btn-sm" type="button" @click="deleteCurrentConfirmOpen = false">
          {{ t('common.cancel') }}
        </button>
        <button
          class="miyo-btn miyo-btn-sm miyo-btn-danger-solid"
          type="button"
          @click="confirmDeleteCurrentScenario"
        >
          {{ t('common.delete') }}
        </button>
      </template>
    </Modal>

    <RunCompareModal v-model:open="compareOpen" :scenario-id="props.scenarioId" />

    <!-- 执行历史面板：筛选（状态×环境×时间）/ 打开详情 / 删除 / 按筛选导出 -->
    <RunHistoryPanel
      v-model:open="historyPanelOpen"
      :scenario-id="props.scenarioId"
      :scenario-name="name.trim() || t('integration.newName')"
      @open-run="onHistoryPanelOpenRun"
      @compare="compareOpen = true"
      @export="onHistoryPanelExport"
    />

    <!-- 单步 / 从步骤执行：无运行时快照时手填前置变量，绝不隐式传空变量 -->
    <Modal
      v-model:open="varsFillOpen"
      :title="t('integration.varsFillTitle')"
      width="460px"
    >
      <p class="wf-confirm-body">{{ t('integration.varsFillBody') }}</p>
      <div class="wf-varsfill">
        <div v-for="(v, k) in varsFillMissing" :key="v" class="wf-varsfill-row">
          <span class="wf-varsfill-name" :title="v">{{ v }}</span>
          <input
            v-model="varsFillValues[v]"
            class="miyo-input wf-varsfill-input"
            type="text"
            spellcheck="false"
            :placeholder="t('integration.varsFillPh')"
          >
          <IconButton
            v-if="!varsFillRequired.includes(v)"
            name="x"
            :size="12"
            :title="t('common.delete')"
            @click="delete varsFillValues[v]; k"
          />
        </div>
        <div class="wf-varsfill-row">
          <input
            v-model="varsFillNewName"
            class="miyo-input wf-varsfill-input"
            type="text"
            spellcheck="false"
            :placeholder="t('integration.varsFillNamePh')"
          >
          <button class="miyo-btn miyo-btn-sm" type="button" :disabled="!varsFillNewName.trim()" @click="addVarsFillRow">
            <Icon name="plus" :size="12" /> {{ t('integration.varsFillAdd') }}
          </button>
        </div>
      </div>
      <template #footer>
        <button class="miyo-btn miyo-btn-sm" type="button" @click="varsFillOpen = false">
          {{ t('common.cancel') }}
        </button>
        <button
          class="miyo-btn miyo-btn-sm miyo-btn-primary"
          type="button"
          :disabled="!varsFillReady"
          @click="confirmVarsFill"
        >
          <Icon name="play" :size="12" /> {{ t('integration.run') }}
        </button>
      </template>
    </Modal>

    <!-- ===== 第一层：全局导航栏 ===== -->
    <ScenarioWorkbenchHeader
      :name="name"
      :back-label="effectiveBackLabel"
      :crumbs="navCrumbs"
      :tab="viewMode"
      :tabs="workbenchTabs"
      :dirty="dirty"
      :saving="saving"
      :save-error="saveError"
      :running="run.running.value"
      @update:name="onNameUpdate"
      @update:tab="switchView"
      @back="onNavBack"
      @save="save"
      @run="onRunClick"
      @more="openMoreMenu"
    />

    <!-- 运行进度条：只在运行中显示，避免常驻占位造成布局跳动 -->
    <div v-if="run.running.value" class="wf-progress">
      <div class="wf-progress-bar" :style="{ width: `${Math.max(2, run.progressPercent.value)}%` }"></div>
      <span class="wf-progress-text">{{ run.progress.value }} / {{ run.progressPercent.value }}%</span>
    </div>

    <!-- ===== 第三层：执行结果（独立页签；数据为落库快照） ===== -->
    <div v-if="viewMode === 'result'" class="wf-result-wrap">
      <RunResultView
        v-if="run.runResult.value"
        :scenario-name="name.trim() || t('integration.newName')"
        :run-id="run.runId.value"
        :running="run.running.value"
        :started-at="run.currentRunStartedAt.value"
        :finished-at="run.currentRunAt.value"
        :result="run.runResult.value"
        :var-chain="varChain"
        :focus-step-index="resultFocusStep"
        @back="viewMode = 'manual'"
        @rerun="onRunClick"
        @export="exportRunReport"
      />
      <div v-else class="wf-result-empty">
        <Icon name="list" :size="22" />
        <p class="wf-result-empty-title">{{ t('integration.resultEmpty') }}</p>
        <p class="wf-result-empty-hint">{{ t('integration.resultEmptyHint') }}</p>
        <button class="miyo-btn miyo-btn-sm miyo-btn-primary" type="button" @click="onRunClick">
          <Icon name="play" :size="12" /> {{ t('integration.run') }}
        </button>
      </div>
    </div>

    <!-- ===== 脚本视图 ===== -->
    <WorkflowScriptEditor
      v-if="viewMode === 'script'"
      v-model:draft="scriptDraft"
      @regenerate="regenerateScript"
      @apply="onApplyScript"
      @copy="copyScript"
      @export="exportScript"
    />

    <!-- ===== 编排视图 ===== -->
    <div
      v-else-if="viewMode === 'manual'"
      class="wf-main"
      @input.capture="onDraftFieldEvent"
      @change.capture="onDraftFieldEvent"
    >
      <!-- 左流程 / 右详情可拖分栏：详情宽度记忆到 miyo.wf-detail-width；
           左栏折叠时隐藏流程区，详情占满全宽（flow-collapsed CSS 覆盖内联宽度） -->
      <SplitPanes
        v-model:width="detailWidth"
        class="wf-split"
        :class="{ 'flow-collapsed': flowCollapsed }"
        width-on="second"
        :min="320"
        :max="detailMaxWidth"
        :second-hidden="inspectorCollapsed"
        @reset="detailWidth = 420"
      >
        <template #first>
      <section class="wf-flow">
        <div class="wf-flow-head">
          <span class="wf-flow-title">{{ t('integration.flowStepsTitle') }}</span>
          <span class="wf-flow-count">{{ t('integration.libSteps', { n: steps.length }) }}</span>
          <div class="wf-flow-spacer"></div>
          <CustomSelect
            class="wf-strategy"
            :model-value="String(run.execStrategy.value)"
            :options="run.STRATEGY_OPTIONS.value"
            size="sm"
            :pop-min-width="150"
            @update:model-value="(v) => (run.execStrategy.value = String(v ?? 'stop'))"
          />
          <button
            class="miyo-btn miyo-btn-sm wf-batch-btn"
            :class="{ active: batchMode || checkedSteps.size > 0 }"
            type="button"
            :disabled="!steps.length"
            :title="t('integration.batchManage')"
            @click="toggleBatchMode"
          >
            <Icon name="check" :size="12" /> {{ t('integration.batchManage') }}
          </button>
          <button
            class="miyo-btn miyo-btn-sm"
            type="button"
            data-add-step-btn
            @click="openAddStepMenu($event)"
          >
            <Icon name="plus" :size="12" /> {{ t('integration.addStep') }}
          </button>
          <span class="wf-head-sep" aria-hidden="true"></span>
          <IconButton
            name="list"
            :size="13"
            :title="t('integration.overviewBtn')"
            @click="selectStep(null)"
          />
          <IconButton
            name="panel-left-close"
            :size="13"
            :title="inspectorCollapsed ? t('integration.inspectorExpand') : t('integration.inspectorCollapse')"
            @click="toggleInspector"
          />
          <IconButton
            name="minimize-2"
            :size="13"
            :title="t('integration.flowCollapse')"
            @click="flowCollapsed = true"
          />
        </div>

        <!-- 批量操作条：开启批量选择或勾选步骤后出现（全选 / 启用 / 禁用 / 复制 / 删除） -->
        <div v-if="batchMode || checkedSteps.size" class="wf-batchbar">
          <span class="wf-batchbar-count">{{ t('integration.batchSelected', { n: checkedSteps.size }) }}</span>
          <button class="miyo-btn miyo-btn-sm" type="button" @click="toggleCheckAll">
            {{ allStepsChecked ? t('integration.batchClear') : t('integration.batchSelectAll') }}
          </button>
          <button class="miyo-btn miyo-btn-sm" type="button" :disabled="!checkedSteps.size" @click="batchSetEnabled(true)">
            {{ t('integration.batchEnable') }}
          </button>
          <button class="miyo-btn miyo-btn-sm" type="button" :disabled="!checkedSteps.size" @click="batchSetEnabled(false)">
            {{ t('integration.batchDisable') }}
          </button>
          <button class="miyo-btn miyo-btn-sm" type="button" :disabled="!checkedSteps.size" @click="batchDuplicateSteps">
            {{ t('integration.batchDuplicate') }}
          </button>
          <button class="miyo-btn miyo-btn-sm" type="button" :disabled="!checkedSteps.size" @click="batchRemoveSteps">
            {{ t('integration.batchDelete') }}
          </button>
          <button class="miyo-btn miyo-btn-sm miyo-btn-ghost" type="button" @click="clearCheckedSteps">
            {{ t('common.cancel') }}
          </button>
        </div>

        <!-- 运行前校验：默认只显示阻断 / 警告计数，点击展开明细 -->
        <ScenarioPreflight
          :issues="issues"
          :error-count="errorCount"
          :warn-count="warnCount"
          :ignored="ignoredWarnings"
          :open="validateOpen"
          @update:open="validateOpen = $event"
          @locate="gotoIssue"
          @ignore="ignoreWarning"
          @force-run="forceRun"
        />

        <div ref="stepsViewport" class="wf-steps" @scroll.passive="onStepsScroll">
          <!-- 开始节点 -->
          <div class="wf-flow-node wf-node-start">
            <span class="wf-node-dot"></span>
            <span class="wf-node-label">{{ t('integration.startNode') }}</span>
            <span class="wf-node-line"></span>
          </div>

          <div ref="stepsEl" class="wf-steps-canvas" :style="{ height: `${stepLayout.total}px` }">
          <div
            v-for="(s, i) in steps"
            :key="s.key"
            class="wf-step-wrap"
            :data-step-key="s.key"
            :data-rendered="visibleStepKeys.has(s.key) ? '1' : undefined"
            :style="{ transform: `translateY(${stepLayout.tops[i] ?? 0}px)` }"
          >
            <template v-if="visibleStepKeys.has(s.key)">
            <!-- 步骤间连线：挂上从前序步骤流转过来的变量名 -->
            <div
              v-if="edgeInto.get(i)"
              class="wf-edge"
              :class="{
                muted: !s.enabled || edgeInto.get(i)!.muted,
                dash: edgeInto.get(i)!.parallel,
                loop: !!(s.loop || edgeInto.get(i)!.vars.length),
              }"
            >
              <span class="wf-edge-line"></span>
              <span v-if="edgeInto.get(i)!.vars.length" class="wf-edge-chips">
                <button
                  v-for="v in edgeVarsLabel(edgeInto.get(i)!).shown"
                  :key="v"
                  type="button"
                  class="wf-edge-chip"
                  :title="t('integration.flowVarsLocateTitle', { name: v })"
                  @click="locateVarSource(v)"
                >{{ v }}</button>
                <span v-if="edgeVarsLabel(edgeInto.get(i)!).more" class="wf-edge-chip more">
                  +{{ edgeVarsLabel(edgeInto.get(i)!).more }}
                </span>
              </span>
              <span
                v-else-if="edgeInto.get(i)!.externalVars.length"
                class="wf-edge-chip ext"
                :title="t('integration.flowExternalTitle', { names: edgeInto.get(i)!.externalVars.join(', ') })"
              >{{ t('integration.flowExternal', { n: edgeInto.get(i)!.externalVars.length }) }}</span>
              <span v-if="s.loop" class="wf-edge-loop" :title="loopBadgeTitle(s.loop)">
                {{ t('integration.flowLoop', { n: loopBadgeCount(s.loop) }) }}
              </span>
            </div>

            <ScenarioStepCard
              :index="i"
              :method="stepMethod(s)"
              :title="stepTitle(s)"
              :path="stepPath(s)"
              :tone="run.stepTone(i)"
              :tone-text="run.stepTone(i) ? t(run.STEP_TONE_TEXT[run.stepTone(i) as NonNullable<ReturnType<typeof run.stepTone>>]) : ''"
              :duration="run.stepResult(i)?.duration_ms ?? null"
              :http-status="run.stepResult(i)?.status ?? null"
              :write="isWriteStep(s)"
              :enabled="s.enabled"
              :selected="selectedKey === s.key"
              :checked="checkedSteps.has(s.key)"
              :selectable="batchMode || checkedSteps.size > 0"
              :has-error="stepIssues(i).some((x) => x.severity === 'error')"
              :issue-count="stepIssues(i).length"
              :collapsed="collapsedSteps.has(s.key)"
              :elapsed="run.stepTone(i) === 'run' ? flightElapsed(run.runStepIndexes.value.indexOf(i)) : ''"
              :loop-label="s.loop ? t('integration.loopBadge', { n: loopBadgeCount(s.loop) }) : ''"
              :condition-on="!!s.condition"
              :parallel="s.parallel"
              :wait-ms="s.waitMs"
              :extract-count="s.extract.length"
              :assert-count="s.assertions.length"
              :can-view-result="run.stepTone(i) !== null"
              @select="selectStep(s)"
              @toggle-enabled="toggleStepEnabled(s)"
              @duplicate="duplicateStep(s)"
              @menu="openStepMenu($event, s)"
              @remove="removeStep(s)"
              @toggle-collapse="toggleStepCollapsed(s.key)"
              @toggle-check="(checked: boolean) => toggleStepChecked(s.key, checked)"
              @view-result="openStepResult(i)"
            />
            </template>
          </div>
          </div>

          <!-- 结束节点（与开始节点同轴左对齐，流程阅读线连贯） -->
          <div class="wf-flow-node wf-node-end">
            <span class="wf-node-dot"></span>
            <span class="wf-node-label">{{ t('integration.endNode') }}</span>
            <span class="wf-node-line"></span>
          </div>

          <div v-if="!steps.length" class="wf-steps-empty">
            <Icon name="beaker" :size="20" />
            <p>{{ t('integration.libEmptyDesc') }}</p>
            <button class="miyo-btn miyo-btn-sm" type="button" @click="addInlineStep()">
              <Icon name="plus" :size="12" /> {{ t('integration.addInline') }}
            </button>
          </div>
        </div>

        <!-- 运行结果 Dock（复用） -->
        <ScenarioRunReport
          v-model:open="run.reportOpen.value"
          :running="run.running.value"
          :progress="run.progress.value"
          :progress-percent="run.progressPercent.value"
          :run-result="run.runResult.value"
          :run-is-history="run.runIsHistory.value"
          :current-run-at="run.currentRunAt.value"
          :live-rows="run.liveRows.value"
          :live-pending="run.livePending.value"
          :resp-open-rows="run.respOpenRows.value"
          :run-summary="run.runSummary.value"
          :final-state="run.finalState.value"
          :rerun-available="run.rerunAvailable.value"
          :has-history="run.runHistory.value.length > 0"
          :rerun-history-available="run.rerunHistoryAvailable.value"
          :step-name="runStepName"
          :step-method="runStepMethod"
          :full-body-loader="run.fullBodyLoader"
          @locate="locateStep"
          @rerun="run.rerunFailed"
          @rerun-history="run.rerunFromHistory"
          @history="onHistoryMenu"
          @toggle-row="run.toggleRespRow"
        />
      </section>
        </template>
        <template #second>
      <!-- ===== 右栏：步骤详情 / 场景概览 ===== -->
      <aside class="wf-detail" :class="{ overview: !selectedStep }">
        <template v-if="selectedStep">
          <div class="wf-detail-head">
            <IconButton
              v-if="flowCollapsed"
              name="maximize-2"
              :size="13"
              :title="t('integration.flowExpand')"
              @click="flowCollapsed = false"
            />
            <input
              v-model="selectedStep.name"
              class="miyo-input wf-detail-name"
              type="text"
              :placeholder="(selectedStep.kind === 'ref' ? endpointOf(selectedStep)?.name : '') || t('integration.stepUntitled', { n: steps.indexOf(selectedStep) + 1 })"
              spellcheck="false"
            />
            <span class="wf-detail-kind">{{ selectedStep.kind === 'inline' ? t('integration.stepKindInline') : t('integration.stepKindRef') }}</span>
            <IconButton name="x" :size="13" :title="t('common.close')" @click="selectStep(null)" />
          </div>
          <Tabs v-model="detailTab" :tabs="detailTabs" size="sm" />
          <div class="wf-detail-body">
            <!-- 覆盖策略三态（仅引用式步骤）：数据上只体现为 overrides 内容，无新增字段 -->
            <div v-if="selectedStep.kind === 'ref'" class="wf-policy">
              <span class="wf-policy-label">{{ t('integration.policyLabel') }}</span>
              <CustomSelect
                class="wf-policy-select"
                :model-value="stepPolicy(selectedStep)"
                :options="POLICY_OPTIONS"
                size="sm"
                :pop-min-width="150"
                @update:model-value="(v) => onPolicyChange(selectedStep!, String(v ?? 'merge'))"
              />
              <span class="wf-policy-hint">{{ t(`integration.policyHint.${stepPolicy(selectedStep)}`) }}</span>
            </div>
            <StepRequestEditor
              v-show="detailTab === 'request'"
              :key="selectedStep.key"
              :kind="selectedStep.kind"
              :inline="selectedStep.kind === 'inline' ? selectedStep.inline : null"
              :endpoint="selectedEndpoint"
              :step-key="selectedStep.key"
              :overrides="selectedStep.kind === 'ref' ? ensureOverrides(selectedStep) : null"
              @goto-endpoint="gotoEndpoint(selectedStep)"
              @edit="touchDraft"
            />
            <WorkflowStepControl
              v-show="detailTab === 'control'"
              :key="selectedStep.key"
              :step="selectedStep"
              @edit="touchDraft"
            />
            <ExtractList
              v-show="detailTab === 'extract'"
              :rules="selExtract"
              @update:rules="onExtractRules"
            />
            <AssertionList
              v-show="detailTab === 'assert'"
              :rules="selAssertions"
              @update:rules="onAssertionRules"
            />
            <ScenarioVarsPanel
              v-show="detailTab === 'vars'"
              :chain="varChain"
              :runtime-vars="run.runResult.value?.variables ?? null"
              :highlight="varFocus"
              @locate="locateStep"
            />

            <!-- 生命周期 + 数据集（数据驱动）：setup/teardown JSON 编辑 +
                 数据集结构化编辑（名称 / 源类型 / 行表格），保存走既有链路 -->
            <WorkflowLifecycleEditor
              v-if="detailTab === 'lifecycle'"
              :scenario="scenario"
              @edit="touchDraft"
            />
          </div>
        </template>
        <!-- 未选中步骤：场景概览（结构化指标 / 变量链路速览 / 描述编辑 / 时间戳） -->
        <div v-else class="wf-overview">
          <div class="wf-overview-head">
            <IconButton
              v-if="flowCollapsed"
              name="maximize-2"
              :size="13"
              :title="t('integration.flowExpand')"
              @click="flowCollapsed = false"
            />
            <span class="wf-overview-title">{{ t('integration.overviewTitle') }}</span>
          </div>

          <div class="wf-overview-metrics">
            <div class="wf-ov-metric">
              <span class="wf-ov-metric-val num">{{ overviewStats.total }}</span>
              <span class="wf-ov-metric-lbl">{{ t('integration.ovMetricSteps') }}</span>
            </div>
            <div class="wf-ov-metric ok">
              <span class="wf-ov-metric-val num">{{ overviewStats.enabled }}</span>
              <span class="wf-ov-metric-lbl">{{ t('integration.ovMetricEnabled') }}</span>
            </div>
            <div class="wf-ov-metric">
              <span class="wf-ov-metric-val num">{{ overviewStats.assert }}</span>
              <span class="wf-ov-metric-lbl">{{ t('integration.ovMetricAsserts') }}</span>
            </div>
          </div>

          <div
            v-if="overviewStats.condition || overviewStats.loop || overviewStats.extract || overviewStats.datasets || overviewStats.setup || overviewStats.teardown"
            class="wf-overview-stats"
          >
            <span v-if="overviewStats.condition" class="wf-ov-chip">{{ t('integration.ovCondition', { n: overviewStats.condition }) }}</span>
            <span v-if="overviewStats.loop" class="wf-ov-chip">{{ t('integration.ovLoop', { n: overviewStats.loop }) }}</span>
            <span v-if="overviewStats.extract" class="wf-ov-chip">{{ t('scenario.stepExtractBadge', { n: overviewStats.extract }) }}</span>
            <span v-if="overviewStats.datasets" class="wf-ov-chip">{{ t('integration.ovDatasets', { n: overviewStats.datasets }) }}</span>
            <span v-if="overviewStats.setup" class="wf-ov-chip">{{ t('integration.ovSetup', { n: overviewStats.setup }) }}</span>
            <span v-if="overviewStats.teardown" class="wf-ov-chip">{{ t('integration.ovTeardown', { n: overviewStats.teardown }) }}</span>
          </div>

          <div v-if="varChain.length" class="wf-overview-vars">
            <span class="wf-overview-label">{{ t('scenario.varsTitle') }} ({{ varChain.length }})</span>
            <div class="wf-overview-var-list">
              <button
                v-for="item in varChain"
                :key="item.name"
                type="button"
                class="wf-ov-var"
                :class="{ missing: item.missing, ext: item.external }"
                :title="item.sources.length ? `${item.name} ← ${item.sources[0]!.stepName}` : item.name"
                @click="item.sources.length ? locateVarSource(item.name) : undefined"
              >
                <span class="wf-ov-var-name">{{ item.name }}</span>
                <span v-if="item.sources.length" class="wf-ov-var-src">← {{ item.sources[0]!.stepName }}</span>
                <span v-else-if="item.missing" class="wf-ov-var-src">{{ t('scenario.varUndefinedBadge') }}</span>
                <span v-else-if="item.external" class="wf-ov-var-src">{{ t('scenario.varsFilterExternal') }}</span>
              </button>
            </div>
          </div>

          <div class="wf-overview-desc">
            <span class="wf-overview-label">{{ t('integration.ovDescLabel') }}</span>
            <textarea
              v-model="description"
              class="miyo-input wf-overview-textarea"
              rows="3"
              spellcheck="false"
              :placeholder="t('integration.ovDescPh')"
            ></textarea>
          </div>

          <p class="wf-overview-hint">{{ t('integration.ovHint') }}</p>

          <div v-if="overviewCreatedAt" class="wf-overview-times">
            <span>{{ t('integration.ovCreatedAt', { time: overviewCreatedAt }) }}</span>
            <span v-if="overviewUpdatedAt">{{ t('integration.ovUpdatedAt', { time: overviewUpdatedAt }) }}</span>
          </div>
        </div>
      </aside>
        </template>
      </SplitPanes>
    </div>
  </div>
</template>

<style scoped>
.wf-root {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  background: var(--bg-app);
  color: var(--text-1);
}

/* 编辑器全屏：全出血覆盖视口（Esc 经 escStack 退出；见 useOverlayFullscreen）；
 * macOS 交通灯预留见 style.css 全局规则 */
.wf-root.fullscreen {
  position: fixed;
  inset: 0;
  z-index: var(--z-overlay);
  border: none;
  border-radius: 0;
  box-shadow: none;
}

.wf-strategy {
  width: 130px;
}

/* ---- 脚本视图 ---- */






/* ---- 编排视图 ---- */
.wf-main {
  flex: 1;
  min-height: 0;
  display: flex;
  padding: 10px 12px;
}

/* 左流程 / 右详情分栏容器（SplitPanes 分割线取代旧 gap:12px） */
.wf-split {
  flex: 1;
  min-width: 0;
}

/* 左栏折叠：隐藏流程区与分割线，详情占满全宽
  （!important 压过 SplitPanes 的内联定宽样式） */
.wf-split.flow-collapsed :deep(.sp-first) {
  display: none;
}

.wf-split.flow-collapsed :deep(.sp-divider) {
  display: none;
}

.wf-split.flow-collapsed :deep(.sp-second) {
  flex: 1 1 auto !important;
  width: auto !important;
}

.wf-flow {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--bg-panel);
  padding: 10px 12px;
}

.wf-flow-head {
  display: flex;
  align-items: center;
  gap: 8px;
  padding-bottom: 8px;
  border-bottom: 1px solid var(--border);
}

.wf-head-sep {
  flex: none;
  width: 1px;
  height: 16px;
  background: var(--border);
}

.wf-flow-title {
  font-size: var(--fs-xs);
  font-weight: 600;
  color: var(--text-2);
}

.wf-flow-count {
  font-size: var(--fs-xxs);
  color: var(--text-3);
}

.wf-flow-spacer {
  flex: 1;
}

.wf-steps {
  flex: 1;
  min-height: 120px;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 0;
  padding-right: 2px;
}

/* ---- 工作流连线（步骤间的变量流向可视） ---- */
.wf-steps-canvas {
  position: relative;
  flex: none;
  width: 100%;
}

.wf-step-wrap {
  position: absolute;
  top: 0;
  left: 0;
  right: 0;
  display: flex;
  flex-direction: column;
  padding-bottom: 6px;
}

.wf-step-wrap::before {
  content: '';
  position: absolute;
  left: 6px;
  top: -2px;
  bottom: 0;
  width: 1px;
  background: var(--border);
  pointer-events: none;
}

.wf-edge {
  position: relative;
  z-index: 1;
  display: flex;
  align-items: center;
  gap: 6px;
  min-height: 22px;
  padding: 2px 0 4px 16px;
  min-width: 0;
}

.wf-edge-entry {
  min-height: 20px;
}

.wf-edge-line {
  display: none;
}

/* 虚线段：批内并行 / 入口 */
.wf-edge.dash .wf-edge-line {
  background: repeating-linear-gradient(to bottom, var(--border-strong) 0 3px, transparent 3px 6px);
}

.wf-edge.muted .wf-edge-line {
  opacity: 0.4;
}

.wf-edge-dot {
  flex: none;
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: var(--accent);
  margin-left: 28px;
}

.wf-edge-label {
  font-size: var(--fs-xxs);
  color: var(--text-3);
  letter-spacing: 0.04em;
}

.wf-edge-chips {
  display: flex;
  align-items: center;
  gap: 4px;
  min-width: 0;
  flex-wrap: wrap;
}

.wf-edge-chip {
  flex: none;
  max-width: 120px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  padding: 0 5px;
  border: none;
  border-radius: var(--radius-sm);
  background: var(--accent-tint);
  color: var(--accent);
  font-size: var(--fs-xxs);
  font-family: var(--font-mono);
  line-height: 15px;
  cursor: pointer;
  transition: filter var(--dur) var(--ease);
}
.wf-edge-chip:hover {
  filter: brightness(1.2);
}
.wf-edge-chip.more {
  cursor: default;
}
.wf-edge-chip.more:hover {
  filter: none;
}

.wf-edge-chip.ext {
  background: var(--bg-hover);
  color: var(--text-3);
}

.wf-edge-chip.more {
  background: transparent;
  color: var(--text-3);
}

.wf-edge.muted .wf-edge-chip {
  opacity: 0.5;
}

.wf-edge-loop {
  flex: none;
  padding: 0 5px;
  border-radius: var(--radius-sm);
  border: 1px dashed var(--border-strong);
  color: var(--text-3);
  font-size: var(--fs-xxs);
  line-height: 14px;
}

/* 批次内的并行步骤：左侧色条标出「同批并发」 */
.wf-step.batch {
  box-shadow: inset 2px 0 0 var(--accent);
}

/* 运行失败态：卡片级红左缘 + 危险淡底（区别于校验问题的纯红描边），
   让「哪一步挂了」在长列表里一眼可见 */
.wf-step.failed {
  border-color: var(--danger-border);
  background: var(--danger-tint);
  box-shadow: inset 3px 0 0 var(--danger);
}
.wf-step.failed.selected {
  border-color: var(--danger);
  background: var(--danger-tint);
}

/* 在途步骤实时耗时（秒级跳动，等宽数字防抖动） */
.wf-step-elapsed {
  flex: none;
  font-family: var(--font-mono);
  font-size: var(--fs-2xxs);
  color: var(--accent);
  background: var(--accent-tint);
  border-radius: var(--radius-sm);
  padding: 0 5px;
  line-height: 15px;
}

.wf-step-issue {
  flex: none;
  min-width: 16px;
  height: 16px;
  padding: 0 4px;
  border-radius: var(--radius-md);
  background: var(--bg-hover);
  color: var(--text-3);
  font-size: var(--fs-xxs);
  line-height: 16px;
  text-align: center;
}

.wf-step-issue.err {
  background: var(--danger);
  color: var(--text-on-accent);
}

/* ---- 运行前校验面板 ---- */
.wf-validate {
  flex: none;
  margin: 0 0 6px;
  border-radius: var(--radius-md);
  background: var(--bg-panel);
}

.wf-validate-head {
  display: flex;
  align-items: center;
  gap: 6px;
  width: 100%;
  padding: 5px 8px;
  border: none;
  background: transparent;
  color: var(--text-2);
  font-size: var(--fs-xs);
  cursor: pointer;
  text-align: left;
}

.wf-validate-caret {
  flex: none;
  transition: transform 0.15s ease;
  transform: rotate(90deg);
}

.wf-validate.collapsed .wf-validate-caret {
  transform: rotate(0deg);
}

.wf-validate-title {
  font-weight: 600;
}

.wf-validate-tag {
  padding: 0 5px;
  border-radius: var(--radius-sm);
  font-size: var(--fs-xxs);
  line-height: 16px;
}

.wf-validate-tag.error {
  background: var(--danger);
  color: var(--text-on-accent);
}

.wf-validate-tag.warn {
  background: var(--warning);
  /* warning 实底上的文字走成对 token（深色近黑 / 浅色白字） */
  color: var(--warning-fg);
}

.wf-validate-spacer {
  flex: 1;
}

.wf-validate-hint {
  color: var(--text-3);
  font-size: var(--fs-xxs);
}

.wf-validate-list {
  list-style: none;
  margin: 0;
  padding: 0 0 4px;
  max-height: 180px;
  overflow-y: auto;
}

.wf-validate-item {
  display: flex;
  align-items: baseline;
  gap: 6px;
  padding: 3px 8px;
  font-size: var(--fs-xs);
  color: var(--text-2);
  cursor: pointer;
  border-radius: var(--radius-sm);
}

.wf-validate-item:hover {
  background: var(--bg-hover);
}

.wf-validate-sev {
  flex: none;
  width: 10px;
  text-align: center;
  font-weight: 700;
}

.wf-validate-item.error .wf-validate-sev {
  color: var(--danger);
}

.wf-validate-item.warning .wf-validate-sev {
  color: var(--warning);
}

.wf-validate-where {
  flex: none;
  color: var(--text-3);
  font-family: var(--font-mono);
  font-size: var(--fs-xxs);
}

.wf-validate-msg {
  flex: 1;
  min-width: 0;
}

.wf-validate-go {
  flex: none;
  opacity: 0;
  color: var(--accent);
  font-size: var(--fs-xxs);
  transition: opacity 0.12s ease;
}

.wf-validate-item:hover .wf-validate-go {
  opacity: 1;
}

/* ---- 运行进度条 ---- */
.wf-progress {
  flex: none;
  position: relative;
  height: 2px;
  background: var(--bg-hover);
}

.wf-progress-bar {
  height: 100%;
  background: var(--accent);
  transition: width 0.25s ease;
}

.wf-progress-text {
  position: absolute;
  right: 8px;
  top: 3px;
  font-size: var(--fs-xxs);
  color: var(--text-3);
}

/* ---- 循环退出条件说明 ---- */














/* ---- 校验面板底部：忽略阻断仍然运行 ---- */
.wf-validate-foot {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 4px 8px 6px;
  border-top: 1px solid var(--border);
}

.wf-validate-foot-hint {
  flex: 1;
  min-width: 0;
  font-size: var(--fs-xxs);
  color: var(--text-3);
}

/* ---- 手填变量弹窗 ---- */
.wf-varsfill {
  display: flex;
  flex-direction: column;
  gap: 6px;
  max-height: 260px;
  overflow-y: auto;
  margin-top: 8px;
}

.wf-varsfill-row {
  display: flex;
  align-items: center;
  gap: 6px;
}

.wf-varsfill-name {
  flex: none;
  width: 130px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  color: var(--accent);
}

.wf-varsfill-input {
  flex: 1;
  min-width: 0;
}

/* ---- 覆盖策略 ---- */
.wf-policy {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 0 0 8px;
  margin-bottom: 8px;
  border-bottom: 1px solid var(--border);
  flex-wrap: wrap;
}

.wf-policy-label {
  flex: none;
  font-size: var(--fs-xxs);
  color: var(--text-3);
}

.wf-policy-select {
  width: 110px;
}

.wf-policy-hint {
  flex: 1;
  min-width: 120px;
  font-size: var(--fs-xxs);
  color: var(--text-3);
}

.wf-step {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 7px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-panel);
  cursor: pointer;
  min-width: 0;
}

.wf-step:hover {
  border-color: var(--border-strong);
}

.wf-step.selected {
  border-color: var(--accent);
  background: var(--accent-tint);
}

.wf-step.disabled {
  opacity: var(--opacity-disabled);
}

.wf-ghost {
  opacity: 0.4;
}

.wf-drag {
  flex: none;
  cursor: grab;
  color: var(--text-3);
  font-size: var(--fs-2xxs);
  letter-spacing: -2px;
  user-select: none;
}

.wf-step-index {
  flex: none;
  width: 18px;
  text-align: center;
  font-size: var(--fs-xxs);
  color: var(--text-3);
}

.wf-step-method {
  flex: none;
  font-family: var(--font-mono);
  font-size: var(--fs-xxs);
  font-weight: 700;
  padding: 2px 7px;
  border-radius: var(--radius-sm);
  border: 1px solid transparent;
}

.wf-step-main {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 1px;
}

.wf-step-name {
  font-size: var(--fs-xs);
  font-weight: 500;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.wf-step-path {
  font-family: var(--font-mono);
  font-size: var(--fs-xxs);
  color: var(--text-3);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.wf-step-side {
  flex: none;
  font-size: var(--fs-2xxs);
  padding: 1px 7px;
  border-radius: var(--radius-pill);
  background: var(--warning-tint);
  color: var(--warning);
}

.wf-step-tone {
  flex: none;
  font-size: var(--fs-2xxs);
  padding: 1px 8px;
  border-radius: var(--radius-pill);
}

.wf-step-tone.tone-ok {
  background: var(--success-tint);
  color: var(--success);
}

.wf-step-tone.tone-fail {
  background: var(--danger-tint);
  color: var(--danger);
}

.wf-step-tone.tone-skip {
  background: var(--bg-hover);
  color: var(--text-3);
}

.wf-step-tone.tone-blocked {
  background: var(--warning-tint);
  color: var(--warning);
}

.wf-step-tone.tone-run {
  background: var(--accent-tint);
  color: var(--accent);
}

.wf-step-tone.tone-wait {
  background: var(--bg-hover);
  color: var(--text-3);
}

.wf-step-tone.tone-cancel {
  background: var(--warning-tint);
  color: var(--warning);
}

.wf-step-badges {
  flex: none;
  display: inline-flex;
  gap: 4px;
}

.wf-badge {
  font-size: var(--fs-2xxs);
  padding: 1px 7px;
  border-radius: var(--radius-pill);
  background: var(--bg-hover);
  color: var(--text-3);
  font-family: var(--font-mono);
}

.wf-badge-accent {
  background: var(--accent-tint);
  color: var(--accent);
}

/* 执行控制面板 */


































.wf-step-actions {
  flex: none;
  display: none;
  align-items: center;
  gap: 2px;
}

.wf-step:hover .wf-step-actions {
  display: inline-flex;
}

.wf-act {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border: none;
  background: transparent;
  color: var(--text-3);
  cursor: pointer;
  padding: 3px;
  border-radius: var(--radius-sm);
}

.wf-act:hover {
  color: var(--text-1);
  background: var(--bg-hover);
}

.wf-act.off {
  color: var(--warning);
}

.wf-steps-empty {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  color: var(--text-3);
  font-size: var(--fs-xs);
}

.wf-steps-empty p {
  margin: 0;
  max-width: 380px;
  text-align: center;
  line-height: 1.6;
}

/* ---- 右栏详情 ---- */
/* 详情栏：宽度由 SplitPanes（.sp-second 内联样式）控制，这里只负责撑满与外观 */
.wf-detail {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--bg-panel);
  padding: 10px 12px;
  overflow: hidden;
}

.wf-detail.overview {
  align-items: stretch;
  justify-content: flex-start;
  padding: 14px 16px;
}

.wf-detail-head {
  display: flex;
  align-items: center;
  gap: 8px;
}

.wf-detail-name {
  flex: 1;
  min-width: 0;
}

.wf-detail-kind {
  flex: none;
  font-size: var(--fs-2xxs);
  padding: 1px 8px;
  border-radius: var(--radius-pill);
  background: var(--bg-hover);
  color: var(--text-3);
}

.wf-detail-body {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: auto;
}

.wf-detail-placeholder {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  color: var(--text-3);
  font-size: var(--fs-xxs);
}

/* ---- 场景概览（未选中步骤时右栏；顶部靠左自然排布） ---- */
.wf-overview {
  width: 100%;
  display: flex;
  flex-direction: column;
  gap: 14px;
  min-height: 0;
  overflow-y: auto;
}

.wf-overview-head {
  display: flex;
  align-items: center;
  gap: 8px;
}

.wf-overview-title {
  font-size: var(--fs-sm);
  font-weight: 600;
  color: var(--text-1);
}

.wf-overview-hint {
  margin: 0;
  font-size: var(--fs-xxs);
  color: var(--text-3);
}

.wf-overview-metrics {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 8px;
}

.wf-ov-metric {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-panel);
}

.wf-ov-metric-val {
  font-size: var(--fs-md);
  font-weight: 600;
  color: var(--text-1);
  line-height: 1.2;
}

.wf-ov-metric.ok .wf-ov-metric-val {
  color: var(--success);
}

.wf-ov-metric-lbl {
  font-size: var(--fs-2xxs);
  color: var(--text-3);
}

.wf-overview-stats {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.wf-ov-chip {
  font-family: var(--font-mono);
  font-size: var(--fs-2xxs);
  padding: 2px 8px;
  border-radius: var(--radius-pill);
  background: var(--bg-hover);
  color: var(--text-2);
}

.wf-overview-vars {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.wf-overview-var-list {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
}

.wf-ov-var {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  max-width: 100%;
  padding: 2px 7px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-panel);
  color: var(--text-1);
  font-family: var(--font-mono);
  font-size: var(--fs-2xxs);
  cursor: pointer;
}

.wf-ov-var:hover {
  border-color: var(--accent);
  background: var(--accent-tint);
}

.wf-ov-var.ext {
  color: var(--text-2);
  cursor: default;
}

.wf-ov-var.ext:hover {
  border-color: var(--border);
  background: var(--bg-panel);
}

.wf-ov-var.missing {
  border-color: var(--danger-border);
  background: var(--danger-tint);
  color: var(--danger);
}

.wf-ov-var-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.wf-ov-var-src {
  color: var(--text-3);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.wf-overview-desc {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.wf-overview-label {
  font-size: var(--fs-xxs);
  color: var(--text-3);
}

.wf-overview-textarea {
  resize: vertical;
  min-height: 64px;
}

.wf-overview-times {
  display: flex;
  flex-direction: column;
  gap: 3px;
  padding-top: 10px;
  border-top: 1px solid var(--border);
  font-family: var(--font-mono);
  font-size: var(--fs-2xxs);
  color: var(--text-3);
}

/* 提取 / 断言行编辑 */
.wf-rules {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.wf-rules-head {
  display: flex;
  align-items: center;
  gap: 8px;
}

.wf-rules-hint {
  flex: 1;
  font-size: var(--fs-xxs);
  color: var(--text-3);
  line-height: 1.5;
}











/* 确认弹窗 */
.wf-confirm-body {
  margin: 0;
  font-size: var(--fs-xs);
  color: var(--text-2);
  line-height: 1.6;
  word-break: break-all;
}

.wf-confirm-warn {
  margin: 8px 0 0;
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: var(--fs-xxs);
  color: var(--warning);
}

/* 窄屏不再硬编码右栏宽：宽度由 SplitPanes 记忆值 + 动态上限（窗口 60%）接管 */

/* ---- 三层结构：开始 / 结束节点、批量条、结果空态 ---- */
.wf-flow-head {
  flex-wrap: wrap;
  row-gap: 6px;
}

.wf-batch-btn.active {
  border-color: var(--accent);
  background: var(--accent-tint);
  color: var(--accent);
}

.wf-batchbar {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
  margin: 0 0 6px;
  padding: 6px 8px;
  border: 1px solid var(--accent);
  border-radius: var(--radius-md);
  background: var(--accent-tint);
}

.wf-batchbar-count {
  font-size: var(--fs-xxs);
  font-weight: 600;
  color: var(--accent);
  margin-right: 4px;
}

.wf-flow-node {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 4px 2px;
  color: var(--text-3);
  font-size: var(--fs-xxs);
}

.wf-node-dot {
  width: 10px;
  height: 10px;
  border-radius: 50%;
  border: 2px solid var(--border-strong);
  background: var(--bg-panel);
  flex: none;
}

.wf-node-start .wf-node-dot {
  border-color: var(--success);
  background: var(--success-tint);
}

.wf-node-end .wf-node-dot {
  border-color: var(--text-3);
  background: var(--bg-hover);
}

.wf-node-label {
  flex: none;
  font-weight: 600;
  letter-spacing: 0.02em;
}

.wf-node-line {
  flex: 1;
  height: 1px;
  background: var(--border);
}

.wf-result-wrap {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
}

.wf-result-empty {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  color: var(--text-3);
}

.wf-result-empty-title {
  margin: 4px 0 0;
  font-size: var(--fs-sm);
  font-weight: 600;
  color: var(--text-2);
}

.wf-result-empty-hint {
  margin: 0 0 8px;
  max-width: 360px;
  text-align: center;
  font-size: var(--fs-xs);
  line-height: 1.6;
}
</style>
