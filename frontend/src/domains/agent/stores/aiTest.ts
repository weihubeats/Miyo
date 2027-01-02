/**
 * aiTest：AI 测试工作区状态（会话 / 聊天流 / 产物 / 运行链路）。
 *
 * - 聊天：`ai_chat_send` 启动后端 agent 循环，流式回传走 `miyo:ai-chat`
 *   事件（bindEvents 幂等绑定）；done / error 后重拉会话消息取权威状态；
 * - 副作用确认：`pending` 事件 → 确认卡 → aiChatApprove 放行 / 拒绝；
 * - 产物：artifact 事件 → 右栏 Tabs（场景草稿 / 用例草稿 / 修复 / 覆盖率 /
 *   依赖 / 失败分析），会话重载时从 artifact 消息恢复；
 * - 运行：复用 useScenarioRun（buildRunSteps 来自 utils/runStepBuild），
 *   场景保存后运行、失败后一键分析走同一会话。
 */
import { computed, reactive, ref, type Ref, watch } from 'vue'
import { defineStore } from 'pinia'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'

import { useLocaleStore } from '@/stores/locale'
import { useToast } from '@/composables/useToast'
import { useMiyoApi } from '@/composables/useMiyoApi'
import { useWorkspaceStore } from '@/stores/workspace'
import { errorText } from '@/utils/errorText'
import { recordPerf } from '@/utils/perfMetrics'
import type {
  AiArtifact,
  AiChatEvent,
  AiMessageView,
  AiSessionView,
  CoverageReport,
  DependencyReport,
  FixProposal,
  Scenario,
  ScenarioDraftResult,
  ScenarioDraftView,
  TestCaseDraft,
} from '@/types/miyoApi.d'

/** 流式中的临时条目（done 后由持久化消息替换）。 */
export interface StreamingToolCard {
  callId: string
  name: string
  args: unknown
  ok: boolean | null
  result: unknown
  /** tool_start 到达时间（用于本地估算执行耗时；后端未回传 duration）。 */
  startedAt?: number
  /** 执行耗时（毫秒）：优先后端 duration，缺失时用本地时间差估算。 */
  durationMs?: number | null
}

/** 待审批的工具调用（绑定所属会话的运行状态）。 */
export interface PendingApproval {
  callId: string
  name: string
  args: unknown
  risk: 'high' | 'network' | 'write'
}

/** 带元信息的产物条目（生成时间 / 所属会话，供右栏展示）。 */
export interface AiArtifactEntry {
  artifact: AiArtifact
  createdAt: string | null
  sessionId: string | null
  sessionTitle: string | null
}

/** 产物 Tabs 顺序（渲染序）。 */
export const ARTIFACT_ORDER = [
  'scenario_draft',
  'test_case_drafts',
  'fix_proposal',
  'failure_analysis',
  'coverage_report',
  'dependency_report',
] as const

