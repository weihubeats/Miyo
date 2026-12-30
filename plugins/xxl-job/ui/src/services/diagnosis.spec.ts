import { describe, expect, it } from 'vitest'
import { buildDiagnosisReport, classifyAdminLoadError, extractErrorStack } from './diagnosis'
import type { ExecutorDetail, JobRecord, LogRecord } from '../types'

function log(overrides: Partial<LogRecord> = {}): LogRecord {
  return {
    id: 9001,
    job_group: 1,
    job_id: 101,
    job_name: '订单同步任务',
    trigger_time: '2026-12-30 10:00:00',
    trigger_code: 200,
    trigger_msg: 'trigger success',
    handle_time: '2026-12-30 10:00:03',
    handle_code: 200,
    handle_msg: 'handle success',
    executor_address: 'http://10.0.0.21:9999/',
    executor_handler: 'orderSyncHandler',
    ...overrides,
  }
}

function job(overrides: Partial<JobRecord> = {}): JobRecord {
  return {
    id: 101,
    name: '订单同步任务',
    jobGroup: 1,
    scheduleType: 'CRON',
    scheduleConf: '0 0 2 * * ?',
    executorRouteStrategy: 'FIRST',
    executorBlockStrategy: 'SERIAL_EXECUTION',
    executorHandler: 'orderSyncHandler',
    executorTimeout: 30,
    executorFailRetryCount: 1,
    childJobId: '',
    ...overrides,
  }
}

function executor(overrides: Partial<ExecutorDetail> = {}): ExecutorDetail {
  return {
    id: 1,
    appname: 'order-executor',
    title: '订单执行器',
    address_type: 0,
    address_list: 'http://10.0.0.21:9999/',
    registry_nodes: ['http://10.0.0.21:9999/'],
    configured_addresses: ['http://10.0.0.21:9999/'],
    ...overrides,
  }
}

