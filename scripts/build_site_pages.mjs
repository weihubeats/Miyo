import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import {
  SITE_BASE,
  GITHUB_URL,
  RELEASES_URL,
  escapeHtml,
  renderHead,
  renderHeader,
  renderFooter,
} from './site_layout.mjs'

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')

const CONTENT_FILES = [
  { lang: 'zh', file: 'website/content/home.zh.json', out: 'website/zh/index.html' },
  { lang: 'en', file: 'website/content/home.en.json', out: 'website/index.html' },
]

function readJson(rel) {
  return JSON.parse(readFileSync(path.join(ROOT, rel), 'utf8'))
}

function appVersion() {
  return readJson('frontend/src-tauri/tauri.conf.json').version
}

function list(items, renderItem) {
  return items.map(renderItem).join('\n')
}

function renderHero(data) {
  const hero = data.hero
  return `<header class="hero-home" id="top">
  <div class="container hero-home-inner">
    <div class="hero-copy">
      <div class="eyebrow">${escapeHtml(hero.eyebrow)}</div>
      <h1>${escapeHtml(hero.title)}</h1>
      <p class="sub">${escapeHtml(hero.subtitle)}</p>
      <ul class="hero-values">
        ${list(hero.values, (value) => `<li>${escapeHtml(value)}</li>`)}
      </ul>
      <div class="cta">
        <a class="btn btn-primary" href="${escapeHtml(hero.primaryCta.href)}">${escapeHtml(hero.primaryCta.label)}</a>
        <a class="btn btn-secondary" href="${escapeHtml(hero.docsCta.href)}">${escapeHtml(hero.docsCta.label)}</a>
        <a class="text-link" href="${escapeHtml(hero.sourceCta.href)}" rel="noopener">${escapeHtml(hero.sourceCta.label)}</a>
      </div>
      <p class="meta">${escapeHtml(hero.metaLine)}</p>
    </div>
    <figure class="hero-media" data-zoom>
      <img src="${escapeHtml(hero.image)}" alt="${escapeHtml(hero.imageAlt)}" width="2880" height="1800">
    </figure>
  </div>
</header>`
}

function renderWorkflow(data) {
  const wf = data.workflow
  return `<section id="workflow">
  <div class="container">
    <h2>${escapeHtml(wf.title)}</h2>
    <p class="section-sub">${escapeHtml(wf.subtitle)}</p>
    <ol class="workflow-steps">
      ${list(
        wf.steps,
        (step, index) => `<li class="workflow-step">
        <span class="workflow-index" aria-hidden="true">${String(index + 1).padStart(2, '0')}</span>
        <div>
          <h3>${escapeHtml(step.title)}</h3>
          <p>${escapeHtml(step.desc)}</p>
        </div>
      </li>`,
      )}
    </ol>
  </div>
</section>`
}

function renderCapabilities(data) {
  const cap = data.capabilities
  return `<section id="features">
  <div class="container">
    <h2>${escapeHtml(cap.title)}</h2>
    <p class="section-sub">${escapeHtml(cap.subtitle)}</p>
    <div class="capabilities">
      ${list(
        cap.items,
        (item) => `<article class="capability">
        <figure class="capability-media" data-zoom>
          <img src="${escapeHtml(item.image)}" alt="${escapeHtml(item.imageAlt)}" loading="lazy" width="2880" height="1800">
        </figure>
        <div class="capability-body">
          <h3>${escapeHtml(item.title)}</h3>
          <p>${escapeHtml(item.summary)}</p>
          <a class="text-link" href="${escapeHtml(item.link)}">${escapeHtml(item.linkLabel)}</a>
        </div>
      </article>`,
      )}
    </div>
  </div>
</section>`
}

function renderWhy(data) {
  const why = data.why
  return `<section id="why" class="section-muted">
  <div class="container">
    <h2>${escapeHtml(why.title)}</h2>
    <p class="section-sub">${escapeHtml(why.subtitle)}</p>
    <div class="why-grid">
      ${list(
        why.items,
        (item) => `<div class="why-item">
        <h3>${escapeHtml(item.title)}</h3>
        <p>${escapeHtml(item.desc)}</p>
      </div>`,
      )}
    </div>
  </div>
</section>`
}

