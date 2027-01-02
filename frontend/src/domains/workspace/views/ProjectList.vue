<script setup lang="ts">
/**
 * ProjectList：仪表板视图（Dashboard）。
 *
 * - 顶部栏：Miyo 品牌 + 全局工作台导航 + 更新/设置 + 窗口控制；
 * - 标题区：Projects + 项目/团队摘要 + APIs/Scenarios/Requests 紧凑统计 + 快速请求/新建项目；
 * - 最近活动：仅加载中/失败/有数据时出现，默认折叠为摘要；
 * - 工具栏：名称过滤 + 分组筛选 + 排序（手动/名称/更新时间/API 数）+
 *   网格/列表切换 + 结果统计 + 清空筛选 + 团队管理 + 新建项目；
 * - 项目分组：可折叠（localStorage 持久化），网格支持组内拖拽（仅手动排序）；
 * - 弹窗（新建、重命名、删除、快速请求、导入）拆分至 components/projectlist/。
 */
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import {
  beginDragCursor,
  bindDragGuards,
  endDragCursor,
  REORDER_ANIMATION_MS,
  REORDER_EASING,
} from '@/utils/sortable'
import Sortable from 'sortablejs'
import { useMiyoApi } from '@/composables/useMiyoApi'
import { useToast } from '@/composables/useToast'
import { useShortcuts, shortcutDef } from '@/composables/useShortcuts'
import { useWorkspaceStore } from '@/stores/workspace'
import { useLocaleStore } from '@/stores/locale'
import { hasPendingUpdate, pendingUpdateVersion } from '@/domains/workspace/composables/useAutoUpdate'
import { reportStartupStage } from '@/utils/startupDiagnostics'
import type { UnlistenFn } from '@tauri-apps/api/event'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import Icon from '@/components/ui/Icon.vue'
import IconButton from '@/components/ui/IconButton.vue'
import EmptyState from '@/components/ui/EmptyState.vue'
import SettingsDialog from '@/domains/workspace/components/SettingsDialog.vue'
import HeaderUpdateTag from '@/domains/workspace/components/HeaderUpdateTag.vue'
import DashboardNav from '@/domains/workspace/components/projectlist/projectlist/DashboardNav.vue'
import WindowControls from '@/domains/workspace/components/WindowControls.vue'
import ImportDialog from '@/domains/endpoint/components/ImportDialog.vue'
import ProjectCard from '@/domains/workspace/components/projectlist/projectlist/ProjectCard.vue'
import ProjectListRow from '@/domains/workspace/components/projectlist/projectlist/ProjectListRow.vue'
import CustomSelect from '@/components/ui/CustomSelect.vue'
import SearchInput from '@/components/ui/SearchInput.vue'
import type { SelectOption } from '@/components/ui/CustomSelect.vue'
import Skeleton from '@/components/ui/Skeleton.vue'
import ProjectCreateModal from '@/domains/workspace/components/projectlist/projectlist/ProjectCreateModal.vue'
import { lazyComponent } from '@/composables/lazyComponent'
import TeamManageModal from '@/domains/workspace/components/projectlist/projectlist/TeamManageModal.vue'
import SyncImportDialog from '@/domains/workspace/components/projectlist/projectlist/SyncImportDialog.vue'
import ProjectRenameModal from '@/domains/workspace/components/projectlist/projectlist/ProjectRenameModal.vue'
import ProjectDeleteModal from '@/domains/workspace/components/projectlist/projectlist/ProjectDeleteModal.vue'
import ScratchRequestModal from '@/domains/workspace/components/projectlist/projectlist/ScratchRequestModal.vue'
import { timeAgo } from '@/domains/workspace/components/projectlist/projectlist/projectMeta'
import {
  aggregateProjectStats,
  sumCounts,
  totalEndpointCount,
  type AggregatedProjectStats,
} from '@/utils/projectStats'
import { methodBadgeTone } from '@/utils/methodTone'
import { formatDurationShort } from '@/utils/format'
import { useWindowDrag } from '@/domains/workspace/composables/useWindowDrag'
import { storeToRefs } from 'pinia'
import { useDashboardStore, emptyProjectStats } from '@/domains/workspace/stores/dashboard'
import logo from '@/assets/miyo-logo.svg'
import type { Project, ProjectQualityStat, ProjectStat, RecentActivity, Team } from '@/types/miyoApi.d'
import { errorText } from '@/utils/errorText'

const api = useMiyoApi()
reportStartupStage('projectlist-setup')
const toast = useToast()
const router = useRouter()
const workspace = useWorkspaceStore()
const locale = useLocaleStore()
const t = locale.t

/**
 * 项目 / 团队 / 统计：初值取 pinia 里的首页快照，返回首页时直接复用上次内容
 * （`<script setup>` 里的 ref 随挂载重建，跨路由切换必须靠这层缓存）。
 */
const dashboard = useDashboardStore()
// 单一数据源：列表本体就在 dashboard store（跨路由快照缓存），组件经
// storeToRefs 直接读写——此前「本地 ref + deep/sync watch 镜像回 store」
// 的双向同步靠约定维持，漏写一处即漂移。null = 尚未加载过（store 语义）。
const { projects, teams } = storeToRefs(dashboard)

/** 首页全部计数（接口 / 场景 / 请求 / 成功失败）都出自这一个聚合结果。 */
const stats = ref<AggregatedProjectStats>(dashboard.stats ?? emptyProjectStats())
/** 模板与排序用的计数视图（场景 / 请求数由总览 computed 直接读 stats）。 */
const counts = computed(() => stats.value.counts)
const scenarioCounts = computed(() => stats.value.scenarioCounts)

/**
 * 运行质量聚合（项目卡质量行 / 失败红点）：真实落库数据，未运行显示
 * 「未运行」。快照复用 dashboard store（返回首页不闪），失败静默降级。
 */
const qualityMap = ref<Record<string, ProjectQualityStat>>(
  dashboard.quality ? { ...dashboard.quality } : {},
)
function qualityOf(id: string): ProjectQualityStat | null {
  return qualityMap.value[id] ?? null
}
function loadQuality(): void {
  api
    .listProjectQuality()
    .then((list) => {
      const map: Record<string, ProjectQualityStat> = {}
      for (const q of list) map[q.project_id] = q
      qualityMap.value = map
      dashboard.setQuality(list)
    })
    .catch(() => {
      // 静默：质量行不渲染（与统计失败同策略，不清零误导）
    })
}

/** 统计是否仍未落定（首次加载 / 失败后未重试成功）：用于区分「真 0」与「未加载」。 */
const statsReady = ref(dashboard.stats !== null)
const loading = ref(false)
const loadError = ref<string | null>(null)
const search = ref('')

// ---------- 摘要统计 ----------
const totalProjects = computed(() => projects.value?.length ?? 0)

const totalApis = computed(() => totalEndpointCount(stats.value.counts))

const totalScenarios = computed(() => sumCounts(stats.value.scenarioCounts))

/** 请求总数（接口全量：含失败，与最近活动的记录来源同一张 request_histories 表）。 */
const totalRequests = computed(() => sumCounts(stats.value.requestCounts))

/** 请求明细：2xx/3xx 成功、4xx/5xx 与网络错误失败（两者相加等于总数）。 */
const requestBreakdown = computed(() => {
  const ok = sumCounts(stats.value.okCounts)
  const fail = sumCounts(stats.value.failCounts)
  return { ok, fail }
})

/** 计数展示：未就绪时给占位而不是误导性的 0（项目数来自项目列表，与统计 IPC 无关）。 */
function statText(n: number, fromStats = true): string {
  if (fromStats && !statsReady.value) return '—'
  return String(n)
}


// ---------- 最近活动（真实请求历史，list_recent_activities 单条 IPC） ----------
const activities = ref<RecentActivity[]>([])
/** 三态：loading（加载中）/ error（失败可重试）/ ready（已拿到结果，可能为空）。 */
const activitiesState = ref<'loading' | 'error' | 'ready'>('loading')

/** 最近活动默认折叠为单行摘要，展开后展示完整列表（最多 6 条）。 */
const recentActivities = computed(() => activities.value)
const activitiesOpen = ref(false)
const activitySummary = computed(() => {
  const first = activities.value[0]
  if (!first) return ''
  return t('projectlist.activitiesSummary', {
    n: activities.value.length,
    project: first.project_name,
  })
})

async function loadActivities(): Promise<void> {
  activitiesState.value = 'loading'
  try {
    activities.value = await api.listRecentActivities(6)
    activitiesState.value = 'ready'
  } catch {
    // 失败保留旧数据（首屏则为空）并给出重试入口，不把「加载失败」说成「没有记录」
    activitiesState.value = 'error'
  }
}

/** 活动行 Method Badge：GraphQL 请求单独识别为 GQL，其余走 methodBadgeTone。 */
function actTone(a: RecentActivity): string {
  if (/graphql/i.test(a.url)) return 'graphql'
  return a.method
}

function actBadgeText(a: RecentActivity): string {
  if (/graphql/i.test(a.url)) return 'GQL'
  return a.method === 'DELETE' ? 'DEL' : a.method
}

/** 状态码语义色：2xx/3xx 绿、4xx 橙、5xx 红、无状态中性。 */
function statusCls(status: number | null): string {
  if (status == null) return 'st-none'
  if (status < 400) return 'st-ok'
  if (status < 500) return 'st-warn'
  return 'st-err'
}

/**
 * 活动行第二行的路径展示：只保留 pathname + query（去掉协议与域名）。
 * 域名对「哪条请求」没有区分度，反而把真正有用的 path 挤到省略号里；
 * 解析失败（非标准 URL）时原样返回。
 */
function activityPath(a: RecentActivity): string {
  try {
    const u = new URL(a.url)
    return `${u.pathname}${u.search}`
  } catch {
    return a.url
  }
}

/**
 * 点击活动 → 进入归属项目并恢复该次请求（工作区按 `history` 把记录回填到
 * 编辑器，接口不存在时退化为只定位到 `focus` 接口）。
 * 项目已被删除时给出提示，而不是静默无反应。
 */
