/**
 * batchReport：批次报告导出（CSV / JSON）。
 * - CSV 表头覆盖摘要列 + 失败步骤 / 分类 / 执行记录 id；
 * - 失败明细行带失败步骤定位与错误信息；
 * - JSON 结构含批次汇总 + 明细数组。
 */
import { describe, expect, it } from 'vitest'
import { buildBatchReportCsv, buildBatchReportJson } from '@/utils/batchReport'
import type { TestBatchDetail, TestRunBatchItem } from '@/types/miyoApi.d'

function item(overrides: Partial<TestRunBatchItem> = {}): TestRunBatchItem {
  return {
    id: 'i1',
    batch_id: 'b1',
    scenario_id: 's1',
    scenario_name: '登录链路',
    status: 'failed',
    sort_order: 0,
    attempt: 2,
    duration_ms: 1500,
    error_message: '状态码断言失败',
    execution_record_id: 'run-1',
    failed_step_index: 1,
    failed_step_name: '支付',
    failure_kind: 'assertion',
    started_at: '2026-11-27T10:00:00Z',
    finished_at: '2026-11-27T10:00:01Z',
    ...overrides,
  }
}

function batch(items: TestRunBatchItem[]): TestBatchDetail {
  return {
    id: 'b12345678',
    project_id: 'p1',
    suite_id: 'suite1',
    status: 'completed',
    mode: 'serial',
    concurrency: 1,
    failure_policy: 'continue',
    retry_count: 0,
    skip_disabled: true,
    total_count: 2,
    passed_count: 1,
    failed_count: 1,
    skipped_count: 0,
    cancelled_count: 0,
    running_count: 0,
    pending_count: 0,
    started_at: '2026-11-27T10:00:00Z',
    finished_at: '2026-11-27T10:00:05Z',
    duration_ms: 5000,
    created_at: '2026-11-27T10:00:00Z',
    items,
  }
}

describe('batchReport 导出', () => {
  it('CSV 首行含失败步骤 / 分类 / 执行记录列，明细行带定位', () => {
    const csv = buildBatchReportCsv(batch([item()]))
    const head = csv.split('\n')[0]!
    expect(head).toContain('failed_step_index')
    expect(head).toContain('failed_step_name')
    expect(head).toContain('failure_kind')
    expect(head).toContain('execution_record_id')
    expect(csv).toContain('登录链路')
    expect(csv).toContain('支付')
    expect(csv).toContain('assertion')
    expect(csv).toContain('run-1')
    expect(csv).toContain('状态码断言失败')
  })

  it('JSON 含批次汇总与明细数组', () => {
    const data = JSON.parse(buildBatchReportJson(batch([item()]))) as {
      batch: { id: string; total_count: number; duration_ms: number }
      items: { scenario_name: string; failed_step_name: string | null; execution_record_id: string | null }[]
    }
    expect(data.batch.id).toBe('b12345678')
    expect(data.batch.total_count).toBe(2)
    expect(data.batch.duration_ms).toBe(5000)
    expect(data.items[0]!.scenario_name).toBe('登录链路')
    expect(data.items[0]!.failed_step_name).toBe('支付')
    expect(data.items[0]!.execution_record_id).toBe('run-1')
  })
})