describe('diagnosis rules', () => {
  it('marks a successful record as healthy and ignores keyword noise in logs', () => {
    const report = buildDiagnosisReport({
      record: log(),
      job: job(),
      executor: executor(),
      logContent: 'previous timeout was resolved; no exception',
    })
    expect(report.category).toBe('healthy')
    expect(report.confidence).toBe('confirmed')
    expect(report.severity).toBe('success')
  })

  it('classifies a failed trigger with no more specific signal as schedule_failed', () => {
    const report = buildDiagnosisReport({
      record: log({
        trigger_code: 500,
        trigger_msg: 'dispatch failed',
        handle_code: 0,
        handle_msg: '',
      }),
      job: job(),
      executor: executor(),
    })
    expect(report.category).toBe('schedule_failed')
    expect(report.facts.triggerFailed).toBe(true)
    expect(report.evidence.some((item) => item.key === 'diagnosis.evidence.triggerFailed')).toBe(true)
  })

  it('classifies executor unavailability from a no-executor trigger message', () => {
    const report = buildDiagnosisReport({
      record: log({
        trigger_code: 500,
        trigger_msg: '执行器地址为空',
        handle_code: 0,
        handle_msg: '',
      }),
      job: job(),
      executor: executor({ registry_nodes: [] }),
    })
    expect(report.category).toBe('executor_unavailable')
  })

  it('confirms executor unavailability when Admin reports zero registry nodes', () => {
    const report = buildDiagnosisReport({
      record: log({
        trigger_code: 500,
        trigger_msg: 'dispatch failed',
        handle_code: 0,
        handle_msg: '',
      }),
      job: job(),
      executor: executor({ registry_nodes: [] }),
    })
    expect(report.category).toBe('executor_unavailable')
    expect(report.confidence).toBe('confirmed')
    expect(report.evidence.some((item) => item.key === 'diagnosis.evidence.executorNoNodes')).toBe(true)
  })

  it('classifies an explicit missing JobHandler', () => {
    const report = buildDiagnosisReport({
      record: log({
        handle_time: '2026-12-30 10:00:02',
        handle_code: 500,
        handle_msg: 'job handler [orderSyncHandler] not found.',
      }),
      job: job(),
      executor: executor(),
    })
    expect(report.category).toBe('handler_not_found')
    expect(report.confidence).toBe('likely')
  })

  it('confirms timeout when duration reaches the configured task timeout', () => {
    const report = buildDiagnosisReport({
      record: log({
        trigger_time: '2026-12-30 10:00:00',
        handle_time: '2026-12-30 10:00:05',
        handle_code: 500,
        handle_msg: 'execution failed',
      }),
      job: job({ executorTimeout: 1 }),
      executor: executor(),
    })
    expect(report.category).toBe('execution_timeout')
    expect(report.confidence).toBe('confirmed')
    expect(report.facts.durationMs).toBe(5000)
    expect(report.facts.timeoutMs).toBe(1000)
  })

  it('classifies timeout from an explicit runtime timeout signature', () => {
    const report = buildDiagnosisReport({
      record: log({
        handle_code: 500,
        handle_msg: 'java.util.concurrent.TimeoutException: read timed out',
      }),
      job: job({ executorTimeout: 30 }),
      executor: executor(),
    })
    expect(report.category).toBe('execution_timeout')
  })

  it('classifies an execution terminated by kill', () => {
    const report = buildDiagnosisReport({
      record: log({
        handle_code: 500,
        handle_msg: 'execution failed',
      }),
      job: job(),
      executor: executor(),
      logContent: 'Job killed by admin, status changed',
    })
    expect(report.category).toBe('execution_killed')
  })

  it('classifies a business exception after a successful trigger', () => {
    const report = buildDiagnosisReport({
      record: log({
        handle_time: '2026-12-30 10:00:01',
        handle_code: 500,
        handle_msg: 'java.lang.NullPointerException: order id is null',
      }),
      job: job(),
      executor: executor(),
      logContent: 'java.lang.NullPointerException: order id is null\n\tat com.demo.Sync.run(Sync.java:42)',
    })
    expect(report.category).toBe('business_failed')
    expect(report.error.hasStack).toBe(true)
    expect(report.error.stack).toContain('NullPointerException')
    expect(report.evidence.some((item) => item.key === 'diagnosis.evidence.businessStack')).toBe(true)
  })

  it('marks a failed execution with no evidence as pending', () => {
    const report = buildDiagnosisReport({
      record: log({
        handle_code: 500,
        handle_msg: '',
      }),
      job: job(),
      executor: executor(),
    })
    expect(report.category).toBe('pending')
    expect(report.confidence).toBe('pending')
    expect(report.severity).toBe('warning')
  })

  it('classifies Admin login expiry from an auth signature', () => {
    const report = buildDiagnosisReport({
      record: log({
        trigger_code: 500,
        trigger_msg: 'SESSION_EXPIRED: please login again',
        handle_code: 0,
        handle_msg: '',
      }),
      job: job(),
      executor: executor(),
    })
    expect(report.category).toBe('admin_login_expired')
    expect(report.confidence).toBe('likely')
  })

  it('classifies Admin request errors when context loading fails', () => {
    const report = buildDiagnosisReport({
      record: log(),
      job: job(),
      executor: executor(),
      adminError: 'connection refused',
    })
    expect(report.category).toBe('admin_request_error')
    expect(report.evidence.some((item) => item.key === 'diagnosis.evidence.adminRequest')).toBe(true)
  })

  it('classifies current Admin session expiry as confirmed', () => {
    const report = buildDiagnosisReport({
      record: log(),
      job: job(),
      executor: executor(),
      adminSessionExpired: true,
      adminError: 'AUTH_FAILED',
    })
    expect(report.category).toBe('admin_login_expired')
    expect(report.confidence).toBe('confirmed')
  })

  it('extracts a stack beginning at the first exception line', () => {
    const stack = extractErrorStack('bootstrap line\njava.lang.IllegalStateException: boom\n\tat com.demo.App.main(App.java:10)')
    expect(stack.startsWith('java.lang.IllegalStateException')).toBe(true)
    expect(stack).toContain('App.java:10')
  })

  it('maps Admin load errors to login or request categories', () => {
    expect(classifyAdminLoadError('AUTH_FAILED')).toBe('admin_login_expired')
    expect(classifyAdminLoadError('timeout')).toBe('admin_request_error')
  })
})
