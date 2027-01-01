export const SITE_BASE = 'https://weihubeats.github.io/Miyo'
export const GITHUB_URL = 'https://github.com/weihubeats/Miyo'
export const RELEASES_URL = 'https://github.com/weihubeats/Miyo/releases'
export const LICENSE_URL = 'https://github.com/weihubeats/Miyo/blob/main/LICENSE'

export function escapeHtml(s) {
  return String(s)
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
}

export function text(lang, zh, en) {
  return lang === 'zh' ? zh : en
}

/**
 * 统一 `<head>`。所有页面都只引用 website/assets/site.css 与 site.js。
 */
export function renderHead({
  lang,
  title,
  description,
  canonical,
  alternates = [],
  assetPrefix,
  og = {},
  jsonLd = [],
}) {
  const langAttr = lang === 'zh' ? 'zh-CN' : 'en'
  const alternateLinks = alternates
    .map((a) => `<link rel="alternate" hreflang="${escapeHtml(a.hreflang)}" href="${escapeHtml(a.href)}">`)
    .join('\n')
  const ogMeta = [
    og.type ? `<meta property="og:type" content="${escapeHtml(og.type)}">` : '',
    `<meta property="og:site_name" content="Miyo">`,
    og.locale ? `<meta property="og:locale" content="${escapeHtml(og.locale)}">` : '',
    canonical ? `<meta property="og:url" content="${escapeHtml(canonical)}">` : '',
    `<meta property="og:title" content="${escapeHtml(title)}">`,
    description ? `<meta property="og:description" content="${escapeHtml(description)}">` : '',
    og.image ? `<meta property="og:image" content="${escapeHtml(og.image)}">` : '',
    og.imageWidth ? `<meta property="og:image:width" content="${escapeHtml(og.imageWidth)}">` : '',
    og.imageHeight ? `<meta property="og:image:height" content="${escapeHtml(og.imageHeight)}">` : '',
    og.imageAlt ? `<meta property="og:image:alt" content="${escapeHtml(og.imageAlt)}">` : '',
    `<meta name="twitter:card" content="summary_large_image">`,
    `<meta name="twitter:title" content="${escapeHtml(title)}">`,
    description ? `<meta name="twitter:description" content="${escapeHtml(description)}">` : '',
    og.image ? `<meta name="twitter:image" content="${escapeHtml(og.image)}">` : '',
  ]
    .filter(Boolean)
    .join('\n')

  const schemas = jsonLd.map((data) => `<script type="application/ld+json">\n${JSON.stringify(data)}\n</script>`).join('\n')
  const sitePrefix = assetPrefix.replace(/\/?assets$/, '')

  return `<!DOCTYPE html>
<html lang="${langAttr}">
<head>
<meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<title>${escapeHtml(title)}</title>
${description ? `<meta name="description" content="${escapeHtml(description)}">` : ''}
${canonical ? `<link rel="canonical" href="${escapeHtml(canonical)}">` : ''}
${alternateLinks}
<meta name="theme-color" content="#0f172a">
<link rel="icon" type="image/png" href="${assetPrefix}/favicon.png">
<link rel="manifest" href="${sitePrefix}/manifest.json">
<link rel="stylesheet" href="${assetPrefix}/site.css">
<script src="${assetPrefix}/site.js"></script>
${ogMeta}
${schemas}
</head>`
}

