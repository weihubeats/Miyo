/** CSP 兼容改写回归：内联脚本改 data: 外链，避免 Blob iframe 白屏。 */
import { describe, expect, it } from 'vitest'
import { rewriteInlineScripts } from './rewriteInlineScripts'

describe('rewriteInlineScripts', () => {
  it('把 type=module 内联脚本改写成 data:text/javascript;base64 外链', () => {
    const html = '<!DOCTYPE html><html><head><script type="module">console.log("中文")</script></head></html>'
    const out = rewriteInlineScripts(html)
    expect(out).toMatch(/<script type="module" src="data:text\/javascript;base64,[A-Za-z0-9+/=]+"><\/script>/)
    const b64 = out.match(/base64,([A-Za-z0-9+/=]+)/)?.[1] ?? ''
    const decoded = new TextDecoder().decode(Uint8Array.from(atob(b64), (c) => c.charCodeAt(0)))
    expect(decoded).toBe('console.log("中文")')
    expect(out).not.toContain('console.log("中文")</script>')
  })

  it('保留已有 src 的外链脚本与空脚本，重复调用幂等', () => {
    const html = '<script src="https://example.com/a.js"></script><script type="module"></script><script type="module">let x=1</script>'
    const once = rewriteInlineScripts(html)
    expect(once).toContain('<script src="https://example.com/a.js"></script>')
    expect(once).toContain('<script type="module"></script>')
    expect(rewriteInlineScripts(once)).toBe(once)
  })

  it('非 JS 类型脚本（importmap / json）不动', () => {
    const html = '<script type="application/json">{"a":1}</script><script type="importmap">{}</script>'
    expect(rewriteInlineScripts(html)).toBe(html)
  })

  it('普通无 type 内联脚本也转为 data 外链', () => {
    const html = '<script>window.x = 1;</script>'
    const out = rewriteInlineScripts(html)
    expect(out).toMatch(/^<script src="data:text\/javascript;base64,[A-Za-z0-9+/=]+"><\/script>$/)
  })

  it('不改动无内联脚本的 HTML', () => {
    const html = '<!DOCTYPE html><html><body><div id="app"></div></body></html>'
    expect(rewriteInlineScripts(html)).toBe(html)
  })
})
