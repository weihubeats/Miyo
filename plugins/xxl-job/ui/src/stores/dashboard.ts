import { reactive } from 'vue'
import { dashboardApi } from '../services/api'
import { settings } from './settings'
import type { DashboardOverview } from '../types'

export const dashboardState = reactive<{
  data: DashboardOverview | null
  loading: boolean
  error: string
  errorCode: string
  lastUpdatedAt: number
  instanceId: string | null
  days: number
}>({
  data: null,
  loading: false,
  error: '',
  errorCode: '',
  lastUpdatedAt: 0,
  instanceId: null,
  days: 7,
})

let requestSeq = 0
let controller: AbortController | null = null
let inflight: { instanceId: string; days: number; promise: Promise<void> } | null = null
let autoTimer: number | null = null
let autoInstanceId: string | null = null
let pageActive = false

function errorInfo(err: unknown): { code: string; message: string } {
  if (err && typeof err === 'object') {
    const e = err as { code?: unknown; message?: unknown }
    const code = typeof e.code === 'string' ? e.code : ''
    const message = typeof e.message === 'string' ? e.message : ''
    if (code || message) return { code, message: message || code }
  }
  return { code: '', message: err instanceof Error ? err.message : String(err) }
}

function isCancelled(err: unknown): boolean {
  const { code } = errorInfo(err)
  return code === 'CANCELLED' || code === 'ABORT_ERR'
}

export async function loadDashboard(
  instanceId: string,
  options: { keepData?: boolean; days?: number } = {},
): Promise<void> {
  if (!instanceId) {
    resetDashboard()
    return
  }
  const days = Math.min(14, Math.max(1, Math.round(options.days ?? dashboardState.days)))
  if (inflight && inflight.instanceId === instanceId && inflight.days === days) {
    return inflight.promise
  }
  if (controller) controller.abort()
  const switched = dashboardState.instanceId !== instanceId
  const rangeChanged = dashboardState.days !== days
  requestSeq += 1
  const seq = requestSeq
  controller = new AbortController()
  dashboardState.instanceId = instanceId
  dashboardState.days = days
  dashboardState.loading = true
  dashboardState.error = ''
  dashboardState.errorCode = ''
  if (switched || rangeChanged || !options.keepData) {
    dashboardState.data = null
    dashboardState.lastUpdatedAt = 0
  }

  const promise = (async () => {
    try {
      const data = await dashboardApi.overview(instanceId, days, controller?.signal)
      if (seq !== requestSeq) return
      dashboardState.data = data
      dashboardState.lastUpdatedAt = data.generated_at_ms
      dashboardState.error = ''
      dashboardState.errorCode = ''
    } catch (err) {
      if (seq !== requestSeq || isCancelled(err)) return
      const info = errorInfo(err)
      dashboardState.error = info.code ? `[${info.code}] ${info.message}` : info.message
      dashboardState.errorCode = info.code
    } finally {
      if (seq === requestSeq) {
        dashboardState.loading = false
        controller = null
        inflight = null
      }
    }
  })()
  inflight = { instanceId, days, promise }
  await promise
}

export function resetDashboard(): void {
  requestSeq += 1
  if (controller) {
    controller.abort()
    controller = null
  }
  inflight = null
  dashboardState.data = null
  dashboardState.loading = false
  dashboardState.error = ''
  dashboardState.errorCode = ''
  dashboardState.lastUpdatedAt = 0
  dashboardState.instanceId = null
}

function clearAutoTimer(): void {
  if (autoTimer !== null) {
    window.clearTimeout(autoTimer)
    autoTimer = null
  }
}

function scheduleAutoRefresh(): void {
  clearAutoTimer()
  if (!pageActive || !autoInstanceId || settings.autoRefreshSec <= 0) return
  autoTimer = window.setTimeout(async () => {
    if (pageActive && autoInstanceId) {
      if (document.visibilityState === 'visible' && !dashboardState.loading) {
        await loadDashboard(autoInstanceId, { keepData: true })
      }
      scheduleAutoRefresh()
    }
  }, settings.autoRefreshSec * 1000)
}

export function startDashboardAutoRefresh(instanceId: string | null): void {
  pageActive = true
  autoInstanceId = instanceId
  scheduleAutoRefresh()
}

export function updateAutoRefreshInstance(instanceId: string | null): void {
  autoInstanceId = instanceId
  scheduleAutoRefresh()
}

export function restartDashboardAutoRefresh(): void {
  scheduleAutoRefresh()
}

export function stopDashboardAutoRefresh(): void {
  pageActive = false
  autoInstanceId = null
  clearAutoTimer()
}
