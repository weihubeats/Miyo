/**
 * 任务七：轮询任务单飞 / 页面隐藏暂停 / 可见补刷 / 停止回收。
 */
import { afterEach, describe, expect, it, vi } from 'vitest'
import { createPollingTask } from '@/domains/java-debug/utils/polling'

function setVisibility(state: 'visible' | 'hidden'): void {
  Object.defineProperty(document, 'visibilityState', { configurable: true, value: state })
  document.dispatchEvent(new Event('visibilitychange'))
}

afterEach(() => {
  vi.useRealTimers()
  setVisibility('visible')
})

describe('createPollingTask', () => {
  it('在途调用未完成时不叠加下一拍', async () => {
    vi.useFakeTimers()
    let calls = 0
    let release: () => void = () => undefined
    const gate = new Promise<void>((resolve) => {
      release = resolve
    })
    const task = createPollingTask(async () => {
      calls++
      await gate
    }, 100)

    task.start()
    await vi.advanceTimersByTimeAsync(350)
    expect(calls).toBe(1)

    release()
    await Promise.resolve()
    await vi.advanceTimersByTimeAsync(100)
    expect(calls).toBe(2)
    task.stop()
  })

  it('页面隐藏时跳过定时 tick，重新可见立即补刷', async () => {
    vi.useFakeTimers()
    let calls = 0
    const task = createPollingTask(() => {
      calls++
    }, 100)

    task.start()
    setVisibility('hidden')
    await vi.advanceTimersByTimeAsync(500)
    expect(calls).toBe(0)

    setVisibility('visible')
    await Promise.resolve()
    expect(calls).toBe(1)
    task.stop()
  })

  it('stop 后定时器与可见性监听都回收', async () => {
    vi.useFakeTimers()
    let calls = 0
    const task = createPollingTask(() => {
      calls++
    }, 100)

    task.start()
    expect(task.isRunning()).toBe(true)
    task.stop()
    expect(task.isRunning()).toBe(false)
    await vi.advanceTimersByTimeAsync(500)
    setVisibility('visible')
    await Promise.resolve()
    expect(calls).toBe(0)
  })

  it('skipWhenHidden=false 时保持后台轮询（心跳等不依赖可见性的任务）', async () => {
    vi.useFakeTimers()
    let calls = 0
    const task = createPollingTask(
      () => {
        calls++
      },
      100,
      { skipWhenHidden: false },
    )

    task.start()
    setVisibility('hidden')
    await vi.advanceTimersByTimeAsync(250)
    expect(calls).toBeGreaterThanOrEqual(2)
    task.stop()
  })
})
