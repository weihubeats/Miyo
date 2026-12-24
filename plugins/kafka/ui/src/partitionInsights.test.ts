import assert from 'node:assert/strict'
import test from 'node:test'
import {
  PARTITION_FILTERS,
  PARTITION_ISSUE_LABELS,
  PARTITION_OFFLINE_NOTE,
  buildPartitionRows,
  countPartitionsByFilter,
  evaluatePartitionIssues,
  filterPartitionRows,
  referenceReplicaCount,
} from './partitionInsights.ts'
import type { BrokerInfo } from './connections.ts'
import type { PartitionInfo } from './topics.ts'

function partition(overrides: Partial<PartitionInfo> & { id: number }): PartitionInfo {
  return {
    leader: 1,
    replicas: [1, 2, 3],
    isr: [1, 2, 3],
    ...overrides,
  }
}

const brokers: BrokerInfo[] = [
  { id: 1, host: 'kafka-1', port: 9092, rack: 'az-a', simulated: false },
  { id: 2, host: 'kafka-2', port: 9092, rack: 'az-b', simulated: false },
  { id: 3, host: 'kafka-3', port: 9092, simulated: false },
]

test('参考副本数取众数并在并列时取较大值，空列表返回 0', () => {
  assert.equal(referenceReplicaCount([]), 0)
  assert.equal(
    referenceReplicaCount([
      partition({ id: 0, replicas: [1, 2, 3] }),
      partition({ id: 1, replicas: [1, 2, 3] }),
      partition({ id: 2, replicas: [1, 2] }),
    ]),
    3,
  )
  assert.equal(
    referenceReplicaCount([
      partition({ id: 0, replicas: [1, 2] }),
      partition({ id: 1, replicas: [1, 2, 3] }),
    ]),
    3,
  )
  assert.equal(
    referenceReplicaCount([
      partition({ id: 0, replicas: [1, 2] }),
      partition({ id: 1, replicas: [1, 2, 3] }),
      partition({ id: 2, replicas: [1, 2, 3] }),
    ]),
    3,
  )
})

test('明确识别无 Leader、ISR 少于 Replica、Replica 数量不一致与元数据查询失败', () => {
  assert.deepEqual(evaluatePartitionIssues(partition({ id: 0 }), 3), [])
  assert.deepEqual(evaluatePartitionIssues(partition({ id: 0, leader: null }), 3), [
    'no_leader',
  ])
  assert.deepEqual(
    evaluatePartitionIssues(partition({ id: 0, isr: [1] }), 3),
    ['isr_incomplete'],
  )
  assert.deepEqual(
    evaluatePartitionIssues(partition({ id: 0, replicas: [1, 2], isr: [1] }), 3),
    ['isr_incomplete', 'replica_count_mismatch'],
  )
  assert.deepEqual(
    evaluatePartitionIssues(partition({ id: 0, error: 'LEADER_NOT_AVAILABLE' }), 3),
    ['metadata_error'],
  )
  assert.deepEqual(
    evaluatePartitionIssues(
      partition({ id: 0, leader: null, replicas: [1, 2], isr: [], error: 'UNKNOWN' }),
      3,
    ),
    ['no_leader', 'isr_incomplete', 'replica_count_mismatch', 'metadata_error'],
  )
  assert.equal(PARTITION_ISSUE_LABELS.no_leader, 'Leader 不存在')
  assert.equal(PARTITION_ISSUE_LABELS.isr_incomplete, 'ISR 少于 Replica')
  assert.equal(PARTITION_ISSUE_LABELS.replica_count_mismatch, 'Replica 数量不一致')
  assert.equal(PARTITION_ISSUE_LABELS.metadata_error, '元数据查询失败')
  for (const label of Object.values(PARTITION_ISSUE_LABELS)) {
    assert.ok(!/offline/i.test(label), `不得将普通状态标记为 Offline Replica：${label}`)
  }
  assert.match(PARTITION_OFFLINE_NOTE, /OfflineReplica|Offline Replica/)
})

