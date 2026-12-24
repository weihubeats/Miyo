/**
 * Consumer Group 只读查询 API：列表、状态、成员、分配、提交 Offset、LEO 与 Lag。
 * 不包含任何 Offset 重置、提交或 Group 删除调用。
 *
 * 性能契约（1300+ Group 集群）：
 * - `listConsumerGroups`：单次 ListConsumerGroups，仅读取 Group ID / State / Type；
 * - `getConsumerGroupOverviewBatch`：按页所需 Group 批量查询概览，批大小与并发均受限，
 *   按 (connectionId, groupId) 缓存；绝不为全量 Group 请求完整详情；
 * - `getConsumerGroupDetail`：仅对当前选中的单个 Group 请求完整详情，带短期缓存与去重。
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

export interface ListConsumerGroupsOptions {
  force?: boolean
}

export interface ConsumerGroupOverviewResult {
  groups: ConsumerGroupLagSummary[]
  simulated: boolean
  queried_at_ms: number
  /** 集群 Group 总数（分批加载时可能大于本次 groups 数量）。 */
  total_group_count?: number
  partial?: boolean
  failed_group_count?: number
}

export interface ConsumerGroupLagSummary {
  group_id: string
  state: string
  simple_consumer_group: boolean
  group_type: string
  member_count: number
  topic_count: number
  /** 真实订阅 / 涉及的 Topic 名称（来自已提交 Offset、成员分配或分区错误）。 */
  topics: string[]
  partition_count: number
  assigned_partition_count: number
  committed_partition_count: number
  lag_known_partition_count: number
  unassigned_partition_count: number
  lagging_partition_count: number
  total_committed_offset: number
  total_log_end_offset: number
  total_lag: number
  max_lag: number
  error?: string | null
  /** true 表示概览尚未加载成功，Total Lag / 订阅 Topic 等数值不可当作真实结果。 */
  overview_missing?: boolean
}

export interface ConsumerGroupOverviewOptions {
  /** 仅汇总指定 Group（分批渐进加载 / 重试失败批次）。 */
  groupIds?: string[]
  limit?: number
  offset?: number
  signal?: AbortSignal
}

export interface GroupOverviewBatchOptions {
  force?: boolean
  signal?: AbortSignal
  /** 单批 Group 数，默认 40，受 Sidecar 8s 预算约束。 */
  batchSize?: number
  /** 批级有限并发，默认 2。 */
  concurrency?: number
}

const GROUP_LIST_CACHE_TTL_MS = 10_000
const GROUP_OVERVIEW_CACHE_TTL_MS = 15_000
const GROUP_DETAIL_CACHE_TTL_MS = 5_000
/** 单批 IPC 的 Group 数：保证 8s 预算内有界完成（Sidecar 内部 8 路 Offset 并发）。 */
export const GROUP_OVERVIEW_BATCH_SIZE = 40
/** 前端同时发起的概览 IPC 批次数上限。 */
export const GROUP_OVERVIEW_CONCURRENCY = 2

let groupListCache: { connectionId: string; data: ConsumerGroupListResult; at: number } | null = null
let groupListInFlight: {
  connectionId: string
  promise: Promise<ConsumerGroupListResult>
} | null = null

interface CacheEntry<T> {
  data: T
  at: number
}

const overviewCache = new Map<string, CacheEntry<ConsumerGroupLagSummary>>()
const overviewInFlight = new Map<string, Promise<ConsumerGroupLagSummary[]>>()
const detailCache = new Map<string, CacheEntry<ConsumerGroupDetailResult>>()
const detailInFlight = new Map<string, Promise<ConsumerGroupDetailResult>>()

function cacheKey(connectionId: string, groupId: string): string {
  return `${connectionId}::${groupId}`
}

/** 连接切换 / 重连时失效全部 Group 缓存（列表、概览、详情）。 */
export function invalidateConsumerGroupListCache(): void {
  groupListCache = null
  groupListInFlight = null
  overviewCache.clear()
  overviewInFlight.clear()
  detailCache.clear()
  detailInFlight.clear()
}

export const invalidateConsumerGroupCache = invalidateConsumerGroupListCache

export function clearGroupOverviewCache(connectionId?: string): void {
  if (!connectionId) {
    overviewCache.clear()
    overviewInFlight.clear()
    return
  }
  const prefix = `${connectionId}::`
  for (const key of overviewCache.keys()) {
    if (key.startsWith(prefix)) overviewCache.delete(key)
  }
  for (const key of overviewInFlight.keys()) {
    if (key.startsWith(prefix)) overviewInFlight.delete(key)
  }
}

