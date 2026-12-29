<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import TrendChart from '../components/TrendChart.vue'
import SuccessRateChart from '../components/SuccessRateChart.vue'
import LogDetailDrawer from '../components/LogDetailDrawer.vue'
import StatePanel from '../components/StatePanel.vue'
import { t } from '../i18n'
import { navigate } from '../router'
import { activeInstance, activeInstanceId, instances, instancesLoading, loginInstance, selectInstance } from '../stores/instances'
import {
  dashboardState,
  loadDashboard,
  resetDashboard,
  restartDashboardAutoRefresh,
  startDashboardAutoRefresh,
  stopDashboardAutoRefresh,
  updateAutoRefreshInstance,
} from '../stores/dashboard'
import { settings } from '../stores/settings'
import type { DashboardLogRecord, LogRecord } from '../types'
import {
  dashboardRecordStatusText,
  formatDateTime,
  formatNumber,
  statusClass,
} from '../services/display'

interface MetricCard {
  key: string
  label: string
  value: string
  sub: string
  tone: 'neutral' | 'good' | 'bad' | 'muted'
  action?: () => void
  title?: string
}

const loginBusy = ref(false)
const loginError = ref('')
const detailRecord = ref<LogRecord | null>(null)

const instanceOptions = computed(() => instances.value)
const needsLogin = computed(
  () =>
    !!activeInstance.value &&
    !dashboardState.data &&
    (!activeInstance.value.authenticated ||
      ['SESSION_EXPIRED', 'AUTH_FAILED'].includes(dashboardState.errorCode)),
)
const connectionTone = computed(() => {
  const instance = activeInstance.value
  if (!instance) return 'muted'
  if (instance.session_expired || instance.state === 'error') return 'bad'
  if (instance.state === 'authenticated') return 'ok'
  return 'warn'
})
const connectionText = computed(() => {
  const instance = activeInstance.value
  if (!instance) return t('connection.unavailable')
  if (instance.session_expired) return t('connection.expired')
  if (instance.state === 'authenticated') return t('connection.authenticated')
  if (instance.state === 'error') return t('connection.error')
  return t('connection.loggedOut')
})
const updatedText = computed(() =>
  dashboardState.lastUpdatedAt
    ? t('dashboard.updatedAt', { time: formatDateTime(dashboardState.lastUpdatedAt) })
    : t('dashboard.neverUpdated'),
)
const autoRefreshText = computed(() =>
  settings.autoRefreshSec > 0
    ? t('dashboard.autoRefresh', {
        interval: t('settings.seconds', { count: settings.autoRefreshSec }),
      })
    : t('dashboard.autoRefreshOff'),
)

