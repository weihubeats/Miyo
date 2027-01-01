import { test, expect } from '@playwright/test'

const pages = [
  { path: '/', title: /Miyo/i },
  { path: '/download/', title: /Download Miyo/i },
  { path: '/plugins/en/', title: /Plugin Center/i },
  { path: '/docs/', title: /Documentation/i },
  { path: '/docs/en/user-guide/', title: /User Guide/i },
  { path: '/zh/', title: /Miyo/i },
]

test.describe('Miyo website accessibility and metadata', () => {
  test('SEO metadata and heading hierarchy', async ({ page }) => {
    for (const entry of pages) {
      await page.goto(entry.path)
      await expect(page).toHaveTitle(entry.title)
      await expect(page.locator('meta[name="description"]')).toHaveAttribute('content', /.+/)
      await expect(page.locator('link[rel="canonical"]')).toHaveAttribute(
        'href',
        /^https:\/\/weihubeats\.github\.io\/Miyo\//,
      )
      await expect(page.locator('meta[property="og:title"]')).toHaveAttribute('content', /.+/)
      await expect(page.locator('h1')).toHaveCount(1)
      const levels = await page.locator('h1, h2, h3, h4, h5, h6').evaluateAll((els) =>
        els
          .filter((el) => (el as HTMLElement).offsetParent !== null)
          .map((el) => Number(el.tagName.slice(1))),
      )
      let previous = 0
      for (const level of levels) {
        expect(level - previous).toBeLessThanOrEqual(1)
        previous = level
      }
    }
  })

  test('all images expose alternative text', async ({ page }) => {
    for (const entry of pages) {
      await page.goto(entry.path)
      const missing = await page.locator('img:not([alt])').count()
      expect(missing).toBe(0)
      const altCount = await page.locator('img[alt]').count()
      expect(altCount).toBeGreaterThan(0)
    }
  })

  test('keyboard focus is visible and starts at skip link', async ({ page }) => {
    await page.goto('/')
    await page.keyboard.press('Tab')
    const focused = await page.evaluate(() => {
      const el = document.activeElement as HTMLElement
      const style = getComputedStyle(el)
      return {
        tag: el.tagName,
        className: el.className,
        text: el.textContent?.trim() || '',
        outlineStyle: style.outlineStyle,
        outlineWidth: style.outlineWidth,
        boxShadow: style.boxShadow,
      }
    })
    expect(focused.className).toContain('skip-link')
    expect(focused.outlineStyle !== 'none' || focused.boxShadow !== 'none').toBe(true)
  })

  test('reduced motion preference disables animation', async ({ browser }) => {
    const context = await browser.newContext({ reducedMotion: 'reduce', viewport: { width: 1280, height: 900 } })
    const page = await context.newPage()
    await page.goto('/')
    const result = await page.evaluate(() => {
      const matches = window.matchMedia('(prefers-reduced-motion: reduce)').matches
      let hasRule = false
      for (const sheet of Array.from(document.styleSheets)) {
        try {
          for (const rule of Array.from(sheet.cssRules)) {
            if (rule.cssText.includes('prefers-reduced-motion')) hasRule = true
          }
        } catch {}
      }
      const duration = getComputedStyle(document.querySelector('.site-header') as Element).transitionDuration
      return { matches, hasRule, duration }
    })
    expect(result.matches).toBe(true)
    expect(result.hasRule).toBe(true)
    expect(['0.01ms', '1e-06s']).toContain(result.duration)
    await context.close()
  })

  test('representative light-theme text meets WCAG AA contrast', async ({ page }) => {
    const sample = async (path: string, selectors: string[]) => {
      await page.goto(path)
      return page.evaluate((sels) => {
        const parse = (value: string) => {
          const match = value.match(/rgba?\(([^)]+)\)/)
          if (!match) return null
          const parts = match[1].split(/[,\s/]+/).filter(Boolean).map(Number)
          return [parts[0], parts[1], parts[2], parts.length > 3 ? parts[3] : 1]
        }
        const luminance = ([r, g, b]: number[]) => {
          const channel = (v: number) => {
            const c = v / 255
            return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4)
          }
          return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
        }
        const background = (el: Element | null) => {
          while (el) {
            const value = parse(getComputedStyle(el).backgroundColor)
            if (value && (value[3] ?? 1) > 0.95) return value
            el = el.parentElement
          }
          return [255, 255, 255, 1]
        }
        return sels.map((sel) => {
          const el = document.querySelector(sel)
          if (!el) return { sel, ratio: 99, foreground: 'missing' }
          const fg = parse(getComputedStyle(el).color) || [0, 0, 0, 1]
          const bg = background(el)
          const a = luminance(fg)
          const b = luminance(bg)
          const ratio = (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05)
          return { sel, ratio: Number(ratio.toFixed(2)), foreground: getComputedStyle(el).color }
        })
      }, selectors)
    }
    const home = await sample('/', [
      '.primary-nav a',
      'main p',
      '.btn-primary',
      '.site-footer a',
      '.site-footer p',
    ])
    for (const item of home) expect(item.ratio, `${item.sel} on /`).toBeGreaterThanOrEqual(4.5)
    const docs = await sample('/docs/en/user-guide/', [
      '.doc-nav a',
      '.doc-content p',
      '.doc-content li',
      '.doc-content a',
    ])
    for (const item of docs) expect(item.ratio, `${item.sel} on docs`).toBeGreaterThanOrEqual(4.5)
  })

  test('performance budget for home page resources', async ({ page }) => {
    await page.goto('/', { waitUntil: 'networkidle' })
    const stats = await page.evaluate(() => {
      const resources = performance.getEntriesByType('resource') as PerformanceResourceTiming[]
      const total = resources.reduce((sum, r) => sum + (r.encodedBodySize || 0), 0)
      const images = resources
        .filter((r) => /\.(png|webp|jpe?g|gif|svg)(\?|$)/.test(r.name))
        .map((r) => ({ file: r.name.split('/').pop(), bytes: r.encodedBodySize || 0 }))
        .sort((a, b) => b.bytes - a.bytes)
      return { count: resources.length, total, images }
    })
    expect(stats.count).toBeLessThan(60)
    expect(stats.total).toBeLessThan(1_500_000)
    expect(stats.images[0]?.bytes || 0).toBeLessThan(600_000)
  })
})
