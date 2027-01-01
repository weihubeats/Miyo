import type { IconName } from '@/components/ui/Icon.vue'
import type { MarketCardItem } from './marketTypes'

const KNOWN_ICONS = new Set<IconName>([
  'terminal',
  'beaker',
  'globe',
  'zap',
  'plug',
  'package',
  'server',
  'gauge',
  'code',
  'settings',
  'history',
  'layout-grid',
  'clock',
  'network',
  'shield',
  'key',
  'list',
  'search',
  'monitor',
])

const CATEGORY_ICONS: Record<string, IconName> = {
  debuggers: 'terminal',
  messaging: 'network',
  scheduling: 'clock',
  tools: 'settings',
  examples: 'beaker',
}

const IMAGE_DATA_URI = /^data:image\/(?:png|jpe?g|webp|gif|svg\+xml);base64,[a-z0-9+/]+=*$/i

export interface MarketIcon {
  image: string | null
  name: IconName
}

export function resolveMarketIcon(item: MarketCardItem | null | undefined): MarketIcon {
  const raw = (item?.entry.icon ?? item?.catalogEntry?.manifest.icon ?? '').trim()
  if (IMAGE_DATA_URI.test(raw)) {
    return { image: raw, name: 'package' }
  }
  if (KNOWN_ICONS.has(raw as IconName)) {
    return { image: null, name: raw as IconName }
  }
  const category = item?.entry.category
  return { image: null, name: (category && CATEGORY_ICONS[category]) || 'package' }
}
