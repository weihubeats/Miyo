#!/usr/bin/env node
import { mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync, existsSync } from 'node:fs'
import { resolve, dirname } from 'node:path'
import { fileURLToPath } from 'node:url'
import os from 'node:os'
import { spawnSync } from 'node:child_process'

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../..')
const preset = process.env.MIYO_PERF_PRESET === 'stress' ? 'stress' : 'lightweight'
const rawDir = resolve(root, 'perf/results/raw')
mkdirSync(rawDir, { recursive: true })

const targets = [
  { name: 'sqlite', pkg: 'miyo-storage', test: 'perf_sqlite' },
  { name: 'http', pkg: 'miyo-http', test: 'perf_http' },
  { name: 'batch', pkg: 'miyo-test', test: 'perf_batch' },
  { name: 'agent', pkg: 'miyo-agent', test: 'perf_agent_api' },
  { name: 'mcp', pkg: 'miyo-mcp', filter: 'perf_mcp_tool_execute' },
]
for (const target of targets) {
  const out = resolve(rawDir, `backend-${target.name}.json`)
  if (existsSync(out)) rmSync(out, { force: true })
  const env = {
    ...process.env,
    MIYO_PERF: '1',
    MIYO_PERF_OUT: out,
    ...(preset === 'stress' ? { MIYO_PERF_STRESS: '1' } : {}),
  }
  const cargoArgs = target.filter
    ? ['test', '-p', target.pkg, target.filter, '--', '--nocapture']
    : ['test', '-p', target.pkg, '--test', target.test, '--', '--nocapture']
  const run = spawnSync('cargo', cargoArgs, {
    cwd: resolve(root, 'crates'),
    env,
    stdio: 'inherit',
  })
  if (run.status !== 0) process.exit(run.status ?? 1)
}

const summaries = new Map()
const rawFiles = existsSync(rawDir) ? readdirSync(rawDir).filter((f) => f.startsWith('backend-') && f.endsWith('.json')) : []
for (const file of rawFiles) {
  const parsed = JSON.parse(readFileSync(resolve(rawDir, file), 'utf8'))
  for (const s of parsed.summaries ?? []) {
    if (!summaries.has(s.name)) summaries.set(s.name, s)
  }
}
const result = {
  kind: 'backend',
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
    args: { preset },
  },
  summaries: [...summaries.values()],
}
const outFile = resolve(root, `perf/results/backend-${preset}.json`)
writeFileSync(outFile, JSON.stringify(result, null, 2), 'utf8')
console.log(`Wrote ${outFile}`)
