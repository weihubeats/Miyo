/**
 * javaAttach store spec：Agent 数据归一（方法 / 类 → v1 形状）、attach 会话
 * 状态机（attach → detach → 重连）、收藏 / 实例策略。IPC 全 mock（不触后端）。
 */
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { setActivePinia, createPinia } from 'pinia'
import { useJavaAttachStore, normalizeClass, normalizeMethod } from './stores/javaAttach'
import { useLocaleStore } from '@/stores/locale'
import type { JavaMethodInfo } from '@/types/miyoApi.d'

// IPC mock（useMiyoApi 在 store setup 中取用）
const mockApi = {
  javaDiscoverProcesses: vi.fn(),
  javaAttachProcess: vi.fn(),
  javaDetachProcess: vi.fn(),
  javaUnloadAgent: vi.fn(),
  javaAttachSessions: vi.fn(),
  javaAgentClasses: vi.fn(),
  javaAgentMethods: vi.fn(),
  javaAgentClassDetail: vi.fn(),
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
    port: 49_152,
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
  attached_at: '2026-11-18T00:00:00Z',
  reattached: false,
}

const agentMethod = {
  method_id: 'com.example.C#add(long,long)',
  class_name: 'com.example.C',
  declaring_class: 'com.example.C',
  method_name: 'add',
  signature: 'static long add(long, long)',
  params: [
    { name: 'a', type: 'long', generic: '', primitive: true },
    { name: 'b', type: 'long', generic: '', primitive: true },
  ],
  param_types: ['long', 'long'],
  return_type: 'long',
  return_generic: '',
  static: true,
  visibility: 'public',
  synthetic: false,
  bridge: false,
  varargs: false,
  overloaded: false,
  risk: 'safe',
  risk_reason: null,
}

describe('normalize helpers', () => {
  it('agent 方法 → v1 形状（JavaMethodPanel 复用）', () => {
    const normalized = normalizeMethod(agentMethod as never)
    expect(normalized.method_id).toBe('com.example.C#add(long,long)')
    expect(normalized.static_method).toBe(true)
    expect(normalized.params[0]).toEqual({
      name: 'a',
      type_name: 'long',
      generic_type: '',
      required: true,
    })
    expect(normalized.overloaded).toBe(false)
  })

  it('agent 类行 → v1 形状（method_count 未知为 -1）', () => {
    const normalized = normalizeClass({
      name: 'com.example.PlainApp',
      package_name: 'com.example',
      simple_name: 'PlainApp',
      jdk_internal: false,
      array: false,
      synthetic: false,
      loader: { id: '1', name: 'AppClassLoader', identity: 1 },
      category: 'application',
      role: 'other',
      bean_name: 'plainApp',
      source: {
        kind: 'app_classes_dir',
        location: 'file:/app/target/classes/',
        label: 'classes',
        evidence: '目录型 classes 输出',
      },
    })
    expect(normalized.class_name).toBe('com.example.PlainApp')
    expect(normalized.method_count).toBe(-1)
    expect(normalized.bean_name).toBe('plainApp')
    // 分类信息透传（分组树 + 证据 tooltip）
    expect(normalized.category).toBe('application')
    expect(normalized.role).toBe('other')
    expect(normalized.category_evidence).toBe('目录型 classes 输出')
  })
})

