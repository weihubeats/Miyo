/**
 * Consumer Group 只读查询 API：列表、状态、成员、分配、提交 Offset、LEO 与 Lag。
 * 不包含任何 Offset 重置、提交或 Group 删除调用。
 */
import { sidecarRequest } from './sidecar'

export interface ConsumerGroupSummary {
  group_id: string
  state: string
  simple_consumer_group: boolean
  group_type: string
  simulated?: boolean
}

export interface ConsumerGroupListResult {
  groups: ConsumerGroupSummary[]
  simulated: boolean
  queried_at_ms: number
}

export interface ConsumerGroupCoordinator {
  id: number
  host: string
  port: number
  rack?: string | null
}

export interface ConsumerGroupMemberPartition {
  topic: string
  partition: number
}

export interface ConsumerGroupMember {
  member_id: string
  client_id: string
  client_host: string
  group_instance_id?: string | null
  assigned_partitions: ConsumerGroupMemberPartition[]
}

export interface ConsumerGroupOffset {
  topic: string
  partition: number
  committed_offset?: number | null
  log_end_offset?: number | null
  lag?: number | null
  assigned: boolean
  error?: string | null
}

export interface ConsumerGroupSummaryStats {
  member_count: number
  partition_count: number
  assigned_partition_count: number
  committed_partition_count: number
  total_committed_offset: number
  total_log_end_offset: number
  total_lag: number
  progress_percent?: number | null
}

export interface ConsumerGroupDetailResult {
  group_id: string
  state: string
  simple_consumer_group: boolean
  group_type: string
  partition_assignor?: string | null
  coordinator?: ConsumerGroupCoordinator | null
  members: ConsumerGroupMember[]
  offsets: ConsumerGroupOffset[]
  summary: ConsumerGroupSummaryStats
  simulated: boolean
  queried_at_ms: number
}

export async function listConsumerGroups(connectionId: string): Promise<ConsumerGroupListResult> {
  return sidecarRequest<ConsumerGroupListResult>('consumer_group_list', {
    connection_id: connectionId,
  })
}

export async function getConsumerGroupDetail(
  connectionId: string,
  groupId: string,
): Promise<ConsumerGroupDetailResult> {
  return sidecarRequest<ConsumerGroupDetailResult>('consumer_group_detail', {
    connection_id: connectionId,
    group_id: groupId,
  })
}

export function groupStateLabel(state: string): string {
  switch (state.toLowerCase()) {
    case 'stable':
      return 'Stable（稳定）'
    case 'empty':
      return 'Empty（空闲）'
    case 'preparingrebalance':
      return 'PreparingRebalance（准备重平衡）'
    case 'completingrebalance':
      return 'CompletingRebalance（完成重平衡）'
    case 'dead':
      return 'Dead（已失效）'
    case 'unknown':
      return 'Unknown（未知）'
    default:
      return state || 'Unknown'
  }
}

export function groupStateClass(state: string): string {
  switch (state.toLowerCase()) {
    case 'stable':
      return 'ok'
    case 'preparingrebalance':
    case 'completingrebalance':
      return 'warn'
    case 'dead':
      return 'error'
    default:
      return 'idle'
  }
}

export function groupTypeLabel(groupType: string): string {
  switch (groupType.toLowerCase()) {
    case 'consumer':
      return 'Consumer'
    case 'classic':
      return 'Classic'
    default:
      return groupType || 'Unknown'
  }
}

export function partitionLabel(partition: ConsumerGroupMemberPartition): string {
  return `${partition.topic}[${partition.partition}]`
}

export function progressPercent(committed?: number | null, logEnd?: number | null): number | null {
  if (committed === null || committed === undefined) return null
  if (logEnd === null || logEnd === undefined) return null
  if (logEnd <= 0) return null
  return Math.min(100, Math.max(0, (committed / logEnd) * 100))
}
