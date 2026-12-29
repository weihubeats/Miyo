import { reactive } from 'vue'
import type { MessageKey } from '../i18n'

export type ViewId =
  | 'dashboard'
  | 'tasks'
  | 'glue'
  | 'cron'
  | 'executors'
  | 'logs'
  | 'instances'
  | 'status'
  | 'storage'
  | 'settings'

export interface ViewDefinition {
  id: ViewId
  labelKey: MessageKey
  descKey: MessageKey
}

export const views: ViewDefinition[] = [
  { id: 'dashboard', labelKey: 'nav.dashboard', descKey: 'nav.dashboardDesc' },
  { id: 'tasks', labelKey: 'nav.tasks', descKey: 'nav.tasksDesc' },
  { id: 'glue', labelKey: 'nav.glue', descKey: 'nav.glueDesc' },
  { id: 'cron', labelKey: 'nav.cron', descKey: 'nav.cronDesc' },
  { id: 'executors', labelKey: 'nav.executors', descKey: 'nav.executorsDesc' },
  { id: 'logs', labelKey: 'nav.logs', descKey: 'nav.logsDesc' },
  { id: 'instances', labelKey: 'nav.instances', descKey: 'nav.instancesDesc' },
  { id: 'status', labelKey: 'nav.status', descKey: 'nav.statusDesc' },
  { id: 'storage', labelKey: 'nav.storage', descKey: 'nav.storageDesc' },
  { id: 'settings', labelKey: 'common.settings', descKey: 'nav.dashboardDesc' },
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
