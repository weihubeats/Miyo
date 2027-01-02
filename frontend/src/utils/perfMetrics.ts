/**
 * 性能探针：轻量、无敏感负载的前端指标采集器。
 *
 * 只记录固定指标名、耗时/计数等数值，严禁写入请求头、Cookie、API Key 或
 * 请求体内容；结果保存在内存中，供性能 E2E 与手动诊断导出。
 */
export type PerfUnit = 'ms' | 'bytes' | 'count'

export interface PerfMeta {
  scale?: number
  rows?: number
  count?: number
  bytes?: number
  ipcBytes?: number
  domNodes?: number
  memoryBytes?: number
  memoryDeltaBytes?: number
  viewport?: string
}

export interface PerfSample {
  name: string
  value: number
  unit: PerfUnit
  at: string
  meta: PerfMeta
}

export interface PerfSummary {
  name: string
  unit: PerfUnit
  count: number
  min: number
  avg: number
  p50: number
  p95: number
  p99: number
  max: number
  latestMeta: PerfMeta
}

export interface PerfSnapshot {
  generatedAt: string
  userAgent: string
  platform: string
  deviceMemoryGb: number | null
  hardwareConcurrency: number | null
  summaries: PerfSummary[]
  samples: PerfSample[]
}

const samples: PerfSample[] = []
const MAX_SAMPLES = 5000
let perfEnabled = true

interface MemoryInfo {
  usedJSHeapSize?: number
}

function memoryBytes(): number | undefined {
  const perf = performance as Performance & { memory?: MemoryInfo }
  const used = perf.memory?.usedJSHeapSize
  return typeof used === 'number' ? used : undefined
}

export function setPerfEnabled(enabled: boolean): void {
  perfEnabled = enabled
}

export function isPerfEnabled(): boolean {
  return perfEnabled
}

export function domNodeCount(): number | undefined {
  if (typeof document === 'undefined') return undefined
  return document.getElementsByTagName('*').length
}

export function sanitizePerfMeta(meta: PerfMeta = {}): PerfMeta {
  const safe: PerfMeta = {}
  if (typeof meta.scale === 'number' && Number.isFinite(meta.scale)) safe.scale = meta.scale
  if (typeof meta.rows === 'number' && Number.isFinite(meta.rows)) safe.rows = meta.rows
  if (typeof meta.count === 'number' && Number.isFinite(meta.count)) safe.count = meta.count
  if (typeof meta.bytes === 'number' && Number.isFinite(meta.bytes)) safe.bytes = meta.bytes
  if (typeof meta.ipcBytes === 'number' && Number.isFinite(meta.ipcBytes)) safe.ipcBytes = meta.ipcBytes
  if (typeof meta.domNodes === 'number' && Number.isFinite(meta.domNodes)) safe.domNodes = meta.domNodes
  if (typeof meta.memoryBytes === 'number' && Number.isFinite(meta.memoryBytes)) {
    safe.memoryBytes = meta.memoryBytes
  }
  if (typeof meta.memoryDeltaBytes === 'number' && Number.isFinite(meta.memoryDeltaBytes)) {
    safe.memoryDeltaBytes = meta.memoryDeltaBytes
  }
  if (typeof meta.viewport === 'string' && /^\d+x\d+$/.test(meta.viewport)) {
    safe.viewport = meta.viewport
  }
  return safe
}

export function recordPerf(name: string, value: number, meta: PerfMeta = {}, unit: PerfUnit = 'ms'): void {
  if (!perfEnabled || !Number.isFinite(value)) return
  const safeMeta = sanitizePerfMeta(meta)
  if (safeMeta.domNodes == null) {
    const nodes = domNodeCount()
    if (nodes != null) safeMeta.domNodes = nodes
  }
  if (safeMeta.memoryBytes == null) {
    const memory = memoryBytes()
    if (memory != null) safeMeta.memoryBytes = memory
  }
  samples.push({
    name,
    value: Math.max(0, value),
    unit,
    at: new Date().toISOString(),
    meta: safeMeta,
  })
  if (samples.length > MAX_SAMPLES) samples.splice(0, samples.length - MAX_SAMPLES)
}

export function measurePerf<T>(name: string, fn: () => T, meta: PerfMeta = {}, unit: PerfUnit = 'ms'): T {
  const start = performance.now()
  const result = fn()
  recordPerf(name, performance.now() - start, meta, unit)
  return result
}

export async function measurePerfAsync<T>(
  name: string,
  fn: () => Promise<T>,
  meta: PerfMeta = {},
  unit: PerfUnit = 'ms',
): Promise<T> {
  const start = performance.now()
  try {
    return await fn()
  } finally {
    recordPerf(name, performance.now() - start, meta, unit)
  }
}

export function clearPerf(): void {
  samples.length = 0
}

function percentile(sorted: number[], p: number): number {
  if (!sorted.length) return 0
  const idx = Math.min(sorted.length - 1, Math.max(0, Math.ceil(sorted.length * p) - 1))
  return sorted[idx]!
}

function round(value: number): number {
  return Math.round(value * 1000) / 1000
}

export function summarizePerf(list: PerfSample[] = samples): PerfSummary[] {
  const groups = new Map<string, PerfSample[]>()
  for (const sample of list) {
    const group = groups.get(sample.name)
    if (group) group.push(sample)
    else groups.set(sample.name, [sample])
  }
  const summaries: PerfSummary[] = []
  for (const [name, group] of [...groups.entries()].sort(([a], [b]) => a.localeCompare(b))) {
    const values = group.map((s) => s.value).sort((a, b) => a - b)
    const sum = values.reduce((acc, n) => acc + n, 0)
    summaries.push({
      name,
      unit: group[0]!.unit,
      count: values.length,
      min: round(values[0]!),
      avg: round(sum / values.length),
      p50: round(percentile(values, 0.5)),
      p95: round(percentile(values, 0.95)),
      p99: round(percentile(values, 0.99)),
      max: round(values[values.length - 1]!),
      latestMeta: group[group.length - 1]!.meta,
    })
  }
  return summaries
}

export function perfSnapshot(): PerfSnapshot {
  const nav = navigator as Navigator & {
    deviceMemory?: number
  }
  return {
    generatedAt: new Date().toISOString(),
    userAgent: typeof navigator !== 'undefined' ? navigator.userAgent : '',
    platform: typeof navigator !== 'undefined' ? navigator.platform : '',
    deviceMemoryGb: typeof nav.deviceMemory === 'number' ? nav.deviceMemory : null,
    hardwareConcurrency:
      typeof navigator !== 'undefined' && typeof navigator.hardwareConcurrency === 'number'
        ? navigator.hardwareConcurrency
        : null,
    summaries: summarizePerf(),
    samples: [...samples],
  }
}

export function installPerfBridge(): void {
  if (typeof window === 'undefined') return
  ;(
    window as unknown as {
      __MIYO_PERF__?: {
        snapshot: () => PerfSnapshot
        summary: () => PerfSummary[]
        clear: () => void
        record: typeof recordPerf
      }
    }
  ).__MIYO_PERF__ = {
    snapshot: perfSnapshot,
    summary: () => summarizePerf(),
    clear: clearPerf,
    record: recordPerf,
  }
}
