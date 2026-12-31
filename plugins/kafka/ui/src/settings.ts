import { reactive } from 'vue'
import { callHost, onHostTheme } from './rpc'

export type ThemeMode = 'system' | 'light' | 'dark'
export type MessageFormat = 'json' | 'text' | 'raw'

export interface KafkaSettings {
  theme: ThemeMode
  defaultFormat: MessageFormat
  maxMessages: number
  autoRefresh: boolean
  /** 危险 Topic 管理操作开关：默认关闭，仅显式开启后 UI 才允许创建/修改/删除。 */
  adminUnlocked: boolean
}

const STORAGE_KEY = 'kafka.settings.v1'

const DEFAULTS: KafkaSettings = {
  theme: 'system',
  defaultFormat: 'json',
  maxMessages: 2000,
  autoRefresh: false,
  adminUnlocked: false,
}

export const settings = reactive<KafkaSettings>({ ...DEFAULTS })

export const storageState = reactive({
  loaded: false,
  error: '',
  saving: false,
  savedAt: '',
})

function isTheme(value: unknown): value is ThemeMode {
  return value === 'system' || value === 'light' || value === 'dark'
}

function isFormat(value: unknown): value is MessageFormat {
  return value === 'json' || value === 'text' || value === 'raw'
}

function normalize(raw: unknown): KafkaSettings {
  const value = (raw && typeof raw === 'object' ? raw : {}) as Partial<KafkaSettings>
  return {
    theme: isTheme(value.theme) ? value.theme : DEFAULTS.theme,
    defaultFormat: isFormat(value.defaultFormat) ? value.defaultFormat : DEFAULTS.defaultFormat,
    maxMessages:
      typeof value.maxMessages === 'number' && Number.isFinite(value.maxMessages)
        ? Math.min(50_000, Math.max(100, Math.round(value.maxMessages)))
        : DEFAULTS.maxMessages,
    autoRefresh: value.autoRefresh === true,
    adminUnlocked: value.adminUnlocked === true,
  }
}

/**
 * 宿主生效深浅基调（由宿主在 iframe 入口注入 data-host-theme，并经 evt 帧实时同步）。
 * iframe 是 opaque origin，prefers-color-scheme 在宿主深色时仍可能报告浅色，
 * 因此「跟随系统」以宿主基调为准，默认深色（与 Miyo 默认主题一致）。
 */
let hostTheme: 'dark' | 'light' = 'dark'
const injected = document.documentElement.getAttribute('data-host-theme')
if (injected === 'light' || injected === 'dark') hostTheme = injected

/** 应用 iframe 内部主题；系统模式跟随宿主基调，默认深色。 */
export function applyTheme(mode: ThemeMode): void {
  const root = document.documentElement
  root.dataset.theme = mode === 'system' ? hostTheme : mode
}

let hostStyle: 'studio' | 'minimal' | 'soft' = 'studio'
const injectedStyle = document.documentElement.getAttribute('data-host-style')
if (injectedStyle === 'studio' || injectedStyle === 'minimal' || injectedStyle === 'soft') {
  hostStyle = injectedStyle
  document.documentElement.dataset.hostStyle = hostStyle
}

onHostTheme((mode, style) => {
  hostTheme = mode
  if (style) {
    hostStyle = style
    document.documentElement.dataset.hostStyle = hostStyle
  }
  applyTheme(settings.theme)
})

export async function loadSettings(): Promise<void> {
  try {
    const raw = await callHost<unknown | null>('storage.get', { key: STORAGE_KEY })
    Object.assign(settings, normalize(raw))
    storageState.error = ''
  } catch (err) {
    storageState.error = err instanceof Error ? err.message : String(err)
  } finally {
    storageState.loaded = true
  }
}

export async function saveSettings(): Promise<boolean> {
  storageState.saving = true
  try {
    const payload: KafkaSettings = normalize({ ...settings })
    await callHost('storage.set', { key: STORAGE_KEY, value: payload })
    Object.assign(settings, payload)
    storageState.error = ''
    storageState.savedAt = new Date().toLocaleTimeString()
    return true
  } catch (err) {
    storageState.error = err instanceof Error ? err.message : String(err)
    return false
  } finally {
    storageState.saving = false
  }
}
