import type { MessageKey } from '../i18n'
import type { DashboardLogRecord, JobRecord, LogRecord } from '../types'

export function jobName(job: Pick<JobRecord, 'name' | 'jobDesc'> | null | undefined): string {
  if (!job) return ''
  return job.name || job.jobDesc || ''
}

export function logJobName(record: Pick<LogRecord, 'job_name' | 'job_id'>): string {
  return record.job_name || ''
}

export function logStatusKey(record: Pick<LogRecord, 'handle_code' | 'trigger_code'>): {
  key: 'success' | 'failed' | 'running'
  i18n: MessageKey
} {
  if (record.handle_code === 0) return { key: 'running', i18n: 'dashboard.recent.running' }
  if (record.handle_code === 200) return { key: 'success', i18n: 'dashboard.recent.success' }
  return { key: 'failed', i18n: 'dashboard.recent.failed' }
}

export function dashboardRecordStatusText(
  record: Pick<DashboardLogRecord, 'handle_code'>,
  t: (key: MessageKey) => string,
): string {
  if (record.handle_code === 0) return t('dashboard.recent.running')
  if (record.handle_code === 200) return t('dashboard.recent.success')
  return t('dashboard.recent.failed')
}

export function statusClass(handleCode: number): string {
  if (handleCode === 0) return 'status status--running'
  if (handleCode === 200) return 'status status--success'
  return 'status status--failed'
}

export function formatDateTime(value: unknown): string {
  if (typeof value === 'string') {
    if (/^\d{10,}$/.test(value.trim())) {
      try {
        return new Date(Number(value)).toLocaleString()
      } catch {
        return value
      }
    }
    return value || '—'
  }
  if (typeof value === 'number' && Number.isFinite(value)) {
    try {
      return new Date(value).toLocaleString()
    } catch {
      return String(value)
    }
  }
  return '—'
}

export function formatNumber(value: number | null | undefined): string {
  if (value === null || value === undefined || !Number.isFinite(value)) return '—'
  return value.toLocaleString()
}

function pick(raw: Record<string, unknown>, ...keys: string[]): unknown {
  for (const key of keys) {
    if (raw[key] !== undefined && raw[key] !== null) return raw[key]
  }
  return undefined
}

function asNumber(value: unknown): number {
  if (typeof value === 'number' && Number.isFinite(value)) return value
  if (typeof value === 'string' && value.trim() !== '') {
    const parsed = Number(value)
    if (Number.isFinite(parsed)) return parsed
  }
  return 0
}

function asText(value: unknown): string {
  return typeof value === 'string' ? value : value === undefined || value === null ? '' : String(value)
}

/** 将 `log.list` 的原始字段（camelCase）归一化为展示用记录。 */
export function rawLogToRecord(raw: Record<string, unknown>): LogRecord {
  return {
    id: asNumber(raw.id),
    job_group: asNumber(pick(raw, 'job_group', 'jobGroup')),
    job_id: asNumber(pick(raw, 'job_id', 'jobId')),
    job_name: asText(pick(raw, 'job_name')) || undefined,
    trigger_time: asText(pick(raw, 'trigger_time', 'triggerTime')) || undefined,
    trigger_code: asNumber(pick(raw, 'trigger_code', 'triggerCode')),
    trigger_msg: asText(pick(raw, 'trigger_msg', 'triggerMsg')),
    handle_time: asText(pick(raw, 'handle_time', 'handleTime')) || undefined,
    handle_code: asNumber(pick(raw, 'handle_code', 'handleCode')),
    handle_msg: asText(pick(raw, 'handle_msg', 'handleMsg')),
    executor_address: asText(pick(raw, 'executor_address', 'executorAddress')),
    executor_handler: asText(pick(raw, 'executor_handler', 'executorHandler')),
    executor_param: asText(pick(raw, 'executor_param', 'executorParam')),
    executor_sharding_param: asText(pick(raw, 'executor_sharding_param', 'executorShardingParam')),
    executor_fail_retry_count: asNumber(pick(raw, 'executor_fail_retry_count', 'executorFailRetryCount')),
    alarm_status: asNumber(pick(raw, 'alarm_status', 'alarmStatus')),
  }
}
