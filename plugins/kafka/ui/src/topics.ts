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

export interface TopicConfigUpdateResult {
  topic: string
  applied: string[]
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

export async function listTopics(connectionId: string): Promise<TopicSummary[]> {
  const data = await sidecarRequest<TopicListData>('topic_list', {
    connection_id: connectionId,
  })
  return Array.isArray(data.topics) ? data.topics : []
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
