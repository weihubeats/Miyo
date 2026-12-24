/**
 * 市场索引下载地址解析：平台包优先（downloads[hostPlatform]），否则回退
 * 平台无关的 download_url。宿主平台键由后端 `plugin_market_index` 下发
 * （与 manifest.platforms 同口径），前端不自行猜测架构。
 */

export interface MarketDownloadEntry {
  download_url: string
  downloads?: Record<string, string> | null
}

/** 解析当前平台的下载地址；无可用地址返回空串。 */
export function resolveMarketDownloadUrl(
  entry: MarketDownloadEntry,
  hostPlatform: string,
): string {
  const byPlatform = entry.downloads?.[hostPlatform]?.trim()
  if (byPlatform) return byPlatform
  return entry.download_url.trim()
}

/** 平台是否可用：无 downloads 映射（平台无关插件）恒可；有映射则须命中或有回退地址。 */
export function isMarketPlatformSupported(
  entry: MarketDownloadEntry,
  hostPlatform: string,
): boolean {
  if (!entry.downloads || Object.keys(entry.downloads).length === 0) return true
  return resolveMarketDownloadUrl(entry, hostPlatform).length > 0
}
