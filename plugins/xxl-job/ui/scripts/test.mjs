/**
 * 跨平台前端测试入口：
 * 1. Node 原生测试（纯逻辑，.test.ts，递归发现，避免 Windows cmd 不展开 glob）；
 * 2. Vitest 组件 / 交互测试（.spec.ts，jsdom）。
 */
import fs from 'node:fs'
import path from 'node:path'
import { spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'

const here = path.dirname(fileURLToPath(import.meta.url))
const uiDir = path.resolve(here, '..')
const srcDir = path.join(uiDir, 'src')

function collect(dir, suffix, out = []) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name)
    if (entry.isDirectory()) collect(full, suffix, out)
    else if (entry.name.endsWith(suffix)) out.push(path.relative(uiDir, full))
  }
  return out
}

function run(args) {
  const result = spawnSync(process.execPath, args, { cwd: uiDir, stdio: 'inherit' })
  if (result.status !== 0) process.exit(result.status ?? 1)
}

const nodeTests = collect(srcDir, '.test.ts').sort()
if (nodeTests.length > 0) {
  run(['--test', '--experimental-strip-types', ...nodeTests])
}
run(['node_modules/vitest/vitest.mjs', 'run'])
