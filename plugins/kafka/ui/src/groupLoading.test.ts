import assert from 'node:assert/strict'
import test from 'node:test'
import { fuzzyMatchScore } from './fuzzy.ts'
import {
  GROUP_LIST_PAGE_SIZE,
  GROUP_OVERVIEW_BATCH_SIZE,
  chunkGroupIds,
  filterGroupListRows,
  mergeOverviewGroups,
  paginateGroupRows,
  sortGroupListRows,
} from './groupLoading.ts'
import type { ConsumerGroupLagSummary, ConsumerGroupOverviewResult } from './groups.ts'

function summary(
  groupId: string,
  overrides: Partial<ConsumerGroupLagSummary> = {},
): ConsumerGroupLagSummary {
  return {
    group_id: groupId,
    state: 'Empty',
    simple_consumer_group: false,
    group_type: 'classic',
    member_count: 0,
    topic_count: 0,
    topics: [],
    partition_count: 0,
    assigned_partition_count: 0,
    committed_partition_count: 0,
    lag_known_partition_count: 0,
    unassigned_partition_count: 0,
    lagging_partition_count: 0,
    total_committed_offset: 0,
    total_log_end_offset: 0,
    total_lag: 0,
    max_lag: 0,
    error: null,
    ...overrides,
  }
}

test('1000 个 Group 按 100 分批且批内 / 批次顺序保持稳定', () => {
  const ids = Array.from({ length: 1000 }, (_, index) => `group-${String(index).padStart(4, '0')}`)
  const batches = chunkGroupIds(ids)
  assert.equal(GROUP_OVERVIEW_BATCH_SIZE, 100)
  assert.equal(batches.length, 10)
  assert.ok(batches.every((batch) => batch.length === 100))
  assert.deepEqual(batches.flat(), ids)
  assert.deepEqual(chunkGroupIds(['a', 'b', 'c'], 2), [['a', 'b'], ['c']])
  assert.deepEqual(chunkGroupIds([]), [])
  assert.deepEqual(chunkGroupIds(['a', 'b'], 0), [['a'], ['b']])
})

test('渐进合并只更新当前批次并统计部分失败', () => {
  const first = mergeOverviewGroups(
    null,
    [summary('g-2', { total_lag: 10 }), summary('g-1', { total_lag: 5 })],
    { merge: false, totalGroupCount: 4 },
  )
  assert.deepEqual(first.groups.map((group) => group.group_id), ['g-1', 'g-2'])
  assert.equal(first.total_group_count, 4)
  assert.equal(first.partial, false)

  const second = mergeOverviewGroups(
    first,
    [summary('g-3', { error: '查询超时' }), summary('g-4')],
    { merge: true, totalGroupCount: 4 },
  )
  assert.deepEqual(second.groups.map((group) => group.group_id), ['g-1', 'g-2', 'g-3', 'g-4'])
  assert.equal(second.groups.find((group) => group.group_id === 'g-2')?.total_lag, 10)
  assert.equal(second.partial, true)
  assert.equal(second.failed_group_count, 1)

  // 增量重试：仅替换失败 Group，其余 Group 保持原对象数据。
  const retried = mergeOverviewGroups(
    second,
    [summary('g-3', { total_lag: 7 })],
    { merge: true, totalGroupCount: 4 },
  )
  assert.equal(retried.groups.length, 4)
  assert.equal(retried.groups.find((group) => group.group_id === 'g-3')?.error, null)
  assert.equal(retried.groups.find((group) => group.group_id === 'g-3')?.total_lag, 7)
  assert.equal(retried.groups.find((group) => group.group_id === 'g-2')?.total_lag, 10)
  assert.equal(retried.partial, false)
  assert.equal(retried.failed_group_count, 0)
})

test('完整刷新不保留旧一轮已移除的 Group', () => {
  const previous: ConsumerGroupOverviewResult = {
    groups: [summary('old')],
    simulated: false,
    queried_at_ms: 1,
    total_group_count: 1,
    partial: false,
    failed_group_count: 0,
  }
  const next = mergeOverviewGroups(previous, [summary('new')], { merge: false })
  assert.deepEqual(next.groups.map((group) => group.group_id), ['new'])
})

test('1300+ Group：模糊搜索、真实状态筛选、Lag / 成员排序与分页', () => {
  const states = ['Stable', 'Empty', 'PreparingRebalance', 'CompletingRebalance', 'Dead']
  const rows: ConsumerGroupLagSummary[] = Array.from({ length: 1360 }, (_, index) =>
    summary(`svc-order-consumer-${String(index).padStart(4, '0')}`, {
      state: states[index % states.length],
      member_count: index % 9,
      total_lag: index % 37,
      topics: [`topic-${index % 5}`],
      overview_missing: index >= 50,
    }),
  )
  const filtered = filterGroupListRows(rows, {
    query: 'ORDER-001',
    states: ['Stable'],
    sort: 'name',
  })
  assert.ok(filtered.length > 0)
  assert.ok(filtered.every((row) => fuzzyMatchScore(row.group_id, 'ORDER-001') >= 0 && row.state === 'Stable'))
  const exact = filterGroupListRows(rows, { query: 'consumer-0010', states: [], sort: 'name' })
  assert.ok(exact.every((row) => row.group_id.includes('consumer-0010')))

  const page = paginateGroupRows(sortGroupListRows(rows, 'name'), 2, GROUP_LIST_PAGE_SIZE)
  assert.equal(page.page, 2)
  assert.equal(page.pageCount, 28)
  assert.equal(page.items.length, 50)

  // 按 Lag 排序时已加载概览的行排在前面，未加载行不伪造 0。
  const byLag = sortGroupListRows(rows, 'lag-desc')
  assert.equal(byLag.filter((row) => !row.overview_missing).length, 50)
  assert.ok(byLag.slice(0, 50).every((row) => !row.overview_missing))
  assert.ok(byLag.slice(50).every((row) => row.overview_missing))
  assert.ok(byLag.slice(0, 49).every((row, index) => row.total_lag >= byLag[index + 1].total_lag))

  const byMembers = sortGroupListRows(rows, 'members-desc')
  assert.ok(byMembers.slice(0, 49).every((row, index) => row.member_count >= byMembers[index + 1].member_count))

  const batches = chunkGroupIds(page.items.map((row) => row.group_id), 40)
  assert.equal(batches.length, 2)
  assert.deepEqual(batches.flat(), page.items.map((row) => row.group_id))
})
