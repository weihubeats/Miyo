<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import LogDetailWorkspace from '../components/LogDetailWorkspace.vue'
import StatePanel from '../components/StatePanel.vue'
import { t, type MessageKey } from '../i18n'
import { navigate, routerState } from '../router'
import { activeInstance, activeInstanceId } from '../stores/instances'
import { executorApi, jobApi, logApi } from '../services/api'
import { formatDateTime, rawLogToRecord } from '../services/display'
import type { ExecutorRecord, JobRecord, LogMeta, LogRecord } from '../types'

type LogTab = 'scheduler' | 'execution'
type StatusInfo = { key: MessageKey; cls: string }

const pageSizeOptions = [10, 20, 50, 100]
const MAX_EXECUTOR_PAGES = 4
const MAX_JOB_PAGES = 10

const tab = ref<LogTab>('scheduler')
const meta = ref<LogMeta | null>(null)
const executors = ref<ExecutorRecord[]>([])
const jobs = ref<JobRecord[]>([])
const lookupsLoading = ref(false)
const lookupsWarning = ref(false)
const rows = ref<LogRecord[]>([])
const total = ref(0)
const page = ref(1)
const pageSize = ref(20)
const loading = ref(false)
const error = ref('')
const filterError = ref('')
const filterExecutor = ref(-1)
const filterJob = ref(0)
const filterFrom = ref('')
const filterTo = ref('')
const triggerResult = ref(0)
const logStatus = ref(-1)
const detailRecord = ref<LogRecord | null>(null)
const detailFocusStack = ref(false)

let listController: AbortController | null = null
let listSeq = 0
let lookupSeq = 0

const canLoad = computed(() => !!activeInstance.value?.authenticated)
const pages = computed(() => Math.max(1, Math.ceil(total.value / pageSize.value)))
const requiresJobId = computed(() => meta.value?.logs_require_job_id === true)
const jobMap = computed(() => new Map(jobs.value.map((job) => [job.id, job])))
const executorMap = computed(() => new Map(executors.value.map((executor) => [executor.id, executor])))
const filteredJobs = computed(() => {
  if (filterExecutor.value > 0) {
    return jobs.value.filter((job) => job.jobGroup === filterExecutor.value)
  }
  return jobs.value
})
const selectedJob = computed(() => jobMap.value.get(filterJob.value) ?? null)
const queryJobGroup = computed(() => {
  if (selectedJob.value) return selectedJob.value.jobGroup
  return filterExecutor.value
})
const detailJobName = computed(() => {
  const record = detailRecord.value
  if (!record) return ''
  return jobTitleFor(record.job_id)
})
const detailExecutorName = computed(() => {
  const record = detailRecord.value
  if (!record) return ''
  return executorLabelFor(record.job_group)
})

function errorMessage(err: unknown): string {
  if (err && typeof err === 'object') {
    const e = err as { code?: string; message?: string }
    if (e.code || e.message) return `${e.code ? `[${e.code}] ` : ''}${e.message ?? ''}`
  }
  return err instanceof Error ? err.message : String(err)
}

function isCancelled(err: unknown): boolean {
  if (!err || typeof err !== 'object') return false
  const e = err as { code?: string; name?: string }
  return e.name === 'AbortError' || (typeof e.code === 'string' && e.code.includes('CANCELLED'))
}

function jobTitleFor(jobId: number): string {
  const job = jobMap.value.get(jobId)
  if (!job) return `#${jobId}`
  return job.name || job.jobDesc || `#${jobId}`
}

function executorLabelFor(groupId: number): string {
  const executor = executorMap.value.get(groupId)
  if (!executor) return `#${groupId}`
  return executor.title || executor.name || executor.appname
}

function parseDateTimeMs(value: unknown): number | null {
  if (typeof value === 'number' && Number.isFinite(value)) return value
  if (typeof value !== 'string' || !value.trim()) return null
  if (/^\d{10,}$/.test(value.trim())) return Number(value)
  const parsed = Date.parse(value.trim().replace(' ', 'T'))
  return Number.isFinite(parsed) ? parsed : null
}

