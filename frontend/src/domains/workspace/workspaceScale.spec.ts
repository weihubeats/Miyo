import { beforeAll, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { mount } from '@vue/test-utils'
import { nextTick } from 'vue'

vi.mock('sortablejs', () => ({ default: { create: vi.fn(() => ({ destroy: vi.fn(), option: vi.fn(), on: vi.fn() })) } }))

const backend = vi.hoisted(() => ({
  projects: [] as Array<{ id: string; name: string; description: string; variables: Record<string, string>; created_at: string; updated_at: string }>,
  active: 'p-big',
  summaries: [] as Array<{ id: string; project_id: string; folder_id: null; name: string; method: 'GET'; path: string; description: string; status: 'designing'; sort_order: number }>,
  detail: null as null | { id: string; project_id: string; folder_id: null; name: string; method: 'GET'; path: string; description: string; status: 'designing'; sort_order: number; request: ReturnType<typeof requestSpec>; created_at: string; updated_at: string },
  detailCalls: 0,
}))
function requestSpec() {
  return { params: [], headers: [], path_variables: [], auth: { type: 'none' }, body: { mode: 'none' }, active_tab: null, timeout_ms: null, follow_redirects: true, tests: null, disable_cookies: false, body_docs: {} }
}
const now = new Date().toISOString()

vi.mock('@/composables/useMiyoApi.ts', () => ({
  useMiyoApi: () => ({
    getProjects: vi.fn(async () => backend.projects),
    getActiveProject: vi.fn(async () => backend.projects.find((p) => p.id === backend.active) ?? null),
    setActiveProject: vi.fn(async (id: string) => { backend.active = id; return backend.projects.find((p) => p.id === id) ?? null }),
    listFolders: vi.fn(async () => []),
    listEndpointSummaries: vi.fn(async (pid: string) => pid === 'p-big' ? backend.summaries : []),
    listEndpoints: vi.fn(async () => []),
    getEndpoint: vi.fn(async (id: string) => { backend.detailCalls++; return backend.summaries.find((s) => s.id === id) ? { ...backend.summaries.find((s) => s.id === id)!, request: requestSpec(), created_at: now, updated_at: now } : null }),
    listEnvironments: vi.fn(async () => []),
    getActiveEnvironment: vi.fn(async () => null),
    setActiveEnvironment: vi.fn(async () => undefined),
    getGlobalVariables: vi.fn(async () => []),
    saveGlobalVariables: vi.fn(async () => undefined),
    getGlobalParams: vi.fn(async () => []),
    saveGlobalParams: vi.fn(async () => undefined),
    listExamples: vi.fn(async () => []),
    listRequestExamples: vi.fn(async () => []),
    listTestCases: vi.fn(async () => []),
    getHttpTimeoutMs: vi.fn(async () => 300000),
    listRequestHistories: vi.fn(async () => []),
    saveEndpoint: vi.fn(async (ep: unknown) => ep),
    saveFolder: vi.fn(async (f: unknown) => f),
    deleteEndpoint: vi.fn(async () => undefined),
    deleteFolder: vi.fn(async () => undefined),
    duplicateEndpoint: vi.fn(),
    executeRequest: vi.fn(),
    cancelRequest: vi.fn(),
  }),
}))
vi.mock('@/composables/useToast.ts', () => ({ useToast: () => ({ info: vi.fn(), warning: vi.fn(), error: vi.fn(), success: vi.fn() }) }))

import { useWorkspaceStore } from '@/stores/workspace'
import { useLocaleStore } from '@/stores/locale'
import EndpointTree from '@/domains/endpoint/components/EndpointTree.vue'

beforeAll(() => {
  const mem = new Map<string, string>()
  vi.stubGlobal('localStorage', { getItem: (k: string) => mem.get(k) ?? null, setItem: (k: string, v: string) => void mem.set(k, v), removeItem: (k: string) => void mem.delete(k), clear: () => void mem.clear(), length: 0, key: () => null })
})

describe('workspace 大规模接口加载', () => {
  it('1000 / 5000 / 10000 接口：摘要加载、分页渲染、搜索、切项目与详情缓存', async () => {
    for (const n of [1000, 5000, 10000]) {
      setActivePinia(createPinia())
      useLocaleStore().setMode('zh')
      localStorage.clear()
      backend.active = 'p-big'
      backend.detailCalls = 0
      backend.projects = [
        { id: 'p-big', name: 'Big', description: '', variables: {}, created_at: now, updated_at: now },
        { id: 'p-small', name: 'Small', description: '', variables: {}, created_at: now, updated_at: now },
      ]
      backend.summaries = Array.from({ length: n }, (_, i) => ({
        id: 'ep-' + i, project_id: 'p-big', folder_id: null, name: 'Endpoint ' + i,
        method: 'GET', path: '/api/' + i, description: '', status: 'designing', sort_order: i,
      }))
      const store = useWorkspaceStore()
      const t0 = performance.now()
      await store.init()
      const openMs = performance.now() - t0
      const loadedCount = store.endpoints.length
      const t1 = performance.now()
      const wrapper = mount(EndpointTree, { props: { folderId: null, search: '' }, attachTo: document.body })
      await nextTick()
      const treeMs = performance.now() - t1
      const rows = wrapper.findAll('.tree-row').length
      const t2 = performance.now()
      await wrapper.setProps({ search: 'Endpoint 999' })
      await nextTick()
      const searchMs = performance.now() - t2
      const matchedRows = wrapper.findAll('.tree-row').length
      wrapper.unmount()
      const t4 = performance.now()
      store.openEndpoint(backend.summaries[Math.floor(n / 2)]!)
      await vi.waitFor(() => expect(store.openTabs.length).toBe(1))
      const detailMs = performance.now() - t4
      const t3 = performance.now()
      await store.switchProject('p-small')
      const switchMs = performance.now() - t3
      const stats = store.snapshotStats()
      expect(openMs).toBeGreaterThan(0)
      expect(treeMs).toBeGreaterThan(0)
      expect(loadedCount).toBe(n)
      expect(rows).toBeLessThanOrEqual(200)
      expect(searchMs).toBeGreaterThan(0)
      expect(matchedRows).toBeGreaterThan(0)
      expect(switchMs).toBeGreaterThan(0)
      expect(detailMs).toBeGreaterThan(0)
      expect(backend.detailCalls).toBe(1)
      expect(stats.count).toBe(1)
      expect(stats.bytes).toBeGreaterThan(0)
      store.closeProjectTab('p-small')
    }
  }, 300000)
})
