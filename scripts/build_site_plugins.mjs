import { existsSync, readFileSync, readdirSync, statSync, writeFileSync, mkdirSync } from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import {
  SITE_BASE,
  GITHUB_URL,
  escapeHtml,
  renderHead,
  renderHeader,
  renderFooter,
  renderBreadcrumb,
} from './site_layout.mjs'

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const SITE = path.join(ROOT, 'website')

const CONTENT_FILES = [
  { lang: 'zh', file: 'website/content/plugins.zh.json' },
  { lang: 'en', file: 'website/content/plugins.en.json' },
]

const LABELS = {
  zh: {
    back: '返回插件列表',
    positioning: '插件定位',
    scenarios: '适用场景',
    features: '核心功能',
    screenshots: '真实界面截图',
    examples: '操作示例',
    install: '安装方法',
    compatibility: '兼容性',
    security: '安全和权限',
    permissions: '所需权限',
    docs: '相关文档',
    release: 'GitHub Release',
    version: '当前版本',
    minApp: '最低 Miyo 版本',
    platforms: '支持平台',
    kind: '类型',
    viewRelease: '查看 GitHub Release',
    openInstall: '查看安装方法',
  },
  en: {
    back: 'Back to plugins',
    positioning: 'Overview',
    scenarios: 'Use cases',
    features: 'Core features',
    screenshots: 'Screenshots',
    examples: 'Usage examples',
    install: 'Installation',
    compatibility: 'Compatibility',
    security: 'Security and permissions',
    permissions: 'Permissions',
    docs: 'Related documentation',
    release: 'GitHub Release',
    version: 'Current version',
    minApp: 'Minimum Miyo version',
    platforms: 'Supported platforms',
    kind: 'Type',
    viewRelease: 'View GitHub Release',
    openInstall: 'Installation',
  },
}

function readJson(rel) {
  return JSON.parse(readFileSync(path.join(ROOT, rel), 'utf8'))
}

function loadManifests() {
  const dir = path.join(ROOT, 'plugins')
  const manifests = new Map()
  for (const name of readdirSync(dir)) {
    const manifestPath = path.join(dir, name, 'manifest.json')
    if (!existsSync(manifestPath) || !statSync(manifestPath).isFile()) continue
    const manifest = JSON.parse(readFileSync(manifestPath, 'utf8'))
    manifests.set(manifest.id, manifest)
  }
  return manifests
}

function loadAppVersion() {
  const conf = readJson('frontend/src-tauri/tauri.conf.json')
  return conf.version
}

function platformLabel(key) {
  const labels = {
    'macos-arm64': 'macOS arm64',
    'macos-x64': 'macOS x64',
    'linux-x64': 'Linux x64',
    'windows-x64': 'Windows x64',
  }
  return labels[key] || key
}