function renderPlugins(data) {
  const plugins = data.plugins
  return `<section id="plugins">
  <div class="container">
    <h2>${escapeHtml(plugins.title)}</h2>
    <p class="section-sub">${escapeHtml(plugins.subtitle)}</p>
    <div class="plugin-grid">
      ${list(
        plugins.items,
        (item) => `<article class="plugin-card">
        <div class="plugin-head">
          <h3>${escapeHtml(item.name)}</h3>
          <span class="version-badge">${escapeHtml(item.status)}</span>
        </div>
        <p class="plugin-scenario">${escapeHtml(item.scenario)}</p>
        <ul class="plugin-abilities">
          ${list(item.abilities, (ability) => `<li>${escapeHtml(ability)}</li>`)}
        </ul>
        <a class="text-link" href="${escapeHtml(item.link)}">${escapeHtml(item.linkLabel)}</a>
      </article>`,
      )}
    </div>
  </div>
</section>`
}

function renderGallery(data) {
  const gallery = data.gallery
  return `<section id="screenshots">
  <div class="container">
    <h2>${escapeHtml(gallery.title)}</h2>
    <p class="section-sub">${escapeHtml(gallery.subtitle)}</p>
    <div class="screenshots">
      ${list(
        gallery.items,
        (item) => `<figure class="shot" data-zoom>
        <div class="shot-media"><img src="${escapeHtml(item.src)}" alt="${escapeHtml(item.alt)}" loading="lazy" width="2880" height="1800"></div>
        <figcaption>${escapeHtml(item.caption)}</figcaption>
      </figure>`,
      )}
    </div>
  </div>
</section>`
}

function renderDownloadBody(data) {
  const dl = data.download
  return `<div class="download-cta">
      <a class="btn btn-primary" href="${RELEASES_URL}/latest" rel="noopener">${escapeHtml(
        data.lang === 'zh' ? '前往 GitHub Releases 下载' : 'Get the latest release',
      )}</a>
    </div>
    <div class="download-cards">
      ${list(
        dl.platforms,
        (p) => `<a class="dl-card" href="${RELEASES_URL}/latest" rel="noopener">
        <strong>${escapeHtml(p.os)}</strong>
        <span>${escapeHtml(p.detail)}</span>
      </a>`,
      )}
    </div>
    <p class="note">${escapeHtml(dl.note)}</p>`
}

function renderDownload(data) {
  const dl = data.download
  return `<section id="download">
  <div class="container download-section">
    <h2>${escapeHtml(dl.title)}</h2>
    <p class="section-sub">${escapeHtml(dl.subtitle)}</p>
    ${renderDownloadBody(data)}
  </div>
</section>`
}

function renderFaq(data) {
  const faq = data.faq
  return `<section id="faq">
  <div class="container">
    <h2>${escapeHtml(faq.title)}</h2>
    <div class="faq">
      ${list(
        faq.items,
        (item, index) => `<details${index === 0 ? ' open' : ''}>
        <summary>${escapeHtml(item.q)}</summary>
        <p>${escapeHtml(item.a)}</p>
      </details>`,
      )}
    </div>
  </div>
</section>`
}

function buildPage(data) {
  const meta = data.meta
  const structuredData = [
    {
      '@context': 'https://schema.org',
      '@type': 'SoftwareApplication',
      name: 'Miyo',
      softwareVersion: appVersion(),
      applicationCategory: 'DeveloperApplication',
      operatingSystem: 'Windows, macOS, Linux',
      inLanguage: data.lang === 'zh' ? 'zh-CN' : 'en',
      url: meta.canonical,
      screenshot: `${SITE_BASE}/assets/home.webp`,
      featureList: meta.featureList,
      offers: { '@type': 'Offer', price: '0', priceCurrency: 'USD' },
      license: 'https://github.com/weihubeats/Miyo/blob/main/LICENSE',
    },
    {
      '@context': 'https://schema.org',
      '@type': 'FAQPage',
      mainEntity: data.faq.items.map((item) => ({
        '@type': 'Question',
        name: item.q,
        acceptedAnswer: { '@type': 'Answer', text: item.a },
      })),
    },
  ]

  const head = renderHead({
    lang: data.lang,
    title: meta.title,
    description: meta.description,
    canonical: meta.canonical,
    alternates: meta.alternates,
    assetPrefix: meta.assetPrefix,
    og: {
      type: 'website',
      locale: meta.locale,
      image: `${SITE_BASE}/assets/home.webp`,
      imageWidth: '2880',
      imageHeight: '1800',
      imageAlt: meta.ogImageAlt,
    },
    jsonLd: structuredData,
  })
  const header = renderHeader({
    lang: data.lang,
    assetPrefix: meta.assetPrefix,
    homeHref: meta.homeHref,
    docsHref: meta.docsHref,
    pluginsHref: meta.pluginsHref,
    downloadHref: './download/',
    langHref: meta.langHref,
    langLabel: meta.langLabel,
    current: 'products',
  })
  const footer = renderFooter({
    lang: data.lang,
    docsHref: meta.docsHref,
    langHref: meta.langHref,
    langLabel: meta.langLabel,
  })

  return `${head}
<body>
${header}
<main id="main">
${renderHero(data)}
${renderWorkflow(data)}
${renderCapabilities(data)}
${renderWhy(data)}
${renderPlugins(data)}
${renderGallery(data)}
${renderDownload(data)}
${renderFaq(data)}
</main>
${footer}
</body>
</html>
`
}