function recordDurationMs(record: LogRecord): number | null {
  const start = parseDateTimeMs(record.trigger_time)
  const end = parseDateTimeMs(record.handle_time)
  if (start === null || end === null || end < start) return null
  return end - start
}

function formatDuration(ms: number | null): string {
  if (ms === null) return '—'
  if (ms < 1000) return `${Math.round(ms)} ms`
  const seconds = ms / 1000
  if (seconds < 60) return `${seconds.toFixed(seconds < 10 ? 2 : 1)} s`
  const whole = Math.floor(seconds)
  const minutes = Math.floor(whole / 60)
  if (minutes < 60) return `${minutes}m ${whole % 60}s`
  return `${Math.floor(minutes / 60)}h ${minutes % 60}m`
}

function durationLabel(record: LogRecord): string {
  return formatDuration(recordDurationMs(record))
}

function triggerResultInfo(record: LogRecord): StatusInfo {
  if (record.trigger_code === 200) {
    return { key: 'logs.triggerSuccess', cls: 'status status--success' }
  }
  return { key: 'logs.triggerFailed', cls: 'status status--failed' }
}

function executionState(record: LogRecord): StatusInfo {
  if (record.handle_code === 200) {
    return { key: 'detail.success', cls: 'status status--success' }
  }
  if (record.handle_code === 0) {
    if (record.trigger_code === 200) {
      return { key: 'detail.running', cls: 'status status--running' }
    }
    return { key: 'logs.notExecuted', cls: 'status status--muted' }
  }
  return { key: 'detail.failed', cls: 'status status--failed' }
}

function isFailedRecord(record: LogRecord): boolean {
  return record.trigger_code !== 200 || (record.handle_code !== 0 && record.handle_code !== 200)
}

function recordFailureReason(record: LogRecord): string {
  if (record.trigger_code !== 200) return record.trigger_msg || record.handle_msg || '—'
  if (record.handle_code !== 0 && record.handle_code !== 200) return record.handle_msg || '—'
  return '—'
}

function toAdminTime(value: string): string {
  const trimmed = value.trim()
  if (!trimmed) return ''
  const normalized = trimmed.replace('T', ' ')
  return normalized.length === 16 ? `${normalized}:00` : normalized
}

function validateTimeRange(): string | null {
  if (!filterFrom.value && !filterTo.value) return null
  if (!filterFrom.value || !filterTo.value) return t('logs.bothTimesRequired')
  if (new Date(filterFrom.value).getTime() > new Date(filterTo.value).getTime()) {
    return t('logs.timeRangeInvalid')
  }
  return null
}

function buildFilterTime(): string {
  if (!filterFrom.value || !filterTo.value) return ''
  return `${toAdminTime(filterFrom.value)} - ${toAdminTime(filterTo.value)}`
}

async function fetchExecutors(instanceId: string): Promise<ExecutorRecord[]> {
  const items: ExecutorRecord[] = []
  let offset = 0
  for (let pageIndex = 0; pageIndex < MAX_EXECUTOR_PAGES; pageIndex += 1) {
    const result = await executorApi.list({ instanceId, offset, pagesize: 500 })
    items.push(...result.items)
    offset += result.items.length
    if (result.items.length === 0 || offset >= result.total) break
  }
  return items
}

async function fetchJobs(instanceId: string): Promise<JobRecord[]> {
  const items: JobRecord[] = []
  let offset = 0
  for (let pageIndex = 0; pageIndex < MAX_JOB_PAGES; pageIndex += 1) {
    const result = await jobApi.list({ instanceId, offset, pagesize: 500 })
    items.push(...result.items)
    offset += result.items.length
    if (result.items.length === 0 || offset >= result.total) break
  }
  return items
}

async function loadLookups(): Promise<void> {
  const instanceId = activeInstanceId.value
  const seq = ++lookupSeq
  if (!instanceId || !canLoad.value) {
    meta.value = null
    executors.value = []
    jobs.value = []
    return
  }
  lookupsLoading.value = true
  lookupsWarning.value = false
  const results = await Promise.allSettled([
    logApi.meta(instanceId),
    fetchExecutors(instanceId),
    fetchJobs(instanceId),
  ])
  if (seq !== lookupSeq) return
  if (results[0].status === 'fulfilled') meta.value = results[0].value
  if (results[1].status === 'fulfilled') executors.value = results[1].value
  if (results[2].status === 'fulfilled') jobs.value = results[2].value
  lookupsWarning.value = results.some((result) => result.status === 'rejected')
  lookupsLoading.value = false
  if (requiresJobId.value && filterJob.value === 0) {
    const first = filteredJobs.value[0]
    if (first) filterJob.value = first.id
  }
}

