/**
 * 将 Vite 产出的入口 HTML 内联成单文件，写入插件根目录 index.html。
 *
 * Miyo 的第三方 UI 插件通过 Blob URL 加载入口 HTML，无法相对引用包内资源，
 * 因此入口必须自包含 JS/CSS。产物上限 5 MiB 由宿主 plugin_read_asset 强制执行。
 */
import fs from 'node:fs/promises'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const here = path.dirname(fileURLToPath(import.meta.url))
const distDir = path.resolve(here, '../dist')
const target = path.resolve(here, '../../index.html')

let html = await fs.readFile(path.join(distDir, 'index.html'), 'utf8')

const cssLink = html.match(/<link[^>]+rel="stylesheet"[^>]+href="([^"]+)"[^>]*>/i)
if (cssLink) {
  const cssPath = path.resolve(distDir, cssLink[1].replace(/^\.?\//, ''))
  const css = await fs.readFile(cssPath, 'utf8')
  html = html.replace(cssLink[0], () => `<style>\n${css}\n</style>`)
}

const scriptTag = html.match(/<script[^>]+src="([^"]+\.js)"[^>]*><\/script>/i)
if (!scriptTag) {
  throw new Error('未找到入口脚本，Vite 产物格式可能已变化')
}
const jsPath = path.resolve(distDir, scriptTag[1].replace(/^\.?\//, ''))
const js = await fs.readFile(jsPath, 'utf8')
// 必须用函数替换：打包产物可能含 `$&` / `$'` 等字符串，直接传 replacement 会被
// String.replace 当成特殊替换模式，把 HTML 片段反向插入 JS。
html = html.replace(
  scriptTag[0],
  () => `<script type="module">\n${js.replace(/<\/script/gi, '<\\/script')}\n</script>`,
)

// 单入口构建留下的 modulepreload（如果有）指向将被删除的文件，一并移除。
html = html.replace(/<link[^>]+rel="modulepreload"[^>]*>/gi, '')

await fs.writeFile(target, html, 'utf8')
await fs.rm(path.join(distDir, 'assets'), { recursive: true, force: true })

const bytes = Buffer.byteLength(html, 'utf8')
if (bytes > 5 * 1024 * 1024) {
  throw new Error(`单文件入口超过 5 MiB 上限：${bytes} 字节`)
}
console.log(`[kafka-plugin-ui] 已生成 ${target}（${(bytes / 1024).toFixed(1)} KiB）`)
