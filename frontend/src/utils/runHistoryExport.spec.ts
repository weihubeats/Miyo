import { describe, expect, it } from 'vitest'
import { buildRunHistoryCsv, buildRunHistoryJson } from '@/utils/runHistoryExport'
import type { RunHistoryRow } from '@/types/miyoApi.d'

const rows: RunHistoryRow[] = [
  {
    id: 'r1',
    scenario_id: 's1',
    scenario_name: '订单, "跨境"',
    folder_id: null,
    environment_id: 'e1',
    trigger: 'batch',
    batch_id: 'b12345678',
    status: 'fail',
    finished_at: '2026-11-27T10:00:00Z',
    duration_ms: 1234.6,
    total_steps: 3,
    ok_count: 2,
    fail_count: 1,
    skipped_count: 0,
    failure_kind: 'assertion',
    recovered: true,
  },
]

describe('runHistoryExport', () => {
  it('CSV 转义引号 / 逗号并保留摘要列', () => {
    const csv = buildRunHistoryCsv(rows)
    expect(csv.split('\n')).toHaveLength(2)
    expect(csv).toContain('"订单, ""跨境"""')
    expect(csv).toContain('1235')
    expect(csv).toContain('assertion')
    expect(csv).toContain(',1')
  })

  it('JSON 保留完整摘要字段', () => {
    const parsed = JSON.parse(buildRunHistoryJson(rows)) as RunHistoryRow[]
    expect(parsed[0]!.recovered).toBe(true)
    expect(parsed[0]!.batch_id).toBe('b12345678')
  })
})
