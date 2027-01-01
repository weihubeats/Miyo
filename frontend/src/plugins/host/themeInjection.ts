/**
 * 把宿主生效深浅基调注入插件入口 HTML。
 *
 * 插件 iframe 是 `sandbox="allow-scripts"` 的 opaque origin，无法读取宿主 CSS
 * 变量或 `prefers-color-scheme` 也不跟随宿主主题；由宿主在入口 `<html>` 上注入
 * `data-host-theme`，插件「跟随系统」时以此为准，避免宿主深色时插件误判浅色。
 */
export type HostThemeStyle = 'studio' | 'minimal' | 'soft'

export function injectHostTheme(html: string, mode: 'dark' | 'light', style: HostThemeStyle = 'studio'): string {
  if (!/<html\b[^>]*>/i.test(html)) return html
  return html.replace(/<html\b([^>]*)>/i, (_match, attrs: string) => {
    const cleaned = attrs
      .replace(/\s*data-host-theme\s*=\s*["'][^"']*["']/gi, '')
      .replace(/\s*data-host-style\s*=\s*["'][^"']*["']/gi, '')
    return `<html${cleaned} data-host-theme="${mode}" data-host-style="${style}">`
  })
}
