/**
 * Java Debug 2.0 Attach store：本地 JVM 进程发现 → Attach → 类 / Bean / 方法
 * 发现 → 受控调用。与 v1 runtime store（javaDebug.ts）并行存在——JavaDebugView
 * 按 mode 切换两种工作台；历史共用 java_invocations（attach 会话有对应
 * java_projects 行，projectId 按 attach_pid 解析）。
 *
 * 归一策略：Agent 协议数据在 store 内映射为 v1 形状（JavaClassInfo /
 * JavaMethodInfo / JavaInvokeResponse），JavaClassBrowser / JavaMethodPanel /
 * JavaResultPanel / JavaHistoryDrawer 全部原样复用——差异点（风险分级、
 * 实例解析、consent）以独立状态暴露给视图层。
 */
import { computed, ref, watch } from 'vue'
import { defineStore } from 'pinia'
import { invoke as tauriInvoke } from '@tauri-apps/api/core'
import { useMiyoApi } from '@/composables/useMiyoApi'
import { useLocaleStore } from '@/stores/locale'
import { useToast } from '@/composables/useToast'
import { errorText } from '@/utils/errorText'
import { defaultArgFor, mergeArgs } from '@/domains/java-debug/utils/argsSkeleton'
import {
  buildParamTemplate,
  compatibleMethods,
  isRequiredParam,
  parseType,
} from '@/domains/java-debug/utils/paramEditor'
import {
  classifyAttachError,
  type AttachConnectionState,
  type AttachFailure,
} from '@/domains/java-debug/utils/attachError'
import { createPollingTask } from '@/domains/java-debug/utils/polling'
import {
  dedupeMethodRefs,
  FAVORITE_METHODS_KEY,
  FAVORITE_METHODS_LIMIT,
  mergeMethodRefs,
  RECENT_METHODS_KEY,
  RECENT_METHODS_LIMIT,
  refFromAgent,
  refFromJava,
  sanitizeStoredMethodRefs,
  type MethodRef,
} from '@/domains/java-debug/utils/methodBrowser'
import type {
  JavaAgentClassItem,
  JavaAgentClassMeta,
  JavaAgentConstructorInfo,
  JavaAgentInvokeResponse,
  JavaAgentMethodInfo,
  JavaAttachSessionSnapshot,
  JavaBeanInfo,
  JavaClassCategory,
  JavaClassInfo,
  JavaClassStats,
  JavaMethodInfo,
  JavaProcessInfo,
  JavaProcessListSummary,
  JavaSpringStatus,
  JavaTypeSchema,
} from '@/types/miyoApi'

/** 参数模板（任务四：保存常用参数配置，按方法签名兼容复用）。 */
export interface JavaParamTemplate {
  id: string
  name: string
  method_id: string
  class_name: string
  method_name: string
  signature: string
  param_types: string[]
  args: unknown[]
  created_at: string
}

/** 兼容方法条目（复制其他方法的兼容参数）。 */
export interface CompatibleParamMethod {
  method_id: string
  method_name: string
  signature: string
  args: unknown[]
}

/** attach 方法 → v1 方法形状（JavaMethodPanel 复用）。 */
export function normalizeMethod(m: JavaAgentMethodInfo): JavaMethodInfo {
  return {
    method_id: m.method_id,
    class_name: m.class_name,
    method_name: m.method_name,
    signature: m.signature,
    return_type: m.return_type,
    return_generic: m.return_generic,
    params: m.params.map((p) => ({
      name: p.name,
      type_name: p.type,
      generic_type: p.generic,
      required: isRequiredParam({
        name: p.name,
        type_name: p.type,
        generic_type: p.generic,
        required: p.primitive,
        annotations: p.annotations,
      }),
      inferred_name: p.inferred_name ?? undefined,
      annotations: p.annotations && p.annotations.length > 0 ? p.annotations : undefined,
    })),
    static_method: m.static,
    visibility: m.visibility,
    overloaded: m.overloaded,
    declaring_class: m.declaring_class,
    annotations: m.annotations ?? [],
  }
}

/** Agent 类行 → v1 类形状（JavaClassBrowser 复用）。 */
export function normalizeClass(item: JavaAgentClassItem): JavaClassInfo {
  return {
    class_name: item.name,
    package_name: item.package_name,
    simple_name: item.simple_name,
    method_count: -1,
    bean_name: item.bean_name ?? null,
    category: item.category,
    role: item.role,
    category_evidence: item.source?.evidence,
  }
}

