/**
 * 插件 ↔ Sidecar 通信示例（Miyo 插件 SDK 路径）。
 *
 * 通过 `commands.invoke('plugin_sidecar_request')` 调用自己 Sidecar 的短 RPC，
 * 通过 `events.subscribe('sidecar.event' | 'sidecar.status')` 订阅宿主转发的
 * 长任务 / 生命周期事件。长任务不占用请求-响应通道：`consume_start` 只返回
 * task_id，后续批次和取消结果由事件推进（`task_cancel` / `consume_stop`）。
 */
import { ref } from 'vue'
import { HostRpcError, callHost, subscribeHostEvent } from './rpc'

export const PLUGIN_ID = 'com.miyo.kafka'

export interface SidecarHealth {
  status: string
  sidecar_version: string
  protocol_version: number
  backend: string
  real_kafka: boolean
  simulated: boolean
  uptime_ms: number
  active_tasks: number
  connections: number
  operations: string[]
  config_store_error?: string | null
}

export interface SidecarErrorBody {
  code: string
  message: string
  retryable: boolean
  details?: unknown
}

interface OperationEnvelope<T> {
  success: boolean
  data?: T
  error?: SidecarErrorBody
}

export interface SidecarRuntimeEvent {
  phase: 'starting' | 'running' | 'restarting' | 'stopped' | 'error'
  pid: number | null
  sidecarVersion: string
  restarts: number
  lastError: string
  updatedAt: number
}

export interface SidecarEventRecord {
  event: string
  payload: unknown
  receivedAt: number
}

export const sidecarHealth = ref<SidecarHealth | null>(null)
export const sidecarHealthError = ref('')
export const sidecarHealthLoading = ref(false)
export const sidecarRuntime = ref<SidecarRuntimeEvent | null>(null)
export const sidecarLastEvent = ref<SidecarEventRecord | null>(null)
export const sidecarMonitorNotice = ref('')

function errorMessage(err: unknown): string {
  return err instanceof Error ? err.message : String(err)
}

/** 调用 Sidecar 短 RPC，并保留业务错误码（如 NOT_IMPLEMENTED / TASK_NOT_FOUND）。 */
export async function sidecarRequest<T = unknown>(
  method: string,
  params: Record<string, unknown> = {},
  options: { signal?: AbortSignal } = {},
): Promise<T> {
  const envelope = await callHost<OperationEnvelope<T>>(
    'commands.invoke',
    {
      command: 'plugin_sidecar_request',
      args: {
        id: PLUGIN_ID,
        method,
        params,
      },
    },
    options,
  )
  if (!envelope || typeof envelope !== 'object') {
    throw new HostRpcError('SIDECAR_PROTOCOL', 'Sidecar 返回了无法识别的响应')
  }
  if (!envelope.success) {
    throw new HostRpcError(
      envelope.error?.code ?? 'SIDECAR_ERROR',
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

let monitorStarted = false

/** 启动页面时订阅状态/业务事件，并做一次健康检查（幂等）。 */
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
        if (record.event === 'task.started' || record.event === 'task.cancelled') {
          void refreshSidecarHealth()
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
      })
    } catch (err) {
      sidecarMonitorNotice.value = `事件订阅不可用：${errorMessage(err)}`
    }
  }
  await refreshSidecarHealth()
}

export function formatUptime(ms: number): string {
  const seconds = Math.max(0, Math.floor(ms / 1000))
  if (seconds < 60) return `${seconds} 秒`
  const minutes = Math.floor(seconds / 60)
  if (minutes < 60) return `${minutes} 分 ${seconds % 60} 秒`
  const hours = Math.floor(minutes / 60)
  return `${hours} 小时 ${minutes % 60} 分`
}
