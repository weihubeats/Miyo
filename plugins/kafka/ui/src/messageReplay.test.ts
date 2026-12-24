import assert from 'node:assert/strict'
import test from 'node:test'
import {
  REPLAY_WARNING,
  appendReplayRecord,
  buildReplayDraft,
  buildReplayProduceInput,
  createReplayRecord,
  normalizeReplayRecords,
  replayPreviewText,
  replaySourceFromMessage,
  replayTargetPartition,
} from './messageReplayCore.ts'
import type { TopicMessageView } from './topicInsights.ts'

const original: TopicMessageView = {
  topic: 'orders-source',
  partition: 3,
  offset: 42,
  timestamp_ms: 1_700_000_000_000,
  key: 'order-42',
  value: '{"amount":7,"status":"PAID"}',
  headers: [{ key: 'trace-id', value: 't-42' }],
}

test('回放草稿保留原始 Key / Value / Headers，目标 Topic 不默认原 Topic', () => {
  const source = replaySourceFromMessage(original, 'conn-1')
  const draft = buildReplayDraft(source, 1)
  assert.equal(draft.targetTopic, '')
  assert.notEqual(draft.targetTopic, source.topic)
  assert.equal(draft.useOriginalPartition, false)
  assert.equal(draft.format, 'json')
  assert.equal(draft.key, 'order-42')
  assert.equal(draft.value, '{"amount":7,"status":"PAID"}')
  assert.deepEqual(draft.headers, [{ key: 'trace-id', value: 't-42' }])
  assert.equal(replayTargetPartition(draft), null)
  assert.ok(replayPreviewText(draft).includes('orders-source'))
  assert.ok(replayPreviewText(draft).includes(REPLAY_WARNING))
})

test('选择原始 Partition 后 ProduceInput 复用现有发送参数结构', () => {
  const draft = buildReplayDraft(replaySourceFromMessage(original, 'conn-1'), 1)
  draft.targetTopic = 'orders-replay'
  draft.useOriginalPartition = true
  assert.equal(replayTargetPartition(draft), 3)
  const input = buildReplayProduceInput(draft, 'conn-1')
  assert.equal(input.connection_id, 'conn-1')
  assert.equal(input.topic, 'orders-replay')
  assert.equal(input.partition, 3)
  assert.equal(input.key, 'order-42')
  assert.deepEqual(input.headers, [{ key: 'trace-id', value: 't-42' }])
  assert.equal(input.value_format, 'json')
})

test('回放记录含来源、目标与新位点，并做上限与规范化', () => {
  const draft = buildReplayDraft(replaySourceFromMessage(original, 'conn-1'), 1)
  draft.targetTopic = 'orders-replay'
  const record = createReplayRecord(
    draft,
    {
      success: true,
      topic: 'orders-replay',
      partition: 3,
      offset: 99,
      duration_ms: 12,
    },
    '本地 Kafka',
  )
  assert.equal(record.source_topic, 'orders-source')
  assert.equal(record.source_partition, 3)
  assert.equal(record.source_offset, 42)
  assert.equal(record.source_connection_name, '本地 Kafka')
  assert.equal(record.target_topic, 'orders-replay')
  assert.equal(record.target_partition, null) // 请求由 Kafka 自动分配分区
  assert.equal(record.new_partition, 3) // 实际 Broker 返回的分区
  assert.equal(record.new_offset, 99)
  assert.equal(record.success, true)
  const normalized = normalizeReplayRecords([record, { invalid: true }])
  assert.equal(normalized.length, 1)
  assert.equal(normalized[0].id, record.id)
  assert.equal(appendReplayRecord([], record).length, 1)
})
