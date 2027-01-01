import { expect, test } from '@playwright/test'
import { getState, seedApp, setDialogPick } from './helpers'

test.describe('第五组：插件中心', () => {
  test('插件中心展示已安装插件与签名市场入口', async ({ page }) => {
    await seedApp(page, () => {})
    await page.goto('/plugins')
    await expect(page.getByText('Java 方法调试').first()).toBeVisible()
    await expect(page.getByText('插件中心').first()).toBeVisible()
    await page.getByRole('tab', { name: '市场' }).click()
    await expect(page.getByText('Kafka 调试').first()).toBeVisible()
    await expect(page.getByText('索引签名已验证').first()).toBeVisible()
    await expect(page.getByText('XXL-JOB 管理工作台').first()).toBeVisible()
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

  test('本地包检视 → High 权限确认 → 安装启用 → 动态路由 → 停用清理 → 卸载', async ({ page }) => {
    await seedApp(page, () => {})
    await page.goto('/plugins')
    await setDialogPick(page, '/tmp/com.miyo.kafka-high.miyo')
    await page.getByRole('button', { name: '从本地 .miyo 包安装' }).click()
    await expect(page.getByText('权限声明').first()).toBeVisible()
    await expect(page.getByText('已签名').first()).toBeVisible()
    await expect(page.getByText(/启动插件 Sidecar 进程（高危）/)).toBeVisible()
    const installBtn = page.getByRole('button', { name: '安装并启用' })
    await expect(installBtn).toBeDisabled()
    await page.getByRole('checkbox').first().check()
    await expect(installBtn).toBeEnabled()
    await installBtn.click()

    await expect
      .poll(async () => {
        const s = await getState(page)
        return s.plugins.find((p: any) => p.id === 'com.miyo.kafka')?.enabled
      })
      .toBe(true)

    // 插件导航与动态路由在启用后可访问
    await page.goto('/projects')
    await expect(page.getByText('Kafka 调试工作台').first()).toBeVisible()
    await page.goto('/p/com-miyo-kafka')
    await expect(page).toHaveURL(/\/p\/com-miyo-kafka/)

    // 停用后路由被拦截回插件中心，导航入口回收
    await page.goto('/plugins')
    await page.getByRole('switch').last().click()
    await expect
      .poll(async () => {
        const s = await getState(page)
        return s.plugins.find((p: any) => p.id === 'com.miyo.kafka')?.enabled
      })
      .toBe(false)
    await page.goto('/p/com-miyo-kafka')
    await expect(page).not.toHaveURL(/\/p\/com-miyo-kafka/)
    await expect(page.locator('iframe')).toHaveCount(0)

    // 重新启用后路由恢复；卸载后插件从列表移除
    await page.goto('/plugins')
    await page.getByRole('switch').last().click()
    await expect
      .poll(async () => {
        const s = await getState(page)
        return s.plugins.find((p: any) => p.id === 'com.miyo.kafka')?.enabled
      })
      .toBe(true)
    await page.goto('/p/com-miyo-kafka')
    await expect(page).toHaveURL(/\/p\/com-miyo-kafka/)

    await page.goto('/plugins')
    await page.getByTitle('卸载').last().click()
    await page.getByRole('dialog').getByRole('button', { name: '卸载' }).click()
    await expect
      .poll(async () => {
        const s = await getState(page)
        return s.plugins.some((p: any) => p.id === 'com.miyo.kafka')
      })
      .toBe(false)
    await page.goto('/p/com-miyo-kafka')
    await expect(page).not.toHaveURL(/\/p\/com-miyo-kafka/)
    await expect(page.locator('iframe')).toHaveCount(0)
  })

  test('未签名插件需要显式信任确认后才能安装', async ({ page }) => {
    await seedApp(page, () => {})
    await page.goto('/plugins')
    await setDialogPick(page, '/tmp/com.miyo.kafka-unsigned.miyo')
    await page.getByRole('button', { name: '从本地 .miyo 包安装' }).click()
    await expect(page.getByText('未签名').first()).toBeVisible()
    const installBtn = page.getByRole('button', { name: '安装并启用' })
    await expect(installBtn).toBeDisabled()
    await page.getByRole('checkbox').first().check()
    await expect(installBtn).toBeEnabled()
    await installBtn.click()
    await expect
      .poll(async () => {
        const s = await getState(page)
        return s.plugins.some((p: any) => p.id === 'com.miyo.kafka')
      })
      .toBe(true)
  })

  test('Sidecar 启动失败时给出错误提示并回滚激活状态', async ({ page }) => {
    await seedApp(page, () => {})
    await page.goto('/plugins')
    await setDialogPick(page, '/tmp/com.miyo.kafka-fail.miyo')
    await page.getByRole('button', { name: '从本地 .miyo 包安装' }).click()
    await page.getByRole('checkbox').first().check()
    await page.getByRole('button', { name: '安装并启用' }).click()
    await expect(page.getByText(/启用失败|异常/).first()).toBeVisible()
    await page.goto('/p/com-miyo-kafka')
    await expect(page).not.toHaveURL(/\/p\/com-miyo-kafka/)
    await expect(page.locator('iframe')).toHaveCount(0)
  })
})
