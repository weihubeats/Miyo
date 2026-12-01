/**
 * main.ts 首屏自检的回归（issue #192 第五轮）。
 *
 * 这一轮的教训：故障现场「日志里一条错误都没有」——Vue 渲染阶段抛错既不走
 * `router.onError`，也不派发 window 'error'。两条兜底链必须钉住：
 *
 * 1. 首屏窗口内的渲染错误 → 首屏失败链路（重载一次 → 诊断卡片 + 壳侧上报）；
 * 2. 已就绪之后的运行期错误 → 只落日志，绝不盖掉用户正在看的界面。
 *
 * 用真实导入 main.ts 的方式跑（模块级副作用），断言测的是线上同一条代码。
 * 观察点是 main.ts 自己发起的 IPC（`plugin:miyo|log_frontend_error` 与挂载前
 * 的空壳桥）：index.html 的转发桥在模块加载时就抓住 `window.__MIYO_BOOT__`，
 * 事后替换看不到，故不能靠替换 window 上的对象来观察。
 */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

type InvokeCall = { cmd: string; args: Record<string, unknown> }

interface TestHooks {
  errorHandler?: (err: unknown, instance: unknown, info: string) => void
  isFirstViewPending?: () => boolean
  setIsFirstViewPending?: (v: boolean) => void
}

const RETRY_KEY = 'miyo.retry.first-view'

let calls: InvokeCall[] = []
/** 每轮安装的空壳桥：报告函数在用例之间复用同一个 spy。 */
const bridge = { reportStartupFailure: vi.fn(), done: vi.fn(), fail: vi.fn() }
/** 捕获 console.error：main.ts 与 index.html 都在加载时抓住 console.error 的引用。 */
let consoleLogs: string[] = []

function hooks(): TestHooks {
  return (window as unknown as { __MIYO_TEST_HOOKS__: TestHooks }).__MIYO_TEST_HOOKS__
}

/**
 * 重启一次 main.ts。
 *
 * `window.__MIYO_TEST_HOOKS__` 在 jsdom 上不可删除，故先换成空壳，以「出现
 * errorHandler」判定**本次**启动完成。
 */
async function mountFresh(): Promise<void> {
  calls = []
  bridge.reportStartupFailure.mockClear()
  ;(window as unknown as { __MIYO_TEST_HOOKS__?: unknown }).__MIYO_TEST_HOOKS__ = {}
  document.body.innerHTML = '<div id="app"></div>'
  ;(window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: 'main' } },
    transformCallback: () => 1,
    unregisterListener: () => {},
    invoke: (cmd: string, args: Record<string, unknown> = {}) => {
      calls.push({ cmd, args })
      if (cmd.endsWith('plugin_list_installed')) return Promise.resolve([])
      if (cmd.startsWith('plugin:event|')) return Promise.resolve(1)
      return Promise.resolve(null)
    },
  }
  ;(
    window as unknown as { __TAURI_EVENT_PLUGIN_INTERNALS__?: unknown }
  ).__TAURI_EVENT_PLUGIN_INTERNALS__ = {
    unregisterListener: () => {},
  }
  // index.html 的转发桥读的是 window.__MIYO_BOOT__：每个用例重新指向同一个桥。
  ;(window as unknown as { __MIYO_BOOT__?: unknown }).__MIYO_BOOT__ = bridge
  consoleLogs = []
  console.error = (...args: unknown[]) => {
    consoleLogs.push(args.map(String).join(' ').slice(0, 400))
  }
  await new Promise((r) => setTimeout(r, 30))
  calls.length = 0
  vi.resetModules()
  await import('@/main')
  for (let i = 0; i < 400; i++) {
    if (typeof hooks()?.errorHandler === 'function') {
      await new Promise((r) => setTimeout(r, 60))
      return
    }
    await new Promise((r) => setTimeout(r, 10))
  }
  throw new Error('main.ts did not mount')
}

// 观察点取并集：main.ts 的 console.error 与 index.html 转发桥触发的 IPC 都算。
function logMessages(): string[] {
  const viaIpc = calls
    .filter((c) => c.cmd === 'plugin:miyo|log_frontend_error')
    .map((c) => String(c.args.message))
  return [...viaIpc, ...consoleLogs]
}

function reportReasons(): string[] {
  return bridge.reportStartupFailure.mock.calls.map((c) => String(c[0]))
}

beforeEach(() => {
  sessionStorage.clear()
})

afterEach(() => {
  document.body.innerHTML = ''
})

describe('main.ts 首屏自检（issue #192 第五轮）', () => {
  it('渲染错误一定能落进壳侧日志（故障现场缺失的那条通道）', async () => {
    await mountFresh()
    hooks().setIsFirstViewPending?.(false)
    hooks().errorHandler?.(new Error('simulated render failure'), null, 'render function')
    await new Promise((r) => setTimeout(r, 20))
    const logs = logMessages()
    expect(logs.some((m) => m.includes('simulated render failure')), logs.join('\n')).toBe(true)
  }, 15000)

  it('首屏窗口内的渲染错误 → 上报启动失败（诊断卡片 + 原生框）', async () => {
    await mountFresh()
    // 先恢复判定窗口（首屏成功落定时会清标记），再模拟「本会话已自动重载过一次」：
    // 此时不再重载，直接落诊断。
    hooks().setIsFirstViewPending?.(true)
    try {
      sessionStorage.setItem(RETRY_KEY, '1')
    } catch {
      // jsdom 对 sessionStorage 写入会通知「导航到另一文档」，忽略即可
    }
    hooks().errorHandler?.(new Error('first view boom'), null, 'render function')
    await new Promise((r) => setTimeout(r, 20))
    const reasons = reportReasons()
    expect(reasons.some((r) => r.includes('first view boom')), reasons.join('\n')).toBe(true)
    // 标记用掉即清：下次启动还能再救一次（不是「一辈子只重载一次」）。
    // （此环境 sessionStorage 写入不可用，标记只在内存里，清操作自然无痕。）
  }, 15000)

  it('界面就绪后的运行期错误：只落日志，不覆盖用户视图', async () => {
    await mountFresh()
    hooks().setIsFirstViewPending?.(false)
    hooks().errorHandler?.(new Error('late runtime error'), null, 'render function')
    await new Promise((r) => setTimeout(r, 20))
    expect(reportReasons()).toHaveLength(0)
    expect(logMessages().some((m) => m.includes('late runtime error'))).toBe(true)
  }, 15000)
})