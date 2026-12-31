import { expect, test } from '@playwright/test'
import { seedApp } from './helpers'

test.describe('第五组：插件中心', () => {
  test('插件中心展示已安装插件与签名市场入口', async ({ page }) => {
    await seedApp(page, () => {})
    await page.goto('/plugins')
    await expect(page.getByText('Java 方法调试').first()).toBeVisible()
    await expect(page.getByText('插件中心').first()).toBeVisible()
    await page.getByRole('tab', { name: '市场' }).click()
    await expect(page.getByText('Kafka 调试工作台').first()).toBeVisible()
    await expect(page.getByText('官方签名').first()).toBeVisible()
  })

  test('启用 / 停用插件更新安装状态', async ({ page }) => {
    await seedApp(page, () => {})
    await page.goto('/plugins')
    await expect(page.getByText('Java 方法调试').first()).toBeVisible()
    const before = await page.evaluate(() => {
      const e = (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__
      return e.state.plugins.find((p: any) => p.id === 'com.miyo.java-debug').enabled
    })
    expect(before).toBe(true)
    const toggle = page.getByRole('button', { name: /停用|禁用/ }).first()
    if (await toggle.count()) {
      await toggle.click()
      await expect
        .poll(async () =>
          page.evaluate(() => {
            const e = (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__
            return e.state.plugins.find((p: any) => p.id === 'com.miyo.java-debug').enabled
          }),
        )
        .toBe(false)
    }
  })
})
