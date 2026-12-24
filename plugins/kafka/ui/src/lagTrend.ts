/**
 * Lag 趋势图的纯辅助（不依赖 Sidecar / RPC，便于单元测试）。
 */
export interface LagPartitionSample {
  topic: string
  partition: number
  committed_offset?: number | null
  log_end_offset?: number | null
  lag?: number | null
  assigned: boolean
}

export interface LagSample {
  at_ms: number
  total_lag: number
  max_lag: number
  lagging_partition_count: number
  unassigned_partition_count: number
  member_count: number
  state: string
  partitions: LagPartitionSample[]
}

export interface LagChartPoint {
  atMs: number
  totalLag: number
  growthPerMin: number
  /** 该点相对前一点的增长速率超过阈值时标为异常增长。 */
  abnormal: boolean
}

/** 与后端 ABNORMAL_GROWTH_PER_MIN 保持一致。 */
export const ABNORMAL_GROWTH_PER_MIN = 60

/** 将真实采样序列转换为图表点；异常增长判定阈值与后端保持一致。 */
export function buildLagChartPoints(
  samples: LagSample[],
  thresholdPerMin = ABNORMAL_GROWTH_PER_MIN,
): LagChartPoint[] {
  return samples.map((sample, index) => {
    if (index === 0) {
      return { atMs: sample.at_ms, totalLag: sample.total_lag, growthPerMin: 0, abnormal: false }
    }
    const prev = samples[index - 1]
    const dt = Math.max(1, sample.at_ms - prev.at_ms)
    const growth = (sample.total_lag - prev.total_lag) * 60_000 / dt
    return {
      atMs: sample.at_ms,
      totalLag: sample.total_lag,
      growthPerMin: growth,
      abnormal: growth >= thresholdPerMin && sample.total_lag > prev.total_lag,
    }
  })
}

export function formatGrowth(growthPerMin: number): string {
  if (!Number.isFinite(growthPerMin)) return '—'
  const rounded = Math.round(growthPerMin * 10) / 10
  if (rounded > 0) return `+${rounded.toLocaleString()} / 分`
  return `${rounded.toLocaleString()} / 分`
}

export function formatDelta(delta: number): string {
  if (delta > 0) return `+${delta.toLocaleString()}`
  return delta.toLocaleString()
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B'
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KiB`
  return `${(bytes / 1024 / 1024).toFixed(2)} MiB`
}

export const LAG_RANGE_OPTIONS = [
  { value: 15 * 60 * 1000, label: '最近 15 分钟' },
  { value: 60 * 60 * 1000, label: '最近 1 小时' },
  { value: 6 * 60 * 60 * 1000, label: '最近 6 小时' },
  { value: 24 * 60 * 60 * 1000, label: '最近 24 小时' },
] as const

export const LAG_INTERVAL_OPTIONS = [
  { value: 10_000, label: '10 秒' },
  { value: 30_000, label: '30 秒（默认）' },
  { value: 60_000, label: '1 分钟' },
  { value: 300_000, label: '5 分钟' },
] as const