const metricCards = computed<MetricCard[]>(() => {
  const data = dashboardState.data
  if (!data) return []
  const unsupported = (value: number | null | undefined) => value === null || value === undefined
  const count = (value: number | null | undefined) => (unsupported(value) ? '—' : formatNumber(value))
  const sub = (value: number | null | undefined, key: Parameters<typeof t>[0]) =>
    unsupported(value) ? t('common.notSupported') : t(key)

  return [
    {
      key: 'jobTotal',
      label: t('dashboard.metrics.jobTotal'),
      value: count(data.job_total),
      sub: t('dashboard.metrics.jobTotalSub'),
      tone: 'neutral',
      action: () => navigate('tasks'),
      title: t('dashboard.metrics.openTasks'),
    },
    {
      key: 'jobRunning',
      label: t('dashboard.metrics.jobRunning'),
      value: count(data.job_running),
      sub: sub(data.job_running, 'dashboard.metrics.jobRunningSub'),
      tone: data.job_running ? 'good' : unsupported(data.job_running) ? 'muted' : 'neutral',
      action: () => navigate('tasks'),
    },
    {
      key: 'jobStopped',
      label: t('dashboard.metrics.jobStopped'),
      value: count(data.job_stopped),
      sub: sub(data.job_stopped, 'dashboard.metrics.jobStoppedSub'),
      tone: unsupported(data.job_stopped) ? 'muted' : 'neutral',
      action: () => navigate('tasks'),
    },
    {
      key: 'executorTotal',
      label: t('dashboard.metrics.executorTotal'),
      value: count(data.executor_total),
      sub: t('dashboard.metrics.executorTotalSub'),
      tone: 'neutral',
      action: () => navigate('executors'),
      title: t('dashboard.metrics.openExecutors'),
    },
    {
      key: 'executorOnline',
      label: t('dashboard.metrics.executorOnline'),
      value: count(data.executor_online),
      sub:
        data.executor_online === null || data.executor_online === undefined
          ? t('common.notSupported')
          : data.executor_online_nodes !== null
            ? t('dashboard.metrics.onlineNodes', { count: data.executor_online_nodes })
            : t('dashboard.metrics.executorOnlineSub'),
      tone:
        data.executor_online === null || data.executor_online === undefined
          ? 'muted'
          : data.executor_online > 0
            ? 'good'
            : 'neutral',
      action: () => navigate('executors'),
    },
    {
      key: 'todayTrigger',
      label: t('dashboard.metrics.todayTotal'),
      value: count(data.today_trigger),
      sub: sub(data.today_trigger, 'dashboard.metrics.todayTotalSub'),
      tone: unsupported(data.today_trigger) ? 'muted' : 'neutral',
      action: () => navigate('logs'),
      title: t('dashboard.metrics.openFailures'),
    },
    {
      key: 'todaySuccess',
      label: t('dashboard.metrics.todaySuccess'),
      value: count(data.today_success),
      sub: sub(data.today_success, 'dashboard.metrics.todaySuccessSub'),
      tone: data.today_success ? 'good' : unsupported(data.today_success) ? 'muted' : 'neutral',
      action: () => navigate('logs', { status: 1 }),
    },
    {
      key: 'todayFailure',
      label: t('dashboard.metrics.todayFailure'),
      value: count(data.today_failure),
      sub: sub(data.today_failure, 'dashboard.metrics.todayFailureSub'),
      tone: data.today_failure ? 'bad' : unsupported(data.today_failure) ? 'muted' : 'neutral',
      action: () => navigate('logs', { status: 2 }),
      title: t('dashboard.metrics.openFailures'),
    },
  ]
})

const executorOnlineText = computed(() => {
  const data = dashboardState.data
  if (!data) return ''
  if (data.executor_online === null || data.executor_online === undefined) {
    return t('dashboard.executors.unsupported')
  }
  return t('dashboard.executors.subtitle', {
    online: data.executor_online,
    total: data.executor_total,
  })
})

const warningMessages = computed(() => {
  const known: Record<string, Parameters<typeof t>[0]> = {
    JOB_SCAN_LIMIT: 'dashboard.warning.jobScanLimit',
    EXECUTOR_SCAN_LIMIT: 'dashboard.warning.executorScanLimit',
    LOGS_SCOPE_UNSUPPORTED: 'dashboard.warning.logsScopeUnsupported',
    REGISTRY_PARTIAL: 'dashboard.warning.registryPartial',
  }
  return (dashboardState.data?.warnings ?? []).map((code) => {
    const key = known[code]
    return key ? t(key) : code
  })
})

const recentRecords = computed(() => dashboardState.data?.recent_records ?? [])
const recentFailures = computed(() => dashboardState.data?.recent_failures ?? [])
const recentExecutions = computed(() => dashboardState.data?.recent_executions ?? [])
const failureRanking = computed(() => dashboardState.data?.failure_ranking ?? [])
const maxFailure = computed(() =>
  Math.max(1, ...failureRanking.value.map((row) => row.failure_count)),
)

