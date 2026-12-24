/**
 * Consumer Group 排障诊断：严格区分「实时状态」与「历史推断」。
 *
 * 实时状态来自单次 Kafka Admin 查询（State、成员分配、分区活跃消费者）；
 * 历史推断（Lag 持续增加）仅在积累足够的定时/手动采样后才允许给出，
 * 绝不凭一次查询认定消费故障。
 */
import type { ConsumerGroupLagSummary } from './groups'

export type DiagnosticSource = 'realtime' | 'historical'
export type DiagnosticTone = 'error' | 'warning' | 'info'
export type DiagnosticKind =
  | 'dead'
  | 'preparing_rebalance'
  | 'completing_rebalance'
  | 'unassigned_partition'
  | 'lag_growing'

export interface DiagnosticSignal {
  kind: DiagnosticKind
  source: DiagnosticSource
  tone: DiagnosticTone
  label: string
  detail: string
}

export interface LagSample {
  /** 采样落入本地存储的时间（毫秒）。 */
  atMs: number
  /** Kafka 返回的查询时间，用于去重同一轮查询。 */
  queriedAtMs: number
  totalLag: number
}

export interface LagTrend {
  status: 'growing' | 'stable' | 'insufficient'
  sampleCount: number
  windowMs: number
  delta: number
  fromLag: number
  toLag: number
}

export interface GroupDiagnostics {
  signals: DiagnosticSignal[]
  realtimeSignals: DiagnosticSignal[]
  historicalSignals: DiagnosticSignal[]
  abnormal: boolean
  lagTrend: LagTrend
}

/** 认定「Lag 持续增加」所需的最少采样数（>=3 次即至少 2 个连续增长区间）。 */
export const LAG_TREND_MIN_SAMPLES = 3
/** 历史采样有效窗口：30 分钟。 */
export const LAG_SAMPLE_TTL_MS = 30 * 60 * 1000
/** 单个 Group 最多保留的采样数，防止长时间运行内存增长。 */
export const LAG_SAMPLE_MAX_PER_GROUP = 60

export function lagSampleKey(connectionId: string, groupId: string): string {
  return `${connectionId}::${groupId}`
}

/** 写入一轮 Group 概览采样；同一 queriedAtMs 不重复记录，过期/超额自动裁剪。 */
export function recordLagSamples(
  store: Map<string, LagSample[]>,
  connectionId: string,
  groups: ConsumerGroupLagSummary[],
  queriedAtMs: number,
  nowMs = Date.now(),
): void {
  if (!connectionId || !queriedAtMs) return
  for (const group of groups) {
    const key = lagSampleKey(connectionId, group.group_id)
    const existing = (store.get(key) ?? []).filter(
      (sample) =>
        sample.queriedAtMs !== queriedAtMs &&
        nowMs - sample.atMs <= LAG_SAMPLE_TTL_MS,
    )
    existing.push({ atMs: nowMs, queriedAtMs, totalLag: group.total_lag })
    existing.sort((a, b) => a.queriedAtMs - b.queriedAtMs || a.atMs - b.atMs)
    const trimmed = existing.slice(-LAG_SAMPLE_MAX_PER_GROUP)
    if (trimmed.length) store.set(key, trimmed)
    else store.delete(key)
  }
}

/** 分析 Lag 趋势；采样不足时明确返回 insufficient，不给出任何增长结论。 */
export function analyzeLagTrend(samples: LagSample[], nowMs = Date.now()): LagTrend {
  const valid = samples
    .filter((sample) => nowMs - sample.atMs <= LAG_SAMPLE_TTL_MS)
    .slice()
    .sort((a, b) => a.queriedAtMs - b.queriedAtMs || a.atMs - b.atMs)
    .filter((sample, index, arr) => index === 0 || sample.queriedAtMs !== arr[index - 1].queriedAtMs)

  if (valid.length < LAG_TREND_MIN_SAMPLES) {
    return {
      status: 'insufficient',
      sampleCount: valid.length,
      windowMs: 0,
      delta: 0,
      fromLag: valid[0]?.totalLag ?? 0,
      toLag: valid[valid.length - 1]?.totalLag ?? 0,
    }
  }

  // 以最近 N 次采样判断「持续」：要求每个相邻区间都严格增长，且最新 Lag > 0。
  const recent = valid.slice(-LAG_SAMPLE_MAX_PER_GROUP)
  const from = recent[0]
  const to = recent[recent.length - 1]
  let growing = to.totalLag > 0
  for (let i = 1; i < recent.length; i += 1) {
    if (recent[i].totalLag <= recent[i - 1].totalLag) {
      growing = false
      break
    }
  }
  return {
    status: growing ? 'growing' : 'stable',
    sampleCount: recent.length,
    windowMs: Math.max(0, to.atMs - from.atMs),
    delta: to.totalLag - from.totalLag,
    fromLag: from.totalLag,
    toLag: to.totalLag,
  }
}

