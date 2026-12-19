/**
 * Runtime 连接状态单源模型测试：四种模式、五类核心状态、操作入口边界。
 */
import { describe, expect, it } from 'vitest'
import type { AttachConnectionState } from './attachError'
import {
  RUNTIME_CONNECTION_STATE_KEYS,
  resolveRuntimeConnection,
  type RuntimeConnectionSource,
} from './runtimeConnection'
import type { JavaViewMode } from './viewMode'
import { zh } from '@/i18n/zh'
import { en } from '@/i18n/en'

function source(overrides: Partial<RuntimeConnectionSource> = {}): RuntimeConnectionSource {
  return {
    mode: 'attach',
    attachState: 'idle' as AttachConnectionState,
    attachPid: null,
    attachName: '',
    attachJavaVersion: '',
    attachPort: null,
    attachDetail: '',
    runtimeState: 'idle',
    runtimeConnecting: false,
    runtimeName: '',
    runtimeJavaVersion: '',
    runtimeVersion: '',
    runtimeDetail: '',
    hasRuntimeProject: false,
    reconnectPid: null,
    ...overrides,
  }
}

describe('resolveRuntimeConnection', () => {
  it('默认本地进程模式：未连接 / 扫描中 / 扫描失败是三个独立状态', () => {
    expect(resolveRuntimeConnection(source()).state).toBe('idle')
    expect(resolveRuntimeConnection(source({ attachState: 'scanning' })).state).toBe('scanning')

    const failed = resolveRuntimeConnection(
      source({ attachState: 'scan_failed', attachDetail: 'plugin disabled' }),
    )
    expect(failed.state).toBe('scan_failed')
    expect(failed.detailKey).toBe('java2.connScanFailedHint')
    expect(failed.detailParams).toEqual({ message: 'plugin disabled' })
    expect(failed.canRefresh).toBe(true)
  })

  it('主动断开与从未连接严格区分，且支持重连 / 刷新', () => {
    const disconnected = resolveRuntimeConnection(
      source({ attachState: 'disconnected', attachPid: 4242, reconnectPid: 4242 }),
    )
    expect(disconnected.state).toBe('disconnected')
    expect(disconnected.detailKey).toBe('java2.connDisconnectedHint')
    expect(disconnected.canReconnect).toBe(true)
    expect(disconnected.canRefresh).toBe(true)
    expect(disconnected.canDisconnect).toBe(false)
  })

  it('已连接：展示目标与真实端口，只保留断开操作', () => {
    const view = resolveRuntimeConnection(
      source({
        attachState: 'connected',
        attachPid: 4242,
        attachName: 'com.example.PayApplication',
        attachJavaVersion: '21.0.6',
        attachPort: 49_152,
      }),
    )
    expect(view.state).toBe('connected')
    expect(view.target).toBe('com.example.PayApplication')
    expect(view.port).toBe(49_152)
    expect(view.canChooseProcess).toBe(false)
    expect(view.canDisconnect).toBe(true)
  })

  it('连接失败与不支持仍保留独立语义，不合并成扫描失败', () => {
    expect(
      resolveRuntimeConnection(
        source({ attachState: 'failed', attachDetail: 'permission denied', reconnectPid: 42 }),
      ).state,
    ).toBe('failed')
    expect(
      resolveRuntimeConnection(
        source({ attachState: 'unsupported', attachDetail: 'DisableAttachMechanism' }),
      ).state,
    ).toBe('unsupported')
  })

  it('项目方法模式：选中已连接目标才显示就绪，否则只给一个去连接入口', () => {
    const idle = resolveRuntimeConnection(source({ mode: 'saved' }))
    expect(idle.state).toBe('idle')
    expect(idle.canGoAttach).toBe(true)
    expect(idle.canRefresh).toBe(false)

    const ready = resolveRuntimeConnection(
      source({
        mode: 'saved',
        attachState: 'connected',
        attachName: 'PayApplication',
        attachPort: 49_152,
      }),
    )
    expect(ready.state).toBe('connected')
    expect(ready.target).toBe('PayApplication')
    expect(ready.port).toBe(49_152)
    expect(ready.canGoAttach).toBe(false)
  })

  it('远程调试模式诚实标注协议未接入，不提供伪连接操作', () => {
    const remote = resolveRuntimeConnection(source({ mode: 'remote' }))
    expect(remote.state).toBe('unavailable')
    expect(remote.detailKey).toBe('java2.remoteUnsupportedTitle')
    expect(remote.canRefresh).toBe(false)
    expect(remote.canReconnect).toBe(false)
    expect(remote.canDisconnect).toBe(false)
  })

  it('Runtime SDK 兼容模式：连接中 / 已连接 / 失败 / 未连接四态', () => {
    const base = source({ mode: 'runtime', hasRuntimeProject: true, runtimeName: 'legacy-app' })
    expect(resolveRuntimeConnection(base).state).toBe('idle')
    expect(resolveRuntimeConnection({ ...base, runtimeConnecting: true }).state).toBe('connecting')
    const ok = resolveRuntimeConnection({ ...base, runtimeState: 'ok' })
    expect(ok.state).toBe('connected')
    expect(ok.canDisconnect).toBe(true)
    const fail = resolveRuntimeConnection({
      ...base,
      runtimeState: 'fail',
      runtimeDetail: 'connection refused',
    })
    expect(fail.state).toBe('failed')
    expect(fail.canReconnect).toBe(true)
  })

  it('四种模式在统一连接条上有明确身份与边界说明', () => {
    const modes: JavaViewMode[] = ['attach', 'saved', 'remote', 'runtime']
    const zhDict = zh as unknown as Record<string, string>
    const enDict = en as unknown as Record<string, string>
    for (const mode of modes) {
      const view = resolveRuntimeConnection(source({ mode }))
      for (const key of [view.modeLabelKey, view.modeHintKey, view.labelKey]) {
        expect(zhDict[key], `zh missing ${key}`).toBeTruthy()
        expect(enDict[key], `en missing ${key}`).toBeTruthy()
      }
    }
    expect(resolveRuntimeConnection(source({ mode: 'runtime' })).modeHintKey).toBe(
      'java2.modeDescRuntime',
    )
  })

  it('所有统一状态都有中英文案与色调', () => {
    const zhDict = zh as unknown as Record<string, string>
    const enDict = en as unknown as Record<string, string>
    for (const state of Object.keys(RUNTIME_CONNECTION_STATE_KEYS) as (keyof typeof RUNTIME_CONNECTION_STATE_KEYS)[]) {
      const key = RUNTIME_CONNECTION_STATE_KEYS[state].label
      expect(zhDict[key], `zh missing ${key}`).toBeTruthy()
      expect(enDict[key], `en missing ${key}`).toBeTruthy()
    }
  })
})