function buildDownloadPage(data) {
  const isZh = data.lang === 'zh'
  const dl = data.download
  const canonical = `${SITE_BASE}/${isZh ? 'zh/' : ''}download/`
  const assetPrefix = isZh ? '../../assets' : '../assets'
  const homeHref = '../'
  const docsHref = isZh ? '../docs/' : '../docs/en/'
  const pluginsHref = isZh ? '../../plugins/' : '../plugins/en/'
  const langHref = isZh ? '../../download/' : '../zh/download/'
  const langLabel = isZh ? 'English' : '中文'
  const alternates = [
    { hreflang: 'en', href: `${SITE_BASE}/download/` },
    { hreflang: 'zh-Hans', href: `${SITE_BASE}/zh/download/` },
    { hreflang: 'x-default', href: `${SITE_BASE}/download/` },
  ]
  const head = renderHead({
    lang: data.lang,
    title: `${dl.title} — Miyo`,
    description: dl.subtitle,
    canonical,
    alternates,
    assetPrefix,
    og: {
      type: 'website',
      locale: isZh ? 'zh_CN' : 'en_US',
      image: `${SITE_BASE}/assets/home.webp`,
      imageWidth: '2880',
      imageHeight: '1800',
      imageAlt: isZh ? 'Miyo 下载' : 'Download Miyo',
    },
    jsonLd: [
      {
        '@context': 'https://schema.org',
        '@type': 'WebPage',
        name: `${dl.title} — Miyo`,
        description: dl.subtitle,
        url: canonical,
        inLanguage: isZh ? 'zh-CN' : 'en',
      },
    ],
  })
  const header = renderHeader({
    lang: data.lang,
    assetPrefix,
    homeHref,
    docsHref,
    pluginsHref,
    downloadHref: './',
    langHref,
    langLabel,
    current: 'download',
  })
  const footer = renderFooter({ lang: data.lang, docsHref, langHref, langLabel })
  return `${head}
<body>
${header}
<main id="main">
  <div class="container plugin-center">
    <header class="plugin-center-head">
      <div class="eyebrow">${isZh ? '下载' : 'Download'}</div>
      <h1>${escapeHtml(dl.title)}</h1>
      <p>${escapeHtml(dl.subtitle)}</p>
      <p class="plugin-center-version">Miyo ${escapeHtml(appVersion())}</p>
    </header>
    <section class="download-section">
      ${renderDownloadBody(data)}
      <p><a class="text-link" href="${docsHref}">${isZh ? '查看安装与快速开始文档' : 'Read installation and getting-started docs'}</a></p>
    </section>
  </div>
</main>
${footer}
</body>
</html>
`
}

function validatePair(dataList) {
  const [zh, en] = dataList
  const checks = [
    ['workflow.steps', zh.workflow.steps.length, en.workflow.steps.length],
    ['capabilities.items', zh.capabilities.items.length, en.capabilities.items.length],
    ['why.items', zh.why.items.length, en.why.items.length],
    ['plugins.items', zh.plugins.items.length, en.plugins.items.length],
    ['gallery.items', zh.gallery.items.length, en.gallery.items.length],
    ['faq.items', zh.faq.items.length, en.faq.items.length],
  ]
  const mismatch = checks.filter(([, a, b]) => a !== b)
  if (mismatch.length) {
    console.error('Bilingual home structure mismatch:', mismatch.map(([name, a, b]) => `${name}: zh=${a} en=${b}`).join(', '))
    process.exit(1)
  }
}

function main() {
  const dataList = CONTENT_FILES.map(({ file }) => {
    if (!existsSync(path.join(ROOT, file))) {
      console.error(`missing content file: ${file}`)
      process.exit(1)
    }
    return readJson(file)
  })
  validatePair(dataList)
  for (let i = 0; i < CONTENT_FILES.length; i += 1) {
    const data = dataList[i]
    const out = CONTENT_FILES[i].out
    writeFileSync(path.join(ROOT, out), buildPage(data))
    console.log(`generated ${out}`)
    const downloadOut = data.lang === 'zh' ? 'website/zh/download/index.html' : 'website/download/index.html'
    mkdirSync(path.dirname(path.join(ROOT, downloadOut)), { recursive: true })
    writeFileSync(path.join(ROOT, downloadOut), buildDownloadPage(data))
    console.log(`generated ${downloadOut}`)
  }
}

main()
