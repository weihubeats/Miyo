/**
 * Consumer Group 详情的纯聚合辅助：按 Topic 汇总 Lag、按 Partition 关联活跃成员。
 * 不依赖 Sidecar / RPC，便于单元测试与 UI 复用。
 */
import type { ConsumerGroupMember, ConsumerGroupOffset } from './groups'

export function groupPartitionKey(topic: string, partition: number): string {
  return `${topic}::${partition}`
}

export interface GroupTopicRollup {
  topic: string
  partition_count: number
  assigned_partition_count: number
  committed_partition_count: number
  unassigned_partition_count: number
  total_committed_offset: number
  total_log_end_offset: number
  total_lag: number
  max_lag: number
  progress_percent: number | null
}

export function progressPercent(committed?: number | null, logEnd?: number | null): number | null {
  if (committed === null || committed === undefined) return null
  if (logEnd === null || logEnd === undefined) return null
  if (logEnd <= 0) return null
  return Math.min(100, Math.max(0, (committed / logEnd) * 100))
}

/** 按 Topic 汇总分区 Offset / LEO / Lag（只读聚合，不修改原始数据）。 */
export function rollupOffsetsByTopic(offsets: ConsumerGroupOffset[]): GroupTopicRollup[] {
  const map = new Map<string, GroupTopicRollup>()
  for (const offset of offsets) {
    let row = map.get(offset.topic)
    if (!row) {
      row = {
        topic: offset.topic,
        partition_count: 0,
        assigned_partition_count: 0,
        committed_partition_count: 0,
        unassigned_partition_count: 0,
        total_committed_offset: 0,
        total_log_end_offset: 0,
        total_lag: 0,
        max_lag: 0,
        progress_percent: null,
      }
      map.set(offset.topic, row)
    }
    row.partition_count += 1
    if (offset.assigned) row.assigned_partition_count += 1
    else row.unassigned_partition_count += 1
    if (offset.committed_offset !== null && offset.committed_offset !== undefined) {
      row.committed_partition_count += 1
      row.total_committed_offset += offset.committed_offset
    }
    if (offset.log_end_offset !== null && offset.log_end_offset !== undefined) {
      row.total_log_end_offset += offset.log_end_offset
    }
    if (offset.lag !== null && offset.lag !== undefined) {
      row.total_lag += offset.lag
      row.max_lag = Math.max(row.max_lag, offset.lag)
    }
  }
  const rows = Array.from(map.values()).sort((a, b) => a.topic.localeCompare(b.topic))
  for (const row of rows) {
    row.progress_percent = row.total_log_end_offset > 0
      ? Math.min(100, Math.max(0, (row.total_committed_offset / row.total_log_end_offset) * 100))
      : null
  }
  return rows
}

/** 构建 `${topic}::${partition}` → 活跃成员的映射，供 Partition 排障关联使用。 */
export function buildPartitionMemberMap(
  members: ConsumerGroupMember[],
): Map<string, ConsumerGroupMember> {
  const map = new Map<string, ConsumerGroupMember>()
  for (const member of members) {
    for (const assigned of member.assigned_partitions) {
      map.set(groupPartitionKey(assigned.topic, assigned.partition), member)
    }
  }
  return map
}
