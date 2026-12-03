/**
 * runHistoryExport：执行历史列表导出（CSV / JSON）。
 *
 * 只导出摘要列（不含响应正文 / 变量池），与历史页展示口径一致。
 */
import type { RunHistoryRow } from '@/types/miyoApi.d'

function csvCell(v: unknown): string {
  const s = v == null ? '' : String(v)
  return /[",\n\r]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s
}

const COLUMNS = [
  'run_id',
  'scenario',
  'folder_id',
  'environment_id',
  'trigger',
  'batch_id',
  'status',
  'started_at',
  'finished_at',
  'duration_ms',
  'total_steps',
  'ok_count',
  'fail_count',
  'skipped_count',
  'failure_kind',
  'recovered',
] as const

/** 执行历史 → CSV（一行一条运行）。 */
export function buildRunHistoryCsv(rows: RunHistoryRow[]): string {
  const lines = [COLUMNS.join(',')]
  for (const r of rows) {
    lines.push(
      [
        r.id,
        r.scenario_name,
        r.folder_id ?? '',
        r.environment_id ?? '',
        r.trigger,
        r.batch_id ?? '',
        r.status,
        r.started_at ?? '',
        r.finished_at,
        r.duration_ms != null ? Math.round(r.duration_ms) : '',
        r.total_steps,
        r.ok_count,
        r.fail_count,
        r.skipped_count,
        r.failure_kind ?? '',
        r.recovered ? '1' : '0',
      ]
        .map(csvCell)
        .join(','),
    )
  }
  return lines.join('\n')
}

/** 执行历史 → JSON（原始摘要字段，保留完整信息）。 */
export function buildRunHistoryJson(rows: RunHistoryRow[]): string {
  return JSON.stringify(rows, null, 2)
}