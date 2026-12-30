import type { MessageKey } from '../i18n'
import type { ExecutorDetail, ExecutorRecord } from '../types'

export type ExecutorMode = 'auto' | 'manual'
export type ExecutorModeFilter = 'all' | ExecutorMode
export type ExecutorStatusFilter =
  | 'all'
  | 'online'
  | 'offline'
  | 'manualConfigured'
  | 'manualUnconfigured'

export interface ExecutorStatusView {
  key: MessageKey
  cls: string
}

export function executorMode(value: unknown): ExecutorMode {
  return Number(value ?? 0) === 1 ? 'manual' : 'auto'
}

export function splitConfiguredAddresses(value: unknown): string[] {
  if (typeof value !== 'string') return []
  return value
    .split(',')
    .map((item) => item.trim())
    .filter((item) => item.length > 0)
}

export function listRegistryNodes(record: ExecutorRecord): string[] {
  if (executorMode(record.addressType) === 'manual') return []
  if (!Array.isArray(record.registryList)) return []
  return record.registryList.filter(
    (item): item is string => typeof item === 'string' && item.length > 0,
  )
}

export function listConfiguredAddresses(record: ExecutorRecord): string[] {
  return splitConfiguredAddresses(record.addressList)
}

export function statusView(
  manual: boolean,
  onlineNodeCount: number,
  addressCount: number,
): ExecutorStatusView {
  if (manual) {
    return addressCount > 0
      ? { key: 'executors.statusManual', cls: 'status status--muted' }
      : { key: 'executors.statusUnconfigured', cls: 'status status--failed' }
  }
  return onlineNodeCount > 0
    ? { key: 'executors.statusOnline', cls: 'status status--success' }
    : { key: 'executors.statusOffline', cls: 'status status--failed' }
}

export function recordStatusView(record: ExecutorRecord): ExecutorStatusView {
  return statusView(
    executorMode(record.addressType) === 'manual',
    listRegistryNodes(record).length,
    listConfiguredAddresses(record).length,
  )
}

export function detailStatusView(detail: ExecutorDetail): ExecutorStatusView {
  return statusView(
    executorMode(detail.address_type) === 'manual',
    detail.registry_nodes?.length ?? 0,
    detail.configured_addresses?.length ?? 0,
  )
}

export function matchesExecutorFilters(
  record: ExecutorRecord,
  modeFilter: ExecutorModeFilter,
  statusFilter: ExecutorStatusFilter,
): boolean {
  const mode = executorMode(record.addressType)
  if (modeFilter !== 'all' && mode !== modeFilter) return false
  if (statusFilter === 'all') return true

  const manual = mode === 'manual'
  const onlineNodes = listRegistryNodes(record).length
  const addresses = listConfiguredAddresses(record).length
  if (statusFilter === 'online') return !manual && onlineNodes > 0
  if (statusFilter === 'offline') return !manual && onlineNodes === 0
  if (statusFilter === 'manualConfigured') return manual && addresses > 0
  return manual && addresses === 0
}

export function hasAccessToken(detail: ExecutorDetail | null): boolean {
  const token = detail?.access_token
  if (typeof token !== 'string') return false
  return token.trim().length > 0
}
