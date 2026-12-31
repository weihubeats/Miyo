import { expect, test } from '@playwright/test'
import { seedApp } from './helpers'

test.describe('第二组：集成测试流程', () => {
  test('运行两步场景，展示分步响应、变量链路、保存历史并可重开', async ({ page }) => {
    await seedApp(page, (e) => {
      const p = e.makeProject('集成项目', 'p1')
      const env = e.makeEnvironment('p1', '测试环境', 'https://api.example.test')
      const ep1 = e.makeEndpoint('p1', '创建订单', '/orders', 'POST')
      const ep2 = e.makeEndpoint('p1', '查询订单', '/orders/{{orderId}}', 'GET')
      const sc = {
        id: 'sc1',
        project_id: 'p1',
        name: '下单链路',
        description: '',
        category: '',
        folder_id: null,
        sort_order: 0,
        steps: [
          {
            endpoint_id: ep1.id,
            enabled: true,
            extract: [{ name: 'orderId', from: 'body', path: '$.id' }],
            assertions: [{ type: 'status', op: 'eq', expected: 200 }],
          },
          {
            endpoint_id: ep2.id,
            enabled: true,
            extract: [],
            assertions: [{ type: 'status', op: 'eq', expected: 200 }],
          },
        ],
        created_at: new Date().toISOString(),
        updated_at: new Date().toISOString(),
      }
      e.seed({
        projects: [p],
        environments: [env],
        endpoints: [ep1, ep2],
        scenarios: [sc],
        activeProjectId: 'p1',
        activeEnvironmentIds: { p1: env.id },
      })
    })

    await page.goto('/workspace')
    await page.getByRole('button', { name: '集成测试' }).first().click()
    await page.getByText('下单链路').first().click()
    await expect(page.getByRole('button', { name: '运行', exact: true })).toBeVisible()
    await page.getByRole('button', { name: '运行', exact: true }).click()
    await page.waitForTimeout(400)
    const still = page.getByRole('button', { name: '仍然运行' })
    if (await still.count()) await still.click()
    await page.waitForTimeout(400)
    const dialog = page.getByRole('dialog')
    if (await dialog.count()) {
      await dialog.getByRole('button', { name: '运行', exact: true }).click()
    }

    // 结果区应进入执行结果并展示每一步。
    await expect(page.getByText(/执行结果/).first()).toBeVisible()
    await expect(page.getByText('创建订单').first()).toBeVisible()
    await expect(page.getByText('查询订单').first()).toBeVisible()
    await expect
      .poll(async () =>
        page.evaluate(
          () => (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__.state.scenarioRuns.length,
        ),
      )
      .toBe(1)

    const run = await page.evaluate(
      () => (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__.state.scenarioRuns[0],
    )
    expect(run.results).toHaveLength(2)
    expect(run.results[0].extracted.orderId).toContain('orderId')
    expect(run.variables.orderId).toContain('orderId')

    // 重新打开执行历史，确认运行已落库。
    await page.getByText('场景库').first().click()
    await page.getByText('执行历史').first().click()
    await expect(page.getByText('下单链路').first()).toBeVisible()
  })

  test('失败场景保留失败步骤与失败分类', async ({ page }) => {
    await seedApp(page, (e) => {
      const p = e.makeProject('失败场景项目', 'p2')
      const env = e.makeEnvironment('p2', '测试环境', 'https://api.example.test')
      const ep1 = e.makeEndpoint('p2', '库存锁定', '/stock', 'POST')
      const ep2 = e.makeEndpoint('p2', '支付扣款', '/pay', 'POST')
      const sc = {
        id: 'sc2',
        project_id: 'p2',
        name: '支付失败链路',
        description: '',
        category: '',
        folder_id: null,
        sort_order: 0,
        __failStep: 1,
        steps: [
          { endpoint_id: ep1.id, enabled: true, extract: [], assertions: [] },
          { endpoint_id: ep2.id, enabled: true, extract: [], assertions: [] },
        ],
        created_at: new Date().toISOString(),
        updated_at: new Date().toISOString(),
      }
      e.seed({ projects: [p], environments: [env], endpoints: [ep1, ep2], scenarios: [sc], activeProjectId: 'p2', activeEnvironmentIds: { p2: env.id } })
    })

    await page.goto('/workspace')
    await page.getByRole('button', { name: '集成测试' }).first().click()
    await page.getByText('支付失败链路').first().click()
    await page.getByRole('button', { name: '运行', exact: true }).click()
    await page.waitForTimeout(400)
    const still = page.getByRole('button', { name: '仍然运行' })
    if (await still.count()) await still.click()
    await page.waitForTimeout(400)
    const dialog = page.getByRole('dialog')
    if (await dialog.count()) {
      await dialog.getByRole('button', { name: '运行', exact: true }).click()
    }
    await expect
      .poll(async () =>
        page.evaluate(
          () => (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__.state.scenarioRuns[0]?.status,
        ),
      )
      .toBe('failed')
    const run = await page.evaluate(
      () => (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__.state.scenarioRuns[0],
    )
    expect(run.failed_step_index).toBe(1)
    expect(run.failed_step_name).toBe('支付扣款')
    expect(run.fail_count).toBe(1)
  })
})