/** 统一站点 Header（含移动端导航抽屉、主题切换、语言切换）。 */
export function renderHeader({
  lang,
  assetPrefix,
  homeHref,
  docsHref,
  pluginsHref,
  downloadHref,
  langHref,
  langLabel,
  current = '',
}) {
  const t = (zh, en) => text(lang, zh, en)
  const nav = (extraClass = '') => `
      <a class="nav-link${current === 'products' ? ' is-active' : ''}" href="${homeHref}#features">${t('产品', 'Product')}</a>
      <a class="nav-link${current === 'plugins' ? ' is-active' : ''}" href="${pluginsHref}">${t('插件', 'Plugins')}</a>
      <a class="nav-link${current === 'docs' ? ' is-active' : ''}" href="${docsHref}"${current === 'docs' ? ' aria-current="page"' : ''}>${t('文档', 'Docs')}</a>
      <a class="nav-link${current === 'download' ? ' is-active' : ''}" href="${downloadHref}"${current === 'download' ? ' aria-current="page"' : ''}>${t('下载', 'Download')}</a>
      <a class="nav-link" href="${GITHUB_URL}" rel="noopener">GitHub</a>`
  const mobileNav = `
    <nav class="container mobile-nav-inner" aria-label="${t('移动端导航', 'Mobile navigation')}">
      ${nav()}
      <a class="nav-link lang-link" href="${langHref}" hreflang="${lang === 'zh' ? 'en' : 'zh-Hans'}" lang="${lang === 'zh' ? 'en' : 'zh-CN'}">${langLabel}</a>
    </nav>`

  return `<a class="skip-link" href="#main">${t('跳转到主要内容', 'Skip to main content')}</a>
<header class="site-header">
  <div class="container header-inner">
    <a class="site-brand" href="${homeHref}" aria-label="Miyo ${t('首页', 'home')}">
      <img src="${assetPrefix}/logo.png" alt="" width="24" height="24">
      <span>Miyo</span>
    </a>
    <nav class="primary-nav" aria-label="${t('主导航', 'Primary navigation')}">
      ${nav()}
    </nav>
    <div class="header-actions">
      <button class="theme-toggle" type="button" data-theme-toggle aria-label="${t('切换主题', 'Switch theme')}" title="${t('切换主题', 'Switch theme')}">
        <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><path d="M12 3v18M12 3a9 9 0 0 0 0 18z" fill="currentColor"/></svg>
      </button>
      <a class="lang-switch" href="${langHref}" hreflang="${lang === 'zh' ? 'en' : 'zh-Hans'}" lang="${lang === 'zh' ? 'en' : 'zh-CN'}">${langLabel}</a>
      <button class="menu-toggle" type="button" data-menu-toggle aria-controls="mobile-nav" aria-expanded="false" aria-label="${t('打开导航菜单', 'Open navigation menu')}">
        <span class="menu-toggle-bars" aria-hidden="true"></span>
      </button>
    </div>
  </div>
  <div class="mobile-nav" id="mobile-nav" hidden>${mobileNav}</div>
</header>`
}

/** 统一站点 Footer。 */
export function renderFooter({ lang, docsHref, langHref, langLabel }) {
  const t = (zh, en) => text(lang, zh, en)
  return `<footer class="site-footer">
  <div class="container footer-inner">
    <div class="footer-brand">
      <p class="footer-name">Miyo</p>
      <p class="footer-intro">${t('本地优先的开发者调试工作台：API 调试、自动化测试、Mock、AI 与插件。', 'Local-first developer debugging workbench: API debugging, automated testing, Mock, AI and plugins.')}</p>
    </div>
    <nav class="footer-links" aria-label="${t('页脚导航', 'Footer navigation')}">
      <a href="${GITHUB_URL}" rel="noopener">GitHub</a>
      <a href="${RELEASES_URL}" rel="noopener">Releases</a>
      <a href="${docsHref}">${t('文档', 'Documentation')}</a>
      <a href="${LICENSE_URL}" rel="noopener">Apache-2.0 License</a>
      <a href="${langHref}" hreflang="${lang === 'zh' ? 'en' : 'zh-Hans'}" lang="${lang === 'zh' ? 'en' : 'zh-CN'}">${langLabel}</a>
    </nav>
  </div>
</footer>`
}

export function renderBreadcrumb(lang, items) {
  const separator = `<span aria-hidden="true">/</span>`
  const list = items
    .map((item) => {
      if (item.href) return `<a href="${item.href}">${escapeHtml(item.label)}</a>`
      return `<span aria-current="page">${escapeHtml(item.label)}</span>`
    })
    .join(separator)
  return `<nav class="breadcrumbs container" aria-label="${lang === 'zh' ? '面包屑导航' : 'Breadcrumb'}">${list}</nav>`
}
