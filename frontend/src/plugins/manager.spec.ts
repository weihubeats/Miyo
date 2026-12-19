/**
 * PluginManager 生命周期单测：安装 → 启用 → 激活（导航/路由注册）→ 停用（回收）→
 * 卸载；激活失败恢复；兼容性预检；路由冲突防护。
 *
 * 后端 IPC 整体打桩（invoke mock）：生命周期编排是本 store 的职责边界，
 * 持久化正确性由 Rust 侧 repository 测试保证。
 */
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import router from '@/router'
import { useLocaleStore } from '@/stores/locale'
import { usePluginManager } from '@/plugins/manager'
import { pluginEventBus } from '@/plugins/events'
import { JAVA_DEBUG_PLUGIN_ID, javaView } from '@/testUtils/pluginFixture'

const { invokeMock, listenMock } = vi.hoisted(() => ({
  invokeMock: vi.fn(),
  listenMock: vi.fn(),
}))
vi.mock('@tauri-apps/api/core', () => ({ invoke: invokeMock }))
vi.mock('@tauri-apps/api/event', () => ({ listen: listenMock }))

beforeEach(async () => {
  vi.clearAllMocks()
  invokeMock.mockReset()
  listenMock.mockReset()
  listenMock.mockResolvedValue(() => {})
  setActivePinia(createPinia())
  useLocaleStore().setMode('zh')
  // 清理真实 router：上一用例注册的插件路由不串场
  for (const route of router.getRoutes()) {
    if (String(route.name).startsWith('plugin-')) router.removeRoute(String(route.name))
  }
})