async function load(reset = true): Promise<void> {
  const instanceId = activeInstanceId.value
  if (!instanceId || !canLoad.value) {
    rows.value = []
    total.value = 0
    return
  }
  if (reset) page.value = 1
  filterError.value = ''
  const timeError = validateTimeRange()
  if (timeError) {
    filterError.value = timeError
    return
  }
  if (requiresJobId.value && filterJob.value === 0) {
    rows.value = []
    total.value = 0
    error.value = ''
    return
  }
  if (listController) listController.abort()
  const seq = ++listSeq
  listController = new AbortController()
  loading.value = true
  error.value = ''
  try {
    const result = await logApi.list(
      {
        instanceId,
        jobGroup: queryJobGroup.value,
        jobId: filterJob.value,
        logStatus: tab.value === 'execution' ? logStatus.value : -1,
        triggerResult: tab.value === 'scheduler' ? triggerResult.value : 0,
        filterTime: buildFilterTime(),
        offset: (page.value - 1) * pageSize.value,
        pagesize: pageSize.value,
      },
      listController.signal,
    )
    if (seq !== listSeq) return
    rows.value = result.items.map((item) => {
      const record = rawLogToRecord(item as unknown as Record<string, unknown>)
      if (!record.job_name) record.job_name = jobTitleFor(record.job_id)
      return record
    })
    total.value = result.total
    const maxPage = Math.max(1, Math.ceil(result.total / pageSize.value))
    if (page.value > maxPage) {
      page.value = maxPage
      void load(false)
    }
  } catch (err) {
    if (seq === listSeq && !isCancelled(err)) {
      error.value = errorMessage(err)
    }
  } finally {
    if (seq === listSeq) loading.value = false
  }
}

function applyFilters(): void {
  page.value = 1
  void load(true)
}

function clearFilters(): void {
  filterExecutor.value = -1
  filterJob.value = 0
  filterFrom.value = ''
  filterTo.value = ''
  triggerResult.value = 0
  logStatus.value = -1
  filterError.value = ''
  if (requiresJobId.value) {
    const first = filteredJobs.value[0]
    if (first) filterJob.value = first.id
  }
  applyFilters()
}

function setTab(next: LogTab): void {
  if (tab.value === next) return
  tab.value = next
  applyFilters()
}

function setLogStatus(status: number): void {
  logStatus.value = status
  applyFilters()
}

function toggleFailureQuick(): void {
  logStatus.value = logStatus.value === 2 ? -1 : 2
  applyFilters()
}

function onExecutorChange(): void {
  filterJob.value = 0
  if (requiresJobId.value) {
    const first = filteredJobs.value[0]
    if (first) filterJob.value = first.id
  }
  applyFilters()
}

function onPageSizeChange(): void {
  page.value = 1
  void load(true)
}

function goPage(target: number): void {
  const next = Math.min(pages.value, Math.max(1, target))
  if (next === page.value) return
  page.value = next
  void load(false)
}

async function refreshAll(): Promise<void> {
  await loadLookups()
  await load(false)
}

function openDetail(record: LogRecord, focusStack = false): void {
  detailRecord.value = record
  detailFocusStack.value = focusStack
}

function closeDetail(): void {
  detailRecord.value = null
  detailFocusStack.value = false
  void load(false)
}

function handleDetailChanged(): void {
  void load(false)
}

function openJob(payload: { jobId: number; jobGroup: number }): void {
  detailRecord.value = null
  navigate('tasks', { jobGroup: payload.jobGroup, jobId: payload.jobId })
}

