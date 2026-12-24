import assert from 'node:assert/strict'
import test from 'node:test'
import {
  isInternalTopic,
  queryTopicRows,
  topicStatus,
  topicStatusLabel,
  TOPIC_MAX_CLIENT_ROWS,
  TOPIC_PAGE_SIZE_DEFAULT,
  type TopicListQuery,
} from './topicQuery.ts'
import type { TopicSummary } from './topics.ts'

function topic(name: string, overrides: Partial<TopicSummary> = {}): TopicSummary {
  return {
    name,
    partitions: 3,
    replication_factor: 2,
    internal: false,
    ...overrides,
  }
}

function baseQuery(overrides: Partial<TopicListQuery> = {}): TopicListQuery {
  return {
    search: '',
    sort: 'name',
    onlyFavorite: false,
    showInternal: false,
    onlyError: false,
    favorites: new Set(),
    recentNames: [],
    page: 1,
    pageSize: TOPIC_PAGE_SIZE_DEFAULT,
    ...overrides,
  }
}

test('isInternalTopic 同时识别后端标记与常见内部命名', () => {
  assert.equal(isInternalTopic(topic('__consumer_offsets', { internal: true })), true)
  assert.equal(isInternalTopic(topic('__custom_internal')), true)
  assert.equal(isInternalTopic(topic('orders.internal')), true)
  assert.equal(isInternalTopic(topic('orders.events')), false)
})

test('topicStatus 优先标记元数据异常，再标记内部 Topic', () => {
  assert.equal(topicStatus(topic('orders', { error: 'LEADER_NOT_AVAILABLE' })), 'error')
  assert.equal(topicStatusLabel('error'), '元数据异常')
  assert.equal(topicStatus(topic('__consumer_offsets', { internal: true })), 'internal')
  assert.equal(topicStatusLabel('internal'), '内部')
  assert.equal(topicStatus(topic('orders')), 'normal')
  assert.equal(topicStatusLabel('normal'), '正常')
})

test('列表查询支持搜索、收藏、内部 Topic 与异常筛选，且只返回当前页', () => {
  const list = [
    topic('orders.events', { partitions: 12 }),
    topic('orders.audit', { partitions: 4, error: 'UNKNOWN_TOPIC_OR_PARTITION' }),
    topic('__consumer_offsets', { internal: true, partitions: 50 }),
    topic('payments.events', { partitions: 8 }),
  ]
  const result = queryTopicRows(
    list,
    baseQuery({ search: 'orders', favorites: new Set(['orders.events']), showInternal: true }),
  )
  assert.equal(result.total, 4)
  assert.equal(result.matched, 2)
  assert.deepEqual(
    result.rows.map((row) => [row.name, row.favorite, row.status]),
    [
      ['orders.audit', false, 'error'],
      ['orders.events', true, 'normal'],
    ],
  )

  const onlyFav = queryTopicRows(list, baseQuery({ onlyFavorite: true, favorites: new Set(['orders.events']) }))
  assert.equal(onlyFav.matched, 1)
  assert.equal(onlyFav.rows[0].customConfigCount, null)

  const onlyError = queryTopicRows(list, baseQuery({ onlyError: true, showInternal: true }))
  assert.equal(onlyError.matched, 1)
  assert.equal(onlyError.rows[0].statusLabel, '元数据异常')
})

test('排序、最近访问与真实配置计数映射正确', () => {
  const list = [topic('alpha', { partitions: 2 }), topic('beta', { partitions: 9 })]
  const byPartitions = queryTopicRows(list, baseQuery({ sort: 'partitions-desc' }))
  assert.deepEqual(
    byPartitions.rows.map((row) => row.name),
    ['beta', 'alpha'],
  )
  const byRecent = queryTopicRows(
    list,
    baseQuery({
      sort: 'recent',
      recentNames: ['beta', 'alpha'],
      activityAtByName: new Map([['beta', Date.now()]]),
      customConfigCountByName: new Map([['beta', 3]]),
    }),
  )
  assert.deepEqual(
    byRecent.rows.map((row) => row.name),
    ['beta', 'alpha'],
  )
  assert.equal(byRecent.rows[0].customConfigCount, 3)
  assert.equal(byRecent.rows[0].recentRank, 0)
  assert.ok(byRecent.rows[0].lastActivityAt)
  assert.equal(byRecent.rows[1].customConfigCount, null)
})

test('3000 / 10000 个 Topic 分页渲染上限稳定，超出上限触发截断提示', () => {
  for (const count of [3000, 10000, 12000]) {
    const list = Array.from({ length: count }, (_, index) =>
      topic(`topic-${String(index).padStart(5, '0')}`, { partitions: (index % 12) + 1 }),
    )
    const first = queryTopicRows(list, baseQuery())
    assert.equal(first.total, count)
    assert.equal(first.rows.length, 50)
    assert.equal(first.rows[0].name, 'topic-00000')
    assert.equal(first.pageCount, Math.ceil(Math.min(count, TOPIC_MAX_CLIENT_ROWS) / 50))
    assert.equal(first.capped, count > TOPIC_MAX_CLIENT_ROWS)

    const last = queryTopicRows(list, baseQuery({ page: first.pageCount, pageSize: 200 }))
    assert.ok(last.rows.length <= 200)
    assert.ok(last.rows.length > 0)
    assert.equal(last.page, last.pageCount)
    assert.deepEqual(
      last.rows.map((row) => row.name),
      [...last.rows.map((row) => row.name)].sort(),
    )
  }
})
