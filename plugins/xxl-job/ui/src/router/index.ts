import { reactive } from 'vue'
import type { MessageKey } from '../i18n'

export type ViewId =
  | 'dashboard'
  | 'tasks'
  | 'glue'
  | 'cron'
  | 'executors'
  | 'logs'
  | 'diagnosis'
  | 'instances'
  | 'status'
  | 'storage'
  | 'settings'
  | 'audit'

export type ViewGroup = 'workspace' | 'scheduling' | 'system'

export interface ViewDefinition {
  id: ViewId
  labelKey: MessageKey
  descKey: MessageKey
  icon: string
  group: ViewGroup
}

export const views: ViewDefinition[] = [
  { id: 'dashboard', labelKey: 'nav.dashboard', descKey: 'nav.dashboardDesc', icon: 'dashboard', group: 'workspace' },
  { id: 'tasks', labelKey: 'nav.tasks', descKey: 'nav.tasksDesc', icon: 'tasks', group: 'scheduling' },
  { id: 'glue', labelKey: 'nav.glue', descKey: 'nav.glueDesc', icon: 'code', group: 'scheduling' },
  { id: 'cron', labelKey: 'nav.cron', descKey: 'nav.cronDesc', icon: 'cron', group: 'scheduling' },
  { id: 'executors', labelKey: 'nav.executors', descKey: 'nav.executorsDesc', icon: 'server', group: 'scheduling' },
  { id: 'logs', labelKey: 'nav.logs', descKey: 'nav.logsDesc', icon: 'logs', group: 'scheduling' },
  { id: 'diagnosis', labelKey: 'nav.diagnosis', descKey: 'nav.diagnosisDesc', icon: 'shield', group: 'scheduling' },
  { id: 'instances', labelKey: 'nav.instances', descKey: 'nav.instancesDesc', icon: 'instances', group: 'system' },
  { id: 'status', labelKey: 'nav.status', descKey: 'nav.statusDesc', icon: 'activity', group: 'system' },
  { id: 'storage', labelKey: 'nav.storage', descKey: 'nav.storageDesc', icon: 'storage', group: 'system' },
  { id: 'audit', labelKey: 'nav.audit', descKey: 'nav.auditDesc', icon: 'shield', group: 'system' },
  { id: 'settings', labelKey: 'common.settings', descKey: 'nav.settingsDesc', icon: 'settings', group: 'system' },
]

export const routerState = reactive<{
  current: ViewId
  params: Record<string, string | number | boolean>
}>({
  current: 'dashboard',
  params: {},
})

type NavigationBlocker = (
  target: ViewId,
  params: Record<string, string | number | boolean>,
) => boolean

let navigationBlocker: NavigationBlocker | null = null

export function setNavigationBlocker(blocker: NavigationBlocker | null): void {
  navigationBlocker = blocker
}

export function navigate(
  id: ViewId,
  params: Record<string, string | number | boolean> = {},
): void {
  const changing = id !== routerState.current || Object.keys(params).length > 0
  if (changing && navigationBlocker && !navigationBlocker(id, params)) return
  routerState.current = id
  routerState.params = { ...params }
}
