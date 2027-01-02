/**
 * aiTest store：聊天事件流（流式 / 工具卡 / 审批 / 产物）、产物合并、
 * 会话恢复、项目与会话上下文隔离。事件用模拟的 listen 回调驱动（bindEvents 幂等绑定）。
 */
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'

// listen 捕获回调，测试直接投递事件。
let chatListener: ((ev: { payload: unknown }) => void) | null = null
vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async (_event: string, cb: (ev: { payload: unknown }) => void) => {
    chatListener = cb
    return () => {}
  }),
}))

/** 稳定的 mock 实例（每次 useMiyoApi() 返回同一组 vi.fn，供断言取用）。 */
type MockPage = {
  messages: unknown[]
  hasMore: boolean
  nextCursor: number | null
  previousCursor: number | null
}
const emptyPage: MockPage = { messages: [], hasMore: false, nextCursor: null, previousCursor: null }
const apiFns = {
  aiGetSession: vi.fn(async (_sessionId: string) => [] as unknown[]),
  aiGetSessionPage: vi.fn(async (_args?: unknown): Promise<MockPage> => ({ ...emptyPage })),
  aiListSessions: vi.fn(async (_projectId: string) => [] as unknown[]),
  aiChatSend: vi.fn(async (_args?: unknown) => {}),
  aiChatApprove: vi.fn(async (_sessionId?: string, _callId?: string, _approved?: boolean) => {}),
  aiChatCancel: vi.fn(async (_sessionId?: string) => {}),
  aiDeleteSession: vi.fn(async (_sessionId?: string) => {}),
  aiListScenarioDrafts: vi.fn(async (_scenarioId?: string, _limit?: number) => [] as unknown[]),
  aiSaveScenarioDraft: vi.fn(async (_args?: unknown) => 'draft-1'),
  aiApplyScenarioDraft: vi.fn(async (_draftId?: string) => {}),
  aiRevertScenarioDraft: vi.fn(async (_draftId?: string) => {}),
  saveScenario: vi.fn(async (s: unknown) => s),
  saveTestCase: vi.fn(async (c: unknown) => c),
  listScenarios: vi.fn(async (_projectId: string) => [] as unknown[]),
  aiAnalyzeDependencies: vi.fn(async (_projectId?: string) => ({ edges: [], nodes: [], unresolved: [], summary: '' })),
  aiAnalyzeCoverage: vi.fn(async (_projectId?: string) => ({ score: 80, dimensions: [], endpoints: [], summary: '' })),
  aiGenerateTestCaseDrafts: vi.fn(async (_endpointId?: string) => [] as unknown[]),
  aiProposeFix: vi.fn(async (_args?: unknown) => ({})),
}

vi.mock('@/composables/useMiyoApi.ts', () => ({
  useMiyoApi: () => ({ pending: { value: false }, ...apiFns }),
}))

vi.mock('@/stores/workspace.ts', async () => {
  const actual = await vi.importActual<typeof import('@/stores/workspace')>('@/stores/workspace')
  return actual
})

import { useAiTestStore, ARTIFACT_ORDER } from '@/domains/agent/stores/aiTest'
import { useLocaleStore } from '@/stores/locale'
import { useWorkspaceStore } from '@/stores/workspace'

function emit(payload: Record<string, unknown>): void {
  chatListener?.({ payload })
}

function setProject(id: string): void {
  useWorkspaceStore().project = {
    id,
    name: id,
    description: '',
    variables: {},
    created_at: '',
    updated_at: '',
  }
}

function sessionView(id: string, projectId: string): Record<string, unknown> {
  return { id, project_id: projectId, title: id, created_at: '', updated_at: '' }
}

function messageView(seq: number, role = 'user', content = `消息 ${seq}`): Record<string, unknown> {
  return {
    id: `m-${seq}`,
    seq,
    role,
    content,
    tool_calls: null,
    tool_call_id: null,
    artifact: null,
    created_at: '2026-01-01T00:00:00.000Z',
  }
}

