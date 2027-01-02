import { expect, test } from '@playwright/test'
import { createProjectUI, resetApp, seedApp } from './helpers'

function seedHub(e: any): void {
  const now = new Date().toISOString()
  const team = (id: string, name: string) => ({ id, name, created_at: now, updated_at: now })
  const t1 = team('t1', '支付团队')
  const t2 = team('t2', '平台团队')
  const projects = [
    e.makeProject('支付中心', 'p1'),
    e.makeProject('用户服务', 'p2'),
  ]
  projects[0].team_id = t1.id
  projects[0].description = '支付中心演示：下单 / 退款接口（指向 httpbin.org 公网调试服务）。'
  projects[1].team_id = t2.id
  projects[1].description = '用户中心：账号、登录与权限接口。'
  e.seed({
    projects,
    teams: [t1, t2],
    environments: [],
    endpoints: [],
    histories: [],
    activeProjectId: 'p1',
    activeEnvironmentIds: {},
  })
}


function seedHubWithActivity(e: any): void {
  const now = new Date().toISOString()
  const t1 = { id: 't1', name: '支付团队', created_at: now, updated_at: now }
  const t2 = { id: 't2', name: '平台团队', created_at: now, updated_at: now }
  const p1 = e.makeProject('支付中心', 'p1')
  const p2 = e.makeProject('用户服务', 'p2')
  p1.team_id = t1.id
  p1.description = '支付中心演示：下单 / 退款接口。'
  p2.team_id = t2.id
  const ep = e.makeEndpoint('p1', '查询订单', '/orders', 'GET')
  e.seed({
    projects: [p1, p2],
    teams: [t1, t2],
    environments: [],
    endpoints: [ep],
    histories: [
      {
        id: 'h1',
        project_id: 'p1',
        endpoint_id: ep.id,
        method: 'GET',
        url: 'https://api.example.test/orders',
        status: 200,
        duration_ms: 12,
        created_at: now,
      },
    ],
    activeProjectId: 'p1',
    activeEnvironmentIds: {},
  })
}

