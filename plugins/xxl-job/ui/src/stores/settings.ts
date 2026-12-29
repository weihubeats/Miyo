import { reactive } from 'vue'
import { sidecarRequest } from '../services/sidecar'
import { setLocale, type LocaleMode } from '../i18n'
import type { DashboardSettings, StorageGetData } from '../types'

const SETTINGS_KEY = 'xxl.ui.settings'

export const settings = reactive<DashboardSettings>({
  autoRefreshSec: 30,
  locale: 'auto',
})

export function applyLocale(): void {
  setLocale(settings.locale as LocaleMode)
}

export async function loadSettings(): Promise<void> {
  try {
    const data = await sidecarRequest<StorageGetData>('storage.get', { key: SETTINGS_KEY })
    const value = data.value as Partial<DashboardSettings> | null
    if (value && typeof value === 'object') {
      if (typeof value.autoRefreshSec === 'number') {
        settings.autoRefreshSec = [0, 15, 30, 60].includes(value.autoRefreshSec)
          ? value.autoRefreshSec
          : 30
      }
      if (value.locale === 'auto' || value.locale === 'zh' || value.locale === 'en') {
        settings.locale = value.locale
      }
    }
  } catch {
    // 首次启动或 Sidecar 尚未就绪时使用默认设置。
  }
  applyLocale()
}

export async function saveSettings(next: DashboardSettings): Promise<void> {
  try {
    await sidecarRequest('storage.set', {
      key: SETTINGS_KEY,
      value: {
        autoRefreshSec: next.autoRefreshSec,
        locale: next.locale,
      },
    })
    settings.autoRefreshSec = next.autoRefreshSec
    settings.locale = next.locale
    applyLocale()
  } catch (err) {
    throw err instanceof Error ? err : new Error(String(err))
  }
}
