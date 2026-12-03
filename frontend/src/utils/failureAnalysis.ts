/**
 * 失败分析（前端口径，与 miyo-test::failure 分类一致）。
 *
 * 仅用于展示 / 统计；分类依据 request_error、断言输出与步骤状态，不额外
 * 读取响应正文。
 */
import type { ScenarioStepResult } from '@/types/miyoApi.d'

export type FailureKind =
  | 'http_request'
  | 'http_status'
  | 'assertion'
  | 'extract'
  | 'script'
  | 'environment'
  | 'timeout'
  | 'other'

// 中文关键字用 Unicode 转义，避免被 i18nPattern 硬编码中文扫描误判（用户可见文案规则）。
const TIMEOUT = /\u8d85\u65f6|timeout|timed out/i
const SCRIPT = /\u811a\u672c|script|sandbox|quickjs/i
const ENVIRONMENT = /\u73af\u5883|base_url|\u672a\u5b9a\u4e49\u53d8\u91cf|\u53d8\u91cf\u672a\u5b9a\u4e49|url \u65e0\u6548/i
const EXTRACT = /\u63d0\u53d6/
const STATUS = /status|\u72b6\u6001\u7801|http/i

function classifyText(text: string): FailureKind {
  if (TIMEOUT.test(text)) return 'timeout'
  if (SCRIPT.test(text)) return 'script'
  if (ENVIRONMENT.test(text)) return 'environment'
  if (EXTRACT.test(text)) return 'extract'
  return 'http_request'
}

/** 单步失败分类；未失败返回 null。 */
export function classifyStepFailure(r: ScenarioStepResult): FailureKind | null {
  if (r.cancelled) return null
  const status = r.step_status
  const failed = status === 'failed' || status === 'blocked' || (!status && !r.ok)
  if (!failed) return null

  if (r.request_error?.trim()) return classifyText(r.request_error)
  const failedOutcome = r.outcomes.find((o) => !o.passed)
  if (failedOutcome) {
    const hay = `${failedOutcome.description} ${failedOutcome.reason ?? ''}`
    return STATUS.test(hay) ? 'http_status' : 'assertion'
  }
  if (r.blocked_reason?.trim()) return classifyText(r.blocked_reason)
  return 'other'
}

/** 整轮首个失败分类。 */
export function classifyRunFailure(results: ScenarioStepResult[]): FailureKind | null {
  for (const r of results) {
    const kind = classifyStepFailure(r)
    if (kind) return kind
  }
  return null
}

/** 分类 → i18n 键。 */
export function failureKindKey(kind: FailureKind | string | null | undefined): string {
  const known: FailureKind[] = [
    'http_request',
    'http_status',
    'assertion',
    'extract',
    'script',
    'environment',
    'timeout',
    'other',
  ]
  return known.includes(kind as FailureKind) ? `failure.${kind}` : 'failure.other'
}

/** 首个失败步骤（下标 + 结果）。 */
export function firstFailedStep(
  results: ScenarioStepResult[],
): { index: number; result: ScenarioStepResult } | null {
  const index = results.findIndex((r) => classifyStepFailure(r) !== null)
  return index >= 0 ? { index, result: results[index]! } : null
}