function applyRouteParams(): void {
  const jobId = Number(routerState.params.jobId)
  if (Number.isInteger(jobId) && jobId > 0) filterJob.value = jobId
  const jobGroup = Number(routerState.params.jobGroup)
  if (Number.isInteger(jobGroup) && jobGroup > 0 && filterJob.value === 0) {
    filterExecutor.value = jobGroup
  }
  const status = Number(routerState.params.status)
  if ([1, 2, 3].includes(status)) {
    logStatus.value = status
    tab.value = 'execution'
  }
}

async function resetForInstance(): Promise<void> {
  detailRecord.value = null
  detailFocusStack.value = false
  page.value = 1
  filterExecutor.value = -1
  filterJob.value = 0
  filterFrom.value = ''
  filterTo.value = ''
  triggerResult.value = 0
  logStatus.value = -1
  filterError.value = ''
  rows.value = []
  total.value = 0
  error.value = ''
  applyRouteParams()
  await loadLookups()
  await load(true)
}

watch(activeInstanceId, () => void resetForInstance())
watch(
  () => activeInstance.value?.authenticated,
  (authenticated) => {
    if (authenticated) void resetForInstance()
    else {
      rows.value = []
      total.value = 0
      detailRecord.value = null
      executors.value = []
      jobs.value = []
      meta.value = null
    }
  },
)

onMounted(() => {
  void resetForInstance()
})

onBeforeUnmount(() => {
  listSeq += 1
  lookupSeq += 1
  if (listController) listController.abort()
})
</script>

