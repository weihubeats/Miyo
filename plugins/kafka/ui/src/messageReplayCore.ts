/**
 * 消息回放纯函数：把查询到的历史消息作为模板重新生产一条新消息。
 *
 * 关键约束：
 * - 回放 = 重新生产，不修改 / 删除原消息；
 * - 明确提示可能造成业务重复消费或重复执行；
 * - 目标 Topic 默认留空，绝不静默写回原 Topic；
 * - 仅构造现有 Producer 所需的 ProduceInput，不绕过 produceMessage()；
 * - 不依赖 Vue / 宿主 RPC，便于 Node 单元测试。
 */
import { tryParseJson } from './messageDiff.ts'
import type { ConsumeHeader } from './consume'
import type { MessageFormat, ProduceHeader, ProduceInput } from './produce'
import type { TopicMessageView } from './topicInsights'

export const REPLAY_STORAGE_KEY = 'kafka.message.replay.v1'
export const REPLAY_RECORD_LIMIT = 100
export const REPLAY_SOURCE_LABEL = 'Topic 消息查询详情'
export const REPLAY_WARNING =
  '消息回放是重新生产一条新消息，不会修改或删除原消息；下游 Consumer 可能重复消费或重复执行业务逻辑（如重复下单、重复扣款）。目标 Topic 默认留空，请显式选择；发送前请完整核对预览。'

export interface ReplaySource {
  connection_id: string
  topic: string
  partition: number
  offset: number
  timestamp_ms?: number | null
  key?: string | null
  value?: string | null
  headers?: ConsumeHeader[]
  key_bytes?: number
  value_bytes?: number
}

export interface ReplayDraft {
  /** 每次从消息详情发起回放递增，供 Producer 页面识别新请求 */
  seq: number
  source: ReplaySource
  /** 目标 Topic 默认为空，严禁默认等于 source.topic */
  targetTopic: string
  /** 是否指定原始 Partition；默认 false，由 Kafka 分区器重新分配 */
  useOriginalPartition: boolean
  format: MessageFormat
  key: string
  value: string
  headers: ProduceHeader[]
}

export interface ReplayRecord {
  id: string
  at: number
  source_origin: string
  source_connection_id: string
  source_connection_name: string
  source_topic: string
  source_partition: number
  source_offset: number
  source_timestamp_ms: number | null
  target_topic: string
  target_partition: number | null
  new_partition: number | null
  new_offset: number | null
  success: boolean
  error?: string
  error_code?: string
  duration_ms: number
}

export interface ReplayOutcome {
  success: boolean
  topic: string
  partition: number | null
  offset: number | null
  /** 实际请求的分区（区分「自动分配」与「指定原始分区」） */
  target_partition?: number | null
  error?: string
  error_code?: string
  duration_ms: number
}

export function emptyReplaySource(): ReplaySource {
  return {
    connection_id: '',
    topic: '',
    partition: 0,
    offset: 0,
    timestamp_ms: null,
    key: null,
    value: null,
    headers: [],
  }
}

export function replaySourceFromMessage(
  message: TopicMessageView,
  connectionId: string,
): ReplaySource {
  return {
    connection_id: connectionId,
    topic: message.topic || '',
    partition: message.partition,
    offset: message.offset,
    timestamp_ms: message.timestamp_ms ?? null,
    key: message.key ?? null,
    value: message.value ?? null,
    headers: (message.headers ?? []).map((header) => ({
      key: header.key,
      value: header.value ?? '',
    })),
    key_bytes: message.key_bytes,
    value_bytes: message.value_bytes,
  }
}

export function buildReplayDraft(source: ReplaySource, seq: number): ReplayDraft {
  const value = source.value ?? ''
  return {
    seq,
    source,
    targetTopic: '',
    useOriginalPartition: false,
    format: tryParseJson(value).ok ? 'json' : 'text',
    key: source.key ?? '',
    value,
    headers: (source.headers ?? []).map((header) => ({
      key: header.key,
      value: header.value ?? '',
    })),
  }
}

export function replayTargetPartition(draft: ReplayDraft): number | null {
  return draft.useOriginalPartition ? draft.source.partition : null
}

