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
const apiFns = {
  aiGetSession: vi.fn(async (_sessionId: string) => [] as unknown[]),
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
  apiFns.aiGetSession.mockReset().mockImplementation(async () => [])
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
    // done 触发 reload → aiGetSession 被调用。
    expect(apiFns.aiGetSession).toHaveBeenCalledWith(sid)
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

    const getCallsBefore = apiFns.aiGetSession.mock.calls.length
    emit({ sessionId: sidA, type: 'done', stopReason: 'completed' })

    // A 被清理；B 仍在运行（且是当前会话）。
    expect(store.runningSessionIds).toEqual([sidB])
    expect(store.activeStreamSessionId).toBe(sidB)
    expect(store.streaming).toBe(true)
    expect(store.streamContent).toBe('B 的流式输出')
    // 非当前会话的 done 不触发消息重载。
    expect(apiFns.aiGetSession.mock.calls.length).toBe(getCallsBefore)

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

    const getCallsBefore = apiFns.aiGetSession.mock.calls.length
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
    expect(apiFns.aiGetSession.mock.calls.length).toBe(getCallsBefore)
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

    const getCallsBefore = apiFns.aiGetSession.mock.calls.length
    emit({ sessionId: sidA, type: 'delta', delta: '迟到的 delta' })
    emit({ sessionId: sidA, type: 'artifact', artifactType: 'coverage_report', data: {} })
    emit({ sessionId: sidA, type: 'pending', callId: 'c1', name: 'run_scenario', args: {}, risk: 'write' })
    emit({ sessionId: sidA, type: 'done' })
    expect(store.streamContent).toBe('')
    expect(store.artifacts).toEqual([])
    expect(store.pendingApproval).toBeNull()
    expect(store.messages).toEqual([])
    expect(apiFns.aiGetSession.mock.calls.length).toBe(getCallsBefore)

    // 删除后仍可正常新建会话并运行。
    await store.newSession()
    await store.send('新的开始')
    expect(store.streaming).toBe(true)
    emit({ sessionId: store.activeSessionId, type: 'done' })
    expect(store.streaming).toBe(false)
  })
})
