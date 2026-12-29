import test from 'node:test'
import assert from 'node:assert/strict'
import { formatUptime } from './format.ts'

test('formatUptime keeps seconds for short durations', () => {
  assert.equal(formatUptime(0), '0 秒')
  assert.equal(formatUptime(59_999), '59 秒')
})

test('formatUptime renders minutes and hours', () => {
  assert.equal(formatUptime(61_000), '1 分 1 秒')
  assert.equal(formatUptime(3_661_000), '1 小时 1 分')
  assert.equal(formatUptime(-1000), '0 秒')
})
