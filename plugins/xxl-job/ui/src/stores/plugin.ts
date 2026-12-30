import { computed, reactive } from 'vue'
import {
  refreshSidecarHealth,
  restartSidecar,
  sidecarRequest,
  sidecarRuntime,
  startSidecarMonitor,
} from '../services/sidecar'
import type { StorageKeysData, StorageGetData } from '../types'
import { loadSettings } from './settings'
import { loadAuditRecords } from './audit'

export const storageKeys = reactive<string[]>([])
export const storageDraftKey = reactive({ value: 'xxl.ui.prefs' })
export const storageDraftValue = reactive({ value: '{\n  "pageSize": 20\n}' })
export const storageMessage = reactive({ value: '' })
export const storageBusy = reactive({ value: false })

export const sidecarPhaseLabel = computed(() => {
  switch (sidecarRuntime.value?.phase) {
    case 'running':
      return '运行中'
    case 'starting':
      return '启动中'
    case 'restarting':
      return '重启中'
    case 'stopped':
      return '已停止'
    case 'error':
      return '异常'
    default:
      return '等待 Sidecar'
  }
})

export async function bootPlugin(): Promise<void> {
  await startSidecarMonitor()
  await loadSettings()
  await loadAuditRecords()
  await loadStorageKeys()
}

export async function reloadHealth(): Promise<void> {
  await refreshSidecarHealth()
}

export async function restart(): Promise<void> {
  await restartSidecar()
  await loadStorageKeys()
}

export async function loadStorageKeys(): Promise<void> {
  try {
    const data = await sidecarRequest<StorageKeysData>('storage.keys')
    storageKeys.splice(0, storageKeys.length, ...data.keys)
  } catch {
    storageKeys.splice(0, storageKeys.length)
  }
}

export async function saveStorageValue(): Promise<void> {
  storageBusy.value = true
  storageMessage.value = ''
  try {
    let parsed: unknown
    try {
      parsed = JSON.parse(storageDraftValue.value)
    } catch {
      throw new Error('值必须是合法 JSON')
    }
    await sidecarRequest('storage.set', {
      key: storageDraftKey.value,
      value: parsed,
    })
    storageMessage.value = `已保存 ${storageDraftKey.value}`
    await loadStorageKeys()
  } catch (err) {
    storageMessage.value = err instanceof Error ? err.message : String(err)
  } finally {
    storageBusy.value = false
  }
}

export async function readStorageValue(key: string): Promise<void> {
  storageBusy.value = true
  storageMessage.value = ''
  try {
    const data = await sidecarRequest<StorageGetData>('storage.get', { key })
    storageDraftKey.value = data.key
    storageDraftValue.value = JSON.stringify(data.value ?? null, null, 2)
    storageMessage.value = data.value === undefined || data.value === null ? '键不存在' : '已读取'
  } catch (err) {
    storageMessage.value = err instanceof Error ? err.message : String(err)
  } finally {
    storageBusy.value = false
  }
}

export async function deleteStorageValue(key: string): Promise<void> {
  storageBusy.value = true
  storageMessage.value = ''
  try {
    await sidecarRequest('storage.delete', { key })
    storageMessage.value = `已删除 ${key}`
    await loadStorageKeys()
  } catch (err) {
    storageMessage.value = err instanceof Error ? err.message : String(err)
  } finally {
    storageBusy.value = false
  }
}
