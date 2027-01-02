/**
 * ChatPanel 组件测试：智能滚动 / 回到底部、会话管理（搜索 / 完整列表 / 删除确认）、
 * 工具调用卡（摘要 / 展开 / 错误）、审批卡（风险与目标 / 折叠参数 / 防重复提交 / 失败恢复）、
 * 代码块复制。
 */
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { nextTick } from 'vue'

let chatListener: ((ev: { payload: unknown }) => void) | null = null
vi.mock('@tauri-apps/api/event', () => ({
  listen: vi.fn(async (_event: string, cb: (ev: { payload: unknown }) => void) => {
    chatListener = cb
    return () => {}
  }),
}))

const apiFns = {
  getProjects: vi.fn(async () => [] as unknown[]),
  listScenarios: vi.fn(async (_pid: string) => [] as unknown[]),
  aiListSessions: vi.fn(async (_pid: string) => [] as unknown[]),
  aiGetSession: vi.fn(async (_sid: string) => [] as unknown[]),
  aiGetSessionPage: vi.fn(async (_args?: unknown) => ({
    messages: [] as unknown[],
    hasMore: false,
    nextCursor: null as number | null,
    previousCursor: null as number | null,
  })),
  aiChatSend: vi.fn(async (_args: unknown) => {}),
  aiChatApprove: vi.fn(async (_sid: string, _callId: string, _ok: boolean) => {}),
  aiChatCancel: vi.fn(async (_sid: string) => {}),
  aiDeleteSession: vi.fn(async (_sid: string) => {}),
  aiAnalyzeDependencies: vi.fn(async () => ({ edges: [], nodes: [], unresolved: [], summary: '' })),
  aiAnalyzeCoverage: vi.fn(async () => ({ score: 0, dimensions: [], endpoints: [], summary: '' })),
  saveScenario: vi.fn(async (s: unknown) => s),
  saveTestCase: vi.fn(async (c: unknown) => c),
  aiSaveScenarioDraft: vi.fn(async () => 'd'),
  aiApplyScenarioDraft: vi.fn(async () => {}),
  aiListScenarioDrafts: vi.fn(async () => []),
  aiRevertScenarioDraft: vi.fn(async () => {}),
}
vi.mock('@/composables/useMiyoApi.ts', () => ({
  useMiyoApi: () => ({ pending: { value: false }, ...apiFns }),
}))
const copyTextMock = vi.fn(async (_text: string) => {})
vi.mock('@/utils/clipboard', () => ({
  copyText: (text: string) => copyTextMock(text),
}))

import ChatPanel from '@/domains/agent/components/ai/ai/ChatPanel.vue'
import ChatMarkdown from '@/domains/agent/components/ai/ai/ChatMarkdown.vue'
import { useAiTestStore } from '@/domains/agent/stores/aiTest'
import { useWorkspaceStore } from '@/stores/workspace'
import { useLocaleStore } from '@/stores/locale'

function emit(payload: Record<string, unknown>): void {
  chatListener?.({ payload })
}

function session(id: string, title: string): Record<string, unknown> {
  return {
    id,
    project_id: 'p-1',
    title,
    created_at: '2026-01-01T00:00:00.000Z',
    updated_at: '2026-01-01T00:00:00.000Z',
  }
}

function defineScrollMetrics(el: HTMLElement): { getTop: () => number } {
  let scrollTop = 0
  Object.defineProperty(el, 'scrollHeight', { configurable: true, value: 1000 })
  Object.defineProperty(el, 'clientHeight', { configurable: true, value: 300 })
  Object.defineProperty(el, 'scrollTop', {
    configurable: true,
    get: () => scrollTop,
    set: (v: number) => {
      scrollTop = v
    },
  })
  return { getTop: () => scrollTop }
}

