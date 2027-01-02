import { test, expect } from '@playwright/test'

async function expectNoOverflow(page) {
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
  )
  expect(overflow).toBeLessThanOrEqual(1)
}

test.describe('Miyo website responsive layout', () => {
  for (const width of [1440, 1280, 1024, 768, 390]) {
    test(`no horizontal overflow at ${width}px`, async ({ page }) => {
      await page.setViewportSize({ width, height: 900 })
      for (const route of ['/', '/download/', '/zh/download/', '/plugins/en/', '/docs/', '/docs/en/user-guide/']) {
        await page.goto(route)
        await expectNoOverflow(page)
      }
    })
  }

  test('mobile navigation drawer opens and closes from keyboard', async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 })
    await page.goto('/')
    await expect(page.locator('.primary-nav')).toBeHidden()
    const toggle = page.locator('[data-menu-toggle]')
    await expect(toggle).toBeVisible()
    await toggle.click()
    await expect(page.locator('#mobile-nav')).toBeVisible()
    await expect(toggle).toHaveAttribute('aria-expanded', 'true')
    await page.keyboard.press('Escape')
    await expect(page.locator('#mobile-nav')).toBeHidden()
    await expect(toggle).toHaveAttribute('aria-expanded', 'false')
  })

  test('documentation navigation and article toc collapse on mobile', async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 })
    await page.goto('/docs/en/user-guide/')
    const navOpen = await page.locator('.doc-nav-wrap').evaluate((el) => (el as HTMLDetailsElement).open)
    const tocOpen = await page.locator('.doc-toc-wrap').evaluate((el) => (el as HTMLDetailsElement).open)
    expect(navOpen).toBe(false)
    expect(tocOpen).toBe(false)
    await page.locator('.doc-nav-wrap > summary').click()
    await expect(page.locator('.doc-nav-wrap')).toHaveAttribute('open', '')
  })

  test('documentation navigation is expanded on desktop', async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 })
    await page.goto('/docs/en/user-guide/')
    const navOpen = await page.locator('.doc-nav-wrap').evaluate((el) => (el as HTMLDetailsElement).open)
    expect(navOpen).toBe(true)
  })
})
