import assert from 'node:assert/strict'
import test from 'node:test'
import { compareMessages, diffJsonValues, diffTextLines } from './messageDiff.ts'
import type { TopicMessageView } from './topicInsights.ts'

function message(overrides: Partial<TopicMessageView> = {}): TopicMessageView {
  return {
    topic: 'orders',
    partition: 0,
    offset: 10,
    timestamp_ms: 1_700_000_000_000,
    key: 'order-1',
    value: '{"amount":1,"status":"NEW"}',
    headers: [{ key: 'trace', value: 'a' }],
    ...overrides,
  }
}

test('JSON Value 结构化 Diff 输出路径与增改删', () => {
  const result = diffJsonValues(
    { amount: 1, status: 'NEW', old: true },
    { amount: 2, status: 'NEW', extra: 3 },
  )
  assert.equal(result.truncated, false)
  assert.deepEqual(
    result.lines.map((line) => [line.type, line.path]),
    [
      ['changed', '$.amount'],
      ['added', '$.extra'],
      ['removed', '$.old'],
      ['same', '$.status'],
    ],
  )
  const changed = result.lines.find((line) => line.path === '$.amount')
  assert.equal(changed?.left, '1')
  assert.equal(changed?.right, '2')
})

test('非 JSON Value 使用文本行 Diff', () => {
  const result = diffTextLines('line1\nline2\nline3', 'line1\nline2-changed\nline3\nline4')
  assert.deepEqual(
    result.lines.map((line) => line.type),
    ['same', 'removed', 'added', 'same', 'added'],
  )
})

test('compareMessages 覆盖 Key / Value / Headers / Partition / Offset / Timestamp', () => {
  const left = message()
  const right = message({
    partition: 1,
    offset: 11,
    timestamp_ms: 1_700_000_001_000,
    key: 'order-2',
    value: '{"amount":2,"status":"NEW"}',
    headers: [{ key: 'trace', value: 'b' }],
  })
  const comparison = compareMessages(left, right)
  assert.equal(comparison.equal, false)
  assert.equal(comparison.valueMode, 'json')
  assert.deepEqual(comparison.changedFields, [
    'Key',
    'Value',
    'Headers',
    'Partition',
    'Offset',
    'Timestamp',
  ])
  const valueField = comparison.fields.find((field) => field.field === 'value')
  assert.equal(valueField?.mode, 'json')
  assert.equal(valueField?.lines.some((line) => line.path === '$.amount' && line.type === 'changed'), true)
})

test('相同消息对比 equal=true，JSON 与文本混合时退化为文本 Diff', () => {
  assert.equal(compareMessages(message(), message()).equal, true)
  const mixed = compareMessages(message(), message({ value: 'plain text' }))
  assert.equal(mixed.valueMode, 'text')
  assert.equal(mixed.fields.find((field) => field.field === 'value')?.mode, 'text')
})

test('差异行数超过上限时截断而非伪造', () => {
  const left = Object.fromEntries(Array.from({ length: 600 }, (_, i) => [`k${i}`, i]))
  const right = Object.fromEntries(Array.from({ length: 600 }, (_, i) => [`k${i}`, i + 1]))
  const result = diffJsonValues(left, right)
  assert.equal(result.truncated, true)
  assert.ok(result.lines.length <= 501)
})
