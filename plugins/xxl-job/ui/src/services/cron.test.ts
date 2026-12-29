import test from 'node:test'
import assert from 'node:assert/strict'
import { isValidTimeZone, nextCronTimes, nextCronTimesInZone, parseCron } from './cron.ts'

test('validates and computes next times for daily cron', () => {
  const result = nextCronTimes('0 0 2 * * ?', 3, new Date(2026, 11, 29, 10, 0, 0))
  assert.equal(result.ok, true)
  if (result.ok) {
    assert.equal(result.times.length, 3)
    assert.equal(result.times[0], '2026-12-30 02:00:00')
    assert.equal(result.times[1], '2026-12-31 02:00:00')
  }
})

test('requires exactly one of day-of-month and day-of-week to be ?', () => {
  const result = parseCron('0 0 2 * * *')
  assert.equal(result.ok, false)
  if (!result.ok) assert.equal(result.error.code, 'day_relation')
})

test('reports field and token for invalid values', () => {
  const result = parseCron('0 61 2 * * ?')
  assert.equal(result.ok, false)
  if (!result.ok) {
    assert.equal(result.error.code, 'out_of_range')
    assert.equal(result.error.field, 'minute')
    assert.equal(result.error.token, '61')
  }
})

test('rejects question mark outside day fields and wrong field count', () => {
  const q = parseCron('0 ? 2 * * ?')
  assert.equal(q.ok, false)
  if (!q.ok) {
    assert.equal(q.error.code, 'question_mark')
    assert.equal(q.error.field, 'minute')
  }
  const count = parseCron('* * * *')
  assert.equal(count.ok, false)
  if (!count.ok) assert.equal(count.error.code, 'field_count')
})

test('marks L/W/# syntax as locally unsupported without calling it invalid', () => {
  const result = parseCron('0 0 2 L * ?')
  assert.equal(result.ok, false)
  if (!result.ok) {
    assert.equal(result.error.kind, 'unsupported')
    assert.equal(result.error.code, 'unsupported_syntax')
  }
})

test('supports month/day names and lists', () => {
  const result = nextCronTimes('0 0 9 ? * MON-FRI', 2, new Date(2026, 11, 29, 10, 0, 0))
  assert.equal(result.ok, true)
  if (result.ok) {
    assert.equal(result.times[0], '2026-12-30 09:00:00')
    assert.equal(result.times[1], '2026-12-31 09:00:00')
  }
})

test('computes next times in a requested time zone', () => {
  const from = new Date('2026-12-29T18:00:00Z')
  const shanghai = nextCronTimesInZone('0 0 2 * * ?', 2, 'Asia/Shanghai', from)
  assert.equal(shanghai.ok, true)
  if (shanghai.ok) {
    assert.deepEqual(shanghai.times, ['2026-12-31 02:00:00', '2027-01-01 02:00:00'])
  }
  const utc = nextCronTimesInZone('0 0 2 * * ?', 1, 'UTC', from)
  assert.equal(utc.ok, true)
  if (utc.ok) assert.equal(utc.times[0], '2026-12-30 02:00:00')
  assert.equal(isValidTimeZone('Asia/Shanghai'), true)
  assert.equal(isValidTimeZone('Not/AZone'), false)
})

test('handles leap years and month-end boundaries', () => {
  const leap = nextCronTimesInZone('0 0 0 29 2 ?', 2, 'UTC', new Date('2026-03-01T00:00:00Z'))
  assert.equal(leap.ok, true)
  if (leap.ok) {
    assert.deepEqual(leap.times, ['2028-02-29 00:00:00', '2032-02-29 00:00:00'])
  }
  const monthEnd = nextCronTimesInZone(
    '0 0 0 31 * ?',
    2,
    'UTC',
    new Date('2026-05-31T12:00:00Z'),
  )
  assert.equal(monthEnd.ok, true)
  if (monthEnd.ok) {
    assert.deepEqual(monthEnd.times, ['2026-07-31 00:00:00', '2026-08-31 00:00:00'])
  }
})

test('skips DST gap wall times in zones with daylight saving', () => {
  const result = nextCronTimesInZone(
    '0 30 2 * * ?',
    1,
    'America/New_York',
    new Date('2027-03-13T17:00:00Z'),
  )
  assert.equal(result.ok, true)
  if (result.ok) assert.equal(result.times[0], '2027-03-15 02:30:00')
})

test('rejects invalid time zones', () => {
  const result = nextCronTimesInZone('0 0 2 * * ?', 1, 'Bad/Zone', new Date())
  assert.equal(result.ok, false)
})