export function replayPreviewData(draft: ReplayDraft): Record<string, unknown> {
  return {
    source_origin: REPLAY_SOURCE_LABEL,
    source_topic: draft.source.topic,
    source_partition: draft.source.partition,
    source_offset: draft.source.offset,
    source_timestamp_ms: draft.source.timestamp_ms ?? null,
    target_topic: draft.targetTopic || '（未选择，需明确指定）',
    target_partition: draft.useOriginalPartition
      ? `原始 Partition ${draft.source.partition}`
      : '自动（由 Kafka 分区器分配）',
    format: draft.format,
    key: draft.key,
    value: draft.value,
    headers: draft.headers,
    warning: REPLAY_WARNING,
  }
}

export function replayPreviewText(draft: ReplayDraft): string {
  return JSON.stringify(replayPreviewData(draft), null, 2)
}

/** 构造与单条发送完全一致的 ProduceInput，走现有 Producer 逻辑。 */
export function buildReplayProduceInput(draft: ReplayDraft, connectionId: string): ProduceInput {
  return {
    connection_id: connectionId,
    topic: draft.targetTopic.trim(),
    key: draft.key || null,
    value: draft.value,
    value_format: draft.format,
    headers: draft.headers.map((header) => ({
      key: header.key.trim(),
      value: header.value,
    })),
    partition: replayTargetPartition(draft),
    timeout_ms: 10_000,
  }
}

function sanitizeString(value: unknown): string {
  return typeof value === 'string' ? value : ''
}

export function normalizeReplayRecords(raw: unknown): ReplayRecord[] {
  if (!Array.isArray(raw)) return []
  const result: ReplayRecord[] = []
  for (const item of raw) {
    if (!item || typeof item !== 'object') continue
    const v = item as Partial<ReplayRecord>
    const sourceTopic = sanitizeString(v.source_topic)
    const targetTopic = sanitizeString(v.target_topic)
    const at = typeof v.at === 'number' && Number.isFinite(v.at) ? v.at : 0
    if (!sourceTopic || !targetTopic || !at) continue
    const num = (value: unknown): number | null =>
      typeof value === 'number' && Number.isFinite(value) ? value : null
    result.push({
      id: sanitizeString(v.id) || `${at}-${result.length}`,
      at,
      source_origin: sanitizeString(v.source_origin) || REPLAY_SOURCE_LABEL,
      source_connection_id: sanitizeString(v.source_connection_id),
      source_connection_name: sanitizeString(v.source_connection_name),
      source_topic: sourceTopic,
      source_partition: num(v.source_partition) ?? 0,
      source_offset: num(v.source_offset) ?? 0,
      source_timestamp_ms: num(v.source_timestamp_ms),
      target_topic: targetTopic,
      target_partition: num(v.target_partition),
      new_partition: num(v.new_partition),
      new_offset: num(v.new_offset),
      success: v.success === true,
      error: sanitizeString(v.error) || undefined,
      error_code: sanitizeString(v.error_code) || undefined,
      duration_ms: num(v.duration_ms) ?? 0,
    })
    if (result.length >= REPLAY_RECORD_LIMIT) break
  }
  return result
}

export function appendReplayRecord(
  records: ReplayRecord[],
  record: ReplayRecord,
): ReplayRecord[] {
  return [record, ...records.filter((item) => item.id !== record.id)].slice(0, REPLAY_RECORD_LIMIT)
}

export function createReplayRecord(
  draft: ReplayDraft,
  outcome: ReplayOutcome,
  connectionName = '',
): ReplayRecord {
  const at = Date.now()
  return {
    id: `replay-${at}-${Math.random().toString(16).slice(2)}`,
    at,
    source_origin: REPLAY_SOURCE_LABEL,
    source_connection_id: draft.source.connection_id,
    source_connection_name: connectionName,
    source_topic: draft.source.topic,
    source_partition: draft.source.partition,
    source_offset: draft.source.offset,
    source_timestamp_ms: draft.source.timestamp_ms ?? null,
    target_topic: outcome.topic || draft.targetTopic,
    target_partition:
      outcome.target_partition !== undefined
        ? outcome.target_partition
        : replayTargetPartition(draft),
    new_partition: outcome.partition,
    new_offset: outcome.offset,
    success: outcome.success,
    error: outcome.error,
    error_code: outcome.error_code,
    duration_ms: outcome.duration_ms,
  }
}
