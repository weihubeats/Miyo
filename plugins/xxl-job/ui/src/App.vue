<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import AppIcon from './components/AppIcon.vue'
import AppSelect from './components/AppSelect.vue'
import DashboardView from './views/DashboardView.vue'
import TasksView from './views/TasksView.vue'
import GlueView from './views/GlueView.vue'
import CronDebugView from './views/CronDebugView.vue'
import ExecutorsView from './views/ExecutorsView.vue'
import LogsView from './views/LogsView.vue'
import DiagnosisView from './views/DiagnosisView.vue'
import InstancesView from './views/InstancesView.vue'
import OverviewView from './views/OverviewView.vue'
import StorageView from './views/StorageView.vue'
import SettingsView from './views/SettingsView.vue'
import AuditView from './views/AuditView.vue'
import { navigate, routerState, views, type ViewGroup } from './router'
import { bootPlugin } from './stores/plugin'
import { setSessionExpiredHandler, sidecarHealth } from './services/sidecar'
import {
  activeInstance,
  activeInstanceId,
  instances,
  instancesLoading,
  loadInstances,
  selectInstance,
  stateLabel,
} from './stores/instances'
import { onHostTheme } from './services/rpc'
import { t, type MessageKey } from './i18n'

const sidebarCollapsed = ref(false)
const appReady = ref(false)
const MANAGE_INSTANCES_VALUE = '__manage_instances__'

const instanceSelectOptions = computed(() => [
  ...instances.value.map((instance) => ({
    value: instance.instance_id,
    label: `${instance.name} · ${stateLabel(instance)}`,
  })),
  { value: MANAGE_INSTANCES_VALUE, label: t('dashboard.manageInstances') },
])

const navGroups: { key: ViewGroup; labelKey: MessageKey }[] = [
  { key: 'workspace', labelKey: 'nav.group.workspace' },
  { key: 'scheduling', labelKey: 'nav.group.scheduling' },
  { key: 'system', labelKey: 'nav.group.system' },
]

const groupedViews = computed(() =>
  navGroups.map((group) => ({
    ...group,
    views: views.filter((view) => view.group === group.key),
  })),
)

const connectionText = computed(() => {
  const instance = activeInstance.value
  if (!instance) return t('connection.unavailable')
  if (instance.session_expired) return t('connection.expired')
  if (instance.state === 'authenticated') return t('connection.authenticated')
  if (instance.state === 'error') return t('connection.error')
  return t('connection.loggedOut')
})

const connectionTone = computed(() => {
  const instance = activeInstance.value
  if (!instance) return 'muted'
  if (instance.session_expired) return 'warn'
  if (instance.state === 'authenticated') return 'ok'
  if (instance.state === 'error') return 'bad'
  return 'muted'
})

function applyHostTheme(mode: 'dark' | 'light', style?: 'studio' | 'minimal' | 'soft'): void {
  const root = document.documentElement
  root.setAttribute('data-host-theme', mode)
  if (style) root.setAttribute('data-host-style', style)
}

async function onHeaderInstanceChange(value: string | number): Promise<void> {
  const id = String(value)
  if (id === MANAGE_INSTANCES_VALUE) {
    navigate('instances')
    return
  }
  if (!id || id === activeInstanceId.value) return
  await selectInstance(id)
  if (activeInstance.value && activeInstance.value.state !== 'authenticated') {
    navigate('instances')
  }
}

onHostTheme(applyHostTheme)

setSessionExpiredHandler((instanceId) => {
  const targetId = instanceId ?? activeInstanceId.value
  if (!targetId) return
  const instance = instances.value.find((item) => item.instance_id === targetId)
  if (!instance) return
  instance.authenticated = false
  instance.session_expired = true
  instance.state = 'session_expired'
  instance.last_error = t('connection.expired')
})

onMounted(() => {
  const injected = document.documentElement.getAttribute('data-host-theme')
  const injectedStyle = document.documentElement.getAttribute('data-host-style')
  if (injected === 'dark' || injected === 'light') {
    applyHostTheme(
      injected,
      injectedStyle === 'studio' || injectedStyle === 'minimal' || injectedStyle === 'soft'
        ? injectedStyle
        : undefined,
    )
  }
  instancesLoading.value = true
  void (async () => {
    try {
      await bootPlugin()
    } catch (err) {
      console.error('[xxl-job-plugin] boot failed:', err)
    } finally {
      await loadInstances()
    }
    try {
      await document.fonts?.ready
    } catch {
      // Font loading must not block the workspace reveal.
    }
    await new Promise<void>((resolve) => {
      requestAnimationFrame(() => requestAnimationFrame(() => resolve()))
    })
    appReady.value = true
  })()
})
</script>