export function clearConsumerGroupDetailCache(connectionId?: string): void {
  if (!connectionId) {
    detailCache.clear()
    detailInFlight.clear()
    return
  }
  const prefix = `${connectionId}::`
  for (const key of detailCache.keys()) {
    if (key.startsWith(prefix)) detailCache.delete(key)
  }
  for (const key of detailInFlight.keys()) {
    if (key.startsWith(prefix)) detailInFlight.delete(key)
  }
}

/** Consumer Group 列表（带 10s 短期缓存 + 同连接 in-flight 去重）。 */
export async function listConsumerGroups(
  connectionId: string,
  options: ListConsumerGroupsOptions = {},
): Promise<ConsumerGroupListResult> {
  if (
    !options.force &&
    groupListCache &&
    groupListCache.connectionId === connectionId &&
    Date.now() - groupListCache.at < GROUP_LIST_CACHE_TTL_MS
  ) {
    return groupListCache.data
  }
  if (groupListInFlight && groupListInFlight.connectionId === connectionId) {
    return groupListInFlight.promise
  }
  const promise = (async () => {
    const data = await sidecarRequest<ConsumerGroupListResult>('consumer_group_list', {
      connection_id: connectionId,
    })
    groupListCache = { connectionId, data, at: Date.now() }
    return data
  })()
  groupListInFlight = { connectionId, promise }
  try {
    return await promise
  } finally {
    if (groupListInFlight?.promise === promise) groupListInFlight = null
  }
}

/** 读取已缓存的单个 Group 概览（不触发请求），用于切页即时展示。 */
export function getCachedGroupOverview(
  connectionId: string,
  groupId: string,
): ConsumerGroupLagSummary | null {
  const entry = overviewCache.get(cacheKey(connectionId, groupId))
  if (!entry || Date.now() - entry.at >= GROUP_OVERVIEW_CACHE_TTL_MS) return null
  return entry.data
}

export async function getConsumerGroupOverview(
  connectionId: string,
  options: ConsumerGroupOverviewOptions = {},
): Promise<ConsumerGroupOverviewResult> {
  const params: Record<string, unknown> = { connection_id: connectionId }
  if (options.groupIds?.length) params.group_ids = options.groupIds
  if (options.limit !== undefined) params.limit = options.limit
  if (options.offset !== undefined) params.offset = options.offset
  return sidecarRequest<ConsumerGroupOverviewResult>(
    'consumer_group_overview',
    params,
    { signal: options.signal },
  )
}

/** 由轻量列表生成占位概览项；error 保留原始失败原因，数值字段不伪造成功。 */
export function emptyGroupSummary(
  summary: ConsumerGroupSummary,
  error?: string | null,
): ConsumerGroupLagSummary {
  return {
    group_id: summary.group_id,
    state: summary.state,
    simple_consumer_group: summary.simple_consumer_group,
    group_type: summary.group_type,
    member_count: 0,
    topic_count: 0,
    topics: [],
    partition_count: 0,
    assigned_partition_count: 0,
    committed_partition_count: 0,
    lag_known_partition_count: 0,
    unassigned_partition_count: 0,
    lagging_partition_count: 0,
    total_committed_offset: 0,
    total_log_end_offset: 0,
    total_lag: 0,
    max_lag: 0,
    error: error ?? null,
    overview_missing: true,
  }
}

function baseSummaryFor(connectionId: string, groupId: string): ConsumerGroupSummary {
  const cached = groupListCache?.connectionId === connectionId
    ? groupListCache.data.groups.find((group) => group.group_id === groupId)
    : undefined
  return cached ?? {
    group_id: groupId,
    state: 'Unknown',
    simple_consumer_group: false,
    group_type: 'Unknown',
    simulated: false,
  }
}

function chunkIds(ids: readonly string[], size: number): string[][] {
  const step = Math.max(1, Math.floor(size))
  const chunks: string[][] = []
  for (let index = 0; index < ids.length; index += step) {
    chunks.push(ids.slice(index, index + step))
  }
  return chunks
}

async function mapWithConcurrency<T, R>(
  items: readonly T[],
  concurrency: number,
  worker: (item: T) => Promise<R>,
): Promise<R[]> {
  const limit = Math.max(1, Math.min(concurrency, items.length))
  const results = new Array<R>(items.length)
  let next = 0
  const runners = Array.from({ length: limit }, async () => {
    while (next < items.length) {
      const index = next++
      results[index] = await worker(items[index])
    }
  })
  await Promise.all(runners)
  return results
}

