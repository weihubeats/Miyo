/**
 * Consumer Group 列表渐进加载的纯函数：分批切分与概览合并。
 * 与 UI / 网络解耦，便于验证大集群分批、部分失败与增量重试行为。
 */
import { fuzzyMatchScore } from './fuzzy.ts'
import type { ConsumerGroupLagSummary, ConsumerGroupOverviewResult } from './groups.ts'

export const GROUP_OVERVIEW_BATCH_SIZE = 100
export const GROUP_LIST_PAGE_SIZE = 50
export type GroupListSort = 'name' | 'lag-desc' | 'lag-asc' | 'members-desc'

export interface GroupListFilterOptions {
  /** 仅对 Group ID 做模糊匹配（大小写不敏感，子串优先，其次子序列）。 */
  query: string
  /** Kafka 实际返回的状态，空数组表示全部。 */
  states: readonly string[]
  sort: GroupListSort
}

/** 按 Group ID 模糊搜索 + Kafka 真实状态过滤；不生成或推断任何状态。 */
export function filterGroupListRows(
  rows: readonly ConsumerGroupLagSummary[],
  options: GroupListFilterOptions,
): ConsumerGroupLagSummary[] {
  const query = options.query.trim().toLowerCase()
  const states = new Set(options.states.map((state) => state.toLowerCase()))
  return rows.filter((row) => {
    if (query && fuzzyMatchScore(row.group_id, query) < 0) return false
    if (states.size && !states.has(row.state.toLowerCase())) return false
    return true
  })
}

/**
 * 列表排序：按 Lag / 成员数排序时，已加载概览的 Group 排在未加载之前，
 * 未加载行按 Group ID 排序且 UI 显示「—」，避免用 0 伪装真实数据。
 */
export function sortGroupListRows(
  rows: readonly ConsumerGroupLagSummary[],
  sort: GroupListSort,
): ConsumerGroupLagSummary[] {
  const result = rows.slice()
  result.sort((a, b) => {
    const aMissing = Boolean(a.overview_missing || a.error)
    const bMissing = Boolean(b.overview_missing || b.error)
    if (sort === 'lag-desc' || sort === 'lag-asc' || sort === 'members-desc') {
      if (aMissing !== bMissing) return aMissing ? 1 : -1
      if (!aMissing && !bMissing) {
        const diff =
          sort === 'members-desc'
            ? b.member_count - a.member_count
            : sort === 'lag-asc'
              ? a.total_lag - b.total_lag
              : b.total_lag - a.total_lag
        if (diff !== 0) return diff
      }
      return a.group_id.localeCompare(b.group_id)
    }
    return a.group_id.localeCompare(b.group_id)
  })
  return result
}

export function paginateGroupRows<T>(
  rows: readonly T[],
  page: number,
  pageSize = GROUP_LIST_PAGE_SIZE,
): { items: T[]; page: number; pageCount: number; total: number } {
  const total = rows.length
  const pageCount = Math.max(1, Math.ceil(total / pageSize))
  const safePage = Math.min(pageCount, Math.max(1, page))
  const start = (safePage - 1) * pageSize
  return { items: rows.slice(start, start + pageSize), page: safePage, pageCount, total }
}

export function chunkGroupIds(
  groupIds: readonly string[],
  batchSize = GROUP_OVERVIEW_BATCH_SIZE,
): string[][] {
  const size = Math.max(1, Math.floor(batchSize))
  const batches: string[][] = []
  for (let index = 0; index < groupIds.length; index += size) {
    batches.push(groupIds.slice(index, index + size))
  }
  return batches
}

export interface MergeOverviewOptions {
  /** 与现有概览合并（增量重试失败 Group）；false 表示替换为新一轮结果。 */
  merge: boolean
  totalGroupCount?: number
  queriedAtMs?: number
}

export function mergeOverviewGroups(
  previous: ConsumerGroupOverviewResult | null,
  incoming: readonly ConsumerGroupLagSummary[],
  options: MergeOverviewOptions,
): ConsumerGroupOverviewResult {
  const map = new Map<string, ConsumerGroupLagSummary>()
  if (options.merge && previous) {
    for (const group of previous.groups) map.set(group.group_id, group)
  }
  for (const group of incoming) map.set(group.group_id, group)
  const groups = Array.from(map.values()).sort((a, b) => a.group_id.localeCompare(b.group_id))
  const failed = groups.filter((group) => Boolean(group.error)).length
  return {
    groups,
    simulated: false,
    queried_at_ms: options.queriedAtMs ?? Date.now(),
    total_group_count:
      options.totalGroupCount ?? previous?.total_group_count ?? groups.length,
    partial: failed > 0,
    failed_group_count: failed,
  }
}
