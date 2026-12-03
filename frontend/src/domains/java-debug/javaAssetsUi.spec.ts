import { beforeEach, describe, expect, it, vi } from 'vitest'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { useLocaleStore } from '@/stores/locale'
import JavaSavedTree from './components/JavaSavedTree.vue'
import JavaCreateMethodDialog from './components/JavaCreateMethodDialog.vue'
import JavaSavedMethodEditor from './components/JavaSavedMethodEditor.vue'
import type { JavaFolder, Project, SavedJavaMethod } from '@/types/miyoApi.d'

beforeEach(() => {
  setActivePinia(createPinia())
  useLocaleStore().setMode('zh')
})

const projects: Project[] = [
  { id: 'p1', name: '订单项目', description: '', variables: {}, created_at: '', updated_at: '' },
]

const folders: JavaFolder[] = [
  {
    id: 'f1',
    project_id: 'p1',
    parent_id: null,
    name: '报价模块',
    sort_order: 0,
    created_at: '',
    updated_at: '',
  },
]

const method: SavedJavaMethod = {
  id: 'm1',
  project_id: 'p1',
  folder_id: 'f1',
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
  last_run_status: 'success',
  last_run_at: '2026-12-01T00:00:00Z',
  created_at: '2026-12-01T00:00:00Z',
  updated_at: '2026-12-01T00:00:00Z',
}

describe('Java 项目方法 MVP UI 组件', () => {
  it('JavaSavedTree 渲染目录与已保存方法并支持选中', async () => {
    const wrapper = mount(JavaSavedTree, {
      props: {
        projects,
        activeProjectId: 'p1',
        folders,
        methods: [method],
        activeMethodId: null,
        search: '',
        loading: false,
      },
    })

    expect(wrapper.text()).toContain('报价模块')
    expect(wrapper.text()).toContain('试算报价')
    await wrapper.get('[data-testid="saved-method-m1"]').trigger('click')
    expect(wrapper.emitted('selectMethod')).toEqual([['m1']])
  })

  it('已保存方法可复制 Java 方法名，点击复制不选中', async () => {
    const writeText = vi.fn().mockResolvedValue(undefined)
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true })

    const wrapper = mount(JavaSavedTree, {
      props: {
        projects,
        activeProjectId: 'p1',
        folders,
        methods: [method],
        activeMethodId: null,
        search: '',
        loading: false,
      },
    })

    await wrapper.get('[data-testid="copy-method-m1"]').trigger('click')
    expect(writeText).toHaveBeenCalledWith('quote')
    expect(wrapper.emitted('selectMethod')).toBeUndefined()

    await wrapper.get('[data-testid="saved-method-m1"]').trigger('keydown', {
      key: 'c',
      metaKey: true,
    })
    expect(writeText).toHaveBeenCalledTimes(2)
  })

  it('JavaCreateMethodDialog 可粘贴签名解析并提交创建', async () => {
    const wrapper = mount(JavaCreateMethodDialog, {
      props: { open: true, folders, defaultFolderId: 'f1' },
      global: { stubs: { Modal: { template: '<div><slot /></div>' } } },
    })

    await wrapper.get('[data-testid="java-create-class"]').setValue('com.example.PriceService')
    await wrapper
      .get('[data-testid="java-create-sig-input"]')
      .setValue('public PriceResult quote(String sku, int count)')
    await wrapper.get('[data-testid="java-create-parse-btn"]').trigger('click')
    await wrapper.get('[data-testid="java-create-submit"]').trigger('click')

    const emitted = wrapper.emitted('create')
    expect(emitted).toBeTruthy()
    const payload = emitted![0]![0] as { methodId: string; params: unknown[] }
    expect(payload.methodId).toBe('com.example.PriceService#quote(String,int)')
    expect(payload.params).toHaveLength(2)
  })

  it('JavaSavedMethodEditor 离线可编辑保存、未连接目标禁止执行、已连接可触发执行', async () => {
    const wrapper = mount(JavaSavedMethodEditor, {
      props: {
        method,
        folders,
        name: method.name,
        description: '',
        folderId: 'f1',
        argsJson: JSON.stringify(['SKU-1', 2], null, 2),
        editMode: 'form',
        instanceKind: 'bean',
        newConsent: false,
        timeoutOverride: null,
        dirty: true,
        saving: false,
        invoking: false,
        targetReady: false,
        targetLabel: '未连接执行目标',
      },
      global: { stubs: { JsonCodeMirror: true, Modal: true } },
    })

    expect(wrapper.get('[data-testid="java-saved-run-btn"]').attributes('disabled')).toBeDefined()
    await wrapper.get('[data-testid="java-saved-save-btn"]').trigger('click')
    expect(wrapper.emitted('save')).toBeTruthy()

    await wrapper.setProps({ targetReady: true, targetLabel: 'PID 50063' })
    expect(wrapper.get('[data-testid="java-saved-run-btn"]').attributes('disabled')).toBeUndefined()
    await wrapper.get('[data-testid="java-saved-run-btn"]').trigger('click')
    expect(wrapper.emitted('run')).toBeTruthy()

    const writeText = vi.fn().mockResolvedValue(undefined)
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true })
    await wrapper.get('[data-testid="java-saved-copy-method"]').trigger('click')
    expect(writeText).toHaveBeenCalledWith('quote')
  })

  it('JavaSavedTree 支持跨层级目录展示并配置了 SortableJS 跨目录拖拽与排序', () => {
    const nestedFolders: JavaFolder[] = [
      ...folders,
      {
        id: 'f2',
        project_id: 'p1',
        parent_id: 'f1',
        name: '子模块',
        sort_order: 0,
        created_at: '',
        updated_at: '',
      },
      {
        id: 'f3',
        project_id: 'p1',
        parent_id: 'f2',
        name: '三级目录',
        sort_order: 0,
        created_at: '',
        updated_at: '',
      },
    ]
    const wrapper = mount(JavaSavedTree, {
      props: {
        projects,
        activeProjectId: 'p1',
        folders: nestedFolders,
        methods: [method, { ...method, id: 'm2', name: '子方法', folder_id: 'f3' }],
        activeMethodId: null,
        search: '',
        loading: false,
      },
    })
    expect(wrapper.text()).toContain('子模块')
    expect(wrapper.text()).toContain('三级目录')
    expect(wrapper.text()).toContain('子方法')

    const nodeSrc = readFileSync(
      join(process.cwd(), 'src/domains/java-debug/components/JavaSavedTreeNode.vue'),
      'utf8',
    )
    expect(nodeSrc).toMatch(/forceFallback:\s*true/)
    expect(nodeSrc).toMatch(/name:\s*'java-methods'/)
    expect(nodeSrc).toMatch(/name:\s*'java-folders'/)
  })
})
