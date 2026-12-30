// XXL-JOB 使用 Quartz 风格 6/7 段 Cron：秒 分 时 日 月 周 [年]。
// 本地解析只用于编辑期快速校验与 Admin nextTriggerTime 交叉验证；
// 最终展示与保存提示始终以 Admin 返回为准。

export type CronField =
  | 'second'
  | 'minute'
  | 'hour'
  | 'dayOfMonth'
  | 'month'
  | 'dayOfWeek'
  | 'year'

export interface CronError {
  kind: 'invalid' | 'unsupported'
  code:
    | 'empty'
    | 'field_count'
    | 'question_mark'
    | 'invalid_token'
    | 'out_of_range'
    | 'day_relation'
    | 'no_future'
    | 'unsupported_syntax'
  field?: CronField
  token?: string
}

export interface CronSets {
  seconds: Set<number>
  minutes: Set<number>
  hours: Set<number>
  daysOfMonth: Set<number>
  months: Set<number>
  daysOfWeek: Set<number>
  years: Set<number> | null
  dayOfMonthWildcard: boolean
  dayOfWeekWildcard: boolean
}

export type CronParseOutcome =
  | { ok: true; sets: CronSets }
  | { ok: false; error: CronError }

export type CronNextOutcome =
  | { ok: true; times: string[] }
  | { ok: false; error: CronError }

interface FieldSpec {
  name: CronField
  min: number
  max: number
  names?: Record<string, number>
  allowQuestion?: boolean
}

const MONTH_NAMES: Record<string, number> = {
  JAN: 1,
  FEB: 2,
  MAR: 3,
  APR: 4,
  MAY: 5,
  JUN: 6,
  JUL: 7,
  AUG: 8,
  SEP: 9,
  OCT: 10,
  NOV: 11,
  DEC: 12,
}

const DAY_NAMES: Record<string, number> = {
  SUN: 1,
  MON: 2,
  TUE: 3,
  WED: 4,
  THU: 5,
  FRI: 6,
  SAT: 7,
}

const FIELD_SPECS: FieldSpec[] = [
  { name: 'second', min: 0, max: 59 },
  { name: 'minute', min: 0, max: 59 },
  { name: 'hour', min: 0, max: 23 },
  { name: 'dayOfMonth', min: 1, max: 31, allowQuestion: true },
  { name: 'month', min: 1, max: 12, names: MONTH_NAMES },
  { name: 'dayOfWeek', min: 1, max: 7, names: DAY_NAMES, allowQuestion: true },
  { name: 'year', min: 1970, max: 2199 },
]

function fail(error: CronError): CronParseOutcome {
  return { ok: false, error }
}

function resolveValue(token: string, spec: FieldSpec): number | null {
  const upper = token.toUpperCase()
  if (spec.names && upper in spec.names) return spec.names[upper]
  if (!/^\d+$/.test(token)) return null
  return Number(token)
}

