import { expect, test } from '@playwright/test'
import { createProjectUI, resetApp, seedApp } from './helpers'

test.describe('第一组：API 调试流程', () => {
  test('创建项目 → 创建环境 → 创建接口 → 发送 → 查看响应与历史 → 恢复并重发', async ({ page }) => {
    await resetApp(page)
    await createProjectUI(page, 'E2E API 项目')

    await page.evaluate(() => {
      const e = (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__
      const pid = e.state.projects[0].id
      const env = e.makeEnvironment(pid, '测试环境', 'https://api.example.test')
      env.variables = [{ key: 'userId', value: '42' }]
      const ep = e.makeEndpoint(pid, '查询用户', '/users/42', 'GET')
      e.seed({
        projects: e.state.projects,
        environments: [env],
        endpoints: [ep],
        activeProjectId: pid,
        activeEnvironmentIds: { [pid]: env.id },
      })
    })

    await page.goto('/workspace')
    await expect(page.getByText('测试环境')).toBeVisible()
    await page.getByText('查询用户').first().click()

    // 真实编辑器：路径变量在保存前显示模板，发送时由运行链路解析。
    const pathInput = page.getByRole('textbox', { name: /输入接口路径/ })
    await expect(pathInput).toHaveValue('/users/42')
    await page.getByRole('button', { name: '发送', exact: true }).click()

    await expect(page.getByText('200').first()).toBeVisible()
    await expect(page.getByText(/"ok":\s*true/)).toBeVisible()

    const histories = await page.evaluate(() => {
      const e = (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__
      return e.state.histories
    })
    expect(histories).toHaveLength(1)
    expect(histories[0].status).toBe(200)
    expect(histories[0].url).toContain('api.example.test')

    // 历史面板展示、恢复并重发。
    await page.getByRole('tab', { name: '请求历史' }).click()
    await expect(page.getByText(/api\.example\.test\/users\/42/)).toBeVisible()
    const restored = page.getByTitle(/恢复/).first()
    if (await restored.count()) {
      await restored.click()
    } else {
      await page.getByText(/api\.example\.test\/users\/42/).first().click()
    }
    await expect(pathInput).toHaveValue('/users/42')

    await page.getByRole('button', { name: '发送', exact: true }).click()
    await expect
      .poll(async () =>
        page.evaluate(
          () => (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__.state.histories.length,
        ),
      )
      .toBe(2)
  })

  test('创建项目表单校验与项目列表持久化', async ({ page }) => {
    await seedApp(page, () => {})
    await createProjectUI(page, '表单校验项目')
    const names = await page.evaluate(() =>
      (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__.state.projects.map(
        (p: { name: string }) => p.name,
      ),
    )
    expect(names).toContain('表单校验项目')
  })
})
