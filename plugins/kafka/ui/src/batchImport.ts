/**
 * 批量消息导入：JSON / NDJSON / CSV 解析、规模限制与预览项编辑辅助。
 * 纯函数模块，不依赖 Vue / Sidecar，便于 Node 单元测试。
 *
 * 设计约束：
 * - 单次导入最多 MAX_IMPORT_MESSAGES 条、文件不超过 MAX_IMPORT_FILE_BYTES，
 *   避免一次导入大量消息撑爆 UI 与内存。
 * - 解析失败只丢弃对应行并给出错误摘要，不伪造消息内容。
 */
import type { MessageFormat, ProduceHeader, ProduceInput } from './produce'

export const MAX_IMPORT_MESSAGES = 500
export const MAX_IMPORT_FILE_BYTES = 2 * 1024 * 1024
export const MAX_VALUE_BYTES = 1024 * 1024
export const MAX_PARSE_ERRORS = 20

export interface BatchMessageItem {
  id: string
  topic: string
  key: string
  value: string
  format: MessageFormat
  headers: ProduceHeader[]
  /** null 表示由 Kafka 分区器自动分配 */
  partition: number | null
  timeout_ms: number
}

export interface ImportParseResult {
  items: BatchMessageItem[]
  errors: string[]
  truncated: boolean
  omitted: number
  totalRows: number
}

export interface BatchSummary {
  total: number
  totalBytes: number
  topics: { topic: string; count: number }[]
  formats: { format: MessageFormat; count: number }[]
}

let idCounter = 0

export function makeBatchItemId(): string {
  idCounter += 1
  if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
    return crypto.randomUUID()
  }
  return `batch-${Date.now()}-${idCounter}`
}

function isFormat(value: unknown): value is MessageFormat {
  return value === 'json' || value === 'text' || value === 'raw'
}

function clampTimeout(value: unknown): number {
  const num = Number(value)
  if (!Number.isFinite(num) || num < 1000 || num > 25000) return 10_000
  return Math.round(num)
}

function parsePartitionField(value: unknown): { value: number | null; error: string } {
  if (value === null || value === undefined || value === '') return { value: null, error: '' }
  const num = Number(value)
  if (!Number.isInteger(num) || num < -1) {
    return { value: null, error: 'Partition 必须为 >= 0 的整数或 -1（自动）' }
  }
  return { value: num < 0 ? null : num, error: '' }
}

function stringifyScalar(value: unknown): string {
  if (value === null || value === undefined) return ''
  if (typeof value === 'string') return value
  if (typeof value === 'number' || typeof value === 'boolean') return String(value)
  return JSON.stringify(value)
}

function normalizeHeaders(value: unknown): { headers: ProduceHeader[]; error: string } {
  if (value === null || value === undefined || value === '') return { headers: [], error: '' }
  if (Array.isArray(value)) {
    const headers: ProduceHeader[] = []
    for (const item of value) {
      if (!item || typeof item !== 'object') {
        return { headers: [], error: 'Headers 数组元素必须为 { key, value } 对象' }
      }
      const header = item as Record<string, unknown>
      const key = stringifyScalar(header.key).trim()
      if (!key) return { headers: [], error: 'Header 名称不能为空' }
      headers.push({ key, value: stringifyScalar(header.value) })
    }
    return { headers, error: '' }
  }
  if (typeof value === 'object') {
    const headers: ProduceHeader[] = []
    for (const [key, headerValue] of Object.entries(value as Record<string, unknown>)) {
      if (!key.trim()) return { headers: [], error: 'Header 名称不能为空' }
      headers.push({ key: key.trim(), value: stringifyScalar(headerValue) })
    }
    return { headers, error: '' }
  }
  if (typeof value === 'string') {
    const text = value.trim()
    if (!text) return { headers: [], error: '' }
    if (text.startsWith('{') || text.startsWith('[')) {
      try {
        return normalizeHeaders(JSON.parse(text))
      } catch {
        return { headers: [], error: 'Headers 字符串不是合法 JSON' }
      }
    }
    // 兼容 key=value;key2=value2 形式
    const headers: ProduceHeader[] = []
    for (const pair of text.split(';')) {
      if (!pair.trim()) continue
      const eq = pair.indexOf('=')
      if (eq <= 0) return { headers: [], error: 'Headers 应为 JSON 或 key=value;key2=value2' }
      headers.push({ key: pair.slice(0, eq).trim(), value: pair.slice(eq + 1) })
    }
    return { headers, error: '' }
  }
  return { headers: [], error: 'Headers 格式不受支持' }
}

