/**
 * Consumer Lag 历史趋势 API（只读 Kafka 采样 + 本地文件持久化）。
 *
 * 所有样本由 Sidecar 通过真实 Kafka Admin 只读接口产生；前端不生成、不插值、
 * 不伪造历史点。趋势分析仅对用户在 UI 中显式关注的 Group 生效。
 */
import { sidecarRequest } from './sidecar'
import type { LagSample } from './lagTrend'

export type { LagPartitionSample, LagSample } from './lagTrend'
export interface LagSampleStatus {
  at_ms: number
  ok: boolean
  sampled_groups: number
  failed_groups: number
  error?: string | null
}

export interface LagHistoryWatchData {
  connection_id: string
  watched_groups: string[]
  sample_interval_ms: number
  retention_ms: number
  saved: boolean
}

export interface LagTopicStats {
  topic: string
  partition_count: number
  current_lag: number
  max_lag: number
  delta_lag: number
  growth_per_min: number
}

export interface LagPartitionStats {
  topic: string
  partition: number
  current_lag: number
  max_lag: number
  delta_lag: number
  growth_per_min: number
  assigned: boolean
}

export interface LagHistoryStats {
  sample_count: number
  range_ms: number
  first_at_ms?: number | null
  last_at_ms?: number | null
  current_lag?: number | null
  max_lag: number
  min_lag: number
  delta_lag: number
  growth_per_min: number
  abnormal_growth: boolean
  growth_threshold_per_min: number
  point_growth_per_min: number[]
  topics: LagTopicStats[]
  partitions: LagPartitionStats[]
}

export interface LagHistoryGroupData {
  group_id: string
  samples: LagSample[]
  stats: LagHistoryStats
}

export interface LagHistoryGetData {
  connection_id: string
  watched_groups: string[]
  sample_interval_ms: number
  retention_ms: number
  last_sample?: LagSampleStatus | null
  consecutive_failures: number
  file_size_bytes: number
  storage_error?: string | null
  groups: LagHistoryGroupData[]
  queried_at_ms: number
}

export interface LagHistoryWatchInput {
  group_ids: string[]
  sample_interval_ms?: number
  retention_ms?: number
}

export async function watchLagHistory(
  connectionId: string,
  input: LagHistoryWatchInput,
): Promise<LagHistoryWatchData> {
  return sidecarRequest<LagHistoryWatchData>('lag_history_watch', {
    connection_id: connectionId,
    group_ids: input.group_ids,
    sample_interval_ms: input.sample_interval_ms ?? null,
    retention_ms: input.retention_ms ?? null,
  })
}

export async function getLagHistory(
  connectionId: string,
  options: { groupId?: string; rangeMs?: number } = {},
): Promise<LagHistoryGetData> {
  return sidecarRequest<LagHistoryGetData>('lag_history_get', {
    connection_id: connectionId,
    group_id: options.groupId ?? null,
    range_ms: options.rangeMs ?? null,
  })
}

export async function sampleLagNow(
  connectionId: string,
  groupId?: string,
): Promise<LagSampleStatus> {
  return sidecarRequest<LagSampleStatus>('lag_history_sample_now', {
    connection_id: connectionId,
    group_id: groupId ?? null,
  })
}

export async function clearLagHistory(
  connectionId: string,
  groupId?: string,
): Promise<{ cleared: boolean; connection_id: string }> {
  return sidecarRequest<{ cleared: boolean; connection_id: string }>('lag_history_clear', {
    connection_id: connectionId,
    group_id: groupId ?? null,
  })
}

export { buildLagChartPoints, formatBytes, formatDelta, formatGrowth, LAG_INTERVAL_OPTIONS, LAG_RANGE_OPTIONS, ABNORMAL_GROWTH_PER_MIN } from './lagTrend'
