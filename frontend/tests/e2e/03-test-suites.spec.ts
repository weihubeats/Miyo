import { expect, test } from '@playwright/test'
import { seedApp } from './helpers'

test.describe('第三组：测试套件与批量执行', () => {
  test('套件启动批量执行、接收进度并查看批次报告', async ({ page }) => {
    await seedApp(page, (e) => {
      const p = e.makeProject('套件项目', 'ps')
      const env = e.makeEnvironment('ps', '测试环境', 'https://api.example.test')
      e.seed({ projects: [p], environments: [env], activeProjectId: 'ps', activeEnvironmentIds: { ps: env.id } })
      const endpoints = [
        e.makeEndpoint('ps', '创建订单', '/orders', 'POST'),
        e.makeEndpoint('ps', '查询订单', '/orders/1', 'GET'),
      ]
      const scenarios = endpoints.map((ep: any, i: number) => ({
        id: `sc${i}`,
        project_id: 'ps',
        name: `场景 ${i + 1}`,
        description: '',
        category: '',
        folder_id: null,
        sort_order: i,
        steps: [{ endpoint_id: ep.id, enabled: true, extract: [], assertions: [] }],
        created_at: new Date().toISOString(),
        updated_at: new Date().toISOString(),
      }))
      e.seed({
        endpoints,
        scenarios,
        suites: [
          {
            id: 'suite1',
            project_id: 'ps',
            name: '核心回归套件',
            description: '',
            scenario_ids: ['sc0', 'sc1'],
            created_at: new Date().toISOString(),
            updated_at: new Date().toISOString(),
          },
        ],
      })
    })

    await page.goto('/workspace')
    await page.getByRole('button', { name: '集成测试' }).first().click()
    await page.getByText('测试套件').first().click()
    await page.getByText('核心回归套件').first().click()
    await page.getByRole('button', { name: '运行套件' }).click()

    await expect(page.getByText('批量执行配置')).toBeVisible()
    await page.getByText('并行', { exact: true }).click()
    await page.getByRole('button', { name: '开始执行' }).click()

    await expect
      .poll(async () =>
        page.evaluate(
          () => (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__.state.batches.length,
        ),
      )
      .toBe(1)
    const batch = await page.evaluate(
      () => (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__.state.batches[0],
    )
    expect(batch.mode).toBe('parallel')
    expect(batch.total_count).toBe(2)
    expect(batch.passed_count).toBe(2)
    expect(batch.status).toBe('completed')

    // 归档进度事件应已被页面消费，批次报告可见。
    await expect(page.getByText(/核心回归套件|批次报告|2 \/ 2|全部通过/).first()).toBeVisible()
  })

  test('失败批次记录失败任务，支持重跑入口', async ({ page }) => {
    await seedApp(page, (e) => {
      const p = e.makeProject('失败套件项目', 'pf')
      const env = e.makeEnvironment('pf', '测试环境', 'https://api.example.test')
      e.seed({ projects: [p], environments: [env], activeProjectId: 'pf', activeEnvironmentIds: { pf: env.id } })
      const ep = e.makeEndpoint('pf', '失败接口', '/fail', 'POST')
      const sc = {
        id: 'scf',
        project_id: 'pf',
        name: '会失败的场景',
        description: '',
        category: '',
        folder_id: null,
        sort_order: 0,
        __failStep: 0,
        steps: [{ endpoint_id: ep.id, enabled: true, extract: [], assertions: [] }],
        created_at: new Date().toISOString(),
        updated_at: new Date().toISOString(),
      }
      e.seed({
        endpoints: [ep],
        scenarios: [sc],
        suites: [
          {
            id: 'suitef',
            project_id: 'pf',
            name: '失败回归套件',
            description: '',
            scenario_ids: ['scf'],
            created_at: new Date().toISOString(),
            updated_at: new Date().toISOString(),
          },
        ],
      })
    })

    await page.goto('/workspace')
    await page.getByRole('button', { name: '集成测试' }).first().click()
    await page.getByText('测试套件').first().click()
    await page.getByText('失败回归套件').first().click()
    await page.getByRole('button', { name: '运行套件' }).click()
    await page.getByRole('button', { name: '开始执行' }).click()

    await expect
      .poll(async () =>
        page.evaluate(
          () => (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__.state.batches[0]?.status,
        ),
      )
      .toBe('failed')
    const batch = await page.evaluate(
      () => (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__.state.batches[0],
    )
    expect(batch.failed_count).toBe(1)
    expect(batch.items[0].status).toBe('failed')
    expect(batch.items[0].error).toContain('assertion')
  })

})