async function enterActivity(a: RecentActivity): Promise<void> {
  const target = projects.value?.find((p) => p.id === a.project_id)
  if (!target) {
    toast.warning(t('projectlist.activityProjectGone'), { message: a.project_name })
    return
  }
  await enter(target, { endpointId: a.endpoint_id ?? undefined, historyId: a.id })
}

// ---------- 视图偏好（localStorage 持久化：视图模式 / 排序 / 分组折叠） ----------
type ViewMode = 'grid' | 'list'

const VIEW_KEY = 'miyo.dash.viewMode'
const SORT_KEY = 'miyo.dash.sortBy'
const COLLAPSE_KEY = 'miyo.dash.collapsedTeams'

function loadEnum<T extends string>(key: string, allowed: readonly T[], fallback: T): T {
  try {
    const v = localStorage.getItem(key)
    return allowed.includes(v as T) ? (v as T) : fallback
  } catch {
    return fallback
  }
}

function persistPref(key: string, value: string): void {
  try {
    localStorage.setItem(key, value)
  } catch {
    /* 写失败（隐私模式等）不影响功能 */
  }
}

const viewMode = ref<ViewMode>(loadEnum<ViewMode>(VIEW_KEY, ['grid', 'list'], 'list'))
watch(viewMode, (v) => persistPref(VIEW_KEY, v))

/** 排序维度：manual = 数据库顺序（即拖拽持久化顺序）。 */
const sortBy = ref<string>(loadEnum<string>(SORT_KEY, ['manual', 'name', 'updated', 'apis'], 'manual'))
watch(sortBy, (v) => persistPref(SORT_KEY, v))

const sortOptions = computed<SelectOption[]>(() => [
  { value: 'manual', label: t('projectlist.sortManual') },
  { value: 'name', label: t('projectlist.sortName') },
  { value: 'updated', label: t('projectlist.sortUpdated') },
  { value: 'apis', label: t('projectlist.sortApis') },
])

function loadCollapsed(): Record<string, boolean> {
  try {
    const raw = localStorage.getItem(COLLAPSE_KEY)
    if (!raw) return {}
    const parsed: unknown = JSON.parse(raw)
    return parsed && typeof parsed === 'object' ? (parsed as Record<string, boolean>) : {}
  } catch {
    return {}
  }
}

const collapsedTeams = ref<Record<string, boolean>>(loadCollapsed())
watch(collapsedTeams, (v) => persistPref(COLLAPSE_KEY, JSON.stringify(v)), { deep: true })

function isCollapsed(teamId: string): boolean {
  return !!collapsedTeams.value[teamId]
}

function toggleTeam(teamId: string): void {
  collapsedTeams.value = { ...collapsedTeams.value, [teamId]: !collapsedTeams.value[teamId] }
}

// ---------- 过滤 / 排序 ----------
/** 搜索命中：名称 + 描述 + 所属团队名（开发者常按团队/用途找项目）。 */
const filtered = computed(() => {
  const q = search.value.trim().toLowerCase()
  const list = projects.value ?? []
  if (!q) return [...list]
  const teamNameById = new Map((teams.value ?? []).map((tm) => [tm.id, tm.name.toLowerCase()]))
  return list.filter(
    (p) =>
      p.name.toLowerCase().includes(q) ||
      p.description.toLowerCase().includes(q) ||
      (teamNameById.get(p.team_id ?? '') ?? '').includes(q),
  )
})

/** 组内排序：manual 保持数据库顺序（拖拽持久化），其余按所选维度。 */
const sorted = computed<Project[]>(() => {
  const list = filtered.value
  if (sortBy.value === 'name') return [...list].sort((a, b) => a.name.localeCompare(b.name, 'zh-Hans-CN'))
  if (sortBy.value === 'updated') return [...list].sort((a, b) => b.updated_at.localeCompare(a.updated_at))
  if (sortBy.value === 'apis')
    return [...list].sort((a, b) => (counts.value[b.id] ?? 0) - (counts.value[a.id] ?? 0))
  return list
})

// ---------- 团队分组 ----------
/** 默认团队固定 UUID（与迁移 0015 / miyo_core::model::DEFAULT_TEAM_ID 一致）。 */
const DEFAULT_TEAM_ID = '00000000-0000-0000-0000-000000000001'
/** 团队筛选：全部分组哨兵值。 */
const TEAM_ALL = '__all__'

/** 团队筛选下拉（工具栏视角切换）。 */
const teamFilter = ref<string>(TEAM_ALL)
const teamFilterOptions = computed<SelectOption[]>(() => [
  { value: TEAM_ALL, label: t('projectlist.teamAll') },
  ...(teams.value ?? []).map((team) => ({ value: team.id, label: team.name })),
])

interface TeamGroup {
  team: Team
  projects: Project[]
}

/** 按团队分组（团队按创建顺序，项目保持组内排序后顺序）。 */
const grouped = computed<TeamGroup[]>(() => {
  // 先套团队筛选，再按团队归桶
  const visible =
    teamFilter.value === TEAM_ALL
      ? sorted.value
      : sorted.value.filter((p) => (p.team_id ?? DEFAULT_TEAM_ID) === teamFilter.value)
  const map = new Map<string, TeamGroup>()
  for (const team of teams.value ?? []) {
    if (teamFilter.value === TEAM_ALL || team.id === teamFilter.value) {
      map.set(team.id, { team, projects: [] })
    }
  }
  // team_id 缺失/指向已消失团队：兜底进默认团队组
  const fallback = (): TeamGroup => {
    let g = map.get(DEFAULT_TEAM_ID)
    if (!g) {
      g = {
        team: { id: DEFAULT_TEAM_ID, name: t('projectlist.defaultTeam'), created_at: '', updated_at: '' },
        projects: [],
      }
      map.set(DEFAULT_TEAM_ID, g)
    }
    return g
  }
  for (const p of visible) {
    const g = (p.team_id && map.get(p.team_id)) || fallback()
    g.projects.push(p)
  }
  const groups = [...map.values()]
  // 搜索时只留命中的团队组，避免空组占位
  return search.value.trim() ? groups.filter((g) => g.projects.length) : groups
})

/**
 * 搜索命中落在已折叠的分组里：该组临时展开，否则「匹配 1/2」却一片空白
 * 像丢了数据。折叠偏好不被改写，原文是用户手动的选择。
 */
const searchActive = computed(() => search.value.trim() !== '')

/** 左侧边栏团队列表：按全量项目统计，不受当前筛选影响。 */
interface SidebarTeam {
  id: string
  name: string
  count: number
}
const sidebarTeams = computed<SidebarTeam[]>(() => {
  const map = new Map<string, SidebarTeam>()
  for (const team of teams.value ?? []) map.set(team.id, { id: team.id, name: team.name, count: 0 })
  for (const project of projects.value ?? []) {
    const id = project.team_id ?? DEFAULT_TEAM_ID
    if (!map.has(id)) {
      const name = id === DEFAULT_TEAM_ID ? t('projectlist.defaultTeam') : id
      map.set(id, { id, name, count: 0 })
    }
    map.get(id)!.count++
  }
  return [...map.values()]
})
function teamTone(teamId: string): string {
  const i = (teams.value ?? []).findIndex((team) => team.id === teamId)
  return `tone-${(i < 0 ? 0 : i) % 4}`
}

/** 卡片上的最近接口（stats.latest 单源）。 */
const latestEndpoints = computed(() => stats.value.latest)


function isGroupCollapsed(teamId: string): boolean {
  if (!isCollapsed(teamId)) return false
  if (!searchActive.value) return true
  return !grouped.value.some((g) => g.team.id === teamId && g.projects.length)
}

/** 是否有生效中的筛选/排序（工具栏显示「清空筛选」与匹配计数）。 */
const hasActiveFilters = computed(
  () => search.value.trim() !== '' || teamFilter.value !== TEAM_ALL || sortBy.value !== 'manual',
)

function closeFilters(): void {
  search.value = ''
  teamFilter.value = TEAM_ALL
  sortBy.value = 'manual'
}

// ---------- 搜索快捷键（⌘K / Ctrl+K 聚焦；Esc 清空） ----------
const searchEl = ref<InstanceType<typeof SearchInput> | null>(null)

// 快捷键走全局注册表（useShortcuts）：帮助面板自动收录、键位可自定义、
// 卸载自动注销。路由级注册——离开仪表板即失效，工作区的 ⌘K 命令面板互不抢占。
useShortcuts([
  shortcutDef('dashboard.search-focus', () => {
    searchEl.value?.focus()
    searchEl.value?.select()
  }),
])

/** 结果统计：无筛选时给全量概览，筛选中给匹配/总数。 */
const resultSummary = computed(() => {
  if (!hasActiveFilters.value) {
    return t('projectlist.totalCount', { n: totalProjects.value, groups: grouped.value.length })
  }
  const shown = grouped.value.reduce((n, g) => n + g.projects.length, 0)
  return t('projectlist.shownCount', { shown, total: totalProjects.value })
})

// ---------- 拖拽排序 ----------
/** 手动顺序 + 网格视图 + 无搜索过滤时才允许拖拽（列表模式不拖）。 */
const dragEnabled = computed(
  () => viewMode.value === 'grid' && sortBy.value === 'manual' && !search.value.trim() && (projects.value?.length ?? 0) > 1,
)

const groupsEl = ref<HTMLElement | null>(null)
const sortables: Sortable[] = []
/** 拖拽 guard 的解绑函数（实例销毁时一并调用，摘掉监听与禁选标记）。 */
const dragGuards = new Map<Sortable, () => void>()
const savingOrder = ref(false)

/** 拖拽结束后的短暂窗口内抑制卡片 click（防止拖完被带进项目）。 */
let suppressClickUntil = 0

/**
 * 按当前 DOM 顺序重排 projects 并持久化。
 * 团队分组后 DOM = 各团队组按序拼接，因此逐组收集组内 DOM 顺序再展平，
 * 即得到与视觉一致的全局顺序（拖拽只能组内换位，组间不可跨）。
 */
