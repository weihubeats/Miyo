/**
 * batchReport：批次报告导出（CSV / JSON）。
 *
 * 只导出批次摘要与明细摘要（失败步骤 / 错误 / 执行记录 id），不复制完整
 * 响应正文——完整正文仍在单场景执行记录里按既有策略保留。
 */
import type { TestBatchDetail, TestRunBatchItem } from '@/types/miyoApi.d'

function csvCell(v: unknown): string {
  const s = v == null ? '' : String(v)
  return /[",\n\r]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s
}

/** 批次报告 → CSV（一行一个场景）。 */
export function buildBatchReportCsv(batch: TestBatchDetail): string {
  const head = [
    'batch_id',
    'suite_id',
    'environment_id',
    'batch_status',
    'mode',
    'failure_policy',
    'total',
    'passed',
    'failed',
    'skipped',
    'cancelled',
    'duration_ms',
    'started_at',
    'finished_at',
    'scenario_id',
    'scenario_name',
    'item_status',
    'attempt',
    'item_duration_ms',
    'failed_step_index',
    'failed_step_name',
    'failure_kind',
    'error_message',
    'execution_record_id',
  ]
  const lines = [head.join(',')]
  for (const item of batch.items) {
    lines.push(
      [
        batch.id,
        batch.suite_id ?? '',
        batch.environment_id ?? '',
        batch.status,
        batch.mode,
        batch.failure_policy,
        batch.total_count,
        batch.passed_count,
        batch.failed_count,
        batch.skipped_count,
        batch.cancelled_count,
        batch.duration_ms != null ? Math.round(batch.duration_ms) : '',
        batch.started_at ?? '',
        batch.finished_at ?? '',
        item.scenario_id,
        item.scenario_name,
        item.status,
        item.attempt,
        item.duration_ms != null ? Math.round(item.duration_ms) : '',
        item.failed_step_index ?? '',
        item.failed_step_name ?? '',
        item.failure_kind ?? '',
        item.error_message ?? '',
        item.execution_record_id ?? '',
      ]
        .map(csvCell)
        .join(','),
    )
  }
  return lines.join('\n')
}

/** 批次报告 → JSON。 */
export function buildBatchReportJson(batch: TestBatchDetail): string {
  return JSON.stringify(
    {
      batch: {
        id: batch.id,
        suite_id: batch.suite_id ?? null,
        parent_batch_id: batch.parent_batch_id ?? null,
        environment_id: batch.environment_id ?? null,
        status: batch.status,
        mode: batch.mode,
        concurrency: batch.concurrency,
        failure_policy: batch.failure_policy,
        retry_count: batch.retry_count,
        total_count: batch.total_count,
        passed_count: batch.passed_count,
        failed_count: batch.failed_count,
        skipped_count: batch.skipped_count,
        cancelled_count: batch.cancelled_count,
        started_at: batch.started_at ?? null,
        finished_at: batch.finished_at ?? null,
        duration_ms: batch.duration_ms ?? null,
        created_at: batch.created_at,
      },
      items: batch.items.map((item: TestRunBatchItem) => ({
        id: item.id,
        scenario_id: item.scenario_id,
        scenario_name: item.scenario_name,
        status: item.status,
        attempt: item.attempt,
        duration_ms: item.duration_ms ?? null,
        failed_step_index: item.failed_step_index ?? null,
        failed_step_name: item.failed_step_name ?? null,
        failure_kind: item.failure_kind ?? null,
        error_message: item.error_message ?? null,
        execution_record_id: item.execution_record_id ?? null,
        started_at: item.started_at ?? null,
        finished_at: item.finished_at ?? null,
      })),
    },
    null,
    2,
  )
}