function parseField(expr: string, spec: FieldSpec): Set<number> | CronError {
  const out = new Set<number>()
  if (expr === '?') {
    if (!spec.allowQuestion) {
      return { kind: 'invalid', code: 'question_mark', field: spec.name, token: '?' }
    }
    for (let i = spec.min; i <= spec.max; i += 1) out.add(i)
    return out
  }
  if (expr.includes('?')) {
    return { kind: 'invalid', code: 'question_mark', field: spec.name, token: expr }
  }
  for (const item of expr.split(',')) {
    if (!item) {
      return { kind: 'invalid', code: 'invalid_token', field: spec.name, token: item }
    }
    const [baseRaw, stepRaw] = item.split('/')
    let step = 1
    if (stepRaw !== undefined) {
      if (!/^\d+$/.test(stepRaw) || Number(stepRaw) < 1) {
        return { kind: 'invalid', code: 'invalid_token', field: spec.name, token: item }
      }
      step = Number(stepRaw)
    }
    let start: number
    let end: number
    if (baseRaw === '*') {
      start = spec.min
      end = spec.max
    } else if (baseRaw.includes('-')) {
      const [startRaw, endRaw] = baseRaw.split('-')
      if (startRaw === undefined || endRaw === undefined) {
        return { kind: 'invalid', code: 'invalid_token', field: spec.name, token: item }
      }
      const startVal = resolveValue(startRaw, spec)
      const endVal = resolveValue(endRaw, spec)
      if (startVal === null || endVal === null) {
        return { kind: 'invalid', code: 'invalid_token', field: spec.name, token: item }
      }
      if (
        startVal < spec.min ||
        startVal > spec.max ||
        endVal < spec.min ||
        endVal > spec.max
      ) {
        return { kind: 'invalid', code: 'out_of_range', field: spec.name, token: item }
      }
      start = startVal
      end = endVal < startVal ? endVal + (spec.max - spec.min + 1) : endVal
    } else {
      const val = resolveValue(baseRaw, spec)
      if (val === null) {
        return { kind: 'invalid', code: 'invalid_token', field: spec.name, token: item }
      }
      if (val < spec.min || val > spec.max) {
        return { kind: 'invalid', code: 'out_of_range', field: spec.name, token: item }
      }
      start = val
      end = stepRaw !== undefined ? spec.max : val
    }
    for (let v = start; v <= end; v += step) {
      const normalized =
        v > spec.max
          ? ((((v - spec.min) % (spec.max - spec.min + 1)) + spec.min))
          : v
      out.add(normalized)
    }
  }
  if (out.size === 0) {
    return { kind: 'invalid', code: 'invalid_token', field: spec.name, token: expr }
  }
  return out
}

export type CronFieldParseOutcome =
  | { ok: true; values: number[] }
  | { ok: false; error: CronError }

export function parseCronFieldValue(field: CronField, raw: string): CronFieldParseOutcome {
  const spec = FIELD_SPECS.find((item) => item.name === field)
  if (!spec) {
    return { ok: false, error: { kind: 'invalid', code: 'invalid_token', token: raw } }
  }
  const parsed = parseField(raw.trim(), spec)
  if (parsed instanceof Set) {
    return { ok: true, values: Array.from(parsed).sort((a, b) => a - b) }
  }
  return { ok: false, error: parsed }
}

