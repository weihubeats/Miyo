/**
 * 调用结果展示纯函数（任务六）：状态分类 / 堆栈业务优先 / 类型化结果 /
 * 大 JSON 安全预览 / 耗时格式化。与 Vue / store 解耦，供面板与历史共用。
 *
 * 状态口径（7 类）：成功、业务异常、超时、失败、已取消、连接断开、参数错误。
 * - 业务异常由「failed + exception」推断（Agent 抛出的业务 Throwable）；
 * - 参数错误来自 IPC 的 BAD_ARGUMENTS 类错误（调用未进入目标方法）；
 * - 连接断开来自链路错误；这两类没有结构化 response，靠错误文本归类。
 */
import type { JavaInvocationRecord, JavaInvokeResponse } from '@/types/miyoApi.d'

export type InvocationCategory =
  | 'idle'
  | 'running'
  | 'success'
  | 'business_exception'
  | 'timeout'
  | 'failed'
  | 'cancelled'
  | 'disconnected'
  | 'param_error'

export type InvocationTone = 'ok' | 'fail' | 'warn' | 'cancel' | 'run' | 'info'

export interface InvocationStatusView {
  category: InvocationCategory
  labelKey: string
  tone: InvocationTone
  detailKey: string
}

const STATUS_VIEWS: Record<InvocationCategory, InvocationStatusView> = {
  idle: {
    category: 'idle',
    labelKey: 'java.statusIdle',
    tone: 'info',
    detailKey: 'java6.detailIdle',
  },
  running: {
    category: 'running',
    labelKey: 'java.running',
    tone: 'run',
    detailKey: 'java6.detailRunning',
  },
  success: {
    category: 'success',
    labelKey: 'java.statusSuccess',
    tone: 'ok',
    detailKey: 'java6.detailSuccess',
  },
  business_exception: {
    category: 'business_exception',
    labelKey: 'java6.statusBusinessException',
    tone: 'warn',
    detailKey: 'java6.detailBusinessException',
  },
  timeout: {
    category: 'timeout',
    labelKey: 'java.statusTimeout',
    tone: 'warn',
    detailKey: 'java6.detailTimeout',
  },
  failed: {
    category: 'failed',
    labelKey: 'java.statusFailed',
    tone: 'fail',
    detailKey: 'java6.detailFailed',
  },
  cancelled: {
    category: 'cancelled',
    labelKey: 'java.statusCancelled',
    tone: 'cancel',
    detailKey: 'java6.detailCancelled',
  },
  disconnected: {
    category: 'disconnected',
    labelKey: 'java.statusDisconnected',
    tone: 'fail',
    detailKey: 'java6.detailDisconnected',
  },
  param_error: {
    category: 'param_error',
    labelKey: 'java6.statusParamError',
    tone: 'warn',
    detailKey: 'java6.detailParamError',
  },
}

export function statusView(category: InvocationCategory): InvocationStatusView {
  return STATUS_VIEWS[category] ?? STATUS_VIEWS.failed
}

/** 参数类错误：Agent 的 ERR_BAD_ARGUMENTS / 前端 JSON 预检（调用未进入目标方法）。 */
export function isArgumentError(message: string | null | undefined): boolean {
  if (!message) return false
  return /参数|argument|JSON|转换失败|个数不匹配|bad_arguments|BAD_ARGUMENTS|not an array|无效|格式不正确/i.test(
    message,
  )
}

/** 连接类错误：IPC 通道断开 / 目标 JVM 失联。 */
export function isDisconnectError(message: string | null | undefined): boolean {
  if (!message) return false
  return /断开|失联|disconnect|socket|closed|连接失败|connection|no such process|进程不存在/i.test(
    message,
  )
}

export interface ClassifyInput {
  status?: string | null
  hasException?: boolean
  error?: string | null
  invoking?: boolean
  /** 无 status 但有响应（极端场景）时按失败处理，不伪装成功。 */
  hasResponse?: boolean
}

/** 统一状态归类：响应 + 调用错误 → 七类状态。 */
export function classifyInvocation(input: ClassifyInput): InvocationCategory {
  if (input.invoking) return 'running'
  if (input.error) {
    if (isArgumentError(input.error)) return 'param_error'
    if (isDisconnectError(input.error)) return 'disconnected'
    return 'failed'
  }
  if (!input.status) return 'idle'
  switch (input.status) {
    case 'success':
      return 'success'
    case 'business_exception':
    case 'param_error':
      return input.status
    case 'timeout':
      return 'timeout'
    case 'cancelled':
      return 'cancelled'
    case 'runtime_disconnected':
    case 'disconnected':
      return 'disconnected'
    case 'failed':
      return input.hasException ? 'business_exception' : 'failed'
    default:
      return 'failed'
  }
}

export function classifyResponse(
  response: Pick<JavaInvokeResponse, 'status' | 'exception'> | null | undefined,
  error?: string | null,
  invoking?: boolean,
): InvocationCategory {
  return classifyInvocation({
    status: response?.status,
    hasException: !!response?.exception,
    error,
    invoking,
    hasResponse: !!response,
  })
}

