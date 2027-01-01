import { expect, test } from '@playwright/test'
import { seedApp } from './helpers'

test.describe('插件中心市场 UI', () => {
  test('市场卡片区分内置与独立插件，筛选与权限展开可用', async ({ page }, testInfo) => {
    await seedApp(page, () => {})
    await page.goto('/plugins')
    await page.getByRole('tab', { name: '市场' }).click()

    const brand = await page.locator('.miyo-topbar-brand').boundingBox()
    const switcher = await page.locator('.wb-switcher').boundingBox()
    expect(switcher!.x - (brand!.x + brand!.width), '工作台切换器紧贴页面标题').toBeLessThan(24)
    await expect(page.locator('.wb-trigger-label')).toHaveText('工作台')

    const cards = page.locator('.pmc')
    await expect(cards).toHaveCount(3)
    await expect(page.locator('.pmc-type', { hasText: '随应用内置' })).toHaveCount(1)
    await expect(page.locator('.pmc-type', { hasText: '独立插件' })).toHaveCount(2)

    const java = page.locator('.pmc', { hasText: 'Java 方法调试' })
    const kafka = page.locator('.pmc', { hasText: 'Kafka 调试' })
    const xxl = page.locator('.pmc', { hasText: 'XXL-JOB 管理工作台' })

    await expect(java).toContainText('随应用内置')
    await expect(kafka).toContainText('远程安装')
    await expect(xxl).toContainText('远程安装')
    await expect(xxl).toContainText('调度器')

    await page.locator('.pmf-chip', { hasText: '调度器' }).click()
    await expect(cards).toHaveCount(1)
    await expect(xxl).toBeVisible()
    await page.locator('.pmf-clear').click()
    await expect(cards).toHaveCount(3)

    const search = page.locator('.pmf-search input')
    await search.fill('com.miyo.xxl')
    await expect(cards).toHaveCount(1)
    await search.fill('no-such-plugin')
    await expect(page.getByText('没有匹配的插件')).toBeVisible()
    await page.getByRole('button', { name: '清除筛选条件' }).last().click()
    await expect(cards).toHaveCount(3)

    await java.getByRole('button', { name: '查看权限' }).click()
    await expect(java.locator('.pps-item')).toHaveCount(9)
    await expect(java).toContainText('java.method.invoke')
    await expect(java).toContainText('高风险')

    await java.getByRole('button', { name: '查看 Java 方法调试 详情' }).click()
    await expect(page.getByText('更新日志')).toBeVisible()
    await expect(page.getByText('Java 方法调试').last()).toBeVisible()
    await page.screenshot({
      path: testInfo.outputPath('plugin-market-detail.png'),
      fullPage: true,
    })
    await page.getByRole('button', { name: '查看已安装详情' }).click()
    await expect(page.getByText('概览', { exact: true })).toBeVisible()
  })

  test('工作台切换器空状态可跳转到插件市场页签', async ({ page }) => {
    await seedApp(page, (e) => {
      e.seed({ plugins: [] })
    })
    await page.goto('/plugins')
    await page.locator('.wb-trigger').first().click()
    await expect(page.getByText('浏览插件市场')).toBeVisible()
    await page.getByRole('button', { name: '浏览插件市场' }).click()
    await expect(page).toHaveURL(/\/plugins$/)
    await expect(page.getByRole('tab', { name: '市场' })).toHaveAttribute('aria-selected', 'true')
  })

  test('工作台切换菜单在窄窗口中保持在视口内并可用 Esc 关闭', async ({ page }) => {
    await seedApp(page, () => {})
    await page.setViewportSize({ width: 390, height: 844 })
    await page.goto('/plugins')
    await page.locator('.wb-trigger').first().click()
    const menu = page.locator('.wb-menu')
    await expect(menu).toBeVisible()
    const box = await menu.boundingBox()
    expect(box!.x).toBeGreaterThanOrEqual(0)
    expect(box!.x + box!.width).toBeLessThanOrEqual(390)
    expect(box!.y + box!.height).toBeLessThanOrEqual(844)
    await page.keyboard.press('Escape')
    await expect(menu).toBeHidden()
  })

  test('市场页面在深/浅主题与六档窗口尺寸下不横向溢出', async ({ page }, testInfo) => {
    await seedApp(page, () => {})
    const sizes = [
      { width: 1920, height: 1080 },
      { width: 1440, height: 900 },
      { width: 1366, height: 768 },
      { width: 1024, height: 768 },
      { width: 768, height: 1024 },
      { width: 390, height: 844 },
    ] as const

    for (const theme of ['dark', 'light'] as const) {
      await page.goto('/projects')
      await page.evaluate((t) => {
        localStorage.setItem(
          'miyo.theme.config',
          JSON.stringify({ version: 1, mode: 'manual', current: t, lastDark: 'dark', lastLight: 'light', style: 'studio', custom: null }),
        )
      }, theme)

      for (const { width, height } of sizes) {
        await page.setViewportSize({ width, height })
        await page.goto('/plugins')
        await page.getByRole('tab', { name: '市场' }).click()
        await expect(page.locator('.pmc')).toHaveCount(3)
        await expect(page.locator('html')).toHaveAttribute('data-theme', theme)
        const overflow = await page.evaluate(
          () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
        )
        expect(overflow, `plugins market ${theme} @${width}`).toBeLessThanOrEqual(1)

        if (width <= 960) {
          const main = await page.locator('.pmc-main').first().boundingBox()
          const side = await page.locator('.pmc-side').first().boundingBox()
          expect(side!.y, `actions below content @${width}`).toBeGreaterThanOrEqual(
            main!.y + main!.height - 1,
          )
        }
        if (width <= 640) {
          const button = page.locator('.pmc-actions button').first()
          if (await button.count()) {
            const box = await button.boundingBox()
            expect(box!.height, `tap target @${width}`).toBeGreaterThanOrEqual(34)
          }
        }
      }
      await page.setViewportSize({ width: 1440, height: 900 })
      await page.goto('/plugins')
      await page.getByRole('tab', { name: '市场' }).click()
      await page.screenshot({
        path: testInfo.outputPath(`plugin-market-${theme}-1440.png`),
        fullPage: true,
      })
      await page.setViewportSize({ width: 390, height: 844 })
      await page.goto('/plugins')
      await page.getByRole('tab', { name: '市场' }).click()
      await page.screenshot({
        path: testInfo.outputPath(`plugin-market-${theme}-390.png`),
        fullPage: true,
      })
    }
  })

  test('390 宽度下详情抽屉不横向溢出，Esc 关闭并恢复焦点', async ({ page }) => {
    await seedApp(page, () => {})
    await page.setViewportSize({ width: 390, height: 844 })
    await page.goto('/plugins')
    await page.getByRole('tab', { name: '市场' }).click()
    const detail = page.locator('.pmc-detail-link').first()
    await detail.focus()
    await detail.click()
    await expect(page.locator('.pmd')).toBeVisible()
    const drawer = await page.locator('.d-drawer').boundingBox()
    expect(drawer!.width).toBeLessThanOrEqual(390)
    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
    )
    expect(overflow).toBeLessThanOrEqual(1)
    await page.keyboard.press('Escape')
    await expect(page.locator('.pmd')).toBeHidden()
    expect(await detail.evaluate((el) => document.activeElement === el)).toBe(true)
  })
})
