import type { MessageKey } from '../i18n'
import type { ExecutorDetail, JobRecord, LogRecord } from '../types'

export type DiagnosisCategory =
  | 'executor_unavailable'
  | 'handler_not_found'
  | 'schedule_failed'
  | 'execution_timeout'
  | 'business_failed'
  | 'execution_killed'
  | 'admin_login_expired'
  | 'admin_request_error'
  | 'pending'
  | 'healthy'

export type DiagnosisSeverity = 'success' | 'warning' | 'danger'
export type DiagnosisConfidence = 'confirmed' | 'likely' | 'pending'

export interface DiagnosisEvidence {
  key: MessageKey
  params?: Record<string, string | number>
}

export interface DiagnosisInput {
  record: LogRecord
  job?: JobRecord | null
  executor?: ExecutorDetail | null
  logContent?: string
  adminError?: string | null
  adminSessionExpired?: boolean
  jobLoadError?: string | null
  executorLoadError?: string | null
  logLoadError?: string | null
}

export interface DiagnosisReport {
  category: DiagnosisCategory
  severity: DiagnosisSeverity
  confidence: DiagnosisConfidence
  titleKey: MessageKey
  summaryKey: MessageKey
  evidence: DiagnosisEvidence[]
  recommendations: MessageKey[]
  basic: {
    logId: number
    jobId: number
    jobGroup: number
    jobName: string
    executorName: string
    executorAddress: string
    executorHandler: string
    triggerTime: string
    handleTime: string
  }
  result: {
    triggerState: 'success' | 'failed'
    handleState: 'running' | 'success' | 'failed' | 'not_run'
    triggerCode: number
    handleCode: number
    triggerMsg: string
    handleMsg: string
    durationMs: number | null
  }
  error: {
    stack: string
    hasStack: boolean
    contextErrors: string[]
  }
  config: {
    scheduleType: string
    scheduleConf: string
    executorRouteStrategy: string
    executorBlockStrategy: string
    executorTimeout: number | null
    executorFailRetryCount: number | null
    childJobId: string
    executorAppname: string
    executorTitle: string
    registryNodes: string[]
  }
  facts: {
    triggerFailed: boolean
    executionFailed: boolean
    running: boolean
    success: boolean
    durationMs: number | null
    timeoutMs: number | null
  }
}

