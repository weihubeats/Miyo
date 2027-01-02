import { beforeEach, describe, expect, it } from 'vitest'
import {
  clearPerf,
  measurePerf,
  perfSnapshot,
  recordPerf,
  sanitizePerfMeta,
  summarizePerf,
} from './perfMetrics'

describe('perfMetrics', () => {
  beforeEach(() => clearPerf())

  it('聚合 P50/P95/最大值/平均值并记录数据规模', () => {
    for (const value of [2, 4, 6, 8, 10, 12, 14, 16, 18, 20]) {
      recordPerf('sample.op', value, { scale: 100, rows: 10, count: 1 })
    }
    const [summary] = summarizePerf()
    expect(summary!.count).toBe(10)
    expect(summary!.avg).toBe(11)
    expect(summary!.p50).toBe(10)
    expect(summary!.p95).toBe(20)
    expect(summary!.max).toBe(20)
    expect(summary!.latestMeta.scale).toBe(100)
  })

  it('敏感字段不会被写入指标元数据', () => {
    const safe = sanitizePerfMeta({
      scale: 100,
      rows: 5,
      authorization: 'Bearer secret',
      body: '{"password":"secret"}',
    } as unknown as Parameters<typeof sanitizePerfMeta>[0])
    expect(safe).toEqual({ scale: 100, rows: 5 })
    expect(JSON.stringify(safe)).not.toContain('secret')
  })

  it('measurePerf 记录耗时，快照包含 DOM/内存元数据', () => {
    const out = measurePerf('sync.op', () => 42)
    expect(out).toBe(42)
    const snap = perfSnapshot()
    expect(snap.summaries.some((s) => s.name === 'sync.op')).toBe(true)
    expect(snap.samples[0]!.meta.domNodes).toBeTypeOf('number')
  })
})