export function parseCron(expression: string): CronParseOutcome {
  const trimmed = expression.trim()
  if (!trimmed) {
    return fail({ kind: 'invalid', code: 'empty' })
  }
  const fields = trimmed.split(/\s+/)
  if (fields.length !== 6 && fields.length !== 7) {
    return fail({ kind: 'invalid', code: 'field_count' })
  }
  if (/[LW#]/i.test(trimmed)) {
    return fail({ kind: 'unsupported', code: 'unsupported_syntax' })
  }
  const specs = fields.length === 6 ? FIELD_SPECS.slice(0, 6) : FIELD_SPECS
  const sets = new Map<CronField, Set<number>>()
  for (let i = 0; i < specs.length; i += 1) {
    const parsed = parseField(fields[i], specs[i])
    if (parsed instanceof Set) {
      sets.set(specs[i].name, parsed)
    } else {
      return fail(parsed)
    }
  }
  const dayOfMonth = fields[3]
  const dayOfWeek = fields[5]
  const domQuestion = dayOfMonth === '?'
  const dowQuestion = dayOfWeek === '?'
  if (domQuestion === dowQuestion) {
    return fail({ kind: 'invalid', code: 'day_relation' })
  }
  return {
    ok: true,
    sets: {
      seconds: sets.get('second')!,
      minutes: sets.get('minute')!,
      hours: sets.get('hour')!,
      daysOfMonth: sets.get('dayOfMonth')!,
      months: sets.get('month')!,
      daysOfWeek: sets.get('dayOfWeek')!,
      years: sets.get('year') ?? null,
      dayOfMonthWildcard: domQuestion,
      dayOfWeekWildcard: dowQuestion,
    },
  }
}

function pad2(value: number): string {
  return String(value).padStart(2, '0')
}

function formatLocal(date: Date): string {
  return `${date.getFullYear()}-${pad2(date.getMonth() + 1)}-${pad2(date.getDate())} ${pad2(
    date.getHours(),
  )}:${pad2(date.getMinutes())}:${pad2(date.getSeconds())}`
}

function nextAfter(from: Date, sets: CronSets): Date | null {
  let d = new Date(Math.floor(from.getTime() / 1000) * 1000 + 1000)
  d.setMilliseconds(0)
  const maxYear = sets.years ? Math.max(...sets.years) : from.getFullYear() + 100
  for (let guard = 0; guard < 300000; guard += 1) {
    const year = d.getFullYear()
    if (year > maxYear) return null
    if (sets.years && !sets.years.has(year)) {
      d = new Date(year + 1, 0, 1, 0, 0, 0)
      continue
    }
    if (!sets.months.has(d.getMonth() + 1)) {
      d = new Date(d.getFullYear(), d.getMonth() + 1, 1, 0, 0, 0)
      continue
    }
    const domMatches = sets.daysOfMonth.has(d.getDate())
    const dowMatches = sets.daysOfWeek.has(d.getDay() + 1)
    const dayMatches = sets.dayOfMonthWildcard ? dowMatches : domMatches
    if (!dayMatches) {
      d = new Date(d.getFullYear(), d.getMonth(), d.getDate() + 1, 0, 0, 0)
      continue
    }
    if (!sets.hours.has(d.getHours())) {
      d = new Date(d.getFullYear(), d.getMonth(), d.getDate(), d.getHours() + 1, 0, 0)
      continue
    }
    if (!sets.minutes.has(d.getMinutes())) {
      d = new Date(d.getFullYear(), d.getMonth(), d.getDate(), d.getHours(), d.getMinutes() + 1, 0)
      continue
    }
    if (!sets.seconds.has(d.getSeconds())) {
      d = new Date(d.getTime() + 1000)
      continue
    }
    return d
  }
  return null
}

export function nextCronTimes(
  expression: string,
  count = 5,
  from: Date = new Date(),
): CronNextOutcome {
  const parsed = parseCron(expression)
  if (!parsed.ok) return parsed
  const times: string[] = []
  let cursor = from
  for (let i = 0; i < count; i += 1) {
    const next = nextAfter(cursor, parsed.sets)
    if (!next) {
      return { ok: false, error: { kind: 'invalid', code: 'no_future' } }
    }
    times.push(formatLocal(next))
    cursor = next
  }
  return { ok: true, times }
}

export const CRON_PRESETS: Array<{ key: string; expr: string }> = [
  { key: 'cron.preset.everyMinute', expr: '0 * * * * ?' },
  { key: 'cron.preset.every5Minutes', expr: '0 0/5 * * * ?' },
  { key: 'cron.preset.hourly', expr: '0 0 * * * ?' },
  { key: 'cron.preset.daily2am', expr: '0 0 2 * * ?' },
  { key: 'cron.preset.weekdays9am', expr: '0 0 9 ? * MON-FRI' },
  { key: 'cron.preset.monthlyFirst', expr: '0 0 0 1 * ?' },
  { key: 'cron.preset.every30Minutes', expr: '0 0/30 * * * ?' },
  { key: 'cron.preset.monthEnd', expr: '0 0 23 28-31 * ?' },
]

const zoneFormatters = new Map<string, Intl.DateTimeFormat>()

function zoneFormatter(timeZone: string): Intl.DateTimeFormat {
  const cached = zoneFormatters.get(timeZone)
  if (cached) return cached
  const formatter = new Intl.DateTimeFormat('en-US', {
    timeZone,
    year: 'numeric',
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
    hourCycle: 'h23',
  })
  zoneFormatters.set(timeZone, formatter)
  return formatter
}

export function isValidTimeZone(timeZone: string): boolean {
  if (!timeZone) return false
  try {
    zoneFormatter(timeZone)
    return true
  } catch {
    return false
  }
}

function zoneWallMs(instantMs: number, timeZone: string): number {
  const parts = zoneFormatter(timeZone).formatToParts(new Date(instantMs))
  const values: Record<string, number> = {}
  for (const part of parts) {
    if (part.type !== 'literal') values[part.type] = Number(part.value)
  }
  return Date.UTC(
    values.year,
    values.month - 1,
    values.day,
    values.hour,
    values.minute,
    values.second,
  )
}

function zoneOffsetAt(instantMs: number, timeZone: string): number {
  const instant = Math.floor(instantMs / 1000) * 1000
  return zoneWallMs(instant, timeZone) - instant
}

function sameWall(instantMs: number, wallMs: number, timeZone: string): boolean {
  return zoneWallMs(instantMs, timeZone) === fixedSeconds(wallMs)
}

function fixedSeconds(ms: number): number {
  return Math.floor(ms / 1000) * 1000
}

/** 将指定时区的墙上时间换算为 UTC 毫秒；DST 空洞返回 null，重复时间取较早一次。 */
function wallToUtc(wallMs: number, timeZone: string): number | null {
  const offsets = new Set<number>([
    zoneOffsetAt(wallMs - 86_400_000, timeZone),
    zoneOffsetAt(wallMs, timeZone),
    zoneOffsetAt(wallMs + 86_400_000, timeZone),
  ])
  let best: number | null = null
  for (const offset of offsets) {
    const candidate = wallMs - offset
    if (!sameWall(candidate, wallMs, timeZone)) continue
    if (best === null || candidate < best) best = candidate
  }
  return best
}

function nextWallAfter(fromWallMs: number, sets: CronSets): number | null {
  let d = new Date(fixedSeconds(fromWallMs) + 1000)
  const maxYear = sets.years
    ? Math.max(...sets.years)
    : new Date(fromWallMs).getUTCFullYear() + 100
  for (let guard = 0; guard < 300000; guard += 1) {
    const year = d.getUTCFullYear()
    if (year > maxYear) return null
    if (sets.years && !sets.years.has(year)) {
      d = new Date(Date.UTC(year + 1, 0, 1, 0, 0, 0))
      continue
    }
    if (!sets.months.has(d.getUTCMonth() + 1)) {
      d = new Date(Date.UTC(d.getUTCFullYear(), d.getUTCMonth() + 1, 1, 0, 0, 0))
      continue
    }
    const domMatches = sets.daysOfMonth.has(d.getUTCDate())
    const dowMatches = sets.daysOfWeek.has(d.getUTCDay() + 1)
    const dayMatches = sets.dayOfMonthWildcard ? dowMatches : domMatches
    if (!dayMatches) {
      d = new Date(Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate() + 1, 0, 0, 0))
      continue
    }
    if (!sets.hours.has(d.getUTCHours())) {
      d = new Date(
        Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate(), d.getUTCHours() + 1, 0, 0),
      )
      continue
    }
    if (!sets.minutes.has(d.getUTCMinutes())) {
      d = new Date(
        Date.UTC(
          d.getUTCFullYear(),
          d.getUTCMonth(),
          d.getUTCDate(),
          d.getUTCHours(),
          d.getUTCMinutes() + 1,
          0,
        ),
      )
      continue
    }
    if (!sets.seconds.has(d.getUTCSeconds())) {
      d = new Date(d.getTime() + 1000)
      continue
    }
    return d.getTime()
  }
  return null
}