describe('javaAttach store', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    useLocaleStore().setMode('zh')
    vi.clearAllMocks()
    localStorage.clear()
    mockApi.javaDiscoverProcesses.mockResolvedValue({
      processes: [],
      toolchain_count: 2,
      launcher_ready: true,
      agent_ready: true,
      scan_ms: 5,
      hints: [],
    })
    mockApi.javaAttachSessions.mockResolvedValue([])
    mockApi.javaAgentClasses.mockResolvedValue({
      total: 1,
      returned: 1,
      offset: 0,
      items: [
        { name: 'com.example.PlainApp', package_name: 'com.example', simple_name: 'PlainApp' },
      ],
    })
    mockApi.javaAgentMethods.mockResolvedValue({
      class_name: 'com.example.C',
      methods: [agentMethod],
      can_instantiate: true,
      proxy: false,
    })
    mockApi.listJavaProjects.mockResolvedValue([
      {
        id: 'proj-1',
        name: 'PID 4242',
        mode: 'attach',
        attach_pid: 4242,
        runtime_endpoint: 'attach://4242',
        timeout_ms: 30000,
        max_result_bytes: 1048576,
        max_concurrent: 4,
        description: '',
        created_at: '',
        updated_at: '',
      },
    ])
    mockApi.listJavaHistory.mockResolvedValue([])
  })

  it('attach 成功：会话入表 + 类清单加载 + 历史项目解析', async () => {
    mockApi.javaAttachProcess.mockResolvedValue(snapshot)
    mockApi.javaAgentSpringStatus.mockResolvedValue({
      spring_present: false,
      contexts: [],
      capture_state: 'disabled',
    })
    const store = useJavaAttachStore()
    const ok = await store.attach(4242)
    expect(ok).toBe(true)
    expect(store.attached).toBe(true)
    expect(store.activePid).toBe(4242)
    expect(store.classes).toHaveLength(1)
    expect(store.classes[0].class_name).toBe('com.example.PlainApp')
    await store.loadHistory()
    expect(store.historyProjectId).toBe('proj-1')
  })

  it('attach 后方法选择：v1 形状 + 原始 agent 方法并存', async () => {
    mockApi.javaAttachProcess.mockResolvedValue(snapshot)
    mockApi.javaAgentSpringStatus.mockResolvedValue({
      spring_present: false,
      contexts: [],
      capture_state: 'disabled',
    })
    const store = useJavaAttachStore()
    await store.attach(4242)
    await store.selectClass('com.example.C')
    expect(store.methods[0].method_id).toBe('com.example.C#add(long,long)')
    store.selectMethod(store.methods[0])
    expect(store.activeAgentMethod?.risk).toBe('safe')
    // 实例策略默认 auto → 静态方法归 static
    await store.invoke()
    expect(mockApi.javaAgentInvoke).toHaveBeenCalled()
    const call = mockApi.javaAgentInvoke.mock.calls[0]
    expect(call[1].instance.kind).toBe('static')
    expect(call[1].paramTypes).toEqual(['long', 'long'])
  })

  it('detach：会话移除 + 发现状态清空', async () => {
    mockApi.javaAttachProcess.mockResolvedValue(snapshot)
    mockApi.javaAgentSpringStatus.mockResolvedValue({
      spring_present: false,
      contexts: [],
      capture_state: 'disabled',
    })
    mockApi.javaDetachProcess.mockResolvedValue(undefined)
    const store = useJavaAttachStore()
    await store.attach(4242)
    expect(store.attached).toBe(true)
    await store.detach(4242)
    expect(store.attached).toBe(false)
    expect(store.classes).toHaveLength(0)
    expect(store.activePid).toBeNull()
    expect(store.connectionState).toBe('disconnected')
    expect(store.lastDisconnectedPid).toBe(4242)
  })

  it('invoke 业务异常不算链路错误：响应原样保留', async () => {
    mockApi.javaAttachProcess.mockResolvedValue(snapshot)
    mockApi.javaAgentSpringStatus.mockResolvedValue({
      spring_present: false,
      contexts: [],
      capture_state: 'disabled',
    })
    mockApi.javaAgentInvoke.mockResolvedValue({
      invocation_id: 'i-1',
      method_id: 'com.example.C#add(long,long)',
      status: 'failed',
      result: null,
      result_truncated: false,
      exception: {
        exception_type: 'java.lang.ArithmeticException',
        message: '除数不能为 0',
        stack_trace: ['com.example.C.add(C.java:9)'],
        cause_chain: [],
      },
      duration_ms: 1.2,
    })
    const store = useJavaAttachStore()
    await store.attach(4242)
    await store.selectClass('com.example.C')
    store.selectMethod(store.methods[0])
    const resp = await store.invoke()
    expect(resp?.status).toBe('failed')
    expect(resp?.exception?.exception_type).toBe('java.lang.ArithmeticException')
    expect(store.lastResponse?.terminated).toBeUndefined()
  })

  it('断开后会话不复活：扫描结果的滞后 attached 不得重建会话', async () => {
    mockApi.javaAttachProcess.mockResolvedValue(snapshot)
    mockApi.javaAgentSpringStatus.mockResolvedValue({
      spring_present: false,
      contexts: [],
      capture_state: 'disabled',
    })
    const store = useJavaAttachStore()
    await store.attach(4242)
    expect(store.sessions.has(4242)).toBe(true)

    // 断开：后端会话移除，本地也移除
    mockApi.javaDetachProcess.mockResolvedValue(undefined)
    mockApi.javaAttachSessions.mockResolvedValue([])
    await store.detach(4242)
    expect(store.sessions.has(4242)).toBe(false)

    // 下一轮轮询：进程扫描快照仍是断开前的旧值（attached=true）
    mockApi.javaDiscoverProcesses.mockResolvedValue({
      processes: [
        {
          pid: 4242,
          main_class: 'com.example.App',
          display_name: 'com.example.App',
          command_line: 'java com.example.App',
          java_executable: '/jdk/bin/java',
          java_home: '/jdk',
          java_version: '17.0.16',
          jvm_vendor: 'Azul',
          kind: 'jdk',
          started_at: '',
          elapsed: '01:00',
          uid: '501',
          attachable: true,
          attach_block_reason: null,
          attached: true,
          source: 'os_scan',
        },
      ],
      toolchain_count: 1,
      launcher_ready: true,
      agent_ready: true,
      scan_ms: 3,
      hints: [],
    })
    await store.loadProcesses()
    // 会话表仍是空的（旧实现会在这里把 4242 塞回来，界面「已连接」复活）
    expect(store.sessions.has(4242)).toBe(false)
  })

  it('参数骨架：集合 / Map 给可执行默认，DTO 用上次参数回填', async () => {
    localStorage.clear()
    mockApi.javaAttachProcess.mockResolvedValue(snapshot)
    mockApi.javaAgentSpringStatus.mockResolvedValue({
      spring_present: false,
      contexts: [],
      capture_state: 'disabled',
    })
    const store = useJavaAttachStore()
    await store.attach(4242)

    const bare: JavaMethodInfo = {
      method_id: 'com.example.C#build(java.util.List,java.util.Map)',
      class_name: 'com.example.C',
      method_name: 'build',
      signature: 'void build(List, Map)',
      return_type: 'void',
      return_generic: 'void',
      static_method: false,
      visibility: 'public',
      overloaded: false,
      declaring_class: 'com.example.C',
      params: [
        { name: 'items', type_name: 'java.util.List', generic_type: 'java.util.List<java.lang.String>', required: true },
        { name: 'extra', type_name: 'java.util.Map', generic_type: 'java.util.Map<java.lang.String,java.lang.Object>', required: false },
      ],
    }
    // activeMethod 由 methods 表反查：先把方法放进列表
    ;(store as unknown as { methods: unknown[] }).methods = [bare]
    store.selectMethod(bare)
    expect(JSON.parse(store.argsJson)).toEqual([[], {}])

    // 填好参数后调用：调用成功即记住（免去重跑重填）
    store.argsJson = JSON.stringify([['BTC'], { k: 1 }])
    mockApi.javaAgentInvoke.mockResolvedValue({
      invocation_id: 'inv-1',
      method_id: bare.method_id,
      status: 'success',
      duration_ms: 1,
      result: null,
      instance_kind: 'static',
      terminated: true,
    })
    await store.invoke()
    store.selectMethod(null)
    store.selectMethod(bare)
    expect(JSON.parse(store.argsJson)).toEqual([['BTC'], { k: 1 }])

    // 恢复默认：清空记忆后回到骨架
    store.clearRememberedArgs()
    store.selectMethod(bare)
    expect(JSON.parse(store.argsJson)).toEqual([[], {}])
    localStorage.clear()
  })

  it('dispose：停止轮询 + 清空状态（插件停用回收路径）', async () => {
    mockApi.javaAttachProcess.mockResolvedValue(snapshot)
    mockApi.javaAgentSpringStatus.mockResolvedValue({
      spring_present: false,
      contexts: [],
      capture_state: 'disabled',
    })
    const store = useJavaAttachStore()
    store.setAutoRefresh(true)
    await store.attach(4242)
    store.dispose()
    expect(store.autoRefresh).toBe(false)
    expect(store.classes).toHaveLength(0)
  })
})