const AUTH_SIGNATURE = /(?:SESSION_EXPIRED|AUTH_FAILED|HTTP\s*401|status\s*[:=]?\s*401|登录(?:已)?(?:失效|过期)|未登录|session\s+expired|unauthorized|authentication\s+required)/i
const NO_EXECUTOR_SIGNATURE = /(?:执行器地址(?:为)?空|执行器(?:不存在|不可用|离线)|no\s+(?:available\s+)?executor|executor\s+(?:unavailable|not\s+found|empty|offline)|registry\s+(?:fail|empty)|注册(?:中心)?(?:失败|为空))/i
const HANDLER_SIGNATURE = /(?:job\s*handler[^\n]{0,80}(?:not\s*found|not\s*exist)|handler[^\n]{0,80}(?:not\s*found|不存在)|No\s+such\s+handler)/i
const TIMEOUT_SIGNATURE = /(?:TimeoutException|timed\s*out|timeout|执行超时|超时)/i
const KILL_SIGNATURE = /(?:job\s*(?:was\s*)?killed|killed\s+by|terminated\s+by|执行(?:已|被)?终止|已被终止|手动终止|kill\s+job)/i
const EXCEPTION_SIGNATURE = /(?:Exception|Error|Caused\s+by|Traceback|at\s+[\w.$]+\(|错误|异常)/i
const STACK_START = /(?:Exception|Error|Caused\s+by|Traceback|^\s*at\s|fatal|stack)/i

const CATEGORY_KEYS: Record<
  DiagnosisCategory,
  {
    titleKey: MessageKey
    summaryKey: MessageKey
    recommendations: MessageKey[]
    severity: DiagnosisSeverity
    confidence: DiagnosisConfidence
  }
> = {
  executor_unavailable: {
    titleKey: 'diagnosis.category.executorUnavailable',
    summaryKey: 'diagnosis.summary.executorUnavailable',
    recommendations: [
      'diagnosis.recommendation.executorUnavailable',
      'diagnosis.recommendation.checkExecutorRegistry',
      'diagnosis.recommendation.checkJobGroup',
    ],
    severity: 'danger',
    confidence: 'likely',
  },
  handler_not_found: {
    titleKey: 'diagnosis.category.handlerNotFound',
    summaryKey: 'diagnosis.summary.handlerNotFound',
    recommendations: [
      'diagnosis.recommendation.handlerNotFound',
      'diagnosis.recommendation.checkGlueAndHandler',
    ],
    severity: 'danger',
    confidence: 'likely',
  },
  schedule_failed: {
    titleKey: 'diagnosis.category.scheduleFailed',
    summaryKey: 'diagnosis.summary.scheduleFailed',
    recommendations: [
      'diagnosis.recommendation.scheduleFailed',
      'diagnosis.recommendation.checkAdminSession',
      'diagnosis.recommendation.checkExecutorRegistry',
    ],
    severity: 'danger',
    confidence: 'confirmed',
  },
  execution_timeout: {
    titleKey: 'diagnosis.category.executionTimeout',
    summaryKey: 'diagnosis.summary.executionTimeout',
    recommendations: [
      'diagnosis.recommendation.executionTimeout',
      'diagnosis.recommendation.checkTimeoutConfig',
      'diagnosis.recommendation.inspectLogStack',
    ],
    severity: 'danger',
    confidence: 'likely',
  },
  business_failed: {
    titleKey: 'diagnosis.category.businessFailed',
    summaryKey: 'diagnosis.summary.businessFailed',
    recommendations: [
      'diagnosis.recommendation.businessFailed',
      'diagnosis.recommendation.inspectLogStack',
      'diagnosis.recommendation.checkRetryPolicy',
    ],
    severity: 'danger',
    confidence: 'likely',
  },
  execution_killed: {
    titleKey: 'diagnosis.category.executionKilled',
    summaryKey: 'diagnosis.summary.executionKilled',
    recommendations: [
      'diagnosis.recommendation.executionKilled',
      'diagnosis.recommendation.checkRetryPolicy',
    ],
    severity: 'danger',
    confidence: 'likely',
  },
  admin_login_expired: {
    titleKey: 'diagnosis.category.adminLoginExpired',
    summaryKey: 'diagnosis.summary.adminLoginExpired',
    recommendations: [
      'diagnosis.recommendation.adminLoginExpired',
      'diagnosis.recommendation.adminRequestCheck',
    ],
    severity: 'danger',
    confidence: 'confirmed',
  },
  admin_request_error: {
    titleKey: 'diagnosis.category.adminRequestError',
    summaryKey: 'diagnosis.summary.adminRequestError',
    recommendations: [
      'diagnosis.recommendation.adminRequestError',
      'diagnosis.recommendation.adminRequestCheck',
    ],
    severity: 'danger',
    confidence: 'likely',
  },
  pending: {
    titleKey: 'diagnosis.category.pending',
    summaryKey: 'diagnosis.summary.pending',
    recommendations: [
      'diagnosis.recommendation.pending',
      'diagnosis.recommendation.inspectLogStack',
    ],
    severity: 'warning',
    confidence: 'pending',
  },
  healthy: {
    titleKey: 'diagnosis.category.healthy',
    summaryKey: 'diagnosis.summary.healthy',
    recommendations: ['diagnosis.recommendation.healthy'],
    severity: 'success',
    confidence: 'confirmed',
  },
}

export function parseDiagnosisTime(value: unknown): number | null {
  if (typeof value === 'number' && Number.isFinite(value)) return value
  if (typeof value !== 'string' || !value.trim()) return null
  if (/^\d{10,}$/.test(value.trim())) return Number(value)
  const parsed = Date.parse(value.trim().replace(' ', 'T'))
  return Number.isFinite(parsed) ? parsed : null
}

export function diagnosisDurationMs(record: Pick<LogRecord, 'trigger_time' | 'handle_time'>): number | null {
  const start = parseDiagnosisTime(record.trigger_time)
  const end = parseDiagnosisTime(record.handle_time)
  if (start === null || end === null || end < start) return null
  return end - start
}

export function extractErrorStack(text: string): string {
  if (!text) return ''
  const lines = text.split(/\r?\n/)
  const start = lines.findIndex((line) => STACK_START.test(line))
  const slice = start >= 0 ? lines.slice(start) : lines
  const joined = slice.join('\n').trim()
  return joined.length > 8000 ? `${joined.slice(0, 8000)}…` : joined
}

export function isAuthErrorText(text: string): boolean {
  return AUTH_SIGNATURE.test(text)
}

export function classifyAdminLoadError(error: string): DiagnosisCategory {
  return isAuthErrorText(error) ? 'admin_login_expired' : 'admin_request_error'
}


function truncateForEvidence(text: string, max = 300): string {
  return text.length > max ? `${text.slice(0, max)}…` : text
}

export function buildDiagnosisReport(input: DiagnosisInput): DiagnosisReport {
  const { record, job, executor } = input
  const logContent = input.logContent ?? ''
  const triggerMsg = record.trigger_msg || ''
  const handleMsg = record.handle_msg || ''
  const combinedMessage = [triggerMsg, handleMsg].filter(Boolean).join('\n')
  const fullText = [combinedMessage, logContent].filter(Boolean).join('\n')
  const durationMs = diagnosisDurationMs(record)
  const timeoutMs =
    job && typeof job.executorTimeout === 'number' && job.executorTimeout > 0
      ? job.executorTimeout * 1000
      : null
  const triggerFailed = record.trigger_code !== 200
  const executionFailed = record.handle_code !== 0 && record.handle_code !== 200
  const running = record.handle_code === 0
  const success = record.trigger_code === 200 && record.handle_code === 200

  let category: DiagnosisCategory = 'pending'
  let confidence: DiagnosisConfidence = 'pending'
  const evidence: DiagnosisEvidence[] = []

  const adminError = input.adminError?.trim() ?? ''
  if (input.adminSessionExpired || (adminError && isAuthErrorText(adminError))) {
    category = 'admin_login_expired'
    confidence = 'confirmed'
    evidence.push({
      key: 'diagnosis.evidence.adminSession',
      params: { message: truncateForEvidence(adminError || 'session expired') },
    })
  } else if (adminError) {
    category = 'admin_request_error'
    confidence = 'likely'
    evidence.push({
      key: 'diagnosis.evidence.adminRequest',
      params: { message: truncateForEvidence(adminError) },
    })
  } else if (triggerFailed && AUTH_SIGNATURE.test(triggerMsg)) {
    category = 'admin_login_expired'
    confidence = 'likely'
    evidence.push({
      key: 'diagnosis.evidence.authMessage',
      params: { message: truncateForEvidence(triggerMsg) },
    })
  } else if (triggerFailed && NO_EXECUTOR_SIGNATURE.test(triggerMsg)) {
    category = 'executor_unavailable'
    confidence = 'likely'
    evidence.push({
      key: 'diagnosis.evidence.executorMessage',
      params: { message: truncateForEvidence(triggerMsg) },
    })
  } else if (triggerFailed && executor && executor.registry_nodes.length === 0) {
    category = 'executor_unavailable'
    confidence = 'confirmed'
    evidence.push({
      key: 'diagnosis.evidence.executorNoNodes',
      params: { appname: executor.appname || '—' },
    })
  } else if ((triggerFailed || executionFailed) && HANDLER_SIGNATURE.test(fullText)) {
    category = 'handler_not_found'
    confidence = 'likely'
    evidence.push({
      key: 'diagnosis.evidence.handlerMessage',
      params: { message: truncateForEvidence(combinedMessage || extractErrorStack(logContent)) },
    })
  } else if (
    executionFailed &&
    timeoutMs !== null &&
    durationMs !== null &&
    durationMs >= timeoutMs
  ) {
    category = 'execution_timeout'
    confidence = 'confirmed'
    evidence.push({
      key: 'diagnosis.evidence.durationExceeded',
      params: { duration: durationMs, timeout: timeoutMs },
    })
  } else if ((triggerFailed || executionFailed) && TIMEOUT_SIGNATURE.test(fullText)) {
    category = 'execution_timeout'
    confidence = 'likely'
    evidence.push({
      key: 'diagnosis.evidence.timeoutMessage',
      params: { message: truncateForEvidence(combinedMessage || extractErrorStack(logContent)) },
    })
  } else if (executionFailed && KILL_SIGNATURE.test(fullText)) {
    category = 'execution_killed'
    confidence = 'likely'
    evidence.push({
      key: 'diagnosis.evidence.killMessage',
      params: { message: truncateForEvidence(combinedMessage || extractErrorStack(logContent)) },
    })
  } else if (triggerFailed) {
    category = 'schedule_failed'
    confidence = 'confirmed'
  } else if (executionFailed) {
    if (EXCEPTION_SIGNATURE.test(fullText) || handleMsg.trim()) {
      category = 'business_failed'
      confidence = 'likely'
      evidence.push({
        key: 'diagnosis.evidence.businessMessage',
        params: { message: truncateForEvidence(handleMsg || extractErrorStack(logContent)) },
      })
      if (logContent) {
        evidence.push({ key: 'diagnosis.evidence.businessStack' })
      }
    } else {
      category = 'pending'
      confidence = 'pending'
    }
  } else if (success) {
    category = 'healthy'
    confidence = 'confirmed'
  } else if (running) {
    category = 'pending'
    confidence = 'pending'
    evidence.push({ key: 'diagnosis.evidence.running' })
  }

  if (triggerFailed) {
    evidence.push({
      key: 'diagnosis.evidence.triggerFailed',
      params: { code: record.trigger_code, message: truncateForEvidence(triggerMsg || '—') },
    })
  }
  if (executionFailed) {
    evidence.push({
      key: 'diagnosis.evidence.handleFailed',
      params: { code: record.handle_code, message: truncateForEvidence(handleMsg || '—') },
    })
  }
  if (success) {
    evidence.push({ key: 'diagnosis.evidence.success' })
  }
  if (category === 'pending' && evidence.length === 0) {
    evidence.push({ key: 'diagnosis.evidence.pending' })
  }

  const contextErrors = [input.jobLoadError, input.executorLoadError, input.logLoadError].filter(
    (item): item is string => typeof item === 'string' && item.trim().length > 0,
  )

  const titleKeys = CATEGORY_KEYS[category]
  const executorName = executor
    ? executor.title || executor.name || executor.appname || `#${executor.id}`
    : ''
  const jobName = job?.name || job?.jobDesc || record.job_name || ''
  const stack = extractErrorStack(logContent)

  return {
    category,
    severity: titleKeys.severity,
    confidence,
    titleKey: titleKeys.titleKey,
    summaryKey: titleKeys.summaryKey,
    evidence,
    recommendations: titleKeys.recommendations,
    basic: {
      logId: record.id,
      jobId: record.job_id,
      jobGroup: record.job_group,
      jobName,
      executorName,
      executorAddress: record.executor_address || '',
      executorHandler: record.executor_handler || '',
      triggerTime: record.trigger_time || '',
      handleTime: record.handle_time || '',
    },
    result: {
      triggerState: triggerFailed ? 'failed' : 'success',
      handleState: success
        ? 'success'
        : executionFailed
          ? 'failed'
          : running
            ? 'running'
            : 'not_run',
      triggerCode: record.trigger_code,
      handleCode: record.handle_code,
      triggerMsg,
      handleMsg,
      durationMs,
    },
    error: {
      stack,
      hasStack: stack.length > 0,
      contextErrors,
    },
    config: {
      scheduleType: job?.scheduleType || '',
      scheduleConf: job?.scheduleConf || '',
      executorRouteStrategy: job?.executorRouteStrategy || '',
      executorBlockStrategy: job?.executorBlockStrategy || '',
      executorTimeout: typeof job?.executorTimeout === 'number' ? job.executorTimeout : null,
      executorFailRetryCount:
        typeof job?.executorFailRetryCount === 'number' ? job.executorFailRetryCount : null,
      childJobId: job?.childJobId || '',
      executorAppname: executor?.appname || '',
      executorTitle: executor?.title || executor?.name || '',
      registryNodes: executor?.registry_nodes ?? [],
    },
    facts: {
      triggerFailed,
      executionFailed,
      running,
      success,
      durationMs,
      timeoutMs,
    },
  }
}
