#!/usr/bin/env node
/**
 * 比较两次性能结果。
 * 用法：node perf/scripts/compare-perf.mjs <before.json> <after.json> [--thresholds perf/thresholds.json] [--gate]
 */
import { readFileSync } from 'node:fs'

const args = process.argv.slice(2)
const files = args.filter((a) => !a.startsWith('--'))
if (files.length < 2) {
  console.error('Usage: node perf/scripts/compare-perf.mjs <before.json> <after.json> [--thresholds file] [--gate]')
  process.exit(2)
}
const flag = (name) => {
  const i = args.indexOf(name)
  return i >= 0 ? args[i + 1] : null
}
const gate = args.includes('--gate')
const thresholdPath = flag('--thresholds') ?? 'perf/thresholds.json'
const before = JSON.parse(readFileSync(files[0], 'utf8'))
const after = JSON.parse(readFileSync(files[1], 'utf8'))
let thresholds = {}
try {
  thresholds = JSON.parse(readFileSync(thresholdPath, 'utf8'))
} catch {
  thresholds = {}
}
const normalize = (s) => ({
  p50: s.p50 ?? s.p50_ms ?? s.p50Ms,
  p95: s.p95 ?? s.p95_ms ?? s.p95Ms,
  max: s.max ?? s.max_ms ?? s.maxMs,
  avg: s.avg ?? s.avg_ms ?? s.avgMs,
  count: s.count,
})
const map = new Map((before.summaries ?? []).map((s) => [s.name, normalize(s)]))
const rows = []
let breached = 0
for (const s of after.summaries ?? []) {
  const key = `${after.kind ?? 'metric'}::${s.name}`
  const b = map.get(s.name)
  const a = normalize(s)
  const rule = thresholds[key] ?? thresholds[s.name] ?? {}
  const status = !b ? 'NEW' : 'OK'
  const deltaPct = b && b.p95 > 0 ? ((a.p95 - b.p95) / b.p95) * 100 : null
  const allowed = rule.p95Multiplier ?? 1.5
  const floor = rule.p95FloorMs ?? 2
  const over = b ? a.p95 > Math.max(b.p95 * allowed, b.p95 + floor) : false
  if (over) breached += 1
  rows.push({
    metric: s.name,
    beforeP50: b?.p50 ?? null,
    beforeP95: b?.p95 ?? null,
    afterP50: a.p50,
    afterP95: a.p95,
    afterMax: a.max,
    count: a.count,
    deltaPct: deltaPct == null ? null : Number(deltaPct.toFixed(1)),
    threshold: `×${allowed} / +${floor}ms`,
    status: over ? 'REGRESSION' : status,
  })
}
console.table(rows)
if (breached > 0) {
  console.error(`${breached} metric(s) exceeded regression threshold`)
  if (gate) process.exit(1)
} else {
  console.log('No threshold breaches')
}
