/**
 * Kafka 调试消费者 API：真实 Kafka Consumer 手动 Assign 分区，不加入业务 Group，
 * 不提交 Offset；消费进度通过 Sidecar 事件流推送。
 */
import { sidecarRequest } from './sidecar'

export type OffsetMode = 'earliest' | 'latest' | 'offset' | 'timestamp'

export interface ConsumeStartInput {
  connection_id: string
  topic: string
  partition?: number | null
  offset_mode: OffsetMode
  start_offset?: number | null
  start_timestamp_ms?: number | null
  end_timestamp_ms?: number | null
  max_messages: number
  max_duration_ms: number
}

export interface ConsumeStartResult {
  task_id: string
  state: string
  simulated: boolean
  topic: string
  offset_mode: OffsetMode | string
  partitions: number[]
  group_id?: string | null
  auto_commit: boolean
  manual_assign: boolean
  max_messages: number
  max_duration_ms: number
  end_timestamp_ms?: number | null
}

export interface ConsumeHeader {
  key: string
  value: string
}

export interface ConsumeMessage {
  topic?: string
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

export interface ConsumeBatchPayload {
  task_id: string
  connection_id?: string
  topic?: string
  group_id?: string | null
  offset_mode?: string
  manual_assign?: boolean
  auto_commit?: boolean
  batch_seq?: number
  messages: ConsumeMessage[]
  simulated?: boolean
}

export interface ConsumeStatePayload {
  task_id: string
  connection_id?: string
  state: string
  simulated?: boolean
}

export interface ConsumeProgressPayload {
  task_id: string
  connection_id?: string
  state?: string
  consumed?: number
  batches?: number
  elapsed_ms?: number
  max_messages?: number
  max_duration_ms?: number
  simulated?: boolean
}

export interface ConsumeTerminalPayload {
  task_id: string
  connection_id?: string
  reason?: string
  consumed?: number
  batches?: number
  elapsed_ms?: number
  code?: string
  message?: string
  details?: unknown
  simulated?: boolean
}

export interface ConsumeStateResult {
  task_id: string
  state: string
  simulated: boolean
}

export async function startConsume(input: ConsumeStartInput): Promise<ConsumeStartResult> {
  return sidecarRequest<ConsumeStartResult>('consume_start', {
    connection_id: input.connection_id,
    topics: [input.topic],
    partition: input.partition ?? null,
    offset_mode: input.offset_mode,
    start_offset: input.start_offset ?? null,
    start_timestamp_ms: input.start_timestamp_ms ?? null,
    end_timestamp_ms: input.end_timestamp_ms ?? null,
    max_messages: input.max_messages,
    max_duration_ms: input.max_duration_ms,
  })
}

export async function stopConsume(task_id: string): Promise<{ task_id: string; cancelled: boolean }> {
  return sidecarRequest('consume_stop', { task_id })
}

export async function pauseConsume(task_id: string): Promise<ConsumeStateResult> {
  return sidecarRequest<ConsumeStateResult>('consume_pause', { task_id })
}

export async function resumeConsume(task_id: string): Promise<ConsumeStateResult> {
  return sidecarRequest<ConsumeStateResult>('consume_resume', { task_id })
}

export function offsetModeLabel(mode: OffsetMode): string {
  switch (mode) {
    case 'earliest':
      return 'Earliest 最早'
    case 'latest':
      return 'Latest 最新'
    case 'offset':
      return '指定 Offset'
    default:
      return '时间定位'
  }
}

export function consumeMessageSize(message: ConsumeMessage): number {
  if (typeof message.message_bytes === 'number') return message.message_bytes
  const keyBytes = new TextEncoder().encode(message.key ?? '').length
  const valueBytes = new TextEncoder().encode(message.value ?? '').length
  const headerBytes = (message.headers ?? []).reduce(
    (sum, header) => sum + new TextEncoder().encode(header.key).length + new TextEncoder().encode(header.value).length,
    0,
  )
  return keyBytes + valueBytes + headerBytes
}
