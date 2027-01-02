/**
 * 公共 UI 组件交互品质回归（静态契约）：
 * 按钮层级 / 输入框状态 / 浮层滚动与三段结构 / 键盘焦点可见性。
 * 这些规则是跨页面统一的基线，防止后续局部样式回退。
 */
import { describe, expect, it } from 'vitest'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'

const root = join(process.cwd(), 'src')
const css = readFileSync(join(root, 'style.css'), 'utf8')

function has(file: string, needle: string): boolean {
  return readFileSync(join(root, file), 'utf8').includes(needle)
}

describe('公共按钮层级', () => {
  it('全局按钮具备 primary / secondary / ghost / danger / danger-solid / sm / loading 契约', () => {
    for (const cls of [
      '.miyo-btn {',
      '.miyo-btn-primary',
      '.miyo-btn-danger',
      '.miyo-btn-danger-solid',
      '.miyo-btn-ghost',
      '.miyo-btn-sm',
      '.miyo-btn.is-loading',
    ]) {
      expect(css).toContain(cls)
    }
  })

  it('按钮存在 focus-visible、disabled 与 active 三态，并禁用渐变', () => {
    expect(css).toContain('.miyo-btn:hover:not(:disabled)')
    expect(css).toContain('.miyo-btn:active:not(:disabled)')
    expect(css).toContain('.miyo-btn:focus-visible')
    expect(css).toContain('.miyo-btn:disabled')
    // 主按钮使用令牌色，不允许出现 linear-gradient
    const primaryBlock = css.slice(css.indexOf('.miyo-btn-primary {'), css.indexOf('.miyo-btn-send {'))
    expect(primaryBlock).not.toContain('linear-gradient')
  })

  it('loading 态由伪元素渲染旋转环，不改变按钮 DOM / 宽度契约', () => {
    expect(css).toContain('.miyo-btn.is-loading::before')
    expect(css).toContain('animation: miyo-spin')
  })
})

describe('公共输入组件状态', () => {
  it('miyo-input / miyo-textarea / miyo-select 具备 hover、focus、disabled 三态', () => {
    expect(css).toContain('.miyo-input:hover:not(:disabled):not(:focus)')
    expect(css).toContain('.miyo-input:focus')
    expect(css).toContain('.miyo-input:disabled')
    expect(css).toContain('.miyo-select:hover:not(:disabled):not(:focus)')
    expect(css).toContain('.miyo-select:focus')
  })

  it('输入高度锚定控件阶梯（--h-md / --h-sm），错误态有独立描边', () => {
    expect(css).toContain('height: var(--h-md);')
    expect(css).toContain('.miyo-input.miyo-input-error')
    expect(css).toContain('--input-border-hover')
  })
})

describe('浮层（Modal / Drawer）', () => {
  it('Modal 头部与底部不参与收缩，内容区可独立滚动', () => {
    const modal = readFileSync(join(root, 'components/ui/Modal.vue'), 'utf8')
    expect(modal).toContain('max-height: min(84vh, calc(100dvh - 48px))')
    expect(modal).toContain('overscroll-behavior: contain')
    const head = modal.slice(modal.indexOf('.m-head {'), modal.indexOf('.m-title {'))
    expect(head).toContain('flex: none')
    const foot = modal.slice(modal.indexOf('.m-foot {'), modal.indexOf('.m-enter-active'))
    expect(foot).toContain('flex: none')
    const body = modal.slice(modal.indexOf('.m-body {'), modal.indexOf('.m-foot {'))
    expect(body).toContain('min-height: 0')
  })

  it('Drawer 内容区独立滚动且标题溢出省略', () => {
    const drawer = readFileSync(join(root, 'components/ui/Drawer.vue'), 'utf8')
    expect(drawer).toContain('overscroll-behavior: contain')
    expect(drawer).toContain('text-overflow: ellipsis')
  })
})

describe('Tabs / Menu / 开发者组件键盘可见性', () => {
  it('Tabs 选中项有 2px 下划线与 focus-visible', () => {
    expect(has('components/ui/Tabs.vue', '.tab:focus-visible')).toBe(true)
    expect(has('components/ui/Tabs.vue', 'border-bottom: 1px solid var(--border)')).toBe(true)
    const tabs = readFileSync(join(root, 'components/ui/Tabs.vue'), 'utf8')
    const active = tabs.slice(tabs.indexOf('.tab.active::after'), tabs.indexOf('.tab:disabled'))
    expect(active).toContain('height: 2px')
    expect(active).toContain('background: var(--accent)')
  })

  it('Menu 键盘当前项与 hover 区分，并提供 focus-visible', () => {
    const menu = readFileSync(join(root, 'components/ui/Menu.vue'), 'utf8')
    expect(menu).toContain('.miyo-menu-item.active')
    expect(menu).toContain('box-shadow: inset 0 0 0 1px var(--border-strong)')
    expect(menu).toContain('.miyo-menu-item:focus-visible')
  })

  it('FindBar / KeyValueTable / JsonTree / SearchInput 具备焦点环', () => {
    expect(has('components/ui/FindBar.vue', '.findbar-btn:focus-visible')).toBe(true)
    expect(has('components/ui/KeyValueTable.vue', '.kvt-search:focus-within')).toBe(true)
    expect(has('components/ui/JsonTree.vue', '.jt-toggle:focus-visible')).toBe(true)
    expect(has('components/ui/SearchInput.vue', '.si-clear:focus-visible')).toBe(true)
  })
})