function normalizeValue(value: unknown): {
  text: string
  format: MessageFormat | null
  error: string
} {
  if (value === null || value === undefined) {
    return { text: '', format: null, error: '消息 Value 不能为空' }
  }
  if (typeof value === 'string') {
    return { text: value, format: null, error: '' }
  }
  if (typeof value === 'number' || typeof value === 'boolean') {
    return { text: String(value), format: null, error: '' }
  }
  // 对象 / 数组按 JSON 序列化，并默认标记为 json 格式
  try {
    return { text: JSON.stringify(value, null, 2), format: 'json', error: '' }
  } catch {
    return { text: '', format: null, error: '消息 Value 无法序列化为 JSON' }
  }
}

function byteLength(value: string): number {
  if (typeof TextEncoder !== 'undefined') return new TextEncoder().encode(value).length
  return value.length
}

function normalizeObjectRow(
  raw: Record<string, unknown>,
  index: number,
  defaultTopic: string,
): { item: BatchMessageItem | null; error: string } {
  const topicRaw = stringifyScalar(raw.topic).trim()
  const topic = topicRaw || defaultTopic.trim()
  if (!topic) return { item: null, error: `第 ${index} 条缺少 topic` }

  const key = stringifyScalar(raw.key)
  const val = normalizeValue(raw.value ?? raw.payload ?? raw.message)
  if (val.error) return { item: null, error: `第 ${index} 条：${val.error}` }

  let jsonError = ''
  try {
    JSON.parse(val.text)
  } catch (err) {
    jsonError = err instanceof Error ? err.message : String(err)
  }
  let format: MessageFormat
  if (isFormat(raw.format)) {
    format = raw.format
    if (format === 'json' && jsonError) {
      return { item: null, error: `第 ${index} 条 JSON Value 无效：${jsonError}` }
    }
  } else if (val.format) {
    format = val.format
  } else {
    // 未显式指定格式：合法 JSON 视为 json，否则按 text 原样发送
    format = jsonError ? 'text' : 'json'
  }

  const partition = parsePartitionField(raw.partition)
  if (partition.error) return { item: null, error: `第 ${index} 条：${partition.error}` }

  const headers = normalizeHeaders(raw.headers)
  if (headers.error) return { item: null, error: `第 ${index} 条：${headers.error}` }

  const timeout = clampTimeout(raw.timeout_ms)
  if (byteLength(val.text) > MAX_VALUE_BYTES) {
    return { item: null, error: `第 ${index} 条 Value 超过 ${MAX_VALUE_BYTES} 字节上限` }
  }

  return {
    item: {
      id: makeBatchItemId(),
      topic,
      key,
      value: val.text,
      format,
      headers: headers.headers,
      partition: partition.value,
      timeout_ms: timeout,
    },
    error: '',
  }
}

function pushRowResult(
  result: ImportParseResult,
  parsed: { item: BatchMessageItem | null; error: string },
): void {
  result.totalRows += 1
  if (parsed.error) {
    result.omitted += 1
    if (result.errors.length < MAX_PARSE_ERRORS) result.errors.push(parsed.error)
    return
  }
  if (!parsed.item) {
    result.omitted += 1
    return
  }
  if (result.items.length >= MAX_IMPORT_MESSAGES) {
    result.truncated = true
    result.omitted += 1
    return
  }
  result.items.push(parsed.item)
}

