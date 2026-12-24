import assert from 'node:assert/strict'
import test from 'node:test'
import {
  buildMessageCopyPayload,
  filterSortTopicGroups,
  formatMessageField,
  messageConsumerStatusExplanation,
  messageConsumerStatusLabel,
  messageResultStats,
  offsetProgressPercent,
  paginate,
} from './topicInsightsView.ts'
import type {
  TopicConsumerGroup,
  TopicMessageSearchResult,
  TopicMessageView,
} from './topicInsights.ts'

function group(overrides: Partial<TopicConsumerGroup> & { group_id: string }): TopicConsumerGroup {
  return {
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

const topic = 'orders'
const partition = 1
const committedOffset = 42
const messageOffset = 42

const scenarioGroups: TopicConsumerGroup[] = [
  group({
    group_id: 'billing-consumer',
    state: 'Stable',
    total_lag: 18,
    max_lag: 18,
    members: [
      {
        member_id: 'member-billing',
        client_id: 'billing-client',
        client_host: '10.0.0.2',
        assigned_partitions: [partition],
      },
    ],
    offsets: [
      {
        topic,
        partition,
        committed_offset: committedOffset,
        log_end_offset: 60,
        lag: 18,
        assigned: true,
      },
    ],
  }),
  group({
    group_id: 'report-consumer',
    state: 'Empty',
    topic_member_count: 0,
    total_lag: 0,
    offsets: [
      {
        topic,
        partition: 0,
        committed_offset: 10,
        log_end_offset: 10,
        lag: 0,
        assigned: false,
      },
    ],
  }),
]

test('排障场景 1：按 Lag 过滤排序，定位高 Lag Group 并查看 Partition 消费进度', () => {
  const ordered = filterSortTopicGroups(scenarioGroups, { sort: 'lag-desc', filter: 'has-lag' })
  assert.deepEqual(ordered.map((item) => item.group_id), ['billing-consumer'])
  const target = ordered[0]
  const offset = target.offsets.find((item) => item.partition === partition)
  assert.ok(offset)
  assert.equal(offsetProgressPercent(offset), 70)
  assert.equal(offset.committed_offset, committedOffset)
  assert.equal(offset.log_end_offset, 60)
})

test('排障场景 2：从消息 Partition 聚焦对应 Consumer Group 与 Committed Offset', () => {
  const focused = filterSortTopicGroups(scenarioGroups, {
    focusPartition: partition,
    onlyFocusPartition: true,
    sort: 'group-id',
  })
  assert.deepEqual(focused.map((item) => item.group_id), ['billing-consumer'])
  const offset = focused[0].offsets.find((item) => item.partition === partition)
  assert.equal(offset?.committed_offset, committedOffset)
  // 从消息 Offset 定位同一条消息时，状态应表达为 pending 且不宣称业务成功。
  const messageConsumer = {
    group_id: 'billing-consumer',
    state: 'Stable',
    simple_consumer_group: false,
    group_type: 'consumer',
    committed_offset: committedOffset,
    log_end_offset: 60,
    lag: 18,
    assigned: true,
    members: [],
    status: 'pending',
  }
  assert.equal(messageConsumerStatusLabel(messageConsumer.status), '提交位点等于该消息')
  const explanation = messageConsumerStatusExplanation(messageConsumer, messageOffset)
  assert.match(explanation, /尚未提交消费/)
  assert.ok(!explanation.includes('业务处理成功'))
})

test('排障场景 3：大量消息分页渲染、结果统计与快速 Offset 定位', () => {
  const messages: TopicMessageView[] = Array.from({ length: 125 }, (_, index) => ({
    topic,
    partition,
    offset: index,
    timestamp_ms: 1700000000000 + index,
    key: `order-${index}`,
    value: JSON.stringify({ orderId: index, status: 'PAID' }),
    headers: [{ key: 'trace-id', value: `trace-${index}` }],
  }))
  const result: TopicMessageSearchResult = {
    topic,
    offset_mode: 'latest',
    partitions: [partition],
    messages,
    scanned: 125,
    matched: 125,
    truncated: false,
    queried_at_ms: 1700000123456,
  }
  const stats = messageResultStats(result)
  assert.equal(stats.scanned, 125)
  assert.equal(stats.returned, 125)
  const paged = paginate(messages, 2, 50)
  assert.equal(paged.pageCount, 3)
  assert.equal(paged.items.length, 50)
  assert.equal(paged.items[0].offset, 50)
  const quickTarget = messages.find((item) => item.partition === partition && item.offset === messageOffset)
  assert.ok(quickTarget)
  assert.equal(quickTarget.offset, 42)
})

test('排障场景 4：消息详情格式化、Headers 展示与复制 JSON 保留真实字段', () => {
  const message = scenarioMessage()
  assert.equal(formatMessageField(message.key), '{\n  "orderId": 42\n}')
  assert.equal(
    formatMessageField(message.value),
    '{\n  "orderId": 42,\n  "status": "PAID"\n}',
  )
  assert.equal(formatMessageField('plain-text', true), 'plain-text')
  const copied = JSON.parse(buildMessageCopyPayload(message))
  assert.equal(copied.topic, topic)
  assert.equal(copied.partition, partition)
  assert.equal(copied.offset, messageOffset)
  assert.deepEqual(copied.headers, [{ key: 'trace-id', value: 'trace-42' }])
})

function scenarioMessage(): TopicMessageView {
  return {
    topic,
    partition,
    offset: messageOffset,
    timestamp_ms: 1700000000042,
    key: '{"orderId":42}',
    value: '{"orderId":42,"status":"PAID"}',
    headers: [{ key: 'trace-id', value: 'trace-42' }],
  }
}
