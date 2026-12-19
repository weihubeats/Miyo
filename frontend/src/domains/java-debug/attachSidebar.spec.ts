/**
 * JavaAttachSidebar 单测（Runtime 连接体验优化后）：
 * 左栏只做目标选择 / 方法浏览，不再重复渲染连接状态、失败原因与连接操作。
 */
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import JavaAttachSidebar from './components/JavaAttachSidebar.vue'
import { useJavaAttachStore } from './stores/javaAttach'
import { useLocaleStore } from '@/stores/locale'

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
  attached_at: '2026-12-15T00:00:00Z',
  reattached: false,
}

const proc = {
  pid: 4242,
  main_class: 'com.example.PayApplication',
  display_name: 'com.example.PayApplication',
  command_line: '/jdk/bin/java -Xmx512m -jar /opt/pay.jar',
  jvm_args_summary: '-Xmx512m',
  working_dir: '/srv/pay',
  java_executable: '/jdk/bin/java',
  java_home: '/jdk21',
  java_version: '21.0.6',
  jvm_vendor: 'Azul',
  kind: 'jdk',
  started_at: 'Tue Dec 15 10:00:00 2026',
  elapsed: '01:00',
  uid: '501',
  attachable: true,
  attach_block_reason: null,
  attached: false,
  source: 'os_scan',
}

function summary(processes: unknown[] = []) {
  return {
    processes,
    toolchain_count: 1,
    launcher_ready: true,
    agent_ready: true,
    scan_ms: 2,
    hints: [],
  }
}

function mountSidebar() {
  return mount(JavaAttachSidebar, {
    global: {
      stubs: { JavaClassBrowser: true, JavaBeansPanel: true },
    },
  })
}

beforeEach(() => {
  setActivePinia(createPinia())
  useLocaleStore().setMode('zh')
  vi.clearAllMocks()
  localStorage.clear()
  mockApi.javaDiscoverProcesses.mockResolvedValue(summary())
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

describe('JavaAttachSidebar 连接入口收敛', () => {
  it('默认进程页签，左栏不再重复渲染连接状态与连接操作', () => {
    const wrapper = mountSidebar()
    expect(wrapper.get('[data-testid="java-tab-processes"]').classes()).toContain('active')
    expect(wrapper.find('[data-testid="java-process-panel"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="java-sidebar-state"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="java-sidebar-retry"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="java-sidebar-choose-process"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="java-sidebar-recent-reconnect"]').exists()).toBe(false)
  })

  it('已连接后自动切到类页签，不产生第二套状态提示 / 重试入口', async () => {
    mockApi.javaDiscoverProcesses.mockResolvedValue(summary([proc]))
    mockApi.javaAttachProcess.mockResolvedValue(snapshot)
    const store = useJavaAttachStore()
    await store.loadProcesses()
    await store.attach(4242)
    const wrapper = mountSidebar()
    expect(wrapper.get('[data-testid="java-tab-classes"]').classes()).toContain('active')
    expect(wrapper.find('[data-testid="java-sidebar-state"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="java-sidebar-retry"]').exists()).toBe(false)
  })

  it('连接失败后也不在左栏重复提示：状态与重连由顶部统一连接条负责', async () => {
    mockApi.javaAttachProcess.mockRejectedValue(
      new Error('目标 JVM 不支持 attach：DisableAttachMechanism'),
    )
    const store = useJavaAttachStore()
    await store.attach(4242)
    const wrapper = mountSidebar()
    expect(store.connectionState).toBe('unsupported')
    expect(wrapper.find('[data-testid="java-sidebar-error"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="java-sidebar-retry"]').exists()).toBe(false)
    expect(wrapper.emitted('attach')).toBeUndefined()
  })

  it('进程列表展示会话快照端口', async () => {
    mockApi.javaDiscoverProcesses.mockResolvedValue(summary([proc]))
    mockApi.javaAttachProcess.mockResolvedValue(snapshot)
    const store = useJavaAttachStore()
    await store.loadProcesses()
    await store.attach(4242)
    const wrapper = mountSidebar()
    await wrapper.get('[data-testid="java-tab-processes"]').trigger('click')
    const item = wrapper.get('[data-testid="java-process-4242"]')
    expect(item.get('[data-testid="java-process-port"]').text()).toContain('49152')
  })

  it('最近连接只作为进程列表标记，不再提供重复的重新连接按钮', async () => {
    localStorage.setItem(
      'miyo.javaAttach.recent',
      JSON.stringify({
        pid: 4242,
        displayName: 'com.example.PayApplication',
        mainClass: 'com.example.PayApplication',
        javaVersion: '21.0.6',
        at: 1,
      }),
    )
    mockApi.javaDiscoverProcesses.mockResolvedValue(summary([proc]))
    const store = useJavaAttachStore()
    await store.loadProcesses()
    const wrapper = mountSidebar()
    const item = wrapper.get('[data-testid="java-process-4242"]')
    expect(item.text()).toContain('最近连接')
    expect(item.get('[data-testid="java-process-port"]').text()).toContain('连接后分配')
    expect(wrapper.find('[data-testid="java-sidebar-recent-reconnect"]').exists()).toBe(false)
  })
})