async function onDragEnd(): Promise<void> {
  suppressClickUntil = Date.now() + 400
  const ordered: Project[] = []
  const grids = groupsEl.value?.querySelectorAll<HTMLElement>('.team-grid') ?? []
  // id → 项目 的一次建表：卡片数平方级的 find 换成 Map 查找（拖拽重排只有这一个热循环）
  const byId = new Map((projects.value ?? []).map((p) => [p.id, p]))
  for (const grid of grids) {
    for (const el of grid.querySelectorAll<HTMLElement>('[data-project-id]')) {
      const id = el.dataset.projectId
      const found = id ? byId.get(id) : undefined
      if (found) ordered.push(found)
    }
  }
  if (projects.value == null || ordered.length !== projects.value.length) return
  projects.value = ordered
  if (savingOrder.value) return
  savingOrder.value = true
  try {
    await api.updateProjectsOrder(ordered.map((p) => p.id))
  } catch (e) {
    toast.error(t('projectlist.orderSaveFail'), { message: errorText(e), duration: 4000 })
  } finally {
    savingOrder.value = false
  }
}

/** 拖拽刚结束的 click 不进入项目。 */
function onCardOpen(p: Project): void {
  if (Date.now() < suppressClickUntil) return
  void enter(p)
}

/** 销毁一个 Sortable 实例连同它的拖拽 guard（解绑监听 + 摘掉禁选标记）。 */
function destroySortable(instance: Sortable): void {
  dragGuards.get(instance)?.()
  dragGuards.delete(instance)
  instance.destroy()
}

/** 每个团队组一个 Sortable 实例（组内换位，组间由分组结构天然隔离）。 */
function initSortables(): void {
  const grids = groupsEl.value?.querySelectorAll<HTMLElement>('.team-grid') ?? []
  // 清理已卸载的旧容器（分组/搜索变化会重建 DOM）
  for (let i = sortables.length - 1; i >= 0; i--) {
    if (!sortables[i]!.el.isConnected) {
      destroySortable(sortables[i]!)
      sortables.splice(i, 1)
    }
  }
  // 拖拽不可用（列表视图 / 非手动排序 / 搜索中）：同步禁用已挂实例，
  // 否则排序切回手动前旧实例仍可拖，顺序会被非持久化顺序覆盖
  if (!dragEnabled.value) {
    for (const s of sortables) s.option('disabled', true)
    return
  }
  for (const grid of grids) {
    const existing = sortables.find((s) => s.el === grid)
    if (existing) {
      existing.option('disabled', false)
      continue
    }
    // 与接口树（EndpointTree）同一套换位手感：插入式让位——拖过邻居时邻居
    // 实时平滑挪开、原位留半透明落位槽，松手嵌进去；不再用 swap 交换模式
    // （两卡对调 + 浮层旋转放大会让整片网格一起晃）。
    const instance = Sortable.create(grid, {
        animation: REORDER_ANIMATION_MS,
        easing: REORDER_EASING,
        forceFallback: true,
        fallbackClass: 'sortable-drag',
        fallbackOnBody: true,
        fallbackTolerance: 3,
        ghostClass: 'sortable-ghost',
        dragClass: 'sortable-drag',
        chosenClass: 'sortable-chosen',
        disabled: false,
        filter: 'button, a, input, select, textarea, [data-no-drag]',
        preventOnFilter: true,
        onMove: (evt) =>
          !evt.related?.closest('button, a, input, select, textarea, [data-no-drag]'),
        // 拖动越阈值后才挂全局抓取光标（按下阶段的禁选由 guard 在捕获期处理）
        onStart: () => beginDragCursor(),
        onEnd: () => {
          endDragCursor()
          void onDragEnd()
        },
    })
    // 按下即禁选：否则 WKWebView 会把「按下点 → 指针」划成选区，整页文字反白；
    // 纯点击时 guard 补发 click，卡片照常进入项目。
    dragGuards.set(instance, bindDragGuards(instance, { container: grid }))
    sortables.push(instance)
  }
}

onMounted(() => nextTick(initSortables))

/** 分组/过滤变化重建 DOM 后重新挂载（ref+watch 单容器信号已不适用）。 */
watch([grouped, dragEnabled], () => nextTick(initSortables))

onBeforeUnmount(() => {
  for (const s of sortables) destroySortable(s)
  sortables.length = 0
  // 拖到一半切视图时 Sortable 不会补发 onEnd，这里兜底摘掉全局抓取光标
  endDragCursor()
})

/** 当前激活项目 id：进首页时从持久化状态回填，供列表/卡片选中态使用。 */
const activeProjectId = ref<string | null>(api.activeProject.value?.id ?? null)

async function loadActiveProject(): Promise<void> {
  if (typeof api.getActiveProject !== 'function') return
  try {
    activeProjectId.value = (await api.getActiveProject())?.id ?? null
  } catch {
    // 读取失败保留当前高亮，不阻塞项目浏览
  }
}

function isActive(p: Project): boolean {
  return activeProjectId.value === p.id
}

// ---------- 数据 ----------
async function loadCounts(): Promise<void> {
  // 单条统计 IPC（后端聚合），替代逐项目拉全量接口的 N+1 加载；
  // 字段校验与聚合在 aggregateProjectStats（snake_case 契约，畸形条目跳过）
  try {
    const agg = aggregateProjectStats(await api.listProjectStats())
    stats.value = agg
    dashboard.setStats(agg)
    statsReady.value = true
    statsError.value = false
  } catch {
    // 失败保留旧值不清零（静默归零会让用户误以为数据丢失），并给出重试入口；
    // 首次失败时统计未就绪，数字显示「—」而不是 0
    statsError.value = true
  }
}

/** 统计加载失败标记（内联重试，避免静默归零误导「数据丢了」）。 */
const statsError = ref(false)

/**
 * 是否已有可用数据：从实时调试等页面返回时组件会重新挂载，
 * 若内存里仍是上一次的完整快照，直接复用并静默刷新——
 * 否则会先渲染骨架屏再切回卡片，视觉上「闪一下」。
 */
const hasSnapshot = computed(
  () => (projects.value?.length ?? 0) > 0 || statsReady.value,
)

async function load(): Promise<void> {
  if (loading.value) return
  loading.value = true
  loadError.value = null
  try {
    projects.value = await api.getProjects()
    void loadActiveProject()
    // 项目列表重载后统计同样重取（旧计数可能属于已删项目）
    // 团队加载失败不阻塞首页（分组退化为默认团队兜底组）
    api
      .listTeams()
      .then((list) => (teams.value = list))
      .catch(() => {})
    await loadCounts()
    void loadQuality()
    void loadActivities()
  } catch (e) {
    loadError.value = errorText(e)
    toast.error(t('projectTabs.loadFail'), { message: loadError.value, duration: 6000 })
  } finally {
    loading.value = false
    reportStartupStage('projectlist-ipc-settled')
  }
}

onMounted(() => {
  reportStartupStage('projectlist-mounted')
  // 有快照：内容原地保留，只做静默刷新（不进入 loading 骨架态）
  if (!hasSnapshot.value) void load()
  else void refreshSilently()
})

/**
 * 静默刷新（返回首页时用）：内容原地保留，失败也不弹错、不清空，
 * 用户看到的是上一次的快照，等数据回来原地更新。
 */
async function refreshSilently(): Promise<void> {
  try {
    const list = await api.getProjects()
    if (Array.isArray(list)) projects.value = list
    void loadActiveProject()
    api
      .listTeams()
      .then((l) => (teams.value = l))
      .catch(() => {})
    await loadCounts()
    void loadQuality()
    void loadActivities()
  } catch {
    // 静默：保留快照，下一次进入或手动重试再拉
  }
}

// ---------- 新建 ----------
const showCreate = ref(false)
const showTeamMgr = ref(false)
/** 快捷新建的预选团队（团队组头部「＋ 新建」）。 */
const presetTeamId = ref<string | null>(null)

function openCreateForTeam(teamId: string): void {
  presetTeamId.value = teamId
  showCreate.value = true
}

// ---------- 从远端导入 / 同步配置（团队组头部「同步」「配置」入口） ----------
const SyncDialog = lazyComponent(() => import('@/domains/workspace/components/SyncDialog.vue'))
const importTeam = ref<{ id: string; name: string } | null>(null)
const syncImportRef = ref<InstanceType<typeof SyncImportDialog> | null>(null)
/** 团队同步配置（远端绑定管理）：projectId=null → SyncDialog 仅管理绑定，推/拉禁用。 */
const syncConfigTeam = ref<{ id: string; name: string } | null>(null)

function openImportForTeam(team: { id: string; name: string }): void {
  importTeam.value = team
}

function openSyncConfigFor(team: { id: string; name: string } | null): void {
  syncConfigTeam.value = team
}

/** 同步配置关闭后：导入弹窗若开着，重新拉取远端清单（配置刚建好即可见）。 */
function onSyncConfigClosed(): void {
  syncConfigTeam.value = null
  if (importTeam.value) syncImportRef.value?.reload()
}

/** 团队管理弹窗变更后：刷新团队分组 + 项目（改名/删除影响归属展示）。 */
async function onTeamsChanged(): Promise<void> {
  try {
    teams.value = await api.listTeams()
  } catch {
    /* 团队刷新失败不影响已有分组展示 */
  }
  projects.value = await api.getProjects()
}

function onCreated(project: Project): void {
  projects.value = [...(projects.value ?? []), project]
  patchStat(project.id, { endpoint_count: 0, scenario_count: 0, request_count: 0 })
  // 弹窗里可能行内新建了团队：刷新团队列表让新组立即出现
  api.listTeams().then((list) => (teams.value = list)).catch(() => {})
}

/**
 * 本地增量更新某个项目的统计（新建/导入/复制/删除时不必重跑整条 IPC）。
 * 用「合并进 stats 原始形状」而不是直接改 counts，保证四组计数
 * （接口 / 场景 / 请求 / 成功失败）始终来自同一份快照。
 */