test('Partition 行生成 Broker 信息、Replica/ISR 对比且不伪造离线状态', () => {
  const rows = buildPartitionRows(
    [
      partition({ id: 0 }),
      partition({ id: 1, leader: 2, replicas: [1, 2, 3, 9], isr: [1, 2, 9] }),
      partition({ id: 2, leader: null, replicas: [1, 2, 3], isr: [1, 2, 3], error: 'BOOM' }),
    ],
    brokers,
  )
  assert.deepEqual(rows.map((row) => row.id), [0, 1, 2])
  const healthy = rows[0]
  assert.equal(healthy.healthy, true)
  assert.equal(healthy.replicaCount, 3)
  assert.equal(healthy.isrCount, 3)
  assert.equal(healthy.leaderLabel, 'Broker 1 · kafka-1:9092')
  assert.equal(healthy.leaderChip?.known, true)
  assert.equal(healthy.replicaChips[0].fullLabel, 'Broker 1 · kafka-1:9092')
  assert.equal(healthy.replicaChips[0].title.includes('rack az-a'), true)
  assert.deepEqual(
    healthy.replicaComparison.map((item) => [item.id, item.inSync]),
    [
      [1, true],
      [2, true],
      [3, true],
    ],
  )

  const mismatch = rows[1]
  assert.deepEqual(mismatch.issues, ['isr_incomplete', 'replica_count_mismatch'])
  assert.deepEqual(mismatch.notInSyncReplicas, [3])
  assert.equal(mismatch.notInSyncChips[0].id, 3)
  const unknown = mismatch.replicaChips.find((chip) => chip.id === 9)
  assert.equal(unknown?.known, false)
  assert.match(unknown?.title ?? '', /未返回该 Broker 信息/)
  assert.equal(mismatch.replicaComparison.find((item) => item.id === 9)?.inSync, true)

  const noLeader = rows[2]
  assert.deepEqual(noLeader.issues, ['no_leader', 'metadata_error'])
  assert.equal(noLeader.leaderId, null)
  assert.equal(noLeader.leaderLabel, '—（无 Leader）')
  assert.equal(noLeader.error, 'BOOM')
})

test('Replica 与 ISR 对比覆盖 ISR 中存在但不在 Replica 列表的异常数据', () => {
  const [row] = buildPartitionRows(
    [partition({ id: 0, replicas: [1, 2], isr: [1, 2, 3] })],
    brokers,
  )
  // 参考副本数为 2，isr 长度大于 replicas，不误报 isr_incomplete
  assert.equal(row.issues.includes('isr_incomplete'), false)
  assert.deepEqual(
    row.isrNotInReplicas.map((chip) => chip.id),
    [3],
  )
  assert.equal(row.isrNotInReplicas[0].fullLabel, 'Broker 3 · kafka-3:9092')
})

test('Partition 筛选覆盖全部/正常/无 Leader/ISR 不完整/Replica 不一致/元数据异常', () => {
  assert.deepEqual(
    PARTITION_FILTERS.map((item) => item.label),
    ['全部', '正常', '无 Leader', 'ISR 不完整', 'Replica 数量不一致', '元数据异常'],
  )
  const rows = buildPartitionRows(
    [
      partition({ id: 0 }),
      partition({ id: 1, leader: null }),
      partition({ id: 2, isr: [1] }),
      partition({ id: 3, replicas: [1, 2], isr: [1, 2] }),
      partition({ id: 4, error: 'METADATA_ERROR' }),
    ],
    brokers,
  )
  const ids = (filter: Parameters<typeof filterPartitionRows>[1]) =>
    filterPartitionRows(rows, filter).map((row) => row.id)
  assert.deepEqual(ids('all'), [0, 1, 2, 3, 4])
  assert.deepEqual(ids('ok'), [0])
  assert.deepEqual(ids('no_leader'), [1])
  assert.deepEqual(ids('isr_incomplete'), [2])
  assert.deepEqual(ids('replica_mismatch'), [3])
  assert.deepEqual(ids('metadata_error'), [4])
  assert.deepEqual(countPartitionsByFilter(rows), {
    all: 5,
    ok: 1,
    no_leader: 1,
    isr_incomplete: 1,
    replica_mismatch: 1,
    metadata_error: 1,
  })
})

test('31 项与大量 Partition 构建性能，Broker 映射不逐行重建', () => {
  const partitions: PartitionInfo[] = []
  for (let i = 0; i < 1000; i += 1) {
    partitions.push(
      partition({
        id: i,
        leader: i % 97 === 0 ? null : (i % 3) + 1,
        replicas: i % 11 === 0 ? [1, 2] : [1, 2, 3],
        isr: i % 13 === 0 ? [1] : [1, 2, 3],
        error: i % 101 === 0 ? 'METADATA_ERROR' : undefined,
      }),
    )
  }
  const started = performance.now()
  const rows31 = buildPartitionRows(partitions.slice(0, 31), brokers)
  const rowsAll = buildPartitionRows(partitions, brokers)
  const filtered = filterPartitionRows(rowsAll, 'isr_incomplete')
  const elapsed = performance.now() - started
  assert.equal(rows31.length, 31)
  assert.equal(rowsAll.length, 1000)
  assert.ok(filtered.length > 0)
  assert.ok(elapsed < 200, `Partition 行构建耗时过高：${elapsed.toFixed(2)}ms`)
  assert.equal(rowsAll[0].replicaChips[0].broker, brokers[0])
})
