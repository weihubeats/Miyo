/**
 * JavaMethodBrowser 组件测试：分类页签、动态分组、懒加载方法、收藏 / 最近使用、
 * 搜索防抖与高亮、高级筛选、保存的方法列表 / 插槽。
 */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import JavaMethodBrowser from './components/JavaMethodBrowser.vue'
import { useJavaAssetsStore } from './stores/javaAssets'
import { useJavaAttachStore } from './stores/javaAttach'
import { useLocaleStore } from '@/stores/locale'
import type { JavaAgentMethodInfo, SavedJavaMethod } from '@/types/miyoApi.d'

const mockApi = {
  javaDiscoverProcesses: vi.fn(),
  javaAttachProcess: vi.fn(),
  javaDetachProcess: vi.fn(),
  javaUnloadAgent: vi.fn(),
  javaAttachSessions: vi.fn(),
  javaAgentClasses: vi.fn(),
  javaAgentMethods: vi.fn(),
  javaAgentBeans: vi.fn(),
  javaAgentSpringStatus: vi.fn(),
  javaAgentInvoke: vi.fn(),
  javaAgentCancel: vi.fn(),
  javaProbePid: vi.fn(),
  listJavaProjects: vi.fn(),
  listJavaHistory: vi.fn(),
}

vi.mock('@/composables/useMiyoApi', () => ({
  useMiyoApi: () => mockApi,
}))

const snapshot = {
  pid: 4242,
  vm_start_ms: 1_000,
  agent_version: '2.0.0',
  protocol: 2,
  handshake: {
    protocol: 2,
    agent_version: '2.0.0',
    pid: 4242,
    vm_start_ms: 1_000,
    java_version: '21.0.6',
    java_vm_version: '21.0.6',
    jvm_vendor: 'Azul',
    java_home: '/jdk21',
    max_concurrent: 4,
    max_timeout_ms: 300_000,
    uptime_ms: 5,
  },
  launcher_java_home: '/jdk21',
  attached_at: '2026-12-15T00:00:00Z',
  reattached: false,
}

function classItem(
  name: string,
  category: string,
  role: string,
  beanName: string | null = null,
) {
  const idx = name.lastIndexOf('.')
  return {
    name,
    package_name: idx >= 0 ? name.slice(0, idx) : '',
    simple_name: idx >= 0 ? name.slice(idx + 1) : name,
    category,
    role,
    bean_name: beanName,
    jdk_internal: category === 'jdk_internal',
    dependency: category === 'dependency',
    array: false,
    synthetic: false,
    loader: { id: '1', name: 'AppClassLoader', identity: 1 },
    source: null,
  }
}

const businessClasses = [
  classItem('com.shop.OrderController', 'application', 'controller'),
  classItem('com.shop.OrderService', 'application', 'service', 'orderService'),
  classItem('com.shop.OrderConsumer', 'application', 'other'),
  classItem('com.shop.OrderRepository', 'application', 'repository'),
  classItem('com.shop.OrderMapper', 'application', 'repository'),
  classItem('com.shop.OrderHelper', 'application', 'other'),
]

const dependencyClass = classItem('io.netty.EventLoop', 'dependency', 'other')

function methodOf(className: string, methodName: string, annotations: string[] = []): JavaAgentMethodInfo {
  return {
    method_id: `${className}#${methodName}()`,
    class_name: className,
    declaring_class: className,
    method_name: methodName,
    signature: `Order ${methodName}()`,
    params: [
      { name: 'req', type: 'com.shop.CreateOrderRequest', generic: '', primitive: false },
      { name: 'userId', type: 'long', generic: '', primitive: true },
    ],
    param_types: ['com.shop.CreateOrderRequest', 'long'],
    return_type: 'Order',
    return_generic: '',
    static: false,
    visibility: 'public',
    synthetic: false,
    bridge: false,
    varargs: false,
    overloaded: false,
    risk: 'instance',
    risk_reason: null,
    annotations,
  }
}

const savedMethod: SavedJavaMethod = {
  id: 'm1',
  project_id: 'p1',
  folder_id: null,
  name: '创建订单',
  description: '',
  sort_order: 0,
  class_name: 'com.shop.OrderService',
  method_id: 'com.shop.OrderService#createOrder()',
  method_name: 'createOrder',
  method_signature: 'Order createOrder()',
  return_type: 'Order',
  return_generic: '',
  static_method: false,
  params: [],
  param_types: [],
  instance_kind: 'bean',
  bean_name: 'orderService',
  default_args: [],
  timeout_ms: null,
  target_mode: 'attach',
  target_hint: '',
  last_run_status: null,
  last_run_at: null,
  created_at: '',
  updated_at: '',
}

