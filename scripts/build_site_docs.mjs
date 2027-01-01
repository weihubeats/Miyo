#!/usr/bin/env node
/**
 * Miyo 文档中心生成器。
 *
 * 单一数据源：scripts/site-docs.config.json
 * 输出：
 *   /docs/                英文文档首页
 *   /zh/docs/             中文文档首页
 *   /docs/<slug>/         中文文档
 *   /docs/en/<slug>/      英文文档
 *   /docs/search-index.json / /zh/docs/search-index.json
 *   website/sitemap.xml
 *   website/404.html
 */

import { readFileSync, writeFileSync, mkdirSync, existsSync, rmSync, statSync } from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { execFileSync } from 'node:child_process'
import { marked } from 'marked'
import {
  SITE_BASE,
  escapeHtml,
  renderHead,
  renderHeader,
  renderFooter,
  renderBreadcrumb,
} from './site_layout.mjs'

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const SITE = path.join(ROOT, 'website')
const GH_BLOB = 'https://github.com/weihubeats/Miyo/blob/main/'
const CONFIG = JSON.parse(readFileSync(path.join(ROOT, 'scripts/site-docs.config.json'), 'utf8'))
const CATEGORIES = CONFIG.categories
const CATEGORY_BY_ID = new Map(CATEGORIES.map((c) => [c.id, c]))
const DOCS = CONFIG.documents.filter((d) => d.visibility === 'public')
const BY_ID = new Map(DOCS.map((d) => [d.id, d]))

function sourceTargets() {
  const map = new Map()
  for (const doc of DOCS) {
    if (!doc.section) map.set(doc.source, doc)
  }
  for (const doc of DOCS) {
    if (!map.has(doc.source)) map.set(doc.source, doc)
  }
  return map
}
const SOURCE_TARGETS = sourceTargets()

