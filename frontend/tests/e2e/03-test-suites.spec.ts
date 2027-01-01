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

  test('批量执行中暂停 / 继续 / 取消批次', async ({ page }) => {
    await seedApp(page, (e) => {
      const p = e.makeProject('暂停取消项目', 'pp')
      const env = e.makeEnvironment('pp', '测试环境', 'https://api.example.test')
      const ep = e.makeEndpoint('pp', '慢接口', '/slow', 'GET')
      const sc = {
        id: 'sc-slow',
        project_id: 'pp',
        name: '慢场景',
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
        suites: [
          {
            id: 'suite-slow',
            project_id: 'pp',
            name: '慢套件',
            description: '',
            scenario_ids: ['sc-slow'],
            __delayMs: 1500,
            created_at: new Date().toISOString(),
            updated_at: new Date().toISOString(),
          },
        ],
        activeProjectId: 'pp',
        activeEnvironmentIds: { pp: env.id },
      })
    })
    await page.goto('/workspace')
    await page.getByRole('button', { name: '集成测试' }).first().click()
    await page.getByText('测试套件').first().click()
    await page.getByText('慢套件').first().click()
    await page.getByRole('button', { name: '运行套件' }).click()
    await page.getByRole('button', { name: '开始执行' }).click()
    await expect
      .poll(async () =>
        page.evaluate(
          () => (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__.state.batches[0]?.status,
        ),
      )
      .toBe('running')
    await page.getByRole('button', { name: '暂停', exact: true }).click()
    await expect
      .poll(async () =>
        page.evaluate(
          () => (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__.state.batches[0]?.status,
        ),
      )
      .toBe('paused')
    // 暂停后可继续执行，再取消批次：批次状态落库为已取消
    await page.getByRole('button', { name: '继续', exact: true }).click()
    await expect
      .poll(async () =>
        page.evaluate(
          () => (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__.state.batches[0]?.status,
        ),
      )
      .toBe('running')
    await page.getByRole('button', { name: '取消批次', exact: true }).click()
    await expect
      .poll(async () =>
        page.evaluate(
          () => (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__.state.batches[0]?.status,
        ),
      )
      .toBe('cancelled')
  })

  test('取消运行中的批次，历史批次保留为已取消', async ({ page }) => {
    await seedApp(page, (e) => {
      const p = e.makeProject('取消批次项目', 'px')
      const env = e.makeEnvironment('px', '测试环境', 'https://api.example.test')
      const ep = e.makeEndpoint('px', '慢接口', '/slow', 'GET')
      const sc = {
        id: 'sc-x',
        project_id: 'px',
        name: '慢场景 X',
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
        suites: [
          {
            id: 'suite-x',
            project_id: 'px',
            name: '取消套件',
            description: '',
            scenario_ids: ['sc-x'],
            __delayMs: 2000,
            created_at: new Date().toISOString(),
            updated_at: new Date().toISOString(),
          },
        ],
        activeProjectId: 'px',
        activeEnvironmentIds: { px: env.id },
      })
    })
    await page.goto('/workspace')
    await page.getByRole('button', { name: '集成测试' }).first().click()
    await page.getByText('测试套件').first().click()
    await page.getByText('取消套件').first().click()
    await page.getByRole('button', { name: '运行套件' }).click()
    await page.getByRole('button', { name: '开始执行' }).click()
    await expect
      .poll(async () =>
        page.evaluate(
          () => (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__.state.batches[0]?.status,
        ),
      )
      .toBe('running')
    await page.getByRole('button', { name: '取消批次', exact: true }).click()
    await expect
      .poll(async () =>
        page.evaluate(
          () => (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__.state.batches[0]?.status,
        ),
      )
      .toBe('cancelled')
    await expect(page.getByText('已取消').first()).toBeVisible()
  })

  test('失败任务可重试（新批次）并支持重复启动', async ({ page }) => {
    await seedApp(page, (e) => {
      const p = e.makeProject('重试项目', 'pr')
      const env = e.makeEnvironment('pr', '测试环境', 'https://api.example.test')
      const ep = e.makeEndpoint('pr', '失败接口', '/fail', 'POST')
      const sc = {
        id: 'sc-r',
        project_id: 'pr',
        name: '失败后可重试场景',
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
        projects: [p],
        environments: [env],
        endpoints: [ep],
        scenarios: [sc],
        suites: [
          {
            id: 'suite-r',
            project_id: 'pr',
            name: '重试套件',
            description: '',
            scenario_ids: ['sc-r'],
            created_at: new Date().toISOString(),
            updated_at: new Date().toISOString(),
          },
        ],
        activeProjectId: 'pr',
        activeEnvironmentIds: { pr: env.id },
      })
    })
    await page.goto('/workspace')
    await page.getByRole('button', { name: '集成测试' }).first().click()
    await page.getByText('测试套件').first().click()
    await page.getByText('重试套件').first().click()
    await page.getByRole('button', { name: '运行套件' }).click()
    await page.getByRole('button', { name: '开始执行' }).click()
    await expect
      .poll(async () =>
        page.evaluate(
          () => (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__.state.batches[0]?.status,
        ),
      )
      .toBe('failed')
    // 修复导致失败的接口后，点击「重试失败项」应创建新批次并通过
    await page.evaluate(() => {
      const e = (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__
      delete e.state.scenarios[0].__failStep
    })
    if (!(await page.getByRole('button', { name: /重试失败项/ }).count())) {
      if (!(await page.locator('.brp-history-row').count())) {
        await page.getByTitle('历史批次').click()
      }
      await page.locator('.brp-history-row').first().click()
    }
    await expect(page.getByRole('button', { name: /重试失败项/ })).toBeVisible()
    await page.getByRole('button', { name: /重试失败项/ }).click()
    await expect
      .poll(async () =>
        page.evaluate(
          () => (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__.state.batches.length,
        ),
      )
      .toBe(2)
    const latest = await page.evaluate(
      () => (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__.state.batches[0],
    )
    expect(latest.status).toBe('completed')
    expect(latest.parent_batch_id).toBeTruthy()
  })

  test('异常终止的批次展示中断状态，可整批重跑', async ({ page }) => {
    await seedApp(page, (e) => {
      const p = e.makeProject('中断项目', 'pi')
      const env = e.makeEnvironment('pi', '测试环境', 'https://api.example.test')
      const ep = e.makeEndpoint('pi', '接口', '/items', 'GET')
      const sc = {
        id: 'sc-i',
        project_id: 'pi',
        name: '中断场景',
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
        suites: [
          {
            id: 'suite-i',
            project_id: 'pi',
            name: '中断套件',
            description: '',
            scenario_ids: ['sc-i'],
            created_at: new Date().toISOString(),
            updated_at: new Date().toISOString(),
          },
        ],
        batches: [
          {
            id: 'batch-interrupted',
            project_id: 'pi',
            suite_id: 'suite-i',
            parent_batch_id: null,
            pass_vars: false,
            environment_id: env.id,
            status: 'interrupted',
            mode: 'serial',
            concurrency: 1,
            failure_policy: 'continue',
            retry_count: 0,
            skip_disabled: true,
            total_count: 1,
            passed_count: 0,
            failed_count: 0,
            skipped_count: 0,
            cancelled_count: 0,
            running_count: 0,
            pending_count: 1,
            started_at: new Date().toISOString(),
            finished_at: null,
            duration_ms: null,
            created_at: new Date().toISOString(),
            items: [
              { id: 'bi-1', batch_id: 'batch-interrupted', scenario_id: 'sc-i', scenario_name: '中断场景', status: 'pending', sort_order: 0, attempt: 1, duration_ms: null, error: null },
            ],
          },
        ],
        activeProjectId: 'pi',
        activeEnvironmentIds: { pi: env.id },
      })
    })
    await page.goto('/workspace')
    await page.getByRole('button', { name: '集成测试' }).first().click()
    await page.getByText('测试套件').first().click()
    await page.getByText('中断套件').first().click()
    await page.getByTitle('历史批次').click()
    await page.locator('.brp-history-row').first().click()
    await expect(page.getByText(/上次执行被中断/)).toBeVisible()
    await page.getByRole('button', { name: /整批重跑/ }).click()
    await expect
      .poll(async () =>
        page.evaluate(
          () => (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__.state.batches.length,
        ),
      )
      .toBe(2)
    const latest = await page.evaluate(
      () => (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__.state.batches[0],
    )
    expect(latest.status).toBe('completed')
  })
})
