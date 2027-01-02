/**
 * integration：集成测试视图的应用级状态（路由级单例）。
 *
 * 存在意义：`/projects` ↔ `/integration` 来回切换时视图组件重挂载，
 * 没有 store 快照就会闪骨架屏 / 丢失「上次打开的场景」（同 dashboard
 * store 的防闪模式）。
 *
 * 职责边界：
 * - 项目上下文：独立于 workspace store 的 project（集成测试有自己的项目
 *   选择器），首次进入默认跟随工作区激活项目；
 * - 场景库缓存：listScenarioSummaries 一次 IPC 的结果缓存 + 静默刷新；
 * - 编辑目标：activeScenarioId（null = 列表页）。
 * 执行态（运行 / 进度 / 结果）不在本 store——归 WorkflowEditor 与
 * useScenarioRun，随编辑器实例存在。
 */
import { ref, type Ref } from 'vue'
import { defineStore } from 'pinia'
import { useMiyoApi } from '@/composables/useMiyoApi'
import { useWorkspaceStore } from '@/stores/workspace'
import { reactive } from 'vue'
import type { Project, ScenarioFolder, ScenarioLibraryItem } from '@/types/miyoApi.d'
import type { ScenarioDragState } from '@/domains/integration/components/integration/ScenarioFolderTree.vue'

/** 场景库列表视图状态（搜索 / 筛选 / 排序 / 滚动位置）。
 *  进编辑器再返回不丢（useGoBack 导航规范场景 A 的落实——状态由本 store
 *  承担跨路由存活，返回不重放请求）。 */
export interface ScenarioLibraryViewState {
  search: string
  /** null = 全部分类；'' = 未分类；其余 = 具体分类名。 */
  categoryFilter: string | null
  statusFilter: 'all' | 'ok' | 'fail' | 'none'
  sortBy: 'default' | 'name' | 'recent' | 'updated'
  /** 左侧目录树选中项（null = 全部目录；'' = 未分类；其余 = 目录 id）。 */
  folderFilter: string | null
  /** 筛选「仅收藏」。 */
  favoritesOnly: boolean
  /** 列表 / 卡片视图（默认紧凑列表）。 */
  viewMode: 'list' | 'card'
  /** 展开的目录 id（树展开状态随 store 跨路由存活）。 */
  expandedFolders: string[]
  /** 离开列表时的滚动位置（scrollTop）；projectIdAtScroll 记录归属——
   *  换项目后不恢复旧项目的滚动位置（列表内容已换）。 */
  scrollTop: number
  projectIdAtScroll: string | null
}

