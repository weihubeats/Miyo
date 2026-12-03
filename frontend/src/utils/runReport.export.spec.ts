import { describe, expect, it } from 'vitest'
import { buildRunReportCsv, buildRunReportJson } from '@/utils/runReport'
import type { ScenarioRunResult } from '@/types/miyoApi.d'

const result: ScenarioRunResult = {
  results: [
    {
      endpoint_id: 'e1',
      endpoint_name: '登录',
      method: 'POST',
      path: '/login',
      ok: true,
      status: 200,
      duration_ms: 12.4,
      outcomes: [{ description: 'status', passed: true }],
      extracted: { token: 'secret' },
      step_status: 'success',
      response: {
        status: 200,
        headers: [],
        body: '{"ok":true}',
        content_type: 'application/json',
        duration_ms: 12,
        size_bytes: 11,
        truncated: false,
      },
    },
    {
      endpoint_id: 'e2',
      endpoint_name: '下单',
      method: 'POST',
      path: '/orders',
      ok: false,
      status: 500,
      duration_ms: 30,
      request_error: 'boom',
      outcomes: [{ description: 'status', passed: false, reason: 'expect 200' }],
      step_status: 'failed',
    },
  ],
  variables: { token: 'secret' },
  cancelled: false,
  stopped_on_failure: false,
}

const t = (k: string) => k

describe('runReport CSV / JSON 导出', () => {
  it('CSV 一行一步，包含失败与断言数', () => {
    const csv = buildRunReportCsv({
      scenarioName: '链路',
      runId: 'run-1',
      startedAt: null,
      finishedAt: '2026-11-27T10:00:00Z',
      result,
      t,
    })
    const lines = csv.split('\n')
    expect(lines).toHaveLength(3)
    expect(lines[0]).toContain('scenario,run_id')
    expect(lines[2]).toContain('下单')
    expect(lines[2]).toContain(',1,1,') // assertions / assertions_failed
    expect(lines[2]).toContain('boom')
  })

  it('JSON 保留步骤 / 断言 / 响应预览，不导出全文', () => {
    const parsed = JSON.parse(
      buildRunReportJson({
        scenarioName: '链路',
        runId: 'run-1',
        startedAt: null,
        finishedAt: null,
        result,
      }),
    ) as { steps: { name: string; assertions: unknown[]; response: { body_preview: string } | null }[] }
    expect(parsed.steps).toHaveLength(2)
    expect(parsed.steps[0]!.assertions).toHaveLength(1)
    expect(parsed.steps[0]!.response?.body_preview).toBe('{"ok":true}')
    expect(parsed.steps[1]!.response).toBeNull()
  })
})