<template>
  <div class="view-stack view-wide">
    <header class="panel toolbar">
      <div>
        <h2>{{ t('logs.title') }}</h2>
        <p class="muted">{{ tab === 'execution' ? t('logs.executionSubtitle') : t('logs.schedulerSubtitle') }}</p>
      </div>
      <div class="toolbar__actions">
        <span v-if="!detailRecord" class="muted">{{ t('logs.total', { total }) }}</span>
        <button class="btn btn--small" :disabled="loading || lookupsLoading || !canLoad" @click="refreshAll">
          {{ loading || lookupsLoading ? t('common.refreshing') : t('common.refresh') }}
        </button>
      </div>
    </header>

    <section v-if="!activeInstance" class="panel">
      <StatePanel kind="empty" :title="t('dashboard.noInstanceTitle')" :message="t('dashboard.noInstanceMessage')" />
      <div class="actions">
        <button class="btn btn--primary" @click="navigate('instances')">
          {{ t('dashboard.goInstances') }}
        </button>
      </div>
    </section>

    <section v-else-if="!activeInstance.authenticated" class="panel">
      <StatePanel
        kind="error"
        :title="t('dashboard.loginRequiredTitle')"
        :message="t('dashboard.loginRequiredMessage')"
      />
      <div class="actions">
        <button class="btn btn--primary" @click="navigate('instances')">
          {{ t('dashboard.goInstances') }}
        </button>
      </div>
    </section>

    <template v-else-if="detailRecord">
      <LogDetailWorkspace
        :open="true"
        :instance-id="activeInstanceId ?? ''"
        :record="detailRecord"
        :job-name="detailJobName"
        :executor-name="detailExecutorName"
        :focus-stack="detailFocusStack"
        @close="closeDetail"
        @changed="handleDetailChanged"
        @open-job="openJob"
      />
    </template>

    <template v-else>
      <section class="panel logs-filter-panel">
        <div class="logs-tabs">
          <button
            class="logs-tab"
            :class="{ 'logs-tab--active': tab === 'scheduler' }"
            @click="setTab('scheduler')"
          >
            {{ t('logs.tabScheduler') }}
          </button>
          <button
            class="logs-tab"
            :class="{ 'logs-tab--active': tab === 'execution' }"
            @click="setTab('execution')"
          >
            {{ t('logs.tabExecution') }}
          </button>
        </div>

        <div class="log-filter-grid">
          <label class="field">
            <span>{{ t('logs.executor') }}</span>
            <select v-model.number="filterExecutor" class="select" @change="onExecutorChange">
              <option :value="-1">{{ t('logs.executorAll') }}</option>
              <option v-for="executor in executors" :key="executor.id" :value="executor.id">
                {{ executor.title || executor.name || executor.appname }} (#{{ executor.id }})
              </option>
            </select>
          </label>
          <label class="field">
            <span>{{ t('logs.task') }}</span>
            <select v-model.number="filterJob" class="select" @change="applyFilters">
              <option :value="0">{{ t('logs.taskAll') }}</option>
              <option v-for="job in filteredJobs" :key="job.id" :value="job.id">
                #{{ job.id }} {{ job.name || job.jobDesc }}
              </option>
            </select>
          </label>
          <label class="field">
            <span>{{ t('logs.timeFrom') }}</span>
            <input v-model="filterFrom" class="input" type="datetime-local" />
          </label>
          <label class="field">
            <span>{{ t('logs.timeTo') }}</span>
            <input v-model="filterTo" class="input" type="datetime-local" />
          </label>

          <label v-if="tab === 'scheduler'" class="field">
            <span>{{ t('logs.triggerResult') }}</span>
            <select v-model.number="triggerResult" class="select" @change="applyFilters">
              <option :value="0">{{ t('logs.triggerAll') }}</option>
              <option :value="1">{{ t('logs.triggerSuccess') }}</option>
              <option :value="2">{{ t('logs.triggerFailed') }}</option>
            </select>
          </label>

          <div v-if="tab === 'execution'" class="field log-exec-status-filter">
            <span>{{ t('logs.execStatus') }}</span>
            <div class="status-tabs" role="tablist">
              <button
                class="status-tab"
                :class="{ 'status-tab--active': logStatus === -1 }"
                @click="setLogStatus(-1)"
              >
                {{ t('logs.filterAll') }}
              </button>
              <button
                class="status-tab"
                :class="{ 'status-tab--active': logStatus === 1 }"
                @click="setLogStatus(1)"
              >
                {{ t('logs.filterSuccess') }}
              </button>
              <button
                class="status-tab"
                :class="{ 'status-tab--active': logStatus === 2 }"
                @click="setLogStatus(2)"
              >
                {{ t('logs.filterFailure') }}
              </button>
              <button
                class="status-tab"
                :class="{ 'status-tab--active': logStatus === 3 }"
                @click="setLogStatus(3)"
              >
                {{ t('logs.filterRunning') }}
              </button>
            </div>
          </div>

          <div class="log-filter-actions">
            <button class="btn btn--small btn--primary" :disabled="loading" type="button" @click="applyFilters">
              {{ t('logs.search') }}
            </button>
            <button class="btn btn--small" :disabled="loading" type="button" @click="clearFilters">
              {{ t('logs.clear') }}
            </button>
            <button
              v-if="tab === 'execution'"
              class="btn btn--small log-failure-quick"
              :class="{ 'log-failure-quick--active': logStatus === 2 }"
              @click="toggleFailureQuick"
            >
              {{ t('logs.failureQuick') }}
            </button>
          </div>
        </div>

        <div class="logs-filter-meta">
          <span class="muted">{{ t('logs.total', { total }) }}</span>
          <label class="logs-page-size">
            <span class="muted">{{ t('logs.pageSize') }}</span>
            <select v-model.number="pageSize" class="select select--compact" @change="onPageSizeChange">
              <option v-for="size in pageSizeOptions" :key="size" :value="size">{{ size }}</option>
            </select>
          </label>
        </div>
        <p v-if="tab === 'scheduler' && triggerResult !== 0" class="muted logs-filter-note">
          {{ t('logs.triggerScanHint', { limit: meta?.log_trigger_filter_scan_limit ?? 1000 }) }}
        </p>
        <p v-if="lookupsWarning" class="notice notice--warn">{{ t('logs.lookupPartial') }}</p>
      </section>

      <p v-if="filterError" class="notice notice--warn">{{ filterError }}</p>
      <p v-if="error" class="notice notice--warn">
        {{ t('logs.loadFailed') }}：{{ error }}
        <button class="link-button notice__action" @click="load(true)">{{ t('common.retry') }}</button>
      </p>

      <section class="panel table-panel">
        <StatePanel v-if="loading && rows.length === 0" kind="loading" :message="t('common.loading')" />
        <div v-else-if="requiresJobId && filterJob === 0" class="chart-empty">{{ t('logs.requireJob') }}</div>
        <div v-else-if="rows.length === 0 && !error" class="chart-empty">
          {{ tab === 'scheduler' ? t('logs.empty') : t('logs.emptyExecution') }}
        </div>
        <div v-else class="table-scroll">
          <table v-if="tab === 'scheduler'" class="data-table log-table">
            <thead>
              <tr>
                <th>{{ t('logs.time') }}</th>
                <th>{{ t('logs.jobId') }} / {{ t('logs.jobName') }}</th>
                <th>{{ t('logs.executor') }}</th>
                <th>{{ t('logs.triggerResult') }}</th>
                <th>{{ t('logs.triggerMsg') }}</th>
                <th>{{ t('logs.executorAddress') }}</th>
                <th>{{ t('logs.execStatus') }}</th>
                <th>{{ t('logs.action') }}</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="record in rows" :key="record.id">
                <td class="mono">{{ formatDateTime(record.trigger_time) }}</td>
                <td>
                  <span class="cell-main">{{ record.job_name }}</span>
                  <span class="muted"> #{{ record.job_id }} · log #{{ record.id }}</span>
                </td>
                <td>{{ executorLabelFor(record.job_group) }}</td>
                <td>
                  <span :class="triggerResultInfo(record).cls">{{ t(triggerResultInfo(record).key) }}</span>
                </td>
                <td class="cell-ellipsis" :title="record.trigger_msg">{{ record.trigger_msg || '—' }}</td>
                <td class="mono cell-ellipsis" :title="record.executor_address">
                  {{ record.executor_address || '—' }}
                </td>
                <td>
                  <span :class="executionState(record).cls">{{ t(executionState(record).key) }}</span>
                </td>
                <td>
                  <button class="btn btn--small" @click="openDetail(record)">
                    {{ t('logs.viewDetail') }}
                  </button>
                </td>
              </tr>
            </tbody>
          </table>

          <table v-else class="data-table log-table log-table--execution">
            <thead>
              <tr>
                <th>{{ t('logs.executionTime') }}</th>
                <th>{{ t('logs.jobName') }}</th>
                <th>{{ t('logs.jobHandler') }}</th>
                <th>{{ t('logs.executorAddress') }}</th>
                <th>{{ t('logs.duration') }}</th>
                <th>{{ t('logs.execStatus') }}</th>
                <th>{{ t('logs.returnCode') }}</th>
                <th>{{ t('logs.failReason') }}</th>
                <th>{{ t('logs.action') }}</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="record in rows" :key="record.id">
                <td class="mono">{{ formatDateTime(record.trigger_time) }}</td>
                <td>
                  <span class="cell-main">{{ record.job_name }}</span>
                  <span class="muted"> #{{ record.job_id }}</span>
                </td>
                <td class="mono">{{ record.executor_handler || '—' }}</td>
                <td class="mono cell-ellipsis" :title="record.executor_address">
                  {{ record.executor_address || '—' }}
                </td>
                <td class="mono">{{ durationLabel(record) }}</td>
                <td>
                  <span :class="executionState(record).cls">{{ t(executionState(record).key) }}</span>
                </td>
                <td class="mono">{{ record.handle_code }}</td>
                <td class="cell-ellipsis" :title="recordFailureReason(record)">
                  {{ recordFailureReason(record) }}
                </td>
                <td class="log-row-actions">
                  <button class="btn btn--small" @click="openDetail(record)">
                    {{ t('logs.viewLog') }}
                  </button>
                  <button
                    v-if="isFailedRecord(record)"
                    class="btn btn--small"
                    @click="openDetail(record, true)"
                  >
                    {{ t('logs.viewStack') }}
                  </button>
                </td>
              </tr>
            </tbody>
          </table>
        </div>

        <div v-if="total > 0" class="log-pagination">
          <button class="btn btn--small" :disabled="page <= 1 || loading" @click="goPage(page - 1)">
            {{ t('pagination.prev') }}
          </button>
          <span class="muted">{{ t('pagination.page', { page, pages }) }}</span>
          <button class="btn btn--small" :disabled="page >= pages || loading" @click="goPage(page + 1)">
            {{ t('pagination.next') }}
          </button>
        </div>
      </section>
    </template>
  </div>
</template>
