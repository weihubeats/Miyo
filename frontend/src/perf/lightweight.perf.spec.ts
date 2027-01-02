import { beforeEach, describe, expect, it } from 'vitest'
import { clearPerf, measurePerf, perfSnapshot } from '@/utils/perfMetrics'
import { fuzzyScore } from '@/utils/fuzzyMatch'

describe('perf: 轻量性能用例（普通 CI）', () => {
  beforeEach(() => clearPerf())

  it('QuickSearch 在 1000 个接口上筛选并输出耗时指标', () => {
    const endpoints = Array.from({ length: 1000 }, (_, i) => ({
      name: `Perf Endpoint ${i}`,
      method: 'GET',
      path: `/perf/${i}`,
    }))
    const result = measurePerf('quicksearch.response', () => {
      return endpoints
        .map((ep) => ({ ep, score: fuzzyScore(`${ep.name} ${ep.method} ${ep.path}`, 'perf 999') }))
        .filter((x) => x.score != null)
        .sort((a, b) => (b.score ?? 0) - (a.score ?? 0))
        .slice(0, 10)
    })
    expect(result.length).toBeGreaterThan(0)
    const row = perfSnapshot().summaries.find((s) => s.name === 'quicksearch.response')
    expect(row?.count).toBe(1)
    expect(row?.p50).toBeGreaterThanOrEqual(0)
  })
})
