#!/usr/bin/env node
/**
 * 运行前端性能 E2E：默认 lightweight，MIYO_PERF_PRESET=stress 运行大型规模。
 * 输出 perf/results/frontend-<preset>.json，包含机器/OS/数据规模/参数与分位数。
 */
import { mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync, existsSync } from 'node:fs'
import { resolve, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'
import os from 'node:os'
import { spawnSync } from 'node:child_process'

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../..')
const frontend = resolve(root, 'frontend')
const preset = process.env.MIYO_PERF_PRESET === 'stress' ? 'stress' : 'lightweight'
const sizes = preset === 'stress'
  ? { endpoints: 10000, scenarios: 5000, aiMessages: 5000, workflowSteps: 1000, history: 10000 }
  : { endpoints: 1000, scenarios: 100, aiMessages: 1000, workflowSteps: 50, history: 1000 }

const rawDir = resolve(root, 'perf/results/raw')
rmSync(rawDir, { recursive: true, force: true })
mkdirSync(rawDir, { recursive: true })

const env = {
  ...process.env,
  MIYO_PERF_ENDPOINTS: String(sizes.endpoints),
  MIYO_PERF_SCENARIOS: String(sizes.scenarios),
  MIYO_PERF_AI_MESSAGES: String(sizes.aiMessages),
  MIYO_PERF_WORKFLOW_STEPS: String(sizes.workflowSteps),
  MIYO_PERF_HISTORY: String(sizes.history),
}
const run = spawnSync('npx', ['playwright', 'test', '-c', 'playwright.perf.config.ts'], {
  cwd: frontend,
  env,
  stdio: 'inherit',
})
if (run.status !== 0) process.exit(run.status ?? 1)

const vitest = spawnSync(
  'npx',
  ['vitest', 'run', 'src/domains/agent/components/ai/ai/JsonBlock.perf.spec.ts'],
  {
    cwd: frontend,
    env: { ...process.env, MIYO_PERF_OUT: resolve(rawDir, 'frontend-json-block.json') },
    stdio: 'inherit',
  },
)
if (vitest.status !== 0) process.exit(vitest.status ?? 1)

const summaries = new Map()
const rawFiles = existsSync(rawDir) ? readdirSync(rawDir).filter((f) => f.startsWith('frontend-') && f.endsWith('.json')) : []
for (const file of rawFiles) {
  const parsed = JSON.parse(readFileSync(resolve(rawDir, file), 'utf8'))
  const rows = parsed.snapshot?.summaries ?? parsed.summaries ?? []
  for (const s of rows) {
    if (!summaries.has(s.name)) summaries.set(s.name, s)
  }
}
const result = {
  kind: 'frontend',
  preset,
  generatedAt: new Date().toISOString(),
  metadata: {
    machine: os.hostname(),
    platform: process.platform,
    release: os.release(),
    arch: process.arch,
    cpus: os.cpus()?.[0]?.model ?? 'unknown',
    cpuCount: os.cpus()?.length ?? null,
    totalMemoryBytes: os.totalmem(),
    node: process.version,
    args: { preset, sizes },
  },
  summaries: [...summaries.values()],
}
const outFile = resolve(root, `perf/results/frontend-${preset}.json`)
writeFileSync(outFile, JSON.stringify(result, null, 2), 'utf8')
console.log(`Wrote ${outFile}`)