function procFixture(overrides: Record<string, unknown> = {}) {
  return {
    pid: 4242,
    main_class: 'com.example.PayApplication',
    display_name: 'com.example.PayApplication',
    command_line: '/jdk/bin/java -Xmx512m -jar /opt/pay.jar',
    jvm_args_summary: '-Xmx512m',
    working_dir: '/srv/pay',
    java_executable: '/jdk/bin/java',
    java_home: '/jdk',
    java_version: '17.0.16',
    jvm_vendor: 'Azul',
    kind: 'jdk',
    started_at: 'Tue Dec 15 10:00:00 2026',
    elapsed: '01:00',
    uid: '501',
    attachable: true,
    attach_block_reason: null,
    attached: false,
    source: 'os_scan',
    ...overrides,
  }
}

describe('javaAttach 连接状态与发现体验', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    useLocaleStore().setMode('zh')
    vi.clearAllMocks()
    localStorage.clear()
    mockApi.javaAttachSessions.mockResolvedValue([])
    mockApi.javaAgentClasses.mockResolvedValue({ total: 0, returned: 0, offset: 0, items: [] })
    mockApi.javaAgentSpringStatus.mockResolvedValue({
      spring_present: false,
      contexts: [],
      capture_state: 'disabled',
    })
    mockApi.listJavaProjects.mockResolvedValue([])
    mockApi.listJavaHistory.mockResolvedValue([])
  })

  it('首次扫描期间连接状态为 scanning，扫描完成后回到 idle', async () => {
    let resolveScan: (v: unknown) => void = () => {}
    mockApi.javaDiscoverProcesses.mockReturnValue(
      new Promise((resolve) => {
        resolveScan = resolve
      }),
    )
    const store = useJavaAttachStore()
    const pending = store.loadProcesses()
    expect(store.connectionState).toBe('scanning')
    resolveScan({
      processes: [],
      toolchain_count: 1,
      launcher_ready: true,
      agent_ready: true,
      scan_ms: 2,
      hints: [],
    })
    await pending
    expect(store.connectionState).toBe('idle')
    expect(store.hasScanned).toBe(true)
  })

  it('扫描失败独立成 scan_failed，不被误报为连接失败', async () => {
    mockApi.javaDiscoverProcesses.mockRejectedValueOnce(new Error('plugin disabled'))
    const store = useJavaAttachStore()
    await store.loadProcesses()
    expect(store.connectionState).toBe('scan_failed')
    expect(store.lastScanError).toBe('plugin disabled')
    expect(store.lastAttachError).toBeNull()
    expect(store.lastDisconnectedPid).toBeNull()
  })

  it('attach 失败不抛出：目标 JVM 不支持 Attach → unsupported + 明确原因', async () => {
    mockApi.javaAttachProcess.mockRejectedValue(
      new Error('目标 JVM 不支持 attach：DisableAttachMechanism'),
    )
    const store = useJavaAttachStore()
    const ok = await store.attach(4242)
    expect(ok).toBe(false)
    expect(store.attached).toBe(false)
    expect(store.connectionState).toBe('unsupported')
    expect(store.lastAttachError?.kind).toBe('unsupported')
    expect(store.lastFailedPid).toBe(4242)
  })

  it('attach 失败：权限不足归类为 permission_denied，连接状态 failed', async () => {
    mockApi.javaAttachProcess.mockRejectedValue({
      code: 'FORBIDDEN',
      message: 'attach 权限不足：permission_denied',
    })
    const store = useJavaAttachStore()
    const ok = await store.attach(4242)
    expect(ok).toBe(false)
    expect(store.connectionState).toBe('failed')
    expect(store.lastAttachError?.kind).toBe('permission_denied')
  })

  it('attach 成功：记住最近连接（localStorage）并选中该进程', async () => {
    mockApi.javaDiscoverProcesses.mockResolvedValue({
      processes: [procFixture()],
      toolchain_count: 1,
      launcher_ready: true,
      agent_ready: true,
      scan_ms: 2,
      hints: [],
    })
    mockApi.javaAttachProcess.mockResolvedValue(snapshot)
    const store = useJavaAttachStore()
    await store.loadProcesses()
    const ok = await store.attach(4242)
    expect(ok).toBe(true)
    expect(store.connectionState).toBe('connected')
    expect(store.sessionPorts[4242]).toBe(49_152)
    expect(store.selectedPid).toBe(4242)
    expect(store.recentConnection?.pid).toBe(4242)
    expect(store.recentConnection?.displayName).toBe('com.example.PayApplication')
    const stored = JSON.parse(localStorage.getItem('miyo.javaAttach.recent') ?? '{}')
    expect(stored.pid).toBe(4242)
    store.forgetRecent()
    expect(store.recentConnection).toBeNull()
    expect(localStorage.getItem('miyo.javaAttach.recent')).toBeNull()
  })

  it('目标进程退出后下一轮扫描及时更新：会话清空 + 状态切到 process_exited', async () => {
    mockApi.javaDiscoverProcesses.mockResolvedValue({
      processes: [procFixture()],
      toolchain_count: 1,
      launcher_ready: true,
      agent_ready: true,
      scan_ms: 2,
      hints: [],
    })
    mockApi.javaAttachProcess.mockResolvedValue(snapshot)
    const store = useJavaAttachStore()
    await store.loadProcesses()
    await store.attach(4242)
    expect(store.attached).toBe(true)

    // 进程退出：后端会话被心跳回收，OS 扫描也不再有该 pid
    mockApi.javaAttachSessions.mockResolvedValue([])
    mockApi.javaDiscoverProcesses.mockResolvedValue({
      processes: [],
      toolchain_count: 1,
      launcher_ready: true,
      agent_ready: true,
      scan_ms: 2,
      hints: [],
    })
    await store.loadProcesses()
    expect(store.attached).toBe(false)
    expect(store.activePid).toBeNull()
    expect(store.connectionState).toBe('disconnected')
    expect(store.lastDisconnectedPid).toBe(4242)
    expect(store.lastDisconnectError?.kind).toBe('process_exited')
  })

  it('项目线索匹配：自动识别可能属于当前项目的进程；PID / 工作目录可搜索', async () => {
    mockApi.javaDiscoverProcesses.mockResolvedValue({
      processes: [
        procFixture({ pid: 1001 }),
        procFixture({
          pid: 2002,
          main_class: 'org.other.Tool',
          display_name: 'org.other.Tool',
          working_dir: '/tmp/tool',
        }),
      ],
      toolchain_count: 1,
      launcher_ready: true,
      agent_ready: true,
      scan_ms: 2,
      hints: [],
    })
    const store = useJavaAttachStore()
    await store.loadProcesses()
    store.setProjectHints(['com.example.PayApplication'])
    expect(store.likelyProjectPids.has(1001)).toBe(true)
    expect(store.likelyProjectPids.has(2002)).toBe(false)

    store.processSearch = 'PID 2002'
    expect(store.filteredProcesses.map((p) => p.pid)).toEqual([2002])
    store.processSearch = '/tmp/tool'
    expect(store.filteredProcesses.map((p) => p.pid)).toEqual([2002])
    store.processSearch = 'com.example'
    expect(store.filteredProcesses.map((p) => p.pid)).toEqual([1001])
  })

  it('选中进程与已连接会话分离：selectProcess 不触发类/方法加载，且切换选择会清除旧错误', async () => {
    mockApi.javaAttachProcess.mockRejectedValue(new Error('attach 权限不足：permission_denied'))
    const store = useJavaAttachStore()
    await store.attach(4242)
    expect(store.lastAttachError?.kind).toBe('permission_denied')
    store.selectProcess(4242)
    expect(store.lastAttachError?.kind).toBe('permission_denied')
    store.selectProcess(9001)
    expect(store.selectedPid).toBe(9001)
    expect(store.activePid).toBeNull()
    expect(store.lastAttachError).toBeNull()
    expect(mockApi.javaAgentClasses).not.toHaveBeenCalled()
  })
})

