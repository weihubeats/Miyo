import { expect, test } from '@playwright/test'
import { seedApp } from './helpers'

/**
 * 第十一组：应用外壳与导航（三种 Shell）。
 *
 * - Dashboard Shell：44px 统一顶栏（品牌 + 全局导航 + 操作），无常驻左侧栏，内容区最大宽度约束；
 * - Developer Workspace Shell：44px 顶栏、可折叠/可拖宽侧栏，折叠状态持久化；
 * - Standalone Workbench Shell：统一 PageHeader（品牌 + 返回 + 工作台切换器）。
 */
test.describe('第十一组：应用外壳与导航', () => {
  test.beforeEach(async ({ page }) => {
    await seedApp(page, (e) => {
      const p = e.makeProject('壳项目', 'shell-p')
      const env = e.makeEnvironment('shell-p', '测试环境', 'https://api.example.test')
      const ep = e.makeEndpoint('shell-p', '查询用户', '/users', 'GET')
      e.seed({
        projects: [p],
        environments: [env],
        endpoints: [ep],
        activeProjectId: 'shell-p',
        activeEnvironmentIds: { 'shell-p': env.id },
      })
    })
  })

  test('Dashboard：紧凑顶部导航替代常驻左侧栏，内容区最大宽度受限', async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 })
    await page.goto('/projects')
    await expect(page.locator('.dash-top')).toBeVisible()
    const m = await page.evaluate(() => {
      const top = document.querySelector('.dash-top')!
      const nav = document.querySelector('.dash-nav')!
      const main = document.querySelector('.dash-main')!
      const navCs = getComputedStyle(nav)
      const mainCs = getComputedStyle(main)
      return {
        topHeight: Math.round(top.getBoundingClientRect().height),
        navInBody: !!document.querySelector('.dash-body .dash-nav'),
        navDirection: navCs.flexDirection,
        navWidth: Math.round(nav.getBoundingClientRect().width),
        mainMaxWidth: mainCs.maxWidth,
        mainCentered: mainCs.marginLeft === mainCs.marginRight,
      }
    })
    expect(m.topHeight).toBe(44)
    expect(m.navInBody).toBe(false)
    expect(m.navDirection).toBe('row')
    expect(m.navWidth).toBeGreaterThan(600)
    expect(m.mainMaxWidth).toBe('1440px')
    expect(m.mainCentered).toBe(true)
    // 全局导航融在应用顶栏内，首页不再显示多项目标签
    await expect(page.locator('.dash-top .dash-nav .nav-item.active')).toContainText('项目')
    await expect(page.locator('.dash-subnav')).toHaveCount(0)
    await expect(page.locator('.dash-top .ptabs')).toHaveCount(0)
    // 标题区：项目/团队摘要 + 3 项紧凑统计，不再重复项目总数
    await expect(page.locator('.dash-title')).toHaveText('项目')
    await expect(page.locator('.dash-count')).toContainText('1 个项目 · 1 个团队')
    await expect(page.locator('.dash-stats .dash-stat')).toHaveCount(3)
    await expect(page.locator('.dash-head')).not.toContainText('欢迎回来')
    await expect(page.getByRole('button', { name: '快速请求' })).toBeVisible()
    // 新用户默认进入列表模式：项目浏览器行可见
    await expect(page.locator('.dash-main .proj-row')).toHaveCount(1)
    // 无真实活动时最近活动区域整体隐藏
    await expect(page.locator('.recent-strip')).toHaveCount(0)
  })

  test('Workspace：顶栏 44px，侧栏可折叠且折叠状态持久化', async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 })
    await page.goto('/workspace')
    const top1 = await page.locator('.top-bar').evaluate((el) => Math.round(el.getBoundingClientRect().height))
    expect(top1).toBe(44)
    await expect(page.locator('.tb-workbench')).toBeVisible()
    await expect(page.locator('.top-bar .ptabs')).toBeVisible()
    await expect(page.locator('.top-bar .proj-tab')).toHaveCount(1)
    await expect(page.locator('.miyo-sidebar')).toBeVisible()

    await page.getByRole('button', { name: '收起侧栏' }).click()
    await expect(page.locator('.miyo-sidebar')).toBeHidden()
    await expect(page.locator('.sidebar-rail')).toBeVisible()

    await page.reload()
    await expect(page.locator('.top-bar')).toBeVisible()
    await expect(page.locator('.miyo-sidebar')).toBeHidden()
    await expect(page.locator('.sidebar-rail')).toBeVisible()

    await page.getByRole('button', { name: '展开侧栏' }).click()
    await expect(page.locator('.miyo-sidebar')).toBeVisible()
  })

  test('Standalone Workbench：统一 PageHeader（返回 + 工作台切换器 + 44px 顶栏）', async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 })
    const routes = [
      ['/integration', '集成测试'],
      ['/realtime', '实时调试'],
      ['/graphql', 'GraphQL 调试'],
      ['/ai-test', 'AI 测试中心'],
      ['/plugins', '插件中心'],
    ] as const
    for (const [route, title] of routes) {
      await page.goto(route)
      const bar = page.locator('.miyo-topbar').first()
      await expect(bar, route).toBeVisible()
      const shape = await bar.evaluate((el) => ({
        height: Math.round(el.getBoundingClientRect().height),
        title: (el.querySelector('.brand-title')?.textContent ?? '').trim(),
        hasBack: !!el.querySelector('.back-btn'),
        hasSwitcher: !!el.querySelector('.wb-trigger'),
      }))
      expect(shape.height, route).toBe(44)
      expect(shape.title, route).toBe(title)
      expect(shape.hasBack, route).toBe(true)
      expect(shape.hasSwitcher, route).toBe(true)
    }
  })
})