function maybeLoad(): void {
  const instance = activeInstance.value
  if (instance && instance.authenticated) {
    updateAutoRefreshInstance(instance.instance_id)
    void loadDashboard(instance.instance_id)
  } else {
    updateAutoRefreshInstance(null)
    resetDashboard()
  }
}

async function onInstanceChange(event: Event): Promise<void> {
  const value = (event.target as HTMLSelectElement).value
  if (!value) return
  loginError.value = ''
  await selectInstance(value)
}

async function refresh(): Promise<void> {
  const id = activeInstanceId.value
  if (!id) return
  await loadDashboard(id, { keepData: true })
}

async function onLogin(): Promise<void> {
  const id = activeInstanceId.value
  if (!id || loginBusy.value) return
  loginBusy.value = true
  loginError.value = ''
  try {
    await loginInstance(id)
    const instance = instances.value.find((item) => item.instance_id === id)
    if (instance?.authenticated) {
      await loadDashboard(id)
    } else {
      loginError.value = t('dashboard.loginFailed', { message: t('dashboard.loginRequiredMessage') })
    }
  } catch (err) {
    loginError.value = t('dashboard.loginFailed', {
      message: err instanceof Error ? err.message : String(err),
    })
  } finally {
    loginBusy.value = false
  }
}

function openDetail(record: DashboardLogRecord): void {
  detailRecord.value = {
    id: record.id,
    job_group: record.job_group,
    job_id: record.job_id,
    job_name: record.job_name,
    trigger_time: record.trigger_time,
    trigger_code: record.trigger_code,
    trigger_msg: record.trigger_msg,
    handle_time: record.handle_time,
    handle_code: record.handle_code,
    handle_msg: record.handle_msg,
    executor_address: record.executor_address,
    executor_handler: record.executor_handler,
  }
}

function rankWidth(count: number): string {
  return `${Math.max(6, Math.round((count / maxFailure.value) * 100))}%`
}

function openFailureLogs(jobId?: number): void {
  if (jobId) navigate('logs', { status: 2, jobId })
  else navigate('logs', { status: 2 })
}

watch(activeInstanceId, (id) => {
  loginError.value = ''
  resetDashboard()
  updateAutoRefreshInstance(id)
  maybeLoad()
})
watch(
  () => activeInstance.value?.authenticated,
  (authenticated) => {
    if (authenticated) maybeLoad()
    else resetDashboard()
  },
)
watch(
  () => settings.autoRefreshSec,
  () => restartDashboardAutoRefresh(),
)

onMounted(() => {
  startDashboardAutoRefresh(activeInstanceId.value)
  maybeLoad()
})

onBeforeUnmount(() => {
  stopDashboardAutoRefresh()
  resetDashboard()
})
</script>

