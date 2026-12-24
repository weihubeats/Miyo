/**
 * Topic 洞察 API：Topic 下的 Consumer Groups、消息检索（按 messageId 或位点）
 * 以及单条消息在各 Consumer Group 中的提交进度。
 */
import { sidecarRequest } from './sidecar'
import type { ConsumeHeader } from './consume'

export interface TopicConsumerMember {
  member_id: string
  client_id: string
  client_host: string
  group_instance_id?: string | null
  assigned_partitions: number[]
}

export interface TopicConsumerOffset {
  topic: string
  partition: number
  committed_offset?: number | null
  log_end_offset?: number | null
  lag?: number | null
  assigned: boolean
  error?: string | null
}

export interface TopicConsumerGroup {
  group_id: string
  state: string
  simple_consumer_group: boolean
  group_type: string
  member_count: number
  topic_member_count: number
  members: TopicConsumerMember[]
  offsets: TopicConsumerOffset[]
  committed_partition_count: number
  assigned_partition_count: number
  total_lag: number
  max_lag: number
}

export interface TopicConsumersResult {
  topic: string
  groups: TopicConsumerGroup[]
  queried_at_ms: number
  /** 部分 Group 查询失败时其余 Group 仍返回，错误保留在 error 中。 */
  partial?: boolean
  failed_group_count?: number
  error?: string | null
}

export interface TopicMessageView {
  topic: string
  partition: number
  offset: number
  timestamp_ms?: number | null
  key?: string | null
  value?: string | null
  key_bytes?: number
  value_bytes?: number
  message_bytes?: number
  headers?: ConsumeHeader[]
  header_count?: number
}

export interface TopicMessageSearchResult {
  topic: string
  offset_mode: string
  partitions: number[]
  messages: TopicMessageView[]
  scanned: number
  matched: number
  truncated: boolean
  queried_at_ms: number
}

/** 消息在 Topic / Partition / Offset 维度的稳定标识，用于对比选择与回放溯源。 */
export function topicMessageKey(message: TopicMessageView): string {
  return `${message.topic || ''}::${message.partition}::${message.offset}`
}

export function topicMessageRefLabel(message: TopicMessageView): string {
  return `${message.topic || '未知 Topic'} · P${message.partition} · O${message.offset}`
}

export interface MessageConsumerGroup {
  group_id: string
  state: string
  simple_consumer_group: boolean
  group_type: string
  committed_offset?: number | null
  log_end_offset?: number | null
  lag?: number | null
  assigned: boolean
  members: TopicConsumerMember[]
  status: 'consumed' | 'pending' | 'behind' | 'unknown' | string
}

export interface MessageConsumersResult {
  topic: string
  partition: number
  offset: number
  groups: MessageConsumerGroup[]
  queried_at_ms: number
}

export async function listTopicConsumers(
  connectionId: string,
  topic: string,
): Promise<TopicConsumersResult> {
  return sidecarRequest<TopicConsumersResult>('topic_consumers', {
    connection_id: connectionId,
    topic,
  })
}

export interface TopicMessageSearchInput {
  partition?: number | null
  messageId?: string
  offsetMode?: 'latest' | 'earliest' | 'offset'
  startOffset?: number | null
  maxRecords?: number
}

export async function searchTopicMessages(
  connectionId: string,
  topic: string,
  input: TopicMessageSearchInput = {},
): Promise<TopicMessageSearchResult> {
  const offsetMode = input.offsetMode ?? 'latest'
  const maxRecords = offsetMode === 'offset' ? 1 : (input.maxRecords ?? 100)
  return sidecarRequest<TopicMessageSearchResult>('topic_message_search', {
    connection_id: connectionId,
    topic,
    partition: input.partition ?? null,
    message_id: input.messageId?.trim() || null,
    offset_mode: offsetMode,
    start_offset: offsetMode === 'offset' ? (input.startOffset ?? null) : null,
    max_records: maxRecords,
    timeout_ms: 8000,
  })
}

export async function getMessageConsumers(
  connectionId: string,
  topic: string,
  partition: number,
  offset: number,
): Promise<MessageConsumersResult> {
  return sidecarRequest<MessageConsumersResult>('message_consumers', {
    connection_id: connectionId,
    topic,
    partition,
    offset,
  })
}