function patchStat(projectId: string, patch: Partial<ProjectStat>): void {
  const cur = stats.value
  stats.value = {
    ...cur,
    counts: { ...cur.counts, [projectId]: patch.endpoint_count ?? cur.counts[projectId] ?? 0 },
    scenarioCounts: {
      ...cur.scenarioCounts,
      [projectId]: patch.scenario_count ?? cur.scenarioCounts[projectId] ?? 0,
    },
    requestCounts: {
      ...cur.requestCounts,
      [projectId]: patch.request_count ?? cur.requestCounts[projectId] ?? 0,
    },
    okCounts: { ...cur.okCounts, [projectId]: patch.ok_count ?? cur.okCounts[projectId] ?? 0 },
    failCounts: { ...cur.failCounts, [projectId]: patch.fail_count ?? cur.failCounts[projectId] ?? 0 },
    latest: { ...cur.latest, [projectId]: cur.latest[projectId] ?? null },
  }
}

/** 从本地统计里剔除项目（删除项目后首页计数立即对齐）。 */
function dropStat(projectId: string): void {
  const cur = stats.value
  const without = <T>(m: Record<string, T>): Record<string, T> => {
    const { [projectId]: _gone, ...rest } = m
    return rest
  }
  stats.value = {
    counts: without(cur.counts),
    scenarioCounts: without(cur.scenarioCounts),
    requestCounts: without(cur.requestCounts),
    okCounts: without(cur.okCounts),
    failCounts: without(cur.failCounts),
    latest: without(cur.latest),
  }
}

// ---------- 进入工作区 ----------
/** 正在进入中的项目 id：双击 / 连点卡片时只发一次切换，其余忽略。 */
const enteringId = ref<string | null>(null)

/** 点击卡片 / 活动 → 工作区；带定位参数时交给工作区消费（见 WorkspaceView）。 */
async function enter(
  project: Project,
  focus?: { endpointId?: string; historyId?: string },
): Promise<void> {
  if (enteringId.value) return
  enteringId.value = project.id
  try {
    // 走 store 切换：当前项目 UI 态入快照，目标项目加入顶栏标签
    // （成功不弹 toast：跳转到工作区本身已是明确反馈）
    await workspace.switchProject(project.id)
    const query: Record<string, string> = {}
    if (focus?.endpointId) query.focus = focus.endpointId
    if (focus?.historyId) query.history = focus.historyId
    await router.push({ path: '/workspace', query })
  } catch (e) {
    toast.error(t('projectlist.enterFail'), { message: errorText(e), duration: 6000 })
  } finally {
    enteringId.value = null
  }
}

// ---------- 快速请求 / 导入 ----------
const showScratch = ref(false)
const showImport = ref(false)
/** 拖拽导入的预填文档内容（Dropzone 读入文件后带内容打开 ImportDialog）。 */
const droppedText = ref('')

/** 仪表板导入成功（新项目已创建并激活）：加入本地列表。 */
function onImported(project: Project): void {
  projects.value = [...(projects.value ?? []), project]
  patchStat(project.id, { endpoint_count: 0, scenario_count: 0, request_count: 0 })
}

/** 设置页备份恢复成功：新项目已落库，重取列表让它在首页立即可见（无需重启）。 */
function onRestored(projectId: string): void {
  void load().then(() => {
    // 恢复项目按 updated_at 排最前：滚动到可视区并短暂高亮，避免用户找不到
    nextTick(() => {
      document.querySelector(`[data-project-id="${projectId}"]`)?.scrollIntoView({ block: 'nearest' })
    })
  })
}

// ---------- 文件拖拽导入（仅拖入时显示覆盖层） ----------
// Tauri 拦截了 HTML5 drop 事件（dragDropEnabled），文件拖放只提供物理坐标 + 路径：
// 监听 webview 拖拽事件，文件进入窗口即显示覆盖层，放开后再读取文件内容走导入弹窗。
const dropActive = ref(false)
/** 已放手并在读取文件：覆盖层显示「正在读取」而不是闪回普通态。 */
const dropBusy = ref(false)
let unlistenDrop: UnlistenFn | null = null

async function importDroppedFile(path?: string): Promise<void> {
  if (!path) {
    toast.error(t('projectlist.dropImportFail'), { message: t('projectlist.dropNoPath') })
    return
  }
  dropBusy.value = true
  try {
    droppedText.value = await api.readTextFile(path)
    showImport.value = true
  } catch (e) {
    toast.error(t('projectlist.readFileFail'), { message: errorText(e), duration: 5000 })
  } finally {
    dropBusy.value = false
  }
}

onMounted(async () => {
  if (!('__TAURI_INTERNALS__' in window)) return
  try {
    unlistenDrop = await getCurrentWebview().onDragDropEvent((event) => {
      const payload = event.payload
      if (payload.type === 'enter' || payload.type === 'over') {
        dropActive.value = true
      } else if (payload.type === 'drop') {
        dropActive.value = false
        void importDroppedFile(payload.paths[0])
      } else {
        dropActive.value = false
      }
    })
  } catch {
    // 拖拽事件不可用（如纯浏览器 dev）时静默降级为工具栏导入入口
  }
})

onBeforeUnmount(() => {
  unlistenDrop?.()
  unlistenDrop = null
})

// ---------- 卡片菜单：重命名 / 复制 / 删除 ----------
const menuOpenId = ref<string | null>(null)

function toggleMenu(id: string): void {
  menuOpenId.value = menuOpenId.value === id ? null : id
}

function closeMenu(): void {
  menuOpenId.value = null
}

function onDocClick(): void {
  closeMenu()
}

onMounted(() => document.addEventListener('click', onDocClick))
onBeforeUnmount(() => document.removeEventListener('click', onDocClick))

const renaming = ref<Project | null>(null)

function openRename(p: Project): void {
  closeMenu()
  renaming.value = p
}

function onRenamed(saved: Project): void {
  projects.value = (projects.value ?? []).map((p) => (p.id === saved.id ? saved : p))
}

async function duplicate(p: Project): Promise<void> {
  closeMenu()
  const now = new Date().toISOString()
  try {
    const copy = await api.saveProject({
      ...p,
      id: crypto.randomUUID(),
      name: t('projectlist.copyName', { name: p.name }),
      created_at: now,
      updated_at: now,
    })
    projects.value = [...(projects.value ?? []), copy]
    patchStat(copy.id, { endpoint_count: 0, scenario_count: 0, request_count: 0 })
    toast.success(t('projectlist.duplicated'), { message: copy.name })
  } catch (e) {
    toast.error(t('projectlist.duplicateFail'), { message: errorText(e), duration: 6000 })
  }
}

const deleting = ref<Project | null>(null)

function openDelete(p: Project): void {
  closeMenu()
  deleting.value = p
}

async function onDeleted(id: string): Promise<void> {
  projects.value = (projects.value ?? []).filter((p) => p.id !== id)
  dropStat(id)
  // 活动里指向已删项目的行同步移除，避免留下点进去「项目已不存在」的死行
  activities.value = activities.value.filter((a) => a.project_id !== id)
  if (activeProjectId.value === id) {
    activeProjectId.value = null
    await api.setActiveProject(null).catch(() => undefined)
  }
}

const showSettings = ref(false)

/** 顶栏拖拽窗口（与工作区顶栏共用 useWindowDrag）。 */
const topBarEl = ref<HTMLElement | null>(null)
useWindowDrag(topBarEl)
</script>

