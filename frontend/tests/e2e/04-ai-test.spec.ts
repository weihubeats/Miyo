import { expect, test } from '@playwright/test'
import { seedApp } from './helpers'

test.describe('第四组：AI 自动化测试', () => {
  async function seedTwoProjects(page: Parameters<typeof seedApp>[0]) {
    await seedApp(page, (e) => {
      e.seed({
        projects: [e.makeProject('项目A', 'pa'), e.makeProject('项目B', 'pb')],
        activeProjectId: 'pa',
      })
    })
  }

  test('流式输出、项目上下文切换与会话隔离', async ({ page }) => {
    await seedTwoProjects(page)
    await page.goto('/ai-test')
    await expect(page.getByText('项目A').first()).toBeVisible()

    const textarea = page.getByPlaceholder(/描述你的测试需求/)
    await textarea.fill('分析订单接口')
    await page.getByRole('button', { name: '发送' }).click()
    await expect(page.getByText(/收到：分析订单接口/).first()).toBeVisible()

    // 项目切换后展示项目 B 的独立上下文，不出现项目 A 的会话。
    await page.getByRole('button', { name: '项目A' }).first().click()
    await page.getByText('项目B', { exact: true }).last().click()
    await expect(page.getByRole('button', { name: '项目B' }).first()).toBeVisible()
    const sessionsForB = await page.evaluate(() => {
      const e = (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__
      return e.state.aiSessions.filter((s: any) => s.project_id === 'pb').length
    })
    expect(sessionsForB).toBe(0)
    await expect(page.getByText(/收到：分析订单接口/)).toHaveCount(0)
  })

  test('工具调用卡片与副作用审批流程', async ({ page }) => {
    await seedTwoProjects(page)
    await page.goto('/ai-test')
    const textarea = page.getByPlaceholder(/描述你的测试需求/)
    await textarea.fill('请审批创建场景')
    await page.getByRole('button', { name: '发送' }).click()

    await expect(page.getByText('create_scenario').first()).toBeVisible()
    await expect(page.getByText('订单支付链路').first()).toBeVisible()
    await expect(page.getByRole('button', { name: '批准执行' })).toBeVisible()

    await page.getByRole('button', { name: '批准执行' }).click()
    await expect(page.getByRole('button', { name: '批准执行' })).toHaveCount(0)
    await expect
      .poll(async () =>
        page.evaluate(() => {
          const e = (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__
          return e.calls.filter((c: string) => c === 'ai_chat_approve').length
        }),
      )
      .toBe(1)
  })

  test('停止生成触发取消命令', async ({ page }) => {
    await seedTwoProjects(page)
    await page.goto('/ai-test')
    const textarea = page.getByPlaceholder(/描述你的测试需求/)
    await textarea.fill('请审批创建场景')
    await page.getByRole('button', { name: '发送' }).click()
    await expect(page.getByRole('button', { name: '停止' })).toBeVisible()
    await page.getByRole('button', { name: '停止' }).click()
    await expect
      .poll(async () =>
        page.evaluate(() => {
          const e = (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__
          return e.calls.filter((c: string) => c === 'ai_chat_cancel').length
        }),
      )
      .toBe(1)
  })
})
