import assert from 'node:assert/strict'
import test from 'node:test'
import {
  buildPartitionMemberMap,
  groupPartitionKey,
  progressPercent,
  rollupOffsetsByTopic,
} from './groupAggregates.ts'
import type { ConsumerGroupMember, ConsumerGroupOffset } from './groups.ts'

test('rollupOffsetsByTopic 按 Topic 聚合 Committed / LEO / Lag 与分配数', () => {
  const offsets: ConsumerGroupOffset[] = [
    { topic: 'orders', partition: 0, committed_offset: 10, log_end_offset: 15, lag: 5, assigned: true },
    { topic: 'orders', partition: 1, committed_offset: 20, log_end_offset: 20, lag: 0, assigned: false },
    { topic: 'payments', partition: 0, committed_offset: null, log_end_offset: 7, lag: null, assigned: true },
  ]
  const rows = rollupOffsetsByTopic(offsets)
  assert.deepEqual(rows.map((row) => row.topic), ['orders', 'payments'])
  assert.equal(rows[0].partition_count, 2)
  assert.equal(rows[0].assigned_partition_count, 1)
  assert.equal(rows[0].unassigned_partition_count, 1)
  assert.equal(rows[0].committed_partition_count, 2)
  assert.equal(rows[0].total_committed_offset, 30)
  assert.equal(rows[0].total_log_end_offset, 35)
  assert.equal(rows[0].total_lag, 5)
  assert.equal(rows[0].max_lag, 5)
  assert.ok(Math.abs((rows[0].progress_percent ?? 0) - 30 / 35 * 100) < 0.001)
  assert.equal(rows[1].committed_partition_count, 0)
  assert.equal(rows[1].total_lag, 0)
  assert.equal(rows[1].progress_percent, 0)
})

test('buildPartitionMemberMap 按 topic + partition 关联活跃成员', () => {
  const members: ConsumerGroupMember[] = [
    {
      member_id: 'm-1',
      client_id: 'worker-a',
      client_host: '/10.0.0.1',
      assigned_partitions: [
        { topic: 'orders', partition: 0 },
        { topic: 'orders', partition: 1 },
      ],
    },
    {
      member_id: 'm-2',
      client_id: 'worker-b',
      client_host: '/10.0.0.2',
      assigned_partitions: [{ topic: 'payments', partition: 0 }],
    },
  ]
  const map = buildPartitionMemberMap(members)
  assert.equal(map.get(groupPartitionKey('orders', 1))?.client_id, 'worker-a')
  assert.equal(map.get(groupPartitionKey('payments', 0))?.client_id, 'worker-b')
  assert.equal(map.get(groupPartitionKey('orders', 2)), undefined)
  assert.equal(map.get(groupPartitionKey('payments', 1)), undefined)
})

test('progressPercent 在无有效 LEO 时返回 null', () => {
  assert.equal(progressPercent(5, 10), 50)
  assert.equal(progressPercent(5, 0), null)
  assert.equal(progressPercent(null, 10), null)
  assert.equal(progressPercent(12, 10), 100)
})