<template>
  <div class="dash">
    <header ref="topBarEl" class="dash-top">
      <button class="top-brand" type="button" :title="t('app.backHome')" @click="router.push('/projects')">
        <span class="top-logo" aria-hidden="true">
          <img :src="logo" alt="" width="18" height="18" />
        </span>
        <span class="top-title">Miyo</span>
      </button>
      <DashboardNav class="dash-nav-inline" />
      <div class="top-right">
        <button
          class="top-quick miyo-btn miyo-btn-sm"
          type="button"
          :title="t('projectlist.scratchHint')"
          :aria-label="t('projectlist.quickRequest')"
          @click="showScratch = true"
        >
          <Icon name="send" :size="13" /> <span class="top-quick-label">{{ t('projectlist.quickRequest') }}</span>
        </button>
        <HeaderUpdateTag />
        <span class="miyo-update-wrap">
          <IconButton
            name="settings"
            :size="15"
            :title="hasPendingUpdate ? t('app.updateFound', { v: pendingUpdateVersion() ?? '' }) : t('settings.title')"
            @click="showSettings = true"
          />
        </span>
      </div>
      <WindowControls />
    </header>

    <div class="dash-body">
      <aside class="hub-sidebar" :aria-label="t('projectlist.workspaceSection')">
        <div class="hub-sidebar-scroll">
          <p class="hub-sidebar-label">{{ t('projectlist.workspaceSection') }}</p>
          <button
            class="hub-nav-item"
            :class="{ active: teamFilter === TEAM_ALL }"
            type="button"
            @click="teamFilter = TEAM_ALL"
          >
            <Icon name="folder" :size="14" />
            <span class="hub-nav-name">{{ t('projectlist.allProjects') }}</span>
            <span class="hub-nav-count num">{{ totalProjects }}</span>
          </button>
          <p class="hub-sidebar-label hub-sidebar-label--teams">{{ t('projectlist.teamsSection') }}</p>
          <button
            v-for="team in sidebarTeams"
            :key="team.id"
            class="hub-nav-item"
            :class="{ active: teamFilter === team.id }"
            type="button"
            @click="teamFilter = team.id"
          >
            <span class="team-dot" :class="teamTone(team.id)" aria-hidden="true"></span>
            <span class="hub-nav-name">{{ team.name }}</span>
            <span class="hub-nav-count num">{{ team.count }}</span>
          </button>
          <button class="hub-team-manage" type="button" @click="showTeamMgr = true">
            <Icon name="users" :size="14" /> {{ t('team.manage') }}
          </button>
        </div>
        <div class="hub-asset-card">
          <p class="hub-asset-title">{{ t('projectlist.assetsOverview') }}</p>
          <div class="dash-stats hub-asset-stats">
            <span class="dash-stat" :title="t('projectlist.statApisHint')">
              <b class="num">{{ statText(totalApis) }}</b>
              <span>{{ t('projectlist.statApisShort') }}</span>
            </span>
            <span class="dash-stat" :title="t('projectlist.statScenariosHint')">
              <b class="num">{{ statText(totalScenarios) }}</b>
              <span>{{ t('projectlist.statScenariosShort') }}</span>
            </span>
            <span
              class="dash-stat"
              :title="t('projectlist.statRequestsHint', { ok: requestBreakdown.ok, fail: requestBreakdown.fail })"
            >
              <b class="num">{{ statText(totalRequests) }}</b>
              <span>{{ t('projectlist.statRequestsShort') }}</span>
            </span>
            <button
              v-if="statsError"
              class="stats-retry miyo-btn miyo-btn-sm miyo-btn-danger"
              type="button"
              @click="loadCounts"
            >
              <Icon name="refresh" :size="11" /> {{ t('projectlist.statsRetry') }}
            </button>
          </div>
        </div>
      </aside>
      <main class="dash-main">
        <div v-if="loadError" class="miyo-inline-error" role="alert">
          <span class="miyo-inline-error-text">{{ t('workspace.loadFail', { v: loadError }) }}</span>
          <button class="miyo-btn miyo-btn-sm" type="button" :disabled="loading" @click="load">
            {{ loading ? t('common.retrying') : t('common.retry') }}
          </button>
        </div>

        <template v-else>
          <section class="dash-head">
            <div class="dash-head-copy">
              <h1 class="dash-title">{{ t('projectlist.heading') }}</h1>
              <p class="dash-count num">{{ resultSummary }}</p>
            </div>
            <div class="dash-head-actions">
              <button
                class="miyo-btn miyo-btn-sm"
                type="button"
                :title="t('projectlist.importHint')"
                @click="showImport = true"
              >
                <Icon name="download" :size="13" /> {{ t('projectlist.importProject') }}
              </button>
              <button
                class="miyo-btn miyo-btn-sm miyo-btn-primary"
                type="button"
                @click="showCreate = true"
              >
                <Icon name="plus" :size="14" /> {{ t('projectlist.newProject') }}
              </button>
            </div>
          </section>

          <!-- 最近活动：单行摘要条（默认折叠），有数据时按需展开完整列表 -->
          <section
            v-if="activitiesState !== 'ready' || recentActivities.length"
            class="recent-strip"
            :class="{ open: activitiesOpen }"
          >
            <div class="recent-head">
              <span class="recent-title">
                <Icon name="history" :size="13" /> {{ t('projectlist.recentActivity') }}
              </span>
              <span v-if="activitiesState === 'ready' && recentActivities.length" class="recent-summary">
                {{ activitySummary }}
              </span>
              <span v-else-if="activitiesState === 'ready'" class="recent-summary muted">
                {{ t('projectlist.noActivity') }}
              </span>
              <span class="recent-spacer" />
              <button
                v-if="activitiesState === 'error'"
                class="stats-retry miyo-btn miyo-btn-sm miyo-btn-danger"
                type="button"
                @click="loadActivities"
              >
                <Icon name="refresh" :size="11" /> {{ t('projectlist.activityRetry') }}
              </button>
              <button
                v-if="recentActivities.length"
                class="recent-toggle"
                type="button"
                :aria-expanded="activitiesOpen"
                @click="activitiesOpen = !activitiesOpen"
              >
                {{ activitiesOpen ? t('projectlist.activitiesCollapse') : t('projectlist.activitiesExpand') }}
                <Icon name="chevron-down" :size="12" />
              </button>
            </div>
            <div v-if="activitiesState === 'loading'" class="recent-loading" aria-busy="true">
              <Skeleton width="100%" height="14px" radius="4px" />
            </div>
            <div v-else-if="activitiesState === 'error'" class="recent-error">
              {{ t('projectlist.activityLoadFail') }}
            </div>
            <div v-else-if="activitiesOpen && recentActivities.length" class="timeline recent-timeline">
              <button
                v-for="a in recentActivities"
                :key="a.id"
                class="tl-item"
                type="button"
                :title="a.url"
                @click="enterActivity(a)"
              >
                <span class="tl-badge" :class="methodBadgeTone(actTone(a))">{{ actBadgeText(a) }}</span>
                <span class="tl-main">
                  <span class="tl-line">
                    <span class="tl-name">{{ a.project_name }}</span>
                    <span class="tl-meta">
                      <span class="tl-status" :class="statusCls(a.status)">{{ a.status ?? '—' }}</span>
                      <span v-if="a.duration_ms != null" class="tl-dur num">{{ formatDurationShort(a.duration_ms) }}</span>
                      <span class="tl-time">{{ timeAgo(a.created_at) }}</span>
                    </span>
                  </span>
                  <span class="tl-path mono">
                    <span v-if="a.endpoint_name" class="tl-epname">{{ a.endpoint_name }}</span>
                    <span class="tl-url">{{ activityPath(a) }}</span>
                  </span>
                </span>
              </button>
            </div>
          </section>

          <section class="toolbar">
            <div class="toolbar-left">
              <SearchInput
                ref="searchEl"
                v-model="search"
                size="md"
                class="toolbar-filter"
                :placeholder="t('projectlist.filterPh')"
              >
                <template #append>
                  <kbd v-if="!search" class="toolbar-kbd" aria-hidden="true">⌘K</kbd>
                </template>
              </SearchInput>
              <CustomSelect
                v-model="teamFilter"
                class="toolbar-team"
                size="sm"
                :options="teamFilterOptions"
                pop-auto-width
              />
              <CustomSelect
                v-model="sortBy"
                class="toolbar-sort"
                size="sm"
                :options="sortOptions"
                pop-auto-width
              />
            </div>
            <div class="toolbar-right">
              <div class="view-toggle" role="group" :aria-label="t('projectlist.viewToggle')">
                <button
                  class="vt-btn"
                  :class="{ active: viewMode === 'grid' }"
                  type="button"
                  :title="t('projectlist.viewGrid')"
                  :aria-pressed="viewMode === 'grid'"
                  @click="viewMode = 'grid'"
                >
                  <Icon name="layout-grid" :size="14" />
                </button>
                <button
                  class="vt-btn"
                  :class="{ active: viewMode === 'list' }"
                  type="button"
                  :title="t('projectlist.viewList')"
                  :aria-pressed="viewMode === 'list'"
                  @click="viewMode = 'list'"
                >
                  <Icon name="list" :size="14" />
                </button>
              </div>
              <button v-if="hasActiveFilters" class="clear-btn miyo-btn" type="button" @click="closeFilters">
                <Icon name="x" :size="12" /> {{ t('projectlist.clearFilters') }}
              </button>
              <button class="miyo-btn miyo-btn-sm toolbar-team-manage" type="button" @click="showTeamMgr = true">
                <Icon name="users" :size="13" /> {{ t('team.manage') }}
              </button>
            </div>
          </section>

          <div v-if="filtered.length" ref="groupsEl" class="team-groups">
            <section
              v-for="g in grouped"
              :key="g.team.id"
              class="team-group"
              :class="{ collapsed: isGroupCollapsed(g.team.id) }"
            >
              <header class="team-divider">
                <div class="team-divider-left">
                  <button
                    class="team-collapse"
                    type="button"
                    :title="isGroupCollapsed(g.team.id) ? t('projectlist.expandGroup') : t('projectlist.collapseGroup')"
                    :aria-expanded="!isGroupCollapsed(g.team.id)"
                    @click="toggleTeam(g.team.id)"
                  >
                    <Icon name="chevron-down" :size="13" />
                  </button>
                  <span class="team-dot" :class="teamTone(g.team.id)" aria-hidden="true"></span>
                  <h2 class="team-name">{{ g.team.name }}</h2>
                  <!-- 单团队视角：括号计数；全部分组：等宽胶囊 Badge -->
                  <span class="team-count-text">
                    {{ t('projectlist.teamProjectCount', { n: g.projects.length }) }}
                  </span>
                </div>
                <div class="team-divider-actions">
                  <button
                    class="team-add miyo-btn miyo-btn-sm miyo-btn-ghost"
                    type="button"
                    :title="t('projectlist.teamSyncHint')"
                    @click="openImportForTeam(g.team)"
                  >
                    <Icon name="refresh" :size="12" /> {{ t('projectlist.teamSync') }}
                  </button>
                  <IconButton
                    name="settings"
                    :size="13"
                    :title="t('projectlist.teamSyncConfig')"
                    :label="t('projectlist.teamSyncConfig')"
                    @click="openSyncConfigFor(g.team)"
                  />
                  <button
                    class="team-add miyo-btn miyo-btn-sm miyo-btn-ghost"
                    type="button"
                    :title="t('projectlist.teamQuickAdd')"
                    @click="openCreateForTeam(g.team.id)"
                  >
                    <Icon name="plus" :size="12" /> {{ t('projectlist.teamAdd') }}
                  </button>
                </div>
              </header>
              <div
                class="team-body"
                :class="{ collapsed: isGroupCollapsed(g.team.id) }"
                :inert="isGroupCollapsed(g.team.id) ? true : undefined"
              >
                <div class="team-body-inner">
              <!-- 网格模式：卡片拖拽（仅手动排序） -->
              <div
                v-if="viewMode === 'grid' && g.projects.length"
                class="card-grid team-grid"
                :data-team-id="g.team.id"
              >
                <ProjectCard
                  v-for="p in g.projects"
                  :key="p.id"
                  :project="p"
                  :count="counts[p.id] ?? 0"
                  :scenario-count="scenarioCounts[p.id] ?? 0"
                  :quality="qualityOf(p.id)"
                  :latest="latestEndpoints[p.id] ?? null"
                  :active="isActive(p)"
                  :menu-open="menuOpenId === p.id"
                  :draggable="dragEnabled"
                  @open="onCardOpen(p)"
                  @toggle-menu="toggleMenu(p.id)"
                  @rename="openRename(p)"
                  @duplicate="duplicate(p)"
                  @delete="openDelete(p)"
                />
              </div>
              <!-- 列表模式：紧凑行（名称 / API 数 / 场景数 / 更新时间 / 状态） -->
              <div
                v-else-if="viewMode === 'list' && g.projects.length"
                class="team-list"
                :data-team-id="g.team.id"
              >
                <div class="list-head" aria-hidden="true">
                  <span>{{ t('projectlist.listColName') }}</span>
                  <span>{{ t('projectlist.listColDesc') }}</span>
                  <span class="list-head-num">{{ t('projectlist.listColApis') }}</span>
                  <span class="list-head-num">{{ t('projectlist.listColScenarios') }}</span>
                  <span class="list-head-num">{{ t('projectlist.listColUpdated') }}</span>
                  <span></span>
                </div>
                <ProjectListRow
                  v-for="p in g.projects"
                  :key="p.id"
                  :project="p"
                  :count="counts[p.id] ?? 0"
                  :scenario-count="scenarioCounts[p.id] ?? 0"
                  :quality="qualityOf(p.id)"
                  :active="isActive(p)"
                  :menu-open="menuOpenId === p.id"
                  @open="onCardOpen(p)"
                  @toggle-menu="toggleMenu(p.id)"
                  @rename="openRename(p)"
                  @duplicate="duplicate(p)"
                  @delete="openDelete(p)"
                />
              </div>
              <p v-else-if="!g.projects.length" class="team-empty">
                {{ t('projectlist.teamNoProjects') }}
              </p>
                </div>
              </div>
            </section>
          </div>

          <div v-else-if="loading" class="sk-grid" aria-busy="true" :aria-label="t('common.loading')">
            <div v-for="i in 6" :key="i" class="sk-card">
              <Skeleton width="46px" height="46px" radius="12px" />
              <div class="sk-lines">
                <Skeleton width="55%" height="14px" />
                <Skeleton width="80%" height="12px" />
                <Skeleton width="35%" height="11px" />
              </div>
            </div>
          </div>

          <EmptyState
            v-if="!filtered.length && !loading"
            icon="folder"
            :title="search ? t('projectlist.noMatchTitle') : t('projectlist.emptyTitle')"
            :description="search ? t('projectlist.noMatchHint') : t('projectlist.emptyHint')"
          >
            <button class="miyo-btn miyo-btn-primary" type="button" @click="showCreate = true">
              <Icon name="plus" :size="14" /> {{ t('projectlist.newProject') }}
            </button>
          </EmptyState>
        </template>
      </main>
    </div>

    <ProjectCreateModal v-model:open="showCreate" :preset-team-id="presetTeamId" @created="onCreated" />
    <TeamManageModal v-model:open="showTeamMgr" @changed="onTeamsChanged" />
    <SyncImportDialog
      v-if="importTeam"
      ref="syncImportRef"
      :open="!!importTeam"
      :team-id="importTeam.id"
      :team-name="importTeam.name"
      @update:open="importTeam = null"
      @imported="load"
      @configure="openSyncConfigFor(importTeam)"
    />

    <SyncDialog
      v-if="syncConfigTeam"
      :open="!!syncConfigTeam"
      :project-id="null"
      :project-name="syncConfigTeam.name"
      :team-id="syncConfigTeam.id"
      @update:open="onSyncConfigClosed"
    />

    <ProjectRenameModal :project="renaming" @close="renaming = null" @saved="onRenamed" />

    <ProjectDeleteModal :project="deleting" @close="deleting = null" @deleted="onDeleted" />

    <ScratchRequestModal v-model:open="showScratch" />

    <!-- 仪表板导入：创建新项目承接（区别于工作区内导入到当前项目）；
         拖拽导入时带文件内容直接打开并自动解析 -->
    <ImportDialog
      v-if="showImport"
      mode="new-project"
      :initial-text="droppedText"
      @imported="onImported"
      @close="showImport = false"
    />

    <SettingsDialog v-if="showSettings" @close="showSettings = false" @restored="onRestored" />

    <div
      v-if="dropActive || dropBusy"
      class="drop-overlay"
      :class="{ busy: dropBusy }"
      role="status"
      aria-live="polite"
    >
      <div class="drop-overlay-inner">
        <span v-if="dropBusy" class="drop-spinner" aria-hidden="true"></span>
        <span v-else class="drop-overlay-icon" aria-hidden="true">
          <Icon name="download" :size="26" />
        </span>
        <p class="drop-overlay-text">
          {{ dropBusy ? t('projectlist.dropReading') : t('projectlist.dropActiveHint') }}
        </p>
      </div>
    </div>
  </div>
