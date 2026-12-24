import assert from 'node:assert/strict'
import test from 'node:test'
import {
  MAX_IMPORT_FILE_BYTES,
  MAX_IMPORT_MESSAGES,
  batchItemToProduceInput,
  moveBatchItem,
  parseBatchImport,
  parseCsvImport,
  parseCsvRows,
  parseJsonImport,
  summarizeBatchItems,
  updateBatchItem,
} from './batchImport.ts'

test('JSON 数组支持对象 Value、Headers 映射与 Partition 归一化', () => {
  const result = parseJsonImport(
    JSON.stringify([
      {
        topic: 'orders',
        key: 'k1',
        value: { orderId: 1, amount: 9.9 },
        headers: { source: 'miyo', trace: 'abc' },
        partition: 2,
        timeout_ms: 5000,
      },
      { key: 'k2', value: 'plain text', format: 'text', partition: -1 },
    ]),
    'default-topic',
  )
  assert.equal(result.errors.length, 0)
  assert.equal(result.items.length, 2)
  assert.equal(result.items[0].topic, 'orders')
  assert.equal(result.items[0].format, 'json')
  assert.deepEqual(JSON.parse(result.items[0].value), { orderId: 1, amount: 9.9 })
  assert.deepEqual(result.items[0].headers, [
    { key: 'source', value: 'miyo' },
    { key: 'trace', value: 'abc' },
  ])
  assert.equal(result.items[0].partition, 2)
  assert.equal(result.items[0].timeout_ms, 5000)
  assert.equal(result.items[1].topic, 'default-topic')
  assert.equal(result.items[1].format, 'text')
  assert.equal(result.items[1].partition, null)
})

test('JSON 支持 messages 包装与 NDJSON', () => {
  const wrapped = parseJsonImport(
    JSON.stringify({ messages: [{ topic: 't', value: 'a' }, { topic: 't', value: 'b' }] }),
    '',
  )
  assert.equal(wrapped.items.length, 2)
  const ndjson = parseJsonImport('{"topic":"t","value":"a"}\n{"topic":"t","value":"b"}\n', 't')
  assert.equal(ndjson.items.length, 2)
  assert.deepEqual(ndjson.items.map((i) => i.value), ['a', 'b'])
})

test('无效 JSON 行只跳过该行并给出错误，不伪造消息', () => {
  const result = parseJsonImport(
    '{"topic":"t","value":"ok"}\n{"topic":"t","value":}\n{"topic":"t","value":"bad","format":"json"}\n',
    't',
  )
  assert.equal(result.items.length, 1)
  assert.equal(result.items[0].value, 'ok')
  assert.equal(result.errors.length, 2)
  assert.equal(result.omitted, 2)
})

test('CSV 解析支持引号内逗号、换行与双引号转义', () => {
  const rows = parseCsvRows('topic,key,value\norders,k1,"hello, ""world"""\norders,k2,"line1\nline2"\n')
  assert.equal(rows.length, 3)
  assert.equal(rows[1][2], 'hello, "world"')
  assert.equal(rows[2][2], 'line1\nline2')
  const result = parseCsvImport('topic,key,value,format,partition\norders,k1,"{""a"":1,""b"":2}",json,1\n', '')
  assert.equal(result.items.length, 1)
  assert.deepEqual(JSON.parse(result.items[0].value), { a: 1, b: 2 })
  assert.equal(result.items[0].partition, 1)
})

test('CSV 无表头按 topic,key,value 或 key,value 推断', () => {
  const three = parseCsvImport('orders,k1,hello', 'fallback')
  assert.equal(three.items.length, 1)
  assert.equal(three.items[0].topic, 'orders')
  assert.equal(three.items[0].key, 'k1')
  assert.equal(three.items[0].value, 'hello')
  const two = parseCsvImport('k1,hello', 'fallback')
  assert.equal(two.items.length, 1)
  assert.equal(two.items[0].topic, 'fallback')
  assert.equal(two.items[0].key, 'k1')
})

test('单次导入规模与文件大小上限生效', () => {
  const many = Array.from({ length: MAX_IMPORT_MESSAGES + 25 }, (_, i) => ({
    topic: 't',
    value: `v${i}`,
  }))
  const capped = parseBatchImport(JSON.stringify(many), 'messages.json', 't')
  assert.equal(capped.items.length, MAX_IMPORT_MESSAGES)
  assert.equal(capped.truncated, true)
  assert.equal(capped.omitted, 25)
  const huge = 'x'.repeat(MAX_IMPORT_FILE_BYTES + 1)
  const rejected = parseBatchImport(huge, 'huge.json', '')
  assert.equal(rejected.items.length, 0)
  assert.match(rejected.errors[0], /MiB/)
})

test('预览项重排、局部更新与汇总', () => {
  const parsed = parseJsonImport(
    JSON.stringify([
      { topic: 'a', value: '1', format: 'text' },
      { topic: 'b', value: '2', format: 'text' },
      { topic: 'a', value: '3', format: 'text' },
    ]),
    '',
  )
  const items = parsed.items
  const moved = moveBatchItem(items, 2, 0)
  assert.deepEqual(moved.map((i) => i.value), ['3', '1', '2'])
  assert.equal(items[0].value, '1') // 原数组不变
  const updated = updateBatchItem(items, items[1].id, { key: 'new-key' })
  assert.equal(updated[1].key, 'new-key')
  const summary = summarizeBatchItems(items)
  assert.equal(summary.total, 3)
  assert.deepEqual(summary.topics, [
    { topic: 'a', count: 2 },
    { topic: 'b', count: 1 },
  ])
  const input = batchItemToProduceInput(items[0], 'conn-1')
  assert.equal(input.connection_id, 'conn-1')
  assert.equal(input.value, '1')
  assert.equal(input.partition, null)
})
