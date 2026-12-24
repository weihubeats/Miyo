/**
 * Kafka Topic 管理 API：只映射真实 Sidecar Topic Admin 操作，不生成任何假 Topic。
 * 危险操作由后端再次校验 confirm / confirm_topic，UI 默认锁定。
 */
import { sidecarRequest } from './sidecar'
import type { BrokerInfo } from './connections'

export interface TopicSummary {
  name: string
  partitions: number
  replication_factor: number
  internal: boolean
  error?: string
}

export interface TopicListData {
  topics: TopicSummary[]
}

export interface BrokerHealth {
  id: number
  host: string
  port: number
  rack?: string | null
  leader_partitions: number
  replica_partitions: number
  in_sync_replicas: number
}

export interface PartitionHealthIssue {
  topic: string
  partition: number
  leader?: number | null
  replicas: number[]
  isr: number[]
  offline: boolean
  under_replicated: boolean
  error?: string | null
}

export interface ClusterHealth {
  cluster_id?: string | null
  brokers: BrokerHealth[]
  topic_count: number
  internal_topic_count: number
  partition_count: number
  healthy_partitions: number
  offline_partitions: number
  under_replicated_partitions: number
  issue_partition_count: number
  issue_partitions: PartitionHealthIssue[]
  issue_partitions_truncated: boolean
  simulated: boolean
  queried_at_ms: number
}

export interface PartitionInfo {
  id: number
  leader?: number | null
  replicas: number[]
  isr: number[]
  error?: string
}

export interface TopicConfigItem {
  name: string
  value?: string | null
  source: string
  is_read_only: boolean
  is_default: boolean
  is_sensitive: boolean
}

export interface TopicDetail {
  name: string
  internal: boolean
  brokers: BrokerInfo[]
  partitions: PartitionInfo[]
  configs: TopicConfigItem[]
}

export interface TopicConfigChange {
  name: string
  value: string | null
}

export interface TopicCreateInput {
  name: string
  partitions: number
  replication_factor: number
  configs: Record<string, string>
  confirm: boolean
}

export interface TopicCreateResult {
  topic: string
  partitions: number
  replication_factor: number
  config_count: number
}

export interface TopicConfigChangeResult {
  name: string
  /** applied / failed / validation_failed / permission_denied */
  status: string
  message?: string | null
  before?: string | null
  after?: string | null
  after_source?: string | null
  verified: boolean
  is_sensitive: boolean
}

export interface TopicConfigUpdateResult {
  topic: string
  applied: string[]
  /** success / partial_failed / validation_failed / permission_denied / failed */
  status?: string
  /** 是否在保存后重新读取 Broker 配置并逐项确认生效 */
  verified?: boolean
  results?: TopicConfigChangeResult[]
}

export interface TopicAddPartitionsResult {
  topic: string
  previous_partitions: number
  new_partitions: number
}

export interface TopicDeleteResult {
  topic: string
  deleted: boolean
}

export interface ListTopicsOptions {
  /** 手动刷新 / 连接切换时绕过短期缓存。 */
  force?: boolean
}

// 短期共享缓存：侧边栏、Topic 工作区、生产/消费工作区都会读取 Topic 列表，
// 按连接复用最近一次结果并对同连接 in-flight 请求去重，避免切换工作区时重复
// 往返 Sidecar。写操作（创建 / 删除 / 扩分区）后立即失效。
const TOPIC_LIST_CACHE_TTL_MS = 10_000
let topicListCache: { connectionId: string; data: TopicSummary[]; at: number } | null = null
let topicListInFlight: { connectionId: string; promise: Promise<TopicSummary[]> } | null = null

export function invalidateTopicListCache(): void {
  topicListCache = null
}

export async function listTopics(
  connectionId: string,
  options: ListTopicsOptions = {},
): Promise<TopicSummary[]> {
  if (
    !options.force &&
    topicListCache &&
    topicListCache.connectionId === connectionId &&
    Date.now() - topicListCache.at < TOPIC_LIST_CACHE_TTL_MS
  ) {
    return topicListCache.data
  }
  if (topicListInFlight && topicListInFlight.connectionId === connectionId) {
    return topicListInFlight.promise
  }
  const promise = (async () => {
    const data = await sidecarRequest<TopicListData>('topic_list', {
      connection_id: connectionId,
    })
    const topics = Array.isArray(data.topics) ? data.topics : []
    topicListCache = { connectionId, data: topics, at: Date.now() }
    return topics
  })()
  topicListInFlight = { connectionId, promise }
  try {
    return await promise
  } finally {
    if (topicListInFlight?.promise === promise) topicListInFlight = null
  }
}

/** 单次 Metadata 聚合的集群健康快照（Broker / Partition / ISR 真实计数）。 */
export async function getClusterHealth(connectionId: string): Promise<ClusterHealth> {
  return sidecarRequest<ClusterHealth>('cluster_health', {
    connection_id: connectionId,
  })
}

export async function getTopicDetail(connectionId: string, topic: string): Promise<TopicDetail> {
  return sidecarRequest<TopicDetail>('topic_detail', {
    connection_id: connectionId,
    topic,
  })
}

export async function createTopic(
  connectionId: string,
  input: TopicCreateInput,
): Promise<TopicCreateResult> {
  return sidecarRequest<TopicCreateResult>('topic_create', {
    connection_id: connectionId,
    name: input.name,
    partitions: input.partitions,
    replication_factor: input.replication_factor,
    configs: input.configs,
    confirm: input.confirm,
  })
}

export async function updateTopicConfig(
  connectionId: string,
  topic: string,
  changes: TopicConfigChange[],
  confirm: boolean,
): Promise<TopicConfigUpdateResult> {
  return sidecarRequest<TopicConfigUpdateResult>('topic_update_config', {
    connection_id: connectionId,
    topic,
    changes,
    confirm,
  })
}

export async function addTopicPartitions(
  connectionId: string,
  topic: string,
  newPartitionCount: number,
  confirm: boolean,
): Promise<TopicAddPartitionsResult> {
  return sidecarRequest<TopicAddPartitionsResult>('topic_add_partitions', {
    connection_id: connectionId,
    topic,
    new_partition_count: newPartitionCount,
    confirm,
  })
}

export async function deleteTopic(
  connectionId: string,
  topic: string,
  confirm: boolean,
  confirmTopic: string,
): Promise<TopicDeleteResult> {
  return sidecarRequest<TopicDeleteResult>('topic_delete', {
    connection_id: connectionId,
    topic,
    confirm,
    confirm_topic: confirmTopic,
  })
}

export {
  dynamicConfigCountOf,
  isInternalTopic,
  queryTopicRows,
  topicStatus,
  topicStatusLabel,
  TOPIC_MAX_CLIENT_ROWS,
  TOPIC_PAGE_SIZE_DEFAULT,
  TOPIC_PAGE_SIZES,
  type TopicListQuery,
  type TopicListQueryResult,
  type TopicListViewRow,
  type TopicStatus,
} from './topicQuery'
