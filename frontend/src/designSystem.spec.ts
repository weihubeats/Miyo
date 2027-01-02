/**
 * Design System 规范回归测试（Professional Developer Workbench）。
 *
 * 静态解析 style.css 中的 Token，确保：
 * - 语义色板齐全（表面 / 文本 / 边框 / 交互态 / 状态 / 控件）；
 * - 深/浅基线与 6 个内置主题强调色的 WCAG AA 对比度（正文 4.5:1）；
 * - 圆角档在 4/6/8/12 体系内，间距走 4px 网格，字号有角色化 Token；
 * - 工作区面板默认无投影（只有 Modal / Popover / Drawer 保留层级阴影）；
 * - 禁止装饰性渐变令牌（update / projcard 不得出现 linear-gradient）。
 */
import { describe, expect, it } from 'vitest'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'

const css = readFileSync(join(process.cwd(), 'src/style.css'), 'utf8')

interface Rgb {
  r: number
  g: number
  b: number
}

function block(selector: string): Record<string, string> {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
  const m = new RegExp(`${escaped}\\s*\\{([\\s\\S]*?)\\n\\}`).exec(css)
  if (!m) throw new Error(`missing CSS block: ${selector}`)
  const out: Record<string, string> = {}
  for (const decl of m[1].matchAll(/--([\w-]+)\s*:\s*([^;]+);/g)) {
    out[decl[1]] = decl[2].trim().replace(/\s+/g, ' ')
  }
  return out
}

function hexToRgb(hex: string): Rgb | null {
  const m = /^#(?:([0-9a-f]{3})|([0-9a-f]{6}))$/i.exec(hex.trim())
  if (!m) return null
  if (m[1]) {
    return {
      r: parseInt(m[1][0] + m[1][0], 16),
      g: parseInt(m[1][1] + m[1][1], 16),
      b: parseInt(m[1][2] + m[1][2], 16),
    }
  }
  const n = parseInt(m[2], 16)
  return { r: (n >> 16) & 0xff, g: (n >> 8) & 0xff, b: n & 0xff }
}

function relativeLuminance({ r, g, b }: Rgb): number {
  const lin = (v: number): number => {
    const s = v / 255
    return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4)
  }
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

export function contrastRatio(fg: string, bg: string): number {
  const a = hexToRgb(fg)
  const b = hexToRgb(bg)
  if (!a || !b) throw new Error(`unsupported color pair: ${fg} / ${bg}`)
  const l1 = relativeLuminance(a)
  const l2 = relativeLuminance(b)
  return (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05)
}

const root = block(':root')
const light = block("[data-theme='light']")
const darkBase = { ...root }
const lightBase = { ...root, ...light }
const AA = 4.5

const builtinAccentOverrides: { id: string; base: 'dark' | 'light' }[] = [
  { id: 'ocean', base: 'dark' },
  { id: 'ocean-light', base: 'light' },
  { id: 'forest-dark', base: 'dark' },
  { id: 'forest', base: 'light' },
  { id: 'sand', base: 'light' },
  { id: 'lavender', base: 'light' },
]

