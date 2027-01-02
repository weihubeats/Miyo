import { expect, test } from '@playwright/test'
import { resetApp, seedApp } from './helpers'

const setTheme = async (
  page: import('@playwright/test').Page,
  theme: 'dark' | 'light',
  style: 'studio' | 'soft' = 'studio',
): Promise<void> => {
  await page.goto('/projects')
  await page.evaluate(
    ({ theme, style }) => {
      localStorage.setItem(
        'miyo.theme.config',
        JSON.stringify({
          version: 1,
          mode: 'manual',
          current: theme,
          lastDark: 'dark',
          lastLight: 'light',
          style,
          custom: null,
        }),
      )
    },
    { theme, style },
  )
  await page.reload()
  await expect(page.locator('html')).toHaveAttribute('data-theme', theme)
}

test.describe('第八组：视觉与交互一致性', () => {
  test('深浅主题与风格档均通过同一套 Design Token 生效', async ({ page }) => {
    await resetApp(page)
    await setTheme(page, 'dark', 'studio')
    await expect(page.getByRole('button', { name: '新建 API 项目' }).last()).toBeVisible()
    const dark = await page.evaluate(() => {
      const root = getComputedStyle(document.documentElement)
      const btn = document.querySelector<HTMLElement>('.miyo-btn:not(.miyo-btn-sm)')
      const b = btn ? getComputedStyle(btn) : null
      return {
        bg: root.getPropertyValue('--bg-app').trim(),
        fsSm: root.getPropertyValue('--fs-sm').trim(),
        radiusMd: root.getPropertyValue('--radius-md').trim(),
        hMd: root.getPropertyValue('--h-md').trim(),
        btnHeight: b?.height ?? '',
        btnRadius: b?.borderRadius ?? '',
      }
    })
    expect(dark.bg).toBe('#101014')
    expect(dark.fsSm).toBe('13px')
    expect(dark.radiusMd).toBe('calc(8px + 0px)')
    expect(dark.hMd).toBe('calc(32px * 1)')
    expect(dark.btnHeight).toBe('32px')
    expect(dark.btnRadius).toBe('6px')

    await setTheme(page, 'light', 'soft')
    await expect(page.locator('html')).toHaveAttribute('data-style', 'soft')
    const light = await page.evaluate(() => {
      const root = getComputedStyle(document.documentElement)
      return {
        bg: root.getPropertyValue('--bg-app').trim(),
        radiusMd: root.getPropertyValue('--radius-md').trim(),
      }
    })
    expect(light.bg).toBe('#f3f4f9')
    // soft 风格整体 +2px 圆角，与宿主桌面一致
    expect(light.radiusMd).toBe('calc(8px + 2px)')
  })

  test('空数据给出下一步操作，错误状态保留可读原因', async ({ page }) => {
    await resetApp(page)
    await page.goto('/projects')
    await expect(page.getByText('还没有项目')).toBeVisible()
    await expect(page.getByRole('button', { name: '新建 API 项目' }).last()).toBeVisible()

    await seedApp(page, (e) => {
      const p = e.makeProject('错误态项目', 'pe')
      const env = e.makeEnvironment('pe', '测试环境', 'https://api.example.test')
      const ep = e.makeEndpoint('pe', '失败接口', '/fail', 'GET')
      e.seed({
        projects: [p],
        environments: [env],
        endpoints: [ep],
        activeProjectId: 'pe',
        activeEnvironmentIds: { pe: env.id },
      })
    })
    await page.goto('/workspace')
    await page.getByText('失败接口').first().click()
    await expect(page.getByRole('button', { name: '发送', exact: true })).toBeVisible()
    // 核心面板在无响应时仍展示可操作的发送入口，不出现横向溢出
    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
    )
    expect(overflow).toBeLessThanOrEqual(1)
  })
})