describe('javaAttach 方法浏览器：方法缓存 / 收藏 / 最近使用', () => {
  const secondMethod = {
    ...agentMethod,
    method_id: 'com.example.C#sub(long,long)',
    method_name: 'sub',
    signature: 'static long sub(long, long)',
    annotations: ['org.springframework.web.bind.annotation.PostMapping'],
  }

  beforeEach(async () => {
    setActivePinia(createPinia())
    useLocaleStore().setMode('zh')
    vi.clearAllMocks()
    localStorage.clear()
    mockApi.javaAttachSessions.mockResolvedValue([])
    mockApi.javaAttachProcess.mockResolvedValue(snapshot)
    mockApi.javaAgentSpringStatus.mockResolvedValue({
      spring_present: false,
      contexts: [],
      capture_state: 'disabled',
    })
    mockApi.listJavaProjects.mockResolvedValue([])
    mockApi.listJavaHistory.mockResolvedValue([])
    mockApi.javaAgentClasses.mockResolvedValue({
      total: 1,
      returned: 1,
      offset: 0,
      items: [
        {
          name: 'com.example.C',
          package_name: 'com.example',
          simple_name: 'C',
          category: 'application',
          role: 'service',
          jdk_internal: false,
          array: false,
          synthetic: false,
          loader: { id: '1', name: 'AppClassLoader', identity: 1 },
        },
      ],
    })
    // 返回重复条目：验证 method_id 去重
    mockApi.javaAgentMethods.mockResolvedValue({
      class_name: 'com.example.C',
      methods: [agentMethod, agentMethod, secondMethod],
      can_instantiate: true,
      proxy: false,
    })
  })

  async function attachedStore() {
    const store = useJavaAttachStore()
    await store.attach(4242)
    return store
  }

  it('loadClassMethods 懒加载：缓存命中不重复 IPC，并发请求复用同一 Promise，按 method_id 去重', async () => {
    const store = await attachedStore()
    expect(mockApi.javaAgentMethods).not.toHaveBeenCalled()
    const [a, b] = await Promise.all([
      store.loadClassMethods('com.example.C'),
      store.loadClassMethods('com.example.C'),
    ])
    expect(mockApi.javaAgentMethods).toHaveBeenCalledTimes(1)
    expect(a).toHaveLength(2)
    expect(a.map((m) => m.method_id)).toEqual([
      'com.example.C#add(long,long)',
      'com.example.C#sub(long,long)',
    ])
    expect(b).toHaveLength(2)
    expect(store.methodCache['com.example.C']).toHaveLength(2)
    await store.loadClassMethods('com.example.C')
    expect(mockApi.javaAgentMethods).toHaveBeenCalledTimes(1)
    // 强制刷新才会重新请求
    await store.loadClassMethods('com.example.C', true)
    expect(mockApi.javaAgentMethods).toHaveBeenCalledTimes(2)
  })

  it('selectClass 复用缓存；openMethod 回填方法并记录最近使用（去重 / 持久化）', async () => {
    const store = await attachedStore()
    await store.selectClass('com.example.C')
    expect(store.methods).toHaveLength(2)
    const callsAfterSelect = mockApi.javaAgentMethods.mock.calls.length

    const ok = await store.openMethod({
      className: 'com.example.C',
      methodId: 'com.example.C#sub(long,long)',
    })
    expect(ok).toBe(true)
    expect(mockApi.javaAgentMethods.mock.calls.length).toBe(callsAfterSelect)
    expect(store.activeClassName).toBe('com.example.C')
    expect(store.activeMethodId).toBe('com.example.C#sub(long,long)')
    expect(store.recentMethods[0].methodId).toBe('com.example.C#sub(long,long)')
    expect(store.recentMethods[0].annotations).toEqual([
      'org.springframework.web.bind.annotation.PostMapping',
    ])
    expect(JSON.parse(localStorage.getItem('miyo.javaAttach.recentMethods') ?? '[]')).toHaveLength(1)

    // 再次打开同一方法：去重且仍排第一
    await store.openMethod({
      className: 'com.example.C',
      methodId: 'com.example.C#add(long,long)',
    })
    await store.openMethod({
      className: 'com.example.C',
      methodId: 'com.example.C#sub(long,long)',
    })
    expect(store.recentMethods.map((m) => m.methodId)).toEqual([
      'com.example.C#sub(long,long)',
      'com.example.C#add(long,long)',
    ])
    store.removeRecentMethod('com.example.C#sub(long,long)')
    expect(store.recentMethods).toHaveLength(1)
    store.clearRecentMethods()
    expect(store.recentMethods).toHaveLength(0)
  })

  it('openMethod：类不存在 / 方法不存在返回 false', async () => {
    const store = await attachedStore()
    mockApi.javaAgentMethods.mockResolvedValueOnce({
      class_name: 'com.example.Missing',
      methods: [],
      can_instantiate: false,
      proxy: false,
    })
    const ok = await store.openMethod({
      className: 'com.example.Missing',
      methodId: 'com.example.Missing#x()',
    })
    expect(ok).toBe(false)
  })

  it('方法级收藏：toggle / 取消 / 持久化，跨 store 实例保留', () => {
    const store = useJavaAttachStore()
    const ref = {
      key: 'com.example.C#add(long,long)',
      className: 'com.example.C',
      packageName: 'com.example',
      simpleClassName: 'C',
      methodId: 'com.example.C#add(long,long)',
      methodName: 'add',
      signature: 'static long add(long, long)',
      returnType: 'long',
      returnGeneric: '',
      paramCount: 2,
      paramTypes: ['long', 'long'],
      paramGenerics: ['', ''],
      staticMethod: true,
      visibility: 'public',
      overloaded: false,
      risk: 'safe',
      annotations: [],
    }
    store.toggleFavoriteMethod(ref)
    expect(store.isFavoriteMethod(ref.key)).toBe(true)
    expect(store.favoriteMethods).toHaveLength(1)
    expect(JSON.parse(localStorage.getItem('miyo.javaAttach.favoriteMethods') ?? '[]')).toHaveLength(1)

    // 新 store 实例从 localStorage 恢复
    setActivePinia(createPinia())
    const restored = useJavaAttachStore()
    expect(restored.isFavoriteMethod(ref.key)).toBe(true)
    restored.toggleFavoriteMethod(ref)
    expect(restored.isFavoriteMethod(ref.key)).toBe(false)
    expect(restored.favoriteMethods).toHaveLength(0)
  })

  it('detach 清空方法缓存，但保留收藏与最近使用', async () => {
    const store = await attachedStore()
    await store.loadClassMethods('com.example.C')
    await store.openMethod({
      className: 'com.example.C',
      methodId: 'com.example.C#add(long,long)',
    })
    store.toggleFavoriteMethod(store.recentMethods[0])
    mockApi.javaDetachProcess.mockResolvedValue(undefined)
    await store.detach(4242)
    expect(store.methodCache).toEqual({})
    expect(store.favoriteMethods).toHaveLength(1)
    expect(store.recentMethods).toHaveLength(1)
  })
})