function releaseInfo(marketEntry) {
  const downloads = marketEntry.downloads || {}
  const urls = Object.values(downloads)
  for (const url of urls) {
    const match = url.match(/\/releases\/download\/([^/]+)\//)
    if (match) {
      const tag = match[1]
      if (!tag.includes(marketEntry.version)) {
        console.error(`release tag "${tag}" does not match ${marketEntry.id} version ${marketEntry.version}`)
        process.exit(1)
      }
      return {
        url: `${GITHUB_URL}/releases/tag/${tag}`,
        tag,
        kind: 'plugin',
      }
    }
  }
  return {
    url: `${GITHUB_URL}/releases`,
    tag: null,
    kind: 'app',
  }
}

function resolvePlugins(data, market, manifests) {
  const marketById = new Map(market.plugins.map((p) => [p.id, p]))
  const contentIds = new Set(data.plugins.map((p) => p.id))
  for (const entry of market.plugins) {
    if (!contentIds.has(entry.id)) {
      console.error(`plugin center content is missing market entry: ${entry.id}`)
      process.exit(1)
    }
  }

  return data.plugins.map((plugin) => {
    const entry = marketById.get(plugin.id)
    if (!entry) {
      console.error(`market index is missing plugin: ${plugin.id}`)
      process.exit(1)
    }
    const manifest = manifests.get(plugin.id)
    if (plugin.kind === 'plugin') {
      if (!manifest) {
        console.error(`independent plugin ${plugin.id} has no plugins/*/manifest.json`)
        process.exit(1)
      }
      for (const field of ['version', 'min_app_version']) {
        if (manifest[field] !== entry[field]) {
          console.error(`manifest/market mismatch for ${plugin.id}: ${field} manifest=${manifest[field]} market=${entry[field]}`)
          process.exit(1)
        }
      }
      if (manifest.platforms) {
        const marketPlatforms = Object.keys(entry.downloads || {}).sort()
        const manifestPlatforms = [...manifest.platforms].sort()
        if (marketPlatforms.join(',') !== manifestPlatforms.join(',')) {
          console.error(`manifest/market platform mismatch for ${plugin.id}: manifest=${manifestPlatforms} market=${marketPlatforms}`)
          process.exit(1)
        }
      }
    } else if (plugin.kind === 'builtin' && manifest) {
      console.warn(`built-in plugin ${plugin.id} also has a manifest; treating it as built-in per content.`)
    }

    const marketPlatforms = Object.keys(entry.downloads || {}).map(platformLabel)
    const platforms = marketPlatforms.length ? marketPlatforms : plugin.platforms || []
    if (!platforms.length) {
      console.error(`no verifiable platforms for ${plugin.id}`)
      process.exit(1)
    }

    return {
      ...plugin,
      version: entry.version,
      minApp: entry.min_app_version,
      permissions: entry.permissions || manifest?.permissions || [],
      platforms,
      release: releaseInfo(entry),
      installLabel: data.index.kinds[plugin.kind],
    }
  })
}

function iconSvg(name) {
  if (name === 'java') {
    return '<svg viewBox="0 0 24 24" width="24" height="24" aria-hidden="true"><path d="M7 9h9v5.5a4.5 4.5 0 0 1-9 0V9Zm9 1h1.2a2.3 2.3 0 0 1 0 4.6H16M9 4c-1.2 1.1-1.2 2 0 3M12 3.5c-1.2 1.1-1.2 2 0 3M6 21h12" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></svg>'
  }
  if (name === 'kafka') {
    return '<svg viewBox="0 0 24 24" width="24" height="24" aria-hidden="true"><circle cx="12" cy="6" r="2.2" fill="none" stroke="currentColor" stroke-width="1.7"/><circle cx="6" cy="17" r="2.2" fill="none" stroke="currentColor" stroke-width="1.7"/><circle cx="18" cy="17" r="2.2" fill="none" stroke="currentColor" stroke-width="1.7"/><path d="M11 8 7 15M13 8l4 7M8.2 17h7.6" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"/></svg>'
  }
  if (name === 'xxl-job') {
    return '<svg viewBox="0 0 24 24" width="24" height="24" aria-hidden="true"><rect x="4" y="5" width="16" height="15" rx="2.5" fill="none" stroke="currentColor" stroke-width="1.7"/><path d="M8 3v4M16 3v4M4 10h16M12 13v3l2 1.5" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></svg>'
  }
  return '<svg viewBox="0 0 24 24" width="24" height="24" aria-hidden="true"><rect x="4" y="4" width="16" height="16" rx="3" fill="none" stroke="currentColor" stroke-width="1.7"/><path d="M8 9h8M8 13h5" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"/></svg>'
}

function pluginSearchText(plugin) {
  return [
    plugin.name,
    plugin.tagline,
    plugin.summary,
    plugin.kind,
    ...(plugin.scenarios || []).map((s) => `${s.title} ${s.desc}`),
    ...(plugin.features || []).map((f) => `${f.title} ${f.desc}`),
  ]
    .join(' ')
    .toLowerCase()
}

function renderedCard(plugin, index, lang) {
  const labels = LABELS[lang]
  const t = index
  const kindLabel = t.kinds[plugin.kind]
  const install = t.install[plugin.kind]
  return `<article class="plugin-index-card" data-plugin-card data-kind="${plugin.kind}" data-search="${escapeHtml(pluginSearchText(plugin))}">
  <div class="plugin-index-head">
    <span class="plugin-icon">${iconSvg(plugin.icon)}</span>
    <div>
      <h2><a href="./${plugin.slug}/">${escapeHtml(plugin.name)}</a></h2>
      <p class="plugin-tagline">${escapeHtml(plugin.tagline)}</p>
    </div>
  </div>
  <div class="plugin-index-badges">
    <span class="status-badge status-${plugin.kind}">${escapeHtml(kindLabel)}</span>
  </div>
  <p class="plugin-summary">${escapeHtml(plugin.summary)}</p>
  <dl class="plugin-card-meta">
    <div><dt>${escapeHtml(t.labels.version)}</dt><dd>${escapeHtml(plugin.version)}</dd></div>
    <div><dt>${escapeHtml(t.labels.minApp)}</dt><dd>${escapeHtml(plugin.minApp)}</dd></div>
    <div><dt>${escapeHtml(t.labels.platforms)}</dt><dd>${escapeHtml(plugin.platforms.join(', '))}</dd></div>
    <div><dt>${escapeHtml(t.labels.install)}</dt><dd>${escapeHtml(install)}</dd></div>
  </dl>
  <div class="plugin-index-actions">
    <a class="btn btn-secondary" href="./${plugin.slug}/">${escapeHtml(t.labels.detail)}</a>
  </div>
</article>`
}

function buildIndex(data, plugins, appVersion) {
  const lang = data.lang
  const meta = data.meta
  const index = data.index
  const isZh = lang === 'zh'
  const labels = LABELS[lang]
  const downloadHref = `${path.posix.relative(isZh ? 'plugins' : 'plugins/en', isZh ? 'zh/download' : 'download')}/`
  const canonical = meta.indexCanonical
  const head = renderHead({
    lang,
    title: isZh ? '插件中心 — Miyo' : 'Plugin Center — Miyo',
    description: index.subtitle,
    canonical,
    alternates: [
      { hreflang: isZh ? 'zh-Hans' : 'en', href: canonical },
      { hreflang: isZh ? 'en' : 'zh-Hans', href: isZh ? `${SITE_BASE}/plugins/en/` : `${SITE_BASE}/plugins/` },
      { hreflang: 'x-default', href: `${SITE_BASE}/plugins/en/` },
    ],
    assetPrefix: meta.indexAssetPrefix,
    og: {
      type: 'website',
      locale: isZh ? 'zh_CN' : 'en_US',
      image: `${SITE_BASE}/assets/plugins.webp`,
      imageWidth: '2880',
      imageHeight: '1800',
      imageAlt: 'Miyo plugin center',
    },
    jsonLd: [
      {
        '@context': 'https://schema.org',
        '@type': 'CollectionPage',
        name: isZh ? 'Miyo 插件中心' : 'Miyo Plugin Center',
        description: index.subtitle,
        url: canonical,
        inLanguage: isZh ? 'zh-CN' : 'en',
      },
    ],
  })
  const header = renderHeader({
    lang,
    assetPrefix: meta.indexAssetPrefix,
    homeHref: meta.indexHomeHref,
    docsHref: meta.indexDocsHref,
    pluginsHref: meta.indexPluginsHref,
    downloadHref,
    langHref: meta.indexLangHref,
    langLabel: meta.indexLangLabel,
    current: 'plugins',
  })
  const breadcrumb = renderBreadcrumb(lang, [
    { label: isZh ? '首页' : 'Home', href: meta.indexHomeHref },
    { label: isZh ? '插件中心' : 'Plugin Center' },
  ])
  const footer = renderFooter({
    lang,
    docsHref: meta.indexDocsHref,
    langHref: meta.indexLangHref,
    langLabel: meta.indexLangLabel,
  })
  const filters = index.filters
    .map(
      (f, i) =>
        `<button class="filter-chip${i === 0 ? ' is-active' : ''}" type="button" data-plugin-filter="${f.id}" aria-pressed="${i === 0}">${escapeHtml(f.label)}</button>`,
    )
    .join('\n      ')
  const cards = plugins.map((p) => renderedCard(p, index, lang)).join('\n      ')

  const html = `${head}
<body>
${header}
<main id="main">
${breadcrumb}
<div class="container plugin-center">
  <header class="plugin-center-head">
    <div class="eyebrow">${escapeHtml(index.eyebrow)}</div>
    <h1>${escapeHtml(index.title)}</h1>
    <p>${escapeHtml(index.subtitle)}</p>
    <p class="plugin-center-version">Miyo ${escapeHtml(appVersion)}</p>
  </header>
  <div class="plugin-toolbar">
    <label class="plugin-search">
      <span class="sr-only">${escapeHtml(index.searchPlaceholder)}</span>
      <input type="search" data-plugin-search placeholder="${escapeHtml(index.searchPlaceholder)}" aria-label="${escapeHtml(index.searchPlaceholder)}">
    </label>
    <div class="filter-chips" role="group" aria-label="${isZh ? '插件分类' : 'Plugin categories'}">
      ${filters}
    </div>
  </div>
  <p class="empty-state" data-plugin-empty hidden>${escapeHtml(index.empty)}</p>
  <div class="plugin-index-grid" data-plugin-grid>
      ${cards}
  </div>
  <p class="plugin-center-note">${isZh ? '插件版本与最低 Miyo 版本由插件市场索引与插件 manifest 生成；独立插件通过 GitHub Releases 分发。' : 'Plugin versions and minimum Miyo versions are generated from the plugin market index and plugin manifests; independent plugins are distributed through GitHub Releases.'}</p>
</div>
</main>
${footer}
</body>
</html>
`
  writeOutput(isZh ? 'plugins/index.html' : 'plugins/en/index.html', html)
}

function featureList(features) {
  return features
    .map(
      (feature) => `<div class="plugin-feature">
        <h3>${escapeHtml(feature.title)}</h3>
        <p>${escapeHtml(feature.desc)}</p>
      </div>`,
    )
    .join('\n      ')
}

function scenarioList(scenarios) {
  return scenarios
    .map(
      (scenario) => `<div class="plugin-scenario-item">
        <h3>${escapeHtml(scenario.title)}</h3>
        <p>${escapeHtml(scenario.desc)}</p>
      </div>`,
    )
    .join('\n      ')
}

function screenshotList(screenshots) {
  return screenshots
    .map(
      (shot) => `<figure class="shot" data-zoom>
        <div class="shot-media"><img src="${escapeHtml(shot.src)}" alt="${escapeHtml(shot.alt)}" loading="lazy" width="2880" height="1800"></div>
        <figcaption>${escapeHtml(shot.caption)}</figcaption>
      </figure>`,
    )
    .join('\n      ')
}

function exampleList(examples) {
  return examples
    .map(
      (example) => `<div class="plugin-example">
        <h3>${escapeHtml(example.title)}</h3>
        <ol>
          ${example.steps.map((step) => `<li>${escapeHtml(step)}</li>`).join('\n          ')}
        </ol>
      </div>`,
    )
    .join('\n    ')
}

function buildDetail(data, market, plugin, appVersion) {
  const lang = data.lang
  const meta = data.meta
  const labels = LABELS[lang]
  const isZh = lang === 'zh'
  const outRel = isZh ? `plugins/${plugin.slug}/index.html` : `plugins/en/${plugin.slug}/index.html`
  const downloadHref = `${path.posix.relative(path.posix.dirname(outRel), isZh ? 'zh/download' : 'download')}/`
  const canonical = `${SITE_BASE}/${isZh ? 'plugins' : 'plugins/en'}/${plugin.slug}/`
  const pairCanonical = `${SITE_BASE}/${isZh ? 'plugins/en' : 'plugins'}/${plugin.slug}/`
  const langHref = isZh ? `../en/${plugin.slug}/` : `../../${plugin.slug}/`

  const head = renderHead({
    lang,
    title: `${plugin.name} — ${isZh ? 'Miyo 插件中心' : 'Miyo Plugin Center'}`,
    description: plugin.summary,
    canonical,
    alternates: [
      { hreflang: isZh ? 'zh-Hans' : 'en', href: canonical },
      { hreflang: isZh ? 'en' : 'zh-Hans', href: pairCanonical },
      { hreflang: 'x-default', href: `${SITE_BASE}/plugins/en/${plugin.slug}/` },
    ],
    assetPrefix: meta.assetPrefix,
    og: {
      type: 'article',
      locale: isZh ? 'zh_CN' : 'en_US',
      image: `${SITE_BASE}/assets/home.webp`,
      imageWidth: '2880',
      imageHeight: '1800',
      imageAlt: plugin.name,
    },
    jsonLd: [
      {
        '@context': 'https://schema.org',
        '@graph': [
          {
            '@type': 'TechArticle',
            headline: `${plugin.name} — Miyo`,
            description: plugin.summary,
            inLanguage: isZh ? 'zh-CN' : 'en',
            url: canonical,
          },
          {
            '@type': 'BreadcrumbList',
            itemListElement: [
              { '@type': 'ListItem', position: 1, name: isZh ? '首页' : 'Home', item: meta.homeHref },
              { '@type': 'ListItem', position: 2, name: isZh ? '插件中心' : 'Plugin Center', item: `${SITE_BASE}/${isZh ? 'plugins' : 'plugins/en'}/` },
              { '@type': 'ListItem', position: 3, name: plugin.name, item: canonical },
            ],
          },
        ],
      },
    ],
  })
  const header = renderHeader({
    lang,
    assetPrefix: meta.assetPrefix,
    homeHref: meta.homeHref,
    docsHref: meta.docsHref,
    pluginsHref: meta.pluginsHref,
    downloadHref,
    langHref,
    langLabel: isZh ? 'English' : '中文',
    current: 'plugins',
  })
  const breadcrumb = renderBreadcrumb(lang, [
    { label: isZh ? '首页' : 'Home', href: meta.homeHref },
    { label: isZh ? '插件中心' : 'Plugin Center', href: meta.pluginsHref },
    { label: plugin.name },
  ])
  const footer = renderFooter({ lang, docsHref: meta.docsHref, langHref, langLabel: isZh ? 'English' : '中文' })

  const cur = isZh ? '：' : ': '
  const permissions = plugin.permissions.length
    ? plugin.permissions.map((p) => `<code class="permission-code">${escapeHtml(p)}</code>`).join(' ')
    : '<span class="muted">—</span>'
  const docs = plugin.docs
    .map((doc) => `<li><a class="text-link" href="${escapeHtml(doc.href)}">${escapeHtml(doc.label)}</a></li>`)
    .join('\n      ')

  const html = `${head}
<body>
${header}
<main id="main">
${breadcrumb}
<div class="container plugin-detail">
  <p class="plugin-back"><a class="text-link" href="../">${escapeHtml(labels.back)}</a></p>
  <header class="plugin-detail-head">
    <span class="plugin-icon plugin-icon-lg">${iconSvg(plugin.icon)}</span>
    <div>
      <div class="plugin-index-badges">
        <span class="status-badge status-${plugin.kind}">${escapeHtml(data.index.kinds[plugin.kind])}</span>
      </div>
      <h1>${escapeHtml(plugin.name)}</h1>
      <p class="plugin-tagline">${escapeHtml(plugin.tagline)}</p>
      <div class="plugin-detail-actions">
        <a class="btn btn-primary" href="${escapeHtml(plugin.release.url)}" rel="noopener">${escapeHtml(labels.viewRelease)}</a>
        <a class="btn btn-secondary" href="#install">${escapeHtml(labels.openInstall)}</a>
      </div>
    </div>
  </header>

  <dl class="plugin-facts">
    <div><dt>${escapeHtml(labels.version)}</dt><dd>${escapeHtml(plugin.version)}</dd></div>
    <div><dt>${escapeHtml(labels.minApp)}</dt><dd>${escapeHtml(plugin.minApp)}</dd></div>
    <div><dt>${escapeHtml(labels.platforms)}</dt><dd>${escapeHtml(plugin.platforms.join(', '))}</dd></div>
    <div><dt>${escapeHtml(labels.kind)}</dt><dd>${escapeHtml(data.index.kinds[plugin.kind])}</dd></div>
  </dl>

  <section id="positioning">
    <h2>${escapeHtml(labels.positioning)}</h2>
    <p>${escapeHtml(plugin.positioning)}</p>
  </section>

  <section id="scenarios">
    <h2>${escapeHtml(labels.scenarios)}</h2>
    <div class="plugin-grid-list">
      ${scenarioList(plugin.scenarios)}
    </div>
  </section>

  <section id="features">
    <h2>${escapeHtml(labels.features)}</h2>
    <div class="plugin-feature-grid">
      ${featureList(plugin.features)}
    </div>
  </section>

  <section id="screenshots">
    <h2>${escapeHtml(labels.screenshots)}</h2>
    <div class="screenshots plugin-screenshots">
      ${screenshotList(plugin.screenshots)}
    </div>
  </section>

  <section id="examples">
    <h2>${escapeHtml(labels.examples)}</h2>
    <div class="plugin-examples">
      ${exampleList(plugin.examples)}
    </div>
  </section>

  <section id="install">
    <h2>${escapeHtml(labels.install)}</h2>
    <div class="callout">
      <p><strong>${escapeHtml(plugin.install.label)}</strong></p>
      <ol>
        ${plugin.install.steps.map((step) => `<li>${escapeHtml(step)}</li>`).join('\n        ')}
      </ol>
    </div>
  </section>

  <section id="compatibility">
    <h2>${escapeHtml(labels.compatibility)}</h2>
    <ul class="plugin-fact-list">
      <li>${escapeHtml(labels.version)}${cur}${escapeHtml(plugin.version)}</li>
      <li>${escapeHtml(labels.minApp)}${cur}${escapeHtml(plugin.minApp)}</li>
      <li>${escapeHtml(labels.platforms)}${cur}${escapeHtml(plugin.platforms.join(', '))}</li>
      ${plugin.compatibility?.extra ? `<li>${escapeHtml(plugin.compatibility.extra)}</li>` : ''}
    </ul>
  </section>

  <section id="security">
    <h2>${escapeHtml(labels.security)}</h2>
    <ul class="plugin-fact-list">
      ${plugin.security.map((item) => `<li>${escapeHtml(item)}</li>`).join('\n      ')}
    </ul>
    <p class="plugin-permissions-label">${escapeHtml(labels.permissions)}</p>
    <p class="plugin-permissions">${permissions}</p>
  </section>

  <section id="docs">
    <h2>${escapeHtml(labels.docs)}</h2>
    <ul class="plugin-doc-list">
      ${docs}
    </ul>
  </section>

  <section id="release">
    <h2>${escapeHtml(labels.release)}</h2>
    <p><a class="text-link" href="${escapeHtml(plugin.release.url)}" rel="noopener">${escapeHtml(plugin.release.url)}</a></p>
  </section>
</div>
</main>
${footer}
</body>
</html>
`
  writeOutput(outRel, html)
}

function writeOutput(outRel, html) {
  const outFile = path.join(SITE, outRel)
  mkdirSync(path.dirname(outFile), { recursive: true })
  writeFileSync(outFile, html)
}

function main() {
  const market = readJson('docs/market/index.json')
  const manifests = loadManifests()
  const appVersion = loadAppVersion()
  const dataList = CONTENT_FILES.map(({ file }) => readJson(file))
  for (const data of dataList) {
    const plugins = resolvePlugins(data, market, manifests)
    buildIndex(data, plugins, appVersion)
    for (const plugin of plugins) buildDetail(data, market, plugin, appVersion)
    console.log(`generated plugin center (${data.lang}): 1 index + ${plugins.length} details`)
  }
}

main()