function pageOf(
  messages: Record<string, unknown>[],
  hasMore = false,
  previousCursor: number | null = (messages[0]?.seq as number) ?? null,
  nextCursor: number | null = (messages[messages.length - 1]?.seq as number) ?? null,
): MockPage {
  return { messages, hasMore, previousCursor, nextCursor }
}

function scenarioView(id: string, projectId: string): Record<string, unknown> {
  return {
    id,
    project_id: projectId,
    name: id,
    description: '',
    category: '',
    sort_order: 0,
    steps: [],
    created_at: '',
    updated_at: '',
  }
}

function resetApi(): void {
  apiFns.aiGetSessionPage.mockReset().mockImplementation(async () => ({ ...emptyPage }))
  apiFns.aiListSessions.mockReset().mockImplementation(async () => [])
  apiFns.aiChatSend.mockReset().mockImplementation(async () => {})
  apiFns.aiChatApprove.mockReset().mockImplementation(async () => {})
  apiFns.aiChatCancel.mockReset().mockImplementation(async () => {})
  apiFns.aiDeleteSession.mockReset().mockImplementation(async () => {})
  apiFns.aiListScenarioDrafts.mockReset().mockImplementation(async () => [])
  apiFns.aiSaveScenarioDraft.mockReset().mockImplementation(async () => 'draft-1')
  apiFns.aiApplyScenarioDraft.mockReset().mockImplementation(async () => {})
  apiFns.aiRevertScenarioDraft.mockReset().mockImplementation(async () => {})
  apiFns.saveScenario.mockReset().mockImplementation(async (s: unknown) => s)
  apiFns.saveTestCase.mockReset().mockImplementation(async (c: unknown) => c)
  apiFns.listScenarios.mockReset().mockImplementation(async () => [])
  apiFns.aiAnalyzeDependencies
    .mockReset()
    .mockImplementation(async () => ({ edges: [], nodes: [], unresolved: [], summary: '' }))
  apiFns.aiAnalyzeCoverage
    .mockReset()
    .mockImplementation(async () => ({ score: 80, dimensions: [], endpoints: [], summary: '' }))
  apiFns.aiGenerateTestCaseDrafts.mockReset().mockImplementation(async () => [])
  apiFns.aiProposeFix.mockReset().mockImplementation(async () => ({}))
}

