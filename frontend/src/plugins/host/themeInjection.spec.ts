/** 插件 iframe 宿主主题注入回归：opaque origin 下由宿主下发深浅基调，避免跟随系统误判为浅色。 */
import { describe, expect, it } from 'vitest'
import { injectHostTheme } from './themeInjection'

describe('injectHostTheme', () => {
  const html = '<!DOCTYPE html>\n<html lang="zh-CN"><head><title>Kafka</title></head></html>'

  it('按宿主基调注入 data-host-theme 与默认风格', () => {
    expect(injectHostTheme(html, 'dark')).toContain('<html lang="zh-CN" data-host-theme="dark" data-host-style="studio">')
    expect(injectHostTheme(html, 'light')).toContain('<html lang="zh-CN" data-host-theme="light" data-host-style="studio">')
  })

  it('同步宿主视觉风格且重复注入幂等', () => {
    expect(injectHostTheme(html, 'dark', 'soft')).toContain('data-host-style="soft"')
    const once = injectHostTheme(html, 'light', 'minimal')
    const twice = injectHostTheme(once, 'dark', 'soft')
    expect(twice.match(/data-host-style/g)).toHaveLength(1)
    expect(twice).toContain('data-host-style="soft"')
  })

  it('重复注入幂等：替换旧值而不叠加', () => {
    const once = injectHostTheme(html, 'light')
    const twice = injectHostTheme(once, 'dark')
    expect(twice.match(/data-host-theme/g)).toHaveLength(1)
    expect(twice).toContain('data-host-theme="dark"')
  })

  it('缺少 html 标签时原样返回', () => {
    expect(injectHostTheme('<div>partial</div>', 'dark')).toBe('<div>partial</div>')
  })
})
