import { test, expect } from '@playwright/test'
import { mkdirSync } from 'node:fs'
import path from 'node:path'

test.describe('Miyo website', () => {
  test('home renders and navigates to plugin center and Chinese home', async ({ page }) => {
    await page.goto('/')
    await expect(page.locator('h1')).toBeVisible()
    await expect(page.locator('header.site-header')).toBeVisible()
    await expect(page.locator('.hero-home h1')).toContainText('Developer debugging workbench')
    await expect(page.locator('#download a.btn-primary')).toHaveAttribute('href', /releases\/latest/)

    await page.locator('.primary-nav a', { hasText: 'Plugins' }).click()
    await expect(page).toHaveURL(/\/plugins\/en\/$/)
    await expect(page.locator('h1')).toContainText('Plugin Center')

    await page.goto('/')
    await page.locator('.lang-switch').click()
    await expect(page).toHaveURL(/\/zh\/$/)
    await expect(page.locator('html')).toHaveAttribute('lang', 'zh-CN')
    await expect(page.locator('.hero-home h1')).toContainText('开发者综合调试工作台')
  })

  test('download page, platform cards and language switch', async ({ page }) => {
    await page.goto('/')
    await page.locator('.primary-nav a', { hasText: 'Download' }).click()
    await expect(page).toHaveURL(/\/download\/$/)
    await expect(page.locator('h1')).toContainText('Download Miyo')
    await expect(page.locator('.plugin-center-version')).toContainText('0.0.90')
    const cards = page.locator('.dl-card')
    await expect(cards).toHaveCount(3)
    await expect(page.locator('.download-cta a.btn-primary')).toHaveAttribute('href', /releases\/latest/)

    await page.locator('.lang-switch').click()
    await expect(page).toHaveURL(/\/zh\/download\/$/)
    await expect(page.locator('h1')).toContainText('下载 Miyo')
    await expect(page.locator('.primary-nav a', { hasText: '下载' })).toHaveAttribute('aria-current', 'page')
  })

  test('plugin center search, filter and detail', async ({ page }) => {
    await page.goto('/plugins/en/')
    await expect(page.locator('h1')).toContainText('Plugin Center')

    const cards = page.locator('[data-plugin-card]')
    await expect(cards).toHaveCount(3)

    await page.locator('[data-plugin-search]').fill('kafka')
    await expect(cards.filter({ hasText: 'Kafka debugging' })).toBeVisible()
    await expect(cards.filter({ hasText: 'Java debugging' })).toBeHidden()
    await expect(cards.filter({ hasText: 'XXL-JOB management' })).toBeHidden()

    await page.locator('[data-plugin-search]').fill('')
    await page.locator('[data-plugin-filter="builtin"]').click()
    await expect(cards.filter({ hasText: 'Java debugging' })).toBeVisible()
    await expect(cards.filter({ hasText: 'Kafka debugging' })).toBeHidden()

    await cards.filter({ hasText: 'Java debugging' }).locator('a.btn').click()
    await expect(page).toHaveURL(/\/plugins\/en\/java-debug\/$/)
    await expect(page.locator('h1')).toContainText('Java debugging')
    await expect(page.locator('#install')).toBeVisible()
    await expect(page.locator('#security')).toBeVisible()
    await expect(page.locator('#release a')).toHaveAttribute('href', /github\.com.*releases/)
  })

  test('documentation home, categories and search', async ({ page }) => {
    await page.goto('/docs/')
    await expect(page.locator('h1')).toContainText('Documentation')
    await expect(page.locator('.doc-category-section')).toHaveCount(10)
    await expect(page.locator('a.quick-link').first()).toBeVisible()

    await page.locator('[data-doc-search]').fill('kafka')
    const results = page.locator('[data-doc-results] a.doc-search-result')
    await expect(results.first()).toBeVisible()
    await expect(results.first()).toContainText(/Kafka/i)
    await expect(results.first()).toContainText(/EN|中文/)

    await results.first().click()
    await expect(page).toHaveURL(/\/docs\//)
    await expect(page.locator('h1')).toBeVisible()
  })

  test('documentation article navigation, toc and language switch', async ({ page }) => {
    await page.goto('/docs/en/user-guide/')
    await expect(page.locator('h1')).toContainText('User Guide')
    await expect(page.locator('.doc-nav-wrap')).toBeVisible()
    await expect(page.locator('.doc-toc-wrap')).toBeVisible()
    await expect(page.locator('.doc-pager')).toBeVisible()
    const tocOpen = await page.locator('.doc-toc-wrap').evaluate((el) => (el as HTMLDetailsElement).open)
    expect(tocOpen).toBe(true)

    await page.locator('.lang-switch').click()
    await expect(page).toHaveURL(/\/docs\/user-guide\/$/)
    await expect(page.locator('html')).toHaveAttribute('lang', 'zh-CN')
  })

  test('image lightbox opens with keyboard, closes on Escape and restores focus', async ({ page }) => {
    await page.goto('/docs/en/plugins/')
    const img = page.locator('.doc-content img').first()
    await expect(img).toBeVisible()
    await img.click()
    await expect(page.locator('.lightbox.open')).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(page.locator('.lightbox.open')).toHaveCount(0)
    const activeIsImage = await img.evaluate((el) => document.activeElement === el)
    expect(activeIsImage).toBe(true)
  })

  test('theme toggle and alternative text pass', async ({ page }) => {
    await page.goto('/')
    const before = await page.locator('html').getAttribute('data-theme')
    await page.locator('[data-theme-toggle]').first().click()
    const after = await page.locator('html').getAttribute('data-theme')
    expect(after).not.toBe(before)
    expect(['light', 'dark']).toContain(after)
    await expect(page.locator('img:not([alt])')).toHaveCount(0)
  })

  test('404 page renders with navigation', async ({ page }) => {
    await page.goto('/404.html')
    await expect(page.locator('h1')).toContainText('Page not found')
    await expect(page.locator('a.btn-primary')).toHaveAttribute('href', './')
  })

  test('capture key page screenshots', async ({ page }) => {
    const dir = path.resolve('test-results/website-screenshots')
    mkdirSync(dir, { recursive: true })
    await page.goto('/')
    await page.screenshot({ path: path.join(dir, 'home-desktop.png'), fullPage: true })
    await page.goto('/plugins/en/')
    await page.screenshot({ path: path.join(dir, 'plugin-center.png'), fullPage: true })
    await page.goto('/docs/')
    await page.screenshot({ path: path.join(dir, 'docs-home.png'), fullPage: true })
    await page.goto('/docs/en/user-guide/')
    await page.screenshot({ path: path.join(dir, 'docs-article.png'), fullPage: true })
    await page.setViewportSize({ width: 390, height: 844 })
    await page.goto('/')
    await page.screenshot({ path: path.join(dir, 'home-mobile.png'), fullPage: true })
  })
})