<template>
  <Transition name="app-boot">
    <div v-if="!appReady" class="app-boot" role="status" aria-live="polite">
      <span class="app-boot__mark"><AppIcon name="activity" :size="24" /></span>
      <div class="app-boot__copy">
        <strong>{{ t('app.title') }}</strong>
        <span>{{ t('app.booting') }}</span>
      </div>
      <span class="app-boot__bar" aria-hidden="true"><i /></span>
    </div>
  </Transition>
  <div
    v-if="appReady"
    class="app-shell app-shell--ready"
    :class="{ 'app-shell--sidebar-collapsed': sidebarCollapsed }"
  >
    <header class="topbar">
      <div class="topbar__brand">
        <span class="brand-mark">
          <AppIcon name="activity" :size="18" />
        </span>
        <div class="topbar__brand-copy">
          <strong>{{ t('app.title') }}</strong>
          <span class="muted">{{ t('app.subtitle') }}</span>
        </div>
      </div>

      <div class="topbar__right">
        <label v-if="instances.length > 0" class="topbar__instance-picker">
          <AppIcon name="instances" :size="15" />
          <AppSelect
            class="topbar__instance-select"
            :model-value="activeInstanceId ?? ''"
            :options="instanceSelectOptions"
            :disabled="instancesLoading"
            :aria-label="t('dashboard.instance')"
            @change="onHeaderInstanceChange"
          />
        </label>
        <button
          class="icon-button topbar__add-instance"
          type="button"
          :title="t('dashboard.addInstance')"
          :aria-label="t('dashboard.addInstance')"
          @click="navigate('instances')"
        >
          <AppIcon name="plus" :size="18" />
        </button>

        <span v-if="activeInstance?.is_production" class="badge badge--production">
          {{ t('prod.badge') }}
        </span>

        <span v-if="activeInstance" class="conn-pill topbar__connection" :class="`conn-pill--${connectionTone}`">
          <i class="status-dot" />{{ connectionText }}
        </span>

        <span class="badge topbar__sidecar" :class="sidecarHealth ? 'badge--running' : 'badge--idle'">
          <i class="status-dot" />{{ sidecarHealth ? t('app.sidecarReady') : t('app.sidecarDown') }}
        </span>

        <button
          class="icon-button"
          type="button"
          :title="t('common.settings')"
          :aria-label="t('common.settings')"
          @click="navigate('settings')"
        >
          <AppIcon name="settings" :size="18" />
        </button>
      </div>
    </header>

    <div v-if="activeInstance?.is_production" class="production-strip" role="status">
      {{ t('prod.banner') }}
    </div>

    <div class="layout">
      <aside class="sidebar" :class="{ 'sidebar--collapsed': sidebarCollapsed }">
        <div class="sidebar__head">
          <button
            class="sidebar__toggle"
            type="button"
            :title="sidebarCollapsed ? t('nav.expand') : t('nav.collapse')"
            :aria-label="sidebarCollapsed ? t('nav.expand') : t('nav.collapse')"
            :aria-expanded="!sidebarCollapsed"
            @click="sidebarCollapsed = !sidebarCollapsed"
          >
            <AppIcon :name="sidebarCollapsed ? 'chevron-right' : 'chevron-left'" :size="16" />
            <span v-if="!sidebarCollapsed">{{ t('nav.collapse') }}</span>
          </button>
        </div>

        <nav class="nav" :aria-label="t('app.title')">
          <div v-for="group in groupedViews" :key="group.key" class="nav-group">
            <span v-if="!sidebarCollapsed" class="nav-group__label">{{ t(group.labelKey) }}</span>
            <div class="nav-group__items">
              <button
                v-for="view in group.views"
                :key="view.id"
                class="nav__item"
                :class="{ 'nav__item--active': routerState.current === view.id }"
                :title="sidebarCollapsed ? t(view.labelKey) : undefined"
                :data-tooltip="sidebarCollapsed ? t(view.labelKey) : undefined"
                :aria-label="t(view.labelKey)"
                :aria-current="routerState.current === view.id ? 'page' : undefined"
                @click="navigate(view.id)"
              >
                <AppIcon :name="view.icon" :size="18" class="nav__icon" />
                <span v-if="!sidebarCollapsed" class="nav__label">{{ t(view.labelKey) }}</span>
              </button>
            </div>
          </div>
        </nav>

        <p v-if="!sidebarCollapsed" class="sidebar__foot">{{ t('app.sidebarFoot') }}</p>
      </aside>

      <main class="content">
        <DashboardView v-if="routerState.current === 'dashboard'" />
        <TasksView v-else-if="routerState.current === 'tasks'" />
        <GlueView v-else-if="routerState.current === 'glue'" />
        <CronDebugView v-else-if="routerState.current === 'cron'" />
        <ExecutorsView v-else-if="routerState.current === 'executors'" />
        <LogsView v-else-if="routerState.current === 'logs'" />
        <DiagnosisView v-else-if="routerState.current === 'diagnosis'" />
        <InstancesView v-else-if="routerState.current === 'instances'" />
        <OverviewView v-else-if="routerState.current === 'status'" />
        <SettingsView v-else-if="routerState.current === 'settings'" />
        <AuditView v-else-if="routerState.current === 'audit'" />
        <StorageView v-else />
      </main>
    </div>
  </div>
</template>