</template>

<style scoped>
.dash {
  position: relative;
  height: 100%;
  display: flex;
  flex-direction: column;
  background: var(--bg-app);
}

/* ---------- 顶部栏（高度对齐全局顶栏阶梯 44px：PageHeader .miyo-topbar 单源） ---------- */
.dash-top {
  height: var(--topbar-h);
  flex-shrink: 0;
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  padding: 0 12px;
  border-bottom: 1px solid var(--border);
  background: var(--bg-panel);
  cursor: grab;
  user-select: none;
}

/* Windows 自绘窗口控制钮贴窗口右缘（抵消顶栏右内边距） */
.dash-top :deep(.win-controls) {
  margin-right: -12px;
}

.top-brand {
  display: flex;
  align-items: center;
  gap: 9px;
  min-width: 0;
  padding: 4px 8px;
  margin-left: -8px;
  border: none;
  background: none;
  border-radius: var(--radius);
  cursor: pointer;
  transition: background var(--dur) var(--ease);
}
.top-brand:hover {
  background: var(--bg-hover);
}
.top-brand:active {
  background: var(--bg-active);
}

.top-logo {
  width: 28px;
  height: 28px;
  flex-shrink: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  color: var(--text-on-accent);
  border-radius: var(--radius-md);
  background: var(--accent);
}

.top-title {
  font-size: var(--fs-md);
  font-weight: 700;
  color: var(--text-1);
  letter-spacing: 0.01em;
}

.top-tag {
  font-size: var(--fs-xxs);
  color: var(--text-3);
  padding-left: 9px;
  border-left: 1px solid var(--border-strong);
  white-space: nowrap;
}
/* 窄窗口收纳 tagline，给项目标签让位 */
@media (max-width: 1200px) {
  .top-tag {
    display: none;
  }
}

.top-right {
  margin-left: auto;
  display: flex;
  align-items: center;
  gap: 6px;
}
.top-quick {
  flex-shrink: 0;
}
@media (max-width: 1100px) {
  .top-quick-label {
    display: none;
  }
}

/* ---------- 主体：内容区（全宽 + 最大宽度约束，不再有常驻侧栏） ---------- */
.dash-body {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: row;
  background: var(--bg-app);
}

/* ---------- 左侧工作区侧栏：全部项目 / 团队分组 / 资产概览 ---------- */
.hub-sidebar {
  width: 228px;
  flex-shrink: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  padding: 14px 10px 12px;
  border-right: 1px solid var(--border);
  background: var(--bg-panel);
}
.hub-sidebar-scroll {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.hub-sidebar-label {
  margin: 0;
  padding: 6px 10px;
  font-size: var(--fs-xxs);
  font-weight: 600;
  color: var(--text-3);
  letter-spacing: 0.04em;
}
.hub-sidebar-label--teams {
  margin-top: 12px;
}
.hub-nav-item {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
  min-height: 32px;
  padding: 0 10px;
  border: none;
  border-radius: var(--radius-md);
  background: none;
  color: var(--text-2);
  font-family: inherit;
  font-size: var(--fs-sm);
  text-align: left;
  cursor: pointer;
  transition:
    background var(--dur) var(--ease),
    color var(--dur) var(--ease);
}
.hub-nav-item:hover {
  background: var(--bg-hover);
  color: var(--text-1);
}
.hub-nav-item.active {
  background: var(--accent-tint);
  color: var(--text-1);
}
.hub-nav-item.active > svg {
  color: var(--accent);
}
.hub-nav-name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.hub-nav-count {
  flex-shrink: 0;
  font-family: var(--font-mono);
  font-size: var(--fs-xxs);
  color: var(--text-3);
}
.hub-nav-item.active .hub-nav-count {
  color: var(--text-2);
}
.hub-team-manage {
  display: flex;
  align-items: center;
  gap: 8px;
  min-height: 32px;
  margin-top: 4px;
  padding: 0 10px;
  border: none;
  border-radius: var(--radius-md);
  background: none;
  color: var(--text-3);
  font-family: inherit;
  font-size: var(--fs-sm);
  text-align: left;
  cursor: pointer;
  transition:
    background var(--dur) var(--ease),
    color var(--dur) var(--ease);
}
.hub-team-manage:hover {
  background: var(--bg-hover);
  color: var(--text-1);
}
.hub-asset-card {
  margin-top: 10px;
  padding: 12px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--bg-card);
}
.hub-asset-title {
  margin: 0 0 10px;
  font-size: var(--fs-xxs);
  font-weight: 600;
  color: var(--text-3);
}

/* 团队颜色标记：共享类，侧栏与分组标题一致 */
.team-dot {
  width: 8px;
  height: 8px;
  flex-shrink: 0;
  border-radius: 2px;
  background: var(--text-3);
}
.team-dot.tone-0 {
  background: var(--accent);
}
.team-dot.tone-1 {
  background: var(--info);
}
.team-dot.tone-2 {
  background: var(--success);
}
.team-dot.tone-3 {
  background: var(--warning);
}

@media (max-width: 1100px) {
  .hub-sidebar {
    display: none;
  }
  .dash-body {
    flex-direction: column;
  }
}

/* 统一左右内边距；纵向节奏由 flex gap 统一控制（不允许横向滚动）。
   窄窗口收紧内边距，把宽度让给卡片（卡片列数由 --card-min 与容器宽度算出）。 */
.dash-main {
  --dash-pad: 28px;
  --card-min: 236px;
  flex: 1;
  width: 100%;
  max-width: 1440px;
  margin: 0 auto;
  min-width: 0;
  overflow-y: auto;
  overflow-x: hidden;
  padding: 16px var(--dash-pad) 28px;
  display: flex;
  flex-direction: column;
  gap: 12px;
  scroll-behavior: smooth;
}
@media (max-width: 1280px) {
  .dash-main {
    --dash-pad: 22px;
  }
}
@media (max-width: 1024px) {
  .dash-main {
    --dash-pad: 16px;
  }
}
@media (max-width: 720px) {
  .dash-main {
    --dash-pad: 12px;
    --card-min: 210px;
  }
}

/* ---------- 摘要卡片（≥1560px 三列；以下两列 + 快速开始通栏） ----------
   欢迎卡 4 项统计约需 300px 内容宽：三列布局要到内容 ≥470px/列才放得下，
   即窗口 ≥1560（1920/1680 三列；1440/1280/1024 两列 + 通栏快速开始）。 */
