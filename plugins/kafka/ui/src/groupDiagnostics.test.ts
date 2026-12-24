import assert from 'node:assert/strict'
import test from 'node:test'
import {
  analyzeLagTrend,
  diagnoseGroup,
  filterGroups,
  recordLagSamples,
  type LagSample,
} from './groupDiagnostics.ts'
import type { ConsumerGroupLagSummary } from './groups.ts'

function summary(patch: Partial<ConsumerGroupLagSummary> = {}): ConsumerGroupLagSummary {
  return {
    group_id: 'orders-consumer',
    state: 'Stable',
    simple_consumer_group: false,
    group_type: 'consumer',
    member_count: 2,
    topic_count: 1,
    topics: ['orders'],
    partition_count: 4,
    assigned_partition_count: 4,
    committed_partition_count: 4,
    lag_known_partition_count: 4,
    unassigned_partition_count: 0,
    lagging_partition_count: 0,
    total_committed_offset: 100,
    total_log_end_offset: 100,
    total_lag: 0,
    max_lag: 0,
    error: null,
    ...patch,
  }
}

const BASE_MS = 1_700_000_000_000

function samples(lags: number[], startMs = BASE_MS, stepMs = 30_000): LagSample[] {
  return lags.map((totalLag, index) => ({
    atMs: startMs + index * stepMs,
    queriedAtMs: startMs + index * stepMs,
    totalLag,
  }))
}

function recentNow(lags: number[]): number {
  return BASE_MS + lags.length * 30_000
}

test('单次查询绝不判定 Lag 持续增加', () => {
  const trend = analyzeLagTrend(samples([5]), 1_700_000_010_000)
  assert.equal(trend.status, 'insufficient')
  assert.equal(trend.sampleCount, 1)
  const diagnostics = diagnoseGroup(summary({ total_lag: 5, lagging_partition_count: 1 }), samples([5]))
  assert.equal(diagnostics.historicalSignals.length, 0)
  assert.equal(diagnostics.abnormal, false)
})

test('两次采样仍不足以判断「持续增加」', () => {
  assert.equal(analyzeLagTrend(samples([1, 5])).status, 'insufficient')
})

test('三次及以上严格递增采样才判定 Lag 持续增加', () => {
  const trend = analyzeLagTrend(samples([2, 5, 9, 14]), recentNow([2, 5, 9, 14]))
  assert.equal(trend.status, 'growing')
  assert.equal(trend.sampleCount, 4)
  assert.equal(trend.delta, 12)
  assert.equal(trend.fromLag, 2)
  assert.equal(trend.toLag, 14)
  const diagnostics = diagnoseGroup(
    summary({ total_lag: 14 }),
    samples([2, 5, 9, 14]),
    recentNow([2, 5, 9, 14]),
  )
  assert.equal(diagnostics.historicalSignals.length, 1)
  assert.equal(diagnostics.historicalSignals[0].kind, 'lag_growing')
  assert.equal(diagnostics.historicalSignals[0].source, 'historical')
  assert.equal(diagnostics.abnormal, true)
})

test('出现持平或下降时不判定持续增加', () => {
  for (const lags of [[2, 5, 5], [2, 5, 3], [0, 0, 0]]) {
    assert.equal(analyzeLagTrend(samples(lags), recentNow(lags)).status, 'stable')
  }
})

test('超过 30 分钟的旧采样不参与趋势判断', () => {
  const now = 1_700_000_000_000
  const old = samples([1, 2, 3], now - 3 * 60 * 60 * 1000, 10_000)
  assert.equal(analyzeLagTrend(old, now).status, 'insufficient')
})

