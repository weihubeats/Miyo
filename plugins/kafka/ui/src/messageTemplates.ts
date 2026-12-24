/**
 * 消息模板持久化：存放在 Miyo 插件私有 KV（kafka.message.templates.v1）。
 * 模板只包含用户输入的消息内容与发送选项，不包含任何 Kafka 凭据。
 */
import { reactive, ref } from 'vue'
import { callHost } from './rpc'
import type { MessageFormat, ProduceHeader } from './produce'

export interface MessageTemplate {
  id: string
  name: string
  topic: string
  format: MessageFormat
  key: string
  value: string
  headers: ProduceHeader[]
  partition: string
  timeout_ms: number
  saved_at_ms: number
  /** 模板分类；空串表示未分类（兼容旧模板）。 */
  category: string
  /** 最近一次载入使用的时间戳，0 / 缺失表示从未使用。 */
  last_used_ms: number
}

const STORAGE_KEY = 'kafka.message.templates.v1'

export const messageTemplates = ref<MessageTemplate[]>([])
export const templateState = reactive({
  loaded: false,
  error: '',
  saving: false,
})

function isFormat(value: unknown): value is MessageFormat {
  return value === 'json' || value === 'text' || value === 'raw'
}

function normalize(raw: unknown): MessageTemplate[] {
  if (!Array.isArray(raw)) return []
  const result: MessageTemplate[] = []
  for (const item of raw) {
    if (!item || typeof item !== 'object') continue
    const value = item as Partial<MessageTemplate>
    const name = typeof value.name === 'string' ? value.name.trim() : ''
    if (!name) continue
    const headers: ProduceHeader[] = Array.isArray(value.headers)
      ? value.headers
          .filter(
            (header): header is ProduceHeader =>
              !!header &&
              typeof header === 'object' &&
              typeof (header as ProduceHeader).key === 'string' &&
              typeof (header as ProduceHeader).value === 'string',
          )
          .map((header) => ({ key: header.key, value: header.value }))
      : []
    const timeout = Number(value.timeout_ms)
    const savedAt =
      typeof value.saved_at_ms === 'number' && Number.isFinite(value.saved_at_ms)
        ? value.saved_at_ms
        : Date.now()
    const lastUsed = Number(value.last_used_ms)
    result.push({
      id:
        typeof value.id === 'string' && value.id
          ? value.id
          : `tpl-${savedAt}-${result.length}`,
      name,
      topic: typeof value.topic === 'string' ? value.topic : '',
      format: isFormat(value.format) ? value.format : 'json',
      key: typeof value.key === 'string' ? value.key : '',
      value: typeof value.value === 'string' ? value.value : '',
      headers,
      partition: typeof value.partition === 'string' ? value.partition : '',
      timeout_ms:
        Number.isFinite(timeout) && timeout >= 1000 && timeout <= 25000
          ? Math.round(timeout)
          : 10_000,
      saved_at_ms: savedAt,
      category: typeof value.category === 'string' ? value.category.trim().slice(0, 24) : '',
      last_used_ms:
        Number.isFinite(lastUsed) && lastUsed > 0 ? Math.round(lastUsed) : 0,
    })
  }
  return result
}

export async function loadTemplates(): Promise<void> {
  try {
    const raw = await callHost<unknown>('storage.get', { key: STORAGE_KEY })
    messageTemplates.value = normalize(raw)
    templateState.error = ''
  } catch (err) {
    templateState.error = err instanceof Error ? err.message : String(err)
  } finally {
    templateState.loaded = true
  }
}

export async function saveTemplates(next: MessageTemplate[]): Promise<boolean> {
  templateState.saving = true
  try {
    const normalized = normalize(next)
    await callHost('storage.set', { key: STORAGE_KEY, value: normalized })
    messageTemplates.value = normalized
    templateState.error = ''
    return true
  } catch (err) {
    templateState.error = err instanceof Error ? err.message : String(err)
    return false
  } finally {
    templateState.saving = false
  }
}