describe('javaAttach 任务五：实例管理与构造参数', () => {
  const instanceAgentMethod = {
    method_id: 'com.example.WalletService#deposit(java.lang.String,long)',
    class_name: 'com.example.WalletService',
    declaring_class: 'com.example.WalletService',
    method_name: 'deposit',
    signature: 'public String deposit(String user, long amount)',
    params: [
      { name: 'user', type: 'java.lang.String', generic: '', primitive: false, inferred_name: false },
      { name: 'amount', type: 'long', generic: '', primitive: true, inferred_name: false },
    ],
    param_types: ['java.lang.String', 'long'],
    return_type: 'java.lang.String',
    return_generic: '',
    static: false,
    visibility: 'public',
    synthetic: false,
    bridge: false,
    varargs: false,
    overloaded: false,
    risk: 'instance',
    risk_reason: null,
    risk_categories: ['payment'],
  }

  beforeEach(() => {
    setActivePinia(createPinia())
    useLocaleStore().setMode('zh')
    vi.clearAllMocks()
    localStorage.clear()
    mockApi.javaDiscoverProcesses.mockResolvedValue({
      processes: [],
      toolchain_count: 2,
      launcher_ready: true,
      agent_ready: true,
      scan_ms: 5,
      hints: [],
    })
    mockApi.javaAttachSessions.mockResolvedValue([])
    mockApi.javaAgentClasses.mockResolvedValue({
      total: 1,
      returned: 1,
      offset: 0,
      items: [],
      stats: null,
      launch: null,
    })
    mockApi.javaAttachProcess.mockResolvedValue(snapshot)
    mockApi.javaAgentMethods.mockResolvedValue({
      class_name: 'com.example.WalletService',
      methods: [instanceAgentMethod],
      can_instantiate: true,
      proxy: false,
      constructors: [
        { param_types: [], params: [], public: true },
        {
          param_types: ['java.lang.String'],
          params: [
            {
              name: 'arg0',
              type: 'java.lang.String',
              generic: 'java.lang.String',
              inferred_name: true,
            },
          ],
          public: true,
        },
      ],
      param_adapters: [
        { id: 'kafka_acknowledgment', title: 'Kafka Acknowledgment（Mock）', config_hint: '{}' },
      ],
      is_interface: false,
      is_abstract: false,
      is_enum: false,
    })
    mockApi.listJavaProjects.mockResolvedValue([])
    mockApi.listJavaHistory.mockResolvedValue([])
    mockApi.javaAgentInvoke.mockResolvedValue({
      invocation_id: 'inv-1',
      method_id: instanceAgentMethod.method_id,
      status: 'success',
      result: 'vip:u1:10',
      result_truncated: false,
      exception: null,
      duration_ms: 1.5,
      started_at: null,
      finished_at: null,
      instance_kind: 'new',
      instance_type: 'com.example.WalletService',
    })
  })

  async function readyStore() {
    const store = useJavaAttachStore()
    await store.attach(4242)
    await store.selectClass('com.example.WalletService')
    return store
  }

  it('加载类元信息：构造器 / 参数适配器目录 / 默认选中无参构造', async () => {
    const store = await readyStore()
    expect(store.activeClassMeta?.param_adapters).toHaveLength(1)
    expect(store.constructors).toHaveLength(2)
    expect(store.selectedConstructor?.param_types).toEqual([])
    expect(store.methods).toHaveLength(1)
    store.selectMethod(store.methods[0], store.agentMethods[0])
    expect(store.activeAgentMethod?.risk_categories).toEqual(['payment'])
  })

  it('new 实例：invoke 携带 constructor_args 与 constructor_param_types', async () => {
    const store = await readyStore()
    store.selectMethod(store.methods[0], store.agentMethods[0])
    store.argsJson = '["u1", 10]'
    store.instanceKind = 'new'
    store.newConsent = true
    store.constructorIndex = 1
    store.constructorArgsJson = '["vip"]'

    const response = await store.invoke()
    expect(response?.status).toBe('success')
    expect(mockApi.javaAgentInvoke).toHaveBeenCalledTimes(1)
    const call = mockApi.javaAgentInvoke.mock.calls[0] as unknown[]
    const payload = call[1] as { instance: Record<string, unknown> }
    expect(payload.instance).toEqual({
      kind: 'new',
      consent: true,
      constructor_args: ['vip'],
      constructor_param_types: ['java.lang.String'],
    })
    expect(store.lastInvokeError).toBeNull()
  })

  it('new 实例：默认无参构造发送空构造参数 + 空类型表', async () => {
    const store = await readyStore()
    store.selectMethod(store.methods[0], store.agentMethods[0])
    store.argsJson = '["u1", 10]'
    store.instanceKind = 'new'
    store.newConsent = true

    await store.invoke()
    const payload = (mockApi.javaAgentInvoke.mock.calls[0] as unknown[])[1] as {
      instance: Record<string, unknown>
    }
    expect(payload.instance).toEqual({
      kind: 'new',
      consent: true,
      constructor_args: [],
      constructor_param_types: [],
    })
  })

  it('构造参数校验：非法 JSON / 非数组 / 个数不匹配给出错误', async () => {
    const store = await readyStore()
    store.instanceKind = 'new'
    store.constructorArgsJson = 'not-json'
    expect(store.constructorArgsError).toContain('无效')
    store.constructorArgsJson = '{"a":1}'
    expect(store.constructorArgsError).toContain('JSON 数组')
    store.constructorIndex = 1
    store.constructorArgsJson = '[]'
    expect(store.constructorArgsError).toContain('不匹配')
    store.constructorArgsJson = '["vip"]'
    expect(store.constructorArgsError).toBe('')
  })

  it('invoke 失败记录 lastInvokeError 并继续抛出（UI 展示实例创建失败原因）', async () => {
    const store = await readyStore()
    store.selectMethod(store.methods[0], store.agentMethods[0])
    store.argsJson = '["u1", 10]'
    store.instanceKind = 'new'
    store.newConsent = true
    mockApi.javaAgentInvoke.mockRejectedValueOnce(new Error('类没有无参构造，无法新建临时实例'))
    await expect(store.invoke()).rejects.toThrow('类没有无参构造')
    expect(store.lastInvokeError).toContain('类没有无参构造')
  })

  it('切类清空构造器选择 / 构造参数 / 上次调用错误', async () => {
    const store = await readyStore()
    store.constructorIndex = 1
    store.constructorArgsJson = '["vip"]'
    store.lastInvokeError = 'boom'
    await store.selectClass('com.example.WalletService')
    expect(store.constructorIndex).toBeNull()
    expect(store.constructorArgsJson).toBe('[]')
    expect(store.lastInvokeError).toBeNull()
  })
})