/**
 * 按 Group ID 列表批量获取概览：
 * - 命中缓存的 Group 不重复请求；
 * - 未命中按 `batchSize` 分批、`concurrency` 有限并发请求；
 * - 单批 / 单 Group 失败只标记对应 Group 的 error，不影响同页其他 Group；
 * - 支持 force 单独重试失败 Group，支持 AbortSignal 取消过期页请求。
 */
export async function getConsumerGroupOverviewBatch(
  connectionId: string,
  groupIds: readonly string[],
  options: GroupOverviewBatchOptions = {},
): Promise<ConsumerGroupOverviewResult> {
  const uniqueIds = Array.from(new Set(groupIds.filter(Boolean)))
  const force = Boolean(options.force)
  const now = Date.now()
  const cached = new Map<string, ConsumerGroupLagSummary>()
  const pending: string[] = []
  for (const groupId of uniqueIds) {
    const key = cacheKey(connectionId, groupId)
    const entry = overviewCache.get(key)
    if (!force && entry && now - entry.at < GROUP_OVERVIEW_CACHE_TTL_MS) {
      cached.set(groupId, entry.data)
    } else {
      pending.push(groupId)
    }
  }

  const batches = chunkIds(pending, options.batchSize ?? GROUP_OVERVIEW_BATCH_SIZE)
  await mapWithConcurrency(batches, options.concurrency ?? GROUP_OVERVIEW_CONCURRENCY, async (batch) => {
    const key = `${connectionId}::batch::${batch.join(',')}`
    let batchPromise = overviewInFlight.get(key)
    if (!batchPromise) {
      batchPromise = (async () => {
        let returned: ConsumerGroupLagSummary[]
        try {
          if (options.signal?.aborted) throw new Error('查询已取消')
          const response = await getConsumerGroupOverview(connectionId, {
            groupIds: batch,
            signal: options.signal,
          })
          const byId = new Map(response.groups.map((group) => [group.group_id, group] as const))
          returned = batch.map((groupId) =>
            byId.get(groupId) ??
            emptyGroupSummary(
              baseSummaryFor(connectionId, groupId),
              'Broker 未返回该 Consumer Group 的概览数据',
            ),
          )
        } catch (err) {
          const message = options.signal?.aborted
            ? '查询已取消'
            : err instanceof Error
              ? err.message
              : String(err)
          returned = batch.map((groupId) =>
            emptyGroupSummary(baseSummaryFor(connectionId, groupId), message),
          )
        }
        const at = Date.now()
        for (const group of returned) {
          overviewCache.set(cacheKey(connectionId, group.group_id), { data: group, at })
        }
        return returned
      })()
      overviewInFlight.set(key, batchPromise)
      void batchPromise.finally(() => {
        if (overviewInFlight.get(key) === batchPromise) overviewInFlight.delete(key)
      })
    }
    const rows = await batchPromise
    for (const row of rows) cached.set(row.group_id, row)
  })

  const groups = uniqueIds.map(
    (groupId) => cached.get(groupId) ?? emptyGroupSummary(baseSummaryFor(connectionId, groupId), '概览未加载'),
  )
  const failed = groups.filter((group) => Boolean(group.error)).length
  return {
    groups,
    simulated: false,
    queried_at_ms: Date.now(),
    total_group_count: groupIds.length,
    partial: failed > 0,
    failed_group_count: failed,
  }
}

/** 单个 Group 完整详情（仅选中 Group 时调用，带短期缓存与 in-flight 去重）。 */
export async function getConsumerGroupDetail(
  connectionId: string,
  groupId: string,
  options: { force?: boolean } = {},
): Promise<ConsumerGroupDetailResult> {
  const key = cacheKey(connectionId, groupId)
  if (!options.force) {
    const entry = detailCache.get(key)
    if (entry && Date.now() - entry.at < GROUP_DETAIL_CACHE_TTL_MS) return entry.data
    const inFlight = detailInFlight.get(key)
    if (inFlight) return inFlight
  }
  const promise = sidecarRequest<ConsumerGroupDetailResult>('consumer_group_detail', {
    connection_id: connectionId,
    group_id: groupId,
  })
  detailInFlight.set(key, promise)
  try {
    const data = await promise
    detailCache.set(key, { data, at: Date.now() })
    return data
  } finally {
    if (detailInFlight.get(key) === promise) detailInFlight.delete(key)
  }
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

export { buildPartitionMemberMap, groupPartitionKey, progressPercent, rollupOffsetsByTopic } from './groupAggregates'
export type { GroupTopicRollup } from './groupAggregates'