/** 解析 JSON 数组 / { messages: [...] } / NDJSON 文本。 */
export function parseJsonImport(text: string, defaultTopic: string): ImportParseResult {
  const result: ImportParseResult = {
    items: [],
    errors: [],
    truncated: false,
    omitted: 0,
    totalRows: 0,
  }
  const trimmed = text.trim()
  if (!trimmed) {
    result.errors.push('导入文件为空')
    return result
  }

  let rows: unknown[] | null = null
  if (trimmed.startsWith('[') || trimmed.startsWith('{')) {
    try {
      const parsed: unknown = JSON.parse(trimmed)
      if (Array.isArray(parsed)) {
        rows = parsed
      } else if (parsed && typeof parsed === 'object') {
        const container = parsed as Record<string, unknown>
        const candidate = container.messages ?? container.items ?? container.records
        if (Array.isArray(candidate)) {
          rows = candidate
        } else if (typeof container.value === 'string' || container.value !== undefined) {
          rows = [container]
        }
      }
    } catch {
      // JSON 整体解析失败时尝试按 NDJSON 逐行解析
    }
  }

  if (rows) {
    rows.forEach((row, index) => {
      if (!row || typeof row !== 'object' || Array.isArray(row)) {
        pushRowResult(result, { item: null, error: `第 ${index + 1} 条不是对象` })
        return
      }
      pushRowResult(result, normalizeObjectRow(row as Record<string, unknown>, index + 1, defaultTopic))
    })
    if (result.totalRows === 0) result.errors.push('未找到可导入的消息数组')
    return result
  }

  // NDJSON：每行一个 JSON 对象
  const lines = text.split(/\r?\n/)
  lines.forEach((line, index) => {
    if (!line.trim()) return
    try {
      const parsed: unknown = JSON.parse(line)
      if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
        pushRowResult(result, { item: null, error: `第 ${index + 1} 行不是 JSON 对象` })
        return
      }
      pushRowResult(result, normalizeObjectRow(parsed as Record<string, unknown>, index + 1, defaultTopic))
    } catch (err) {
      pushRowResult(result, {
        item: null,
        error: `第 ${index + 1} 行 JSON 无效：${err instanceof Error ? err.message : String(err)}`,
      })
    }
  })
  if (result.totalRows === 0 && !result.errors.length) {
    result.errors.push('JSON 内容无法解析为数组、messages 对象或 NDJSON')
  }
  return result
}

/** RFC4180 风格 CSV 解析：支持引号包裹、字段内逗号 / 换行与 "" 转义。 */
export function parseCsvRows(text: string): string[][] {
  const rows: string[][] = []
  let row: string[] = []
  let field = ''
  let inQuotes = false
  const input = text.replace(/^\uFEFF/, '')
  for (let i = 0; i < input.length; i += 1) {
    const ch = input[i]
    if (inQuotes) {
      if (ch === '"') {
        if (input[i + 1] === '"') {
          field += '"'
          i += 1
        } else {
          inQuotes = false
        }
      } else {
        field += ch
      }
      continue
    }
    if (ch === '"' && field === '') {
      inQuotes = true
    } else if (ch === ',') {
      row.push(field)
      field = ''
    } else if (ch === '\r') {
      if (input[i + 1] === '\n') i += 1
      row.push(field)
      rows.push(row)
      row = []
      field = ''
    } else if (ch === '\n') {
      row.push(field)
      rows.push(row)
      row = []
      field = ''
    } else {
      field += ch
    }
  }
  if (field !== '' || row.length > 0) {
    row.push(field)
    rows.push(row)
  }
  return rows.filter((cells) => cells.some((cell) => cell.trim() !== ''))
}

const CSV_ALIASES: Record<string, string> = {
  topic: 'topic',
  key: 'key',
  message_key: 'key',
  value: 'value',
  payload: 'value',
  message: 'value',
  format: 'format',
  value_format: 'format',
  partition: 'partition',
  partition_id: 'partition',
  headers: 'headers',
  timeout_ms: 'timeout_ms',
  timeout: 'timeout_ms',
}

const CSV_POSITIONAL = ['topic', 'key', 'value', 'format', 'partition', 'headers', 'timeout_ms']

