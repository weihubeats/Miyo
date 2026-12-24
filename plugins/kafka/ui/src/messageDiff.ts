/**
 * 两条 Kafka 消息的结构化对比。
 * - JSON Value 递归按路径（$.a.b / $.items[0]）做结构化 Diff；
 * - 非 JSON Value 做基于 LCS 的文本行 Diff；
 * - 同时覆盖 Key、Headers、Partition、Offset、Timestamp。
 * 纯函数模块，不依赖 Vue / Sidecar，便于 Node 单元测试。
 */
import type { ConsumeHeader } from './consume'
import type { TopicMessageView } from './topicInsights'

export type DiffLineType = 'same' | 'added' | 'removed' | 'changed'
export type DiffMode = 'json' | 'text' | 'scalar' | 'headers'

export interface DiffLine {
  type: DiffLineType
  path?: string
  left?: string
  right?: string
}

export interface FieldDiff {
  field: 'key' | 'value' | 'headers' | 'partition' | 'offset' | 'timestamp'
  label: string
  changed: boolean
  left: string
  right: string
  mode: DiffMode
  lines: DiffLine[]
  truncated: boolean
}

export interface MessageComparison {
  leftRef: string
  rightRef: string
  equal: boolean
  changedFields: string[]
  valueMode: 'json' | 'text'
  fields: FieldDiff[]
}

export const MAX_DIFF_LINES = 500
export const MAX_TEXT_LINES_PER_SIDE = 300

function renderValue(value: unknown): string {
  if (value === undefined) return '—'
  if (value === null) return 'null'
  if (typeof value === 'string') return value
  if (typeof value === 'number' || typeof value === 'boolean') return String(value)
  try {
    return JSON.stringify(value)
  } catch {
    return String(value)
  }
}

export function tryParseJson(value?: string | null): { ok: true; data: unknown } | { ok: false } {
  if (!value || !value.trim()) return { ok: false }
  try {
    return { ok: true, data: JSON.parse(value) }
  } catch {
    return { ok: false }
  }
}

function isPlainObject(value: unknown): value is Record<string, unknown> {
  return !!value && typeof value === 'object' && !Array.isArray(value)
}

/** 递归结构化 Diff；达到上限后截断，不伪造后续差异。 */
export function diffJsonValues(
  left: unknown,
  right: unknown,
  maxLines = MAX_DIFF_LINES,
): { lines: DiffLine[]; truncated: boolean } {
  const lines: DiffLine[] = []
  let truncated = false
  const visit = (a: unknown, b: unknown, path: string, depth: number): void => {
    if (truncated) return
    if (lines.length >= maxLines) {
      truncated = true
      lines.push({ type: 'changed', path, left: '…', right: '…（差异行数超过上限，已截断）' })
      return
    }
    if (isPlainObject(a) && isPlainObject(b)) {
      const keys = [...new Set([...Object.keys(a), ...Object.keys(b)])].sort()
      for (const key of keys) {
        if (truncated) return
        const childPath = `${path}.${key}`
        if (!(key in a)) {
          lines.push({ type: 'added', path: childPath, right: renderValue(b[key]) })
        } else if (!(key in b)) {
          lines.push({ type: 'removed', path: childPath, left: renderValue(a[key]) })
        } else {
          visit(a[key], b[key], childPath, depth + 1)
        }
      }
      return
    }
    if (Array.isArray(a) && Array.isArray(b)) {
      const length = Math.max(a.length, b.length)
      for (let index = 0; index < length; index += 1) {
        if (truncated) return
        const childPath = `${path}[${index}]`
        if (index >= a.length) {
          lines.push({ type: 'added', path: childPath, right: renderValue(b[index]) })
        } else if (index >= b.length) {
          lines.push({ type: 'removed', path: childPath, left: renderValue(a[index]) })
        } else {
          visit(a[index], b[index], childPath, depth + 1)
        }
      }
      return
    }
    const leftText = renderValue(a)
    const rightText = renderValue(b)
    if (leftText === rightText) {
      lines.push({ type: 'same', path, left: leftText, right: rightText })
    } else {
      lines.push({ type: 'changed', path, left: leftText, right: rightText })
    }
  }
  visit(left, right, '$', 0)
  return { lines, truncated }
}

