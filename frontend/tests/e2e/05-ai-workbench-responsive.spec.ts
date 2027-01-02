import { expect, test, type Page } from '@playwright/test'
import { seedApp } from './helpers'

const VIEWPORTS = [
  { width: 1920, height: 1080 },
  { width: 1440, height: 900 },
  { width: 1366, height: 768 },
  { width: 1024, height: 768 },
  { width: 768, height: 900 },
  { width: 390, height: 844 },
]
const THEMES = ['dark', 'light'] as const
const SHOT_DIR = 'test-artifacts/ai-workbench'

async function seedWorkbench(page: Page): Promise<void> {
  await seedApp(page, (e) => {
    const project = e.makeProject('项目A', 'pa')
    const endpoints = [
      e.makeEndpoint('pa', '创建订单', '/orders', 'POST'),
      e.makeEndpoint('pa', '查询订单', '/orders/{id}', 'GET'),
    ]
    const scenario = {
      id: 'sc-1',
      project_id: 'pa',
      name: '订单支付链路',
      description: '',
      steps: [{ name: '创建订单', endpoint_id: endpoints[0].id }],
      setup: [],
      teardown: [],
      created_at: new Date().toISOString(),
      updated_at: new Date().toISOString(),
    }
    e.seed({ projects: [project], endpoints, scenarios: [scenario], activeProjectId: 'pa' })
  })
}

for (const theme of THEMES) {
  for (const vp of VIEWPORTS) {
    test(`${theme} ${vp.width}px 无横向溢出并正确分栏`, async ({ page }) => {
      await page.setViewportSize(vp)
      await page.addInitScript((t) => localStorage.setItem('miyo.theme.mode', t), theme)
      await seedWorkbench(page)
      await page.goto('/ai-test')
      await expect(page.getByText('项目A').first()).toBeVisible()
      await expect(page.locator('html')).toHaveAttribute('data-theme', theme)

      const textarea = page.getByPlaceholder(/描述你的测试需求/)
      await textarea.fill('生成场景草稿')
      await page.getByRole('button', { name: '发送' }).click()
      await expect(page.getByText(/场景草稿/).first()).toBeVisible()

      const metrics = await page.evaluate(() => ({
        scrollWidth: document.documentElement.scrollWidth,
        innerWidth: window.innerWidth,
        scrollHeight: document.documentElement.scrollHeight,
        innerHeight: window.innerHeight,
      }))
      expect(metrics.scrollWidth).toBeLessThanOrEqual(metrics.innerWidth + 1)

      if (vp.width >= 1440) {
        await expect(page.locator('.ctx-panel, .context-panel').first()).toBeVisible()
        await expect(page.locator('.artifact-panel').first()).toBeVisible()
      } else if (vp.width >= 1024) {
        await expect(page.locator('.artifact-panel').first()).toBeVisible()
      } else {
        await expect(page.locator('.compact-main')).toBeVisible()
        await expect(page.locator('.drawer-panel')).toHaveCount(0)
      }

      await page.screenshot({
        path: `${SHOT_DIR}/${theme}-${vp.width}.png`,
        fullPage: false,
      })
    })
  }
}

test('1440px 面板拖拽、收起与运行坞折叠调高', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.addInitScript(() => localStorage.setItem('miyo.theme.mode', 'dark'))
  await seedWorkbench(page)
  await page.goto('/ai-test')
  await expect(page.getByText('项目A').first()).toBeVisible()

  const firstPane = page.locator('.sp-first').first()
  const before = await firstPane.evaluate((el) => el.getBoundingClientRect().width)
  const divider = page.locator('.sp-divider').first()
  const box = await divider.boundingBox()
  expect(box).not.toBeNull()
  await page.mouse.move(box!.x + box!.width / 2, box!.y + 40)
  await page.mouse.down()
  await page.mouse.move(box!.x + box!.width / 2 + 60, box!.y + 40)
  await page.mouse.up()
  const after = await firstPane.evaluate((el) => el.getBoundingClientRect().width)
  expect(after).toBeGreaterThan(before + 20)
  const stored = await page.evaluate(() => localStorage.getItem('miyo.ai.left-width'))
  expect(Number(stored)).toBeGreaterThan(200)

  const midBefore = await page.locator('.chat-panel').evaluate((el) => el.getBoundingClientRect().width)
  await page.getByRole('button', { name: '切换项目上下文面板' }).click()
  await expect(page.locator('.pane-left')).toHaveCount(0)
  const expandedMid = await page.locator('.chat-panel').evaluate((el) => el.getBoundingClientRect().width)
  expect(expandedMid).toBeGreaterThan(midBefore + 100)
  await page.getByRole('button', { name: '切换项目上下文面板' }).click()
  await expect(page.locator('.pane-left')).toBeVisible()

  await page.getByRole('button', { name: '切换 AI 产物面板' }).click()
  await expect(page.locator('.artifact-panel')).toHaveCount(0)
  await page.getByRole('button', { name: '切换 AI 产物面板' }).click()
  await expect(page.locator('.artifact-panel')).toBeVisible()

  await page.getByText('订单支付链路').last().click()
  const dock = page.locator('.run-dock')
  await expect(dock).toBeVisible()
  const dockBox = await dock.boundingBox()
  expect(dockBox).not.toBeNull()
  await page.getByRole('button', { name: /展开运行坞|收起运行坞/ }).click()
  await expect(dock).toHaveClass(/is-collapsed/)
  await page.getByRole('button', { name: /展开运行坞|收起运行坞/ }).click()
  await expect(dock).not.toHaveClass(/is-collapsed/)
})
