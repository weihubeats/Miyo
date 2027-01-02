#!/usr/bin/env node
/**
 * 生成独立性能数据集（不写入用户数据库）。
 * 用法：node perf/scripts/generate-dataset.mjs --preset lightweight|stress --out perf/datasets
 */
import { mkdir, writeFile } from 'node:fs/promises'
import { dirname, resolve } from 'node:path'

const args = process.argv.slice(2)
function arg(name, fallback) {
  const idx = args.indexOf(`--${name}`)
  return idx >= 0 && args[idx + 1] ? args[idx + 1] : fallback
}
const preset = arg('preset', 'lightweight')
const outDir = resolve(arg('out', 'perf/datasets'))
const presets = {
  lightweight: { endpoints: 100, scenarios: 100, aiMessages: 100, workflowSteps: 50, requestHistory: 1000 },
  stress: { endpoints: 10000, scenarios: 5000, aiMessages: 5000, workflowSteps: 1000, requestHistory: 10000 },
}
const sizes = presets[preset] ?? presets.lightweight

function makeEndpoints(n) {
  return Array.from({ length: n }, (_, i) => ({
    id: `ep-${i}`,
    project_id: 'perf-project',
    name: `Perf Endpoint ${i}`,
    method: ['GET', 'POST', 'PUT', 'DELETE'][i % 4],
    path: `/perf/${Math.floor(i / 100)}/item/${i}`,
    description: 'synthetic performance dataset',
    status: 'developing',
    sort_order: i,
    request: { method: ['GET', 'POST', 'PUT', 'DELETE'][i % 4], url: `/perf/${i}` },
    created_at: '2026-01-01T00:00:00Z',
    updated_at: '2026-01-01T00:00:00Z',
  }))
}
function makeScenarios(n) {
  return Array.from({ length: n }, (_, i) => ({
    id: `sc-${i}`,
    project_id: 'perf-project',
    name: `Perf Scenario ${i}`,
    description: `Synthetic scenario ${i}`,
    category: `group-${i % 20}`,
    steps: Array.from({ length: 5 }, (_, s) => ({ name: `Step ${s}`, endpoint_id: `ep-${(i + s) % Math.max(1, sizes.endpoints)}` })),
    created_at: '2026-01-01T00:00:00Z',
    updated_at: '2026-01-01T00:00:00Z',
  }))
}
function makeAiMessages(n) {
  return Array.from({ length: n }, (_, i) => ({
    id: `msg-${i}`,
    seq: i + 1,
    role: i % 2 === 0 ? 'user' : 'assistant',
    content: `Synthetic performance message ${i}`,
    created_at: '2026-01-01T00:00:00Z',
  }))
}
function makeWorkflowSteps(n) {
  return Array.from({ length: n }, (_, i) => ({
    id: `step-${i}`,
    name: `Workflow Step ${i}`,
    endpoint_id: `ep-${i % Math.max(1, sizes.endpoints)}`,
    enabled: true,
    overrides: {},
  }))
}
function makeHistory(n) {
  return Array.from({ length: n }, (_, i) => ({
    id: `hist-${i}`,
    project_id: 'perf-project',
    endpoint_id: `ep-${i % Math.max(1, sizes.endpoints)}`,
    method: ['GET', 'POST'][i % 2],
    url: `/history/${i}`,
    status: 200,
    duration_ms: 12,
    request_summary_json: '{}',
    response_summary_json: '{}',
    created_at: '2026-01-01T00:00:00Z',
  }))
}

const dataset = {
  meta: {
    preset,
    generatedAt: new Date().toISOString(),
    sizes,
  },
  endpoints: makeEndpoints(sizes.endpoints),
  scenarios: makeScenarios(sizes.scenarios),
  aiMessages: makeAiMessages(sizes.aiMessages),
  workflowSteps: makeWorkflowSteps(sizes.workflowSteps),
  requestHistory: makeHistory(sizes.requestHistory),
}
const outFile = resolve(outDir, `dataset-${preset}.json`)
await mkdir(dirname(outFile), { recursive: true })
await writeFile(outFile, JSON.stringify(dataset), 'utf8')
console.log(JSON.stringify({ outFile, sizes }, null, 2))