<template>
  <div class="dashboard">
    <header class="dash-toolbar panel">
      <div class="dash-toolbar__main">
        <div>
          <h2>{{ t('dashboard.title') }}</h2>
          <p class="muted">{{ t('dashboard.subtitle') }}</p>
        </div>
        <label class="instance-picker">
          <span class="muted">{{ t('dashboard.instance') }}</span>
          <select
            class="select"
            :value="activeInstanceId ?? ''"
            :disabled="instanceOptions.length === 0"
            @change="onInstanceChange"
          >
            <option v-if="instanceOptions.length === 0" value="">—</option>
            <option v-for="instance in instanceOptions" :key="instance.instance_id" :value="instance.instance_id">
              {{ instance.name }}
            </option>
          </select>
        </label>
        <span class="conn-pill" :class="`conn-pill--${connectionTone}`">
          <i class="status-dot" />{{ connectionText }}
        </span>
      </div>
      <div class="dash-toolbar__actions">
        <span class="muted dash-updated">{{ updatedText }}</span>
        <span class="muted dash-auto">{{ autoRefreshText }}</span>
        <button
          class="btn btn--small"
          :disabled="!activeInstance || dashboardState.loading"
          @click="refresh"
        >
          {{ dashboardState.loading ? t('common.refreshing') : t('dashboard.refresh') }}
        </button>
        <button class="btn btn--small" @click="navigate('settings')">
          {{ t('common.settings') }}
        </button>
      </div>
    </header>

    <section v-if="instancesLoading && instances.length === 0" class="panel">
      <StatePanel kind="loading" :message="t('common.loading')" />
    </section>

    <section v-else-if="!activeInstance" class="panel">
      <StatePanel kind="empty" :title="t('dashboard.noInstanceTitle')" :message="t('dashboard.noInstanceMessage')" />
      <div class="actions">
        <button class="btn btn--primary" @click="navigate('instances')">
          {{ t('dashboard.goInstances') }}
        </button>
      </div>
    </section>

    <section v-else-if="needsLogin" class="panel">
      <StatePanel
        kind="error"
        :title="t('dashboard.loginRequiredTitle')"
        :message="t('dashboard.loginRequiredMessage')"
      />
      <p v-if="loginError" class="notice notice--warn">{{ loginError }}</p>
      <div class="actions">
        <button class="btn btn--primary" :disabled="loginBusy" @click="onLogin">
          {{ loginBusy ? t('common.loading') : t('dashboard.login') }}
        </button>
        <button class="btn" @click="navigate('instances')">{{ t('dashboard.goInstances') }}</button>
      </div>
    </section>

    <template v-else>
      <p v-if="dashboardState.error && dashboardState.data" class="notice notice--warn">
        {{ t('dashboard.loadFailed') }}：{{ dashboardState.error }}
        <button class="link-button notice__action" @click="refresh">{{ t('common.retry') }}</button>
      </p>

      <section
        v-if="dashboardState.error && !dashboardState.data && !dashboardState.loading"
        class="panel"
      >
        <StatePanel
          kind="error"
          :title="t('dashboard.loadFailed')"
          :message="dashboardState.error"
        />
        <div class="actions">
          <button class="btn btn--primary" @click="refresh">{{ t('common.retry') }}</button>
        </div>
      </section>

      <section
        v-if="dashboardState.data && dashboardState.data.warnings.length > 0"
        class="notice notice--warn"
      >
        <strong>{{ t('common.warnings') }}：</strong>
        {{ warningMessages.join(' · ') }}
      </section>

      <section v-if="dashboardState.loading && !dashboardState.data" class="metric-grid">
        <div v-for="n in 8" :key="n" class="metric-card metric-skeleton">
          <span class="skeleton-line skeleton-line--sm" />
          <span class="skeleton-line skeleton-line--lg" />
          <span class="skeleton-line skeleton-line--sm" />
        </div>
      </section>

      <section v-else-if="dashboardState.data" class="metric-grid">
        <component
          :is="metric.action ? 'button' : 'div'"
          v-for="metric in metricCards"
          :key="metric.key"
          class="metric-card"
          :class="[
            `metric-card--${metric.tone}`,
            { 'metric-card--action': !!metric.action },
          ]"
          :title="metric.title"
          @click="metric.action?.()"
        >
          <span class="metric-label">{{ metric.label }}</span>
          <span class="metric-value">{{ metric.value }}</span>
          <span class="metric-sub">{{ metric.sub }}</span>
        </component>
      </section>

      <section v-if="dashboardState.loading && !dashboardState.data" class="dash-mid">
        <div class="dash-mid__left">
          <div class="panel skeleton-panel">
            <span class="skeleton-line skeleton-line--sm" />
            <span class="skeleton-line skeleton-line--block" />
          </div>
          <div class="panel skeleton-panel">
            <span class="skeleton-line skeleton-line--sm" />
            <span class="skeleton-line skeleton-line--block" />
          </div>
        </div>
        <div class="dash-mid__right">
          <div class="panel skeleton-panel">
            <span class="skeleton-line skeleton-line--sm" />
            <span class="skeleton-line skeleton-line--block" />
          </div>
          <div class="panel skeleton-panel">
            <span class="skeleton-line skeleton-line--sm" />
            <span class="skeleton-line skeleton-line--block" />
          </div>
        </div>
      </section>

      <section v-if="dashboardState.data" class="dash-mid">
        <div class="dash-mid__left">
          <div class="panel chart-panel">
            <div class="panel__head panel__head--tight">
              <div>
                <h2>{{ t('dashboard.trend.title') }}</h2>
                <p class="muted">{{ t('dashboard.trend.subtitle', { days: 7 }) }}</p>
              </div>
            </div>
            <TrendChart
              :points="dashboardState.data.trends"
              :unsupported="!dashboardState.data.logs_supported"
            />
          </div>
          <div class="panel chart-panel">
            <div class="panel__head panel__head--tight">
              <div>
                <h2>{{ t('dashboard.successRate.title') }}</h2>
                <p class="muted">{{ t('dashboard.successRate.subtitle') }}</p>
              </div>
            </div>
            <SuccessRateChart
              :points="dashboardState.data.trends"
              :unsupported="!dashboardState.data.logs_supported"
            />
          </div>
        </div>

        <div class="dash-mid__right">
          <div class="panel list-panel">
            <div class="panel__head panel__head--tight">
              <div>
                <h2>{{ t('dashboard.executors.title') }}</h2>
                <p class="muted">{{ executorOnlineText }}</p>
              </div>
            </div>
            <div v-if="dashboardState.data.executors.length === 0" class="chart-empty">
              {{ t('dashboard.executors.empty') }}
            </div>
            <ul v-else class="executor-list">
              <li v-for="executor in dashboardState.data.executors" :key="executor.id">
                <span class="status-dot" :class="executor.online ? 'status-dot--ok' : 'status-dot--bad'" />
                <div class="executor-list__main">
                  <strong>{{ executor.title || executor.appname || `#${executor.id}` }}</strong>
                  <span class="muted">{{ executor.appname }}</span>
                </div>
                <span class="executor-list__nodes">
                  {{ t('dashboard.executors.nodes', { count: executor.online_nodes }) }}
                </span>
              </li>
            </ul>
          </div>

          <div class="panel list-panel">
            <div class="panel__head panel__head--tight">
              <div>
                <h2>{{ t('dashboard.failureRank.title') }}</h2>
                <p class="muted">
                  {{
                    t('dashboard.failureRank.subtitle', {
                      basis: t('dashboard.failureRank.basis', {
                        count: dashboardState.data.failure_sample_limit,
                      }),
                    })
                  }}
                </p>
              </div>
            </div>
            <div v-if="failureRanking.length === 0" class="chart-empty">
              {{ t('dashboard.failureRank.empty') }}
            </div>
            <ul v-else class="rank-list">
              <li v-for="(row, index) in failureRanking" :key="row.job_id">
                <button class="rank-row" @click="openFailureLogs(row.job_id)">
                  <span class="rank-index">{{ index + 1 }}</span>
                  <span class="rank-main">
                    <span class="rank-name">
                      {{ row.job_name || t('dashboard.failureRank.unknownJob', { id: row.job_id }) }}
                    </span>
                    <span class="rank-bar-track">
                      <span
                        class="rank-bar-fill"
                        :style="{ width: rankWidth(row.failure_count) }"
                      />
                    </span>
                  </span>
                  <span class="rank-count">
                    {{ t('dashboard.failureRank.failures', { count: row.failure_count }) }}
                  </span>
                </button>
              </li>
            </ul>
          </div>
        </div>
      </section>

      <section v-if="dashboardState.data" class="dash-bottom">
        <div class="panel table-panel">
          <div class="panel__head panel__head--tight">
            <div>
              <h2>{{ t('dashboard.recent.title') }}</h2>
              <p class="muted">
                {{ t('dashboard.recent.subtitle', { count: recentRecords.length }) }}
              </p>
            </div>
            <button class="link-button" @click="navigate('logs')">{{ t('dashboard.recent.viewAll') }}</button>
          </div>
          <div v-if="recentRecords.length === 0" class="chart-empty">
            {{ t('dashboard.recent.empty') }}
          </div>
          <div v-else class="table-scroll">
            <table class="data-table">
              <thead>
                <tr>
                  <th>{{ t('dashboard.recent.job') }}</th>
                  <th>{{ t('dashboard.recent.triggerTime') }}</th>
                  <th>{{ t('dashboard.recent.status') }}</th>
                  <th>{{ t('dashboard.recent.executor') }}</th>
                </tr>
              </thead>
              <tbody>
                <tr
                  v-for="record in recentRecords"
                  :key="record.id"
                  class="clickable-row"
                  tabindex="0"
                  @click="openDetail(record)"
                  @keydown.enter="openDetail(record)"
                >
                  <td>
                    <span class="cell-main">
                      {{ record.job_name || t('dashboard.recent.noJobName') }}
                    </span>
                  </td>
                  <td class="mono">{{ formatDateTime(record.trigger_time) }}</td>
                  <td>
                    <span :class="statusClass(record.handle_code)">
                      {{ dashboardRecordStatusText(record, t) }}
                    </span>
                  </td>
                  <td class="mono cell-ellipsis" :title="record.executor_address">
                    {{ record.executor_address || '—' }}
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
        </div>

        <div class="dash-bottom__side">
          <div class="panel list-panel">
            <div class="panel__head panel__head--tight">
              <div>
                <h2>{{ t('dashboard.recentFailures.title') }}</h2>
                <p class="muted">{{ t('dashboard.recentFailures.subtitle') }}</p>
              </div>
            </div>
            <div v-if="recentFailures.length === 0" class="chart-empty">
              {{ t('dashboard.recentFailures.empty') }}
            </div>
            <ul v-else class="event-list">
              <li v-for="record in recentFailures" :key="record.id">
                <button class="event-row" @click="openDetail(record)">
                  <span class="event-row__title">
                    {{ record.job_name || t('dashboard.recent.noJobName') }}
                    <span class="status status--failed">{{ t('dashboard.recent.failed') }}</span>
                  </span>
                  <span class="muted">{{ formatDateTime(record.trigger_time) }}</span>
                  <span class="event-row__msg">
                    {{ record.handle_msg || record.trigger_msg || t('dashboard.recent.openDetail') }}
                  </span>
                </button>
              </li>
            </ul>
          </div>

          <div class="panel list-panel">
            <div class="panel__head panel__head--tight">
              <div>
                <h2>{{ t('dashboard.recentExecutions.title') }}</h2>
                <p class="muted">{{ t('dashboard.recentExecutions.subtitle') }}</p>
              </div>
            </div>
            <div v-if="recentExecutions.length === 0" class="chart-empty">
              {{ t('dashboard.recentExecutions.empty') }}
            </div>
            <ul v-else class="event-list">
              <li v-for="record in recentExecutions" :key="record.id">
                <button class="event-row" @click="openDetail(record)">
                  <span class="event-row__title">
                    {{ record.job_name || t('dashboard.recent.noJobName') }}
                    <span :class="statusClass(record.handle_code)">
                      {{ dashboardRecordStatusText(record, t) }}
                    </span>
                  </span>
                  <span class="muted">{{ formatDateTime(record.handle_time) }}</span>
                  <span class="event-row__msg">{{ record.executor_address || '—' }}</span>
                </button>
              </li>
            </ul>
          </div>
        </div>
      </section>
    </template>

    <LogDetailDrawer
      :open="!!detailRecord"
      :instance-id="activeInstanceId ?? ''"
      :record="detailRecord"
      @close="detailRecord = null"
    />
  </div>
</template>
