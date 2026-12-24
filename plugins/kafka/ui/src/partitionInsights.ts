/**
 * Partition 可观察性纯函数：只基于真实 Kafka Metadata 字段（leader / replicas / isr / error）
 * 做显式状态识别、对比、筛选与 Broker 展示。
 *
 * 注意：当前 rdkafka 0.40 的 MetadataPartition 不暴露 OfflineReplicas 字段，
 * 因此这里不会推断 Offline Replica，也不会把 ISR 少于 Replica 等同于 Offline Replica。
 */
import type { BrokerInfo } from './connections.ts'
import type { PartitionInfo } from './topics.ts'

export type PartitionIssueCode =
  | 'no_leader'
  | 'isr_incomplete'
  | 'replica_count_mismatch'
  | 'metadata_error'

export type PartitionFilterId =
  | 'all'
  | 'ok'
  | 'no_leader'
  | 'isr_incomplete'
  | 'replica_mismatch'
  | 'metadata_error'

export interface PartitionFilterOption {
  id: PartitionFilterId
  label: string
}

export const PARTITION_FILTERS: readonly PartitionFilterOption[] = Object.freeze([
  Object.freeze({ id: 'all', label: '全部' }),
  Object.freeze({ id: 'ok', label: '正常' }),
  Object.freeze({ id: 'no_leader', label: '无 Leader' }),
  Object.freeze({ id: 'isr_incomplete', label: 'ISR 不完整' }),
  Object.freeze({ id: 'replica_mismatch', label: 'Replica 数量不一致' }),
  Object.freeze({ id: 'metadata_error', label: '元数据异常' }),
] as const)

export const PARTITION_ISSUE_LABELS: Readonly<Record<PartitionIssueCode, string>> = Object.freeze({
  no_leader: 'Leader 不存在',
  isr_incomplete: 'ISR 少于 Replica',
  replica_count_mismatch: 'Replica 数量不一致',
  metadata_error: '元数据查询失败',
})

export const PARTITION_OFFLINE_NOTE =
  'ISR 少于 Replica 仅表示副本未在 ISR 中；当前 Sidecar 元数据不包含 OfflineReplicas 字段，界面不会将其判定为 Offline Replica。'

export interface BrokerChip {
  id: number
  /** 完整展示文案，如 `Broker 1 · 127.0.0.1:9092`。 */
  fullLabel: string
  /** 悬停/无障碍提示。 */
  title: string
  known: boolean
  broker: BrokerInfo | null
}

export interface ReplicaComparisonItem extends BrokerChip {
  inSync: boolean
}

export interface PartitionRowView {
  id: number
  leaderId: number | null
  leaderChip: BrokerChip | null
  leaderLabel: string
  replicaIds: number[]
  isrIds: number[]
  replicaChips: BrokerChip[]
  isrChips: BrokerChip[]
  replicaCount: number
  isrCount: number
  expectedReplicaCount: number
  issues: PartitionIssueCode[]
  issueLabels: string[]
  healthy: boolean
  error: string
  notInSyncReplicas: number[]
  notInSyncChips: BrokerChip[]
  isrNotInReplicas: BrokerChip[]
  replicaComparison: ReplicaComparisonItem[]
}

/**
 * Topic 的参考副本数：取各 Partition Replica 数量的众数（并列时取较大值），
 * 用于识别「Replica 数量不一致」。Kafka Metadata 没有独立的 Topic RF 字段，
 * 这里不伪造配置值，只描述多分区之间实际元数据是否一致。
 */
export function referenceReplicaCount(partitions: readonly PartitionInfo[]): number {
  if (!partitions.length) return 0
  const frequency = new Map<number, number>()
  for (const partition of partitions) {
    const count = partition.replicas?.length ?? 0
    frequency.set(count, (frequency.get(count) ?? 0) + 1)
  }
  let bestCount = 0
  let bestFrequency = -1
  for (const [count, freq] of frequency) {
    if (freq > bestFrequency || (freq === bestFrequency && count > bestCount)) {
      bestCount = count
      bestFrequency = freq
    }
  }
  return bestCount
}

export function brokerChip(id: number, brokerMap: ReadonlyMap<number, BrokerInfo>): BrokerChip {
  const broker = brokerMap.get(id) ?? null
  if (!broker) {
    return {
      id,
      fullLabel: `Broker ${id}`,
      title: `Broker ${id} · 当前元数据未返回该 Broker 信息（点击查看）`,
      known: false,
      broker: null,
    }
  }
  const address = `${broker.host}:${broker.port}`
  return {
    id,
    fullLabel: `Broker ${id} · ${address}`,
    title: `Broker ${id} · ${address}${broker.rack ? ` · rack ${broker.rack}` : ''}（点击查看）`,
    known: true,
    broker,
  }
}

