/**
 * 宿主 RPC 客户端（Miyo 插件 SDK 的 postMessage 协议 v1）。
 *
 * 插件 iframe 运行在 opaque origin，唯一宿主通道是 window.parent.postMessage。
 * 这里只实现最小请求/响应处理；不发送未知方法，也不绕过宿主权限门禁。
 */
interface RpcResponse {
  v: number
  type: 'res'
  id: string
  ok: boolean
  result?: unknown
  error?: { code?: string; message?: string; details?: unknown }
}

interface RpcEvent {
  v: number
  type: 'evt'
  event: string
  payload?: unknown
}

interface PendingCall {
  resolve: (value: unknown) => void
  reject: (reason: Error) => void
  timer: number
  cleanup: () => void
}

type HostEventHandler = (payload: unknown) => void
type HostThemeStyle = 'studio' | 'minimal' | 'soft'
type HostThemeHandler = (mode: 'dark' | 'light', style?: HostThemeStyle) => void
let hostThemeHandler: HostThemeHandler | null = null

/** 注册宿主深浅基调同步回调（iframe 是 opaque origin，无法自行读取宿主主题）。 */
export function onHostTheme(handler: HostThemeHandler): void {
  hostThemeHandler = handler
}

// 与宿主 Supervisor 的 30s 请求窗口对齐：connect / connection_test 最长可配置 20s，
// 宿主调用超时需留出余量，避免前端先于 Sidecar 返回而误报超时。
const REQUEST_TIMEOUT_MS = 35_000
const pending = new Map<string, PendingCall>()
const eventHandlers = new Map<string, Set<HostEventHandler>>()
let seq = 0

export class HostRpcError extends Error {
  readonly code: string
  readonly details?: unknown

  constructor(code: string, message: string, details?: unknown) {
    super(message)
    this.name = 'HostRpcError'
    this.code = code
    this.details = details
  }
}

window.addEventListener('message', (event) => {
  if (event.source !== window.parent) return
  const frame = event.data as RpcResponse | RpcEvent | null
  if (!frame || frame.v !== 1) return
  if (frame.type === 'evt') {
    if (frame.event === 'host.theme') {
      const payload = frame.payload as { mode?: unknown; style?: unknown } | null
      const mode = payload?.mode
      const style = payload?.style
      if (mode === 'dark' || mode === 'light') {
        hostThemeHandler?.(
          mode,
          style === 'studio' || style === 'minimal' || style === 'soft' ? style : undefined,
        )
      }
    }
    const handlers = eventHandlers.get(frame.event)
    if (!handlers) return
    for (const handler of handlers) {
      try {
        handler(frame.payload)
      } catch (err) {
        console.error(`[kafka-plugin] host event handler failed (${frame.event}):`, err)
      }
    }
    return
  }
  if (frame.type !== 'res') return
  const call = pending.get(frame.id)
  if (!call) return
  pending.delete(frame.id)
  window.clearTimeout(call.timer)
  call.cleanup()
  if (frame.ok) {
    call.resolve(frame.result)
    return
  }
  call.reject(
    new HostRpcError(
      frame.error?.code ?? 'HOST_ERROR',
      frame.error?.message ?? '宿主调用失败',
      frame.error?.details,
    ),
  )
})

export interface HostCallOptions {
  /** 组件卸载 / 切换连接时取消等待；宿主丢弃过期响应。 */
  signal?: AbortSignal
}

/** 调用宿主 SDK 方法；仅使用 manifest 权限允许的方法。 */
export function callHost<T>(
  method: string,
  params?: Record<string, unknown>,
  options: HostCallOptions = {},
): Promise<T> {
  if (window.parent === window) {
    return Promise.reject(new HostRpcError('NO_HOST', '当前页面不在 Miyo 插件宿主中'))
  }
  if (options.signal?.aborted) {
    return Promise.reject(new HostRpcError('CANCELLED', `已取消调用：${method}`))
  }
  return new Promise<T>((resolve, reject) => {
    const id = `kafka-${++seq}`
    const signal = options.signal
    const cleanup = () => {
      if (signal) signal.removeEventListener('abort', onAbort)
    }
    const onAbort = () => {
      const call = pending.get(id)
      if (!call) return
      pending.delete(id)
      window.clearTimeout(call.timer)
      call.cleanup()
      // 取消帧：宿主登记取消标记并丢弃真实结果；本地立即结束等待。
      window.parent.postMessage({ v: 1, type: 'cancel', id }, '*')
      reject(new HostRpcError('CANCELLED', `已取消调用：${method}`))
    }
    const timer = window.setTimeout(() => {
      if (!pending.has(id)) return
      pending.delete(id)
      cleanup()
      reject(new HostRpcError('TIMEOUT', `宿主调用超时：${method}`))
    }, REQUEST_TIMEOUT_MS)
    pending.set(id, {
      resolve: (value) => resolve(value as T),
      reject,
      timer,
      cleanup,
    })
    if (signal) signal.addEventListener('abort', onAbort, { once: true })
    window.parent.postMessage({ v: 1, type: 'req', id, method, params }, '*')
  })
}

/**
 * 订阅宿主事件；返回取消本地监听的函数。
 *
 * 宿主侧 `events.subscribe` 本身不可取消，桥随 iframe/会话销毁回收；
 * 这里只解绑当前页面回调，避免重复挂载重复处理。
 */
export async function subscribeHostEvent(
  event: string,
  handler: HostEventHandler,
): Promise<() => void> {
  let set = eventHandlers.get(event)
  if (!set) {
    set = new Set()
    eventHandlers.set(event, set)
  }
  set.add(handler)
  try {
    await callHost('events.subscribe', { event })
  } catch (err) {
    set.delete(handler)
    throw err
  }
  return () => {
    eventHandlers.get(event)?.delete(handler)
  }
}
