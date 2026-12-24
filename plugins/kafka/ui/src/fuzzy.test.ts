import assert from 'node:assert/strict'
import test from 'node:test'
import { fuzzyMatchScore, fuzzyScore } from './fuzzy.ts'

test('精确与子串命中优先于子序列命中', () => {
  const exact = fuzzyScore('orders-created', 'orders-created')
  const substring = fuzzyScore('orders-created', 'created')
  const subsequence = fuzzyScore('orders-created', 'ocr')
  assert.equal(exact, 1000)
  assert.ok(substring > subsequence)
  assert.ok(substring < 1000)
  assert.ok(subsequence >= 0)
})

test('大小写不敏感，词边界命中得分更高', () => {
  const boundary = fuzzyScore('acquiring-order-paid', 'aop')
  const middle = fuzzyScore('aaorderppaid', 'aop')
  assert.ok(boundary > middle)
  assert.ok(fuzzyMatchScore('ORDERS-CREATED', 'orders') >= 0)
})

test('多词查询要求所有词都命中，任一未命中返回 -1', () => {
  assert.ok(fuzzyMatchScore('acquiring-wallet-order-dlq', 'wallet order') >= 0)
  assert.equal(fuzzyMatchScore('acquiring-wallet-order-dlq', 'wallet payment'), -1)
  assert.equal(fuzzyMatchScore('orders-created', 'order zzz'), -1)
})

test('空查询命中所有 Topic 且按名称排序稳定', () => {
  assert.equal(fuzzyMatchScore('anything', '   '), 0)
  const names = ['orders-created', 'acquiring-order-paid', 'billing-order']
  const ranked = names
    .map((name) => ({ name, score: fuzzyMatchScore(name, 'order') }))
    .sort((a, b) => b.score - a.score || a.name.localeCompare(b.name))
  assert.equal(ranked.length, 3)
  assert.ok(ranked.every((row) => row.score >= 0))
})
