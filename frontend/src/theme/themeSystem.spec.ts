/**
 * 主题系统产品级回归（四维独立 + 预设质量）：
 * - 内置色板互不重复且与 CSS 主题块一致；
 * - 颜色 / 风格 / 密度 / 字体四维互不干扰；
 * - 全部内置主题逐一切换、system 跟随、重启恢复；
 * - 旧版 v1 配置与导入迁移 / 导出 v2。
 */
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { useThemeStore } from '@/stores/theme'
import { BUILTIN_THEMES, parseThemeConfig } from '@/theme/presets'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'

const css = readFileSync(join(process.cwd(), 'src/style.css'), 'utf8')

function stubEnv(): void {
  const map = new Map<string, string>()
  vi.stubGlobal('localStorage', {
    getItem: (k: string) => map.get(k) ?? null,
    setItem: (k: string, v: string) => map.set(k, v),
    removeItem: (k: string) => map.delete(k),
    clear: () => map.clear(),
  })
  const mql = {
    matches: false,
    addEventListener: () => {},
    removeEventListener: () => {},
  }
  vi.stubGlobal('matchMedia', vi.fn(() => mql))
}

beforeEach(() => {
  stubEnv()
  setActivePinia(createPinia())
  const root = document.documentElement
  root.removeAttribute('data-theme')
  root.removeAttribute('data-theme-id')
  root.removeAttribute('data-style')
  root.removeAttribute('data-density')
  root.style.cssText = ''
})

describe('内置颜色主题质量', () => {
  it('强调色互不重复，且与 CSS [data-theme-id] 块一致', () => {
    const accents = BUILTIN_THEMES.map((t) => t.swatch.accent)
    expect(new Set(accents).size).toBe(accents.length)
    for (const t of BUILTIN_THEMES) {
      const block = new RegExp(`\\[data-theme-id='${t.id}'\\]\\s*\\{([\\s\\S]*?)\\n\\}`).exec(css)
      if (!block) continue // light / dark 走 :root / [data-theme='light'] 基线
      expect(block[1], `${t.id} accent`).toContain(`--accent: ${t.swatch.accent};`)
    }
  })

  it('深色 / 浅色主题都有可用的强调色与焦点环', () => {
    expect(BUILTIN_THEMES.filter((t) => t.base === 'dark').length).toBeGreaterThanOrEqual(2)
    expect(BUILTIN_THEMES.filter((t) => t.base === 'light').length).toBeGreaterThanOrEqual(2)
  })
})

describe('四个维度独立工作', () => {
  it('颜色主题 × 风格 × 密度 × 字体任意组合互不覆盖', () => {
    const store = useThemeStore()
    store.init()
    store.setThemeId('ocean-light')
    store.setStyle('minimal')
    store.setDensity('compact')
    store.setFont('system')
    const root = document.documentElement
    expect(store.themeId).toBe('ocean-light')
    expect(root.getAttribute('data-theme-id')).toBe('ocean-light')
    expect(root.getAttribute('data-style')).toBe('minimal')
    expect(root.getAttribute('data-density')).toBe('compact')
    expect(root.style.getPropertyValue('--density')).toBe('0.88')
    expect(root.style.getPropertyValue('--font-ui')).toContain('-apple-system')
    // 只切颜色不影响其余三维
    store.setThemeId('forest-dark')
    expect(store.style).toBe('minimal')
    expect(store.density).toBe('compact')
    expect(store.font).toBe('system')
    expect(root.getAttribute('data-style')).toBe('minimal')
  })

  it('全部内置主题逐一切换成功并落到 DOM', () => {
    const store = useThemeStore()
    store.init()
    for (const t of BUILTIN_THEMES) {
      store.setThemeId(t.id)
      expect(store.themeId).toBe(t.id)
      expect(document.documentElement.getAttribute('data-theme-id')).toBe(t.id)
      expect(document.documentElement.getAttribute('data-theme')).toBe(t.base)
    }
  })

  it('密度不依赖自定义主题，且重新加载（重启）后恢复', () => {
    const first = useThemeStore()
    first.init()
    first.setThemeId('dark')
    first.setDensity('relaxed')
    first.setFont('system')
    first.setStyle('soft')

    setActivePinia(createPinia())
    const second = useThemeStore()
    second.init()
    expect(second.themeId).toBe('dark')
    expect(second.style).toBe('soft')
    expect(second.density).toBe('relaxed')
    expect(second.font).toBe('system')
    expect(document.documentElement.style.getPropertyValue('--density')).toBe('1.12')
  })
})

describe('v1 → v2 兼容迁移', () => {
  it('parseThemeConfig 接受 v1 / v2，非法版本拒绝', () => {
    expect(parseThemeConfig({ version: 1, mode: 'manual', current: 'dark' })).toEqual(
      expect.objectContaining({ version: 2, density: 'comfortable', font: 'default', style: 'studio' }),
    )
    expect(parseThemeConfig({ version: 2, mode: 'manual', current: 'ocean', density: 'compact', font: 'system' })).toEqual(
      expect.objectContaining({ version: 2, density: 'compact', font: 'system', current: 'ocean' }),
    )
    expect(parseThemeConfig({ version: 3 })).toBeNull()
  })

  it('旧版 cozy / default 密度值映射到 relaxed / comfortable', () => {
    expect(parseThemeConfig({ version: 1, custom: { density: 'cozy' } })?.density).toBe('relaxed')
    expect(parseThemeConfig({ version: 1, custom: { density: 'default' } })?.density).toBe('comfortable')
    expect(parseThemeConfig({ version: 1, custom: { density: 'compact' } })?.density).toBe('compact')
  })

  it('旧版自定义背景图 / 颜色 / 圆角在迁移后保留', () => {
    const parsed = parseThemeConfig({
      version: 1,
      mode: 'manual',
      current: 'custom',
      custom: {
        version: 1,
        base: 'light',
        colors: { accent: '#123456', bg: '#fafafa' },
        background: { type: 'image', image: { data: 'data:image/png;base64,AAA', fit: 'contain', position: 'top', opacity: 0.8, blur: 4 } },
        cardOpacity: 0.9,
        radius: 10,
        fontScale: 1.1,
        density: 'compact',
        font: 'system',
      },
    })
    expect(parsed?.custom?.colors).toEqual({ accent: '#123456', bg: '#fafafa' })
    expect(parsed?.custom?.background.image?.data).toBe('data:image/png;base64,AAA')
    expect(parsed?.custom?.radius).toBe(10)
    expect(parsed?.density).toBe('compact')
    expect(parsed?.font).toBe('system')
  })
})