export function classifyRecord(
  record: Pick<JavaInvocationRecord, 'status' | 'exception'>,
): InvocationCategory {
  return classifyInvocation({
    status: record.status,
    hasException: !!record.exception,
  })
}

// ---------- 异常堆栈：业务代码优先 ----------

export interface StackGroups {
  /** 业务代码（或未知业务包）：最值得先看。 */
  business: string[]
  /** 第三方框架。 */
  framework: string[]
  /** JDK / 反射 / 代理等运行时帧。 */
  runtime: string[]
}

const FRAMEWORK_PATTERN =
  /^(org\.springframework|org\.apache|org\.hibernate|org\.mybatis|org\.redisson|io\.netty|com\.fasterxml|jakarta\.|reactor\.)/
const RUNTIME_PATTERN =
  /^(java\.|javax\.|sun\.|com\.sun\.|jdk\.|javafx\.|org\.junit|org\.gradle\.|kotlin\.)/

function frameClass(frame: string): string {
  const head = frame.split('(')[0] ?? ''
  const trimmed = head.trim().replace(/^at\s+/, '')
  const space = trimmed.lastIndexOf(' ')
  return space >= 0 ? trimmed.slice(space + 1) : trimmed
}

/**
 * 堆栈分组：业务帧优先展示；框架 / JDK 帧折叠到「完整堆栈」。
 * projectPackages 命中时优先认定为业务代码（多模块项目的类名更可靠）。
 */
export function prioritizeStack(trace: string[], projectPackages: string[] = []): StackGroups {
  const groups: StackGroups = { business: [], framework: [], runtime: [] }
  for (const frame of trace) {
    const cls = frameClass(frame)
    if (projectPackages.some((p) => p && cls.startsWith(p))) {
      groups.business.push(frame)
    } else if (RUNTIME_PATTERN.test(cls)) {
      groups.runtime.push(frame)
    } else if (FRAMEWORK_PATTERN.test(cls)) {
      groups.framework.push(frame)
    } else {
      groups.business.push(frame)
    }
  }
  return groups
}

export function fullStack(groups: StackGroups): string[] {
  return [...groups.business, ...groups.framework, ...groups.runtime]
}

// ---------- 按类型展示结果 ----------

export type ResultKind = 'void' | 'null' | 'string' | 'number' | 'boolean' | 'array' | 'object'

/** 返回值展示类型：标量 / 字符串走纯文本，数组 / 对象走 JSON 树。 */
export function resultKind(value: unknown, isVoid?: boolean): ResultKind {
  if (isVoid === true) return 'void'
  if (value == null) return 'null'
  if (Array.isArray(value)) return 'array'
  switch (typeof value) {
    case 'string':
      return 'string'
    case 'number':
      return 'number'
    case 'boolean':
      return 'boolean'
    default:
      return 'object'
  }
}

/** 结果值 → 展示文本（对象 / 数组格式化 JSON；原始字符串不加引号）。 */
export function resultText(value: unknown): string {
  if (value == null) return ''
  if (typeof value === 'string') return value
  try {
    return JSON.stringify(value, null, 2)
  } catch {
    return String(value)
  }
}

// ---------- 大 JSON 安全预览 ----------

export interface TextPreview {
  text: string
  truncated: boolean
  totalChars: number
  totalLines: number
}

/** 截断预览：超阈值时不渲染完整 JSON 树，避免大结果卡住 UI。 */
export function previewText(value: unknown, maxChars = 12_000, maxLines = 300): TextPreview {
  const text = resultText(value)
  const totalChars = text.length
  const lines = text.split('\n')
  const totalLines = lines.length
  const byLines = lines.slice(0, maxLines).join('\n')
  const clipped = byLines.length > maxChars ? byLines.slice(0, maxChars) : byLines
  return {
    text: totalChars > maxChars || totalLines > maxLines ? clipped : text,
    truncated: totalChars > maxChars || totalLines > maxLines,
    totalChars,
    totalLines,
  }
}

export function isLargeValue(value: unknown, maxChars = 12_000): boolean {
  return resultText(value).length > maxChars
}

// ---------- 耗时 ----------

export function formatDuration(ms: number | null | undefined): string {
  if (ms == null || !Number.isFinite(ms)) return '—'
  if (ms < 1) return `${ms.toFixed(2)} ms`
  if (ms < 1000) return `${Math.round(ms * 10) / 10} ms`
  return `${(ms / 1000).toFixed(2)} s`
}

/** 准备阶段 / 方法调用 / 其它开销（总耗时 - 分段，避免负数）。 */
export function timingBreakdown(response: {
  duration_ms?: number | null
  prepare_ms?: number | null
  invoke_ms?: number | null
}): Array<{ key: 'prepare' | 'invoke' | 'other'; ms: number }> {
  const total = response.duration_ms ?? 0
  const prepare = Math.max(0, response.prepare_ms ?? 0)
  const invoke = Math.max(0, response.invoke_ms ?? 0)
  const other = Math.max(0, total - prepare - invoke)
  return [
    { key: 'prepare', ms: prepare },
    { key: 'invoke', ms: invoke },
    { key: 'other', ms: other },
  ]
}
