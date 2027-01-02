import { readFileSync } from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const market = JSON.parse(readFileSync(path.join(ROOT, 'docs/market/index.json'), 'utf8'))

async function check(url) {
  const res = await fetch(url, { method: 'HEAD', redirect: 'follow' })
  return res.ok
}

const urls = new Set()
for (const plugin of market.plugins) {
  for (const url of Object.values(plugin.downloads || {})) {
    const match = url.match(/^(https:\/\/github\.com\/[^/]+\/[^/]+\/releases\/download\/([^/]+)\/)/)
    if (match) {
      const base = match[1].replace(/\/releases\/download\/[^/]+\/$/, '')
      urls.add(`${base}/releases/tag/${match[2]}`)
    }
    urls.add(url)
  }
}

if (!urls.size) {
  console.log('no plugin release URLs to check')
  process.exit(0)
}

let failed = false
for (const url of [...urls].sort()) {
  try {
    const ok = await check(url)
    console.log(`${ok ? 'OK  ' : 'FAIL'} ${url}`)
    if (!ok) failed = true
  } catch (err) {
    console.log(`FAIL ${url} (${err.message})`)
    failed = true
  }
}
if (failed) process.exit(1)