test.describe('第十二组：Project Hub', () => {
  test('首页首次打开：列表优先，标题与工具栏可见', async ({ page }) => {
    await seedApp(page, seedHub)
    await page.reload()
    await expect(page.locator('.dash-title')).toHaveText('项目')
    await expect(page.locator('.dash-count')).toContainText('2 个项目 · 2 个团队')
    await expect(page.locator('.dash-top .dash-nav')).toBeVisible()
    await expect(page.locator('.dash-top .ptabs')).toHaveCount(0)
    await expect(page.locator('.team-list')).toHaveCount(2)
    await expect(page.locator('.proj-row')).toHaveCount(2)
    await expect(page.locator('.proj-row.active')).toHaveCount(1)
    await expect(page.locator('.proj-row.active')).toContainText('支付中心')
    await expect(page.locator('.proj-card')).toHaveCount(0)
    await expect(page.getByRole('button', { name: '快速请求' })).toBeVisible()
    await expect(page.getByRole('button', { name: '新建 API 项目' }).first()).toBeVisible()
    await expect(page.locator('.recent-strip')).toHaveCount(0)
    await expect(page.locator('.add-card')).toHaveCount(0)
    await expect(page.getByRole('button', { name: '导入项目' })).toBeVisible()
  })

  test('列表与网格切换：localStorage 保留用户选择', async ({ page }) => {
    await seedApp(page, seedHub)
    await page.reload()
    await page.locator('.vt-btn').nth(0).click()
    await expect(page.locator('.team-grid')).toHaveCount(2)
    await expect(page.locator('.proj-card')).toHaveCount(2)
    await expect(page.evaluate(() => localStorage.getItem('miyo.dash.viewMode'))).resolves.toBe('grid')

    await page.reload()
    await expect(page.locator('.proj-card')).toHaveCount(2)

    await page.locator('.vt-btn').nth(1).click()
    await expect(page.locator('.team-list')).toHaveCount(2)
    await expect(page.locator('.proj-row')).toHaveCount(2)
  })

  test('搜索项目与空结果状态', async ({ page }) => {
    await seedApp(page, seedHub)
    await page.reload()
    const search = page.locator('.toolbar-filter .si-input')
    await search.fill('支付')
    await expect(page.locator('.proj-row')).toHaveCount(1)
    await expect(page.locator('.proj-row')).toContainText('支付中心')

    await search.fill('不存在的项目')
    await expect(page.locator('.proj-row')).toHaveCount(0)
    await expect(page.getByText('没有匹配的项目')).toBeVisible()
  })

  test('团队筛选与团队折叠', async ({ page }) => {
    await seedApp(page, seedHub)
    await page.reload()
    await page.locator('.toolbar-team .cs-trigger').click()
    await page.locator('.cs-pop .cs-opt', { hasText: '平台团队' }).click()
    await expect(page.locator('.team-group')).toHaveCount(1)
    await expect(page.locator('.proj-row')).toContainText('用户服务')

    await page.locator('.toolbar-team .cs-trigger').click()
    await page.locator('.cs-pop .cs-opt', { hasText: '全部分组' }).click()
    await expect(page.locator('.team-group')).toHaveCount(2)

    await page.locator('.team-collapse').first().click()
    await expect(page.locator('.team-group.collapsed')).toHaveCount(1)
    await expect(page.locator('.team-body.collapsed')).toHaveCount(1)
    await page.reload()
    await expect(page.locator('.team-group.collapsed')).toHaveCount(1)
    await page.locator('.team-collapse').first().click()
    await expect(page.locator('.team-group.collapsed')).toHaveCount(0)
    await expect(page.locator('.team-list')).toHaveCount(2)
  })

  test('项目创建与项目菜单', async ({ page }) => {
    await seedApp(page, seedHub)
    await page.reload()
    await createProjectUI(page, 'Project Hub 新项目')
    await expect(page.locator('.proj-row', { hasText: 'Project Hub 新项目' })).toBeVisible()

    const row = page.locator('.proj-row', { hasText: '支付中心' }).first()
    await row.hover()
    await row.locator('.row-more button').click()
    await expect(page.locator('.more-menu')).toBeVisible()
    await page.locator('.more-menu .menu-item', { hasText: '复制' }).click()
    await expect(page.locator('.proj-row', { hasText: '支付中心 副本' })).toBeVisible()
  })

  test('工作区项目切换：通过项目标签更多菜单切换项目', async ({ page }) => {
    await seedApp(page, seedHub)
    await page.reload()
    await page.locator('.proj-row', { hasText: '支付中心' }).first().click()
    await expect(page).toHaveURL(/\/workspace/)
    await expect(page.locator('.top-bar .ptabs')).toBeVisible()
    await page.locator('.top-bar .proj-more').click()
    await page.locator('.miyo-menu-item', { hasText: '用户服务' }).click()
    await expect(page.locator('.top-bar .proj-tab.active')).toContainText('用户服务')
  })

  test('最近活动：默认折叠摘要，点击展开详情', async ({ page }) => {
    await seedApp(page, seedHubWithActivity)
    await page.reload()
    await expect(page.locator('.recent-strip')).toBeVisible()
    await expect(page.locator('.recent-summary')).toContainText('支付中心')
    await expect(page.locator('.tl-item')).toHaveCount(0)
    await page.locator('.recent-toggle').click()
    await expect(page.locator('.tl-item')).toHaveCount(1)
    await expect(page.locator('.tl-item')).toContainText('查询订单')
  })

  test('工具栏导入入口打开导入弹窗', async ({ page }) => {
    await seedApp(page, seedHub)
    await page.reload()
    await page.getByRole('button', { name: '导入项目' }).click()
    await expect(page.locator('.import-text')).toBeVisible()
    await expect(page.locator('.import-text')).toHaveAttribute('placeholder', /Postman|OpenAPI|cURL/i)
  })

  test('列表细节：长文本截断、激活态与键盘操作', async ({ page }) => {
    await seedApp(page, (e) => {
      const p1 = e.makeProject('超长项目名称：这是一个长度足够触发截断的项目名称用于验证布局稳定性', 'p1')
      p1.description =
        '超长项目描述：支付中心演示，包含下单、退款、回调、对账以及异常重试等接口能力，用于验证描述列单行截断不会撑破布局。'
      const p2 = e.makeProject('订单履约', 'p2')
      e.seed({ projects: [p1, p2], activeProjectId: 'p1' })
    })
    await page.reload()
    await expect(page.locator('.proj-row.active')).toContainText('超长项目名称')
    const first = page.locator('.proj-row').first()
    expect(Math.round((await first.boundingBox())!.height)).toBe(44)
    await expect(page.locator('.row-desc').first()).toHaveCSS('white-space', 'nowrap')
    await first.locator('.row-more button').focus()
    await expect(first.locator('.row-more')).toHaveCSS('opacity', '1')
    await page.keyboard.press('Enter')
    await expect(page.locator('.more-menu')).toBeVisible()
    expect(await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth)).toBe(false)
  })

  test('空状态：无项目时给出新建入口', async ({ page }) => {
    await resetApp(page)
    await page.goto('/projects')
    await expect(page.getByText('还没有项目')).toBeVisible()
    await expect(page.getByRole('button', { name: '新建 API 项目' }).last()).toBeVisible()
  })
})