function outDirOf(doc) {
  return doc.language === 'zh' ? path.posix.join('docs', doc.slug) : path.posix.join('docs/en', doc.slug)
}
function outFileOf(doc) {
  return path.posix.join(outDirOf(doc), 'index.html')
}
function docsHomeDir(lang) {
  return lang === 'zh' ? 'zh/docs' : 'docs'
}
function docsHomeHref(fromDir, lang) {
  return `${siteRel(fromDir, docsHomeDir(lang))}/`
}
function urlPathOf(doc) {
  return `${outDirOf(doc)}/`
}
function siteRel(fromDir, toDir) {
  const rel = path.posix.relative(fromDir === '.' ? '' : fromDir, toDir === '.' ? '' : toDir)
  return rel === '' ? '.' : rel
}
function pathPosixJoin(dir, rel) {
  return path.posix.normalize(path.posix.join(dir === '.' ? '' : dir, rel))
}
function pathPosixNormalize(p) {
  return path.posix.normalize(p).replace(/^\.\//, '')
}

function encodePath(p) {
  return p.split('/').map(encodeURIComponent).join('/')
}

function rewriteLinks(md, doc, fromDir) {
  const srcDir = path.posix.dirname(doc.source)
  return md.replace(/(!?)\[(.*?)\]\(([^)\s]+)(\s+"[^"]*")?\)/g, (whole, bang, text, url, title = '') => {
    if (/^(https?:|mailto:|#)/i.test(url)) return whole
    const [pathPart, anchor = ''] = url.split('#')
    const resolved = pathPosixNormalize(pathPosixJoin(srcDir, pathPart))
    const suffix = anchor ? `#${anchor}` : ''
    const target = SOURCE_TARGETS.get(resolved)
    if (target) {
      const rel = siteRel(fromDir, outDirOf(target))
      return `${bang}[${text}](${rel}/${suffix}${title})`.replace('/#', '/#')
    }
    const assetMatch = resolved.match(/^(?:docs\/imags|imags)\/(.+)$/)
    if (assetMatch) {
      const assetRel = path.posix.join('assets', assetMatch[1])
      if (existsSync(path.join(SITE, assetRel))) {
        const rel = siteRel(fromDir, 'assets')
        return `${bang}[${text}](${rel}/${assetMatch[1]}${suffix}${title})`
      }
    }
    return `${bang}[${text}](${GH_BLOB}${encodePath(resolved)}${suffix}${title})`
  })
}

const slugCounts = new Map()
function slugify(text) {
  const base = text
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, '-')
    .replace(/^-+|-+$/g, '')
  const n = slugCounts.get(base) ?? 0
  slugCounts.set(base, n + 1)
  return n === 0 ? base : `${base}-${n + 1}`
}
function decodeEntities(s) {
  return s
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&quot;/g, '"')
    .replace(/&#39;/g, "'")
    .replace(/&amp;/g, '&')
}
function stripInline(s) {
  return decodeEntities(s.replace(/<[^>]*>/g, '').replace(/[`*_~]/g, ''))
}

function render(md) {
  const toc = []
  slugCounts.clear()
  marked.use({
    renderer: {
      heading(token) {
        const inner = this.parser.parseInline(token.tokens)
        const id = slugify(stripInline(inner))
        toc.push({ depth: token.depth, id, text: stripInline(inner) })
        return `<h${token.depth} id="${id}">${inner}</h${token.depth}>\n`
      },
    },
  })
  const body = marked.parse(md, { async: false, gfm: true })
  return { html: body, toc }
}

function stripFirstH1(md) {
  return md.replace(/^\s*#\s+.*(?:\r?\n)+/, '')
}

function extractSection(md, section, id) {
  const lines = md.split(/\r?\n/)
  let start = -1
  let level = 0
  const numeric = /^\d+(?:\.\d+)*$/.test(section)
  const esc = section.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
  const pattern = numeric ? new RegExp(`^${esc}(?:\\.?\\s|$)`) : null
  for (let i = 0; i < lines.length; i += 1) {
    const m = lines[i].match(/^(#{1,6})\s+(.*)$/)
    if (!m) continue
    const heading = m[2].trim()
    const matched = numeric ? pattern.test(heading) : heading.toLowerCase().includes(section.toLowerCase())
    if (matched) {
      start = i
      level = m[1].length
      break
    }
  }
  if (start === -1) {
    console.error(`section "${section}" not found in source for ${id}`)
    process.exit(1)
  }
  let end = lines.length
  for (let i = start + 1; i < lines.length; i += 1) {
    const m = lines[i].match(/^(#{1,6})\s+/)
    if (m && m[1].length <= level) {
      end = i
      break
    }
  }
  return lines.slice(start + 1, end).join('\n').trim()
}

function prepareDoc(doc) {
  const srcPath = path.join(ROOT, doc.source)
  if (!existsSync(srcPath)) {
    console.error(`missing source for ${doc.id}: ${doc.source}`)
    process.exit(1)
  }
  let md = readFileSync(srcPath, 'utf8')
  md = doc.section ? extractSection(md, doc.section, doc.id) : stripFirstH1(md)
  const fromDir = path.posix.dirname(outFileOf(doc))
  const rewritten = rewriteLinks(md, doc, fromDir)
  const { html, toc } = render(rewritten)
  return { doc, html, toc }
}

const PREPARED = DOCS.map(prepareDoc)
const PREPARED_BY_ID = new Map(PREPARED.map((p) => [p.doc.id, p]))

function sortedDocs(lang) {
  const catIndex = new Map(CATEGORIES.map((c, i) => [c.id, i]))
  return DOCS.filter((d) => d.language === lang).sort((a, b) => {
    const ca = catIndex.get(a.category) ?? 999
    const cb = catIndex.get(b.category) ?? 999
    if (ca !== cb) return ca - cb
    return (a.order ?? 999) - (b.order ?? 999)
  })
}

const FLAT_EN = sortedDocs('en')
const FLAT_ZH = sortedDocs('zh')

function prevNextFor(doc) {
  const list = doc.language === 'zh' ? FLAT_ZH : FLAT_EN
  const idx = list.findIndex((d) => d.id === doc.id)
  return { prev: idx > 0 ? list[idx - 1] : null, next: idx >= 0 && idx < list.length - 1 ? list[idx + 1] : null }
}

function docLink(fromDir, doc) {
  return `${siteRel(fromDir, outDirOf(doc))}/`
}

function categoryTitle(categoryId, lang) {
  const cat = CATEGORY_BY_ID.get(categoryId)
  return cat ? cat.title[lang] || cat.title.en : categoryId
}
function categoryDescription(categoryId, lang) {
  const cat = CATEGORY_BY_ID.get(categoryId)
  return cat ? cat.description[lang] || cat.description.en : ''
}

function renderDocNav(lang, activeId, fromDir, activeCategory) {
  const t = (zh, en) => (lang === 'zh' ? zh : en)
  const devCategories = new Set(['developer-overview', 'plugin-development', 'agent-integration', 'extension-workbenches', 'build-operations', 'archive'])
  const userCategories = new Set(['getting-started', 'core-workbenches', 'ai-integrations', 'operations'])
  const allowed = devCategories.has(activeCategory) ? devCategories : userCategories
  const groups = CATEGORIES.filter((cat) => allowed.has(cat.id)).map((cat) => {
    const docs = DOCS.filter((d) => d.language === lang && d.category === cat.id && !d.archived).sort(
      (a, b) => (a.order ?? 999) - (b.order ?? 999),
    )
    if (!docs.length) return ''
    const items = docs
      .map((doc) => {
        const active = doc.id === activeId
        return `<li><a class="doc-nav-link${active ? ' is-active' : ''}" href="${docLink(fromDir, doc)}"${active ? ' aria-current="page"' : ''}>${escapeHtml(doc.title)}</a></li>`
      })
      .join('\n        ')
    return `<details class="doc-nav-group" open>
      <summary>${escapeHtml(cat.title[lang] || cat.title.en)}</summary>
      <ul>
        ${items}
      </ul>
    </details>`
  })
    .filter(Boolean)
    .join('\n    ')

  return `<details class="doc-nav-wrap" open>
    <summary>${t('文档目录', 'Documentation')}</summary>
    <nav class="doc-nav" aria-label="${t('文档导航', 'Documentation navigation')}">
    ${groups}
    </nav>
  </details>`
}

function renderToc(toc, lang, open) {
  const items = toc
    .filter((h) => h.depth >= 2 && h.depth <= 3)
    .map((h) => `<li class="lv${h.depth}"><a href="#${h.id}">${escapeHtml(h.text)}</a></li>`)
    .join('\n')
  const label = lang === 'zh' ? '本页目录' : 'On this page'
  return `<details class="doc-toc-wrap"${open ? ' open' : ''}>
  <summary>${label}</summary>
  <nav class="doc-toc" aria-label="${label}">
    <div class="toc-title">${label}</div>
    <ul>
${items}
    </ul>
  </nav>
</details>`
}

function articleHead(doc, pair) {
  const canonical = `${SITE_BASE}/${urlPathOf(doc)}`
  const pairCanonical = pair ? `${SITE_BASE}/${urlPathOf(pair)}` : null
  const selfLang = doc.language === 'zh' ? 'zh-Hans' : 'en'
  const pairLang = doc.language === 'zh' ? 'en' : 'zh-Hans'
  const xDefault = doc.language === 'en' ? canonical : pairCanonical || `${SITE_BASE}/docs/`
  const alternates = [{ hreflang: selfLang, href: canonical }]
  if (pairCanonical) alternates.push({ hreflang: pairLang, href: pairCanonical })
  alternates.push({ hreflang: 'x-default', href: xDefault })
  return { canonical, alternates }
}

function buildArticle(page) {
  const { doc, html, toc } = page
  const fromDir = path.posix.dirname(outFileOf(doc))
  const assetRel = siteRel(fromDir, 'assets')
  const homeHref = `${siteRel(fromDir, doc.language === 'zh' ? 'zh' : '.')}/`
  const docsHref = docsHomeHref(fromDir, doc.language)
  const pluginsHref = `${siteRel(fromDir, doc.language === 'zh' ? 'plugins' : 'plugins/en')}/`
  const downloadHref = `${siteRel(fromDir, doc.language === 'zh' ? 'zh/download' : 'download')}/`
  const pair = doc.pair ? BY_ID.get(doc.pair) || null : null
  const pairHref = pair ? docLink(fromDir, pair) : docsHomeHref(fromDir, doc.language === 'zh' ? 'en' : 'zh')
  const langLabel = doc.language === 'zh' ? 'English' : '中文'
  const { canonical, alternates } = articleHead(doc, pair)
  const categoryName = categoryTitle(doc.category, doc.language)

  const head = renderHead({
    lang: doc.language,
    title: `${doc.title} — Miyo ${doc.language === 'zh' ? '文档' : 'Docs'}`,
    description: doc.description,
    canonical,
    alternates,
    assetPrefix: assetRel,
    og: {
      type: 'article',
      locale: doc.language === 'zh' ? 'zh_CN' : 'en_US',
      image: `${SITE_BASE}/assets/home.webp`,
      imageWidth: '2880',
      imageHeight: '1800',
      imageAlt: `${doc.title} — Miyo`,
    },
    jsonLd: [
      {
        '@context': 'https://schema.org',
        '@graph': [
          {
            '@type': 'TechArticle',
            headline: `${doc.title} — Miyo`,
            description: doc.description,
            inLanguage: doc.language === 'zh' ? 'zh-CN' : 'en',
            url: canonical,
            dateModified: new Date().toISOString().slice(0, 10),
            publisher: { '@type': 'Organization', name: 'Miyo', url: 'https://github.com/weihubeats/Miyo' },
          },
          {
            '@type': 'BreadcrumbList',
            itemListElement: [
              {
                '@type': 'ListItem',
                position: 1,
                name: doc.language === 'zh' ? '首页' : 'Home',
                item: doc.language === 'zh' ? `${SITE_BASE}/zh/` : `${SITE_BASE}/`,
              },
              { '@type': 'ListItem', position: 2, name: doc.language === 'zh' ? '文档' : 'Docs', item: `${SITE_BASE}/${docsHomeDir(doc.language)}/` },
              { '@type': 'ListItem', position: 3, name: doc.title, item: canonical },
            ],
          },
        ],
      },
    ],
  })
  const header = renderHeader({
    lang: doc.language,
    assetPrefix: assetRel,
    homeHref,
    docsHref,
    pluginsHref,
    downloadHref,
    langHref: pairHref,
    langLabel,
    current: 'docs',
  })
  const breadcrumb = renderBreadcrumb(doc.language, [
    { label: doc.language === 'zh' ? '首页' : 'Home', href: homeHref },
    { label: doc.language === 'zh' ? '文档' : 'Docs', href: docsHref },
    { label: categoryName },
    { label: doc.title },
  ])
  const footer = renderFooter({ lang: doc.language, docsHref, langHref: pairHref, langLabel })

  const siblings = DOCS.filter((d) => d.language === doc.language && d.category === doc.category && d.id !== doc.id).sort(
    (a, b) => (a.order ?? 999) - (b.order ?? 999),
  )
  const related = siblings.slice(0, 4)
  const relatedHtml = related.length
    ? `<section class="doc-related">
      <h2>${doc.language === 'zh' ? '相关文档' : 'Related documents'}</h2>
      <ul class="doc-related-list">
        ${related.map((d) => `<li><a class="text-link" href="${docLink(fromDir, d)}">${escapeHtml(d.title)}</a></li>`).join('\n        ')}
      </ul>
    </section>`
    : ''

  const { prev, next } = prevNextFor(doc)
  const prevNextHtml =
    prev || next
      ? `<nav class="doc-pager" aria-label="${doc.language === 'zh' ? '上一篇与下一篇' : 'Previous and next'}">
      ${prev ? `<a class="doc-pager-link prev" href="${docLink(fromDir, prev)}"><span>${doc.language === 'zh' ? '上一篇' : 'Previous'}</span><strong>${escapeHtml(prev.title)}</strong></a>` : '<span></span>'}
      ${next ? `<a class="doc-pager-link next" href="${docLink(fromDir, next)}"><span>${doc.language === 'zh' ? '下一篇' : 'Next'}</span><strong>${escapeHtml(next.title)}</strong></a>` : '<span></span>'}
    </nav>`
      : ''

  const showToc = toc.filter((h) => h.depth >= 2 && h.depth <= 3).length >= 4 || html.length > 2500
  const tocHtml = showToc ? `<aside class="doc-toc-panel">${renderToc(toc, doc.language, true)}</aside>` : ''

  const outRel = outFileOf(doc)
  const layoutClass = showToc ? 'doc-layout has-toc' : 'doc-layout'
  const htmlOut = `${head}
<body>
${header}
<main id="main">
${breadcrumb}
<div class="${layoutClass}">
  <aside class="doc-sidebar">
    ${renderDocNav(doc.language, doc.id, fromDir, doc.category)}
  </aside>
  <article class="doc-content">
    <div class="doc-category-row">
      <span class="doc-category-badge">${escapeHtml(categoryName)}</span>
      <span class="doc-lang-badge">${doc.language === 'zh' ? '中文' : 'EN'}</span>
    </div>
    <h1>${escapeHtml(doc.title)}</h1>
    <p class="doc-description">${escapeHtml(doc.description)}</p>
    ${doc.archived ? `<div class="callout archive-notice">${doc.language === 'zh' ? '本文属于历史归档，仅用于追溯，不代表当前规范或行为。' : 'This document is archived for historical reference only and does not describe current behavior.'}</div>` : ''}
    ${html}
    ${relatedHtml}
    ${prevNextHtml}
    <p class="doc-meta"><a href="${GH_BLOB}${doc.source}">${doc.language === 'zh' ? '在 GitHub 上查看本页源文' : "View this page's source on GitHub"}</a></p>
  </article>
  ${tocHtml}
</div>
</main>
${footer}
</body>
</html>
`
  writeOutput(outRel, htmlOut)
  return outRel
}

function buildDocsHome(lang) {
  const isZh = lang === 'zh'
  const outRel = path.posix.join(docsHomeDir(lang), 'index.html')
  const fromDir = docsHomeDir(lang)
  const assetRel = siteRel(fromDir, 'assets')
  const homeHref = `${siteRel(fromDir, isZh ? 'zh' : '.')}/`
  const docsHref = './'
  const pluginsHref = `${siteRel(fromDir, isZh ? 'plugins' : 'plugins/en')}/`
  const downloadHref = `${siteRel(fromDir, isZh ? 'zh/download' : 'download')}/`
  const otherHomeHref = docsHomeHref(fromDir, isZh ? 'en' : 'zh')
  const langLabel = isZh ? 'English' : '中文'
  const canonical = `${SITE_BASE}/${docsHomeDir(lang)}/`
  const otherCanonical = `${SITE_BASE}/${docsHomeDir(isZh ? 'en' : 'zh')}/`

  const head = renderHead({
    lang,
    title: isZh ? '文档中心 — Miyo' : 'Documentation — Miyo',
    description: isZh
      ? 'Miyo 文档中心：快速开始、核心工作台、AI 与集成、开发者文档、维护与排障。'
      : 'Miyo documentation: getting started, core workbenches, AI & integrations, developer docs, operations and troubleshooting.',
    canonical,
    alternates: [
      { hreflang: isZh ? 'zh-Hans' : 'en', href: canonical },
      { hreflang: isZh ? 'en' : 'zh-Hans', href: otherCanonical },
      { hreflang: 'x-default', href: `${SITE_BASE}/docs/` },
    ],
    assetPrefix: assetRel,
    og: {
      type: 'website',
      locale: isZh ? 'zh_CN' : 'en_US',
      image: `${SITE_BASE}/assets/home.webp`,
      imageWidth: '2880',
      imageHeight: '1800',
      imageAlt: 'Miyo documentation',
    },
    jsonLd: [
      {
        '@context': 'https://schema.org',
        '@type': 'CollectionPage',
        name: isZh ? 'Miyo 文档中心' : 'Miyo Documentation',
        url: canonical,
        inLanguage: isZh ? 'zh-CN' : 'en',
      },
    ],
  })
  const header = renderHeader({
    lang,
    assetPrefix: assetRel,
    homeHref,
    docsHref,
    pluginsHref,
    downloadHref,
    langHref: otherHomeHref,
    langLabel,
    current: 'docs',
  })
  const breadcrumb = renderBreadcrumb(lang, [
    { label: isZh ? '首页' : 'Home', href: homeHref },
    { label: isZh ? '文档中心' : 'Documentation' },
  ])
  const footer = renderFooter({ lang, docsHref, langHref: otherHomeHref, langLabel })

  const quickDocs = DOCS.filter(
    (d) => d.language === lang && d.category === 'getting-started' && d.order > 0,
  ).sort((a, b) => (a.order ?? 999) - (b.order ?? 999))
  const quickLinks = quickDocs
    .map((d) => `<a class="quick-link" href="${docLink(fromDir, d)}">${escapeHtml(d.title)}</a>`)
    .join('\n      ')

  const categorySections = CATEGORIES.map((cat) => {
    const docs = DOCS.filter((d) => d.category === cat.id).sort((a, b) => {
      if (a.language !== b.language) return a.language === lang ? -1 : 1
      return (a.order ?? 999) - (b.order ?? 999)
    })
    if (!docs.length) return ''
    const cards = docs
      .map((doc) => {
        const other = doc.language !== lang
        return `<a class="doc-index-card" href="${docLink(fromDir, doc)}">
        <div class="doc-card-top">
          <span class="doc-lang-badge">${doc.language === 'zh' ? '中文' : 'EN'}</span>
          ${other ? `<span class="doc-card-other">${isZh ? '其他语言' : 'Other language'}</span>` : ''}
        </div>
        <strong>${escapeHtml(doc.title)}</strong>
        <span>${escapeHtml(doc.description)}</span>
      </a>`
      })
      .join('\n      ')
    return `<section class="doc-category-section" id="category-${cat.id}">
      <div class="doc-category-head">
        <h2>${escapeHtml(cat.title[lang] || cat.title.en)}</h2>
        <p>${escapeHtml(cat.description[lang] || cat.description.en)}</p>
      </div>
      <div class="doc-index-grid">
      ${cards}
      </div>
    </section>`
  })
    .filter(Boolean)
    .join('\n    ')

  const htmlOut = `${head}
<body>
${header}
<main id="main">
${breadcrumb}
<div class="container docs-home">
  <header class="docs-home-head">
    <h1>${isZh ? '文档中心' : 'Documentation'}</h1>
    <p>${isZh ? '按主题查找到 Miyo 的安装、工作台、集成、开发与维护文档。' : 'Find Miyo documentation by topic: getting started, workbenches, integrations, development and operations.'}</p>
    <div class="doc-search-box">
      <input type="search" data-doc-search data-search-index="./search-index.json" placeholder="${isZh ? '搜索文档标题、描述、标签或标题' : 'Search titles, descriptions, tags or headings'}" aria-label="${isZh ? '搜索文档' : 'Search documentation'}">
      <div class="doc-search-results" data-doc-results hidden></div>
    </div>
    <div class="quick-start">
      <h2>${isZh ? '快速开始' : 'Quick start'}</h2>
      <div class="quick-links">
      ${quickLinks}
      </div>
    </div>
    <nav class="docs-category-links" aria-label="${isZh ? '文档分类' : 'Documentation categories'}">
      ${CATEGORIES.map((cat) => `<a href="#category-${cat.id}">${escapeHtml(cat.title[lang] || cat.title.en)}</a>`).join('\n      ')}
    </nav>
  </header>
    ${categorySections}
</div>
</main>
${footer}
</body>
</html>
`
  writeOutput(outRel, htmlOut)
  return outRel
}

function buildRedirectOldDocsHome() {
  const outRel = 'docs/en/index.html'
  const html = `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>Documentation — Miyo</title>
<link rel="canonical" href="${SITE_BASE}/docs/">
<meta http-equiv="refresh" content="0; url=../">
<link rel="stylesheet" href="../../assets/site.css">
</head>
<body>
<main id="main" class="container" style="padding: 80px 24px; text-align: center">
  <h1>Documentation</h1>
  <p style="color: var(--muted)">Redirecting to the <a href="../">English documentation home</a>…</p>
</main>
</body>
</html>
`
  writeOutput(outRel, html)
  return outRel
}

function buildSearchIndex(homeLang) {
  const fromDir = docsHomeDir(homeLang)
  const entries = PREPARED.filter(({ doc }) => !doc.archived).map(({ doc, toc }) => {
    const headings = [doc.title, ...toc.filter((h) => h.depth <= 3).map((h) => h.text)]
    return {
      title: doc.title,
      description: doc.description,
      category: categoryTitle(doc.category, doc.language),
      categoryId: doc.category,
      tags: doc.tags || [],
      language: doc.language,
      headings: [...new Set(headings)],
      url: docLink(fromDir, doc),
    }
  })
  const outRel = path.posix.join(fromDir, 'search-index.json')
  writeOutput(outRel, JSON.stringify(entries, null, 2))
  return outRel
}

function contentDate(paths) {
  const gitDates = []
  const mtimeDates = []
  for (const rel of paths) {
    try {
      const out = execFileSync('git', ['log', '-1', '--format=%cs', '--', rel], { cwd: ROOT, encoding: 'utf8' }).trim()
      if (out) gitDates.push(out)
    } catch {}
    const abs = path.join(ROOT, rel)
    if (existsSync(abs)) {
      mtimeDates.push(new Date(statSync(abs).mtimeMs).toISOString().slice(0, 10))
    }
  }
  const dates = gitDates.length ? gitDates : mtimeDates
  return dates.sort().pop() || new Date().toISOString().slice(0, 10)
}

function buildSitemap() {
  const seen = new Set()
  const urls = []
  const add = (loc, alternates, sources) => {
    if (seen.has(loc)) return
    seen.add(loc)
    urls.push({ loc, alternates, lastmod: contentDate(sources) })
  }
  const homeSources = ['website/content/home.en.json', 'website/content/home.zh.json', 'scripts/build_site_pages.mjs']
  add(`${SITE_BASE}/`, [
    { hreflang: 'en', href: `${SITE_BASE}/` },
    { hreflang: 'zh-Hans', href: `${SITE_BASE}/zh/` },
    { hreflang: 'x-default', href: `${SITE_BASE}/` },
  ], ['website/content/home.en.json', 'scripts/build_site_pages.mjs'])
  add(`${SITE_BASE}/zh/`, [
    { hreflang: 'en', href: `${SITE_BASE}/` },
    { hreflang: 'zh-Hans', href: `${SITE_BASE}/zh/` },
    { hreflang: 'x-default', href: `${SITE_BASE}/` },
  ], ['website/content/home.zh.json', 'scripts/build_site_pages.mjs'])
  const downloadSources = [
    'website/content/home.en.json',
    'website/content/home.zh.json',
    'scripts/build_site_pages.mjs',
    'frontend/src-tauri/tauri.conf.json',
  ]
  add(`${SITE_BASE}/download/`, [
    { hreflang: 'en', href: `${SITE_BASE}/download/` },
    { hreflang: 'zh-Hans', href: `${SITE_BASE}/zh/download/` },
    { hreflang: 'x-default', href: `${SITE_BASE}/download/` },
  ], downloadSources)
  add(`${SITE_BASE}/zh/download/`, [
    { hreflang: 'en', href: `${SITE_BASE}/download/` },
    { hreflang: 'zh-Hans', href: `${SITE_BASE}/zh/download/` },
    { hreflang: 'x-default', href: `${SITE_BASE}/download/` },
  ], downloadSources)
  const docsSources = DOCS.map((d) => d.source).concat(['scripts/site-docs.config.json'])
  add(`${SITE_BASE}/docs/`, [
    { hreflang: 'en', href: `${SITE_BASE}/docs/` },
    { hreflang: 'zh-Hans', href: `${SITE_BASE}/zh/docs/` },
    { hreflang: 'x-default', href: `${SITE_BASE}/docs/` },
  ], docsSources)
  add(`${SITE_BASE}/zh/docs/`, [
    { hreflang: 'en', href: `${SITE_BASE}/docs/` },
    { hreflang: 'zh-Hans', href: `${SITE_BASE}/zh/docs/` },
    { hreflang: 'x-default', href: `${SITE_BASE}/docs/` },
  ], docsSources)
  const pluginSources = ['website/content/plugins.zh.json', 'website/content/plugins.en.json', 'docs/market/index.json', 'plugins/kafka/manifest.json', 'plugins/xxl-job/manifest.json']
  add(`${SITE_BASE}/plugins/`, [
    { hreflang: 'zh-Hans', href: `${SITE_BASE}/plugins/` },
    { hreflang: 'en', href: `${SITE_BASE}/plugins/en/` },
    { hreflang: 'x-default', href: `${SITE_BASE}/plugins/en/` },
  ], pluginSources)
  add(`${SITE_BASE}/plugins/en/`, [
    { hreflang: 'zh-Hans', href: `${SITE_BASE}/plugins/` },
    { hreflang: 'en', href: `${SITE_BASE}/plugins/en/` },
    { hreflang: 'x-default', href: `${SITE_BASE}/plugins/en/` },
  ], pluginSources)

  for (const lang of ['zh', 'en']) {
    for (const plugin of readPluginSlugs(lang)) {
      const base = lang === 'zh' ? `${SITE_BASE}/plugins/${plugin}` : `${SITE_BASE}/plugins/en/${plugin}`
      add(`${base}/`, [
        { hreflang: 'zh-Hans', href: `${SITE_BASE}/plugins/${plugin}/` },
        { hreflang: 'en', href: `${SITE_BASE}/plugins/en/${plugin}/` },
        { hreflang: 'x-default', href: `${SITE_BASE}/plugins/en/${plugin}/` },
      ], [lang === 'zh' ? 'website/content/plugins.zh.json' : 'website/content/plugins.en.json', 'docs/market/index.json', `plugins/${plugin}/manifest.json`])
    }
  }

  for (const doc of DOCS) {
    const pair = doc.pair ? BY_ID.get(doc.pair) : null
    const alternates = []
    if (pair) {
      const enDoc = doc.language === 'en' ? doc : pair
      const zhDoc = doc.language === 'zh' ? doc : pair
      alternates.push({ hreflang: 'en', href: `${SITE_BASE}/${urlPathOf(enDoc)}` })
      alternates.push({ hreflang: 'zh-Hans', href: `${SITE_BASE}/${urlPathOf(zhDoc)}` })
      alternates.push({ hreflang: 'x-default', href: `${SITE_BASE}/${urlPathOf(enDoc)}` })
    }
    add(`${SITE_BASE}/${urlPathOf(doc)}`, alternates, [doc.source, 'scripts/site-docs.config.json'])
  }
  const xml = `<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9"
        xmlns:xhtml="http://www.w3.org/1999/xhtml">
${urls
  .map(
    (u) => `  <url>
    <loc>${escapeHtml(u.loc)}</loc>
    <lastmod>${u.lastmod}</lastmod>
${u.alternates.map((a) => `    <xhtml:link rel="alternate" hreflang="${escapeHtml(a.hreflang)}" href="${escapeHtml(a.href)}"/>`).join('\n')}
    <changefreq>weekly</changefreq>
  </url>`,
  )
  .join('\n')}
</urlset>
`
  writeOutput('sitemap.xml', xml)
}

function readPluginSlugs(lang) {
  const file = path.join(ROOT, `website/content/plugins.${lang}.json`)
  if (!existsSync(file)) return []
  const data = JSON.parse(readFileSync(file, 'utf8'))
  return (data.plugins || []).map((p) => p.slug)
}

function build404() {
  const assetPrefix = './assets'
  const homeHref = './'
  const docsHref = './docs/'
  const pluginsHref = './plugins/en/'
  const downloadHref = './download/'
  const langHref = './zh/'
  const head = renderHead({
    lang: 'en',
    title: '404 — Miyo',
    description: 'Page not found',
    assetPrefix,
    og: { type: 'website' },
    jsonLd: [],
  })
  const header = renderHeader({
    lang: 'en',
    assetPrefix,
    homeHref,
    docsHref,
    pluginsHref,
    downloadHref,
    langHref,
    langLabel: '中文',
    current: '',
  })
  const footer = renderFooter({ lang: 'en', docsHref, langHref, langLabel: '中文' })
  const html = `${head}
<body>
${header}
<main id="main">
  <div class="container" style="max-width: 720px; padding: 80px 24px; text-align: center">
    <p class="version-badge">404</p>
    <h1>Page not found / 页面不存在</h1>
    <p style="margin: 16px 0 24px; color: var(--muted)">The page may have moved. Try the documentation center or return to the homepage.</p>
    <div class="cta" style="display:flex;gap:12px;justify-content:center;flex-wrap:wrap">
      <a class="btn btn-primary" href="./">Home</a>
      <a class="btn btn-secondary" href="./docs/">Documentation</a>
      <a class="btn btn-secondary" href="./plugins/en/">Plugin Center</a>
    </div>
  </div>
</main>
${footer}
</body>
</html>
`
  writeOutput('404.html', html)
}

function writeOutput(outRel, html) {
  const outFile = path.join(SITE, outRel)
  mkdirSync(path.dirname(outFile), { recursive: true })
  writeFileSync(outFile, html)
}

function main() {
  if (!existsSync(path.join(ROOT, 'scripts/node_modules/marked'))) {
    console.error('missing dependency: run `npm ci --prefix scripts` first')
    process.exit(1)
  }
  rmSync(path.join(SITE, 'docs'), { recursive: true, force: true })
  rmSync(path.join(SITE, 'zh/docs'), { recursive: true, force: true })
  const outputs = []
  for (const page of PREPARED) outputs.push(buildArticle(page))
  outputs.push(buildDocsHome('en'))
  outputs.push(buildDocsHome('zh'))
  outputs.push(buildRedirectOldDocsHome())
  outputs.push(buildSearchIndex('en'))
  outputs.push(buildSearchIndex('zh'))
  buildSitemap()
  build404()
  console.log(`generated ${outputs.length} pages (+ search index, sitemap, 404):`)
  for (const o of outputs) console.log(`  website/${o}`)
}

main()