export const useIntegrationStore = defineStore('integration', () => {
  const api = useMiyoApi()
  const workspace = useWorkspaceStore()

  // ---------- 项目上下文 ----------
  /** 当前项目（null = 未初始化；初始化时跟随工作区激活项目）。 */
  const projectId = ref<string | null>(null)
  /** 项目选择器数据（全量项目，进入视图时加载一次 + 切换时静默刷新）。 */
  const projects = ref<Project[]>([])

  /** 初始化项目上下文：默认跟随工作区激活项目（store 生命周期内仅一次）。 */
  async function ensureProjectContext(): Promise<string | null> {
    if (projectId.value && projects.value.length) return projectId.value
    try {
      projects.value = await api.getProjects()
    } catch {
      projects.value = []
    }
    if (!projectId.value) {
      projectId.value =
        workspace.project?.id ?? projects.value[0]?.id ?? null
    }
    return projectId.value
  }

  /** 切换项目（选择器；切换后库列表随 watch 刷新）。 */
  function setProject(id: string): void {
    if (projectId.value === id) return
    projectId.value = id
    activeScenarioId.value = null
    selectedScenarioIds.value = []
    libraryRevision.value += 1
  }

  // ---------- 场景库缓存 ----------
  // `as Ref<T>`：UnwrapRef 对该深嵌套类型会触发 TS2589 深度实例化爆炸（运行时行为不变）
  const libraryItems = ref<ScenarioLibraryItem[]>([]) as Ref<ScenarioLibraryItem[]>
  const libraryLoaded = ref(false)
  const libraryLoading = ref(false)
  /** 场景数据版号：任何刷新 / 删除 / 改名后递增，供 QuickSearch 等派生缓存失效。 */
  const libraryRevision = ref(0)
  /** 列表态页签：场景库 / 测试套件（返回列表时保持离开前的页签）。 */
  const listTab = ref<'library' | 'suites' | 'history'>('library')

  /** 场景拖拽负载（列表行 / 目录树叶子 → 目录落点）：列表态与编辑态的
   * 目录树共享同一份（provide/inject 跨不了兄弟组件，放 store）。 */
  const scenarioDrag = reactive<ScenarioDragState>({ kind: null, ids: [] })

  /** 列表视图状态（搜索 / 筛选 / 排序 / 滚动位置；随 store 跨路由存活）。 */
  const libraryView = ref<ScenarioLibraryViewState>({
    search: '',
    categoryFilter: null,
    statusFilter: 'all',
    sortBy: 'default',
    folderFilter: null,
    favoritesOnly: false,
    viewMode: 'list',
    expandedFolders: [],
    scrollTop: 0,
    projectIdAtScroll: null,
  })

  // ---------- 业务目录 ----------
  const folders = ref<ScenarioFolder[]>([]) as Ref<ScenarioFolder[]>
  /** 批量选择（列表多选；离开列表 / 切项目清空）。 */
  const selectedScenarioIds = ref<string[]>([])

  /** 加载业务目录（与场景库并行；静默刷新不清空）。 */
  let folderSeq = 0
  async function loadFolders(silent = false): Promise<void> {
    const pid = projectId.value
    if (!pid) {
      folderSeq++
      folders.value = []
      return
    }
    const seq = ++folderSeq
    try {
      const list = await api.listScenarioFolders(pid)
      if (seq !== folderSeq || projectId.value !== pid) return
      folders.value = list
    } catch {
      if (seq !== folderSeq || projectId.value !== pid) return
      if (!silent) folders.value = []
    }
  }

  /** 场景库 + 目录一起刷新（新建 / 移动 / 删除后统一入口）。 */
  async function refreshLibrary(): Promise<void> {
    await Promise.all([loadLibrary(true), loadFolders(true)])
  }

  function selectScenarios(ids: string[]): void {
    selectedScenarioIds.value = ids
  }

  function clearSelection(): void {
    selectedScenarioIds.value = []
  }

  /**
   * 加载场景库。`silent` = 后台刷新（已有缓存时不清空，列表不闪骨架）。
   * 序号仲裁：并发（快速切项目 / 静默刷新撞上整拉）时只有最新一次能落
   * 结果与 loading——旧请求的迟到响应与 finally 一律丢弃。
   */
  let loadSeq = 0
  async function loadLibrary(silent = false): Promise<void> {
    const pid = projectId.value
    if (!pid) {
      loadSeq++
      libraryItems.value = []
      libraryLoaded.value = true
      libraryLoading.value = false
      return
    }
    const seq = ++loadSeq
    if (!silent) libraryLoading.value = true
    try {
      const items = await api.listScenarioSummaries(pid)
      if (seq !== loadSeq || projectId.value !== pid) return // 竞态：已发起新加载 / 已切项目
      libraryItems.value = items
      libraryLoaded.value = true
      libraryRevision.value += 1
    } catch {
      if (seq !== loadSeq || projectId.value !== pid) return
      if (!libraryLoaded.value) {
        libraryItems.value = []
        libraryLoaded.value = true
      }
    } finally {
      if (seq === loadSeq) libraryLoading.value = false
    }
  }

  // ---------- 编辑目标 ----------
  /** 当前编辑的场景 id（null = 列表页）。 */
  const activeScenarioId = ref<string | null>(null)
  /** 待直达的运行历史 id（列表「执行历史」入口 → 编辑器打开结果视图）。 */
  const pendingRunId = ref<string | null>(null)

  function openScenario(id: string): void {
    activeScenarioId.value = id
  }

  /** 从列表直达某次运行的结果视图。 */
  function openScenarioRun(id: string, runId: string): void {
    pendingRunId.value = runId
    activeScenarioId.value = id
  }

  /** 取走待直达 runId（编辑器消费一次）。 */
  function takePendingRun(): string | null {
    const v = pendingRunId.value
    pendingRunId.value = null
    return v
  }

  function backToLibrary(): void {
    activeScenarioId.value = null
  }

  /** 场景删除 / 移出后清编辑态，避免编辑器悬挂在已删除实体上。 */
  function forgetScenario(id: string): void {
    if (activeScenarioId.value === id) activeScenarioId.value = null
    libraryItems.value = libraryItems.value.filter((s) => s.id !== id)
    selectedScenarioIds.value = selectedScenarioIds.value.filter((x) => x !== id)
    libraryRevision.value += 1
  }

  /** 显式让外部派生缓存失效（改名 / 移动 / 导入等 action 可统一调用）。 */
  function invalidateLibraryCache(): void {
    libraryRevision.value += 1
  }

  return {
    projectId,
    projects,
    libraryItems,
    libraryLoaded,
    libraryLoading,
    libraryRevision,
    listTab,
    libraryView,
    scenarioDrag,
    folders,
    selectedScenarioIds,
    activeScenarioId,
    pendingRunId,
    openScenarioRun,
    takePendingRun,
    ensureProjectContext,
    setProject,
    loadLibrary,
    loadFolders,
    refreshLibrary,
    selectScenarios,
    clearSelection,
    openScenario,
    backToLibrary,
    forgetScenario,
    invalidateLibraryCache,
  }
})