export const useJavaAttachStore = defineStore('javaAttach', () => {
  const api = useMiyoApi()
  const t = useLocaleStore().t
  const toast = useToast()
  const IPC_PREFIX = 'plugin:miyo|'

  // ---------- 进程发现 ----------
  const summary = ref<JavaProcessListSummary | null>(null)
  const processes = computed<JavaProcessInfo[]>(() => summary.value?.processes ?? [])
  const processSearch = ref('')
  const autoRefresh = ref(true)
  const scanning = ref(false)
  /** 是否完成过至少一次扫描（区分「首次扫描中」与「已扫描但空闲」）。 */
  const hasScanned = ref(false)
  /** 最近一次扫描失败原因（扫描本身失败，不等于 attach 失败）。 */
  const lastScanError = ref<string | null>(null)
  /** 进程列表里高亮的选中项（未连接也会选中，用于查看详情）。 */
  const selectedPid = ref<number | null>(null)
  /** 最近一次 attach 失败（分类后的明确原因）。 */
  const lastAttachError = ref<AttachFailure | null>(null)
  /** 最近一次尝试 attach 的 pid（失败后「重试连接」用）。 */
  const lastFailedPid = ref<number | null>(null)
  /** 最近一次主动断开 / 进程退出的 pid（区别于「从未连接」）。 */
  const lastDisconnectedPid = ref<number | null>(null)
  /** 断开原因（进程退出时保留分类，用户主动断开时为空）。 */
  const lastDisconnectError = ref<AttachFailure | null>(null)
  /** 当前已连接进程的扫描快照（进程列表里消失后仍可用于展示目标信息）。 */
  const lastAttachedProcess = ref<JavaProcessInfo | null>(null)
  /** 项目线索（项目名 / 已保存方法类名），用于识别可能属于当前项目的进程。 */
  const projectHints = ref<string[]>([])

  const filteredProcesses = computed(() => {
    const raw = processSearch.value.trim().toLowerCase()
    if (!raw) return processes.value
    // 支持「PID 123」「pid:123」写法：剥离前缀后按精确 pid 匹配
    const pidTerm = raw.replace(/^pid[\s:#-]*/, '')
    const numeric = Number(pidTerm)
    return processes.value.filter((p) => {
      if (pidTerm !== '' && !Number.isNaN(numeric) && p.pid === numeric) return true
      return (
        p.display_name.toLowerCase().includes(raw) ||
        p.main_class.toLowerCase().includes(raw) ||
        p.command_line.toLowerCase().includes(raw) ||
        (p.working_dir ?? '').toLowerCase().includes(raw) ||
        p.java_version.toLowerCase().includes(raw) ||
        String(p.pid).includes(raw)
      )
    })
  })

  /** 可能属于当前项目的进程 pid 集合（按项目名 / 已保存方法类名匹配）。 */
  const likelyProjectPids = computed<Set<number>>(() => {
    const hints = projectHints.value
    const out = new Set<number>()
    if (hints.length === 0) return out
    for (const p of processes.value) {
      const hay = `${p.display_name} ${p.main_class} ${p.command_line} ${p.working_dir ?? ''} ${p.java_executable}`.toLowerCase()
      if (hints.some((h) => hay.includes(h.toLowerCase()))) out.add(p.pid)
    }
    return out
  })

  function setProjectHints(hints: string[]): void {
    const cleaned = [...new Set(hints.map((h) => h.trim()).filter((h) => h.length >= 3))]
    projectHints.value = cleaned
  }

  // ---------- 最近连接记忆 ----------
  const RECENT_KEY = 'miyo.javaAttach.recent'

  interface RecentConnection {
    pid: number
    displayName: string
    mainClass: string
    javaVersion: string
    at: number
  }

  function loadRecent(): RecentConnection | null {
    try {
      const raw = localStorage.getItem(RECENT_KEY)
      if (!raw) return null
      const parsed = JSON.parse(raw) as Partial<RecentConnection>
      if (typeof parsed?.pid !== 'number') return null
      return {
        pid: parsed.pid,
        displayName: typeof parsed.displayName === 'string' ? parsed.displayName : '',
        mainClass: typeof parsed.mainClass === 'string' ? parsed.mainClass : '',
        javaVersion: typeof parsed.javaVersion === 'string' ? parsed.javaVersion : '',
        at: typeof parsed.at === 'number' ? parsed.at : 0,
      }
    } catch {
      return null
    }
  }

  const recentConnection = ref<RecentConnection | null>(loadRecent())
  const recentProcess = computed(() => {
    const pid = recentConnection.value?.pid
    if (pid == null) return null
    return processes.value.find((p) => p.pid === pid) ?? null
  })

  function rememberRecent(
    pid: number,
    proc: JavaProcessInfo | null,
    snapshot: JavaAttachSessionSnapshot,
  ): void {
    const rec: RecentConnection = {
      pid,
      displayName: proc?.display_name || `PID ${pid}`,
      mainClass: proc?.main_class ?? '',
      javaVersion: snapshot.handshake.java_version || proc?.java_version || '',
      at: Date.now(),
    }
    recentConnection.value = rec
    try {
      localStorage.setItem(RECENT_KEY, JSON.stringify(rec))
    } catch {
      // localStorage 不可用：退化为会话内存
    }
  }

  function forgetRecent(): void {
    recentConnection.value = null
    try {
      localStorage.removeItem(RECENT_KEY)
    } catch {
      // 忽略
    }
  }

  // ---------- Attach 组件（agent / launcher jar）自动获取 ----------

  interface JavaComponentItem {
    name: string
    present: boolean
    path: string | null
    download_url: string
  }
  interface JavaComponentStatus {
    ready: boolean
    base_dir: string
    items: JavaComponentItem[]
  }

  const componentStatus = ref<JavaComponentStatus | null>(null)
  const componentsDownloading = ref(false)

  /** 查询组件状态（幂等）。 */
  async function loadComponentStatus(): Promise<JavaComponentStatus | null> {
    try {
      componentStatus.value = await tauriInvoke<JavaComponentStatus>(
        `${IPC_PREFIX}java_component_status`,
      )
      return componentStatus.value
    } catch {
      componentStatus.value = null
      return null
    }
  }

  /** 下载缺失组件（后端 sha256 校验 + 原子落盘；成功后刷新进程诊断）。 */
  async function downloadComponents(): Promise<boolean> {
    componentsDownloading.value = true
    try {
      componentStatus.value = await tauriInvoke<JavaComponentStatus>(
        `${IPC_PREFIX}java_component_download`,
      )
      // 组件就绪后刷新进程诊断（launcher_ready 变化）
      void loadProcesses()
      return componentStatus.value.ready
    } catch (e) {
      toast.error(t('java2.componentsDownloadFailed'), { message: errorText(e) })
      return false
    } finally {
      componentsDownloading.value = false
    }
  }

  /** 组件缺失 → 自动下载（插件激活时调用；幂等，已就绪零开销）。 */
  async function ensureComponents(): Promise<void> {
    const status = await loadComponentStatus()
    if (status && !status.ready && !componentsDownloading.value) {
      void downloadComponents()
    }
  }

  // 扫描单飞：手动刷新与 5s 自动轮询可能同时触发（挂载即刷 + 定时器首拍），
  // 慢 IPC 下重叠会让 sessions 快照互相覆盖；这里复用同一个在途 Promise。
  let scanPromise: Promise<JavaProcessListSummary | null> | null = null
  let foregroundScans = 0

  function syncScanning(): void {
    scanning.value = foregroundScans > 0
  }

  /**
   * 扫描本机 Java 进程（扫描失败不抛——记录 lastScanError，诊断交给 summary.hints）。
   * background=true 来自自动轮询：不切换全局 scanning，避免每 5s 让列表闪一次加载态。
   */
  async function loadProcesses(options: { background?: boolean } = {}): Promise<JavaProcessListSummary | null> {
    const foreground = options.background !== true
    if (foreground) foregroundScans++
    syncScanning()
    if (scanPromise) {
      try {
        return await scanPromise
      } finally {
        if (foreground) {
          foregroundScans = Math.max(0, foregroundScans - 1)
          syncScanning()
        }
      }
    }
    const task = (async (): Promise<JavaProcessListSummary | null> => {
      try {
        const next = await api.javaDiscoverProcesses()
        summary.value = next
        lastScanError.value = null
        // 会话快照补齐：**只按后端会话表回填，不按扫描结果的 attached 回填**。
        //
        // 旧实现见「attached=true 且本地无会话 → 拉 sessions 并写回」，这会在
        // 断开瞬间出问题：detach() 已移除本地会话，但这一轮扫描结果还是断开前的
        // 快照（attached=true），于是把 pid 重新塞回 sessions，界面上「已连接」
        // 复活（真实反馈：点了断开，左侧仍是已连接）。
        // 现在一律以 javaAttachSessions() 为真相来源，扫描结果不参与会话重建。
        const all = (await api.javaAttachSessions()) ?? []
        const live = new Set(all.map((s) => s.pid))
        const prevActive = activePid.value
        for (const snap of all) sessions.value.set(snap.pid, snap)
        // 后端已经没有的会话，本地也清掉（防止轮询间隔内残留）
        for (const pid of [...sessions.value.keys()]) {
          if (!live.has(pid)) sessions.value.delete(pid)
        }
        // 目标进程退出 / 会话被心跳回收 → 及时把连接状态切到「连接失败（进程已退出）」
        if (prevActive != null) {
          const sessionAlive = live.has(prevActive)
          const processAlive = next.processes.some((p) => p.pid === prevActive)
          if (!sessionAlive || !processAlive) {
            activePid.value = null
            if (selectedPid.value === prevActive) selectedPid.value = null
            lastAttachedProcess.value = null
            resetDiscovery()
            // 曾经连接过但目标消失：这是「连接断开」，不是首次「连接失败」。
            lastAttachError.value = null
            lastFailedPid.value = null
            lastDisconnectedPid.value = prevActive
            lastDisconnectError.value = { kind: 'process_exited', detail: `PID ${prevActive}` }
          }
        }
        hasScanned.value = true
        return summary.value
      } catch (e) {
        lastScanError.value = errorText(e)
        return null
      }
    })()
    scanPromise = task
    try {
      return await task
    } finally {
      scanPromise = null
      if (foreground) {
        foregroundScans = Math.max(0, foregroundScans - 1)
        syncScanning()
      }
    }
  }

  /** 5s 自动刷新：单飞 + 页面隐藏暂停 + 可见补刷；后台扫描不闪 loading。 */
  const processPolling = createPollingTask(() => loadProcesses({ background: true }), 5_000)

  function stopAutoRefresh(): void {
    processPolling.stop()
  }

  /** 自动刷新开关（attach 工作台挂载时开启）。 */
  function setAutoRefresh(on: boolean): void {
    autoRefresh.value = on
    stopAutoRefresh()
    if (on) processPolling.start()
  }

  watch(autoRefresh, (on) => {
    if (!on) stopAutoRefresh()
  })

  // ---------- Attach 会话 ----------
  const sessions = ref<Map<number, JavaAttachSessionSnapshot>>(new Map())
  const activePid = ref<number | null>(null)
  const attachingPid = ref<number | null>(null)

  const activeSession = computed(() =>
    activePid.value != null ? (sessions.value.get(activePid.value) ?? null) : null,
  )
  const attached = computed(() => activePid.value != null && sessions.value.has(activePid.value))

  /** pid → Agent 监听端口（会话快照透传；未连接进程不出现在本表）。 */
  const sessionPorts = computed<Record<number, number | null>>(() => {
    const out: Record<number, number | null> = {}
    for (const [pid, session] of sessions.value) out[pid] = session.port ?? null
    return out
  })

  /** 当前连接进程的扫描快照（已连接时优先取实时列表，列表里消失则用 attach 时快照）。 */
  const activeProcess = computed<JavaProcessInfo | null>(() => {
    if (activePid.value == null) return null
    const fromList = processes.value.find((p) => p.pid === activePid.value)
    if (fromList) return fromList
    if (lastAttachedProcess.value?.pid === activePid.value) return lastAttachedProcess.value
    return null
  })

  /**
   * 连接状态机：顶部统一连接条的唯一事实来源。
   *
   * 优先级：已连接 → 正在连接 → 扫描失败 → 连接断开 → 连接失败 / 不支持
   * → 首次扫描中 → 未连接。扫描失败与连接断开互不覆盖，首次进入也绝不会
   * 被误标成「连接断开」。
   */
  const connectionState = computed<AttachConnectionState>(() => {
    if (attached.value) return 'connected'
    if (attachingPid.value != null) return 'connecting'
    if (lastScanError.value) return 'scan_failed'
    if (lastDisconnectedPid.value != null) return 'disconnected'
    if (lastAttachError.value) {
      return lastAttachError.value.kind === 'unsupported' ? 'unsupported' : 'failed'
    }
    if (scanning.value && !hasScanned.value) return 'scanning'
    return 'idle'
  })

  /** 选中进程（清掉上一次失败提示，避免旧错误一直挂在新选择上）。 */
  function selectProcess(pid: number | null): void {
    selectedPid.value = pid
    if (pid !== lastFailedPid.value) lastAttachError.value = null
  }

  function clearAttachError(): void {
    lastAttachError.value = null
    lastFailedPid.value = null
  }

  /** attach 目标（UI 必须先经 JavaAttachConfirmDialog 二次确认再调用）。 */
  async function attach(pid: number): Promise<boolean> {
    attachingPid.value = pid
    lastAttachError.value = null
    lastFailedPid.value = null
    // 重连开始后不再挂「连接断开」状态；失败会落到 failed / unsupported。
    lastDisconnectedPid.value = null
    lastDisconnectError.value = null
    try {
      const snapshot = await api.javaAttachProcess(pid)
      sessions.value.set(pid, snapshot)
      activePid.value = pid
      selectedPid.value = pid
      lastAttachedProcess.value = processes.value.find((p) => p.pid === pid) ?? null
      rememberRecent(pid, lastAttachedProcess.value, snapshot)
      void loadSpringStatus()
      await loadClasses()
      return true
    } catch (e) {
      lastAttachError.value = classifyAttachError(e)
      lastFailedPid.value = pid
      return false
    } finally {
      attachingPid.value = null
    }
  }

  /** 断开连接（Agent 服务继续运行；重连无需重新注入）。 */
  async function detach(pid: number): Promise<void> {
    await api.javaDetachProcess(pid)
    sessions.value.delete(pid)
    if (activePid.value === pid) {
      activePid.value = null
      lastAttachedProcess.value = null
      clearAttachError()
      lastDisconnectedPid.value = pid
      lastDisconnectError.value = null
      resetDiscovery()
    }
    // 主动刷新进程列表：自动刷新关闭时也要立刻反映「已断开」，
    // 不能只依赖 5s 轮询（实测：断开后左侧仍显示已连接）
    void loadProcesses()
  }

  /** 卸载 Agent（诚实语义：已加载的类无法卸载，随 JVM 退出回收）。 */
  async function unloadAgent(pid: number): Promise<void> {
    await api.javaUnloadAgent(pid)
    sessions.value.delete(pid)
    if (activePid.value === pid) {
      activePid.value = null
      lastAttachedProcess.value = null
      clearAttachError()
      lastDisconnectedPid.value = pid
      lastDisconnectError.value = null
      resetDiscovery()
    }
  }

  function resetDiscovery(): void {
    classLoadToken++
    classes.value = []
    classTotal.value = 0
    classStats.value = null
    classLaunch.value = null
    classSearch.value = ''
    activeClassName.value = null
    activeMethodId.value = null
    methods.value = []
    agentMethods.value = []
    activeAgentMethod.value = null
    methodCache.value = {}
    classMetaCache.value = {}
    typeSchemas.value = {}
    schemaLoading.value = {}
    pendingSchemas.clear()
    methodLoadingKeys.value = {}
    pendingMethodLoads.clear()
    beans.value = []
    springStatus.value = null
    lastResponse.value = null
    constructorIndex.value = null
    constructorArgsJson.value = '[]'
    lastInvokeError.value = null
  }

  // ---------- 类 / 方法发现 ----------
  const classes = ref<JavaClassInfo[]>([])
  const classSearch = ref('')
  const classTotal = ref(0)
  const classesLoading = ref(false)
  const classesLoadingMore = ref(false)
  /** 分类统计（业务 / Bean / 依赖 / JDK / 未识别）。 */
  const classStats = ref<JavaClassStats | null>(null)
  /** 分类证据摘要（启动信息 / 应用目录 / Bean 数）。 */
  const classLaunch = ref<Record<string, unknown> | null>(null)
  /** 类别筛选（空 = 默认：业务类 + Spring Bean）。 */
  const categoryFilter = ref<JavaClassCategory[]>([])
  /** 包名前缀筛选（多形态：`com.foo, com.bar.*`）。 */
  const packageFilter = ref('')
  /** 高级浏览：显示第三方依赖。 */
  const includeDependencies = ref(false)
  const includeJdk = ref(false)
  /** 用户配置的业务包前缀（分类弱证据；持久化）。 */
  const businessPackages = ref<string[]>(loadBusinessPackages())
  /** 每页条数（滚动到底增量加载）。 */
  const CLASS_PAGE_SIZE = 300
  const classHasMore = computed(() => classes.value.length < classTotal.value)
  const activeClassName = ref<string | null>(null)
  const methods = ref<JavaMethodInfo[]>([])
  /** 原始 agent 方法（风险分级 / param_types；未归一）。 */
  const agentMethods = ref<JavaAgentMethodInfo[]>([])
  const methodsLoading = ref(false)
  const activeMethodId = ref<string | null>(null)

  /** 当前原始方法（含风险分级 / 实例提示；v1 形状并存）。 */
  const activeAgentMethod = ref<JavaAgentMethodInfo | null>(null)
  const activeMethod = computed(() => activeMethodId.value != null
    ? (methods.value.find((m) => m.method_id === activeMethodId.value) ?? null)
    : null)

  // ---------- 方法浏览器：方法缓存 / 方法级收藏 / 最近使用 ----------

  /**
   * 方法缓存（className → 方法列表）：类展开 / 搜索都复用同一份结果。
   *
   * 懒加载 + 结果缓存 + 在途去重：同一类并发请求只发一次 IPC；刷新时按类
   * 强制重取（增量刷新单个类），切进程 / 断开时整体失效。
   */
  const methodCache = ref<Record<string, JavaAgentMethodInfo[]>>({})
  /** 类级元信息缓存（构造器 / 参数适配器目录 / 接口 / 抽象标记）。 */
  const classMetaCache = ref<Record<string, JavaAgentClassMeta>>({})
  const methodLoadingKeys = ref<Record<string, boolean>>({})
  const pendingMethodLoads = new Map<string, Promise<JavaAgentMethodInfo[]>>()

  function dedupeAgentMethods(list: JavaAgentMethodInfo[]): JavaAgentMethodInfo[] {
    const seen = new Set<string>()
    const out: JavaAgentMethodInfo[] = []
    for (const method of list) {
      if (!method?.method_id || seen.has(method.method_id)) continue
      seen.add(method.method_id)
      out.push(method)
    }
    return out
  }

  /** 加载某类方法（缓存命中直接返回；并发请求复用同一 Promise；force 强制重取）。 */
  async function loadClassMethods(
    className: string,
    force = false,
  ): Promise<JavaAgentMethodInfo[]> {
    if (!className || activePid.value == null) return []
    if (!force) {
      const cached = methodCache.value[className]
      if (cached) return cached
      const inflight = pendingMethodLoads.get(className)
      if (inflight) return inflight
    }
    const pid = activePid.value
    methodLoadingKeys.value = { ...methodLoadingKeys.value, [className]: true }
    const task = api
      .javaAgentMethods(pid, className)
      .then((result) => {
        const list = dedupeAgentMethods(result?.methods ?? [])
        if (activePid.value === pid) {
          methodCache.value = { ...methodCache.value, [className]: list }
          classMetaCache.value = {
            ...classMetaCache.value,
            [className]: {
              constructors: result?.constructors ?? [],
              param_adapters: result?.param_adapters ?? [],
              can_instantiate: result?.can_instantiate ?? false,
              proxy: result?.proxy ?? false,
              is_interface: result?.is_interface ?? false,
              is_abstract: result?.is_abstract ?? false,
              is_enum: result?.is_enum ?? false,
            },
          }
        }
        return list
      })
      .catch(() => [])
      .finally(() => {
        pendingMethodLoads.delete(className)
        if (methodLoadingKeys.value[className]) {
          const next = { ...methodLoadingKeys.value }
          delete next[className]
          methodLoadingKeys.value = next
        }
      })
    pendingMethodLoads.set(className, task)
    return task
  }

  // ---------- 类型结构 schema（任务四：对象构造模式 / 复杂参数分类） ----------
  /** 类型名 → schema 缓存（class.detail 返回；断连 / 换进程清空）。 */
  const typeSchemas = ref<Record<string, JavaTypeSchema>>({})
  const schemaLoading = ref<Record<string, boolean>>({})
  const pendingSchemas = new Map<string, Promise<JavaTypeSchema | null>>()

  const BUILTIN_TYPE_SIMPLE = new Set([
    'byte', 'short', 'int', 'long', 'float', 'double', 'boolean', 'char', 'void',
    'Byte', 'Short', 'Integer', 'Long', 'Float', 'Double', 'Boolean', 'Character', 'Void',
    'String', 'CharSequence', 'Object', 'Number', 'BigDecimal', 'BigInteger',
    'Date', 'Timestamp', 'LocalDate', 'LocalDateTime', 'LocalTime', 'Instant',
    'ZonedDateTime', 'OffsetDateTime', 'OffsetTime', 'Duration', 'Period',
    'List', 'ArrayList', 'LinkedList', 'Collection', 'Iterable', 'Set', 'HashSet',
    'LinkedHashSet', 'TreeSet', 'SortedSet', 'Queue', 'Deque', 'Map', 'HashMap',
    'LinkedHashMap', 'TreeMap', 'ConcurrentHashMap', 'JSONObject', 'Optional',
  ])

  function needsTypeSchema(typeName: string): boolean {
    const parsed = parseType(typeName)
    return !BUILTIN_TYPE_SIMPLE.has(parsed.raw) && !BUILTIN_TYPE_SIMPLE.has(parsed.simple)
  }

  /** 加载类型结构 schema（缓存 + 在途去重；失败返回 null，不阻塞编辑）。 */
  async function ensureTypeSchema(typeName: string, prefetchDepth = 0): Promise<JavaTypeSchema | null> {
    const name = (typeName || '').trim()
    if (!name || activePid.value == null) return null
    const cached = typeSchemas.value[name]
    if (cached) return cached
    const inflight = pendingSchemas.get(name)
    if (inflight) return inflight
    if (typeof api.javaAgentClassDetail !== 'function') return null
    const pid = activePid.value
    schemaLoading.value = { ...schemaLoading.value, [name]: true }
    const task = api
      .javaAgentClassDetail(pid, name)
      .then((detail) => {
        const schema = (detail as { schema?: JavaTypeSchema })?.schema ?? null
        if (schema && activePid.value === pid) {
          const next: Record<string, JavaTypeSchema> = { ...typeSchemas.value, [name]: schema }
          if (schema.name && schema.name !== name) next[schema.name] = schema
          typeSchemas.value = next
          // 预取 POJO 字段的嵌套类型（有限深度：模板 / 对象构造无需等待逐层点击）
          if (prefetchDepth < 2 && schema.kind === 'pojo' && Array.isArray(schema.fields)) {
            const nested = new Set<string>()
            for (const field of schema.fields) {
              if (field.type && needsTypeSchema(field.type)) nested.add(field.type)
              if (field.generic) {
                for (const arg of parseType(field.type, field.generic).args) {
                  if (arg.raw && needsTypeSchema(arg.raw)) nested.add(arg.raw)
                }
              }
            }
            nested.delete(schema.name)
            for (const type of nested) {
              void ensureTypeSchema(type, prefetchDepth + 1)
            }
          }
        }
        return schema
      })
      .catch(() => null)
      .finally(() => {
        pendingSchemas.delete(name)
        if (schemaLoading.value[name]) {
          const next = { ...schemaLoading.value }
          delete next[name]
          schemaLoading.value = next
        }
      })
    pendingSchemas.set(name, task)
    return task
  }

  /** 为方法各参数（含集合 / Map 泛型实参）预取类型 schema。 */
  function ensureSchemasForMethod(method: Pick<JavaMethodInfo, 'params'> | null | undefined): void {
    if (!method) return
    const names = new Set<string>()
    for (const p of method.params) {
      const parsed = parseType(p.type_name, p.generic_type)
      if (needsTypeSchema(parsed.raw)) names.add(parsed.raw)
      for (const arg of parsed.args) {
        if (arg.raw && needsTypeSchema(arg.raw)) names.add(arg.raw)
      }
    }
    for (const name of names) {
      void ensureTypeSchema(name)
    }
  }

  // ---------- 方法级收藏（localStorage；跨进程 / 跨会话按 method_id 记忆） ----------
  function loadStoredMethodRefs(key: string, limit: number): MethodRef[] {
    try {
      const raw = localStorage.getItem(key)
      return raw ? sanitizeStoredMethodRefs(JSON.parse(raw) as unknown, limit) : []
    } catch {
      return []
    }
  }

  function persistMethodRefs(key: string, list: MethodRef[]): void {
    try {
      localStorage.setItem(key, JSON.stringify(list))
    } catch {
      // localStorage 不可用：退化为会话内存
    }
  }

  const favoriteMethods = ref<MethodRef[]>(
    loadStoredMethodRefs(FAVORITE_METHODS_KEY, FAVORITE_METHODS_LIMIT),
  )

  function toggleFavoriteMethod(ref: MethodRef): void {
    const exists = favoriteMethods.value.some((item) => item.key === ref.key)
    if (exists) {
      favoriteMethods.value = favoriteMethods.value.filter((item) => item.key !== ref.key)
    } else {
      favoriteMethods.value = dedupeMethodRefs([ref, ...favoriteMethods.value]).slice(
        0,
        FAVORITE_METHODS_LIMIT,
      )
    }
    persistMethodRefs(FAVORITE_METHODS_KEY, favoriteMethods.value)
  }

  function isFavoriteMethod(key: string): boolean {
    return favoriteMethods.value.some((item) => item.key === key)
  }

  const recentMethods = ref<MethodRef[]>(
    loadStoredMethodRefs(RECENT_METHODS_KEY, RECENT_METHODS_LIMIT),
  )

  /** 记录最近使用（去重 + 置顶 + 上限）。 */
  function rememberMethod(ref: MethodRef): void {
    recentMethods.value = mergeMethodRefs([ref], recentMethods.value, RECENT_METHODS_LIMIT)
    persistMethodRefs(RECENT_METHODS_KEY, recentMethods.value)
  }

  function removeRecentMethod(key: string): void {
    recentMethods.value = recentMethods.value.filter((item) => item.key !== key)
    persistMethodRefs(RECENT_METHODS_KEY, recentMethods.value)
  }

  function clearRecentMethods(): void {
    recentMethods.value = []
    persistMethodRefs(RECENT_METHODS_KEY, [])
  }

  /** 从最近使用 / 收藏打开方法：选中类 → 懒加载方法（缓存优先）→ 选中方法。 */
  async function openMethod(ref: Pick<MethodRef, 'className' | 'methodId'>): Promise<boolean> {
    if (activePid.value == null) return false
    if (activeClassName.value !== ref.className) {
      await selectClass(ref.className)
    }
    let agent = agentMethods.value.find((m) => m.method_id === ref.methodId)
    if (!agent) {
      const list = await loadClassMethods(ref.className)
      agent = list.find((m) => m.method_id === ref.methodId)
    }
    if (!agent) return false
    if (
      activeClassName.value !== ref.className ||
      !agentMethods.value.some((m) => m.method_id === ref.methodId)
    ) {
      const list = methodCache.value[ref.className] ?? [agent]
      activeClassName.value = ref.className
      agentMethods.value = list
      methods.value = list.map(normalizeMethod)
    }
    selectMethod(normalizeMethod(agent), agent)
    return true
  }

  const BUSINESS_PACKAGES_KEY = 'miyo.javaAttach.businessPackages'

  function loadBusinessPackages(): string[] {
    try {
      const raw = localStorage.getItem(BUSINESS_PACKAGES_KEY)
      const parsed = raw ? (JSON.parse(raw) as unknown) : null
      return Array.isArray(parsed)
        ? parsed.filter((v): v is string => typeof v === 'string' && v.trim().length > 0)
        : []
    } catch {
      return []
    }
  }

  function persistBusinessPackages(): void {
    try {
      localStorage.setItem(BUSINESS_PACKAGES_KEY, JSON.stringify(businessPackages.value))
    } catch {
      // localStorage 不可用：配置退化为会话内存
    }
  }

  /** 业务包前缀 → agent 参数（逗号分隔）。 */
  function businessPackagesParam(): string | undefined {
    const list = businessPackages.value.map((v) => v.trim()).filter(Boolean)
    return list.length > 0 ? list.join(',') : undefined
  }

  /**
   * 业务包配置变更：持久化 + 通知 agent 全量重建索引。
   *
   * 必须 reindex 而不是仅刷新列表：已索引的类缓存了旧判定，只改参数不会
   * 重新分类（增量刷新只看新增类）。
   */
  async function saveBusinessPackages(list: string[]): Promise<void> {
    businessPackages.value = list.map((v) => v.trim()).filter(Boolean)
    persistBusinessPackages()
    if (activePid.value != null) {
      try {
        await api.javaAgentClassesReindex(activePid.value, businessPackagesParam())
      } catch (e) {
        toast.error(t('java2.classesReindexFailed'), { message: errorText(e) })
      }
    }
    await loadClasses()
  }

  /** 恢复默认（清空业务包、类别筛选与高级浏览开关）。 */
  async function restoreClassFilterDefaults(): Promise<void> {
    categoryFilter.value = []
    packageFilter.value = ''
    includeDependencies.value = false
    includeJdk.value = false
    await saveBusinessPackages([])
  }

  function categoryParam(): string | undefined {
    const list = [...categoryFilter.value]
    // 空数组 = agent 默认（Spring Bean + 业务类），不传 category
    return list.length > 0 ? list.join(',') : undefined
  }

  /** 首屏 / 条件变化时加载第一页（并刷新统计）。 */
  let classLoadToken = 0
  async function loadClasses(): Promise<void> {
    if (activePid.value == null) return
    const token = ++classLoadToken
    classesLoading.value = true
    try {
      const result = await api.javaAgentClasses(
        activePid.value,
        classSearch.value.trim() || undefined,
        includeJdk.value,
        CLASS_PAGE_SIZE,
        0,
        {
          category: categoryParam(),
          packagePrefix: packageFilter.value.trim() || undefined,
          includeDependencies: includeDependencies.value,
          businessPackages: businessPackagesParam(),
        },
      )
      // 搜索防抖 / 条件快速切换：过期响应不覆盖最新结果
      if (token !== classLoadToken) return
      classTotal.value = result.total
      classes.value = result.items.map(normalizeClass)
      if (result.stats) classStats.value = result.stats
      if (result.launch) classLaunch.value = result.launch
    } catch {
      if (token !== classLoadToken) return
      classes.value = []
      classTotal.value = 0
    } finally {
      if (token === classLoadToken) classesLoading.value = false
    }
  }

  /** 增量加载下一页（滚动到底触发；失败保留已加载部分）。 */
  async function loadMoreClasses(): Promise<void> {
    if (activePid.value == null || classesLoadingMore.value || !classHasMore.value) return
    const token = classLoadToken
    classesLoadingMore.value = true
    try {
      const result = await api.javaAgentClasses(
        activePid.value,
        classSearch.value.trim() || undefined,
        includeJdk.value,
        CLASS_PAGE_SIZE,
        classes.value.length,
        {
          category: categoryParam(),
          packagePrefix: packageFilter.value.trim() || undefined,
          includeDependencies: includeDependencies.value,
          businessPackages: businessPackagesParam(),
        },
      )
      if (token !== classLoadToken) return
      // 去重：并发刷新可能让分页重叠
      const known = new Set(classes.value.map((c) => c.class_name))
      for (const item of result.items) {
        const row = normalizeClass(item)
        if (!known.has(row.class_name)) classes.value.push(row)
      }
      classTotal.value = result.total
    } catch {
      // 下一页失败不打断浏览
    } finally {
      classesLoadingMore.value = false
    }
  }

  /** 类别勾选切换（空数组 = 默认：业务类 + Spring Bean）。 */
  function toggleCategory(category: JavaClassCategory): void {
    const current = categoryFilter.value
    categoryFilter.value = current.includes(category)
      ? current.filter((c) => c !== category)
      : [...current, category]
    void loadClasses()
  }

  async function selectClass(className: string | null): Promise<void> {
    activeClassName.value = className
    activeMethodId.value = null
    activeAgentMethod.value = null
    // 切类：构造器选择 / 构造参数 / 上次调用错误不再适用于新类
    constructorIndex.value = null
    constructorArgsJson.value = '[]'
    lastInvokeError.value = null
    if (!className || activePid.value == null) {
      methods.value = []
      agentMethods.value = []
      return
    }
    const cached = methodCache.value[className]
    if (cached) {
      agentMethods.value = cached
      methods.value = cached.map(normalizeMethod)
    } else {
      agentMethods.value = []
      methods.value = []
    }
    methodsLoading.value = !cached
    try {
      const list = await loadClassMethods(className)
      // 快速切换类时丢弃过期响应，避免串数据
      if (activeClassName.value === className) {
        agentMethods.value = list
        methods.value = list.map(normalizeMethod)
      }
    } finally {
      if (activeClassName.value === className) methodsLoading.value = false
    }
  }

  /**
   * 选中方法：生成参数骨架，并优先沿用**上次调用同一方法时填过的参数**。
   *
   * 真实反馈（2026-11）：「方法参数很麻烦，每次需要点击编辑」——原先每次切方法/
   * 切类都重置成 `null`，同一方法重跑也要从头填。现在按 `pid|method_id` 记住上次
   * 参数，切回来直接可用（类型不兼容的位置回落到骨架默认）。
   *
   * 2026-12 重构补充：切走方法前先把**尚未执行的草稿**存入内存草稿表（优先级高于
   * 上次执行参数），切回来不丢未保存输入；再次点击当前方法不重置已编辑参数。
   */
  function selectMethod(method: JavaMethodInfo | null, agentMethod?: JavaAgentMethodInfo): void {
    const nextId = method?.method_id ?? null
    if (nextId != null && activeMethodId.value === nextId) {
      activeAgentMethod.value =
        agentMethod ?? agentMethods.value.find((m) => m.method_id === nextId) ?? null
      return
    }
    const current = activeMethod.value
    if (current) {
      const currentKey = lastArgsKey(current)
      persistDraft(currentKey, argsJson.value)
      timeoutDrafts.set(currentKey, timeoutOverride.value)
    }
    activeMethodId.value = nextId
    activeAgentMethod.value =
      agentMethod ?? agentMethods.value.find((m) => m.method_id === nextId) ?? null
    if (method) {
      const key = lastArgsKey(method)
      const skeleton = method.params.map((p) => defaultArgFor(p.type_name, p.generic_type))
      const previous = readDraftArgs(key) ?? readLastArgs(method)
      const merged = mergeArgs(previous, skeleton)
      argsJson.value = JSON.stringify(merged, null, 2)
      timeoutOverride.value = timeoutDrafts.has(key) ? (timeoutDrafts.get(key) ?? null) : null
      const cls = classes.value.find((c) => c.class_name === method.class_name) ?? null
      const ref = activeAgentMethod.value
        ? refFromAgent(activeAgentMethod.value, cls)
        : refFromJava(method, cls)
      rememberMethod(ref)
      ensureSchemasForMethod(method)
    }
  }

  /** 未执行参数草稿（pid + method_id → argsJson / timeout），切方法不丢失。 */
  const argsDrafts = new Map<string, string>()
  const timeoutDrafts = new Map<string, number | null>()

  // ---------- 参数草稿自动保存（localStorage；任务四：切方法 / 刷新后恢复） ----------
  const DRAFT_KEY = 'miyo.javaAttach.argsDrafts'
  const DRAFT_LIMIT = 100

  function loadPersistedDrafts(): Record<string, string> {
    try {
      const raw = localStorage.getItem(DRAFT_KEY)
      if (!raw) return {}
      const parsed = JSON.parse(raw) as unknown
      if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return {}
      const out: Record<string, string> = {}
      for (const [k, v] of Object.entries(parsed as Record<string, unknown>)) {
        if (typeof v === 'string') out[k] = v
      }
      return out
    } catch {
      return {}
    }
  }

  let persistedDrafts = loadPersistedDrafts()

  function persistDraft(key: string, json: string): void {
    argsDrafts.set(key, json)
    persistedDrafts[key] = json
    const keys = Object.keys(persistedDrafts)
    if (keys.length > DRAFT_LIMIT) {
      for (const k of keys.slice(0, keys.length - DRAFT_LIMIT)) delete persistedDrafts[k]
    }
    try {
      localStorage.setItem(DRAFT_KEY, JSON.stringify(persistedDrafts))
    } catch {
      // localStorage 不可用：退化为内存草稿
    }
  }

  /** 设置参数 JSON 并自动保存草稿（面板输入 / 模板应用 / 历史恢复统一入口）。 */
  function setArgsJson(value: string): void {
    argsJson.value = value
    const method = activeMethod.value
    if (method) persistDraft(lastArgsKey(method), value)
  }

  function readDraftArgs(key: string): unknown[] | null {
    const raw = argsDrafts.get(key) ?? persistedDrafts[key]
    if (!raw) return null
    try {
      const parsed = JSON.parse(raw) as unknown
      return Array.isArray(parsed) ? parsed : null
    } catch {
      return null
    }
  }

  /** 重置当前方法参数为自动生成的模板（清空草稿）。 */
  function resetArgs(): void {
    const method = activeMethod.value
    if (!method) return
    const template = buildParamTemplate(method, typeSchemas.value)
    argsJson.value = JSON.stringify(template, null, 2)
    persistDraft(lastArgsKey(method), argsJson.value)
  }

  // ---------- 参数记忆（pid + method_id → 上次参数 JSON） ----------
  const LAST_ARGS_KEY = 'miyo.javaAttach.lastArgs'
  /** 上限保护：调试会踩到大量方法，只留最近 200 条。 */
  const LAST_ARGS_LIMIT = 200

  function loadLastArgs(): Record<string, string> {
    try {
      const raw = localStorage.getItem(LAST_ARGS_KEY)
      return raw ? (JSON.parse(raw) as Record<string, string>) : {}
    } catch {
      return {}
    }
  }

  let lastArgsByMethod = loadLastArgs()

  function lastArgsKey(method: JavaMethodInfo): string {
    return `${activePid.value ?? ''}|${method.method_id}`
  }

  function readLastArgs(method: JavaMethodInfo): unknown[] | null {
    const raw = lastArgsByMethod[lastArgsKey(method)]
    if (!raw) return null
    try {
      const parsed = JSON.parse(raw) as unknown
      return Array.isArray(parsed) ? parsed : null
    } catch {
      return null
    }
  }

  /** 记住本次参数（调用成功后回写；失败也记，方便改一处重试）。 */
  function rememberArgs(method: JavaMethodInfo, json: string): void {
    const key = lastArgsKey(method)
    // 重新插入到末尾，保持「最近使用」顺序
    delete lastArgsByMethod[key]
    lastArgsByMethod[key] = json
    const keys = Object.keys(lastArgsByMethod)
    if (keys.length > LAST_ARGS_LIMIT) {
      for (const k of keys.slice(0, keys.length - LAST_ARGS_LIMIT)) delete lastArgsByMethod[k]
    }
    try {
      localStorage.setItem(LAST_ARGS_KEY, JSON.stringify(lastArgsByMethod))
    } catch {
      // localStorage 不可用：退化为会话内存
    }
  }

  /** 清空参数记忆（设置页「恢复默认」用）。 */
  function clearRememberedArgs(): void {
    lastArgsByMethod = {}
    argsDrafts.clear()
    persistedDrafts = {}
    timeoutDrafts.clear()
    try {
      localStorage.removeItem(LAST_ARGS_KEY)
      localStorage.removeItem(DRAFT_KEY)
    } catch {
      // 忽略
    }
    const current = activeMethod.value
    if (current) {
      const skeleton = current.params.map((p) => defaultArgFor(p.type_name, p.generic_type))
      argsJson.value = JSON.stringify(skeleton, null, 2)
      timeoutOverride.value = null
    }
  }

  // ---------- 参数模板（任务四：保存常用参数配置 / 按方法兼容复用） ----------
  const TEMPLATES_KEY = 'miyo.javaAttach.paramTemplates'
  const TEMPLATE_LIMIT = 50

  function loadParamTemplates(): JavaParamTemplate[] {
    try {
      const raw = localStorage.getItem(TEMPLATES_KEY)
      if (!raw) return []
      const parsed = JSON.parse(raw) as unknown
      if (!Array.isArray(parsed)) return []
      const out: JavaParamTemplate[] = []
      for (const item of parsed) {
        if (!item || typeof item !== 'object') continue
        const row = item as Partial<JavaParamTemplate>
        if (typeof row.id !== 'string' || typeof row.name !== 'string') continue
        out.push({
          id: row.id,
          name: row.name,
          method_id: typeof row.method_id === 'string' ? row.method_id : '',
          class_name: typeof row.class_name === 'string' ? row.class_name : '',
          method_name: typeof row.method_name === 'string' ? row.method_name : '',
          signature: typeof row.signature === 'string' ? row.signature : '',
          param_types: Array.isArray(row.param_types) ? row.param_types.map(String) : [],
          args: Array.isArray(row.args) ? row.args : [],
          created_at: typeof row.created_at === 'string' ? row.created_at : '',
        })
      }
      return out.slice(0, TEMPLATE_LIMIT)
    } catch {
      return []
    }
  }

  function persistParamTemplates(): void {
    try {
      localStorage.setItem(TEMPLATES_KEY, JSON.stringify(paramTemplates.value))
    } catch {
      // localStorage 不可用：仅保留会话内存
    }
  }

  const paramTemplates = ref<JavaParamTemplate[]>(loadParamTemplates())

  /** 当前方法的参数模板（最新在前）。 */
  const activeParamTemplates = computed<JavaParamTemplate[]>(() => {
    const method = activeMethod.value
    if (!method) return []
    return paramTemplates.value.filter((t) => t.method_id === method.method_id)
  })

  /** 其他方法的兼容参数模板（参数类型表完全一致）。 */
  const compatibleParamTemplates = computed<JavaParamTemplate[]>(() => {
    const method = activeMethod.value
    if (!method) return []
    const signature = method.params.map((p) => p.type_name)
    return paramTemplates.value.filter((t) => {
      if (t.method_id === method.method_id) return false
      if (t.param_types.length !== signature.length) return false
      return t.param_types.every((type, i) => type === signature[i])
    })
  })

  /** 保存当前参数为命名模板（同名覆盖；上限 50 条）。 */
  function saveParamTemplate(name: string): JavaParamTemplate | null {
    const method = activeMethod.value
    if (!method) return null
    let args: unknown[] = []
    try {
      const parsed = JSON.parse(argsJson.value || '[]') as unknown
      if (Array.isArray(parsed)) args = parsed
    } catch {
      args = []
    }
    const label = name.trim() || method.method_name
    const template: JavaParamTemplate = {
      id: `tpl-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`,
      name: label,
      method_id: method.method_id,
      class_name: method.class_name,
      method_name: method.method_name,
      signature: method.signature,
      param_types: method.params.map((p) => p.type_name),
      args,
      created_at: new Date().toISOString(),
    }
    paramTemplates.value = [
      template,
      ...paramTemplates.value.filter(
        (t) => !(t.method_id === template.method_id && t.name === template.name),
      ),
    ].slice(0, TEMPLATE_LIMIT)
    persistParamTemplates()
    return template
  }

  function deleteParamTemplate(id: string): void {
    paramTemplates.value = paramTemplates.value.filter((t) => t.id !== id)
    persistParamTemplates()
  }

  /** 应用模板：写入 argsJson 并保存草稿。 */
  function applyParamTemplate(template: JavaParamTemplate): void {
    const json = JSON.stringify(Array.isArray(template.args) ? template.args : [], null, 2)
    setArgsJson(json)
  }

  /** 某方法记住的参数（草稿优先，其次上次调用参数；用于「复制兼容参数」）。 */
  function argsForMethod(method: JavaMethodInfo): unknown[] | null {
    const key = lastArgsKey(method)
    return readDraftArgs(key) ?? readLastArgs(method)
  }

  /** 与当前方法参数类型一致的其他方法（带各自记住的参数）。 */
  const compatibleParamMethods = computed<CompatibleParamMethod[]>(() => {
    const current = activeMethod.value
    if (!current) return []
    return compatibleMethods(current, methods.value).map((m) => ({
      method_id: m.method_id,
      method_name: m.method_name,
      signature: m.signature,
      args: argsForMethod(m) ?? buildParamTemplate(m, typeSchemas.value),
    }))
  })

  // ---------- Spring Bean ----------
  const springStatus = ref<JavaSpringStatus | null>(null)
  const beans = ref<JavaBeanInfo[]>([])
  const beanSearch = ref('')
  const beansLoading = ref(false)
  const beanTotal = ref(0)

  async function loadSpringStatus(): Promise<void> {
    if (activePid.value == null) return
    try {
      springStatus.value = await api.javaAgentSpringStatus(activePid.value)
    } catch {
      springStatus.value = null
    }
  }

  async function loadBeans(): Promise<void> {
    if (activePid.value == null) return
    beansLoading.value = true
    try {
      const result = await api.javaAgentBeans(
        activePid.value,
        beanSearch.value.trim() || undefined,
        undefined,
        500,
      )
      beanTotal.value = result.total
      beans.value = result.items
    } catch {
      beans.value = []
      beanTotal.value = 0
      // 无 Spring 上下文：状态面板给出原因（不静默——调 status 拿 note）
      await loadSpringStatus()
    } finally {
      beansLoading.value = false
    }
  }

  // ---------- 参数 / 执行 ----------
  const argsJson = ref('[]')
  const editMode = ref<'form' | 'json' | 'object'>('form')
  const timeoutOverride = ref<number | null>(null)
  /** 实例解析策略（auto=按方法自动；new 需 consent）。 */
  const instanceKind = ref<'auto' | 'static' | 'bean' | 'new'>('auto')
  const newConsent = ref(false)
  /** 新建实例：选中的构造器下标（null = 默认：优先无参构造，否则第一个）。 */
  const constructorIndex = ref<number | null>(null)
  /** 新建实例：构造参数 JSON 数组文本（按所选构造器形参转换）。 */
  const constructorArgsJson = ref('[]')
  const invoking = ref(false)
  const lastResponse = ref<JavaAgentInvokeResponse | null>(null)
  const lastStartedAt = ref<number | null>(null)
  /** 最近一次调用失败原因（实例创建失败 / 参数适配失败等，UI 内联展示）。 */
  const lastInvokeError = ref<string | null>(null)

  /** 当前类的实例/适配器元信息。 */
  const activeClassMeta = computed<JavaAgentClassMeta | null>(() =>
    activeClassName.value ? (classMetaCache.value[activeClassName.value] ?? null) : null,
  )
  const constructors = computed<JavaAgentConstructorInfo[]>(
    () => activeClassMeta.value?.constructors ?? [],
  )
  /** 当前选中的构造器（默认优先无参构造）。 */
  const selectedConstructor = computed<JavaAgentConstructorInfo | null>(() => {
    const list = constructors.value
    if (list.length === 0) return null
    const idx = constructorIndex.value
    if (idx != null && idx >= 0 && idx < list.length) return list[idx]
    const noArg = list.findIndex((c) => c.param_types.length === 0)
    return list[noArg >= 0 ? noArg : 0] ?? null
  })

  /** 构造参数 JSON 校验（仅 new 模式生效）。 */
  const constructorArgsError = computed(() => {
    if (instanceKind.value !== 'new') return ''
    let parsed: unknown
    try {
      parsed = JSON.parse(constructorArgsJson.value || '[]')
    } catch (e) {
      return t('java5.ctorArgsInvalid', {
        message: String(e instanceof Error ? e.message : e),
      })
    }
    if (!Array.isArray(parsed)) return t('java5.ctorArgsArray')
    const ctor = selectedConstructor.value
    if (ctor && parsed.length !== ctor.param_types.length) {
      return t('java5.ctorArgsCount', {
        expected: ctor.param_types.length,
        actual: parsed.length,
      })
    }
    return ''
  })

  /** 执行（instance 解析在 store 内定稿；consent 由 UI 二次确认后置位）。 */
  async function invoke(): Promise<JavaAgentInvokeResponse | null> {
    if (activePid.value == null || !activeMethod.value) return null
    // 双击 / 快捷键重复触发时不并发调用；cancel 期间也保持单一在途请求。
    if (invoking.value) return null
    const agentMethod = activeAgentMethod.value
    const method = activeMethod.value
    invoking.value = true
    lastStartedAt.value = Date.now()
    lastInvokeError.value = null
    try {
      let kind: 'static' | 'bean' | 'new'
      if (instanceKind.value === 'auto') {
        kind = method.static_method ? 'static' : 'bean'
      } else {
        kind = instanceKind.value
      }
      const instance: {
        kind: 'static' | 'bean' | 'new'
        consent?: boolean
        constructor_args?: unknown[]
        constructor_param_types?: string[]
      } = {
        kind,
        consent: kind === 'new' ? newConsent.value : undefined,
      }
      if (kind === 'new') {
        let ctorArgs: unknown[] = []
        try {
          const parsed = JSON.parse(constructorArgsJson.value || '[]') as unknown
          if (Array.isArray(parsed)) ctorArgs = parsed
        } catch {
          ctorArgs = []
        }
        instance.constructor_args = ctorArgs
        const ctor = selectedConstructor.value
        if (ctor) instance.constructor_param_types = ctor.param_types
      }
      const response = await api.javaAgentInvoke(activePid.value, {
        methodId: method.method_id,
        class: method.class_name,
        method: method.method_name,
        paramTypes: agentMethod?.param_types ?? [],
        arguments: JSON.parse(argsJson.value || '[]'),
        instance,
        timeoutMs: timeoutOverride.value ?? undefined,
        methodSignature: method.signature,
      })
      lastResponse.value = response
      // 记住本次参数：同一方法重跑时自动回填（免去每次点「编辑 JSON」）
      rememberArgs(method, argsJson.value)
      void loadHistory()
      return response
    } catch (e) {
      lastInvokeError.value = errorText(e)
      throw e
    } finally {
      invoking.value = false
    }
  }

  async function cancelLast(): Promise<void> {
    if (activePid.value == null || !lastResponse.value) return
    await api.javaAgentCancel(activePid.value, lastResponse.value.invocation_id)
  }

  // ---------- 历史（attach 会话 → java_projects 行 → 同表） ----------
  const history = ref<import('@/types/miyoApi').JavaInvocationRecord[]>([])
  const historyLoading = ref(false)
  /** attach 会话对应的调试项目 id（历史归属；attach 后由 loadProjects 解析）。 */
  const historyProjectId = ref<string | null>(null)

  async function resolveHistoryProject(): Promise<void> {
    if (activePid.value == null) {
      historyProjectId.value = null
      return
    }
    try {
      const projects = await api.listJavaProjects()
      const match = projects.find((p) => p.mode === 'attach' && p.attach_pid === activePid.value)
      historyProjectId.value = match?.id ?? null
    } catch {
      historyProjectId.value = null
    }
  }

  async function loadHistory(limit = 100): Promise<void> {
    await resolveHistoryProject()
    if (!historyProjectId.value) {
      history.value = []
      return
    }
    historyLoading.value = true
    try {
      history.value = await api.listJavaHistory(historyProjectId.value, limit)
    } finally {
      historyLoading.value = false
    }
  }

  // ---------- 收藏（localStorage；per pid） ----------
  const FAVORITES_KEY = 'miyo.javaAttach.favorites'
  const favoriteClasses = ref<string[]>(loadFavorites())

  function loadFavorites(): string[] {
    try {
      const raw = localStorage.getItem(FAVORITES_KEY)
      return raw ? (JSON.parse(raw) as string[]) : []
    } catch {
      return []
    }
  }

  function persistFavorites(): void {
    try {
      localStorage.setItem(FAVORITES_KEY, JSON.stringify(favoriteClasses.value))
    } catch {
      // localStorage 不可用：收藏退化为会话内存
    }
  }

  function toggleFavorite(className: string): void {
    const key = `${activePid.value ?? ''}|${className}`
    if (favoriteClasses.value.includes(key)) {
      favoriteClasses.value = favoriteClasses.value.filter((k) => k !== key)
    } else {
      favoriteClasses.value = [key, ...favoriteClasses.value]
    }
    persistFavorites()
  }

  function isFavorite(className: string): boolean {
    return favoriteClasses.value.includes(`${activePid.value ?? ''}|${className}`)
  }

  /** 手动 pid 探测（attach 前可达性确认）。 */
  async function probeManualPid(pid: number): Promise<JavaProcessInfo | null> {
    try {
      const info = await api.javaProbePid(pid)
      selectedPid.value = pid
      lastAttachError.value = null
      lastFailedPid.value = null
      // 探测结果并入列表（manual_pid）
      await loadProcesses()
      return info
    } catch (e) {
      lastAttachError.value = classifyAttachError(e)
      lastFailedPid.value = pid
      return null
    }
  }

  // 会话切换：清空发现状态，重载历史
  watch(activePid, (next, prev) => {
    if (next !== prev) {
      resetDiscovery()
      instanceKind.value = 'auto'
      newConsent.value = false
      void loadHistory()
      if (next != null) {
        void loadSpringStatus()
        void loadClasses()
      }
    }
  })

  /** 视图卸载 / 插件停用回收。 */
  function dispose(): void {
    setAutoRefresh(false)
    stopAutoRefresh()
    resetDiscovery()
    argsDrafts.clear()
    timeoutDrafts.clear()
    invoking.value = false
    lastResponse.value = null
    history.value = []
    lastAttachError.value = null
    lastFailedPid.value = null
    lastDisconnectedPid.value = null
    lastDisconnectError.value = null
    lastAttachedProcess.value = null
    methodCache.value = {}
    methodLoadingKeys.value = {}
    pendingMethodLoads.clear()
    typeSchemas.value = {}
    schemaLoading.value = {}
    pendingSchemas.clear()
  }

  return {
    // 发现
    summary,
    processes,
    // 组件（agent / launcher jar）自动获取
    componentStatus,
    componentsDownloading,
    loadComponentStatus,
    downloadComponents,
    ensureComponents,
    filteredProcesses,
    processSearch,
    autoRefresh,
    scanning,
    hasScanned,
    lastScanError,
    selectedPid,
    likelyProjectPids,
    setProjectHints,
    loadProcesses,
    setAutoRefresh,
    probeManualPid,
    // 最近连接 / 连接状态
    recentConnection,
    recentProcess,
    forgetRecent,
    lastAttachError,
    lastFailedPid,
    lastDisconnectedPid,
    lastDisconnectError,
    activeProcess,
    connectionState,
    selectProcess,
    clearAttachError,
    // 会话
    sessions,
    sessionPorts,
    activePid,
    activeSession,
    attached,
    attachingPid,
    attach,
    detach,
    unloadAgent,
    // 类 / 方法
    classes,
    classSearch,
    classTotal,
    classesLoading,
    classesLoadingMore,
    classHasMore,
    classStats,
    classLaunch,
    categoryFilter,
    packageFilter,
    includeDependencies,
    includeJdk,
    businessPackages,
    saveBusinessPackages,
    restoreClassFilterDefaults,
    toggleCategory,
    loadMoreClasses,
    activeClassName,
    methods,
    agentMethods,
    methodsLoading,
    activeMethodId,
    activeMethod,
    activeAgentMethod,
    loadClasses,
    selectClass,
    selectMethod,
    // 方法浏览器：方法缓存 / 懒加载 / 收藏 / 最近使用
    methodCache,
    methodLoadingKeys,
    loadClassMethods,
    openMethod,
    favoriteMethods,
    toggleFavoriteMethod,
    isFavoriteMethod,
    recentMethods,
    rememberMethod,
    removeRecentMethod,
    clearRecentMethods,
    /** 清空「同一方法记住的上次参数」（设置页 / 恢复默认用）。 */
    clearRememberedArgs,
    // Bean
    springStatus,
    beans,
    beanSearch,
    beansLoading,
    beanTotal,
    loadSpringStatus,
    loadBeans,
    // 参数 / 执行
    argsJson,
    setArgsJson,
    resetArgs,
    editMode,
    timeoutOverride,
    instanceKind,
    newConsent,
    invoking,
    lastResponse,
    lastStartedAt,
    invoke,
    cancelLast,
    // 实例管理（任务五）：类级元信息 / 构造器 / 构造参数 / 调用错误
    classMetaCache,
    activeClassMeta,
    constructors,
    constructorIndex,
    constructorArgsJson,
    selectedConstructor,
    constructorArgsError,
    lastInvokeError,
    // 参数编辑器（任务四）：类型 schema / 草稿 / 模板 / 兼容方法
    typeSchemas,
    schemaLoading,
    ensureTypeSchema,
    ensureSchemasForMethod,
    paramTemplates,
    activeParamTemplates,
    compatibleParamTemplates,
    saveParamTemplate,
    deleteParamTemplate,
    applyParamTemplate,
    argsForMethod,
    compatibleParamMethods,
    // 历史 / 收藏
    history,
    historyLoading,
    historyProjectId,
    loadHistory,
    favoriteClasses,
    toggleFavorite,
    isFavorite,
    dispose,
  }
})