function summary() {
  return {
    processes: [],
    toolchain_count: 1,
    launcher_ready: true,
    agent_ready: true,
    scan_ms: 1,
    hints: [],
  }
}

let wrappers: Array<{ unmount: () => void }> = []

function track<T extends { unmount: () => void }>(wrapper: T): T {
  wrappers.push(wrapper)
  return wrapper
}

beforeEach(() => {
  setActivePinia(createPinia())
  useLocaleStore().setMode('zh')
  vi.clearAllMocks()
  localStorage.clear()
  wrappers = []
  mockApi.javaDiscoverProcesses.mockResolvedValue(summary())
  mockApi.javaAttachSessions.mockResolvedValue([])
  mockApi.javaAttachProcess.mockResolvedValue(snapshot)
  mockApi.javaAgentSpringStatus.mockResolvedValue({
    spring_present: false,
    contexts: [],
    capture_state: 'disabled',
  })
  mockApi.listJavaProjects.mockResolvedValue([])
  mockApi.listJavaHistory.mockResolvedValue([])
  mockApi.javaAgentClasses.mockImplementation(async (_pid: number, search?: string, _jdk?: boolean, _limit?: number, _offset?: number, options?: { includeDependencies?: boolean }) => {
    let items = [...businessClasses]
    if (options?.includeDependencies) items = items.concat([dependencyClass])
    if (search) {
      const term = search.toLowerCase()
      items = items.filter((c) => c.name.toLowerCase().includes(term))
    }
    return { total: items.length, returned: items.length, offset: 0, items }
  })
  mockApi.javaAgentMethods.mockImplementation(async (_pid: number, className: string) => {
    if (className === 'com.shop.OrderService') {
      return {
        class_name: className,
        methods: [
          methodOf(className, 'createOrder', [
            'org.springframework.web.bind.annotation.PostMapping',
          ]),
        ],
        can_instantiate: true,
        proxy: false,
      }
    }
    return {
      class_name: className,
      methods: [methodOf(className, 'handle')],
      can_instantiate: true,
      proxy: false,
    }
  })
})

afterEach(() => {
  for (const w of wrappers) w.unmount()
})

async function mountAttached(props: Record<string, unknown> = {}) {
  const store = useJavaAttachStore()
  await store.attach(4242)
  const wrapper = track(
    mount(JavaMethodBrowser, {
      props: { projectName: '订单项目', ...props },
    }),
  )
  await flushPromises()
  return { wrapper, store }
}

describe('JavaMethodBrowser 基础结构', () => {
  it('未连接：展示空态与连接入口，点击发出 goAttach', async () => {
    const wrapper = track(mount(JavaMethodBrowser, { props: { projectName: '订单项目' } }))
    expect(wrapper.text()).toContain('尚未连接本地 JVM')
    await wrapper.get('[data-testid="jmb-go-connect"]').trigger('click')
    expect(wrapper.emitted('goAttach')).toHaveLength(1)
  })

  it('四个分类页签常驻，默认项目类与方法', () => {
    const wrapper = track(mount(JavaMethodBrowser, { props: { projectName: '订单项目' } }))
    expect(wrapper.find('[data-testid="jmb-tab-recent"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="jmb-tab-favorites"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="jmb-tab-saved"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="jmb-tab-project"]').exists()).toBe(true)
    expect(wrapper.get('[data-testid="jmb-tab-project"]').classes()).toContain('active')
  })

  it('最近 / 收藏空态提示', async () => {
    const wrapper = track(mount(JavaMethodBrowser, { props: { projectName: '订单项目' } }))
    await wrapper.get('[data-testid="jmb-tab-recent"]').trigger('click')
    expect(wrapper.text()).toContain('还没有最近使用的方法')
    await wrapper.get('[data-testid="jmb-tab-favorites"]').trigger('click')
    expect(wrapper.text()).toContain('还没有收藏的方法')
  })
})