describe('Design System · 色彩语义', () => {
  it('声明了 Professional Workbench 所需的完整语义 Token', () => {
    for (const key of [
      'bg-app',
      'bg-panel',
      'bg-card',
      'bg-elevated',
      'bg-code',
      'bg-hover',
      'bg-active',
      'bg-selected',
      'border',
      'border-strong',
      'text-1',
      'text-2',
      'text-3',
      'text-value',
      'accent',
      'accent-hover',
      'accent-tint',
      'primary',
      'focus-ring',
      'success',
      'warning',
      'danger',
      'info',
      'btn-bg',
      'btn-border',
      'input-bg',
      'input-border',
      'menu-bg',
      'card-bg',
      'modal-bg',
      'toolbar-border',
    ]) {
      expect(root[key], `--${key} 必须存在`).toBeTruthy()
    }
    expect(light['bg-app']).toBeTruthy()
    expect(light['text-1']).toBeTruthy()
  })

  it('深浅基线正文/辅助文字与状态色满足 WCAG AA', () => {
    for (const [name, base] of [
      ['dark', darkBase],
      ['light', lightBase],
    ] as const) {
      for (const surface of ['bg-app', 'bg-panel', 'bg-card']) {
        for (const text of ['text-1', 'text-2', 'text-3']) {
          expect(
            contrastRatio(base[text], base[surface]),
            `${name}: --${text} on --${surface}`,
          ).toBeGreaterThanOrEqual(AA)
        }
        for (const tone of ['success', 'warning', 'danger', 'info']) {
          expect(
            contrastRatio(base[tone], base[surface]),
            `${name}: --${tone} on --${surface}`,
          ).toBeGreaterThanOrEqual(AA)
        }
        expect(
          contrastRatio(base.accent, base[surface]),
          `${name}: --accent on --${surface}`,
        ).toBeGreaterThanOrEqual(AA)
      }
      // 实心主按钮：白字 vs --grad-primary 实底
      expect(
        contrastRatio('#ffffff', base['grad-primary']),
        `${name}: 主按钮白字对比度`,
      ).toBeGreaterThanOrEqual(AA)
    }
  })

  it('内置主题强调色在同基调表面上的对比度满足 AA（主题只换强调色）', () => {
    for (const { id, base } of builtinAccentOverrides) {
      const t = block(`[data-theme-id='${id}']`)
      expect(t.accent, `${id} 缺少 --accent`).toBeTruthy()
      // 主题块不得重塑中性表面（表面统一由 :root / light 提供）
      for (const surface of ['bg-app', 'bg-panel', 'bg-card', 'bg-elevated', 'bg-code', 'text-1']) {
        expect(t[surface], `${id} 不应覆盖中性表面 --${surface}`).toBeUndefined()
      }
      const surfaces = base === 'dark' ? darkBase : lightBase
      for (const surface of ['bg-app', 'bg-card']) {
        expect(
          contrastRatio(t.accent, surfaces[surface]),
          `${id}: accent on ${surface}`,
        ).toBeGreaterThanOrEqual(AA)
      }
      expect(
        contrastRatio('#ffffff', t['grad-primary']),
        `${id}: 主按钮白字对比度`,
      ).toBeGreaterThanOrEqual(AA)
    }
  })
})

describe('Design System · 形状与尺寸', () => {
  it('圆角体系收敛到 4 / 6 / 8 / 12（不再有 16px 面板大圆角）', () => {
    const expected: Record<string, string> = {
      'radius-sm': 'calc(4px + var(--radius-shift))',
      radius: 'calc(6px + var(--radius-shift))',
      'radius-md': 'calc(8px + var(--radius-shift))',
      'radius-lg': 'calc(8px + var(--radius-shift))',
      'radius-xl': 'calc(12px + var(--radius-shift))',
    }
    for (const [key, value] of Object.entries(expected)) {
      expect(root[key], `--${key}`).toBe(value)
    }
    expect(root['radius-pill']).toBeTruthy()
  })

  it('间距走 4px 网格（--density 仅缩放不改变倍率）', () => {
    for (let i = 1; i <= 6; i++) {
      expect(root[`sp-${i}`]).toBe(`calc(${i * 4}px * var(--density))`)
    }
  })

  it('控件高度阶梯 24 / 28 / 32 / 36 随密度缩放', () => {
    expect(root['h-xs']).toBe('calc(24px * var(--density))')
    expect(root['h-sm']).toBe('calc(28px * var(--density))')
    expect(root['h-md']).toBe('calc(32px * var(--density))')
    expect(root['h-lg']).toBe('calc(36px * var(--density))')
  })

  it('字号阶与字体角色 Token 齐全且用途固定', () => {
    const sizes: Record<string, string> = {
      'fs-2xxs': '10px',
      'fs-xxs': '11px',
      'fs-xs': '12px',
      'fs-sm': '13px',
      'fs-md': '14px',
      'fs-lg': '16px',
      'fs-xl': '20px',
    }
    for (const [key, value] of Object.entries(sizes)) expect(root[key]).toBe(value)
    expect(root['fs-page-title']).toBe('var(--fs-lg)')
    expect(root['fs-section-title']).toBe('var(--fs-md)')
    expect(root['fs-body']).toBe('var(--fs-sm)')
    expect(root['fs-aux']).toBe('var(--fs-xs)')
    expect(root['fs-caption']).toBe('var(--fs-xxs)')
    expect(root['lh-normal']).toBe('1.5')
    expect(root['fw-semibold']).toBe('600')
  })
})

