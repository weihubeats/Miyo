import { tFallback } from '@/stores/locale'

/**
 * `ui-sidecar` 插件的宿主侧运行状态。
 *
 * 与后端 Supervisor 的 `SidecarLifecycle` 事件一一对应；服务端进程退出、
 * 重启退避与放弃恢复都会反映到这里，供插件宿主页和 SDK 事件订阅展示。
 */
export type SidecarRuntimePhase =
  | 'starting'
  | 'running'
  | 'restarting'
  | 'stopped'
  | 'error'

export interface SidecarRuntimeState {
  phase: SidecarRuntimePhase
  pid: number | null
  sidecarVersion: string
  /** 1 小时窗口内崩溃重启次数（Supervisor 计数）。 */
  restarts: number
  lastError: string
  updatedAt: number
}

export interface SidecarLifecycleEvent {
  type:
    | 'started'
    | 'stopped'
    | 'crashed'
    | 'restarting'
    | 'restart_failed'
    | 'restart_blocked'
    | 'abandoned'
  plugin_id: string
  pid?: number
  sidecar_version?: string
  restarts?: number
  code?: number | null
  reason?: string
  will_restart?: boolean
  attempt?: number
  backoff_ms?: number
  message?: string
}

export function initialSidecarState(): SidecarRuntimeState {
  return {
    phase: 'starting',
    pid: null,
    sidecarVersion: '',
    restarts: 0,
    lastError: '',
    updatedAt: Date.now(),
  }
}

/** 仅由 `start` / `restartSidecar` 成功返回时使用。 */
export function runningSidecarState(status: {
  pid: number
  sidecar_version: string
  restarts_last_hour: number
  last_error?: string | null
}): SidecarRuntimeState {
  return {
    phase: 'running',
    pid: status.pid,
    sidecarVersion: status.sidecar_version,
    restarts: status.restarts_last_hour,
    lastError: status.last_error ?? '',
    updatedAt: Date.now(),
  }
}

/**
 * 归约一条生命周期事件。旧代际的 Stopped/Crashed 会在新进程 Started 之后
 * 迟到（start 幂等替换），因此带 pid 的终态事件必须匹配当前 pid。
 */
export function reduceSidecarLifecycle(
  current: SidecarRuntimeState | undefined,
  event: SidecarLifecycleEvent,
): SidecarRuntimeState {
  const base = current ?? initialSidecarState()
  const stalePid =
    event.pid !== undefined &&
    base.pid !== null &&
    event.pid !== base.pid &&
    (event.type === 'stopped' || event.type === 'crashed')
  if (stalePid) return base

  switch (event.type) {
    case 'started':
      return {
        phase: 'running',
        pid: event.pid ?? base.pid,
        sidecarVersion: event.sidecar_version ?? base.sidecarVersion,
        restarts: event.restarts ?? base.restarts,
        lastError: '',
        updatedAt: Date.now(),
      }
    case 'stopped':
      return {
        ...base,
        phase: 'stopped',
        pid: null,
        lastError: '',
        updatedAt: Date.now(),
      }
    case 'crashed': {
      const code = event.code === undefined || event.code === null ? '' : ` (code=${event.code})`
      return {
        ...base,
        phase: event.will_restart ? 'restarting' : 'error',
        lastError: `${event.reason ?? tFallback('plugins.host.sidecarError')}${code}`,
        updatedAt: Date.now(),
      }
    }
    case 'restarting':
      return {
        ...base,
        phase: 'restarting',
        restarts: event.attempt ?? base.restarts,
        updatedAt: Date.now(),
      }
    case 'restart_failed':
    case 'restart_blocked':
    case 'abandoned':
      return {
        ...base,
        phase: 'error',
        pid: null,
        lastError: event.message ?? base.lastError,
        updatedAt: Date.now(),
      }
  }
}