describe('JavaMethodBrowser 项目树与方法交互', () => {
  it('按实际发现的数据动态生成业务分组；依赖默认不展示，打开高级筛选后出现', async () => {
    const { wrapper } = await mountAttached()
    expect(wrapper.get('[data-testid="jmb-class-total"]').text()).toBe('6')
    expect(wrapper.find('[data-testid="jmb-group-biz:controller"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="jmb-group-biz:service"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="jmb-group-biz:consumer"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="jmb-group-biz:repository"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="jmb-group-biz:mapper"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="jmb-group-biz:other"]').exists()).toBe(true)
    // 默认不请求依赖类
    expect(wrapper.find('[data-testid="jmb-group-low:dependency"]').exists()).toBe(false)

    await wrapper.get('[data-testid="jmb-advanced-toggle"]').trigger('click')
    await flushPromises()
    expect(mockApi.javaAgentClasses).toHaveBeenLastCalledWith(
      4242,
      undefined,
      true,
      300,
      0,
      expect.objectContaining({ includeDependencies: true }),
    )
    expect(wrapper.find('[data-testid="jmb-group-low:dependency"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="jmb-advanced-hint"]').exists()).toBe(true)
  })

  it('展开类才懒加载方法；方法行展示名称 / 所属类 / 参数数量 / 返回类型 / 类型 / 可执行 / 注解', async () => {
    const { wrapper, store } = await mountAttached()
    expect(mockApi.javaAgentMethods).not.toHaveBeenCalled()
    const serviceNode = wrapper
      .findAll('[data-testid="jmb-class-node"]')
      .find((node) => node.text().includes('OrderService'))
    expect(serviceNode).toBeTruthy()
    await serviceNode!.get('[data-testid="jmb-class-toggle"]').trigger('click')
    await flushPromises()
    expect(mockApi.javaAgentMethods).toHaveBeenCalledWith(4242, 'com.shop.OrderService')
    const row = wrapper.get('[data-testid="jmb-method-row"]')
    expect(row.get('[data-testid="jmb-method-name"]').text()).toBe('createOrder')
    expect(row.get('[data-testid="jmb-method-class"]').text()).toBe('OrderService')
    expect(row.get('[data-testid="jmb-param-count"]').text()).toBe('2 个参数')
    expect(row.get('[data-testid="jmb-return-type"]').text()).toBe('Order')
    expect(row.get('[data-testid="jmb-method-type"]').text()).toBe('实例')
    expect(row.get('[data-testid="jmb-exec-badge"]').text()).toBe('可执行')
    expect(row.get('[data-testid="jmb-annotations"]').text()).toContain('@PostMapping')
    expect(store.methodCache['com.shop.OrderService']).toHaveLength(1)
  })

  it('收藏 / 取消收藏、最近使用：切换页签可见并可打开回填', async () => {
    const { wrapper, store } = await mountAttached()
    const serviceNode = wrapper
      .findAll('[data-testid="jmb-class-node"]')
      .find((node) => node.text().includes('OrderService'))
    await serviceNode!.get('[data-testid="jmb-class-toggle"]').trigger('click')
    await flushPromises()

    const row = wrapper.get('[data-testid="jmb-method-row"]')
    await row.get('[data-testid="jmb-fav-btn"]').trigger('click')
    expect(store.isFavoriteMethod('com.shop.OrderService#createOrder()')).toBe(true)
    expect(wrapper.get('[data-testid="jmb-tab-favorites"]').text()).toContain('1')

    await wrapper.get('[data-testid="jmb-tab-favorites"]').trigger('click')
    expect(wrapper.get('[data-testid="jmb-favorites-list"]').text()).toContain('createOrder')
    // 收藏页取消收藏后回到空态
    await wrapper.get('[data-testid="jmb-favorites-list"] [data-testid="jmb-fav-btn"]').trigger('click')
    expect(store.favoriteMethods).toHaveLength(0)
    expect(wrapper.text()).toContain('还没有收藏的方法')

    // 项目页打开方法 → 最近使用记录
    await wrapper.get('[data-testid="jmb-tab-project"]').trigger('click')
    const node = wrapper
      .findAll('[data-testid="jmb-class-node"]')
      .find((n) => n.text().includes('OrderService'))
    await node!.get('[data-testid="jmb-method-open"]').trigger('click')
    await flushPromises()
    expect(store.activeMethodId).toBe('com.shop.OrderService#createOrder()')
    expect(store.recentMethods[0].methodId).toBe('com.shop.OrderService#createOrder()')
    expect(wrapper.get('[data-testid="jmb-tab-recent"]').text()).toContain('1')

    await wrapper.get('[data-testid="jmb-tab-recent"]').trigger('click')
    expect(wrapper.get('[data-testid="jmb-recent-list"]').text()).toContain('createOrder')
    await wrapper.get('[data-testid="jmb-recent-list"] [data-testid="jmb-remove-btn"]').trigger('click')
    expect(store.recentMethods).toHaveLength(0)
    expect(wrapper.text()).toContain('还没有最近使用的方法')
  })
})

