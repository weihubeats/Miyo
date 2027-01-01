import { expect, test } from '@playwright/test'
import { seedApp } from './helpers'

test.describe('第七组：主题与尺寸', () => {
  const widths = [1366, 1440, 1920, 800] as const

  test('关键页面在深/浅主题与多宽度下不发生横向溢出', async ({ page }) => {
    await seedApp(page, (e) => {
      const p = e.makeProject('响应式项目', 'pr')
      const env = e.makeEnvironment('pr', '测试环境', 'https://api.example.test')
      const ep = e.makeEndpoint('pr', '查询用户', '/users', 'GET')
      e.seed({
        projects: [p],
        environments: [env],
        endpoints: [ep],
        activeProjectId: 'pr',
        activeEnvironmentIds: { pr: env.id },
      })
    })

    for (const theme of ['dark', 'light'] as const) {
      await page.goto('/projects')
      await page.evaluate((t) => {
        localStorage.setItem(
          'miyo.theme.config',
          JSON.stringify({ version: 1, mode: 'manual', current: t, lastDark: 'dark', lastLight: 'light', style: 'studio', custom: null }),
        )
      }, theme)
      await page.reload()

      for (const width of widths) {
        await page.setViewportSize({ width, height: 900 })
        await page.goto('/projects')
        await expect(page.locator('body')).toContainText('响应式项目')
        await expect(page.locator('html')).toHaveAttribute('data-theme', theme)
        const overflow = await page.evaluate(
          () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
        )
        expect(overflow, `projects ${theme} @${width}`).toBeLessThanOrEqual(1)
      }

      await page.setViewportSize({ width: 1440, height: 900 })
      await page.goto('/workspace')
      await page.getByText('查询用户').first().click()
      await expect(page.getByRole('button', { name: '发送', exact: true })).toBeVisible()
      const overflow = await page.evaluate(
        () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
      )
      expect(overflow, `workspace ${theme}`).toBeLessThanOrEqual(1)
    }
  })

  test('集成测试 / AI 测试 / 插件中心在深色浅色与窄窗口下不横向溢出', async ({ page }) => {
    await seedApp(page, (e) => {
      const p = e.makeProject('多页面项目', 'pm')
      const env = e.makeEnvironment('pm', '测试环境', 'https://api.example.test')
      const ep = e.makeEndpoint('pm', '查询用户', '/users', 'GET')
      const sc = {
        id: 'sc-m',
        project_id: 'pm',
        name: '响应式场景',
        description: '',
        category: '',
        folder_id: null,
        sort_order: 0,
        steps: [{ endpoint_id: ep.id, enabled: true, extract: [], assertions: [] }],
        created_at: new Date().toISOString(),
        updated_at: new Date().toISOString(),
      }
      e.seed({
        projects: [p],
        environments: [env],
        endpoints: [ep],
        scenarios: [sc],
        activeProjectId: 'pm',
        activeEnvironmentIds: { pm: env.id },
      })
    })

    const routes = ['/integration', '/ai-test', '/plugins', '/realtime'] as const
    for (const theme of ['dark', 'light'] as const) {
      await page.goto('/projects')
      await page.evaluate((t) => {
        localStorage.setItem(
          'miyo.theme.config',
          JSON.stringify({ version: 1, mode: 'manual', current: t, lastDark: 'dark', lastLight: 'light', style: 'studio', custom: null }),
        )
      }, theme)
      for (const width of [1440, 1024, 800] as const) {
        await page.setViewportSize({ width, height: 900 })
        for (const route of routes) {
          await page.goto(route)
          await expect(page.locator('html')).toHaveAttribute('data-theme', theme)
          const overflow = await page.evaluate(
            () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
          )
          expect(overflow, `${route} ${theme} @${width}`).toBeLessThanOrEqual(1)
        }
      }
    }
  })
})