describe('PluginManager 生命周期', () => {
  it('boot：启用态插件自动激活，注册导航与路由', async () => {
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd.endsWith('plugin_list_installed')) return [javaView()]
      throw new Error(`unexpected ${cmd}`)
    })

    const manager = usePluginManager()
    await manager.boot()
    // 激活是异步链（动态 import 模块），等待运行时态落地
    await vi.waitFor(() => {
      expect(manager.isActive(JAVA_DEBUG_PLUGIN_ID)).toBe(true)
    })

    // 导航注册
    expect(manager.activeNavItems).toHaveLength(1)
    expect(manager.activeNavItems[0].item.route).toBe('/java-debug')
    expect(manager.activeNavItems[0].item.label_key).toBe('pnav.javaDebug')
    // 路由注册（可解析）
    expect(router.hasRoute('plugin-java-debug-main')).toBe(true)
    expect(router.resolve('/java-debug').matched.length).toBe(1)
    // 激活耗时指标
    const entry = manager.entries.get(JAVA_DEBUG_PLUGIN_ID)
    expect(entry?.activateCount).toBe(1)
    expect(entry?.lastActivateMs).toBeGreaterThanOrEqual(0)
  })

  it('disable：停用后导航 / 路由回收，路由跳转被守卫重定向', async () => {
    invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      if (cmd.endsWith('plugin_list_installed')) return [javaView()]
      if (cmd.endsWith('plugin_set_enabled')) {
        return javaView({ view: { enabled: args?.enabled as boolean, state: args?.enabled ? 'enabled' : 'installed' } })
      }
      throw new Error(`unexpected ${cmd}`)
    })

    const manager = usePluginManager()
    await manager.boot()
    await vi.waitFor(() => expect(manager.isActive(JAVA_DEBUG_PLUGIN_ID)).toBe(true))

    await manager.disable(JAVA_DEBUG_PLUGIN_ID)
    // 导航清空 / 路由注销
    expect(manager.activeNavItems).toHaveLength(0)
    expect(router.hasRoute('plugin-java-debug-main')).toBe(false)
    expect(manager.isActive(JAVA_DEBUG_PLUGIN_ID)).toBe(false)
    expect(invokeMock).toHaveBeenCalledWith(
      'plugin:miyo|plugin_set_enabled',
      expect.objectContaining({ id: JAVA_DEBUG_PLUGIN_ID, enabled: false }),
    )
  })

  it('uninstall：注册表清空，后端卸载命令被调用', async () => {
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd.endsWith('plugin_list_installed')) return [javaView()]
      if (cmd.endsWith('plugin_uninstall')) return null
      // 深度清理用例：重新安装 / 启用 builtin（视图原样返回即可）
      if (cmd.endsWith('plugin_install_builtin')) return javaView()
      if (cmd.endsWith('plugin_set_enabled')) {
        const v = javaView()
        return { ...v, enabled: (v as { enabled: boolean }).enabled }
      }
      throw new Error(`unexpected ${cmd}`)
    })

    const manager = usePluginManager()
    await manager.boot()
    await vi.waitFor(() => expect(manager.isActive(JAVA_DEBUG_PLUGIN_ID)).toBe(true))

    await manager.uninstall(JAVA_DEBUG_PLUGIN_ID)
    expect(manager.entries.has(JAVA_DEBUG_PLUGIN_ID)).toBe(false)
    expect(manager.activeNavItems).toHaveLength(0)
    expect(router.hasRoute('plugin-java-debug-main')).toBe(false)
    expect(invokeMock).toHaveBeenCalledWith('plugin:miyo|plugin_uninstall', {
      id: JAVA_DEBUG_PLUGIN_ID,
      keepData: true,
    })

    // 不保留数据：前端按 manifest.storage_keys 声明清除 localStorage 前缀
    localStorage.setItem('miyo.java.favorites', '[]')
    await manager.installBuiltin(JAVA_DEBUG_PLUGIN_ID)
    await manager.enable(JAVA_DEBUG_PLUGIN_ID)
    await manager.uninstall(JAVA_DEBUG_PLUGIN_ID, false)
    expect(localStorage.getItem('miyo.java.favorites')).toBeNull()
  })

  it('激活失败：状态转 error 并上报后端（恢复入口可见）', async () => {
    // 用不存在的插件 id 模拟 loader 缺失（非内置目录插件不可激活）
    invokeMock.mockImplementation(async (cmd: string, _args?: Record<string, unknown>) => {
      if (cmd.endsWith('plugin_list_installed')) {
        return [javaView({ manifest: { id: 'com.example.ghost', nav: [] } })]
      }
      if (cmd.endsWith('plugin_report_error')) return null
      if (cmd.endsWith('plugin_set_enabled')) return javaView({ manifest: { id: 'com.example.ghost', nav: [] } })
      throw new Error(`unexpected ${cmd}`)
    })

    const manager = usePluginManager()
    await manager.boot()
    await vi.waitFor(() => {
      expect(manager.entries.get('com.example.ghost')?.runtime).toBe('error')
    })
    expect(invokeMock).toHaveBeenCalledWith(
      'plugin:miyo|plugin_report_error',
      expect.objectContaining({ id: 'com.example.ghost' }),
    )
    // 视图状态同步为 error（管理中心展示恢复入口）
    expect(manager.entries.get('com.example.ghost')?.view.state).toBe('error')
  })

  it('enable：版本不兼容在前端预检拒绝（不发 IPC）', async () => {
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd.endsWith('plugin_list_installed')) {
        return [javaView({ view: { enabled: false, state: 'installed' }, manifest: { min_app_version: '9.9.9' } })]
      }
      throw new Error(`unexpected ${cmd}`)
    })

    const manager = usePluginManager()
    await manager.boot()
    await expect(manager.enable(JAVA_DEBUG_PLUGIN_ID)).rejects.toThrow('PLUGIN_INCOMPATIBLE')
    // 预检失败：未发生启用 IPC
    const enableCalls = invokeMock.mock.calls.filter(([cmd]) => String(cmd).endsWith('plugin_set_enabled'))
    expect(enableCalls).toHaveLength(0)
  })

  it('SDK SDK 协议版本不受支持：拒绝启用', async () => {
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd.endsWith('plugin_list_installed')) {
        return [javaView({ view: { enabled: false, state: 'installed' }, manifest: { sdk_version: 2 } })]
      }
      throw new Error(`unexpected ${cmd}`)
    })
    const manager = usePluginManager()
    await manager.boot()
    await expect(manager.enable(JAVA_DEBUG_PLUGIN_ID)).rejects.toThrow('PLUGIN_INCOMPATIBLE')
  })

  it('路由冲突防护：插件不得注册核心路由 / 他人路由', async () => {
    const manager = usePluginManager()
    expect(() =>
      manager.hostBridge.registerRoute(JAVA_DEBUG_PLUGIN_ID, {
        path: '/projects',
        load: async () => ({}),
      }),
    ).toThrow('PLUGIN_ROUTE_CONFLICT')

    manager.hostBridge.registerRoute('com.a.one', { path: '/p/a', load: async () => ({}) })
    expect(() =>
      manager.hostBridge.registerRoute('com.b.two', { path: '/p/a', load: async () => ({}) }),
    ).toThrow('PLUGIN_ROUTE_CONFLICT')
  })

  it('registerCommand：激活中插件命令进面板注册表；停用/卸载自动注销', async () => {    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd.endsWith('plugin_list_installed')) return [javaView()]
      if (cmd.endsWith('plugin_uninstall')) return null
      if (cmd.endsWith('plugin_set_enabled')) {
        const v = javaView()
        return { ...v, enabled: false }
      }
      throw new Error(`unexpected ${cmd}`)
    })

    const manager = usePluginManager()
    await manager.boot()
    await vi.waitFor(() => expect(manager.isActive(JAVA_DEBUG_PLUGIN_ID)).toBe(true))

    // 注册两条命令 → activeCommandItems 可见
    manager.hostBridge.registerCommand(JAVA_DEBUG_PLUGIN_ID, {
      id: 'clear-cache',
      label: '清理组件缓存',
    })
    manager.hostBridge.registerCommand(JAVA_DEBUG_PLUGIN_ID, {
      id: 'scan-now',
      label: '立即扫描进程',
      icon: 'zap',
    })
    expect(manager.activeCommandItems.map((c) => c.id)).toEqual(['clear-cache', 'scan-now'])

    // 停用 → 命令随激活态消失
    await manager.disable(JAVA_DEBUG_PLUGIN_ID)
    expect(manager.activeCommandItems).toHaveLength(0)
  })

  it('ui-sidecar：激活前启动 Sidecar，异常事件驱动状态，停用释放 Sidecar', async () => {
    const KAFKA_ID = 'com.miyo.kafka'
    const kafkaView = () =>
      javaView({
        manifest: {
          id: KAFKA_ID,
          name: 'Kafka 调试',
          description: 'Kafka 调试插件',
          kind: 'ui-sidecar',
          entry: 'index.html',
          nav: [
            {
              id: 'main',
              label: 'Kafka 调试',
              icon: 'server',
              route: '/p/com-miyo-kafka',
              order: 45,
            },
          ],
          storage_keys: [],
          permissions: [
            'std.storage',
            'std.events',
            'runtime.process.start',
            'runtime.process.stop',
          ],
          sidecar: {
            executable: 'bin/kafka-sidecar',
            protocol: 1,
            max_memory_mb: 256,
            restart_policy: 'on-crash',
          },
        },
        view: {
          kind: 'ui-sidecar',
          source: 'local',
          install_path: '/tmp/miyo-kafka-test',
        },
      })
    const listeners: Record<string, (event: { payload: unknown }) => void> = {}
    listenMock.mockImplementation(
      async (name: string, cb: (event: { payload: unknown }) => void) => {
        listeners[name] = cb
        return () => {}
      },
    )
    invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      if (cmd.endsWith('plugin_list_installed')) return [kafkaView()]
      if (cmd.endsWith('plugin_sidecar_start')) {
        return {
          plugin_id: KAFKA_ID,
          pid: 4321,
          sidecar_version: '0.1.0',
          started_at_ms: 1,
          restarts_last_hour: 0,
          last_error: null,
        }
      }
      if (cmd.endsWith('plugin_sidecar_stop')) return null
      if (cmd.endsWith('plugin_set_enabled')) {
        return { ...kafkaView(), enabled: args?.enabled as boolean }
      }
      if (cmd.endsWith('plugin_report_error')) return null
      throw new Error(`unexpected ${cmd}`)
    })

    const manager = usePluginManager()
    await manager.boot()
    await vi.waitFor(() => expect(manager.isActive(KAFKA_ID)).toBe(true))

    expect(invokeMock).toHaveBeenCalledWith(
      'plugin:miyo|plugin_sidecar_start',
      expect.objectContaining({ id: KAFKA_ID }),
    )
    expect(manager.sidecarStateOf(KAFKA_ID)?.phase).toBe('running')
    expect(manager.sidecarStateOf(KAFKA_ID)?.pid).toBe(4321)
    expect(router.hasRoute('plugin-com.miyo.kafka-main')).toBe(true)
    await vi.waitFor(() => {
      expect(listeners['miyo:sidecar-lifecycle']).toBeDefined()
      expect(listeners['miyo:plugin-sidecar-event']).toBeDefined()
    })

    // 崩溃 → 重启 → 放弃恢复：生命周期事件实时反映到前端状态。
    listeners['miyo:sidecar-lifecycle']({
      payload: {
        type: 'crashed',
        plugin_id: KAFKA_ID,
        pid: 4321,
        code: 1,
        reason: '进程退出',
        will_restart: true,
      },
    })
    expect(manager.sidecarStateOf(KAFKA_ID)?.phase).toBe('restarting')
    expect(manager.sidecarStateOf(KAFKA_ID)?.lastError).toContain('进程退出')
    listeners['miyo:sidecar-lifecycle']({
      payload: { type: 'restarting', plugin_id: KAFKA_ID, attempt: 1, backoff_ms: 200 },
    })
    listeners['miyo:sidecar-lifecycle']({
      payload: {
        type: 'started',
        plugin_id: KAFKA_ID,
        pid: 5678,
        sidecar_version: '0.1.0',
        restarts: 1,
      },
    })
    expect(manager.sidecarStateOf(KAFKA_ID)?.phase).toBe('running')
    expect(manager.sidecarStateOf(KAFKA_ID)?.pid).toBe(5678)
    // 旧代际迟到的 Stopped 不得覆盖新进程。
    listeners['miyo:sidecar-lifecycle']({
      payload: { type: 'stopped', plugin_id: KAFKA_ID, pid: 4321, reason: '旧进程' },
    })
    expect(manager.sidecarStateOf(KAFKA_ID)?.phase).toBe('running')
    listeners['miyo:sidecar-lifecycle']({
      payload: {
        type: 'abandoned',
        plugin_id: KAFKA_ID,
        message: '重启次数超限，停止自动恢复',
      },
    })
    expect(manager.sidecarStateOf(KAFKA_ID)?.phase).toBe('error')
    expect(manager.sidecarStateOf(KAFKA_ID)?.lastError).toContain('重启次数超限')

    // Sidecar evt → 插件 SDK 事件总线（iframe 通过 events.subscribe 接收）。
    const onSidecarEvent = vi.fn()
    const off = pluginEventBus.on(`${KAFKA_ID}:sidecar.event`, onSidecarEvent)
    listeners['miyo:plugin-sidecar-event']({
      payload: {
        plugin_id: KAFKA_ID,
        event: 'consume.batch',
        payload: { task_id: 'task-1', simulated: true },
      },
    })
    expect(onSidecarEvent).toHaveBeenCalledWith({
      event: 'consume.batch',
      payload: { task_id: 'task-1', simulated: true },
    })
    off()

    await manager.disable(KAFKA_ID)
    expect(manager.isActive(KAFKA_ID)).toBe(false)
    expect(manager.sidecarStateOf(KAFKA_ID)?.phase).toBe('stopped')
    expect(invokeMock).toHaveBeenCalledWith(
      'plugin:miyo|plugin_sidecar_stop',
      expect.objectContaining({ id: KAFKA_ID }),
    )
    expect(router.hasRoute('plugin-com.miyo.kafka-main')).toBe(false)
  })

  it('ui-sidecar：Sidecar 启动失败时激活失败并上报错误', async () => {
    const KAFKA_ID = 'com.miyo.kafka'
    const view = javaView({
      manifest: {
        id: KAFKA_ID,
        name: 'Kafka 调试',
        kind: 'ui-sidecar',
        entry: 'index.html',
        nav: [
          { id: 'main', label: 'Kafka 调试', route: '/p/com-miyo-kafka', order: 45 },
        ],
        permissions: ['runtime.process.start', 'runtime.process.stop'],
        sidecar: {
          executable: 'bin/kafka-sidecar',
          protocol: 1,
          restart_policy: 'on-crash',
        },
      },
      view: { kind: 'ui-sidecar', source: 'local', install_path: '/tmp/miyo-kafka-test' },
    })
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd.endsWith('plugin_list_installed')) return [view]
      if (cmd.endsWith('plugin_sidecar_start')) throw new Error('sidecar 启动失败')
      if (cmd.endsWith('plugin_sidecar_stop')) return null
      if (cmd.endsWith('plugin_report_error')) return null
      throw new Error(`unexpected ${cmd}`)
    })

    const manager = usePluginManager()
    await manager.boot()
    await vi.waitFor(() => {
      expect(manager.entries.get(KAFKA_ID)?.runtime).toBe('error')
    })
    expect(manager.sidecarStateOf(KAFKA_ID)?.phase).toBe('error')
    expect(manager.sidecarStateOf(KAFKA_ID)?.lastError).toContain('sidecar 启动失败')
    expect(invokeMock).toHaveBeenCalledWith(
      'plugin:miyo|plugin_sidecar_stop',
      expect.objectContaining({ id: KAFKA_ID }),
    )
    expect(invokeMock).toHaveBeenCalledWith(
      'plugin:miyo|plugin_report_error',
      expect.objectContaining({ id: KAFKA_ID }),
    )
    expect(manager.isActive(KAFKA_ID)).toBe(false)
  })
})