describe('ChatPanel 交互', () => {
  beforeEach(async () => {
    vi.clearAllMocks()
    apiFns.aiGetSession.mockResolvedValue([])
    apiFns.aiGetSessionPage.mockResolvedValue({
      messages: [],
      hasMore: false,
      nextCursor: null,
      previousCursor: null,
    })
    apiFns.aiChatApprove.mockResolvedValue(undefined)
    setActivePinia(createPinia())
    useLocaleStore().setMode('zh')
    const ws = useWorkspaceStore()
    ws.project = {
      id: 'p-1',
      name: '演示项目',
      description: '',
      variables: {},
      created_at: '',
      updated_at: '',
    }
    const store = useAiTestStore()
    store.sessions = [session('s-1', '会话一')] as never
    store.activeSessionId = 's-1'
    chatListener = null
    await store.bindEvents()
  })

  it('用户上滚后暂停自动跟随，新内容出现「回到最新」提示，点击后回到底部', async () => {
    const store = useAiTestStore()
    await store.send('你好')
    const wrapper = mount(ChatPanel, { attachTo: document.body })
    await nextTick()
    const el = wrapper.find('.chat-scroll').element as HTMLElement
    const { getTop } = defineScrollMetrics(el)

    // 主动向上阅读
    el.scrollTop = 100
    el.dispatchEvent(new Event('scroll'))
    await nextTick()
    expect(store.streaming).toBe(true)

    // 流式内容变化：不应强制滚动
    emit({ sessionId: 's-1', type: 'delta', delta: '正在生成' })
    await flushPromises()
    await nextTick()
    expect(getTop()).toBe(100)
    expect(wrapper.find('.chat-jump').exists()).toBe(true)
    expect(wrapper.find('.chat-jump').text()).toContain('回到最新')

    // 点击提示后定位最新消息
    await wrapper.find('.chat-jump').trigger('click')
    expect(getTop()).toBe(1000)
    expect(wrapper.find('.chat-jump').exists()).toBe(false)
    wrapper.unmount()
  })

  it('贴底时自动跟随流式输出', async () => {
    const store = useAiTestStore()
    await store.send('你好')
    const wrapper = mount(ChatPanel, { attachTo: document.body })
    await nextTick()
    const el = wrapper.find('.chat-scroll').element as HTMLElement
    const { getTop } = defineScrollMetrics(el)
    emit({ sessionId: 's-1', type: 'delta', delta: '流式内容' })
    await nextTick()
    await nextTick()
    expect(getTop()).toBe(1000)
    expect(wrapper.find('.chat-jump').exists()).toBe(false)
    wrapper.unmount()
  })

  it('会话列表：展示完整列表、搜索、当前高亮、删除二次确认', async () => {
    const store = useAiTestStore()
    store.sessions = Array.from({ length: 8 }, (_, i) =>
      session(`s-${i + 1}`, `会话 ${i + 1}`),
    ) as never
    store.activeSessionId = 's-2'
    const wrapper = mount(ChatPanel, { attachTo: document.body })
    await nextTick()

    // 打开完整会话列表（不再只展示前 6 条）
    const openBtn = wrapper.findAll('.chat-head-actions button')[1]!
    await openBtn.trigger('click')
    expect(wrapper.findAll('.session-row')).toHaveLength(8)
    expect(wrapper.find('.session-row.active').text()).toContain('会话 2')

    // 搜索过滤
    await wrapper.find('.sessions-search-input').setValue('会话 7')
    expect(wrapper.findAll('.session-row')).toHaveLength(1)
    expect(wrapper.find('.session-open-title').attributes('title')).toBe('会话 7')

    // 删除需二次确认，确认后才调用删除接口
    await wrapper.find('.session-del').trigger('click')
    expect(apiFns.aiDeleteSession).not.toHaveBeenCalled()
    expect(wrapper.find('.session-confirm-text').exists()).toBe(true)
    const confirmBtn = wrapper
      .findAll('.session-row button')
      .find((b) => b.text() === '删除')!
    await confirmBtn.trigger('click')
    await flushPromises()
    expect(apiFns.aiDeleteSession).toHaveBeenCalledWith('s-7')
    wrapper.unmount()
  })

  it('会话切换：高亮当前会话并加载其消息', async () => {
    const store = useAiTestStore()
    store.sessions = [session('s-1', '会话一'), session('s-2', '会话二')] as never
    apiFns.aiGetSessionPage.mockResolvedValue({
      messages: [
        {
          id: 'm1',
          seq: 1,
          role: 'user',
          content: '会话二内容',
          tool_calls: null,
          tool_call_id: null,
          artifact: null,
          created_at: '2026-01-01T00:00:00.000Z',
        },
      ],
      hasMore: false,
      nextCursor: 1 as number | null,
      previousCursor: 1 as number | null,
    })
    const wrapper = mount(ChatPanel, { attachTo: document.body })
    await nextTick()
    await wrapper.findAll('.chat-head-actions button')[1]!.trigger('click')
    const rows = wrapper.findAll('.session-open')
    await rows[1]!.trigger('click')
    await flushPromises()
    expect(store.activeSessionId).toBe('s-2')
    expect(apiFns.aiGetSessionPage).toHaveBeenCalledWith(
      expect.objectContaining({ sessionId: 's-2', projectId: 'p-1' }),
    )
    expect(wrapper.text()).toContain('会话二内容')
    wrapper.unmount()
  })

  it('工具调用卡：展示参数/结果摘要、耗时与错误原因，可展开完整 JSON', async () => {
    const store = useAiTestStore()
    await store.send('分析')
    const wrapper = mount(ChatPanel, { attachTo: document.body })
    await nextTick()

    emit({
      sessionId: 's-1',
      type: 'tool_start',
      callId: 'c1',
      name: 'analyze_api_dependencies',
      args: { projectId: 'p-1', depth: 2 },
    })
    await nextTick()
    expect(wrapper.text()).toContain('analyze_api_dependencies')
    expect(wrapper.text()).toContain('执行中')
    expect(wrapper.text()).toContain('projectId=p-1')

    emit({
      sessionId: 's-1',
      type: 'tool_result',
      callId: 'c1',
      name: 'analyze_api_dependencies',
      ok: true,
      result: { summary: '依赖分析完成', edges: 3 },
    })
    await nextTick()
    expect(wrapper.text()).toContain('已完成')
    expect(wrapper.text()).toContain('依赖分析完成')

    // 展开查看完整参数与结果 JSON，并可复制
    await wrapper.find('.tc-expand').trigger('click')
    expect(wrapper.find('.tc-details').exists()).toBe(true)
    expect(wrapper.text()).toContain('"depth": 2')
    await wrapper.find('.json-copy').trigger('click')
    expect(copyTextMock).toHaveBeenCalled()
    wrapper.unmount()
  })

  it('工具调用失败时展示错误原因（含非流式持久化消息）', async () => {
    const store = useAiTestStore()
    store.messages = [
      {
        id: 'a1',
        seq: 1,
        role: 'assistant',
        content: '',
        tool_calls: [
          { id: 'call-9', function: { name: 'run_scenario', arguments: '{"scenarioId":"sc-1"}' } },
        ],
        tool_call_id: null,
        artifact: null,
        created_at: '2026-01-01T00:00:00.000Z',
      },
      {
        id: 't1',
        seq: 2,
        role: 'tool',
        content: '{"error":"scene not found"}',
        tool_calls: null,
        tool_call_id: 'call-9',
        artifact: null,
        created_at: '2026-01-01T00:00:00.000Z',
      },
    ] as never
    const wrapper = mount(ChatPanel, { attachTo: document.body })
    await nextTick()
    expect(wrapper.text()).toContain('run_scenario')
    expect(wrapper.text()).toContain('失败')
    expect(wrapper.text()).toContain('scene not found')
    wrapper.unmount()
  })

  it('待审批卡：展示风险与目标、参数折叠、提交期间防重复点击', async () => {
    const store = useAiTestStore()
    await store.send('运行场景')
    let resolveApprove!: () => void
    apiFns.aiChatApprove.mockImplementation(
      () => new Promise<void>((r) => { resolveApprove = r }),
    )
    const wrapper = mount(ChatPanel, { attachTo: document.body })
    await nextTick()
    emit({
      sessionId: 's-1',
      type: 'pending',
      callId: 'p1',
      name: 'run_scenario',
      args: { scenarioId: 'sc-1', token: 'secret' },
      risk: 'high',
    })
    await nextTick()

    expect(wrapper.text()).toContain('破坏性操作')
    expect(wrapper.text()).toContain('演示项目')
    expect(wrapper.text()).toContain('scenarioId: sc-1')
    expect(wrapper.text()).toContain('批准后 AI 将立即执行该操作')
    // 参数默认折叠
    expect(wrapper.find('.json-body').exists()).toBe(false)
    await wrapper.find('.pending-card .json-toggle').trigger('click')
    expect(wrapper.find('.json-body').exists()).toBe(true)

    const approveBtn = wrapper
      .findAll('.pending-buttons button')
      .find((b) => b.text().includes('批准'))!
    await approveBtn.trigger('click')
    await approveBtn.trigger('click')
    await nextTick()
    expect(apiFns.aiChatApprove).toHaveBeenCalledTimes(1)
    // 提交中审批卡已退出，二次点击不会重复触发
    expect(wrapper.find('.pending-card').exists()).toBe(false)
    resolveApprove()
    await flushPromises()
    expect(store.pendingApproval).toBeNull()
    wrapper.unmount()
  })

  it('审批失败后恢复待审批状态，可重试', async () => {
    const store = useAiTestStore()
    await store.send('运行场景')
    apiFns.aiChatApprove.mockRejectedValueOnce(new Error('network down'))
    const wrapper = mount(ChatPanel, { attachTo: document.body })
    await nextTick()
    emit({
      sessionId: 's-1',
      type: 'pending',
      callId: 'p2',
      name: 'run_scenario',
      args: { scenarioId: 'sc-1' },
      risk: 'write',
    })
    await nextTick()
    const denyBtn = wrapper
      .findAll('.pending-buttons button')
      .find((b) => b.text().includes('拒绝'))!
    await denyBtn.trigger('click')
    await flushPromises()
    // 失败后审批卡仍在（store 恢复 pending），按钮恢复可点
    expect(wrapper.find('.pending-card').exists()).toBe(true)
    expect(wrapper.text()).toContain('写操作')
    expect(denyBtn.attributes('disabled')).toBeUndefined()
    wrapper.unmount()
  })

  it('滚动到顶部加载更早消息并保持滚动锚点', async () => {
    const store = useAiTestStore()
    const latest = Array.from({ length: 50 }, (_, i) => ({
      id: `m-${51 + i}`,
      seq: 51 + i,
      role: 'user',
      content: `历史 ${51 + i}`,
      tool_calls: null,
      tool_call_id: null,
      artifact: null,
      created_at: '2026-01-01T00:00:00.000Z',
    }))
    const older = Array.from({ length: 50 }, (_, i) => ({
      id: `m-${1 + i}`,
      seq: 1 + i,
      role: 'user',
      content: `历史 ${1 + i}`,
      tool_calls: null,
      tool_call_id: null,
      artifact: null,
      created_at: '2026-01-01T00:00:00.000Z',
    }))
    apiFns.aiGetSessionPage
      .mockResolvedValueOnce({ messages: latest, hasMore: true, nextCursor: 100, previousCursor: 51 })
      .mockResolvedValueOnce({ messages: older, hasMore: false, nextCursor: 50, previousCursor: 1 })
    await store.selectSession('s-1')
    await flushPromises()

    const wrapper = mount(ChatPanel, { attachTo: document.body })
    await nextTick()
    const el = wrapper.find('.chat-scroll').element as HTMLElement
    let scrollTop = 0
    Object.defineProperty(el, 'scrollHeight', {
      configurable: true,
      get: () => store.messages.length * 20,
    })
    Object.defineProperty(el, 'clientHeight', { configurable: true, value: 300 })
    Object.defineProperty(el, 'scrollTop', {
      configurable: true,
      get: () => scrollTop,
      set: (v: number) => {
        scrollTop = v
      },
    })
    el.scrollTop = 0
    el.dispatchEvent(new Event('scroll'))
    await flushPromises()
    await nextTick()

    expect(apiFns.aiGetSessionPage).toHaveBeenLastCalledWith(
      expect.objectContaining({ sessionId: 's-1', beforeSeq: 51, limit: 50 }),
    )
    expect(store.messages).toHaveLength(100)
    expect(scrollTop).toBe(1000)
    wrapper.unmount()
  })
})

describe('ChatMarkdown 代码块', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    useLocaleStore().setMode('zh')
    copyTextMock.mockClear()
  })

  it('围栏代码块独立展示并可复制源码', async () => {
    const wrapper = mount(ChatMarkdown, {
      props: { source: '看下面：\n```ts\nconst a = 1\n```\n结束' },
    })
    expect(wrapper.find('.md-code').exists()).toBe(true)
    expect(wrapper.find('.md-code-lang').text()).toBe('ts')
    expect(wrapper.find('pre code').text()).toContain('const a = 1')
    await wrapper.find('.md-code-copy').trigger('click')
    expect(copyTextMock).toHaveBeenCalledWith('const a = 1')
    wrapper.unmount()
  })
})
