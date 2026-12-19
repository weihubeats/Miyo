/**
 * Java 调试插件轮询任务（任务七）：单飞 + 页面隐藏暂停 + 可见即补刷。
 *
 * 原实现直接 `setInterval`：慢 IPC 会与下一拍重叠；窗口隐藏时仍持续扫描
 * 进程 / 心跳，浪费 CPU 与 IPC。这里统一收口，保证任意时刻最多一个在途
 * 调用，并在页面重新可见时立即补一次，不缩短轮询间隔。
 */
export interface PollingTaskOptions {
  /** 页面隐藏时跳过定时 tick；重新可见时立即补刷（默认开启）。 */
  skipWhenHidden?: boolean
}

export interface PollingTask {
  start(): void
  stop(): void
  /** 手动触发一拍（仍受单飞与可见性约束）。 */
  tick(): Promise<void>
  isRunning(): boolean
}

export function createPollingTask(
  // 返回值忽略：允许直接传入返回 Promise<T> 的 store action。
  run: () => unknown,
  intervalMs: number,
  options: PollingTaskOptions = {},
): PollingTask {
  const skipWhenHidden = options.skipWhenHidden !== false
  let timer: ReturnType<typeof setInterval> | null = null
  let running = false
  let inFlight = false

  function isHidden(): boolean {
    return skipWhenHidden && typeof document !== 'undefined' && document.visibilityState === 'hidden'
  }

  async function tick(): Promise<void> {
    if (!running || inFlight || isHidden()) return
    inFlight = true
    try {
      await run()
    } finally {
      inFlight = false
    }
  }

  function onVisibilityChange(): void {
    if (document.visibilityState === 'visible') void tick()
  }

  function start(): void {
    if (running) return
    running = true
    if (skipWhenHidden && typeof document !== 'undefined') {
      document.addEventListener('visibilitychange', onVisibilityChange)
    }
    timer = setInterval(() => void tick(), intervalMs)
  }

  function stop(): void {
    running = false
    if (timer !== null) {
      clearInterval(timer)
      timer = null
    }
    if (skipWhenHidden && typeof document !== 'undefined') {
      document.removeEventListener('visibilitychange', onVisibilityChange)
    }
  }

  return { start, stop, tick, isRunning: () => running }
}
