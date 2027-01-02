import { expect, test, type Page } from '@playwright/test'
import { mkdirSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'

const sizes = {
  endpoints: Number(process.env.MIYO_PERF_ENDPOINTS ?? 1000),
  scenarios: Number(process.env.MIYO_PERF_SCENARIOS ?? 100),
  aiMessages: Number(process.env.MIYO_PERF_AI_MESSAGES ?? 1000),
  workflowSteps: Number(process.env.MIYO_PERF_WORKFLOW_STEPS ?? 50),
  requestHistory: Number(process.env.MIYO_PERF_HISTORY ?? 1000),
}
const OUT_DIR = resolve(process.cwd(), '../perf/results/raw')

function saveRaw(name: string, snapshot: unknown): void {
  mkdirSync(OUT_DIR, { recursive: true })
  writeFileSync(
    resolve(OUT_DIR, `frontend-${name}.json`),
    JSON.stringify({ dataset: sizes, snapshot }, null, 2),
    'utf8',
  )
}

async function perfSnapshot(page: Page): Promise<{ summaries: Array<{ name: string; count: number }>; samples: unknown[] }> {
  return page.evaluate(() => {
    const board = (window as unknown as { __MIYO_PERF__: { snapshot: () => unknown } }).__MIYO_PERF__
    return board.snapshot() as { summaries: Array<{ name: string; count: number }>; samples: unknown[] }
  })
}

async function waitMetric(page: Page, name: string, minCount = 1): Promise<void> {
  await expect
    .poll(async () => {
      const snap = await perfSnapshot(page)
      return snap.summaries.find((s) => s.name === name)?.count ?? 0
    }, { timeout: 30_000 })
    .toBeGreaterThanOrEqual(minCount)
}

async function seedWorkspace(page: Page, endpoints: number, history: number): Promise<void> {
  await page.goto('/projects')
  await page.evaluate(
    ({ endpointCount, historyCount }) => {
      const e = (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__
      e.reset()
      const pa = e.makeProject('Perf Project A', 'pa')
      const pb = e.makeProject('Perf Project B', 'pb')
      const a = Array.from({ length: endpointCount }, (_, i) =>
        e.makeEndpoint('pa', `Perf Endpoint ${i}`, `/perf/${i}`, 'GET'),
      )
      const b = Array.from({ length: Math.min(100, endpointCount) }, (_, i) =>
        e.makeEndpoint('pb', `Perf B ${i}`, `/b/${i}`, 'GET'),
      )
      const historyRows = Array.from({ length: historyCount }, (_, i) => ({
        id: `hist-${i}`,
        project_id: 'pa',
        endpoint_id: a[i % a.length]?.id ?? null,
        method: 'GET',
        url: `/history/${i}`,
        status: 200,
        duration_ms: 12,
        request_summary_json: '{}',
        response_summary_json: '{}',
        created_at: '2026-01-01T00:00:00Z',
      }))
      e.seed({
        projects: [pa, pb],
        endpoints: [...a, ...b],
        requestHistories: historyRows,
        activeProjectId: 'pa',
      })
    },
    { endpointCount: endpoints, historyCount: history },
  )
}

test.describe('perf frontend', () => {
  test('cold start / workspace / endpoint tree / quick search / project switch', async ({ page }) => {
    await seedWorkspace(page, sizes.endpoints, sizes.requestHistory)
    await page.goto('/workspace')
    await expect(page.getByText('Perf Endpoint 0').first()).toBeVisible()
    await waitMetric(page, 'endpoint_tree.first_render')
    await waitMetric(page, 'workspace.first_load')

    await page.keyboard.press('Control+K')
    const searchInput = page.getByPlaceholder(/搜索接口、场景、环境/)
    await expect(searchInput).toBeVisible()
    await searchInput.fill('Perf Endpoint 99')
    await waitMetric(page, 'quicksearch.response', 1)
    await page.keyboard.press('Escape')
    const beforeSwitch = await perfSnapshot(page)

    await page.goto('/projects')
    await page.getByText('Perf Project B', { exact: true }).first().click()
    await expect(page.getByText('Perf B 0').first()).toBeVisible()
    await waitMetric(page, 'workspace.project_switch', 1)

    const afterSwitch = await perfSnapshot(page)
    const names = new Set(afterSwitch.summaries.map((s) => s.name))
    const snap = {
      summaries: [
        ...afterSwitch.summaries,
        ...beforeSwitch.summaries.filter((s) => !names.has(s.name)),
      ],
      samples: [...afterSwitch.samples, ...beforeSwitch.samples],
    }
    saveRaw('workspace', snap)
    expect(snap.summaries.some((s) => s.name === 'quicksearch.response')).toBe(true)
  })

  test('AI chat first display and history paging', async ({ page }) => {
    await page.goto('/projects')
    await page.evaluate((messageCount) => {
      const e = (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__
      e.reset()
      const project = e.makeProject('AI Perf Project', 'pa')
      const messages = Array.from({ length: messageCount }, (_, i) => ({
        id: `msg-${i}`,
        seq: i + 1,
        role: i % 2 === 0 ? 'user' : 'assistant',
        content: `Synthetic performance message ${i}`,
        created_at: '2026-01-01T00:00:00Z',
      }))
      e.seed({
        projects: [project],
        activeProjectId: 'pa',
        aiSessions: [{
          id: 'perf-session',
          project_id: 'pa',
          title: 'Perf Session',
          created_at: '2026-01-01T00:00:00Z',
          updated_at: '2026-01-01T00:00:00Z',
          messages,
        }],
      })
    }, sizes.aiMessages)
    await page.goto('/ai-test')
    await expect(page.locator('.chat-panel')).toBeVisible()
    await waitMetric(page, 'ai_chat.first_display')

    await page.getByRole('button', { name: /历史会话/ }).click()
    await page.locator('.session-open').first().click()
    await expect(page.locator('.chat-scroll')).toBeVisible()
    await page.waitForTimeout(300)
    await page.locator('.chat-scroll').evaluate((el) => {
      el.scrollTop = 0
      el.dispatchEvent(new Event('scroll'))
    })
    await waitMetric(page, 'ai_chat.history_paging')

    const snap = await perfSnapshot(page)
    saveRaw('ai-chat', snap)
  })

  test('scenario library filter and workflow editor input latency', async ({ page }) => {
    await page.goto('/projects')
    await page.evaluate(
      ({ endpointCount, scenarioCount, stepCount }) => {
        const e = (window as unknown as { __MIYO_E2E__: any }).__MIYO_E2E__
        e.reset()
        const project = e.makeProject('Scenario Perf Project', 'pa')
        const endpoints = Array.from({ length: Math.min(endpointCount, 200) }, (_, i) =>
          e.makeEndpoint('pa', `Perf Endpoint ${i}`, `/perf/${i}`, 'GET'),
        )
        const scenarios = Array.from({ length: scenarioCount }, (_, i) => ({
          id: `sc-${i}`,
          project_id: 'pa',
          name: `Perf Scenario ${i}`,
          description: `Synthetic scenario ${i}`,
          category: `group-${i % 20}`,
          steps: Array.from({ length: Math.min(stepCount, 20) }, (_, s) => ({
            name: `Step ${s}`,
            endpoint_id: endpoints[(i + s) % endpoints.length]?.id,
          })),
          created_at: '2026-01-01T00:00:00Z',
          updated_at: '2026-01-01T00:00:00Z',
        }))
        e.seed({ projects: [project], endpoints, activeProjectId: 'pa', scenarios })
      },
      { endpointCount: sizes.endpoints, scenarioCount: sizes.scenarios, stepCount: sizes.workflowSteps },
    )
    await page.goto('/integration')
    const search = page.getByPlaceholder(/搜索场景名称或描述/)
    await expect(search).toBeVisible({ timeout: 20_000 })
    await search.fill('Perf Scenario 99')
    await waitMetric(page, 'scenario_library.filter')

    await search.fill('')
    await page.getByText('Perf Scenario 0', { exact: true }).first().click()
    await page.getByText('Step 0', { exact: true }).first().click()
    const nameInput = page.locator('.wf-detail-name').first()
    await expect(nameInput).toBeVisible({ timeout: 20_000 })
    await nameInput.evaluate((el) => {
      const input = el as HTMLInputElement
      input.value = 'Perf Scenario 0 Edited'
      input.dispatchEvent(new Event('input', { bubbles: true }))
    })
    await waitMetric(page, 'workflow_editor.input_latency')

    const snap = await perfSnapshot(page)
    saveRaw('scenario-workflow', snap)
  })
})
