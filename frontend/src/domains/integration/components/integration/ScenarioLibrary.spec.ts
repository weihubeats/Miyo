import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { shallowMount } from '@vue/test-utils'
import { nextTick } from 'vue'
import type { ScenarioLibraryItem } from '@/types/miyoApi.d'

vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn(async () => null) }))
vi.mock('vue-router', () => ({ useRouter: () => ({ push: vi.fn() }) }))
vi.mock('@/composables/useToast.ts', () => ({
  useToast: () => ({ info: vi.fn(), warning: vi.fn(), error: vi.fn(), success: vi.fn() }),
}))
vi.mock('@/composables/useMiyoApi.ts', () => ({
  useMiyoApi: () => ({
    deleteScenarios: vi.fn(async () => 0),
    moveScenarios: vi.fn(async () => 0),
    addScenarioTags: vi.fn(async () => 0),
    setScenariosFavorite: vi.fn(async () => undefined),
    saveScenario: vi.fn(),
    listScenarioSummaries: vi.fn(async () => []),
    listScenarioFolders: vi.fn(async () => []),
    runScenarioMatrix: vi.fn(),
    runScenario: vi.fn(),
  }),
}))
vi.mock('@/composables/useTauriEvent.ts', () => ({ useTauriEvent: vi.fn() }))
vi.mock('@/utils/exportPrefs.ts', () => ({ exportRedactSensitive: { value: false } }))

import ScenarioLibrary from '@/domains/integration/components/integration/ScenarioLibrary.vue'
import { useIntegrationStore } from '@/domains/integration/stores/integration'
import { useLocaleStore } from '@/stores/locale'

function scenario(i: number): ScenarioLibraryItem {
  const now = '2026-01-01T00:00:00.000Z'
  return {
    last_run: null,
    run_count: 0,
    ok_run_count: 0,
    fail_run_count: 0,
    id: 's-' + i,
    project_id: 'p-1',
    name: '场景 ' + i,
    description: '',
    category: '',
    folder_id: null,
    tags: [],
    favorite: false,
    sort_order: i,
    steps: [],
    script: null,
    setup: [],
    teardown: [],
    teardown_enabled: true,
    data_sets: [],
    variables: [],
    created_at: now,
    updated_at: now,
  }
}

function seed(count: number): void {
  const store = useIntegrationStore()
  store.projectId = 'p-1'
  store.libraryItems = Array.from({ length: count }, (_, i) => scenario(i))
  store.libraryLoaded = true
  store.libraryLoading = false
  store.folders = []
  store.clearSelection()
  store.libraryView.scrollTop = 0
  store.libraryView.projectIdAtScroll = null
  store.libraryView.viewMode = 'list'
  store.libraryView.search = ''
  store.libraryView.folderFilter = null
  store.libraryView.categoryFilter = null
  store.libraryView.statusFilter = 'all'
  store.libraryView.favoritesOnly = false
  store.libraryView.sortBy = 'default'
}

describe('ScenarioLibrary 大列表与交互', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    useLocaleStore().setMode('zh')
  })

  it('1000 条场景列表视图只挂载视口窗口，拖拽负载与多选仍工作', async () => {
    seed(1000)
    const store = useIntegrationStore()
    const wrapper = shallowMount(ScenarioLibrary, { attachTo: document.body })
    await nextTick()
    const rows = wrapper.findAll('.lib-row')
    expect(rows.length).toBeGreaterThan(0)
    expect(rows.length).toBeLessThan(80)

    await rows[0]!.trigger('dragstart')
    expect(store.scenarioDrag.kind).toBe('scenario')
    expect(store.scenarioDrag.ids).toEqual(['s-0'])

    await rows[0]!.find('.lib-check').setValue(true)
    expect(store.selectedScenarioIds).toEqual(['s-0'])
    wrapper.unmount()
    document.body.innerHTML = ''
  })

  it('卡片视图分批渲染并显示剩余数量', async () => {
    seed(1000)
    useIntegrationStore().libraryView.viewMode = 'card'
    const wrapper = shallowMount(ScenarioLibrary, { attachTo: document.body })
    await nextTick()
    expect(wrapper.findAll('.lib-card')).toHaveLength(60)
    expect(wrapper.find('.lib-more').exists()).toBe(true)
    wrapper.unmount()
    document.body.innerHTML = ''
  })

  it('路由往返后恢复列表滚动位置', async () => {
    seed(1000)
    const store = useIntegrationStore()
    const first = shallowMount(ScenarioLibrary, { attachTo: document.body })
    await nextTick()
    const list = first.find('.lib-list')
    ;(list.element as HTMLElement).scrollTop = 500
    await list.trigger('scroll')
    expect(store.libraryView.scrollTop).toBe(500)
    expect(store.libraryView.projectIdAtScroll).toBe('p-1')
    first.unmount()

    const second = shallowMount(ScenarioLibrary, { attachTo: document.body })
    await nextTick()
    await nextTick()
    expect((second.find('.lib-list').element as HTMLElement).scrollTop).toBe(500)
    second.unmount()
    document.body.innerHTML = ''
  })
})
