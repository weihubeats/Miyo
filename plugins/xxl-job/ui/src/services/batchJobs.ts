export const BATCH_DEFAULT_CONCURRENCY = 3
export const BATCH_MAX_CONCURRENCY = 4

export type BatchAction = 'start' | 'stop'
export type BatchJobStatus = 'pending' | 'running' | 'success' | 'failed' | 'skipped'
export type BatchSkipReason = 'alreadyInTargetState' | 'queueCancelled' | 'contextChanged'

export interface BatchJobTarget {
  id: number
  name: string
  triggerStatus?: number
}

export interface BatchJobResult {
  id: number
  name: string
  status: BatchJobStatus
  reason?: BatchSkipReason
  message?: string
}

export interface BatchProgress {
  total: number
  pending: number
  running: number
  completed: number
  success: number
  failed: number
  skipped: number
  results: BatchJobResult[]
  cancelled: boolean
  stale: boolean
}

export interface BatchRunSummary extends BatchProgress {
  action: BatchAction
}

export interface BatchJobQueueOptions<T extends BatchJobTarget> {
  action: BatchAction
  items: T[]
  concurrency?: number
  execute: (item: T) => Promise<unknown>
  isActive?: () => boolean
  onProgress?: (progress: BatchProgress) => void
  formatSuccess?: (value: unknown) => string
  formatError?: (error: unknown) => string
}

export interface BatchJobQueue {
  start: () => Promise<BatchRunSummary>
  cancelQueued: () => void
}

function skipReason(item: BatchJobTarget, action: BatchAction): BatchSkipReason | null {
  if (action === 'start' && item.triggerStatus === 1) return 'alreadyInTargetState'
  if (action === 'stop' && item.triggerStatus !== 1) return 'alreadyInTargetState'
  return null
}

export function createBatchJobQueue<T extends BatchJobTarget>(
  options: BatchJobQueueOptions<T>,
): BatchJobQueue {
  const limit = Math.max(
    1,
    Math.min(
      BATCH_MAX_CONCURRENCY,
      Math.floor(options.concurrency ?? BATCH_DEFAULT_CONCURRENCY),
    ),
  )
  const items = options.items
  const results: BatchJobResult[] = items.map((item) => {
    const reason = skipReason(item, options.action)
    return {
      id: item.id,
      name: item.name,
      status: reason ? 'skipped' : 'pending',
      ...(reason ? { reason } : {}),
    }
  })

  let started = false
  let finished = false
  let cancelled = false
  let stale = false
  let active = 0
  let startPromise: Promise<BatchRunSummary> | null = null
  let resolveSummary: ((summary: BatchRunSummary) => void) | null = null

  const contextActive = () => (options.isActive ? options.isActive() : true)

  function snapshot(): BatchProgress {
    const running = results.filter((result) => result.status === 'running').length
    const pending = results.filter((result) => result.status === 'pending').length
    const success = results.filter((result) => result.status === 'success').length
    const failed = results.filter((result) => result.status === 'failed').length
    const skipped = results.filter((result) => result.status === 'skipped').length
    return {
      total: results.length,
      pending,
      running,
      completed: success + failed + skipped,
      success,
      failed,
      skipped,
      results: results.map((result) => ({ ...result })),
      cancelled,
      stale,
    }
  }

  function emit(): void {
    options.onProgress?.(snapshot())
  }

  function markPending(reason: BatchSkipReason): boolean {
    let changed = false
    for (let index = 0; index < results.length; index += 1) {
      if (results[index].status !== 'pending') continue
      results[index] = { ...results[index], status: 'skipped', reason }
      changed = true
    }
    return changed
  }

  function finishIfReady(): void {
    if (finished || active > 0) return
    if (results.some((result) => result.status === 'pending' || result.status === 'running')) {
      return
    }
    finished = true
    emit()
    resolveSummary?.({ ...snapshot(), action: options.action })
  }

  function pump(): void {
    if (finished) return
    if (!contextActive()) stale = true
    if (stale) {
      if (markPending('contextChanged')) emit()
      finishIfReady()
      return
    }
    if (cancelled) {
      if (markPending('queueCancelled')) emit()
    }
    while (!cancelled && !stale && active < limit) {
      const index = results.findIndex((result) => result.status === 'pending')
      if (index < 0) break
      const item = items[index]
      results[index] = { ...results[index], status: 'running' }
      active += 1
      emit()
      void Promise.resolve()
        .then(() => options.execute(item))
        .then(
          (value) => {
            results[index] = {
              ...results[index],
              status: 'success',
              message: options.formatSuccess?.(value) ?? '',
            }
          },
          (error) => {
            const fallback = error instanceof Error ? error.message : String(error)
            results[index] = {
              ...results[index],
              status: 'failed',
              message: options.formatError?.(error) ?? fallback,
            }
          },
        )
        .then(() => {
          active -= 1
          if (!contextActive()) stale = true
          emit()
          pump()
        })
    }
    finishIfReady()
  }

  function start(): Promise<BatchRunSummary> {
    if (startPromise) return startPromise
    started = true
    startPromise = new Promise<BatchRunSummary>((resolve) => {
      resolveSummary = resolve
    })
    emit()
    pump()
    return startPromise
  }

  function cancelQueued(): void {
    cancelled = true
    if (!started || finished) return
    if (markPending('queueCancelled')) emit()
    pump()
  }

  return { start, cancelQueued }
}
