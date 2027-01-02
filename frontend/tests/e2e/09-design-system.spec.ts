import { expect, test } from '@playwright/test'
import { resetApp, seedApp } from './helpers'

/**
 * 第十组：Professional Developer Workbench 设计体系回归。
 *
 * 断言运行时真实计算样式（而非源码字符串）：
 * - 深/浅主题关键文本对比度 ≥ WCAG AA 4.5；
 * - 工作区卡片无投影、只有浮层保留阴影；
 * - 圆角戏收敛到 4/6/8/12；
 * - 键盘焦点有可见 outline；
 * - 主题切换不改变中性表面（内置主题只换强调色）。
 */

async function setTheme(
  page: import('@playwright/test').Page,
  theme: string,
  style: 'studio' | 'minimal' | 'soft' = 'studio',
): Promise<void> {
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
  await expect(page.locator('html')).toHaveAttribute('data-theme-id', theme)
}

test.describe('第十组：设计体系', () => {
  test('深浅主题测量对比度 / 圆角 / 阴影 / 焦点', async ({ page }) => {
    await seedApp(page, () => {})
    for (const theme of ['dark', 'light'] as const) {
      await setTheme(page, theme)
      const m = await page.evaluate(() => {
        const root = getComputedStyle(document.documentElement)
        const card = document.querySelector<HTMLElement>('.miyo-card') ?? document.body
        const btn = document.querySelector<HTMLElement>('.miyo-btn')
        const link = document.querySelector<HTMLElement>('button, .miyo-btn')
        return {
          tokens: {
            radiusSm: root.getPropertyValue('--radius-sm').trim(),
            radiusMd: root.getPropertyValue('--radius-md').trim(),
            radiusXl: root.getPropertyValue('--radius-xl').trim(),
            cardShadow: root.getPropertyValue('--card-shadow').trim(),
            shadowPanel: root.getPropertyValue('--shadow-panel').trim(),
            text1: root.getPropertyValue('--text-1').trim(),
            text2: root.getPropertyValue('--text-2').trim(),
            text3: root.getPropertyValue('--text-3').trim(),
            bgApp: root.getPropertyValue('--bg-app').trim(),
            bgCard: root.getPropertyValue('--bg-card').trim(),
            modalShadow: root.getPropertyValue('--modal-shadow').trim(),
          },
          cardBoxShadow: getComputedStyle(card).boxShadow,
          btnRadius: btn ? getComputedStyle(btn).borderRadius : '',
          hasMainButton: !!link,
        }
      })
      expect(m.tokens.radiusSm).toContain('4px')
      expect(m.tokens.radiusMd).toContain('8px')
      expect(m.tokens.radiusXl).toContain('12px')
      expect(m.tokens.cardShadow).toBe('none')
      expect(m.tokens.shadowPanel).toBe('none')
      expect(m.tokens.modalShadow).not.toBe('none')
      expect(m.cardBoxShadow).toBe('none')
      if (m.btnRadius) expect(m.btnRadius).toBe('6px')

      const ratios = await page.evaluate(() => {
        const probe = document.createElement('div')
        probe.style.cssText = 'position:fixed;left:-9999px;top:0;width:8px;height:8px'
        document.body.appendChild(probe)
        const rgb = (value: string): [number, number, number] => {
          probe.style.color = value
          const s = getComputedStyle(probe).color
          const nums = s.match(/[\d.]+/g)!.map(Number)
          return [nums[0], nums[1], nums[2]]
        }
        const lum = ([r, g, b]: [number, number, number]): number => {
          const f = (v: number): number => {
            const x = v / 255
            return x <= 0.03928 ? x / 12.92 : Math.pow((x + 0.055) / 1.055, 2.4)
          }
          return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b)
        }
        const ratio = (a: [number, number, number], b: [number, number, number]): number => {
          const l1 = lum(a)
          const l2 = lum(b)
          return (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05)
        }
        const out: Record<string, number> = {}
        for (const [key, fg, bg] of [
          ['text1/card', 'var(--text-1)', 'var(--bg-card)'],
          ['text2/card', 'var(--text-2)', 'var(--bg-card)'],
          ['text3/card', 'var(--text-3)', 'var(--bg-card)'],
          ['text3/app', 'var(--text-3)', 'var(--bg-app)'],
          ['accent/app', 'var(--accent)', 'var(--bg-app)'],
        ] as const) {
          const fgRgb = rgb(fg)
          probe.style.color = ''
          probe.style.backgroundColor = bg
          const bgRgb = getComputedStyle(probe).backgroundColor.match(/[\d.]+/g)!.map(Number).slice(0, 3) as [number, number, number]
          out[key] = ratio(fgRgb, bgRgb)
        }
        probe.remove()
        return out
      })
      for (const [key, value] of Object.entries(ratios)) {
        expect(value, `${theme} ${key}`).toBeGreaterThanOrEqual(4.5)
      }
    }
  })

  test('内置主题只更换强调色，中性表面与深/浅基线一致', async ({ page }) => {
    await seedApp(page, () => {})
    const read = () =>
      page.evaluate(() => {
        const root = getComputedStyle(document.documentElement)
        return {
          bgApp: root.getPropertyValue('--bg-app').trim(),
          bgCard: root.getPropertyValue('--bg-card').trim(),
          accent: root.getPropertyValue('--accent').trim(),
        }
      })
    await setTheme(page, 'dark')
    const dark = await read()
    await setTheme(page, 'ocean')
    const ocean = await read()
    expect(ocean.bgApp).toBe(dark.bgApp)
    expect(ocean.bgCard).toBe(dark.bgCard)
    expect(ocean.accent).not.toBe(dark.accent)

    await setTheme(page, 'light')
    const light = await read()
    await setTheme(page, 'lavender')
    const lavender = await read()
    expect(lavender.bgApp).toBe(light.bgApp)
    expect(lavender.bgCard).toBe(light.bgCard)
    expect(lavender.accent).not.toBe(light.accent)
  })

  test('键盘焦点环可见，soft 风格只放圆角', async ({ page }) => {
    await resetApp(page)
    await setTheme(page, 'dark', 'soft')
    await page.locator('.miyo-btn').first().evaluate((el) => {
      ;(el as HTMLElement & { focus(o?: FocusOptions & { focusVisible?: boolean }): void }).focus({
        focusVisible: true,
      })
    })
    const focus = await page.evaluate(() => {
      const el = document.activeElement as HTMLElement | null
      if (!el) return null
      const cs = getComputedStyle(el)
      return {
        tag: el.tagName,
        outlineStyle: cs.outlineStyle,
        outlineWidth: cs.outlineWidth,
        boxShadow: cs.boxShadow,
      }
    })
    expect(focus).not.toBeNull()
    const hasOutline = focus!.outlineStyle !== 'none' && focus!.outlineWidth !== '0px'
    const hasRing = focus!.boxShadow !== 'none'
    expect(hasOutline || hasRing).toBe(true)

    const radius = await page.evaluate(() => {
      const root = getComputedStyle(document.documentElement)
      return root.getPropertyValue('--radius-md').trim()
    })
    expect(radius).toBe('calc(8px + 2px)')
  })
})
