import { describe, expect, it } from 'vitest'
import { cronFieldRows } from './cronDisplay'

describe('cron field breakdown', () => {
  it('maps six-field expressions to parsed values', () => {
    const rows = cronFieldRows('0 0/5 * * * ?')
    expect(rows.map((row) => row.field)).toEqual([
      'second',
      'minute',
      'hour',
      'dayOfMonth',
      'month',
      'dayOfWeek',
    ])
    expect(rows[0].raw).toBe('0')
    expect(rows[0].values).toEqual([0])
    expect(rows[1].values).toEqual([0, 5, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55])
    expect(rows[1].summary).toContain('0, 5, 10')
    expect(rows[3].isAll).toBe(true)
    expect(rows[5].isAll).toBe(true)
  })

  it('keeps raw tokens when local parsing does not support complex syntax', () => {
    const rows = cronFieldRows('0 0 2 L * ?')
    expect(rows).toHaveLength(6)
    expect(rows[3].raw).toBe('L')
    expect(rows[0].values).toEqual([0])
    expect(rows[3].values).toBeNull()
    expect(rows[3].summary).toBe('')
    expect(rows[3].error).not.toBeNull()
  })

  it('returns no rows for an empty expression', () => {
    expect(cronFieldRows('   ')).toEqual([])
  })
})
