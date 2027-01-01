import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const SITE = path.join(ROOT, 'website')
const SITE_BASE = 'https://weihubeats.github.io/Miyo'
const errors = []
const warnings = []

function fail(msg) { errors.push(msg) }
function warn(msg) { warnings.push(msg) }

function walk(dir, predicate, out = []) {
  if (!existsSync(dir)) return out
  for (const name of readdirSync(dir)) {
    const full = path.join(dir, name)
    const stat = statSync(full)
    if (stat.isDirectory()) walk(full, predicate, out)
    else if (predicate(full)) out.push(full)
  }
  return out
}

function readJson(rel) {
  return JSON.parse(readFileSync(path.join(ROOT, rel), 'utf8'))
}

function htmlFiles() {
  return walk(SITE, (f) => f.endsWith('.html'))
}

function stripBase(url) {
  return url.replace(SITE_BASE, '')
}

function urlToFile(urlPath) {
  let p = stripBase(urlPath).split('#')[0].split('?')[0]
  if (!p.startsWith('/')) return null
  p = p.slice(1)
  if (p === '' || p.endsWith('/')) p += 'index.html'
  return path.join(SITE, decodeURIComponent(p))
}

/* --------------------------------------------------------------------------
   1. Local HTML links, assets, anchors
   -------------------------------------------------------------------------- */
const linkErrors = []
const downloadErrors = []
for (const file of htmlFiles()) {
  const html = readFileSync(file, 'utf8')
  const dir = path.dirname(file)
  const relFile = path.relative(ROOT, file)
  const attrRe = /(?:href|src)="([^"]+)"/g
  let m
  while ((m = attrRe.exec(html))) {
    const raw = m[1]
    if (/^(https?:|mailto:|tel:|javascript:|data:)/i.test(raw)) continue
    if (raw === '' || raw.startsWith('#')) {
      if (raw.length > 1) {
        const anchor = decodeURIComponent(raw.slice(1))
        if (!html.includes(`id="${anchor}"`) && !html.includes(`name="${anchor}"`)) {
          linkErrors.push(`${relFile}: missing anchor ${raw}`)
        }
      }
      continue
    }
    const [pathPart, fragment = ''] = raw.split('#')
    const decodedPath = decodeURIComponent(pathPart)
    let target = path.resolve(dir, decodedPath)
    if (existsSync(target) && statSync(target).isDirectory()) target = path.join(target, 'index.html')
    if (!existsSync(target)) {
      linkErrors.push(`${relFile}: missing target ${raw}`)
      continue
    }
    if (fragment) {
      const targetHtml = target.endsWith('.html') ? readFileSync(target, 'utf8') : ''
      let anchor = decodeURIComponent(fragment)
      if (!targetHtml.includes(`id="${anchor}"`) && !targetHtml.includes(`name="${anchor}"`)) {
        linkErrors.push(`${relFile}: missing anchor ${raw}`)
      }
    }
  }
  if (relFile.startsWith('website/')) {
    if (!/<link rel="canonical"/.test(html) && !relFile.endsWith('404.html')) {
      warn(`${relFile}: missing canonical link`)
    }
    const h1s = (html.match(/<h1[\s>]/g) || []).length
    if (h1s === 0) warn(`${relFile}: no h1 heading`)
  }
}
if (linkErrors.length) fail(`Local link/resource errors (${linkErrors.length}):\n  - ${linkErrors.slice(0, 30).join('\n  - ')}`)

/* --------------------------------------------------------------------------
   2. Markdown internal links
   -------------------------------------------------------------------------- */