describe('javaAttach 任务四：类型 schema / 草稿 / 模板', () => {
  function typeSchema(overrides: Record<string, unknown> = {}) {
    return {
      name: 'com.example.Order',
      simple_name: 'Order',
      package_name: 'com.example',
      kind: 'pojo',
      third_party: false,
      runtime_context: false,
      constructible: true,
      has_no_arg_ctor: true,
      fields: [],
      enum_constants: [],
      constructors: [],
      adapter_ids: [],
      reason: '',
      ...overrides,
    }
  }

  function agentMethodOf(name: string, params: Array<{ type: string; generic?: string }>) {
    return {
      method_id: `com.example.C#${name}(${params.map((p) => p.type).join(',')})`,
      class_name: 'com.example.C',
      declaring_class: 'com.example.C',
      method_name: name,
      signature: `static void ${name}()`,
      params: params.map((p, i) => ({
        name: `p${i}`,
        type: p.type,
        generic: p.generic ?? '',
        primitive: !p.type.includes('.'),
      })),
      param_types: params.map((p) => p.type),
      return_type: 'void',
      return_generic: '',
      static: true,
      visibility: 'public',
      synthetic: false,
      bridge: false,
      varargs: false,
      overloaded: false,
      risk: 'safe',
      risk_reason: null,
    }
  }

  const deposit = agentMethodOf('deposit', [
    { type: 'java.lang.String' },
    { type: 'int' },
  ])
  const withdraw = agentMethodOf('withdraw', [
    { type: 'java.lang.String' },
    { type: 'int' },
  ])
  const count = agentMethodOf('count', [{ type: 'java.lang.String' }])
  const withOrder = agentMethodOf('save', [
    { type: 'java.lang.String' },
    { type: 'com.example.Order' },
    { type: 'java.util.List', generic: 'java.util.List<com.example.Order>' },
    { type: 'com.example.Address' },
  ])

  const orderSchema = typeSchema({
    fields: [
      { name: 'id', type: 'java.lang.String', generic: '', primitive: false },
      { name: 'amount', type: 'long', generic: '', primitive: true },
      {
        name: 'address',
        type: 'com.example.Address',
        generic: '',
        primitive: false,
      },
    ],
  })
  const addressSchema = typeSchema({
    name: 'com.example.Address',
    simple_name: 'Address',
    fields: [{ name: 'city', type: 'java.lang.String', generic: '', primitive: false }],
  })

  beforeEach(() => {
    setActivePinia(createPinia())
    useLocaleStore().setMode('zh')
    vi.clearAllMocks()
    localStorage.clear()
    mockApi.javaAttachSessions.mockResolvedValue([])
    mockApi.javaAttachProcess.mockResolvedValue(snapshot)
    mockApi.javaAgentSpringStatus.mockResolvedValue({
      spring_present: false,
      contexts: [],
      capture_state: 'disabled',
    })
    mockApi.listJavaProjects.mockResolvedValue([])
    mockApi.listJavaHistory.mockResolvedValue([])
    mockApi.javaAgentClasses.mockResolvedValue({
      total: 1,
      returned: 1,
      offset: 0,
      items: [
        {
          name: 'com.example.C',
          package_name: 'com.example',
          simple_name: 'C',
          category: 'application',
          role: 'service',
          jdk_internal: false,
          array: false,
          synthetic: false,
          loader: { id: '1', name: 'AppClassLoader', identity: 1 },
        },
      ],
    })
    mockApi.javaAgentMethods.mockResolvedValue({
      class_name: 'com.example.C',
      methods: [deposit, withdraw, count, withOrder],
      can_instantiate: true,
      proxy: false,
    })
    mockApi.javaAgentClassDetail.mockImplementation(async (_pid: number, name: string) => {
      if (name === 'com.example.Order') return { schema: orderSchema }
      if (name === 'com.example.Address') return { schema: addressSchema }
      return { schema: null }
    })
  })

  async function readyStore() {
    const store = useJavaAttachStore()
    await store.attach(4242)
    await store.selectClass('com.example.C')
    return store
  }

  it('ensureTypeSchema：缓存命中 + 在途去重 + POJO 字段嵌套预取', async () => {
    const store = await readyStore()
    const callsBefore = mockApi.javaAgentClassDetail.mock.calls.length
    const [a, b] = await Promise.all([
      store.ensureTypeSchema('com.example.Order'),
      store.ensureTypeSchema('com.example.Order'),
    ])
    expect(a?.name).toBe('com.example.Order')
    expect(b?.name).toBe('com.example.Order')
    const orderCalls = mockApi.javaAgentClassDetail.mock.calls
      .slice(callsBefore)
      .filter((c) => c[1] === 'com.example.Order')
    expect(orderCalls).toHaveLength(1)
    expect(store.typeSchemas['com.example.Order']?.fields).toHaveLength(3)
    expect(store.schemaLoading['com.example.Order']).toBeUndefined()

    // 嵌套字段 com.example.Address 被预取
    await new Promise((resolve) => setTimeout(resolve, 0))
    expect(
      mockApi.javaAgentClassDetail.mock.calls.some((c) => c[1] === 'com.example.Address'),
    ).toBe(true)
    expect(store.typeSchemas['com.example.Address']?.simple_name).toBe('Address')

    // 缓存命中：不再发起 IPC
    const callsAfter = mockApi.javaAgentClassDetail.mock.calls.length
    await store.ensureTypeSchema('com.example.Order')
    expect(mockApi.javaAgentClassDetail.mock.calls.length).toBe(callsAfter)
  })

  it('ensureTypeSchema：失败返回 null 且不写缓存，后续可重试', async () => {
    const store = await readyStore()
    mockApi.javaAgentClassDetail.mockRejectedValueOnce(new Error('class not loaded'))
    const first = await store.ensureTypeSchema('com.example.Broken')
    expect(first).toBeNull()
    expect(store.typeSchemas['com.example.Broken']).toBeUndefined()
    expect(store.schemaLoading['com.example.Broken']).toBeUndefined()

    const retry = typeSchema({ name: 'com.example.Broken', simple_name: 'Broken' })
    mockApi.javaAgentClassDetail.mockResolvedValueOnce({ schema: retry })
    const second = await store.ensureTypeSchema('com.example.Broken')
    expect(second?.name).toBe('com.example.Broken')
    expect(store.typeSchemas['com.example.Broken']?.name).toBe('com.example.Broken')
  })

  it('selectMethod 自动预取参数类型（含集合泛型实参）的 schema', async () => {
    const store = await readyStore()
    const target = store.methods.find((m) => m.method_name === 'save')!
    const callsBefore = mockApi.javaAgentClassDetail.mock.calls.length
    store.selectMethod(target)
    await new Promise((resolve) => setTimeout(resolve, 0))
    const names = new Set(
      mockApi.javaAgentClassDetail.mock.calls.slice(callsBefore).map((c) => c[1] as string),
    )
    expect(names.has('com.example.Order')).toBe(true)
    expect(names.has('com.example.Address')).toBe(true)
    // 内建类型不请求 schema
    expect(names.has('java.lang.String')).toBe(false)
    expect(names.has('java.util.List')).toBe(false)
  })

  it('setArgsJson 自动保存草稿：切方法后恢复；resetArgs 重置为类型模板', async () => {
    const store = await readyStore()
    const save = store.methods.find((m) => m.method_name === 'save')!
    const depositMethod = store.methods.find((m) => m.method_name === 'deposit')!
    store.selectMethod(save)
    store.setArgsJson(JSON.stringify(['abc', { id: 'o1', amount: 2, address: { city: 'SH' } }, [], { city: 'BJ' }]))
    const draftKey = `4242|${save.method_id}`
    const stored = JSON.parse(localStorage.getItem('miyo.javaAttach.argsDrafts') ?? '{}')
    expect(stored[draftKey]).toContain('"o1"')

    // 切到另一方法：当前方法草稿已保存；切回后恢复未执行输入
    store.selectMethod(depositMethod)
    expect(JSON.parse(store.argsJson)).toEqual(['', 0])
    store.selectMethod(save)
    expect(JSON.parse(store.argsJson)).toEqual([
      'abc',
      { id: 'o1', amount: 2, address: { city: 'SH' } },
      [],
      { city: 'BJ' },
    ])

    // resetArgs：按 schema 生成模板（POJO 递归字段）
    await store.ensureTypeSchema('com.example.Order')
    await store.ensureTypeSchema('com.example.Address')
    store.resetArgs()
    expect(JSON.parse(store.argsJson)).toEqual([
      '',
      { id: '', amount: 0, address: { city: '' } },
      [],
      { city: '' },
    ])
    const storedAfterReset = JSON.parse(localStorage.getItem('miyo.javaAttach.argsDrafts') ?? '{}')
    expect(JSON.parse(storedAfterReset[draftKey])).toEqual([
      '',
      { id: '', amount: 0, address: { city: '' } },
      [],
      { city: '' },
    ])
  })

  it('草稿跨 store 实例保留（刷新后恢复）', async () => {
    const store = await readyStore()
    const depositMethod = store.methods.find((m) => m.method_name === 'deposit')!
    store.selectMethod(depositMethod)
    store.setArgsJson('["persisted", 7]')

    setActivePinia(createPinia())
    const restored = useJavaAttachStore()
    await restored.attach(4242)
    await restored.selectClass('com.example.C')
    const target = restored.methods.find((m) => m.method_name === 'deposit')!
    restored.selectMethod(target)
    expect(JSON.parse(restored.argsJson)).toEqual(['persisted', 7])
  })

  it('参数模板：保存（同名覆盖）/ 持久化 / 应用 / 删除', async () => {
    const store = await readyStore()
    const depositMethod = store.methods.find((m) => m.method_name === 'deposit')!
    store.selectMethod(depositMethod)
    store.setArgsJson('["vip", 100]')

    const tpl = store.saveParamTemplate('常用参数')
    expect(tpl?.name).toBe('常用参数')
    expect(tpl?.args).toEqual(['vip', 100])
    expect(tpl?.param_types).toEqual(['java.lang.String', 'int'])
    expect(store.activeParamTemplates).toHaveLength(1)
    expect(JSON.parse(localStorage.getItem('miyo.javaAttach.paramTemplates') ?? '[]')).toHaveLength(1)

    // 同名覆盖：数量不变、参数更新
    store.setArgsJson('["svip", 200]')
    const overwritten = store.saveParamTemplate('常用参数')
    expect(store.activeParamTemplates).toHaveLength(1)
    expect(overwritten?.args).toEqual(['svip', 200])
    expect(overwritten?.id).not.toBe(tpl?.id)

    // 空名回退方法名
    const unnamed = store.saveParamTemplate('  ')
    expect(unnamed?.name).toBe('deposit')

    // 应用模板：写入 argsJson 并保存草稿
    store.setArgsJson('["x", 1]')
    store.applyParamTemplate(tpl!)
    expect(JSON.parse(store.argsJson)).toEqual(['vip', 100])
    const drafts = JSON.parse(localStorage.getItem('miyo.javaAttach.argsDrafts') ?? '{}')
    expect(JSON.parse(drafts[`4242|${depositMethod.method_id}`])).toEqual(['vip', 100])

    // 删除（覆盖后的新条目；原始 id 已被同名覆盖移除）
    store.deleteParamTemplate(overwritten!.id)
    expect(store.activeParamTemplates.map((t) => t.id)).not.toContain(overwritten!.id)
    expect(JSON.parse(localStorage.getItem('miyo.javaAttach.paramTemplates') ?? '[]')).toHaveLength(1)
    store.deleteParamTemplate(unnamed!.id)
    expect(store.activeParamTemplates).toHaveLength(0)
    expect(JSON.parse(localStorage.getItem('miyo.javaAttach.paramTemplates') ?? '[]')).toHaveLength(0)
  })

  it('参数模板：按方法隔离，其他方法的模板在参数类型一致时进入兼容列表', async () => {
    const store = await readyStore()
    const depositMethod = store.methods.find((m) => m.method_name === 'deposit')!
    const withdrawMethod = store.methods.find((m) => m.method_name === 'withdraw')!
    const countMethod = store.methods.find((m) => m.method_name === 'count')!
    store.selectMethod(depositMethod)
    store.setArgsJson('["vip", 100]')
    const tpl = store.saveParamTemplate('存款模板')!

    // 同参数类型的方法：兼容模板可见、active 为空
    store.selectMethod(withdrawMethod)
    expect(store.activeParamTemplates).toHaveLength(0)
    expect(store.compatibleParamTemplates.map((t) => t.id)).toEqual([tpl.id])

    // 参数个数不同的方法：不兼容
    store.selectMethod(countMethod)
    expect(store.compatibleParamTemplates).toHaveLength(0)
  })

  it('compatibleParamMethods：参数类型一致的其他方法，带各自草稿或类型模板', async () => {
    const store = await readyStore()
    const depositMethod = store.methods.find((m) => m.method_name === 'deposit')!
    const withdrawMethod = store.methods.find((m) => m.method_name === 'withdraw')!
    const saveMethod = store.methods.find((m) => m.method_name === 'save')!

    // 给 deposit 存一份草稿
    store.selectMethod(depositMethod)
    store.setArgsJson('["draft", 5]')

    // 选中 withdraw：compatible 应包含 deposit（同 String,int），不含 save / count
    store.selectMethod(withdrawMethod)
    const compat = store.compatibleParamMethods
    expect(compat.map((m) => m.method_name)).toEqual(['deposit'])
    expect(compat[0].args).toEqual(['draft', 5])

    // 切到 save：参数类型与任何其他方法都不一致
    store.selectMethod(saveMethod)
    expect(store.compatibleParamMethods).toHaveLength(0)

    // 无草稿的方法：回落为按类型生成的模板
    localStorage.clear()
    setActivePinia(createPinia())
    const fresh = useJavaAttachStore()
    await fresh.attach(4242)
    await fresh.selectClass('com.example.C')
    const freshWithdraw = fresh.methods.find((m) => m.method_name === 'withdraw')!
    fresh.selectMethod(freshWithdraw)
    expect(fresh.compatibleParamMethods.map((m) => m.method_name)).toEqual(['deposit'])
    expect(fresh.compatibleParamMethods[0].args).toEqual(['', 0])
  })
})