export const useAiTestStore = defineStore('aiTest', () => {
  const t = useLocaleStore().t
  const toast = useToast()
  const api = useMiyoApi()
  const workspace = useWorkspaceStore()

  // ---------- 上下文 ----------
  /** 项目选择器数据（进视图加载一次）。 */
  const projects = ref<import('@/types/miyoApi.d').Project[]>([])
  const modelName = ref<string | null>(null)
  const projectId = computed(() => workspace.project?.id ?? null)
  const endpoints = computed(() => workspace.endpoints)

  /** 初始化：项目清单 + 默认选中（跟随工作区激活项目，无则选第一个）。 */
  async function loadModelName(): Promise<void> {
    try {
      if (typeof api.getAiSettings === 'function') {
        modelName.value = (await api.getAiSettings()).model || null
      }
    } catch {
      modelName.value = null
    }
  }

  async function initContext(): Promise<void> {
    void loadModelName()
    try {
      projects.value = await api.getProjects()
    } catch {
      projects.value = []
    }
    if (!projectId.value && projects.value.length > 0) {
      await workspace.switchProject(projects.value[0]!.id)
    }
    await applyProjectChange(projectId.value)
  }

  // ---------- 会话 ----------
  const sessions = ref<AiSessionView[]>([])
  const activeSessionId = ref<string | null>(null)
  /** 当前选中会话所属项目（避免旧项目 sessionId 与新项目 projectId 混用）。 */
  const activeSessionProjectId = ref<string | null>(null)
  const messages = ref<AiMessageView[]>([])
  const sessionsLoading = ref(false)
  /** 历史消息分页状态（只作用于 UI 消息窗口，不影响 LLM 全量上下文）。 */
  const messagesLoadingOlder = ref(false)
  const hasOlderMessages = ref(false)
  const oldestLoadedSeq = ref<number | null>(null)
  const newestLoadedSeq = ref<number | null>(null)
  const MESSAGE_PAGE_SIZE = 50
  let messagesReqSeq = 0

  function sortMessages(list: AiMessageView[]): AiMessageView[] {
    return [...list].sort((a, b) => a.seq - b.seq || (a.created_at ?? '').localeCompare(b.created_at ?? ''))
  }

  function mergeMessages(existing: AiMessageView[], incoming: AiMessageView[]): AiMessageView[] {
    const byId = new Map<string, AiMessageView>()
    for (const m of existing) byId.set(m.id, m)
    for (const m of incoming) byId.set(m.id, m)
    return sortMessages([...byId.values()])
  }

  function resetMessagePaging(clearMessages = true): void {
    messagesReqSeq += 1
    messagesLoadingOlder.value = false
    hasOlderMessages.value = false
    oldestLoadedSeq.value = null
    newestLoadedSeq.value = null
    if (clearMessages) messages.value = []
  }

  // ---------- 按会话隔离的运行状态 ----------
  /** 会话的运行状态：streaming / 流式输出 / 工具卡 / 待审批 / 临时产物。 */
  interface SessionRunState {
    projectId: string
    streaming: boolean
    streamContent: string
    toolCards: StreamingToolCard[]
    pendingApproval: PendingApproval | null
    ephemeralArtifacts: (AiArtifact & { createdAt?: string })[]
  }
  const runStates = reactive(new Map<string, SessionRunState>())

  function ensureRunState(sessionId: string, pid: string): SessionRunState {
    let st = runStates.get(sessionId)
    if (!st) {
      st = {
        projectId: pid,
        streaming: false,
        streamContent: '',
        toolCards: [],
        pendingApproval: null,
        ephemeralArtifacts: [],
      }
      runStates.set(sessionId, st)
    }
    return st
  }

  function resetRunState(st: SessionRunState): void {
    st.streaming = false
    st.streamContent = ''
    st.toolCards = []
    st.pendingApproval = null
    st.ephemeralArtifacts = []
  }

  /** 当前选中会话的运行状态（仅当它属于当前项目）。 */
  const activeRun = computed<SessionRunState | null>(() => {
    const sid = activeSessionId.value
    if (!sid) return null
    const st = runStates.get(sid)
    return st && st.projectId === projectId.value ? st : null
  })
  /** 当前选中会话是否在生成（界面渲染以此为据）。 */
  const streaming = computed(() => activeRun.value?.streaming ?? false)
  const streamContent = computed(() => activeRun.value?.streamContent ?? '')
  const toolCards = computed(() => activeRun.value?.toolCards ?? [])
  const pendingApproval = computed(() => activeRun.value?.pendingApproval ?? null)
  const ephemeralArtifacts = computed(() => activeRun.value?.ephemeralArtifacts ?? [])

  /** 正在执行的会话（可能与当前选中会话不同）：停止生成以它为准。 */
  const activeStreamSessionId = computed<string | null>(() => {
    const pid = projectId.value
    if (!pid) return null
    if (activeSessionId.value && streaming.value) return activeSessionId.value
    let latest: string | null = null
    for (const [sid, st] of runStates) {
      if (st.streaming && st.projectId === pid) latest = sid
    }
    return latest
  })

  const runningSessionIds = computed<string[]>(() => {
    const pid = projectId.value
    const ids: string[] = []
    if (!pid) return ids
    for (const [sid, st] of runStates) {
      if (st.streaming && st.projectId === pid) ids.push(sid)
    }
    return ids
  })

  // ---------- 产物（右栏） ----------
  /** 最新一份各类产物（含生成时间与所属会话元信息）。 */
  const artifactEntries = computed<AiArtifactEntry[]>(() => {
    const merged = new Map<string, AiArtifactEntry>()
    const sid = activeSessionId.value
    const sessionTitle = sessions.value.find((s) => s.id === sid)?.title ?? null
    for (const m of messages.value) {
      if (m.role === 'artifact' && m.artifact) {
        merged.set(m.artifact.type, {
          artifact: m.artifact,
          createdAt: m.created_at || null,
          sessionId: sid,
          sessionTitle,
        })
      }
    }
    for (const a of ephemeralArtifacts.value) {
      merged.set(a.type, {
        artifact: a,
        createdAt: (a as { createdAt?: string }).createdAt ?? null,
        sessionId: sid,
        sessionTitle,
      })
    }
    return ARTIFACT_ORDER.filter((k) => merged.has(k)).map((k) => merged.get(k)!)
  })
  /** 最新一份各类产物（type → artifact）。 */
  const artifacts = computed<AiArtifact[]>(() => artifactEntries.value.map((e) => e.artifact))
  const activeArtifactType = ref<string | null>(null)
  const artifactPanelOpen = ref(true)
  watch(artifacts, (list) => {
    if (!activeArtifactType.value || !list.some((a) => a.type === activeArtifactType.value)) {
      activeArtifactType.value = list[0]?.type ?? null
    }
    if (list.length > 0) artifactPanelOpen.value = true
  })

  // ---------- 场景清单（左栏业务流程） ----------
  const scenarios = ref<Scenario[]>([])
  const scenariosLoading = ref(false)
  let scenariosReqSeq = 0
  async function loadScenarios(): Promise<void> {
    const pid = projectId.value
    if (!pid) {
      scenarios.value = []
      return
    }
    const seq = ++scenariosReqSeq
    scenariosLoading.value = true
    try {
      const list = await api.listScenarios(pid)
      if (seq !== scenariosReqSeq || projectId.value !== pid) return
      scenarios.value = list.filter((s) => !s.project_id || s.project_id === pid)
    } catch (e) {
      if (seq !== scenariosReqSeq || projectId.value !== pid) return
      scenarios.value = []
      toast.error(errorText(e))
    } finally {
      if (seq === scenariosReqSeq) scenariosLoading.value = false
    }
  }

  /** 接口行点击：让 AI 为该接口生成用例草稿。 */
  async function askCases(endpointId: string, name: string): Promise<void> {
    await send(t('ai.askCasesPrompt', { name, id: endpointId }))
  }

  // ---------- 直连分析（左栏） ----------
  const dependencyReport = ref<DependencyReport | null>(null)
  const coverageReport = ref<CoverageReport | null>(null)
  const analyzing = ref(false)

  // ---------- 运行链路（RunDock 组件内复用 useScenarioRun；store 只持有当前场景） ----------
  const runScenario = ref<Scenario | null>(null) as Ref<Scenario | null> // `as Ref`：绕开 UnwrapRef TS2589（运行时行为不变）
  /** 运行令牌：RunDock 监听自增后自动运行（避免跨组件直调）。 */
  const runToken = ref(0)

  // ---------- 项目切换（上下文隔离） ----------
  async function applyProjectChange(pid: string | null): Promise<void> {
    // 先取消旧项目仍在运行的会话（尽力而为），并丢弃其运行态。
    for (const [sid, st] of [...runStates]) {
      if (st.streaming) void api.aiChatCancel(sid).catch(() => {})
    }
    runStates.clear()
    // 让旧项目的在途请求全部失效。
    sessionsReqSeq += 1
    scenariosReqSeq += 1
    resetMessagePaging()
    // 同步清空项目级 UI，避免切换瞬间仍显示上一个项目的数据。
    sessions.value = []
    scenarios.value = []
    activeSessionId.value = null
    activeSessionProjectId.value = null
    sessionsLoading.value = false
    scenariosLoading.value = false
    runScenario.value = null
    dependencyReport.value = null
    coverageReport.value = null
    activeArtifactType.value = null
    analyzing.value = false
    if (!pid) return
    await Promise.all([loadSessions(), loadScenarios()])
  }

  watch(
    projectId,
    (pid) => {
      void applyProjectChange(pid)
    },
    { flush: 'sync' },
  )

  // ---------- 会话管理 ----------
  let sessionsReqSeq = 0
  async function loadSessions(): Promise<void> {
    const pid = projectId.value
    if (!pid) {
      sessions.value = []
      return
    }
    const seq = ++sessionsReqSeq
    sessionsLoading.value = true
    try {
      const list = await api.aiListSessions(pid)
      if (seq !== sessionsReqSeq || projectId.value !== pid) return
      sessions.value = list.filter((s) => !s.project_id || s.project_id === pid)
    } catch (e) {
      if (seq !== sessionsReqSeq || projectId.value !== pid) return
      sessions.value = []
      toast.error(errorText(e))
    } finally {
      if (seq === sessionsReqSeq) sessionsLoading.value = false
    }
  }

  async function newSession(): Promise<string> {
    const id = crypto.randomUUID()
    activeSessionId.value = id
    activeSessionProjectId.value = projectId.value
    resetMessagePaging()
    activeArtifactType.value = null
    await loadSessions()
    return id
  }

  function sessionBelongsToProject(sid: string, pid: string): boolean {
    if (activeSessionId.value === sid && activeSessionProjectId.value === pid) return true
    const listed = sessions.value.find((s) => s.id === sid)
    return !!listed && (!listed.project_id || listed.project_id === pid)
  }

  async function selectSession(id: string): Promise<void> {
    const pid = projectId.value
    if (!pid) return
    const listed = sessions.value.find((s) => s.id === id)
    if (listed && listed.project_id && listed.project_id !== pid) return
    activeSessionId.value = id
    activeSessionProjectId.value = listed?.project_id ?? pid
    resetMessagePaging()
    // 恢复该会话最近的场景运行上下文（若有）。
    runScenario.value = null
    await reloadMessages()
  }

  /** 首次打开会话：只拉最新 50 条，记录前后游标。 */
  async function reloadMessages(): Promise<void> {
    const sid = activeSessionId.value
    const pid = projectId.value
    if (!sid || !pid) return
    if (activeSessionProjectId.value && activeSessionProjectId.value !== pid) return
    const seq = ++messagesReqSeq
    messagesLoadingOlder.value = false
    try {
      const page = await api.aiGetSessionPage({
        projectId: pid,
        sessionId: sid,
        limit: MESSAGE_PAGE_SIZE,
      })
      if (seq !== messagesReqSeq || activeSessionId.value !== sid || projectId.value !== pid) return
      const sorted = sortMessages(page.messages)
      messages.value = sorted
      hasOlderMessages.value = page.hasMore
      oldestLoadedSeq.value = page.previousCursor ?? sorted[0]?.seq ?? null
      newestLoadedSeq.value = page.nextCursor ?? sorted[sorted.length - 1]?.seq ?? null
      const st = runStates.get(sid)
      if (st && st.projectId === pid) st.ephemeralArtifacts = []
    } catch (e) {
      if (seq !== messagesReqSeq || activeSessionId.value !== sid || projectId.value !== pid) return
      // 加载失败时不能保留上一个会话/项目的消息。
      resetMessagePaging()
      const st = runStates.get(sid)
      if (st && st.projectId === pid) st.ephemeralArtifacts = []
      toast.error(errorText(e))
    }
  }

  /** 上滑到顶部：按 beforeSeq 拉更早一页，去重合并并按 seq 排序。 */
  async function loadOlderMessages(): Promise<void> {
    const sid = activeSessionId.value
    const pid = projectId.value
    if (!sid || !pid || messagesLoadingOlder.value || !hasOlderMessages.value) return
    const cursor = oldestLoadedSeq.value
    if (cursor == null) return
    const seq = messagesReqSeq
    const perfStart = performance.now()
    messagesLoadingOlder.value = true
    try {
      const page = await api.aiGetSessionPage({
        projectId: pid,
        sessionId: sid,
        beforeSeq: cursor,
        limit: MESSAGE_PAGE_SIZE,
      })
      if (seq !== messagesReqSeq || activeSessionId.value !== sid || projectId.value !== pid) return
      messages.value = mergeMessages(messages.value, page.messages)
      hasOlderMessages.value = page.hasMore
      if (page.previousCursor != null) oldestLoadedSeq.value = page.previousCursor
    } catch (e) {
      if (seq === messagesReqSeq && activeSessionId.value === sid && projectId.value === pid) {
        toast.error(errorText(e))
      }
    } finally {
      if (seq === messagesReqSeq && activeSessionId.value === sid && projectId.value === pid) {
        messagesLoadingOlder.value = false
      }
      recordPerf('ai_chat.history_paging', performance.now() - perfStart, {
        count: messages.value.length,
      })
    }
  }

  /** 生成完成后按 afterSeq 增量回填，不重载已加载的历史窗口。 */
  async function syncNewMessages(): Promise<void> {
    const sid = activeSessionId.value
    const pid = projectId.value
    if (!sid || !pid) return
    if (activeSessionProjectId.value && activeSessionProjectId.value !== pid) return
    if (newestLoadedSeq.value == null) {
      await reloadMessages()
      return
    }
    const seq = ++messagesReqSeq
    messagesLoadingOlder.value = false
    let cursor = newestLoadedSeq.value
    for (let guard = 0; guard < 20; guard += 1) {
      const page = await api.aiGetSessionPage({
        projectId: pid,
        sessionId: sid,
        afterSeq: cursor,
        limit: 200,
      })
      if (seq !== messagesReqSeq || activeSessionId.value !== sid || projectId.value !== pid) return
      if (guard === 0) {
        messages.value = messages.value.filter((m) => !m.id.startsWith('local-'))
      }
      messages.value = mergeMessages(messages.value, page.messages)
      if (page.nextCursor != null) cursor = page.nextCursor
      if (!page.hasMore || page.messages.length === 0) break
    }
    const serverMessages = messages.value.filter((m) => !m.id.startsWith('local-'))
    newestLoadedSeq.value =
      serverMessages[serverMessages.length - 1]?.seq ?? newestLoadedSeq.value
  }

  async function deleteSession(id: string): Promise<void> {
    const pid = projectId.value
    const st = runStates.get(id)
    if (st?.streaming) {
      // 删除正在生成的会话：先取消后端生成，再丢弃运行态。
      try {
        await api.aiChatCancel(id)
      } catch {
        // 会话即将删除，取消失败不阻塞删除流程。
      }
    }
    runStates.delete(id)
    try {
      await api.aiDeleteSession(id)
    } catch (e) {
      toast.error(errorText(e))
    }
    if (activeSessionId.value === id) {
      activeSessionId.value = null
      activeSessionProjectId.value = null
      resetMessagePaging()
      activeArtifactType.value = null
      runScenario.value = null
    }
    if (projectId.value === pid) await loadSessions()
  }

  // ---------- 聊天 ----------
  async function send(text: string): Promise<void> {
    const trimmed = text.trim()
    if (!trimmed) return
    const pid = projectId.value
    if (!pid) {
      toast.error(t('ai.noProject'))
      return
    }
    let sid = activeSessionId.value
    // 当前会话必须属于当前项目，否则为当前项目新建会话。
    if (!sid || !sessionBelongsToProject(sid, pid)) {
      sid = await newSession()
    }
    if (projectId.value !== pid) return
    if (runStates.get(sid)?.streaming) return
    const st = ensureRunState(sid, pid)
    st.streaming = true
    st.streamContent = ''
    st.toolCards = []
    st.pendingApproval = null
    st.ephemeralArtifacts = []
    // 本地立即回显用户消息（done 后以服务端为准）。
    if (activeSessionId.value === sid) {
      messages.value = [
        ...messages.value,
        {
          id: `local-${Date.now()}`,
          seq: Number.MAX_SAFE_INTEGER,
          role: 'user',
          content: trimmed,
          tool_calls: null,
          tool_call_id: null,
          artifact: null,
          created_at: new Date().toISOString(),
        },
      ]
    }
    try {
      await api.aiChatSend({
        sessionId: sid,
        message: trimmed,
        projectId: pid,
        locale: useLocaleStore().mode,
      })
    } catch (e) {
      // 仅当仍是同一次运行（未被切换项目 / 删除会话）时清理运行态。
      const cur = runStates.get(sid)
      if (cur === st && cur.projectId === projectId.value) resetRunState(cur)
      toast.error(errorText(e))
    }
  }

  async function approve(approved: boolean, sessionId?: string): Promise<boolean> {
    const pid = projectId.value
    const sid = sessionId ?? activeSessionId.value
    if (!sid || !pid) return false
    if (activeSessionId.value === sid && activeSessionProjectId.value && activeSessionProjectId.value !== pid) return false
    const st = runStates.get(sid)
    if (!st || st.projectId !== pid || !st.pendingApproval) return false
    const pending = st.pendingApproval
    st.pendingApproval = null
    try {
      await api.aiChatApprove(sid, pending.callId, approved)
      return true
    } catch (e) {
      toast.error(errorText(e))
      // 审批失败且会话仍在生成时恢复确认卡，允许重试。
      if (st.projectId === projectId.value && st.streaming) st.pendingApproval = pending
      return false
    }
  }

  async function cancelChat(sessionId?: string): Promise<void> {
    const pid = projectId.value
    if (!pid) return
    // 取消真正正在运行的会话（默认取 activeStreamSessionId，而不是碰巧选中的会话）。
    const target = sessionId ?? activeStreamSessionId.value
    if (!target) return
    const st = runStates.get(target)
    if (st && st.projectId !== pid) return
    try {
      await api.aiChatCancel(target)
    } catch (e) {
      toast.error(errorText(e))
    } finally {
      // 无论取消请求成功与否，都清理该会话的运行态，避免永久卡在 streaming。
      const cur = runStates.get(target)
      if (cur && cur.projectId === projectId.value) {
        resetRunState(cur)
        if (activeSessionId.value === target && activeSessionProjectId.value === projectId.value) {
          void syncNewMessages()
        }
      }
    }
  }

  /** 一键失败分析：以 runId 注入分析请求（走同一 agent 循环）。 */
  async function analyzeRun(runId: string): Promise<void> {
    await send(t('ai.analyzeRunPrompt', { runId }))
  }

  // ---------- 事件绑定（幂等） ----------
  let unlisten: UnlistenFn | null = null
  async function bindEvents(): Promise<void> {
    if (unlisten) return
    // 非 Tauri 环境（浏览器预览）不绑定事件：@tauri-apps/api 会在缺少
    // __TAURI_INTERNALS__ 时抛错（impeccable script-error 实证）。
    // vitest 例外：spec 对 event 模块做了 vi.mock，守卫会挡住 mock。
    if (!('__TAURI_INTERNALS__' in window) && !import.meta.env.VITEST) return
    unlisten = await listen<AiChatEvent>('miyo:ai-chat', (ev) => {
      const p = ev.payload
      const sid = p.sessionId
      const pid = projectId.value
      if (!sid || !pid) return
      const isActive = sid === activeSessionId.value && activeSessionProjectId.value === pid
      let st = runStates.get(sid)
      // 跨项目的旧事件一律忽略。
      if (st && st.projectId !== pid) return
      if (!st) {
        // 非当前会话且不在运行：旧会话 / 已删除 / 已切换项目的迟到事件。
        if (!isActive) return
        // 当前会话尚未 send（如兼容仅产物事件）时惰性建态。
        st = ensureRunState(sid, pid)
      }
      switch (p.type) {
        case 'delta': {
          st.streamContent += p.delta ?? ''
          break
        }
        case 'tool_start': {
          st.toolCards = [
            ...st.toolCards,
            {
              callId: p.callId ?? '',
              name: p.name ?? '',
              args: p.args,
              ok: null,
              result: undefined,
              startedAt: Date.now(),
              durationMs: null,
            },
          ]
          break
        }
        case 'tool_result': {
          const backendDuration = (p as { durationMs?: number; duration_ms?: number }).durationMs
            ?? (p as { duration_ms?: number }).duration_ms
          st.toolCards = st.toolCards.map((c) =>
            c.callId === p.callId
              ? {
                  ...c,
                  ok: p.ok ?? false,
                  result: p.result,
                  durationMs:
                    typeof backendDuration === 'number'
                      ? backendDuration
                      : c.startedAt != null
                        ? Date.now() - c.startedAt
                        : null,
                }
              : c,
          )
          break
        }
        case 'pending': {
          st.pendingApproval = {
            callId: p.callId ?? '',
            name: p.name ?? '',
            args: p.args,
            risk: p.risk ?? 'write',
          }
          break
        }
        case 'artifact': {
          if (p.artifactType) {
            st.ephemeralArtifacts = [
              ...st.ephemeralArtifacts.filter((a) => a.type !== p.artifactType),
              { type: p.artifactType, data: p.data, createdAt: new Date().toISOString() },
            ]
            // 只有当前选中会话的产物事件才切换右栏 Tab。
            if (isActive) {
              activeArtifactType.value = p.artifactType
              artifactPanelOpen.value = true
            }
          }
          break
        }
        case 'done':
        case 'error':
        case 'cancelled': {
          resetRunState(st)
          if (p.type === 'error') {
            toast.error(p.message ?? 'AI loop error')
          }
          if (isActive && projectId.value === pid && activeSessionProjectId.value === pid) {
            void syncNewMessages()
          }
          break
        }
      }
    })
  }

  // ---------- 直连分析 ----------
  async function loadDependencies(): Promise<void> {
    const pid = projectId.value
    if (!pid) return
    analyzing.value = true
    try {
      const report = await api.aiAnalyzeDependencies(pid)
      if (projectId.value !== pid) return
      dependencyReport.value = report
      activeArtifactType.value = 'dependency_report'
      artifactPanelOpen.value = true
    } catch (e) {
      if (projectId.value === pid) {
        dependencyReport.value = null
        toast.error(errorText(e))
      }
    } finally {
      if (projectId.value === pid) analyzing.value = false
    }
  }

  async function loadCoverage(): Promise<void> {
    const pid = projectId.value
    if (!pid) return
    analyzing.value = true
    try {
      const report = await api.aiAnalyzeCoverage(pid)
      if (projectId.value !== pid) return
      coverageReport.value = report
      activeArtifactType.value = 'coverage_report'
      artifactPanelOpen.value = true
    } catch (e) {
      if (projectId.value === pid) {
        coverageReport.value = null
        toast.error(errorText(e))
      }
    } finally {
      if (projectId.value === pid) analyzing.value = false
    }
  }

  // ---------- 闭环动作：保存 / 用例 / 修复 ----------
  /** 保存场景草稿（预览确认后）：走 save_scenario，之后可直接运行。 */
  async function saveScenarioFromDraft(draft: ScenarioDraftResult): Promise<Scenario | null> {
    try {
      await api.saveScenario(draft.scenario)
      toast.success(t('ai.scenarioSaved', { name: draft.scenario.name }))
      runScenario.value = draft.scenario
      // 会话留痕：告知 AI 已保存（用户可继续让它调整）。
      await send(t('ai.savedNotice', { name: draft.scenario.name }))
      return draft.scenario
    } catch (e) {
      toast.error(errorText(e))
      return null
    }
  }

  /** 草稿 DTO 行 → 完整 KeyValue（设计元数据补齐 Rust 侧同款默认）。 */
  function toFullKv(kv: {
    key: string
    value: string
    enabled: boolean
    description?: string
  }): import('@/types/miyoApi.d').KeyValue {
    return {
      key: kv.key,
      value: kv.value,
      enabled: kv.enabled,
      description: kv.description ?? '',
      field_type: 'string',
      required: true,
      example: '',
    }
  }

  /** 保存勾选的用例草稿到接口（save_test_case upsert）。 */
  async function saveTestCaseDrafts(endpointId: string, drafts: TestCaseDraft[]): Promise<number> {
    let saved = 0
    for (const d of drafts) {
      try {
        await api.saveTestCase({
          id: crypto.randomUUID(),
          request_id: endpointId,
          name: d.name,
          category: (['正向', '负向', '边界值', '安全性', '其他'].includes(d.category)
            ? d.category
            : '其他') as import('@/types/miyoApi.d').TestCaseCategory,
          folder: t('ai.caseFolder'),
          method: d.method as import('@/types/miyoApi.d').HttpMethod,
          url_path: d.url_path,
          // 草稿 DTO（KeyValueDto）缺设计元数据字段，落库前补齐 Rust 侧默认值
          path_variables: d.path_variables.map(toFullKv),
          params: d.params.map(toFullKv),
          headers: d.headers.map(toFullKv),
          body_type: d.body_type,
          body_content: d.body_content,
          assertions: (Array.isArray(d.assertions) ? d.assertions : []) as import('@/types/miyoApi.d').ScenarioAssertionRule[],
          extractors: [],
          sort_order: 0,
          last_run_status: 'Untested',
          created_at: new Date().toISOString(),
        })
        saved += 1
      } catch (e) {
        toast.error(`${d.name}: ${errorText(e)}`)
      }
    }
    if (saved > 0) toast.success(t('ai.casesSaved', { n: saved }))
    return saved
  }

  /** 应用修复草稿：留档 → 回写场景。 */
  async function applyFix(proposal: FixProposal): Promise<boolean> {
    if (!runScenario.value || !proposal.draft_steps) return false
    try {
      const draftScenario: Scenario = {
        ...runScenario.value,
        steps: proposal.draft_steps,
        updated_at: new Date().toISOString(),
      }
      const draftId = await api.aiSaveScenarioDraft({
        scenarioId: runScenario.value.id,
        base: runScenario.value,
        draft: draftScenario,
        summary: proposal.analysis.root_cause_summary ?? '',
        source: 'ai_fix',
      })
      await api.aiApplyScenarioDraft(draftId)
      runScenario.value = draftScenario
      toast.success(t('ai.fixApplied'))
      return true
    } catch (e) {
      toast.error(errorText(e))
      return false
    }
  }

  /** 撤销：回写最近一份未应用 / 已应用草稿的 base。 */
  async function revertFix(scenarioId: string): Promise<boolean> {
    try {
      const drafts = await api.aiListScenarioDrafts(scenarioId, 1)
      if (drafts.length === 0) {
        toast.error(t('ai.noDraftToRevert'))
        return false
      }
      await api.aiRevertScenarioDraft(drafts[0]!.id)
      runScenario.value = drafts[0]!.base
      toast.success(t('ai.fixReverted'))
      return true
    } catch (e) {
      toast.error(errorText(e))
      return false
    }
  }

  async function listDrafts(scenarioId: string): Promise<ScenarioDraftView[]> {
    return api.aiListScenarioDrafts(scenarioId, 20)
  }

  // ---------- 运行入口 ----------
  function runSavedScenario(scenario: Scenario): void {
    runScenario.value = scenario
    runToken.value += 1
  }

  return {
    // 上下文
    projects,
    modelName,
    projectId,
    endpoints,
    workspace,
    initContext,
    // 会话
    sessions,
    activeSessionId,
    messages,
    sessionsLoading,
    messagesLoadingOlder,
    hasOlderMessages,
    loadSessions,
    newSession,
    selectSession,
    deleteSession,
    reloadMessages,
    loadOlderMessages,
    syncNewMessages,
    // 聊天
    streaming,
    activeStreamSessionId,
    runningSessionIds,
    streamContent,
    toolCards,
    pendingApproval,
    ephemeralArtifacts,
    send,
    approve,
    cancelChat,
    analyzeRun,
    bindEvents,
    // 产物
    artifactEntries,
    artifacts,
    activeArtifactType,
    artifactPanelOpen,
    // 场景
    scenarios,
    scenariosLoading,
    loadScenarios,
    askCases,
    // 分析
    dependencyReport,
    coverageReport,
    analyzing,
    loadDependencies,
    loadCoverage,
    // 运行
    runScenario,
    runToken,
    runSavedScenario,
    // 闭环
    saveScenarioFromDraft,
    saveTestCaseDrafts,
    applyFix,
    revertFix,
    listDrafts,
  }
})
