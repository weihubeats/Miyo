/**
 * 插件 ↔ Sidecar 通信与宿主事件订阅。
 *
 * - 短 RPC：commands.invoke('plugin_sidecar_request')
 * - 生命周期：events.subscribe('sidecar.status')（宿主 Supervisor 转发）
 * - 业务事件：events.subscribe('sidecar.event')
 */
import { ref } from 'vue'
import { HostRpcError, callHost, subscribeHostEvent } from './rpc'
import type {
  OperationEnvelope,
  SidecarEventRecord,
  SidecarHealth,
  SidecarRuntimeEvent,
} from '../types'

export const PLUGIN_ID = 'com.miyo.xxl-job'

export const sidecarHealth = ref<SidecarHealth | null>(null)
export const sidecarHealthError = ref('')
export const sidecarHealthLoading = ref(false)
export const sidecarRuntime = ref<SidecarRuntimeEvent | null>(null)
export const sidecarLastEvent = ref<SidecarEventRecord | null>(null)
export const sidecarMonitorNotice = ref('')

function errorMessage(err: unknown): string {
  return err instanceof Error ? err.message : String(err)
}

type SessionExpiredHandler = (instanceId?: string) => void
let sessionExpiredHandler: SessionExpiredHandler | null = null

/** 任一业务调用返回 SESSION_EXPIRED 时通知实例状态，避免界面继续显示“已连接”。 */
export function setSessionExpiredHandler(handler: SessionExpiredHandler | null): void {
  sessionExpiredHandler = handler
}

export async function sidecarRequest<T = unknown>(
  method: string,
  params: Record<string, unknown> = {},
  options: { signal?: AbortSignal } = {},
): Promise<T> {
  const envelope = await callHost<OperationEnvelope<T>>(
    'commands.invoke',
    {
      command: 'plugin_sidecar_request',
      args: { id: PLUGIN_ID, method, params },
    },
    options,
  )
  if (!envelope || typeof envelope !== 'object') {
    throw new HostRpcError('SIDECAR_PROTOCOL', 'Sidecar 返回了无法识别的响应')
  }
  if (!envelope.success) {
    const code = envelope.error?.code ?? 'SIDECAR_ERROR'
    if (code === 'SESSION_EXPIRED') {
      const instanceId =
        typeof params.instance_id === 'string' ? params.instance_id : undefined
      sessionExpiredHandler?.(instanceId)
    }
    throw new HostRpcError(
      code,
      envelope.error?.message ?? 'Sidecar 调用失败',
      envelope.error?.details,
    )
  }
  return envelope.data as T
}

export async function refreshSidecarHealth(): Promise<void> {
  sidecarHealthLoading.value = true
  try {
    sidecarHealth.value = await sidecarRequest<SidecarHealth>('health')
    sidecarHealthError.value = ''
  } catch (err) {
    sidecarHealth.value = null
    sidecarHealthError.value = errorMessage(err)
  } finally {
    sidecarHealthLoading.value = false
  }
}

/** 请求宿主重新启动 Sidecar（需 runtime.process.start 权限）。 */
export async function restartSidecar(): Promise<void> {
  await callHost('commands.invoke', {
    command: 'plugin_sidecar_start',
    args: { id: PLUGIN_ID },
  })
  await refreshSidecarHealth()
}

let monitorStarted = false

/** 启动页面时订阅状态 / 业务事件并做一次健康检查（幂等）。 */
export async function startSidecarMonitor(): Promise<void> {
  if (!monitorStarted) {
    monitorStarted = true
    try {
      await subscribeHostEvent('sidecar.event', (payload) => {
        if (!payload || typeof payload !== 'object') return
        const record = payload as { event?: unknown; payload?: unknown }
        if (typeof record.event !== 'string') return
        sidecarLastEvent.value = {
          event: record.event,
          payload: record.payload,
          receivedAt: Date.now(),
        }
      })
      await subscribeHostEvent('sidecar.status', (payload) => {
        if (!payload || typeof payload !== 'object') return
        const state = payload as Partial<SidecarRuntimeEvent>
        if (typeof state.phase !== 'string') return
        sidecarRuntime.value = {
          phase: state.phase,
          pid: typeof state.pid === 'number' ? state.pid : null,
          sidecarVersion: state.sidecarVersion ?? '',
          restarts: typeof state.restarts === 'number' ? state.restarts : 0,
          lastError: state.lastError ?? '',
          updatedAt: typeof state.updatedAt === 'number' ? state.updatedAt : Date.now(),
        }
        if (state.phase === 'running') void refreshSidecarHealth()
      })
    } catch (err) {
      sidecarMonitorNotice.value = `事件订阅不可用：${errorMessage(err)}`
    }
  }
  await refreshSidecarHealth()
}

export { formatUptime } from './format'