.summary-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 16px;
}
@media (max-width: 1560px) {
  .summary-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .summary-grid > :last-child {
    grid-column: 1 / -1;
  }
}
@media (max-width: 860px) {
  .summary-grid {
    grid-template-columns: 1fr;
  }
}

/* ---------- 首页标题区：Projects + 紧凑单行统计 + 主操作 ---------- */
.dash-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px 20px;
  flex-wrap: wrap;
  padding: 2px 0 4px;
}
.dash-head-copy {
  flex: 1 1 420px;
  min-width: 0;
}
.dash-title {
  margin: 0;
  font-size: var(--fs-xl);
  font-weight: 700;
  letter-spacing: -0.01em;
  color: var(--text-1);
  line-height: 1.2;
}
.dash-count {
  margin: 5px 0 0;
  font-size: var(--fs-xs);
  color: var(--text-3);
  white-space: nowrap;
}
.dash-stats {
  display: flex;
  align-items: center;
  gap: 4px 14px;
  flex-wrap: wrap;
  min-width: 0;
}
.dash-stat {
  font-size: var(--fs-xs);
  color: var(--text-3);
  white-space: nowrap;
}
.dash-stat b {
  font-family: var(--font-mono);
  font-weight: 600;
  color: var(--text-1);
  font-variant-numeric: tabular-nums;
}
.hub-asset-stats.dash-stats {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 8px;
  flex-wrap: nowrap;
}
.hub-asset-stats .dash-stat {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 2px;
  font-size: var(--fs-xxs);
  white-space: nowrap;
}
.hub-asset-stats .dash-stat b {
  margin: 0;
  font-size: var(--fs-lg);
  line-height: 1.1;
  color: var(--text-1);
}
.hub-asset-stats .dash-stat > span {
  color: var(--text-3);
}
.hub-asset-stats .stats-retry {
  grid-column: 1 / -1;
  margin: 6px 0 0;
}
.dash-sub {
  margin: 4px 0 0;
  font-size: var(--fs-xs);
  color: var(--text-3);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.dash-head-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
  flex-shrink: 0;
}
/* ---------- 最近活动：单行摘要条（默认折叠，有数据时按需展开） ---------- */
.recent-strip {
  display: flex;
  flex-direction: column;
  min-width: 0;
}
.recent-head {
  display: flex;
  align-items: center;
  gap: 10px;
  min-height: 22px;
  padding: 0 2px;
  min-width: 0;
}
.recent-title {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  flex-shrink: 0;
  font-size: var(--fs-xs);
  font-weight: 600;
  color: var(--text-2);
  white-space: nowrap;
}
.recent-summary {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: var(--fs-xs);
  color: var(--text-3);
}
.recent-summary.muted {
  color: var(--text-3);
}
.recent-spacer {
  flex: 1;
}
.recent-toggle {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  flex-shrink: 0;
  padding: 2px 4px;
  border: none;
  border-radius: var(--radius-sm);
  background: none;
  color: var(--text-3);
  font: inherit;
  font-size: var(--fs-xs);
  cursor: pointer;
}
.recent-toggle:hover {
  color: var(--text-1);
  background: var(--bg-hover);
}
.recent-toggle svg {
  transition: transform var(--dur) var(--ease);
}
.recent-strip.open .recent-toggle svg {
  transform: rotate(180deg);
}
.recent-loading {
  padding: 0 10px 6px;
}
.recent-error {
  padding: 0 10px 6px;
  font-size: var(--fs-xs);
  color: var(--danger);
}
.recent-timeline {
  margin-top: 0;
  padding: 2px 4px 6px;
  border-top: 1px solid var(--border);
}

/* 卡片统一：圆角 / 描边 / 无渐变无投影（hover 仅提亮描边） */
.stat-card {
  display: flex;
  align-items: flex-start;
  gap: 14px;
  padding: 12px 16px;
  border-radius: var(--radius-md);
  border: 1px solid var(--border);
  background: var(--bg-panel);
  transition: border-color var(--dur) var(--ease);
}
.stat-card:hover {
  border-color: var(--border-strong);
}
.recent-card .stat-icon {
  width: 30px;
  height: 30px;
  border-radius: var(--radius);
}
.recent-card .stat-label {
  line-height: 1.6;
}

/* 图标底座：圆角方块 + 分色微光（indigo / violet / amber 三档） */
.stat-icon {
  width: 38px;
  height: 38px;
  flex-shrink: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  border-radius: var(--radius-lg);
  background: var(--accent-tint);
  color: var(--accent);
}
.stat-icon.tint-indigo {
  background: color-mix(in srgb, var(--accent) 13%, transparent);
  color: var(--accent-hover);
}
.stat-icon.tint-violet {
  background: var(--patch-tint);
  color: var(--patch);
}
.stat-icon.tint-amber {
  background: var(--warning-tint);
  color: var(--warning);
}

.stat-body {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
  flex: 1;
}

/* ---- Hero 欢迎语 + 四项统计 ---- */
.hero-greet {
  min-width: 0;
}

.hero-title {
  margin: 0;
  font-size: var(--fs-md);
  font-weight: 700;
  color: var(--text-1);
  letter-spacing: 0.01em;
}

.hero-sub {
  margin: 3px 0 0;
  font-size: var(--fs-xs);
  color: var(--text-3);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.hero-stats {
  display: flex;
  align-items: stretch;
  gap: 10px;
  margin-top: 12px;
}

/* 统计为纯展示：跨项目汇总数没有对应明细页，不可点击（不做按钮，避免误认为入口） */
.hero-stat {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 3px;
  padding: 2px 4px;
}

.hero-divider {
  width: 1px;
  align-self: stretch;
  background: var(--border);
  flex-shrink: 0;
}

/* 大数字：实色（skill：禁止渐变文本做大标题） */
.hero-value {
  font-family: var(--font-mono);
  font-size: 24px;
  font-weight: 700;
  line-height: 1.15;
  font-variant-numeric: tabular-nums;
  color: var(--text-1);
}

.hero-label {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: var(--fs-xxs);
  color: var(--text-2);
  white-space: nowrap;
}

/* 分区小标题：中性小标题（不做全大写/大字距装饰） */
.stat-label {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-size: var(--fs-xs);
  font-weight: var(--fw-semibold);
  line-height: 1.5;
  color: var(--text-2);
}

/* 卡片标题行：标题左，状态/重试右 */
.stat-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  min-height: 16px;
}

.stat-sub {
  font-size: var(--fs-xs);
  color: var(--text-3);
}

/* ---- 最近活动：时间线 + Method Badge（真实请求历史） ---- */
.timeline {
  display: flex;
  flex-direction: column;
  margin-top: 6px;
}

/* 加载中：与行同高的骨架条，避免卡片高度跳变 */
.tl-skeleton {
  display: flex;
  flex-direction: column;
  gap: 6px;
  margin-top: 8px;
}

.tl-item {
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 5px 8px;
  border: none;
  background: none;
  border-radius: var(--radius);
  cursor: pointer;
  font-family: inherit;
  text-align: left;
  transition: background var(--dur) var(--ease);
}
.tl-item:hover {
  background: color-mix(in srgb, var(--accent) 8%, transparent);
}

/* Method Badge：布局尺寸，颜色走共享 methodBadgeTone（未知方法兜底中性） */
.tl-badge {
  flex-shrink: 0;
  width: 42px;
  text-align: center;
  font-family: var(--font-mono);
  font-size: var(--fs-xxs);
  font-weight: 700;
  line-height: 1.2;
  padding: 4px 0;
  border-radius: var(--radius);
  border: 1px solid transparent;
  letter-spacing: 0.03em;
  color: var(--text-3);
  background: var(--bg-hover);
}

.tl-main {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 1px;
}

.tl-line {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
}

.tl-name {
  font-size: var(--fs-xs);
  font-weight: 600;
  color: var(--text-1);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* 右侧元信息：状态码 / 耗时 / 时间 */
.tl-meta {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  flex-shrink: 0;
  font-family: var(--font-mono);
  font-size: var(--fs-xxs);
  color: var(--text-3);
}

/* 状态码语义色（真实请求结果，非模拟） */
.tl-status {
  min-width: 24px;
  text-align: center;
  padding: 1px 5px;
  border-radius: var(--radius-sm);
  font-weight: 700;
  font-variant-numeric: tabular-nums;
  background: var(--bg-hover);
  color: var(--text-2);
}
.tl-status.st-ok {
  color: var(--success);
  background: var(--success-tint);
}
.tl-status.st-warn {
  color: var(--warning);
  background: var(--warning-tint);
}
.tl-status.st-err {
  color: var(--danger);
  background: var(--danger-tint);
}

.tl-dur {
  font-variant-numeric: tabular-nums;
}

.tl-time {
  flex-shrink: 0;
}

/* 第 2 行：接口名（弱化）+ 路径（等宽），超长走省略号 */
.tl-path {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
  font-size: var(--fs-xxs);
  color: var(--text-3);
  line-height: 1.4;
}

.tl-epname {
  flex-shrink: 0;
  max-width: 40%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text-2);
}

/* 分隔点在接口名与路径之间；接口名缺失时路径前不出现孤立的「·」 */
.tl-epname + .tl-url::before {
  content: '·';
  margin-right: 6px;
  color: var(--border-strong);
}

.tl-url {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-family: var(--font-mono);
}

/* ---- 快速开始：紧凑 2×2 操作入口（列内容器上限 460px 防巨条；按钮走全局 miyo-btn 系） ---- */
.quick-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 8px;
  max-width: 460px;
  margin-top: 8px;
}