describe('Design System · 边框、阴影与装饰约束', () => {
  it('工作区面板默认无投影（--card-shadow / --shadow-panel = none）', () => {
    expect(root['card-shadow']).toBe('none')
    expect(root['shadow-panel']).toBe('none')
    expect(root['projcard-shadow']).toBe('none')
    expect(root['projcard-hover-shadow']).toBe('none')
  })

  it('浮层保留层级阴影（Popup / Modal / Drawer 才有投影）', () => {
    for (const key of ['menu-shadow', 'modal-shadow', 'dialog-shadow', 'shadow-drawer']) {
      expect(root[key], `--${key}`).toBeTruthy()
      expect(root[key]).not.toBe('none')
    }
  })

  it('不再有装饰性渐变（项目卡 / 更新卡 / 主按钮均为实色）', () => {
    for (const [name, base] of [
      ['dark', root],
      ['light', light],
    ] as const) {
      expect(base['projcard-bg'], `${name} projcard-bg`).not.toContain('gradient')
      expect(base['update-card-bg'], `${name} update-card-bg`).not.toContain('gradient')
      expect(base['grad-primary'], `${name} grad-primary`).not.toContain('gradient')
      expect(base['projcard-hover-bg'], `${name} projcard-hover-bg`).not.toContain('gradient')
    }
  })

  it('三种视觉风格以独立 Token 拉开差异（studio / minimal / soft）', () => {
    const studio = block("[data-style='studio']")
    const minimal = block("[data-style='minimal']")
    const soft = block("[data-style='soft']")
    // Studio：实体卡片 + hairline 描边 + 低圆角 + 无阴影
    expect(studio['card-bg']).toBe('var(--bg-card)')
    expect(studio['card-border']).toBe('var(--border)')
    expect(studio['card-shadow']).toBe('none')
    // Minimal：透明卡片、无描边按钮/输入、扁平导航
    expect(minimal['card-bg']).toBe('transparent')
    expect(minimal['card-shadow']).toBe('none')
    expect(minimal['btn-bg']).toBe('transparent')
    expect(minimal['btn-border']).toBe('transparent')
    expect(minimal['input-bg']).toBe('var(--bg-code)')
    expect(minimal['toolbar-border']).toBe('transparent')
    expect(minimal['bg-panel']).toBe('var(--bg-app)')
    // Soft：适度圆角、轻量阴影、抬升控件表面（不混入 accent 染色）
    expect(soft['radius-shift']).toBe('2px')
    expect(soft['card-bg']).toBe('var(--bg-elevated)')
    expect(soft['card-shadow']).toBe('var(--shadow-sm)')
    expect(soft['btn-bg']).toBe('var(--bg-elevated)')
    expect(soft['btn-radius']).toBe('var(--radius-md)')
    expect(soft['input-radius']).toBe('var(--radius-md)')
    expect(soft['card-bg']).not.toContain('accent')
    // 三套风格在容器/按钮/输入/工具条上都必须存在差异
    expect(new Set([studio['card-border'], minimal['card-border'], soft['card-border']]).size).toBeGreaterThan(1)
  })

  it('密度 Token 独立于主题（--density 缩放顶栏 / 控件 / 行高）', () => {
    expect(root['topbar-h']).toBe('calc(44px * var(--density))')
    expect(root['row-h']).toBe('calc(28px * var(--density))')
    expect(root['row-h-lg']).toBe('calc(34px * var(--density))')
    for (const key of ['h-xs', 'h-sm', 'h-md', 'h-lg']) {
      expect(root[key]).toContain('var(--density)')
    }
  })

  it('自定义背景图模式有可读性遮罩 Token（深/浅成对）', () => {
    expect(root['bg-scrim']).toBeTruthy()
    expect(light['bg-scrim']).toBeTruthy()
  })
})