describe('JavaMethodBrowser 搜索', () => {
  it('搜索防抖：连续输入只触发一次后端查询；结果高亮并支持多字段命中', async () => {
    const { wrapper } = await mountAttached()
    // 先展开 OrderService 缓存方法
    const serviceNode = wrapper
      .findAll('[data-testid="jmb-class-node"]')
      .find((node) => node.text().includes('OrderService'))
    await serviceNode!.get('[data-testid="jmb-class-toggle"]').trigger('click')
    await flushPromises()
    mockApi.javaAgentClasses.mockClear()

    const input = wrapper.find('[data-testid="jmb-search-input"] input')
    await input.setValue('PostMapping')
    await input.setValue('PostMapping')
    await new Promise((resolve) => setTimeout(resolve, 300))
    await flushPromises()

    // 防抖后只查询一次
    expect(mockApi.javaAgentClasses).toHaveBeenCalledTimes(1)
    expect(mockApi.javaAgentClasses.mock.calls[0][1]).toBe('PostMapping')
    const methods = wrapper.get('[data-testid="jmb-search-methods"]')
    expect(methods.text()).toContain('createOrder')
    const hl = methods.findAll('[data-testid="jmb-highlight"]')
    expect(hl.length).toBeGreaterThan(0)
    expect(hl.some((el) => el.text() === 'PostMapping')).toBe(true)
    // 覆盖度提示
    expect(wrapper.get('[data-testid="jmb-search-scope"]').text()).toContain('已索引')
  })

  it('搜索类名：类结果高亮并可展开查看该类方法', async () => {
    const { wrapper } = await mountAttached()
    const input = wrapper.find('[data-testid="jmb-search-input"] input')
    await input.setValue('OrderService')
    await new Promise((resolve) => setTimeout(resolve, 300))
    await flushPromises()

    const classes = wrapper.get('[data-testid="jmb-search-classes"]')
    expect(classes.text()).toContain('OrderService')
    expect(classes.findAll('[data-testid="jmb-highlight"]').length).toBeGreaterThan(0)
    // 自动预取方法（受控上限）后可直接在类结果下展开
    await classes.get('[data-testid="jmb-class-toggle"]').trigger('click')
    await flushPromises()
    expect(classes.find('[data-testid="jmb-method-row"]').exists()).toBe(true)
  })
})

describe('JavaMethodBrowser 保存的方法', () => {
  it('内置保存列表：展示、打开、删除配置、收藏', async () => {
    const assets = useJavaAssetsStore()
    assets.methods = [savedMethod]
    const wrapper = track(mount(JavaMethodBrowser, { props: { projectName: '订单项目' } }))
    await wrapper.get('[data-testid="jmb-tab-saved"]').trigger('click')
    const list = wrapper.get('[data-testid="jmb-saved-list"]')
    expect(list.text()).toContain('createOrder')
    expect(list.text()).toContain('OrderService')
    await list.get('[data-testid="jmb-method-open"]').trigger('click')
    expect(wrapper.emitted('openSaved')?.[0]).toEqual(['m1'])
    await list.get('[data-testid="jmb-remove-btn"]').trigger('click')
    expect(wrapper.emitted('deleteSaved')?.[0]).toEqual([savedMethod])
    await list.get('[data-testid="jmb-fav-btn"]').trigger('click')
    expect(useJavaAttachStore().isFavoriteMethod(savedMethod.method_id)).toBe(true)
  })

  it('saved 模式通过 #saved 插槽渲染目录树，切到其他页签显示内置视图', async () => {
    const wrapper = track(
      mount(JavaMethodBrowser, {
        props: { projectName: '订单项目', initialSection: 'saved' },
        slots: { saved: '<div data-testid="custom-saved-tree">目录树</div>' },
      }),
    )
    expect(wrapper.find('[data-testid="custom-saved-tree"]').exists()).toBe(true)
    // 插槽模式下隐藏浏览器自带搜索框（目录树有自己的搜索）
    expect(wrapper.find('[data-testid="jmb-search-input"]').exists()).toBe(false)
    await wrapper.get('[data-testid="jmb-tab-favorites"]').trigger('click')
    expect(wrapper.find('[data-testid="custom-saved-tree"]').exists()).toBe(false)
    expect(wrapper.text()).toContain('还没有收藏的方法')
  })
})