/* ---------- 拖拽覆盖层：仅文件进入窗口 / 读取中显示 ---------- */
.drop-overlay {
  position: absolute;
  inset: 0;
  z-index: var(--z-dropzone, 100);
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 24px;
  background: color-mix(in srgb, var(--bg-app) 88%, transparent);
  pointer-events: none;
}
.drop-overlay-inner {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
  width: min(420px, 100%);
  padding: 28px 32px;
  border: 1px dashed color-mix(in srgb, var(--accent) 55%, var(--border));
  border-radius: var(--radius-lg);
  background: var(--bg-panel);
  color: var(--text-2);
  text-align: center;
  box-shadow: var(--shadow);
}
.drop-overlay.busy .drop-overlay-inner {
  border-style: solid;
}
.drop-overlay-icon {
  display: inline-flex;
  color: var(--accent);
}
.drop-overlay-text {
  margin: 0;
  font-size: var(--fs-sm);
  color: var(--text-1);
}
.drop-spinner {
  width: 22px;
  height: 22px;
  border: 2px solid var(--accent-tint);
  border-top-color: var(--accent);
  border-radius: 50%;
  animation: drop-spin 0.7s linear infinite;
}
@keyframes drop-spin {
  to {
    transform: rotate(360deg);
  }
}

/* ---------- 工具栏：搜索 / 分组 / 排序 | 计数 | 视图切换 / 清空 / 团队 / 新建 ---------- */
.toolbar {
  display: flex;
  align-items: center;
  gap: 12px;
  flex-wrap: wrap;
}

.toolbar-left {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}
.toolbar-right {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-left: auto;
}
.toolbar-team-manage {
  display: none;
}
@media (max-width: 1100px) {
  .toolbar-team-manage {
    display: inline-flex;
  }
}

/* 结果统计：无筛选弱化展示；筛选中高亮提示当前是子集 */
.toolbar-count {
  font-size: var(--fs-xxs);
  font-family: var(--font-mono);
  color: var(--text-3);
  white-space: nowrap;
}
.toolbar-count.filtered {
  color: var(--accent);
}

/* 视图切换：分段控件（网格 / 列表） */
.view-toggle {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  padding: 2px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--bg-card);
}

.vt-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 32px;
  height: var(--h-sm);
  padding: 0;
  border: none;
  border-radius: var(--radius-md);
  background: none;
  color: var(--text-3);
  cursor: pointer;
  transition:
    background var(--dur) var(--ease),
    color var(--dur) var(--ease);
}
.vt-btn:hover {
  color: var(--text-1);
  background: var(--bg-hover);
}
.vt-btn.active {
  background: var(--accent-tint);
  color: var(--accent);
}

/* .clear-btn 仅存类名作为测试/结构钩子，视觉全部由 miyo-btn 承担 */

/* ⌘K 提示：输入框空时占位显示快捷键，聚焦时隐藏避免抢注意力 */
.toolbar-kbd {
  flex-shrink: 0;
  margin-left: auto;
  padding: 1px 5px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  color: var(--text-3);
  font-family: var(--font-mono);
  font-size: var(--fs-2xxs);
  line-height: 1.4;
}
.toolbar-filter:focus-within .toolbar-kbd {
  display: none;
}

/* 行内重试：视觉走 miyo-btn-sm + miyo-btn-danger，仅保留文本流外边距 */
.stats-retry {
  margin-left: 8px;
}

/* 搜索框：统一 SearchInput，仅保留定宽与工具行同款高度 */
.toolbar-filter {
  width: 240px;
  height: var(--h-lg);
}

/* 分组 / 排序下拉：统一 36px 触发高度 */
.toolbar-team,
.toolbar-sort {
  width: 148px;
}
.toolbar-team :deep(.cs-trigger),
.toolbar-sort :deep(.cs-trigger) {
  height: var(--h-lg);
}

/* 「新建项目」主 CTA 与「团队管理」次按钮的视觉走全局 miyo-btn / miyo-btn-primary */

/* ---------- 项目卡片网格（卡片自身样式见 ProjectCard） ---------- */
/* auto-fill + minmax(var(--card-min), 1fr)：列数按**内容区实际宽度**决定
   （--dash-pad 随窗口收紧，见 .dash-main）：宽屏 4 列、普通桌面 3 列、
   中等窗口 2 列、小屏 1 列。轨道下限用变量而非 auto，避免卡片内 nowrap
   长内容把轨道撑出容器（曾导致横向滚动条、卡片被切出屏幕）。 */
.card-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(min(100%, 290px), 1fr));
  align-items: stretch;
  gap: 12px;
}

/* ---------- 列表模式：紧凑行 ---------- */
.team-list {
  display: flex;
  flex-direction: column;
  margin-top: 2px;
  border-top: 1px solid var(--border);
}

/* 列表列头：与 ProjectListRow 同一列网格，轻量分隔不抢项目名 */
.list-head {
  display: grid;
  grid-template-columns: minmax(140px, 1.1fr) minmax(160px, 2fr) 64px 64px 84px 28px;
  align-items: center;
  gap: 14px;
  min-height: 24px;
  padding: 0 10px;
  font-family: var(--font-mono);
  font-size: var(--fs-xxs);
  color: var(--text-3);
  border-bottom: 1px solid var(--border);
  white-space: nowrap;
}
.list-head-num {
  text-align: right;
}
@media (max-width: 1180px) {
  .list-head {
    grid-template-columns: minmax(130px, 1.1fr) minmax(100px, 1.5fr) 56px 56px 76px 26px;
    gap: 10px;
  }
}
@media (max-width: 900px) {
  .list-head {
    grid-template-columns: minmax(120px, 1fr) minmax(0, 1fr) 52px 26px;
    gap: 8px;
  }
  .list-head > :nth-child(4),
  .list-head > :nth-child(5) {
    display: none;
  }
}

/* ---------- 团队分组：轻量 Divider（无大卡片外壳，网格直接铺在主背景上） ---------- */
.team-groups {
  display: flex;
  flex-direction: column;
  gap: 14px;
}
.team-group {
  display: flex;
  flex-direction: column;
}

/* 折叠动画：grid-template-rows 过渡，折叠时 inert 防止隐藏行仍可聚焦 */
.team-body {
  display: grid;
  grid-template-rows: 1fr;
  transition: grid-template-rows 160ms var(--ease);
}
.team-body.collapsed {
  grid-template-rows: 0fr;
}
.team-body-inner {
  min-height: 0;
  overflow: visible;
}
.team-body.collapsed .team-body-inner {
  overflow: hidden;
}

.team-divider {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 4px 2px;
  margin-top: 0;
  border-bottom: 1px solid color-mix(in srgb, var(--border) 72%, transparent);
}
.team-divider-actions {
  display: flex;
  align-items: center;
  gap: 2px;
  opacity: 1;
}
.team-divider-left {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}
.team-divider .team-dot {
  margin-left: 2px;
}

/* 分组折叠按钮：chevron 旋转反馈 */
.team-collapse {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 20px;
  height: 20px;
  flex-shrink: 0;
  padding: 0;
  border: none;
  border-radius: var(--radius-sm);
  background: none;
  color: var(--text-3);
  cursor: pointer;
  transition:
    background var(--dur) var(--ease),
    color var(--dur) var(--ease);
}
.team-collapse:hover {
  background: var(--bg-hover);
  color: var(--text-1);
}
.team-collapse svg {
  transition: transform var(--dur) var(--ease);
}
.team-group.collapsed .team-collapse svg {
  transform: rotate(-90deg);
}

.team-avatar {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 22px;
  height: 22px;
  flex-shrink: 0;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  color: var(--text-3);
}
.team-name {
  margin: 0;
  font-size: var(--fs-sm);
  font-weight: 700;
  color: var(--text-1);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.team-badge {
  font-size: var(--fs-xxs);
  font-family: var(--font-mono);
  color: var(--text-3);
}
/* 单团队视角的括号计数：纯弱化文本，无胶囊底 */
.team-count-text {
  font-size: var(--fs-xs);
  color: var(--text-3);
}
/* 极简 Ghost「＋ 新建」：视觉走 miyo-btn-sm + miyo-btn-ghost，仅保留 flex 布局职责 */
.team-add {
  flex-shrink: 0;
}
.team-empty {
  margin: 0;
  padding: 4px 0 12px;
  font-size: var(--fs-xs);
  color: var(--text-3);
}

/* ---------- 加载骨架（与卡片网格同列型） ---------- */
.sk-grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(100%, 220px), 280px));
  justify-content: start;
  gap: 10px;
}
.sk-card {
  display: flex;
  align-items: flex-start;
  gap: 12px;
  padding: 12px 14px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-panel);
}
.sk-lines {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding-top: 2px;
}

/* ---------- 拖拽排序 ---------- */
.card-grid :deep(.proj-card) {
  cursor: grab;
}
.card-grid :deep(.proj-card:active) {
  cursor: grabbing;
}

/* 拖拽中元素禁用自身 transform 过渡：SortableJS 独占移动控制，
   否则卡片 hover 缓动与拖拽动画互相干扰（拖动生硬、掉帧）。 */
:global(.sortable-ghost),
:global(.sortable-drag),
:global(.sortable-chosen) {
  transition: none !important;
  will-change: transform;
}

/* ghost：离开后留在网格里的落位槽（与接口树 .tree-row-ghost 同视觉）——
   邻居已平滑挪开腾出的空位，提示「松手会插到这里」。 */
:global(.sortable-ghost) {
  opacity: 0.55 !important;
  background: var(--accent-tint) !important;
  box-shadow: inset 0 0 0 1.5px var(--accent) !important;
  border: 1px solid transparent !important;
  border-radius: var(--radius-lg) !important;
}
:global(.sortable-ghost *) {
  opacity: 0 !important;
  visibility: hidden !important;
}

/* chosen：mousedown 即给原元素反馈（与接口树一致，只换抓取光标，不做缩放） */
:global(.sortable-chosen) {
  cursor: grabbing;
}

/* drag：跟随指针的浮层副本（fallbackOnBody 挂在 body 上，与接口树同视觉） */
:global(.sortable-drag) {
  z-index: var(--z-dropzone);
  opacity: 1 !important;
  border-radius: var(--radius-lg) !important;
  background: var(--bg-elevated) !important;
  border: 1px solid var(--accent) !important;
  box-shadow:
    0 12px 28px rgba(0, 0, 0, 0.55),
    0 0 0 1px var(--accent) !important;
  cursor: grabbing;
}

/* ---------- 空状态（EmptyState 组件撑满主区） ---------- */
.dash-main > :deep(.es),
.dash-main .es {
  flex: 1;
}
</style>
