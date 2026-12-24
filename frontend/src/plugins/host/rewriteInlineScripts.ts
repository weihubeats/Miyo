/**
 * 把插件入口 HTML 的内联脚本改写为 `data:` 外链脚本。
 *
 * 背景：插件页面通过宿主读取全文 → Blob URL → `sandbox="allow-scripts"` iframe
 * 加载，Blob URL 会继承宿主 CSP（`script-src 'self' data:`，不含 `'unsafe-inline'`）。
 * Vite 单文件插件产物把全部 JS 内联在 `<script type="module">…</script>` 中，
 * 会被 CSP 直接拒绝执行，导致 Vue 无法挂载、页面白屏（正式版远程安装必现，
 * dev 模式下 Vite dev server 不注入宿主 CSP 所以不可见）。
 *
 * 将内联脚本内容以 base64 `data:text/javascript;base64,…` 放进 `src` 属性：
 * - 保持单文件自包含与沙箱 opaque origin 隔离不变；
 * - 无需放宽 `'unsafe-inline'`，宿主仍禁止裸内联脚本注入；
 * - `data:` 外链脚本已由 CSP `script-src 'self' data:` 显式放行。
 */
export function rewriteInlineScripts(html: string): string {
  return html.replace(
    /(<script\b([^>]*)>)([\s\S]*?)(<\/script>)/gi,
    (full, openTag: string, attrs: string, code: string, closeTag: string) => {
      // 已有 src（外链或已改写过）、空脚本都原样保留，保证幂等。
      if (/\bsrc\s*=/i.test(attrs) || !code.trim()) return full
      const typeMatch = attrs.match(/\btype\s*=\s*(["']?)([^"'\s>]+)\1/i)
      const type = (typeMatch?.[2] ?? 'text/javascript').toLowerCase()
      // 非可执行 JS（importmap / application/json 等）不动。
      if (
        type !== 'text/javascript' &&
        type !== 'application/javascript' &&
        type !== 'module'
      ) {
        return full
      }
      const src = `data:text/javascript;base64,${utf8ToBase64(code)}`
      return `${openTag.slice(0, -1)} src="${src}">${closeTag}`
    },
  )
}

/** UTF-8 字符串 → base64（插件脚本含中文，不能直接 btoa 非 ASCII 字符）。 */
function utf8ToBase64(text: string): string {
  const bytes = new TextEncoder().encode(text)
  const chunk = 0x8000
  let binary = ''
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunk))
  }
  return btoa(binary)
}
