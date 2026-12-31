/**
 * ArtifactPanel 组件测试：空态引导、产物元信息（生成时间 / 所属会话）、
 * 正文收起展开、类型操作入口保留。
 */
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { nextTick } from 'vue'

const apiFns = {
  getProjects: vi.fn(async () => [] as unknown[]),
  listScenarios: vi.fn(async (_pid: string) => [] as unknown[]),
  aiListSessions: vi.fn(async (_pid: string) => [] as unknown[]),
  aiGetSession: vi.fn(async (_sid: string) => [] as unknown[]),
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

import ArtifactPanel from '@/domains/agent/components/ai/ai/ArtifactPanel.vue'
import { useAiTestStore } from '@/domains/agent/stores/aiTest'
import { useWorkspaceStore } from '@/stores/workspace'
import { useLocaleStore } from '@/stores/locale'

function coverageMessage(): Record<string, unknown> {
  return {
    id: 'm1',
    seq: 1,
    role: 'artifact',
    content: '',
    tool_calls: null,
    tool_call_id: null,
    artifact: {
      type: 'coverage_report',
      data: { score: 87, dimensions: [], endpoints: [], summary: '覆盖良好' },
    },
    created_at: '2026-01-01T12:00:00.000Z',
  }
}

function setupStore(): ReturnType<typeof useAiTestStore> {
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
  return useAiTestStore()
}

describe('ArtifactPanel', () => {
  beforeEach(() => {
    vi.clearAllMocks()
  })

  it('无产物时展示有用引导而非空白', async () => {
    const store = setupStore()
    store.sessions = [] as never
    const wrapper = mount(ArtifactPanel)
    await nextTick()
    expect(wrapper.find('.ap-empty').exists()).toBe(true)
    expect(wrapper.text()).toContain('还没有生成产物')
    expect(wrapper.text()).toContain('场景草稿')
    wrapper.unmount()
  })

  it('展示产物生成时间与所属会话，并支持正文收起 / 展开', async () => {
    const store = setupStore()
    store.sessions = [
      {
        id: 's-1',
        project_id: 'p-1',
        title: '覆盖率会话',
        created_at: '',
        updated_at: '',
      },
    ] as never
    store.activeSessionId = 's-1'
    store.messages = [coverageMessage()] as never
    store.activeArtifactType = 'coverage_report'
    const wrapper = mount(ArtifactPanel)
    await nextTick()

    expect(wrapper.find('.ap-meta').exists()).toBe(true)
    expect(wrapper.text()).toContain('生成于')
    expect(wrapper.text()).toContain('覆盖率会话')
    expect(wrapper.text()).toContain('覆盖良好')
    expect(wrapper.text()).toContain('87')

    // 正文收起
    await wrapper.find('.ap-content-toggle').trigger('click')
    expect(wrapper.find('.ap-content').attributes('style')).toContain('display: none')
    // 再次展开
    await wrapper.find('.ap-content-toggle').trigger('click')
    expect(wrapper.find('.ap-content').attributes('style') ?? '').not.toContain('display: none')
    wrapper.unmount()
  })

  it('场景草稿保留保存操作入口，右栏可整体收起', async () => {
    const store = setupStore()
    store.sessions = [
      { id: 's-1', project_id: 'p-1', title: '场景会话', created_at: '', updated_at: '' },
    ] as never
    store.activeSessionId = 's-1'
    store.messages = [
      {
        id: 'a1',
        seq: 1,
        role: 'artifact',
        content: '',
        tool_calls: null,
        tool_call_id: null,
        artifact: {
          type: 'scenario_draft',
          data: {
            scenario: { id: 'sc-1', name: '下单链路', steps: [] },
            var_dependencies: [],
            write_operations: [],
            adjustments: [],
            warnings: [],
          },
        },
        created_at: '2026-01-01T12:00:00.000Z',
      },
    ] as never
    store.activeArtifactType = 'scenario_draft'
    const wrapper = mount(ArtifactPanel)
    await nextTick()
    expect(wrapper.find('.action-row button').text()).toContain('保存场景')

    // 整栏收起
    await wrapper.find('.ap-toggle').trigger('click')
    expect(store.artifactPanelOpen).toBe(false)
    expect(wrapper.find('.ap-content').exists()).toBe(false)
    wrapper.unmount()
  })
})