const mdFiles = [
  ...walk(path.join(ROOT, 'docs'), (f) => f.endsWith('.md')),
  ...walk(path.join(ROOT, 'plugins'), (f) => f.endsWith('.md')),
  path.join(ROOT, 'README.md'),
  path.join(ROOT, 'README.zh-CN.md'),
].filter((f) => existsSync(f))
const mdErrors = []
for (const file of mdFiles) {
  const rel = path.relative(ROOT, file)
  const md = readFileSync(file, 'utf8').replace(/```[\s\S]*?```/g, '')
  const re = /!?\[[^\]]*\]\(([^)\s]+)(?:\s+"[^"]*")?\)/g
  let m
  while ((m = re.exec(md))) {
    const url = m[1]
    if (/^(https?:|mailto:|tel:|#)/i.test(url)) continue
    const targetPath = decodeURIComponent(url.split('#')[0])
    if (!targetPath) continue
    const target = path.resolve(path.dirname(file), targetPath)
    if (!existsSync(target)) {
      // Archived / historical docs may contain old links; warn, don't fail.
      if (rel.includes('archive') || rel.includes('/arch/') || rel.includes('xxl-job/ANALYSIS') || rel.includes('xxl-job/IMPLEMENTATION-PLAN')) warn(`${rel}: markdown link missing ${url}`)
      else mdErrors.push(`${rel}: markdown link missing ${url}`)
    }
  }
}
if (mdErrors.length) fail(`Markdown link errors (${mdErrors.length}):\n  - ${mdErrors.slice(0, 30).join('\n  - ')}`)

/* --------------------------------------------------------------------------
   3. Registry, categories, language pairs, old URLs
   -------------------------------------------------------------------------- */
const config = readJson('scripts/site-docs.config.json')
const catIds = new Set(config.categories.map((c) => c.id))
const docIds = new Map(config.documents.map((d) => [d.id, d]))
const outDirOf = (d) => (d.language === 'zh' ? `docs/${d.slug}` : `docs/en/${d.slug}`)

for (const doc of config.documents) {
  if (!catIds.has(doc.category)) fail(`doc ${doc.id}: unknown category ${doc.category}`)
  if (!existsSync(path.join(ROOT, doc.source))) fail(`doc ${doc.id}: missing source ${doc.source}`)
  if (doc.pair) {
    const pair = docIds.get(doc.pair)
    if (!pair) fail(`doc ${doc.id}: language pair ${doc.pair} not found`)
    else if (pair.language === doc.language) fail(`doc ${doc.id}: language pair has same language`)
  }
  if (doc.visibility === 'public' && !existsSync(path.join(SITE, outDirOf(doc), 'index.html'))) {
    fail(`doc ${doc.id}: generated page missing (website/${outDirOf(doc)}/index.html)`)
  }
}
const oldUrls = [
  'docs/index.html',
  'zh/docs/index.html',
  'docs/user-guide/index.html',
  'docs/en/user-guide/index.html',
  'docs/migration/index.html',
  'docs/en/migration/index.html',
  'docs/agent/index.html',
  'docs/en/agent/index.html',
  'docs/cli/index.html',
  'docs/en/cli/index.html',
  'docs/plugins/index.html',
  'docs/en/plugins/index.html',
  'docs/changelog/index.html',
  'docs/en/index.html',
  'plugins/index.html',
  'plugins/en/index.html',
]
for (const rel of oldUrls) {
  if (!existsSync(path.join(SITE, rel))) fail(`legacy URL missing: website/${rel}`)
}

/* --------------------------------------------------------------------------
   4. Sitemap
   -------------------------------------------------------------------------- */
const sitemapPath = path.join(SITE, 'sitemap.xml')
if (!existsSync(sitemapPath)) fail('website/sitemap.xml missing')
else {
  const xml = readFileSync(sitemapPath, 'utf8')
  const locs = [...xml.matchAll(/<loc>(.*?)<\/loc>/g)].map((m) => m[1])
  const seen = new Set()
  for (const loc of locs) {
    if (seen.has(loc)) fail(`sitemap duplicate loc: ${loc}`)
    seen.add(loc)
    const file = urlToFile(loc)
    if (!file || !existsSync(file)) fail(`sitemap loc has no generated file: ${loc}`)
  }
  const altUrls = [...xml.matchAll(/<xhtml:link[^>]+href="([^"]+)"/g)].map((m) => m[1])
  for (const alt of altUrls) {
    if (!seen.has(alt)) fail(`sitemap hreflang target not in sitemap: ${alt}`)
  }
  if (locs.length < 40) fail(`sitemap too small (${locs.length} URLs)`)
}

/* --------------------------------------------------------------------------
   5. Search index coverage
   -------------------------------------------------------------------------- */
for (const homeLang of ['en', 'zh']) {
  const rel = homeLang === 'zh' ? 'zh/docs/search-index.json' : 'docs/search-index.json'
  const indexPath = path.join(SITE, rel)
  if (!existsSync(indexPath)) {
    fail(`search index missing: website/${rel}`)
    continue
  }
  const index = JSON.parse(readFileSync(indexPath, 'utf8'))
  const expected = new Set(
    config.documents
      .filter((d) => d.visibility === 'public' && !d.archived)
      .map((d) => {
        const fromDir = homeLang === 'zh' ? 'zh/docs' : 'docs'
        const relPath = path.posix.relative(fromDir, outDirOf(d))
        return `${relPath}/`
      }),
  )
  const actual = new Set(index.map((x) => x.url))
  for (const url of expected) if (!actual.has(url)) fail(`search index (${homeLang}) missing ${url}`)
  for (const url of actual) if (!expected.has(url)) fail(`search index (${homeLang}) has unexpected/archived ${url}`)
  for (const entry of index) {
    if (!entry.title || !entry.description || !entry.category || !entry.language) fail(`search index (${homeLang}) incomplete entry: ${entry.url}`)
  }
}

/* --------------------------------------------------------------------------
   6. Content consistency
   -------------------------------------------------------------------------- */
const tauri = readJson('frontend/src-tauri/tauri.conf.json')
const pkg = readJson('frontend/package.json')
const cargoToml = readFileSync(path.join(ROOT, 'frontend/src-tauri/Cargo.toml'), 'utf8')
const cargoVersion = (cargoToml.match(/^version\s*=\s*"([^"]+)"/m) || [])[1]
if (!(tauri.version === pkg.version && tauri.version === cargoVersion)) {
  fail(`app version mismatch: tauri=${tauri.version} package=${pkg.version} cargo=${cargoVersion}`)
}
const license = readFileSync(path.join(ROOT, 'LICENSE'), 'utf8')
if (!license.includes('Apache License')) fail('LICENSE is not Apache License 2.0')
const readme = readFileSync(path.join(ROOT, 'README.md'), 'utf8')
const readmeZh = readFileSync(path.join(ROOT, 'README.zh-CN.md'), 'utf8')
for (const [name, text] of [['README.md', readme], ['README.zh-CN.md', readmeZh]]) {
  if (!/Apache-2\.0|Apache License 2\.0/i.test(text)) fail(`${name}: missing Apache-2.0`)
  if (/~?10 MB|~?40 MB|20[–-]40|< 1s|20–40×/i.test(text)) fail(`${name}: unverified performance metric still present`)
  if (!/Beta/i.test(text)) fail(`${name}: AI Beta status missing`)
}
const homeFiles = ['website/content/home.en.json', 'website/content/home.zh.json']
for (const rel of homeFiles) {
  const raw = readFileSync(path.join(ROOT, rel), 'utf8')
  if (/~?10 MB|~?40 MB|20[–-]40|< 1s/i.test(raw)) fail(`${rel}: unverified performance metric still present`)
  if (!/Beta/.test(raw)) fail(`${rel}: AI Beta status missing`)
}

const market = readJson('docs/market/index.json')
const marketById = new Map(market.plugins.map((p) => [p.id, p]))
const manifestDirs = readdirSync(path.join(ROOT, 'plugins')).filter((name) => {
  const p = path.join(ROOT, 'plugins', name, 'manifest.json')
  return existsSync(p)
})
for (const dir of manifestDirs) {
  const manifest = readJson(`plugins/${dir}/manifest.json`)
  const entry = marketById.get(manifest.id)
  if (!entry) {
    fail(`manifest ${manifest.id} missing from market index`)
    continue
  }
  if (entry.version !== manifest.version) fail(`${manifest.id}: market version ${entry.version} != manifest ${manifest.version}`)
  if (entry.min_app_version !== manifest.min_app_version) fail(`${manifest.id}: min_app_version market ${entry.min_app_version} != manifest ${manifest.min_app_version}`)
}
for (const entry of market.plugins) {
  for (const [platform, url] of Object.entries(entry.downloads || {})) {
    if (!/^https:\/\/github\.com\/weihubeats\/Miyo\/releases\/download\//.test(url)) {
      fail(`market ${entry.id} download (${platform}) is not a GitHub release URL: ${url}`)
    }
  }
}

/* --------------------------------------------------------------------------
   Report
   -------------------------------------------------------------------------- */
if (warnings.length) {
  console.log(`Warnings (${warnings.length}):`)
  for (const w of warnings.slice(0, 40)) console.log(`  ! ${w}`)
}
if (errors.length) {
  console.error(`Site checks failed (${errors.length}):`)
  for (const e of errors) console.error(`  - ${e}`)
  process.exit(1)
}
console.log(`Site checks passed: ${htmlFiles().length} HTML pages, ${mdFiles.length} markdown files, sitemap + search index + versions checked.`)
