/**
 * Kafka Producer API：调用 Sidecar 的真实 FutureProducer，不生成假发送结果。
 */
import { sidecarRequest } from './sidecar'

export type MessageFormat = 'json' | 'text' | 'raw'

export interface ProduceHeader {
  key: string
  value: string
}

export interface ProduceInput {
  connection_id: string
  topic: string
  key?: string | null
  value: string
  value_format: MessageFormat
  headers: ProduceHeader[]
  partition?: number | null
  timeout_ms?: number
}

export interface ProduceResult {
  topic: string
  partition: number
  offset: number
  timestamp_ms?: number | null
  key?: string | null
  key_bytes: number
  value_bytes: number
  message_bytes: number
  header_count: number
  simulated: boolean
}

export async function produceMessage(input: ProduceInput): Promise<ProduceResult> {
  return sidecarRequest<ProduceResult>('produce', {
    connection_id: input.connection_id,
    topic: input.topic,
    key: input.key ?? null,
    value: input.value,
    value_format: input.value_format,
    headers: input.headers.map((header) => ({
      key: header.key,
      value: header.value,
    })),
    partition: input.partition ?? null,
    timeout_ms: input.timeout_ms,
  })
}

export function messageFormatLabel(format: MessageFormat): string {
  switch (format) {
    case 'json':
      return 'JSON'
    case 'text':
      return 'Text'
    default:
      return 'Raw'
  }
}

export function messageSizeLabel(bytes: number): string {
  if (!Number.isFinite(bytes)) return '—'
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KiB`
  return `${(bytes / (1024 * 1024)).toFixed(2)} MiB`
}
