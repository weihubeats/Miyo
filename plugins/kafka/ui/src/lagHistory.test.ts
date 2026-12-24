import assert from 'node:assert/strict'
import test from 'node:test'
import {
  buildLagChartPoints,
  formatBytes,
  formatDelta,
  formatGrowth,
  type LagSample,
} from './lagTrend.ts'

function sample(atMs: number, totalLag: number): LagSample {
  return {
    at_ms: atMs,
    total_lag: totalLag,
    max_lag: totalLag,
    lagging_partition_count: 1,
    unassigned_partition_count: 0,
    member_count: 1,
    state: 'Stable',
    partitions: [],
  }
}

test('buildLagChartPoints 标记异常增长段且不伪造首点', () => {
  const points = buildLagChartPoints(
    [sample(0, 0), sample(60_000, 120), sample(120_000, 180), sample(180_000, 170)],
  )
  assert.equal(points.length, 4)
  assert.equal(points[0].abnormal, false)
  assert.equal(points[0].growthPerMin, 0)
  assert.equal(points[1].abnormal, true)
  assert.equal(points[1].growthPerMin, 120)
  assert.equal(points[2].abnormal, true)
  assert.equal(points[3].abnormal, false)
  assert.equal(points[3].growthPerMin, -10)
})

test('formatGrowth / formatDelta / formatBytes 输出稳定', () => {
  assert.equal(formatGrowth(12.34), '+12.3 / 分')
  assert.equal(formatGrowth(-5), '-5 / 分')
  assert.equal(formatDelta(42), '+42')
  assert.equal(formatDelta(-7), '-7')
  assert.equal(formatBytes(0), '0 B')
  assert.equal(formatBytes(2048), '2.0 KiB')
})
