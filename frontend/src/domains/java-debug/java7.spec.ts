/**
 * 任务七 store 层回归：进程扫描单飞 / 后台轮询不闪 loading /
 * 页面隐藏暂停与可见补刷 / 统一错误提取与状态清理。
 */
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { nextTick } from 'vue'
import { createPinia, setActivePinia } from 'pinia'
import { useJavaAttachStore } from '@/domains/java-debug/stores/javaAttach'
import { useJavaDebugStore } from '@/domains/java-debug/stores/javaDebug'
import { useLocaleStore } from '@/stores/locale'

const mockApi = {
  javaDiscoverProcesses: vi.fn(),
  javaAttachSessions: vi.fn(),
  javaAttachProcess: vi.fn(),
  javaDetachProcess: vi.fn(),
  javaUnloadAgent: vi.fn(),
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
  javaTestConnection: vi.fn(),
  javaDiscoverLocal: vi.fn(),
  javaListClasses: vi.fn(),
  javaListMethods: vi.fn(),
  javaInvoke: vi.fn(),
  javaCancelInvocation: vi.fn(),
}

vi.mock('@/composables/useMiyoApi.ts', () => ({ useMiyoApi: () => mockApi }))
vi.mock('@/composables/useToast.ts', () => ({
  useToast: () => ({
    success: vi.fn(),
    error: vi.fn(),
    info: vi.fn(),
    warning: vi.fn(),
  }),
}))

function setVisibility(state: 'visible' | 'hidden'): void {
  Object.defineProperty(document, 'visibilityState', { configurable: true, value: state })
  document.dispatchEvent(new Event('visibilitychange'))
}

function summary() {
  return {
    processes: [],
    toolchain_count: 2,
    launcher_ready: true,
    agent_ready: true,
    scan_ms: 5,
    hints: [],
  }
}

const project = {
  id: 'p1',
  name: 'A',
  mode: 'runtime',
  runtime_endpoint: 'http://127.0.0.1:9918',
  timeout_ms: 30_000,
  max_result_bytes: 1_048_576,
  max_concurrent: 4,
  description: '',
  created_at: '',
}

beforeEach(() => {
  setActivePinia(createPinia())
  useLocaleStore().setMode('zh')
  vi.clearAllMocks()
  vi.useRealTimers()
  localStorage.clear()
  setVisibility('visible')
  mockApi.javaDiscoverProcesses.mockResolvedValue(summary())
  mockApi.javaAttachSessions.mockResolvedValue([])
  mockApi.listJavaProjects.mockResolvedValue([project])
  mockApi.listJavaHistory.mockResolvedValue([])
  mockApi.javaListClasses.mockResolvedValue([])
  mockApi.javaListMethods.mockResolvedValue([])
  mockApi.javaTestConnection.mockResolvedValue({ ok: true })
})

describe('javaAttach 进程扫描（任务七）', () => {
  it('并发扫描复用同一在途 Promise，manual loading 正确收口', async () => {
    let release: (value: unknown) => void = () => undefined
    mockApi.javaDiscoverProcesses.mockImplementationOnce(
      () => new Promise((resolve) => { release = resolve }),
    )
    const store = useJavaAttachStore()

    const first = store.loadProcesses()
    const second = store.loadProcesses()
    expect(store.scanning).toBe(true)
    expect(mockApi.javaDiscoverProcesses).toHaveBeenCalledTimes(1)

    release(summary())
    await Promise.all([first, second])
    expect(store.scanning).toBe(false)
  })

  it('后台轮询不切换全局 loading；前台刷新加入在途扫描时仍能看到 loading', async () => {
    let release: (value: unknown) => void = () => undefined
    mockApi.javaDiscoverProcesses.mockImplementationOnce(
      () => new Promise((resolve) => { release = resolve }),
    )
    const store = useJavaAttachStore()

    const background = store.loadProcesses({ background: true })
    expect(store.scanning).toBe(false)
    const foreground = store.loadProcesses()
    expect(store.scanning).toBe(true)
    expect(mockApi.javaDiscoverProcesses).toHaveBeenCalledTimes(1)

    release(summary())
    await Promise.all([background, foreground])
    expect(store.scanning).toBe(false)
  })

  it('自动轮询在页面隐藏时暂停，可见后立即补刷且保持后台语义', async () => {
    vi.useFakeTimers()
    const store = useJavaAttachStore()
    store.setAutoRefresh(true)

    setVisibility('hidden')
    await vi.advanceTimersByTimeAsync(12_000)
    expect(mockApi.javaDiscoverProcesses).not.toHaveBeenCalled()

    setVisibility('visible')
    await Promise.resolve()
    expect(mockApi.javaDiscoverProcesses).toHaveBeenCalledTimes(1)
    expect(store.scanning).toBe(false)

    store.dispose()
  })
})

describe('javaDebug 心跳与状态清理（任务七）', () => {
  it('心跳在页面隐藏时暂停，可见后补刷，不与连接探针叠加', async () => {
    vi.useFakeTimers()
    const store = useJavaDebugStore()
    await store.loadProjects()
    expect(await store.connect()).toBe(true)
    await nextTick()
    expect(mockApi.javaTestConnection).toHaveBeenCalledTimes(1)

    setVisibility('hidden')
    await vi.advanceTimersByTimeAsync(60_000)
    expect(mockApi.javaTestConnection).toHaveBeenCalledTimes(1)

    setVisibility('visible')
    await Promise.resolve()
    expect(mockApi.javaTestConnection).toHaveBeenCalledTimes(2)

    store.dispose()
  })

  it('断开连接清除上一次调用错误，避免切换后残留过期提示', () => {
    const store = useJavaDebugStore()
    store.lastInvokeError = 'BAD_ARGUMENTS: 参数错误'
    store.disconnect()
    expect(store.lastInvokeError).toBeNull()
  })

  it('重复触发执行时直接返回，不产生并发 IPC', async () => {
    const store = useJavaDebugStore()
    store.projects = [project as never]
    store.activeProjectId = 'p1'
    store.methods = [
      {
        method_id: 'com.example.Service#ping()',
        class_name: 'com.example.Service',
        method_name: 'ping',
        signature: 'void ping()',
        return_type: 'void',
        return_generic: 'void',
        params: [],
        static_method: true,
        visibility: 'public',
        overloaded: false,
        declaring_class: 'com.example.Service',
      },
    ]
    store.activeMethodId = 'com.example.Service#ping()'
    store.invoking = true

    expect(await store.invoke()).toBeNull()
    expect(mockApi.javaInvoke).not.toHaveBeenCalled()
  })
})