test('实时状态信号区分 Dead / Rebalance 与历史推断', () => {
  const dead = diagnoseGroup(summary({ state: 'Dead', member_count: 0 }), [])
  assert.equal(dead.realtimeSignals[0].kind, 'dead')
  assert.equal(dead.realtimeSignals[0].tone, 'error')
  assert.equal(dead.historicalSignals.length, 0)
  assert.equal(dead.abnormal, true)

  for (const [state, kind] of [
    ['PreparingRebalance', 'preparing_rebalance'],
    ['CompletingRebalance', 'completing_rebalance'],
  ] as const) {
    const result = diagnoseGroup(summary({ state }), [])
    assert.equal(result.realtimeSignals[0].kind, kind)
    assert.equal(result.realtimeSignals[0].source, 'realtime')
    assert.equal(result.abnormal, true)
  }
})

test('Partition 无活跃消费者为实时信号，Empty 状态不误报为严重故障', () => {
  const stable = diagnoseGroup(
    summary({ unassigned_partition_count: 2, assigned_partition_count: 2, state: 'Stable' }),
    [],
  )
  assert.equal(stable.realtimeSignals[0].kind, 'unassigned_partition')
  assert.equal(stable.realtimeSignals[0].tone, 'warning')
  assert.equal(stable.abnormal, true)

  const empty = diagnoseGroup(
    summary({ state: 'Empty', member_count: 0, unassigned_partition_count: 4, assigned_partition_count: 0 }),
    [],
  )
  assert.equal(empty.realtimeSignals[0].kind, 'unassigned_partition')
  assert.equal(empty.realtimeSignals[0].tone, 'info')
})

test('recordLagSamples 按 queriedAtMs 去重并裁剪历史', () => {
  const store = new Map<string, LagSample[]>()
  const at = 1_700_000_000_000
  recordLagSamples(store, 'conn-1', [summary({ total_lag: 3 })], at, at)
  recordLagSamples(store, 'conn-1', [summary({ total_lag: 3 })], at, at + 100)
  assert.equal(store.get('conn-1::orders-consumer')?.length, 1)
  recordLagSamples(store, 'conn-1', [summary({ total_lag: 6 })], at + 30_000, at + 30_000)
  assert.equal(store.get('conn-1::orders-consumer')?.length, 2)
})

test('filterGroups 支持搜索、状态过滤、Lag 排序、异常与收藏过滤', () => {
  const groups = [
    summary({ group_id: 'alpha', state: 'Stable', total_lag: 10, member_count: 3 }),
    summary({ group_id: 'beta', state: 'Dead', total_lag: 100, member_count: 0, unassigned_partition_count: 4 }),
    summary({ group_id: 'gamma', state: 'Stable', total_lag: 50, member_count: 1 }),
  ]
  const diagnostics = new Map(
    groups.map((group) => [group.group_id, diagnoseGroup(group, [])]),
  )
  const base = {
    query: '',
    states: [],
    onlyAbnormal: false,
    onlyFavorite: false,
    favorites: new Set<string>(),
    sort: 'lag-desc' as const,
  }
  assert.deepEqual(
    filterGroups(groups, diagnostics, base).map((g) => g.group_id),
    ['beta', 'gamma', 'alpha'],
  )
  assert.deepEqual(
    filterGroups(groups, diagnostics, { ...base, sort: 'lag-asc' }).map((g) => g.group_id),
    ['alpha', 'gamma', 'beta'],
  )
  assert.deepEqual(
    filterGroups(groups, diagnostics, { ...base, onlyAbnormal: true }).map((g) => g.group_id),
    ['beta'],
  )
  assert.deepEqual(
    filterGroups(groups, diagnostics, { ...base, query: 'GAM' }).map((g) => g.group_id),
    ['gamma'],
  )
  assert.deepEqual(
    filterGroups(groups, diagnostics, { ...base, states: ['stable'] }).map((g) => g.group_id),
    ['gamma', 'alpha'],
  )
  assert.deepEqual(
    filterGroups(groups, diagnostics, {
      ...base,
      onlyFavorite: true,
      favorites: new Set(['alpha']),
    }).map((g) => g.group_id),
    ['alpha'],
  )
})
