<script setup lang="ts">
import { computed, onMounted } from 'vue'
import DashboardView from './views/DashboardView.vue'
import TasksView from './views/TasksView.vue'
import GlueView from './views/GlueView.vue'
import CronDebugView from './views/CronDebugView.vue'
import ExecutorsView from './views/ExecutorsView.vue'
import LogsView from './views/LogsView.vue'
import InstancesView from './views/InstancesView.vue'
import OverviewView from './views/OverviewView.vue'
import StorageView from './views/StorageView.vue'
import SettingsView from './views/SettingsView.vue'
import { navigate, routerState, views } from './router'
import { bootPlugin } from './stores/plugin'
import { setSessionExpiredHandler, sidecarHealth } from './services/sidecar'
import {
  activeInstance,
  activeInstanceId,
  instances,
  instancesLoading,
  loadInstances,
} from './stores/instances'
import { onHostTheme } from './services/rpc'
import { t } from './i18n'

const connectionText = computed(() => {
  const instance = activeInstance.value
  if (!instance) return t('connection.unavailable')
  if (instance.session_expired) return t('connection.expired')
  if (instance.state === 'authenticated') return t('connection.authenticated')
  if (instance.state === 'error') return t('connection.error')
  return t('connection.loggedOut')
})

function applyHostTheme(mode: 'dark' | 'light'): void {
  document.documentElement.setAttribute('data-host-theme', mode)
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
  if (injected === 'dark' || injected === 'light') {
    applyHostTheme(injected)
  }
  instancesLoading.value = true
  void (async () => {
    try {
      await bootPlugin()
    } finally {
      await loadInstances()
    }
  })()
})
</script>

<template>
  <div class="app-shell">
    <header class="topbar">
      <div class="topbar__brand">
        <span class="brand-mark">XJ</span>
        <div>
          <strong>{{ t('app.title') }}</strong>
          <span class="muted">{{ t('app.subtitle') }}</span>
        </div>
      </div>
      <div class="topbar__status">
        <span v-if="activeInstance" class="topbar__instance">
          {{ activeInstance.name }} · {{ connectionText }}
        </span>
        <span v-if="activeInstance?.is_production" class="badge badge--production">
          {{ t('prod.badge') }}
        </span>
        <span class="badge" :class="sidecarHealth ? 'badge--running' : 'badge--idle'">
          {{ sidecarHealth ? t('app.sidecarReady') : t('app.sidecarDown') }}
        </span>
      </div>
    </header>
    <div v-if="activeInstance?.is_production" class="production-strip" role="status">
      {{ t('prod.banner') }}
    </div>

    <div class="layout">
      <aside class="sidebar">
        <nav class="nav" :aria-label="t('app.title')">
          <button
            v-for="view in views"
            :key="view.id"
            class="nav__item"
            :class="{ 'nav__item--active': routerState.current === view.id }"
            @click="navigate(view.id)"
          >
            <span class="nav__label">{{ t(view.labelKey) }}</span>
            <span class="nav__desc">{{ t(view.descKey) }}</span>
          </button>
        </nav>
        <p class="sidebar__foot">{{ t('app.sidebarFoot') }}</p>
      </aside>

      <main class="content">
        <DashboardView v-if="routerState.current === 'dashboard'" />
        <TasksView v-else-if="routerState.current === 'tasks'" />
        <GlueView v-else-if="routerState.current === 'glue'" />
        <CronDebugView v-else-if="routerState.current === 'cron'" />
        <ExecutorsView v-else-if="routerState.current === 'executors'" />
        <LogsView v-else-if="routerState.current === 'logs'" />
        <InstancesView v-else-if="routerState.current === 'instances'" />
        <OverviewView v-else-if="routerState.current === 'status'" />
        <SettingsView v-else-if="routerState.current === 'settings'" />
        <StorageView v-else />
      </main>
    </div>
  </div>
</template>
