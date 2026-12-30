import { describe, expect, it } from 'vitest'
import { createBatchJobQueue, type BatchJobTarget, type BatchProgress } from './batchJobs'

function target(id: number, triggerStatus = 0): BatchJobTarget {
  return { id, name: `任务 ${id}`, triggerStatus }
}

function deferred<T>() {
  let resolve!: (value: T) => void
  let reject!: (reason?: unknown) => void
  const promise = new Promise<T>((res, rej) => {
    resolve = res
    reject = rej
  })
  return { promise, resolve, reject }
}

const tick = () => new Promise((resolve) => setTimeout(resolve, 0))

describe('batch job queue', () => {
  it('runs all jobs with bounded concurrency', async () => {
    const targets = [1, 2, 3, 4, 5].map((id) => target(id))
    let active = 0
    let maxActive = 0
    const queue = createBatchJobQueue({
      action: 'start',
      items: targets,
      concurrency: 2,
      execute: async () => {
        active += 1
        maxActive = Math.max(maxActive, active)
        await tick()
        active -= 1
        return 'ok'
      },
    })
    const summary = await queue.start()
    expect(summary.success).toBe(5)
    expect(summary.failed).toBe(0)
    expect(summary.skipped).toBe(0)
    expect(maxActive).toBeLessThanOrEqual(2)
  })

  it('continues after a single job fails', async () => {
    const queue = createBatchJobQueue({
      action: 'start',
      items: [1, 2, 3, 4].map((id) => target(id)),
      concurrency: 3,
      execute: async (item) => {
        if (item.id === 2) throw new Error('admin business error')
        return 'ok'
      },
    })
    const summary = await queue.start()
    expect(summary.success).toBe(3)
    expect(summary.failed).toBe(1)
    expect(summary.results.find((item) => item.id === 2)?.status).toBe('failed')
  })

  it('records every failure when all jobs fail', async () => {
    const queue = createBatchJobQueue({
      action: 'stop',
      items: [1, 2, 3].map((id) => target(id, 1)),
      execute: async () => {
        throw new Error('session expired')
      },
    })
    const summary = await queue.start()
    expect(summary.success).toBe(0)
    expect(summary.failed).toBe(3)
    expect(summary.results.every((item) => item.status === 'failed')).toBe(true)
  })

  it('marks a timed-out request as failed without stopping the queue', async () => {
    const queue = createBatchJobQueue({
      action: 'start',
      items: [1, 2].map((id) => target(id)),
      execute: async (item) => {
        if (item.id === 1) throw Object.assign(new Error('request timeout'), { code: 'TIMEOUT' })
        return 'ok'
      },
    })
    const summary = await queue.start()
    expect(summary.failed).toBe(1)
    expect(summary.success).toBe(1)
    expect(summary.results.find((item) => item.id === 1)?.message).toContain('timeout')
  })

  it('cancels queued jobs but keeps in-flight results honest', async () => {
    const first = deferred<string>()
    const second = deferred<string>()
    const executed: number[] = []
    const progress: BatchProgress[] = []
    const queue = createBatchJobQueue({
      action: 'start',
      items: [1, 2, 3, 4, 5].map((id) => target(id)),
      concurrency: 2,
      onProgress: (value) => progress.push(value),
      execute: (item) => {
        executed.push(item.id)
        return item.id === 1 ? first.promise : second.promise
      },
    })
    const promise = queue.start()
    await tick()
    queue.cancelQueued()
    const afterCancel = progress[progress.length - 1]
    expect(afterCancel.results.filter((item) => item.status === 'running')).toHaveLength(2)
    expect(afterCancel.results.filter((item) => item.status === 'skipped')).toHaveLength(3)
    expect(afterCancel.results.filter((item) => item.reason === 'queueCancelled')).toHaveLength(3)
    first.resolve('ok')
    second.reject(new Error('admin rejected'))
    const summary = await promise
    expect(executed).toEqual([1, 2])
    expect(summary.success).toBe(1)
    expect(summary.failed).toBe(1)
    expect(summary.skipped).toBe(3)
  })

  it('does not submit twice when start is clicked repeatedly', async () => {
    let calls = 0
    const queue = createBatchJobQueue({
      action: 'start',
      items: [1, 2].map((id) => target(id)),
      execute: async () => {
        calls += 1
        return 'ok'
      },
    })
    const first = queue.start()
    const second = queue.start()
    expect(second).toBe(first)
    await first
    expect(calls).toBe(2)
  })

  it('isolates the old queue when the active instance changes', async () => {
    const first = deferred<string>()
    const executed: number[] = []
    let active = true
    const queue = createBatchJobQueue({
      action: 'start',
      items: [1, 2, 3, 4].map((id) => target(id)),
      concurrency: 1,
      isActive: () => active,
      execute: (item) => {
        executed.push(item.id)
        return first.promise
      },
    })
    const promise = queue.start()
    await tick()
    active = false
    first.resolve('ok')
    const summary = await promise
    expect(executed).toEqual([1])
    expect(summary.stale).toBe(true)
    expect(summary.success).toBe(1)
    expect(summary.skipped).toBe(3)
    expect(summary.results.filter((item) => item.reason === 'contextChanged')).toHaveLength(3)
  })

  it('marks jobs already in the target state as skipped', async () => {
    const executed: number[] = []
    const queue = createBatchJobQueue({
      action: 'start',
      items: [target(1, 1), target(2, 0)],
      execute: async (item) => {
        executed.push(item.id)
        return 'ok'
      },
    })
    const summary = await queue.start()
    expect(executed).toEqual([2])
    expect(summary.skipped).toBe(1)
    expect(summary.results.find((item) => item.id === 1)?.reason).toBe('alreadyInTargetState')
  })
})
