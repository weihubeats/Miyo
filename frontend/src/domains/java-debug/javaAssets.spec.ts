import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { useJavaAssetsStore } from './stores/javaAssets'
import type { SavedJavaMethod } from '@/types/miyoApi.d'

const mockApi = {
  getProjects: vi.fn(),
  listJavaFolders: vi.fn(),
  saveJavaFolder: vi.fn(),
  deleteJavaFolder: vi.fn(),
  applyJavaTreeOrder: vi.fn(),
  listSavedJavaMethods: vi.fn(),
  getSavedJavaMethod: vi.fn(),
  saveSavedJavaMethod: vi.fn(),
  deleteSavedJavaMethod: vi.fn(),
  listSavedJavaMethodHistory: vi.fn(),
  runSavedJavaMethod: vi.fn(),
}

vi.mock('@/composables/useMiyoApi', () => ({
  useMiyoApi: () => mockApi,
}))

function sampleMethod(overrides: Partial<SavedJavaMethod> = {}): SavedJavaMethod {
  return {
    id: 'm1',
    project_id: 'p1',
    folder_id: null,
    name: '试算报价',
    description: '',
    sort_order: 0,
    class_name: 'com.example.PriceService',
    method_id: 'com.example.PriceService#quote(String,int)',
    method_name: 'quote',
    method_signature: 'PriceResult quote(String, int)',
    return_type: 'PriceResult',
    return_generic: '',
    static_method: false,
    params: [
      { name: 'sku', type_name: 'String', generic_type: '', required: false },
      { name: 'count', type_name: 'int', generic_type: '', required: true },
    ],
    param_types: ['String', 'int'],
    instance_kind: 'bean',
    bean_name: 'priceService',
    default_args: ['SKU-1', 2],
    timeout_ms: null,
    target_mode: 'attach',
    target_hint: '',
    last_run_status: null,
    last_run_at: null,
    created_at: '2026-12-01T00:00:00Z',
    updated_at: '2026-12-01T00:00:00Z',
    ...overrides,
  }
}

describe('javaAssets store', () => {
  beforeEach(() => {
    localStorage.clear()
    vi.clearAllMocks()
    setActivePinia(createPinia())
  })

  it('loads project assets, selects method, tracks dirty draft, saves and runs', async () => {
    const m1 = sampleMethod()
    mockApi.getProjects.mockResolvedValue([
      { id: 'p1', name: '订单项目', description: '', variables: {}, created_at: '', updated_at: '' },
    ])
    mockApi.listJavaFolders.mockResolvedValue([])
    mockApi.listSavedJavaMethods.mockResolvedValue([m1])
    mockApi.listSavedJavaMethodHistory.mockResolvedValue([])

    const store = useJavaAssetsStore()
    await store.loadProjects()

    expect(store.activeProjectId).toBe('p1')
    expect(store.methods).toHaveLength(1)

    store.selectMethod('m1')
    expect(store.activeMethod?.name).toBe('试算报价')
    expect(store.dirty).toBe(false)
    expect(JSON.parse(store.draftArgsJson)).toEqual(['SKU-1', 2])

    // 修改草稿后 dirty 变为 true
    store.draftArgsJson = JSON.stringify(['SKU-2', 5], null, 2)
    expect(store.dirty).toBe(true)

    const savedM1 = sampleMethod({ default_args: ['SKU-2', 5] })
    mockApi.saveSavedJavaMethod.mockResolvedValue(savedM1)
    await store.saveCurrentMethod()
    expect(store.dirty).toBe(false)

    mockApi.runSavedJavaMethod.mockResolvedValue({
      invocation_id: 'inv-1',
      method_id: m1.method_id,
      status: 'success',
      result: { total: 100 },
      result_truncated: false,
      duration_ms: 12.3,
    })
    const resp = await store.runCurrent({ pid: 50063 })
    expect(resp?.status).toBe('success')
    expect(store.methods[0]!.last_run_status).toBe('success')
    expect(mockApi.runSavedJavaMethod).toHaveBeenCalledWith('m1', {
      pid: 50063,
      javaProjectId: null,
      arguments: ['SKU-2', 5],
      instanceKind: 'bean',
      newConsent: undefined,
      timeoutMs: undefined,
      environmentId: null,
    })
  })

  it('supports moving methods across folders, reordering, and preventing folder cycles', async () => {
    const f1 = {
      id: 'f1',
      project_id: 'p1',
      parent_id: null,
      name: '目录A',
      sort_order: 0,
      created_at: '2026-12-01T00:00:00Z',
      updated_at: '2026-12-01T00:00:00Z',
    }
    const f2 = {
      id: 'f2',
      project_id: 'p1',
      parent_id: null,
      name: '目录B',
      sort_order: 1,
      created_at: '2026-12-01T00:01:00Z',
      updated_at: '2026-12-01T00:01:00Z',
    }
    const m1 = sampleMethod({ id: 'm1', folder_id: null, sort_order: 0 })
    const m2 = sampleMethod({ id: 'm2', name: '方法2', folder_id: 'f1', sort_order: 0 })
    mockApi.getProjects.mockResolvedValue([
      { id: 'p1', name: '订单项目', description: '', variables: {}, created_at: '', updated_at: '' },
    ])
    mockApi.listJavaFolders.mockResolvedValue([f1, f2])
    mockApi.listSavedJavaMethods.mockResolvedValue([m1, m2])
    mockApi.listSavedJavaMethodHistory.mockResolvedValue([])
    mockApi.applyJavaTreeOrder.mockResolvedValue(undefined)

    const store = useJavaAssetsStore()
    await store.loadProjects()
    store.selectMethod('m1')

    // 把根目录下已打开的 m1 拖入 f1 首位：同步更新 draftFolderId
    await store.moveMethod('m1', 'f1', 0)
    expect(store.draftFolderId).toBe('f1')
    expect(store.methods.find((m) => m.id === 'm1')?.folder_id).toBe('f1')
    expect(store.methods.find((m) => m.id === 'm1')?.sort_order).toBe(0)
    expect(store.methods.find((m) => m.id === 'm2')?.sort_order).toBe(1)
    expect(mockApi.applyJavaTreeOrder).toHaveBeenLastCalledWith(
      'p1',
      [],
      expect.arrayContaining([
        { id: 'm1', folder_id: 'f1', sort_order: 0 },
        { id: 'm2', folder_id: 'f1', sort_order: 1 },
      ]),
    )

    // 同目录重排：把 m2 放回 m1 前面
    await store.reorderMethodsInFolder('f1', ['m2', 'm1'])
    expect(store.methods.filter((m) => m.folder_id === 'f1').map((m) => m.id)).toEqual(['m2', 'm1'])

    // 把 f2 移入 f1，再尝试把 f1 移入 f2（成环应被跳过）
    await store.moveFolder('f2', 'f1', 0)
    expect(store.folders.find((f) => f.id === 'f2')?.parent_id).toBe('f1')
    mockApi.applyJavaTreeOrder.mockClear()
    await store.moveFolder('f1', 'f2', 0)
    expect(mockApi.applyJavaTreeOrder).not.toHaveBeenCalled()
  })
})
