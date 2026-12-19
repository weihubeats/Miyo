/**
 * 插件入口 HTML 的内存缓存与预取。
 *
 * 外部 UI 插件的入口是自包含单文件（Kafka UI 约 335 KiB），每次进入插件路由
 * 都经 `plugin_read_asset` 通过 Tauri IPC 读取全文；在 WKWebView 上这一步
 * 会阻塞宿主「正在加载插件页面…」态。插件激活后立即预取入口，并按插件版本 /
 * 更新时间 / 完整性摘要缓存，后续打开路由直接复用，不再重复走 IPC。
 */
import { invoke } from '@tauri-apps/api/core'
import type { PluginView } from '@/types/generated/PluginView'
import { tFallback } from '@/stores/locale'

const IPC_PREFIX = 'plugin:miyo|'
const MAX_CACHED_ENTRIES = 16
const cache = new Map<string, string>()
const inflight = new Map<string, Promise<string>>()

function cacheKey(view: PluginView): string {
  return [view.id, view.version, view.updated_at, view.integrity ?? '', view.install_path ?? ''].join('|')
}

function remember(key: string, html: string): void {
  if (cache.has(key)) cache.delete(key)
  cache.set(key, html)
  while (cache.size > MAX_CACHED_ENTRIES) {
    const oldest = cache.keys().next().value
    if (oldest === undefined) break
    cache.delete(oldest)
  }
}

/** 读取插件入口 HTML；同一插件版本并发调用共享同一个 IPC 请求。 */
export function loadPluginEntry(view: PluginView): Promise<string> {
  if (!view.install_path) {
    return Promise.reject(
      new Error(`PLUGIN_NO_INSTALL_PATH: ${tFallback('plugins.host.noInstallPath')}`),
    )
  }
  const key = cacheKey(view)
  const cached = cache.get(key)
  if (cached !== undefined) {
    // 刷新 LRU 顺序：最近使用过的条目移到最后。
    cache.delete(key)
    cache.set(key, cached)
    return Promise.resolve(cached)
  }
  const pending = inflight.get(key)
  if (pending) return pending
  const entryFile = view.manifest.entry ?? 'index.html'
  const request = invoke<string>(`${IPC_PREFIX}plugin_read_asset`, {
    id: view.id,
    relPath: entryFile,
  })
    .then((html) => {
      remember(key, html)
      return html
    })
    .finally(() => {
      inflight.delete(key)
    })
  inflight.set(key, request)
  return request
}

/** 当前版本是否已有入口缓存（测试 / 调试用）。 */
export function isPluginEntryCached(view: PluginView): boolean {
  return cache.has(cacheKey(view))
}

/** 激活后后台预取；失败不进入插件错误态，真正打开路由时会重试并展示错误。 */
export function preloadPluginEntry(view: PluginView): void {
  if (!view.enabled || !view.install_path) return
  if (!((view.kind === 'ui' || view.kind === 'ui-sidecar') && view.manifest.entry)) return
  if (isPluginEntryCached(view)) return
  void loadPluginEntry(view).catch(() => undefined)
}

/** 测试用：清空入口缓存与在途请求记录。 */
export function clearPluginEntryCache(): void {
  cache.clear()
  inflight.clear()
}