/** 非 JSON 文本按行做 LCS Diff；超限部分截断。 */
export function diffTextLines(
  left: string,
  right: string,
  maxLinesPerSide = MAX_TEXT_LINES_PER_SIDE,
): { lines: DiffLine[]; truncated: boolean } {
  const leftAll = left.split(/\r?\n/)
  const rightAll = right.split(/\r?\n/)
  const truncated = leftAll.length > maxLinesPerSide || rightAll.length > maxLinesPerSide
  const a = leftAll.slice(0, maxLinesPerSide)
  const b = rightAll.slice(0, maxLinesPerSide)
  const n = a.length
  const m = b.length
  // LCS 动态规划表；两侧各最多 300 行，内存/耗时可控。
  const dp: Uint16Array[] = Array.from({ length: n + 1 }, () => new Uint16Array(m + 1))
  for (let i = n - 1; i >= 0; i -= 1) {
    for (let j = m - 1; j >= 0; j -= 1) {
      dp[i][j] = a[i] === b[j] ? dp[i + 1][j + 1] + 1 : Math.max(dp[i + 1][j], dp[i][j + 1])
    }
  }
  const lines: DiffLine[] = []
  let i = 0
  let j = 0
  while (i < n && j < m) {
    if (a[i] === b[j]) {
      lines.push({ type: 'same', left: a[i], right: b[j] })
      i += 1
      j += 1
    } else if (dp[i + 1][j] >= dp[i][j + 1]) {
      lines.push({ type: 'removed', left: a[i] })
      i += 1
    } else {
      lines.push({ type: 'added', right: b[j] })
      j += 1
    }
  }
  while (i < n) {
    lines.push({ type: 'removed', left: a[i] })
    i += 1
  }
  while (j < m) {
    lines.push({ type: 'added', right: b[j] })
    j += 1
  }
  if (truncated) {
    lines.push({ type: 'changed', left: '…', right: '…（文本超过行数上限，已截断）' })
  }
  return { lines, truncated }
}

function normalizeHeaders(headers?: ConsumeHeader[] | null): Record<string, string[]> {
  const out: Record<string, string[]> = {}
  for (const header of headers ?? []) {
    if (!header || typeof header.key !== 'string') continue
    const list = out[header.key] ?? []
    list.push(header.value ?? '')
    out[header.key] = list
  }
  return out
}

function formatTime(value?: number | null): string {
  if (value === null || value === undefined || !Number.isFinite(value)) return '—'
  return new Date(value).toISOString()
}

function scalarField(
  field: FieldDiff['field'],
  label: string,
  left: string,
  right: string,
): FieldDiff {
  return {
    field,
    label,
    changed: left !== right,
    left,
    right,
    mode: 'scalar',
    lines:
      left === right
        ? [{ type: 'same', left, right }]
        : [
            { type: 'removed', left },
            { type: 'added', right },
          ],
    truncated: false,
  }
}

/** 对比两条消息的全部关键字段。 */
export function compareMessages(left: TopicMessageView, right: TopicMessageView): MessageComparison {
  const leftRef = `${left.topic || '—'} P${left.partition} O${left.offset}`
  const rightRef = `${right.topic || '—'} P${right.partition} O${right.offset}`
  const leftKey = left.key ?? ''
  const rightKey = right.key ?? ''
  const leftValue = left.value ?? ''
  const rightValue = right.value ?? ''

  const leftJson = tryParseJson(leftValue)
  const rightJson = tryParseJson(rightValue)
  const valueMode: 'json' | 'text' = leftJson.ok && rightJson.ok ? 'json' : 'text'
  const valueDiff =
    leftJson.ok && rightJson.ok
      ? diffJsonValues(leftJson.data, rightJson.data)
      : diffTextLines(leftValue, rightValue)

  const leftKeyJson = tryParseJson(leftKey)
  const rightKeyJson = tryParseJson(rightKey)
  const keyDiff =
    leftKeyJson.ok && rightKeyJson.ok
      ? diffJsonValues(leftKeyJson.data, rightKeyJson.data)
      : diffTextLines(leftKey, rightKey)

  const headerDiff = diffJsonValues(
    normalizeHeaders(left.headers),
    normalizeHeaders(right.headers),
  )

  const fields: FieldDiff[] = [
    {
      field: 'key',
      label: 'Key',
      changed: leftKey !== rightKey,
      left: leftKey || '—',
      right: rightKey || '—',
      mode: 'scalar',
      lines: keyDiff.lines,
      truncated: keyDiff.truncated,
    },
    {
      field: 'value',
      label: 'Value',
      changed: leftValue !== rightValue,
      left: leftValue || '—',
      right: rightValue || '—',
      mode: valueMode,
      lines: valueDiff.lines,
      truncated: valueDiff.truncated,
    },
    {
      field: 'headers',
      label: 'Headers',
      changed: headerDiff.lines.some((line) => line.type !== 'same'),
      left: (left.headers?.length ?? 0) ? JSON.stringify(normalizeHeaders(left.headers), null, 2) : '—',
      right: (right.headers?.length ?? 0) ? JSON.stringify(normalizeHeaders(right.headers), null, 2) : '—',
      mode: 'headers',
      lines: headerDiff.lines,
      truncated: headerDiff.truncated,
    },
    scalarField('partition', 'Partition', String(left.partition), String(right.partition)),
    scalarField('offset', 'Offset', String(left.offset), String(right.offset)),
    scalarField('timestamp', 'Timestamp', formatTime(left.timestamp_ms), formatTime(right.timestamp_ms)),
  ]

  return {
    leftRef,
    rightRef,
    equal: fields.every((field) => !field.changed),
    changedFields: fields.filter((field) => field.changed).map((field) => field.label),
    valueMode,
    fields,
  }
}