/** 解析 CSV 文件；支持带表头或无表头（topic,key,value,format,partition,headers,timeout_ms）。 */
export function parseCsvImport(text: string, defaultTopic: string): ImportParseResult {
  const result: ImportParseResult = {
    items: [],
    errors: [],
    truncated: false,
    omitted: 0,
    totalRows: 0,
  }
  const rows = parseCsvRows(text)
  if (!rows.length) {
    result.errors.push('CSV 文件为空')
    return result
  }

  const first = rows[0].map((cell) => cell.trim().toLowerCase())
  const mapped = first.map((cell) => CSV_ALIASES[cell] ?? '')
  const hasHeader = mapped.includes('value') && (mapped.includes('topic') || mapped.includes('key'))
  const columns = hasHeader ? mapped : CSV_POSITIONAL
  const dataRows = hasHeader ? rows.slice(1) : rows

  if (!hasHeader && dataRows[0].length === 2) {
    // 两列无表头按 key,value 解释
    columns.splice(0, 2, 'key', 'value')
  }

  dataRows.forEach((cells, index) => {
    const obj: Record<string, unknown> = {}
    columns.forEach((column, colIndex) => {
      if (column && colIndex < cells.length) obj[column] = cells[colIndex]
    })
    pushRowResult(result, normalizeObjectRow(obj, index + 1, defaultTopic))
  })
  if (result.totalRows === 0) result.errors.push('CSV 中未找到可导入的消息行')
  return result
}

/** 按文件名后缀自动分派 JSON / NDJSON / CSV 解析。 */
export function parseBatchImport(
  text: string,
  filename: string,
  defaultTopic: string,
): ImportParseResult {
  const bytes = byteLength(text)
  if (bytes > MAX_IMPORT_FILE_BYTES) {
    return {
      items: [],
      errors: [`文件超过 ${(MAX_IMPORT_FILE_BYTES / 1024 / 1024).toFixed(0)} MiB 上限`],
      truncated: false,
      omitted: 0,
      totalRows: 0,
    }
  }
  const lower = filename.toLowerCase()
  if (lower.endsWith('.csv') || lower.endsWith('.tsv')) {
    return parseCsvImport(text, defaultTopic)
  }
  return parseJsonImport(text, defaultTopic)
}

/** 上移 / 下移，返回新数组；越界时原样返回。 */
export function moveBatchItem<T>(items: T[], from: number, to: number): T[] {
  if (from < 0 || from >= items.length || to < 0 || to >= items.length || from === to) {
    return items
  }
  const next = items.slice()
  const [moved] = next.splice(from, 1)
  next.splice(to, 0, moved)
  return next
}

/** 按 id 局部更新一条预览项，返回新数组。 */
export function updateBatchItem<T extends { id: string }>(
  items: T[],
  id: string,
  patch: Partial<T>,
): T[] {
  return items.map((item) => (item.id === id ? { ...item, ...patch } : item))
}

export function summarizeBatchItems(items: BatchMessageItem[]): BatchSummary {
  const topicMap = new Map<string, number>()
  const formatMap = new Map<MessageFormat, number>()
  let totalBytes = 0
  for (const item of items) {
    topicMap.set(item.topic, (topicMap.get(item.topic) ?? 0) + 1)
    formatMap.set(item.format, (formatMap.get(item.format) ?? 0) + 1)
    totalBytes +=
      byteLength(item.key) +
      byteLength(item.value) +
      item.headers.reduce((sum, h) => sum + byteLength(h.key) + byteLength(h.value), 0)
  }
  return {
    total: items.length,
    totalBytes,
    topics: [...topicMap.entries()]
      .map(([topic, count]) => ({ topic, count }))
      .sort((a, b) => b.count - a.count),
    formats: [...formatMap.entries()]
      .map(([format, count]) => ({ format, count }))
      .sort((a, b) => b.count - a.count),
  }
}

/** 将预览项转换为 Sidecar produce RPC 请求参数。 */
export function batchItemToProduceInput(
  item: BatchMessageItem,
  connectionId: string,
): ProduceInput {
  return {
    connection_id: connectionId,
    topic: item.topic,
    key: item.key || null,
    value: item.value,
    value_format: item.format,
    headers: item.headers.map((header) => ({ key: header.key.trim(), value: header.value })),
    partition: item.partition,
    timeout_ms: item.timeout_ms,
  }
}