describe('aiTest store', () => {
  beforeEach(() => {
    vi.clearAllMocks()
    resetApi()
    setActivePinia(createPinia())
    useLocaleStore().setMode('zh')
    chatListener = null
  })

  it('bindEvents 幂等：多次调用只注册一个监听', async () => {
    const store = useAiTestStore()
    await store.bindEvents()
    await store.bindEvents()
    const { listen } = await import('@tauri-apps/api/event')
    expect(listen).toHaveBeenCalledTimes(1)
  })

  it('流式事件：delta 累积、工具卡状态、done 后重拉消息并清空临时态', async () => {
    const store = useAiTestStore()
    const ws = useWorkspaceStore()
    ws.project = { id: 'p-1', name: 'A', description: '', variables: {}, created_at: '', updated_at: '' }
    await store.bindEvents()

    await store.newSession()
    expect(store.activeSessionId).toBeTruthy()
    const sid = store.activeSessionId!

    // 模拟后端事件序列。
    emit({ sessionId: sid, type: 'delta', delta: '正在分析' })
    emit({ sessionId: sid, type: 'delta', delta: '接口…' })
    emit({ sessionId: sid, type: 'tool_start', callId: 'c1', name: 'analyze_api_dependencies', args: {} })
    emit({ sessionId: sid, type: 'tool_result', callId: 'c1', name: 'analyze_api_dependencies', ok: true, result: {} })
    emit({
      sessionId: sid,
      type: 'artifact',
      artifactType: 'dependency_report',
      data: { edges: [{ from: 'a', to: 'b', via: ['x'], confidence: 'high', evidence: 'e' }], nodes: [], unresolved: [], summary: 's' },
    })
    emit({ sessionId: sid, type: 'done', stopReason: 'completed' })

    expect(store.streamContent).toBe('')
    expect(store.toolCards).toHaveLength(0)
    expect(store.streaming).toBe(false)
    // 新会话没有已加载游标：done 回退到最新一页兜底回填。
    expect(apiFns.aiGetSessionPage).toHaveBeenCalledWith(
      expect.objectContaining({ sessionId: sid, limit: 50 }),
    )
  })

  it('pending 事件 → 待确认卡；approve 调后端并清空', async () => {
    const store = useAiTestStore()
    const ws = useWorkspaceStore()
    ws.project = { id: 'p-1', name: 'A', description: '', variables: {}, created_at: '', updated_at: '' }
    await store.bindEvents()
    await store.newSession()
    const sid = store.activeSessionId!

    emit({
      sessionId: sid,
      type: 'pending',
      callId: 'c9',
      name: 'run_scenario',
      args: { scenarioId: 'x' },
      risk: 'write',
    })
    expect(store.pendingApproval).toEqual({
      callId: 'c9',
      name: 'run_scenario',
      args: { scenarioId: 'x' },
      risk: 'write',
    })
    await store.approve(true)
    expect(store.pendingApproval).toBeNull()
    expect(apiFns.aiChatApprove).toHaveBeenCalledWith(sid, 'c9', true)
  })

  it('其他会话的事件不串扰', async () => {
    const store = useAiTestStore()
    const ws = useWorkspaceStore()
    ws.project = { id: 'p-1', name: 'A', description: '', variables: {}, created_at: '', updated_at: '' }
    await store.bindEvents()
    await store.newSession()
    emit({ sessionId: 'other-session', type: 'delta', delta: '别家的字' })
    expect(store.streamContent).toBe('')
  })

  it('产物合并：持久化消息 + 临时产物按最新去重，顺序按 ARTIFACT_ORDER', async () => {
    const store = useAiTestStore()
    const ws = useWorkspaceStore()
    ws.project = { id: 'p-1', name: 'A', description: '', variables: {}, created_at: '', updated_at: '' }
    await store.bindEvents()
    await store.newSession()

    emit({
      sessionId: store.activeSessionId,
      type: 'artifact',
      artifactType: 'coverage_report',
      data: { score: 1 },
    })
    emit({
      sessionId: store.activeSessionId,
      type: 'artifact',
      artifactType: 'scenario_draft',
      data: { scenario: { steps: [] } },
    })
    // 同类再发一次：取最新（去重）。
    emit({
      sessionId: store.activeSessionId,
      type: 'artifact',
      artifactType: 'coverage_report',
      data: { score: 2 },
    })

    const types = store.artifacts.map((a) => a.type)
    expect(types).toEqual(ARTIFACT_ORDER.filter((k) => types.includes(k)))
    expect(types).toEqual(['scenario_draft', 'coverage_report'])
    const cov = store.artifacts.find((a) => a.type === 'coverage_report')!
    expect((cov.data as { score: number }).score).toBe(2)
    // 新产物自动激活右栏 Tab。
    expect(store.activeArtifactType).toBe('coverage_report')
    expect(store.artifactPanelOpen).toBe(true)
  })

  it('fix 流程：applyFix 留档后应用草稿', async () => {
    const store = useAiTestStore()
    store.runScenario = {
      id: 'sc-1',
      project_id: 'p-1',
      name: '下单',
      description: '',
      category: '',
      sort_order: 0,
      steps: [],
      created_at: '',
      updated_at: '',
    } as never
    const ok = await store.applyFix({
      run_id: 'r1',
      scenario_id: 'sc-1',
      analysis: { ok: false, total_steps: 2, failed: 1, root_cause_summary: '根因', rerun_advice: null, failed_steps: [], disclaimer: '' },
      changes: [],
      draft_steps: [],
      notes: null,
      disclaimer: '',
    } as never)
    expect(ok).toBe(true)
    expect(apiFns.aiSaveScenarioDraft).toHaveBeenCalled()
    expect(apiFns.aiApplyScenarioDraft).toHaveBeenCalledWith('draft-1')
  })

  // ---------- 项目上下文隔离 ----------

  it('项目切换：A → B 后旧场景与会话不再显示', async () => {
    apiFns.aiListSessions.mockImplementation(async (pid: string) =>
      pid === 'p-a' ? [sessionView('s-a', 'p-a')] : [sessionView('s-b', 'p-b')],
    )
    apiFns.listScenarios.mockImplementation(async (pid: string) =>
      pid === 'p-a' ? [scenarioView('sc-a', 'p-a')] : [scenarioView('sc-b', 'p-b')],
    )
    const store = useAiTestStore()

    setProject('p-a')
    await flushPromises()
    expect(store.sessions.map((s) => s.id)).toEqual(['s-a'])
    expect(store.scenarios.map((s) => s.id)).toEqual(['sc-a'])

    setProject('p-b')
    // 同步清空，切换瞬间不显示上一个项目的数据。
    expect(store.sessions).toEqual([])
    expect(store.scenarios).toEqual([])
    await flushPromises()
    expect(store.sessions.map((s) => s.id)).toEqual(['s-b'])
    expect(store.scenarios.map((s) => s.id)).toEqual(['sc-b'])
  })

  it('项目竞态：A 的异步加载晚于 B 返回，不覆盖 B', async () => {
    let resolveA!: (v: unknown[]) => void
    const slowA = new Promise<unknown[]>((r) => {
      resolveA = r
    })
    apiFns.aiListSessions.mockImplementation((pid: string) =>
      pid === 'p-a' ? slowA : Promise.resolve([sessionView('s-b', 'p-b')]),
    )
    apiFns.listScenarios.mockImplementation((pid: string) =>
      pid === 'p-a' ? slowA : Promise.resolve([scenarioView('sc-b', 'p-b')]),
    )
    const store = useAiTestStore()

    setProject('p-a')
    setProject('p-b')
    await flushPromises()
    expect(store.sessions.map((s) => s.id)).toEqual(['s-b'])
    expect(store.scenarios.map((s) => s.id)).toEqual(['sc-b'])

    // 旧项目请求迟到返回：必须被丢弃。
    resolveA([sessionView('s-a', 'p-a')])
    await flushPromises()
    expect(store.sessions.map((s) => s.id)).toEqual(['s-b'])
    expect(store.scenarios.map((s) => s.id)).toEqual(['sc-b'])
  })

  // ---------- 会话切换与运行生命周期 ----------

  it('会话 A 生成中切换会话：A 的运行态保留，B 不受影响', async () => {
    const store = useAiTestStore()
    await store.bindEvents()
    setProject('p-a')
    await flushPromises()

    await store.newSession()
    const sidA = store.activeSessionId!
    await store.send('生成场景')
    expect(store.streaming).toBe(true)
    emit({ sessionId: sidA, type: 'delta', delta: '正在分析' })
    expect(store.streamContent).toBe('正在分析')

    // 生成期间新建会话（B）。
    const sidB = await store.newSession()
    expect(store.activeSessionId).toBe(sidB)
    expect(store.streaming).toBe(false)
    expect(store.streamContent).toBe('')
    // 正在执行的仍是 A。
    expect(store.activeStreamSessionId).toBe(sidA)

    // 回到 A：运行态与流式内容仍在。
    await store.selectSession(sidA)
    expect(store.streaming).toBe(true)
    expect(store.streamContent).toBe('正在分析')
    expect(store.activeSessionId).toBe(sidA)
  })

  it('取消会话 A 不会错误取消会话 B', async () => {
    const store = useAiTestStore()
    await store.bindEvents()
    setProject('p-a')
    await flushPromises()

    await store.newSession()
    const sidA = store.activeSessionId!
    await store.send('a')

    const sidB = await store.newSession()
    await store.send('b')
    expect(store.runningSessionIds).toEqual([sidA, sidB])
    expect(store.activeStreamSessionId).toBe(sidB)

    await store.cancelChat(sidA)
    expect(apiFns.aiChatCancel).toHaveBeenCalledWith(sidA)
    expect(apiFns.aiChatCancel).not.toHaveBeenCalledWith(sidB)
    expect(store.runningSessionIds).toEqual([sidB])

    await store.selectSession(sidB)
    expect(store.streaming).toBe(true)
    // 不指定 sessionId 时取消的是真正正在运行的 B。
    await store.cancelChat()
    expect(apiFns.aiChatCancel).toHaveBeenCalledWith(sidB)
    expect(store.runningSessionIds).toEqual([])
    expect(store.streaming).toBe(false)
  })

  it('会话 A 的 pending 审批不会出现在 B，且 approve 只作用于所属会话', async () => {
    const store = useAiTestStore()
    await store.bindEvents()
    setProject('p-a')
    await flushPromises()

    await store.newSession()
    const sidA = store.activeSessionId!
    await store.send('a')
    emit({
      sessionId: sidA,
      type: 'pending',
      callId: 'c1',
      name: 'run_scenario',
      args: {},
      risk: 'write',
    })
    expect(store.pendingApproval?.callId).toBe('c1')

    await store.newSession()
    expect(store.activeSessionId).not.toBe(sidA)
    expect(store.pendingApproval).toBeNull()
    await store.approve(true)
    expect(apiFns.aiChatApprove).not.toHaveBeenCalled()

    await store.selectSession(sidA)
    expect(store.pendingApproval?.callId).toBe('c1')
    await store.approve(false)
    expect(apiFns.aiChatApprove).toHaveBeenCalledWith(sidA, 'c1', false)
    expect(store.pendingApproval).toBeNull()
  })

  it('会话 A 的 done 事件只结束 A 的运行状态', async () => {
    const store = useAiTestStore()
    await store.bindEvents()
    setProject('p-a')
    await flushPromises()

    await store.newSession()
    const sidA = store.activeSessionId!
    await store.send('a')
    emit({ sessionId: sidA, type: 'delta', delta: 'A 的流式输出' })

    const sidB = await store.newSession()
    await store.send('b')
    emit({ sessionId: sidB, type: 'delta', delta: 'B 的流式输出' })
    expect(store.activeStreamSessionId).toBe(sidB)

    const getCallsBefore = apiFns.aiGetSessionPage.mock.calls.length
    emit({ sessionId: sidA, type: 'done', stopReason: 'completed' })

    // A 被清理；B 仍在运行（且是当前会话）。
    expect(store.runningSessionIds).toEqual([sidB])
    expect(store.activeStreamSessionId).toBe(sidB)
    expect(store.streaming).toBe(true)
    expect(store.streamContent).toBe('B 的流式输出')
    // 非当前会话的 done 不触发消息重载。
    expect(apiFns.aiGetSessionPage.mock.calls.length).toBe(getCallsBefore)

    await store.selectSession(sidA)
    expect(store.streaming).toBe(false)
    expect(store.activeStreamSessionId).toBe(sidB)
  })

  it('项目切换期间旧项目事件不会污染新项目', async () => {
    const store = useAiTestStore()
    await store.bindEvents()
    setProject('p-a')
    await flushPromises()
    apiFns.aiListSessions.mockImplementation(async (pid: string) =>
      pid === 'p-b' ? [sessionView('s-b', 'p-b')] : [],
    )

    await store.newSession()
    const sidA = store.activeSessionId!
    await store.send('a')
    emit({ sessionId: sidA, type: 'delta', delta: 'A 正在输出' })

    setProject('p-b')
    expect(store.streaming).toBe(false)
    expect(store.messages).toEqual([])
    expect(apiFns.aiChatCancel).toHaveBeenCalledWith(sidA)
    await flushPromises()
    expect(store.sessions.map((s) => s.id)).toEqual(['s-b'])

    const getCallsBefore = apiFns.aiGetSessionPage.mock.calls.length
    emit({ sessionId: sidA, type: 'delta', delta: '旧项目的迟到事件' })
    emit({
      sessionId: sidA,
      type: 'artifact',
      artifactType: 'coverage_report',
      data: { score: 1 },
    })
    emit({ sessionId: sidA, type: 'pending', callId: 'c1', name: 'run_scenario', args: {}, risk: 'write' })
    emit({ sessionId: sidA, type: 'done' })

    expect(store.streamContent).toBe('')
    expect(store.artifacts).toEqual([])
    expect(store.pendingApproval).toBeNull()
    expect(store.messages).toEqual([])
    expect(store.activeStreamSessionId).toBeNull()
    expect(apiFns.aiGetSessionPage.mock.calls.length).toBe(getCallsBefore)
  })

  it('工具调用耗时：记录本地估算或后端返回的 durationMs', async () => {
    const store = useAiTestStore()
    await store.bindEvents()
    setProject('p-a')
    await flushPromises()
    await store.newSession()
    const sid = store.activeSessionId!
    await store.send('x')
    emit({ sessionId: sid, type: 'tool_start', callId: 'c1', name: 't1', args: {} })
    expect(store.toolCards[0]!.durationMs).toBeNull()
    emit({ sessionId: sid, type: 'tool_result', callId: 'c1', ok: true, result: {}, durationMs: 42 })
    expect(store.toolCards[0]!.durationMs).toBe(42)
    emit({ sessionId: sid, type: 'tool_start', callId: 'c2', name: 't2', args: {} })
    emit({ sessionId: sid, type: 'tool_result', callId: 'c2', ok: true, result: {} })
    expect(typeof store.toolCards[1]!.durationMs).toBe('number')
  })

  it('产物元信息：携带生成时间与所属会话标题', async () => {
    const store = useAiTestStore()
    await store.bindEvents()
    setProject('p-a')
    await flushPromises()
    await store.newSession()
    const sid = store.activeSessionId!
    store.sessions = [
      { id: sid, project_id: 'p-a', title: '场景会话', created_at: '', updated_at: '' },
    ] as never
    emit({
      sessionId: sid,
      type: 'artifact',
      artifactType: 'coverage_report',
      data: { score: 1 },
    })
    expect(store.artifactEntries).toHaveLength(1)
    const entry = store.artifactEntries[0]!
    expect(entry.artifact.type).toBe('coverage_report')
    expect(entry.sessionId).toBe(sid)
    expect(entry.sessionTitle).toBe('场景会话')
    expect(entry.createdAt).toBeTruthy()
  })

  it('删除正在运行的会话后状态正确恢复，迟到事件被忽略', async () => {
    const store = useAiTestStore()
    await store.bindEvents()
    setProject('p-a')
    await flushPromises()

    await store.newSession()
    const sidA = store.activeSessionId!
    await store.send('a')
    emit({ sessionId: sidA, type: 'delta', delta: '运行中' })
    expect(store.streaming).toBe(true)

    await store.deleteSession(sidA)
    expect(apiFns.aiChatCancel).toHaveBeenCalledWith(sidA)
    expect(apiFns.aiDeleteSession).toHaveBeenCalledWith(sidA)
    expect(store.activeSessionId).toBeNull()
    expect(store.streaming).toBe(false)
    expect(store.activeStreamSessionId).toBeNull()
    expect(store.messages).toEqual([])

    const getCallsBefore = apiFns.aiGetSessionPage.mock.calls.length
    emit({ sessionId: sidA, type: 'delta', delta: '迟到的 delta' })
    emit({ sessionId: sidA, type: 'artifact', artifactType: 'coverage_report', data: {} })
    emit({ sessionId: sidA, type: 'pending', callId: 'c1', name: 'run_scenario', args: {}, risk: 'write' })
    emit({ sessionId: sidA, type: 'done' })
    expect(store.streamContent).toBe('')
    expect(store.artifacts).toEqual([])
    expect(store.pendingApproval).toBeNull()
    expect(store.messages).toEqual([])
    expect(apiFns.aiGetSessionPage.mock.calls.length).toBe(getCallsBefore)

    // 删除后仍可正常新建会话并运行。
    await store.newSession()
    await store.send('新的开始')
    expect(store.streaming).toBe(true)
    emit({ sessionId: store.activeSessionId, type: 'done' })
    expect(store.streaming).toBe(false)
  })

  it('1000 条消息首次打开：只加载最近 50 条并保留历史游标', async () => {
    apiFns.aiListSessions.mockImplementation(async () => [sessionView('s-big', 'p-a')])
    apiFns.aiGetSessionPage.mockImplementation(async () =>
      pageOf(
        Array.from({ length: 50 }, (_, i) => messageView(951 + i)),
        true,
        951,
        1000,
      ),
    )
    const store = useAiTestStore()
    setProject('p-a')
    await flushPromises()
    await store.selectSession('s-big')
    await flushPromises()

    expect(apiFns.aiGetSessionPage).toHaveBeenCalledWith(
      expect.objectContaining({ projectId: 'p-a', sessionId: 's-big', limit: 50 }),
    )
    expect(store.messages).toHaveLength(50)
    expect(store.messages[0]!.seq).toBe(951)
    expect(store.messages[49]!.seq).toBe(1000)
    expect(store.hasOlderMessages).toBe(true)
  })

  it('5000 条消息：连续上滑加载历史、去重并保持 seq 升序', async () => {
    apiFns.aiListSessions.mockImplementation(async () => [sessionView('s-5000', 'p-a')])
    apiFns.aiGetSessionPage.mockImplementation(async (args: unknown) => {
      const a = args as { beforeSeq?: number }
      if (a.beforeSeq === undefined) {
        return pageOf(Array.from({ length: 50 }, (_, i) => messageView(4951 + i)), true, 4951, 5000)
      }
      if (a.beforeSeq === 4951) {
        return pageOf(
          [
            // 故意返回一条与当前窗口重叠的消息，验证按 id 去重。
            messageView(4951),
            ...Array.from({ length: 50 }, (_, i) => messageView(4901 + i)),
          ],
          true,
          4901,
          4950,
        )
      }
      return pageOf(Array.from({ length: 50 }, (_, i) => messageView(4851 + i)), false, 4851, 4900)
    })
    const store = useAiTestStore()
    setProject('p-a')
    await flushPromises()
    await store.selectSession('s-5000')
    await flushPromises()

    await store.loadOlderMessages()
    await store.loadOlderMessages()
    expect(store.messages).toHaveLength(150)
    expect(new Set(store.messages.map((m) => m.id)).size).toBe(150)
    expect(store.messages[0]!.seq).toBe(4851)
    expect(store.messages[149]!.seq).toBe(5000)
    expect(store.messages.every((m, i, arr) => i === 0 || arr[i - 1]!.seq < m.seq)).toBe(true)
    expect(store.hasOlderMessages).toBe(false)
  })

  it('重复触发加载历史只发一次请求', async () => {
    apiFns.aiListSessions.mockImplementation(async () => [sessionView('s-1', 'p-a')])
    apiFns.aiGetSessionPage.mockImplementationOnce(async () =>
      pageOf(Array.from({ length: 50 }, (_, i) => messageView(51 + i)), true, 51, 100),
    )
    let resolveOlder!: (v: MockPage) => void
    const olderPromise = new Promise<MockPage>((r) => {
      resolveOlder = r
    })
    apiFns.aiGetSessionPage.mockImplementationOnce(() => olderPromise)
    const store = useAiTestStore()
    setProject('p-a')
    await flushPromises()
    await store.selectSession('s-1')
    await flushPromises()

    const first = store.loadOlderMessages()
    const second = store.loadOlderMessages()
    expect(apiFns.aiGetSessionPage).toHaveBeenCalledTimes(2)
    resolveOlder(pageOf(Array.from({ length: 50 }, (_, i) => messageView(1 + i)), false, 1, 50))
    await Promise.all([first, second])
    expect(store.messages).toHaveLength(100)
  })

  it('加载旧消息期间流式输出不受影响', async () => {
    apiFns.aiListSessions.mockImplementation(async () => [sessionView('s-1', 'p-a')])
    apiFns.aiGetSessionPage.mockImplementationOnce(async () =>
      pageOf(Array.from({ length: 50 }, (_, i) => messageView(51 + i)), true, 51, 100),
    )
    apiFns.aiGetSessionPage.mockImplementationOnce(async () =>
      pageOf(Array.from({ length: 50 }, (_, i) => messageView(1 + i)), false, 1, 50),
    )
    const store = useAiTestStore()
    await store.bindEvents()
    setProject('p-a')
    await flushPromises()
    await store.selectSession('s-1')
    await flushPromises()
    await store.send('继续')
    emit({ sessionId: 's-1', type: 'delta', delta: '正在生成' })

    await store.loadOlderMessages()
    expect(store.streaming).toBe(true)
    expect(store.streamContent).toBe('正在生成')
    expect(store.messages).toHaveLength(101)
    expect(store.messages[0]!.seq).toBe(1)
  })

  it('切换会话后旧会话的分页请求迟到不会污染当前列表', async () => {
    apiFns.aiListSessions.mockImplementation(async () => [
      sessionView('s-a', 'p-a'),
      sessionView('s-b', 'p-a'),
    ])
    let resolveA!: (v: MockPage) => void
    const slowA = new Promise<MockPage>((r) => {
      resolveA = r
    })
    apiFns.aiGetSessionPage.mockImplementation((args: unknown) => {
      const a = args as { sessionId: string }
      if (a.sessionId === 's-a') return slowA
      return Promise.resolve(pageOf([messageView(7, 'user', 'B 的消息')], false, 7, 7))
    })
    const store = useAiTestStore()
    setProject('p-a')
    await flushPromises()
    const pendingA = store.selectSession('s-a')
    await store.selectSession('s-b')
    await flushPromises()
    expect(store.messages.map((m) => m.content)).toEqual(['B 的消息'])

    resolveA(pageOf([messageView(1, 'user', 'A 的迟到消息')], false, 1, 1))
    await pendingA
    await flushPromises()
    expect(store.activeSessionId).toBe('s-b')
    expect(store.messages.map((m) => m.content)).toEqual(['B 的消息'])
  })

  it('项目切换清除旧消息与分页状态', async () => {
    apiFns.aiListSessions.mockImplementation(async (pid: string) =>
      pid === 'p-a' ? [sessionView('s-a', 'p-a')] : [],
    )
    apiFns.aiGetSessionPage.mockImplementation(async () =>
      pageOf([messageView(1), messageView(2)], true, 1, 2),
    )
    const store = useAiTestStore()
    setProject('p-a')
    await flushPromises()
    await store.selectSession('s-a')
    await flushPromises()
    expect(store.messages).toHaveLength(2)

    setProject('p-b')
    expect(store.messages).toEqual([])
    expect(store.hasOlderMessages).toBe(false)
    expect(store.messagesLoadingOlder).toBe(false)
  })

  it('生成完成后按 afterSeq 增量回填，保持顺序并替换本地临时消息', async () => {
    apiFns.aiListSessions.mockImplementation(async () => [sessionView('s-1', 'p-a')])
    apiFns.aiGetSessionPage.mockImplementationOnce(async () =>
      pageOf([messageView(1), messageView(2, 'assistant', '旧回复')], false, 1, 2),
    )
    let resolveSend!: () => void
    apiFns.aiChatSend.mockImplementation(
      () =>
        new Promise<void>((r) => {
          resolveSend = r
        }),
    )
    const store = useAiTestStore()
    await store.bindEvents()
    setProject('p-a')
    await flushPromises()
    await store.selectSession('s-1')
    await flushPromises()

    const sendPromise = store.send('新问题')
    expect(store.messages.some((m) => m.id.startsWith('local-'))).toBe(true)
    apiFns.aiGetSessionPage.mockImplementationOnce(async () =>
      pageOf(
        [messageView(4, 'assistant', '新回复'), messageView(3, 'user', '新问题')],
        false,
        3,
        4,
      ),
    )
    emit({ sessionId: 's-1', type: 'done' })
    await flushPromises()
    resolveSend()
    await sendPromise
    await flushPromises()

    expect(apiFns.aiGetSessionPage).toHaveBeenLastCalledWith(
      expect.objectContaining({ sessionId: 's-1', afterSeq: 2 }),
    )
    expect(store.messages.map((m) => m.seq)).toEqual([1, 2, 3, 4])
    expect(store.messages.some((m) => m.id.startsWith('local-'))).toBe(false)
  })
})
