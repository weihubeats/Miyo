import type { MarketEntryView } from '@/types/generated/MarketEntryView'
import type { PluginCatalogView } from '@/types/generated/PluginCatalogView'

/** 市场列表渲染模型：索引条目 + 是否命中内置目录 + 兼容性/平台可用性。 */
export interface MarketCardItem {
  entry: MarketEntryView
  catalogEntry: PluginCatalogView | null
  installed: boolean
  compatible: boolean
  platformSupported: boolean
  downloadUrl: string
  /** 命中内置目录 = 随应用内置；否则为独立发布的插件。 */
  builtin: boolean
}
