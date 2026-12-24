import assert from 'node:assert/strict'
import test from 'node:test'
import {
  buildMessageCopyPayload,
  filterSortTopicGroups,
  formatMessageField,
  groupReferencesPartition,
  isJsonText,
  messageResultStats,
  offsetProgressPercent,
  paginate,
  topicGroupProgressPercent,
} from './topicInsightsView.ts'
import type {
  TopicConsumerGroup,
  TopicMessageSearchResult,
  TopicMessageView,
} from './topicInsights.ts'

function group(
  groupId: string,
  overrides: Partial<TopicConsumerGroup> = {},
): TopicConsumerGroup {
  return {
    group_id: groupId,
    state: 'Stable',
    simple_consumer_group: false,
    group_type: 'consumer',
    member_count: 1,
    topic_member_count: 1,
    members: [],
    offsets: [],
    committed_partition_count: 0,
    assigned_partition_count: 0,
    total_lag: 0,
    max_lag: 0,
    ...overrides,
  }
}

const groups: TopicConsumerGroup[] = [
  group('g-low', {
    total_lag: 5,
    members: [
      {
        member_id: 'm1',
        client_id: 'client-a',
        client_host: 'host-a',
        assigned_partitions: [0],
      },
    ],
    offsets: [
      { topic: 'orders', partition: 0, committed_offset: 5, log_end_offset: 10, lag: 5, assigned: true },
    ],
  }),
  group('g-high', {
    total_lag: 80,
    topic_member_count: 2,
    members: [
      {
        member_id: 'm2',
        client_id: 'client-b',
        client_host: 'host-b',
        assigned_partitions: [1],
      },
    ],
    offsets: [
      { topic: 'orders', partition: 1, committed_offset: 20, log_end_offset: 100, lag: 80, assigned: true },
    ],
  }),
  group('g-idle', {
    state: 'Empty',
    topic_member_count: 0,
    total_lag: 0,
    offsets: [
      { topic: 'orders', partition: 0, committed_offset: 10, log_end_offset: 10, lag: 0, assigned: false },
    ],
  }),
]

test('Consumer Group 支持按 Lag / 成员排序与 Lag / 活跃过滤', () => {
  const byLagDesc = filterSortTopicGroups(groups, { sort: 'lag-desc' })
  assert.deepEqual(byLagDesc.map((item) => item.group_id), ['g-high', 'g-low', 'g-idle'])
  assert.deepEqual(
    filterSortTopicGroups(groups, { sort: 'lag-asc' }).map((item) => item.group_id),
    ['g-idle', 'g-low', 'g-high'],
  )
  assert.deepEqual(
    filterSortTopicGroups(groups, { sort: 'members-desc' }).map((item) => item.group_id),
    ['g-high', 'g-low', 'g-idle'],
  )
  assert.deepEqual(
    filterSortTopicGroups(groups, { filter: 'has-lag', sort: 'group-id' }).map((item) => item.group_id),
    ['g-high', 'g-low'],
  )
  assert.deepEqual(
    filterSortTopicGroups(groups, { filter: 'no-lag' }).map((item) => item.group_id),
    ['g-idle'],
  )
  assert.deepEqual(
    filterSortTopicGroups(groups, { filter: 'active' }).map((item) => item.group_id),
    ['g-high', 'g-low'],
  )
  assert.deepEqual(
    filterSortTopicGroups(groups, { filter: 'inactive' }).map((item) => item.group_id),
    ['g-idle'],
  )
})

test('Consumer Group 支持搜索 Group / 状态 / client_id 与 Partition 聚焦', () => {
  assert.deepEqual(
    filterSortTopicGroups(groups, { query: 'client-b' }).map((item) => item.group_id),
    ['g-high'],
  )
  assert.deepEqual(
    filterSortTopicGroups(groups, { query: 'empty' }).map((item) => item.group_id),
    ['g-idle'],
  )
  assert.equal(groupReferencesPartition(groups[0], 0), true)
  assert.equal(groupReferencesPartition(groups[0], 1), false)
  assert.deepEqual(
    filterSortTopicGroups(groups, {
      focusPartition: 1,
      onlyFocusPartition: true,
      sort: 'group-id',
    }).map((item) => item.group_id),
    ['g-high'],
  )
  // 未开启「只看该 Partition」时保留全部 Group。
  assert.equal(
    filterSortTopicGroups(groups, { focusPartition: 1, onlyFocusPartition: false }).length,
    3,
  )
})

test('Partition 与 Group 消费进度按 committed / LEO 计算，未知不伪造', () => {
  assert.equal(offsetProgressPercent(groups[0].offsets[0]), 50)
  assert.equal(topicGroupProgressPercent(groups[0]), 50)
  assert.equal(
    offsetProgressPercent({
      topic: 'orders',
      partition: 0,
      committed_offset: null,
      log_end_offset: 10,
      assigned: false,
    }),
    null,
  )
  assert.equal(topicGroupProgressPercent(group('empty')), null)
})

test('分页函数夹取页码并返回稳定总数', () => {
  const items = Array.from({ length: 125 }, (_, index) => index)
  const first = paginate(items, 1, 50)
  assert.equal(first.pageCount, 3)
  assert.equal(first.items.length, 50)
  assert.equal(first.total, 125)
  const last = paginate(items, 99, 50)
  assert.equal(last.page, 3)
  assert.deepEqual(last.items, [100, 101, 102, 103, 104, 105, 106, 107, 108, 109, 110, 111, 112, 113, 114, 115, 116, 117, 118, 119, 120, 121, 122, 123, 124])
  assert.equal(paginate([], 2, 10).page, 1)
})

test('消息格式化与复制仅基于真实字段，非法 JSON 保留原文', () => {
  assert.equal(isJsonText('{"a":1}'), true)
  assert.equal(isJsonText('plain text'), false)
  assert.equal(isJsonText(''), false)
  assert.equal(formatMessageField('{"a":1}'), '{\n  "a": 1\n}')
  assert.equal(formatMessageField('{"a":1}', false), '{"a":1}')
  assert.equal(formatMessageField('not-json'), 'not-json')
  assert.equal(formatMessageField(null), '（空）')

  const message: TopicMessageView = {
    topic: 'orders',
    partition: 1,
    offset: 42,
    timestamp_ms: 1700000000000,
    key: 'order-1',
    value: '{"status":"NEW"}',
    headers: [{ key: 'trace', value: 'abc' }],
  }
  const copy = JSON.parse(buildMessageCopyPayload(message))
  assert.equal(copy.topic, 'orders')
  assert.equal(copy.partition, 1)
  assert.equal(copy.offset, 42)
  assert.equal(copy.key, 'order-1')
  assert.equal(copy.headers[0].key, 'trace')
})

test('消息查询结果统计不夸大返回数量', () => {
  const result: TopicMessageSearchResult = {
    topic: 'orders',
    offset_mode: 'latest',
    partitions: [0, 1],
    messages: [
      { topic: 'orders', partition: 0, offset: 1 },
      { topic: 'orders', partition: 1, offset: 2 },
    ],
    scanned: 120,
    matched: 2,
    truncated: true,
    queried_at_ms: 12345,
  }
  const stats = messageResultStats(result)
  assert.deepEqual(stats, {
    scanned: 120,
    matched: 2,
    returned: 2,
    partitionCount: 2,
    truncated: true,
    queriedAtMs: 12345,
  })
})
