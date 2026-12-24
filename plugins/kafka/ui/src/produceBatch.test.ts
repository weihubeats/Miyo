import assert from 'node:assert/strict'
import test from 'node:test'
import {
  TIMEOUT_ERROR_CODE,
  deliveryStateForResult,
  effectiveDelayMs,
  mergeBatchRecords,
  selectRetryableItemIds,
  summarizeBatchDelivery,
  type BatchDeliveryRecord,
} from './produceBatch.ts'

function record(itemId: string, seq: number, state: BatchDeliveryRecord['state']): BatchDeliveryRecord {
  return {
    itemId,
    seq,
    at: seq,
    state,
    topic: 'orders',
    partition: 0,
    offset: seq,
    timestamp_ms: null,
    key: '',
    message_bytes: 10,
    duration_ms: 5,
  }
}

test('间隔与速率限制取更严格值', () => {
  assert.equal(effectiveDelayMs(0, 0), 0)
  assert.equal(effectiveDelayMs(200, 0), 200)
  assert.equal(effectiveDelayMs(0, 10), 100)
  assert.equal(effectiveDelayMs(50, 10), 100)
  assert.equal(effectiveDelayMs(500, 10), 500)
  assert.equal(effectiveDelayMs(0, 200), 10) // 限速上限 100/s
})

test('超时单独标记为不确定，与明确失败区分', () => {
  assert.equal(deliveryStateForResult(true), 'success')
  assert.equal(deliveryStateForResult(false, 'ADMIN_FAILED'), 'failed')
  assert.equal(deliveryStateForResult(false, TIMEOUT_ERROR_CODE), 'timeout_uncertain')
})

test('重试选择、最新结果合并与统计', () => {
  const initial = [
    record('a', 1, 'success'),
    record('b', 2, 'failed'),
    record('c', 3, 'timeout_uncertain'),
  ]
  assert.deepEqual(selectRetryableItemIds(initial), ['b', 'c'])
  const merged = mergeBatchRecords(initial, [record('b', 4, 'success'), record('c', 5, 'failed')])
  assert.equal(merged.length, 3)
  assert.equal(merged.find((r) => r.itemId === 'b')?.state, 'success')
  assert.deepEqual(selectRetryableItemIds(merged), ['c'])
  const stats = summarizeBatchDelivery(['a', 'b', 'c', 'd'], merged)
  assert.deepEqual(stats, { total: 4, success: 2, failed: 1, uncertain: 0, pending: 1 })
})