export function evaluatePartitionIssues(
  partition: PartitionInfo,
  expectedReplicaCount: number,
): PartitionIssueCode[] {
  const issues: PartitionIssueCode[] = []
  const leader = partition.leader ?? null
  const replicas = partition.replicas ?? []
  const isr = partition.isr ?? []
  if (leader === null || leader < 0) issues.push('no_leader')
  if (isr.length < replicas.length) issues.push('isr_incomplete')
  if (replicas.length !== expectedReplicaCount) issues.push('replica_count_mismatch')
  if ((partition.error ?? '').trim()) issues.push('metadata_error')
  return issues
}

function buildPartitionRow(
  partition: PartitionInfo,
  brokerMap: ReadonlyMap<number, BrokerInfo>,
  expectedReplicaCount: number,
): PartitionRowView {
  const leaderId =
    partition.leader === null || partition.leader === undefined || partition.leader < 0
      ? null
      : partition.leader
  const replicaIds = [...(partition.replicas ?? [])]
  const isrIds = [...(partition.isr ?? [])]
  const replicaChips = replicaIds.map((id) => brokerChip(id, brokerMap))
  const isrChips = isrIds.map((id) => brokerChip(id, brokerMap))
  const notInSyncReplicas = replicaIds.filter((id) => !isrIds.includes(id))
  const isrNotInReplicas = isrIds.filter((id) => !replicaIds.includes(id))
  const issues = evaluatePartitionIssues(partition, expectedReplicaCount)
  return {
    id: partition.id,
    leaderId,
    leaderChip: leaderId === null ? null : brokerChip(leaderId, brokerMap),
    leaderLabel:
      leaderId === null
        ? '—（无 Leader）'
        : (brokerChip(leaderId, brokerMap).fullLabel ?? `Broker ${leaderId}`),
    replicaIds,
    isrIds,
    replicaChips,
    isrChips,
    replicaCount: replicaIds.length,
    isrCount: isrIds.length,
    expectedReplicaCount,
    issues,
    issueLabels: issues.map((code) => PARTITION_ISSUE_LABELS[code]),
    healthy: issues.length === 0,
    error: (partition.error ?? '').trim(),
    notInSyncReplicas,
    notInSyncChips: notInSyncReplicas.map((id) => brokerChip(id, brokerMap)),
    isrNotInReplicas: isrNotInReplicas.map((id) => brokerChip(id, brokerMap)),
    replicaComparison: replicaIds.map((id) => ({
      ...brokerChip(id, brokerMap),
      inSync: isrIds.includes(id),
    })),
  }
}

/** 生成 Partition 表格/抽屉的纯数据行；Broker Map 只构建一次，避免逐行重复查找。 */
export function buildPartitionRows(
  partitions: readonly PartitionInfo[],
  brokers: readonly BrokerInfo[] = [],
): PartitionRowView[] {
  const brokerMap = new Map<number, BrokerInfo>()
  for (const broker of brokers) brokerMap.set(broker.id, broker)
  const expectedReplicaCount = referenceReplicaCount(partitions)
  return partitions
    .slice()
    .sort((a, b) => a.id - b.id)
    .map((partition) => buildPartitionRow(partition, brokerMap, expectedReplicaCount))
}

export function partitionMatchesFilter(row: PartitionRowView, filter: PartitionFilterId): boolean {
  switch (filter) {
    case 'all':
      return true
    case 'ok':
      return row.healthy
    case 'no_leader':
      return row.issues.includes('no_leader')
    case 'isr_incomplete':
      return row.issues.includes('isr_incomplete')
    case 'replica_mismatch':
      return row.issues.includes('replica_count_mismatch')
    case 'metadata_error':
      return row.issues.includes('metadata_error')
    default:
      return true
  }
}

export function filterPartitionRows(
  rows: readonly PartitionRowView[],
  filter: PartitionFilterId,
): PartitionRowView[] {
  if (filter === 'all') return rows.slice()
  return rows.filter((row) => partitionMatchesFilter(row, filter))
}

export function countPartitionsByFilter(
  rows: readonly PartitionRowView[],
): Record<PartitionFilterId, number> {
  const counts: Record<PartitionFilterId, number> = {
    all: rows.length,
    ok: 0,
    no_leader: 0,
    isr_incomplete: 0,
    replica_mismatch: 0,
    metadata_error: 0,
  }
  for (const row of rows) {
    if (row.healthy) counts.ok += 1
    for (const issue of row.issues) {
      if (issue === 'no_leader') counts.no_leader += 1
      else if (issue === 'isr_incomplete') counts.isr_incomplete += 1
      else if (issue === 'replica_count_mismatch') counts.replica_mismatch += 1
      else if (issue === 'metadata_error') counts.metadata_error += 1
    }
  }
  return counts
}