function formatWall(wallMs: number): string {
  const d = new Date(wallMs)
  return `${d.getUTCFullYear()}-${pad2(d.getUTCMonth() + 1)}-${pad2(d.getUTCDate())} ${pad2(
    d.getUTCHours(),
  )}:${pad2(d.getUTCMinutes())}:${pad2(d.getUTCSeconds())}`
}

export function nextCronTimesInZone(
  expression: string,
  count = 5,
  timeZone: string,
  from: Date = new Date(),
): CronNextOutcome {
  if (!isValidTimeZone(timeZone)) {
    return { ok: false, error: { kind: 'invalid', code: 'invalid_token', token: timeZone } }
  }
  const parsed = parseCron(expression)
  if (!parsed.ok) return parsed
  const times: string[] = []
  let cursorWall = zoneWallMs(from.getTime(), timeZone)
  let attempts = 0
  while (times.length < count) {
    if (attempts > 100000) {
      return { ok: false, error: { kind: 'invalid', code: 'no_future' } }
    }
    attempts += 1
    const nextWall = nextWallAfter(cursorWall, parsed.sets)
    if (nextWall === null) {
      return { ok: false, error: { kind: 'invalid', code: 'no_future' } }
    }
    cursorWall = nextWall
    const actual = wallToUtc(nextWall, timeZone)
    if (actual === null) continue
    times.push(formatWall(nextWall))
  }
  return { ok: true, times }
}