export function formatDuration(ms: number): string {
  if (ms <= 0) return '不足 1 秒'
  const seconds = Math.floor(ms / 1000)
  if (seconds < 60) return `${seconds} 秒`
  const minutes = Math.floor(seconds / 60)
  if (minutes < 60) return `${minutes} 分 ${seconds % 60} 秒`
  return `${Math.floor(minutes / 60)} 小时 ${minutes % 60} 分`
}

/** 状态机级别的实时异常；历史推断由 Lag 采样单独附加。 */
export function realtimeStateSignal(state: string): DiagnosticSignal | null {
  switch (state.toLowerCase()) {
    case 'dead':
      return {
        kind: 'dead',
        source: 'realtime',
        tone: 'error',
        label: 'Dead（已失效）',
        detail: 'Group 当前状态为 Dead，Broker 已不再维护其成员关系；已提交 Offset 仍可只读查看。',
      }
    case 'preparingrebalance':
      return {
        kind: 'preparing_rebalance',
        source: 'realtime',
        tone: 'warning',
        label: 'PreparingRebalance（准备重平衡）',
        detail: '成员正在变化，Kafka 即将重新分配分区，消费可能短暂停顿。',
      }
    case 'completingrebalance':
      return {
        kind: 'completing_rebalance',
        source: 'realtime',
        tone: 'warning',
        label: 'CompletingRebalance（完成重平衡）',
        detail: '成员已进入重平衡末段，等待分区分配结果生效。',
      }
    default:
      return null
  }
}

/** 综合实时状态与历史采样生成诊断；两者分别归类，不混为一谈。 */
export function diagnoseGroup(
  summary: ConsumerGroupLagSummary,
  samples: LagSample[],
  nowMs = Date.now(),
): GroupDiagnostics {
  const realtimeSignals: DiagnosticSignal[] = []
  const stateSignal = realtimeStateSignal(summary.state)
  if (stateSignal) realtimeSignals.push(stateSignal)

  if (summary.unassigned_partition_count > 0) {
    const count = summary.unassigned_partition_count
    const empty = summary.state.toLowerCase() === 'empty'
    realtimeSignals.push({
      kind: 'unassigned_partition',
      source: 'realtime',
      tone: empty ? 'info' : 'warning',
      label: `Partition 无活跃消费者（${count}）`,
      detail: empty
        ? '当前 Group 无活跃成员，已提交分区处于空闲状态；这属于实时状态，不代表历史消费一定失败。'
        : '存在已提交或已分配记录但当前没有活跃成员消费的 Partition，请到 Partition 区域逐个排查。',
    })
  }

  const lagTrend = analyzeLagTrend(samples, nowMs)
  const historicalSignals: DiagnosticSignal[] = []
  if (lagTrend.status === 'growing') {
    historicalSignals.push({
      kind: 'lag_growing',
      source: 'historical',
      tone: 'warning',
      label: 'Lag 持续增加（历史推断）',
      detail: `基于 ${lagTrend.sampleCount} 次采样、跨度 ${formatDuration(lagTrend.windowMs)}：Total Lag 从 ${lagTrend.fromLag.toLocaleString()} 增至 ${lagTrend.toLag.toLocaleString()}（+${lagTrend.delta.toLocaleString()}）。这是历史趋势推断，需结合业务吞吐与写入速率判断。`,
    })
  }

  return {
    signals: [...realtimeSignals, ...historicalSignals],
    realtimeSignals,
    historicalSignals,
    abnormal: realtimeSignals.length > 0 || historicalSignals.length > 0,
    lagTrend,
  }
}

export type GroupSortMode = 'lag-desc' | 'lag-asc' | 'members-desc' | 'name'

export interface GroupListFilters {
  query: string
  states: string[]
  onlyAbnormal: boolean
  onlyFavorite: boolean
  favorites: Set<string>
  sort: GroupSortMode
}

export function filterGroups(
  groups: ConsumerGroupLagSummary[],
  diagnosticsByGroup: Map<string, GroupDiagnostics>,
  filters: GroupListFilters,
): ConsumerGroupLagSummary[] {
  const query = filters.query.trim().toLowerCase()
  const stateSet = new Set(filters.states.map((state) => state.toLowerCase()))
  const result = groups
    .filter((group) => {
      if (query) {
        const haystack = `${group.group_id} ${group.state} ${group.group_type}`.toLowerCase()
        if (!haystack.includes(query)) return false
      }
      if (stateSet.size && !stateSet.has(group.state.toLowerCase())) return false
      if (filters.onlyFavorite && !filters.favorites.has(group.group_id)) return false
      if (filters.onlyAbnormal && !diagnosticsByGroup.get(group.group_id)?.abnormal) return false
      return true
    })
    .slice()
  result.sort((a, b) => {
    switch (filters.sort) {
      case 'lag-asc':
        return a.total_lag - b.total_lag || a.group_id.localeCompare(b.group_id)
      case 'members-desc':
        return b.member_count - a.member_count || a.group_id.localeCompare(b.group_id)
      case 'name':
        return a.group_id.localeCompare(b.group_id)
      case 'lag-desc':
      default:
        return b.total_lag - a.total_lag || a.group_id.localeCompare(b.group_id)
    }
  })
  return result
}
