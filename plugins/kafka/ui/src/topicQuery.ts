/**
 * Topic 列表的纯查询、筛选、排序与分页逻辑。
 *
 * Sidecar `topic_list` 为单次 Metadata 聚合，当前不提供分页 / 搜索参数；
 * 为避免大集群下一次性渲染全部行，这里对筛选结果设处理上限并按页切片，
 * 保证 DOM 中同时存在的表格行不超过 pageSize（默认 50，最大 200）。
 * 详细元数据（configs / partitions）只在进入详情时按需请求，不在此处触发。
 */
import type { TopicDetail, TopicSummary } from './topics.ts'
import type { TopicSortMode } from './resourcePrefs.ts'

/**
 * 判断 Topic 是否属于内部 Topic：后端标记 internal、`__` 前缀，以及
 * `.internal` / heartbeats / checkpoints 等常见内部命名模式。
 * 列表筛选、隐藏内部 Topic 开关和计数都复用这一判定，避免口径漂移。
 */
export function isInternalTopic(topic: Pick<TopicSummary, 'name' | 'internal'>): boolean {
  if (topic.internal) return true
  const name = topic.name
  const lower = name.toLowerCase()
  if (name.startsWith('__')) return true
  if (lower.includes('.internal') || lower.endsWith('_internal') || lower.startsWith('_internal')) {
    return true
  }
  if (lower.includes('heartbeat') || lower.includes('checkpoint')) return true
  return false
}

export type TopicStatus = 'error' | 'internal' | 'normal'

export interface TopicListViewRow extends TopicSummary {
  status: TopicStatus
  statusLabel: string
  favorite: boolean
  /** 最近访问记录中的名次（0 最新）；仅当用户真实访问过该 Topic 时存在。 */
  recentRank: number | null
  /** 真实活动时间戳（生产 / 消费），无记录时为 null。 */
  lastActivityAt: number | null
  /** 仅来自已加载详情的真实动态配置数；未加载详情时为 null，绝不猜测。 */
  customConfigCount: number | null
}

export interface TopicListQuery {
  search: string
  sort: TopicSortMode
  onlyFavorite: boolean
  showInternal: boolean
  onlyError: boolean
  favorites: ReadonlySet<string>
  /** 最近访问 Topic 名称，最新在前。 */
  recentNames: readonly string[]
  /** 真实生产 / 消费活动最新时间戳。 */
  activityAtByName?: ReadonlyMap<string, number>
  /** 已加载详情的 Topic 动态配置数量。 */
  customConfigCountByName?: ReadonlyMap<string, number>
  page: number
  pageSize: number
}

export interface TopicListQueryResult {
  rows: TopicListViewRow[]
  /** 经过筛选与上限截取后的总数。 */
  matched: number
  /** 集群返回的原始 Topic 总数。 */
  total: number
  page: number
  pageCount: number
  /** 筛选结果是否因客户端上限被截断。 */
  capped: boolean
}

export const TOPIC_PAGE_SIZES = [50, 100, 200] as const
export const TOPIC_PAGE_SIZE_DEFAULT = 50
/** 客户端处理上限：超出后提示用搜索缩小范围，不一次性排序 / 渲染全部行。 */
export const TOPIC_MAX_CLIENT_ROWS = 10_000

export function topicStatus(
  topic: Pick<TopicSummary, 'error' | 'name' | 'internal'>,
): TopicStatus {
  if (topic.error) return 'error'
  if (isInternalTopic(topic)) return 'internal'
  return 'normal'
}

export function topicStatusLabel(status: TopicStatus): string {
  if (status === 'error') return '元数据异常'
  if (status === 'internal') return '内部'
  return '正常'
}

export function queryTopicRows(
  topics: readonly TopicSummary[],
  query: TopicListQuery,
): TopicListQueryResult {
  const search = query.search.trim().toLowerCase()
  const pageSize = Math.max(
    1,
    TOPIC_PAGE_SIZES.includes(query.pageSize as (typeof TOPIC_PAGE_SIZES)[number])
      ? query.pageSize
      : TOPIC_PAGE_SIZE_DEFAULT,
  )
  const filtered = topics.filter((topic) => {
    if (!query.showInternal && isInternalTopic(topic)) return false
    if (query.onlyFavorite && !query.favorites.has(topic.name)) return false
    if (query.onlyError && !topic.error) return false
    if (search && !topic.name.toLowerCase().includes(search)) return false
    return true
  })

  // 有上限的客户端处理：先按后端稳定顺序截取，再排序与分页。
  const capped = filtered.length > TOPIC_MAX_CLIENT_ROWS
  const bounded = capped ? filtered.slice(0, TOPIC_MAX_CLIENT_ROWS) : filtered
  const recentRankByName = new Map<string, number>()
  query.recentNames.forEach((name, index) => {
    if (!recentRankByName.has(name)) recentRankByName.set(name, index)
  })

  const mode = query.sort
  bounded.sort((a, b) => {
    const internalDiff = Number(isInternalTopic(a)) - Number(isInternalTopic(b))
    if (internalDiff !== 0) return internalDiff
    if (mode === 'recent') {
      const ra = recentRankByName.get(a.name) ?? Number.MAX_SAFE_INTEGER
      const rb = recentRankByName.get(b.name) ?? Number.MAX_SAFE_INTEGER
      if (ra !== rb) return ra - rb
    }
    if (mode === 'partitions-desc' && b.partitions !== a.partitions) {
      return b.partitions - a.partitions
    }
    if (mode === 'partitions-asc' && a.partitions !== b.partitions) {
      return a.partitions - b.partitions
    }
    if (mode === 'name-desc') return b.name.localeCompare(a.name)
    return a.name.localeCompare(b.name)
  })

  const pageCount = Math.max(1, Math.ceil(bounded.length / pageSize))
  const page = Math.min(Math.max(1, Math.floor(query.page) || 1), pageCount)
  const start = (page - 1) * pageSize
  const rows: TopicListViewRow[] = bounded.slice(start, start + pageSize).map((topic) => {
    const status = topicStatus(topic)
    return {
      ...topic,
      status,
      statusLabel: topicStatusLabel(status),
      favorite: query.favorites.has(topic.name),
      recentRank: recentRankByName.get(topic.name) ?? null,
      lastActivityAt: query.activityAtByName?.get(topic.name) ?? null,
      customConfigCount: query.customConfigCountByName?.get(topic.name) ?? null,
    }
  })

  return { rows, matched: bounded.length, total: topics.length, page, pageCount, capped }
}

/** 从已加载详情中提取真实动态覆盖配置数量，不为列表批量请求详情。 */
export function dynamicConfigCountOf(detail: TopicDetail): number {
  return detail.configs.filter((item) => item.source === 'DYNAMIC_TOPIC' && !item.is_default).length
}
