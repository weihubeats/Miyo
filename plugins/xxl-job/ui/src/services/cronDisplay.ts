import { parseCronFieldValue, type CronError, type CronField } from './cron'

export interface CronFieldRow {
  field: CronField
  raw: string
  values: number[] | null
  isAll: boolean
  summary: string
  error: CronError | null
}

const FIELD_SPECS: { field: CronField; min: number; max: number }[] = [
  { field: 'second', min: 0, max: 59 },
  { field: 'minute', min: 0, max: 59 },
  { field: 'hour', min: 0, max: 23 },
  { field: 'dayOfMonth', min: 1, max: 31 },
  { field: 'month', min: 1, max: 12 },
  { field: 'dayOfWeek', min: 1, max: 7 },
  { field: 'year', min: 1970, max: 2199 },
]

export function cronFieldRows(expression: string): CronFieldRow[] {
  const rawFields = expression.trim().split(/\s+/).filter(Boolean)
  if (rawFields.length === 0) return []
  const specs =
    rawFields.length === 7
      ? FIELD_SPECS
      : rawFields.length === 6
        ? FIELD_SPECS.slice(0, 6)
        : FIELD_SPECS.slice(0, Math.min(rawFields.length, 7))
  return specs.map((spec, index) => {
    const raw = rawFields[index] ?? ''
    const outcome = parseCronFieldValue(spec.field, raw)
    if (!outcome.ok) {
      return {
        field: spec.field,
        raw,
        values: null,
        isAll: false,
        summary: '',
        error: outcome.error,
      }
    }
    const values = outcome.values
    const isAll = values.length === spec.max - spec.min + 1
    const shown = values.slice(0, 24)
    return {
      field: spec.field,
      raw,
      values,
      isAll,
      summary: isAll ? '' : `${shown.join(', ')}${values.length > shown.length ? ', …' : ''}`,
      error: null,
    }
  })
}
