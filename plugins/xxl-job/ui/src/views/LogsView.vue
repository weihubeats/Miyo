<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import AppIcon from '../components/AppIcon.vue'
import AppSelect from '../components/AppSelect.vue'
import LogDetailWorkspace from '../components/LogDetailWorkspace.vue'
import PageHeader from '../components/PageHeader.vue'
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
const jobSelectOptions = computed(() => [
  { value: 0, label: t('logs.taskAll') },
  ...filteredJobs.value.map((job) => ({
    value: job.id,
    label: `#${job.id} ${job.name || job.jobDesc || ''}`.trim(),
  })),
])
const executorSelectOptions = computed(() => [
  { value: -1, label: t('logs.executorAll') },
  ...executors.value.map((executor) => ({
    value: executor.id,
    label: `${executor.title || executor.name || executor.appname} (#${executor.id})`,
  })),
])
const triggerSelectOptions = computed(() => [
  { value: 0, label: t('logs.triggerAll') },
  { value: 1, label: t('logs.triggerSuccess') },
  { value: 2, label: t('logs.triggerFailed') },
])
const statusSelectOptions = computed(() => [
  { value: -1, label: t('logs.filterAll') },
  { value: 1, label: t('logs.filterSuccess') },
  { value: 2, label: t('logs.filterFailure') },
  { value: 3, label: t('logs.filterRunning') },
])
const pageSizeSelectOptions = pageSizeOptions.map((size) => ({ value: size, label: String(size) }))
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
    return { key: 'logs.triggerSuccess', cls: 'badge badge--running' }
  }
  return { key: 'logs.triggerFailed', cls: 'badge badge--error' }
}

function executionState(record: LogRecord): StatusInfo {
  if (record.handle_code === 200) {
    return { key: 'detail.success', cls: 'badge badge--running' }
  }
  if (record.handle_code === 0) {
    if (record.trigger_code === 200) {
      return { key: 'detail.running', cls: 'badge badge--starting' }
    }
    return { key: 'logs.notExecuted', cls: 'badge badge--idle' }
  }
  return { key: 'detail.failed', cls: 'badge badge--error' }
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
        logStatus: logStatus.value,
        triggerResult: triggerResult.value,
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

function openDiagnosis(record: LogRecord): void {
  detailRecord.value = null
  navigate('diagnosis', {
    logId: record.id,
    jobId: record.job_id,
    jobGroup: record.job_group,
  })
}

function openDiagnosisFromDetail(): void {
  if (detailRecord.value) openDiagnosis(detailRecord.value)
}

function openExecutor(payload: { executorId: number }): void {
  detailRecord.value = null
  navigate('executors', { executorId: payload.executorId })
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
  <div class="view-stack view-wide logs-workbench">
    <PageHeader
      class="toolbar logs-header"
      :title="t('logs.title')"
      :description="tab === 'execution' ? t('logs.executionSubtitle') : t('logs.schedulerSubtitle')"
    >
      <template #actions>
        <button class="btn btn--small" :disabled="loading || lookupsLoading || !canLoad" @click="refreshAll">
          <AppIcon name="refresh" :size="15" />
          {{ loading || lookupsLoading ? t('common.refreshing') : t('common.refresh') }}
        </button>
      </template>
      <template #meta>
        <div class="logs-context">
          <div class="logs-context__item">
            <span class="logs-context__label">{{ t('dashboard.context.instance') }}</span>
            <strong :title="activeInstance?.name">{{ activeInstance?.name ?? '—' }}</strong>
          </div>
          <span class="logs-context__pill">{{ t('logs.total', { total }) }}</span>
          <span v-if="detailRecord" class="logs-context__pill">
            {{ t('logs.detailOpened') }} · #{{ detailRecord.id }}
          </span>
        </div>
      </template>
    </PageHeader>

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
        @open-executor="openExecutor"
        @open-diagnosis="openDiagnosisFromDetail"
      />
    </template>

    <template v-else>
      <div class="logs-mode-bar">
        <div class="logs-tabs logs-tabs--modern" role="tablist" :aria-label="t('logs.title')">
          <button
            class="logs-tab"
            :class="{ 'logs-tab--active': tab === 'scheduler' }"
            type="button"
            role="tab"
            :aria-selected="tab === 'scheduler'"
            @click="setTab('scheduler')"
          >
            <AppIcon name="logs" :size="15" />
            {{ t('logs.tabScheduler') }}
          </button>
          <button
            class="logs-tab"
            :class="{ 'logs-tab--active': tab === 'execution' }"
            type="button"
            role="tab"
            :aria-selected="tab === 'execution'"
            @click="setTab('execution')"
          >
            <AppIcon name="activity" :size="15" />
            {{ t('logs.tabExecution') }}
          </button>
        </div>
      </div>

      <section class="panel logs-filter-panel">
        <div class="log-filter-grid logs-filter-grid--modern">
          <label class="field">
            <span>{{ t('logs.task') }}</span>
            <AppSelect
              v-model="filterJob"
              :options="jobSelectOptions"
              :aria-label="t('logs.task')"
              @change="applyFilters"
            />
          </label>
          <label class="field">
            <span>{{ t('logs.executor') }}</span>
            <AppSelect
              v-model="filterExecutor"
              :options="executorSelectOptions"
              :aria-label="t('logs.executor')"
              @change="onExecutorChange"
            />
          </label>
          <label class="field">
            <span>{{ t('logs.timeFrom') }}</span>
            <input v-model="filterFrom" class="input" type="datetime-local" />
          </label>
          <label class="field">
            <span>{{ t('logs.timeTo') }}</span>
            <input v-model="filterTo" class="input" type="datetime-local" />
          </label>
          <label class="field">
            <span>{{ t('logs.triggerResult') }}</span>
            <AppSelect
              v-model="triggerResult"
              :options="triggerSelectOptions"
              :aria-label="t('logs.triggerResult')"
              @change="applyFilters"
            />
          </label>
          <label class="field">
            <span>{{ t('logs.execStatus') }}</span>
            <AppSelect
              v-model="logStatus"
              :options="statusSelectOptions"
              :aria-label="t('logs.execStatus')"
              @change="applyFilters"
            />
          </label>
        </div>

        <div class="logs-filter-footer">
          <div class="logs-filter-footer__left">
            <span class="muted">{{ t('logs.total', { total }) }}</span>
            <label class="logs-page-size">
              <span class="muted">{{ t('logs.pageSize') }}</span>
              <AppSelect
                v-model="pageSize"
                :options="pageSizeSelectOptions"
                compact
                :aria-label="t('logs.pageSize')"
                @change="onPageSizeChange"
              />
            </label>
          </div>
          <div class="log-filter-actions">
            <button
              class="btn btn--small log-failure-quick"
              :class="{ 'log-failure-quick--active': logStatus === 2 }"
              type="button"
              @click="toggleFailureQuick"
            >
              <AppIcon name="shield" :size="14" />
              {{ t('logs.failureQuick') }}
            </button>
            <button class="btn btn--small btn--primary" :disabled="loading" type="button" @click="applyFilters">
              <AppIcon name="search" :size="15" />
              {{ t('logs.search') }}
            </button>
            <button class="btn btn--small" :disabled="loading" type="button" @click="clearFilters">
              <AppIcon name="x" :size="14" />
              {{ t('logs.clear') }}
            </button>
          </div>
        </div>

        <p v-if="triggerResult !== 0" class="muted logs-filter-note">
          {{ t('logs.triggerScanHint', { limit: meta?.log_trigger_filter_scan_limit ?? 1000 }) }}
        </p>
        <p v-if="lookupsWarning" class="notice notice--warn">{{ t('logs.lookupPartial') }}</p>
      </section>

      <p v-if="filterError" class="notice notice--warn">{{ filterError }}</p>
      <p v-if="error" class="notice notice--warn">
        {{ t('logs.loadFailed') }}：{{ error }}
        <button class="link-button notice__action" @click="load(true)">{{ t('common.retry') }}</button>
      </p>

      <section class="panel table-panel logs-table-panel">
        <div class="table-toolbar">
          <span class="logs-table-title">{{ tab === 'execution' ? t('logs.tabExecution') : t('logs.tabScheduler') }}</span>
        </div>

        <StatePanel v-if="loading && rows.length === 0" kind="loading" :message="t('common.loading')" />
        <StatePanel
          v-else-if="requiresJobId && filterJob === 0"
          kind="empty"
          :title="t('logs.requireJob')"
        />
        <StatePanel
          v-else-if="rows.length === 0 && !error"
          kind="empty"
          :title="tab === 'scheduler' ? t('logs.empty') : t('logs.emptyExecution')"
        />
        <div v-else class="table-scroll logs-table-scroll">
          <table class="data-table log-table log-table--modern">
            <thead>
              <tr>
                <th class="log-col-job">{{ t('logs.jobName') }}</th>
                <th class="log-col-jobid">{{ t('logs.jobId') }}</th>
                <th class="log-col-executor">{{ t('logs.executor') }}</th>
                <th class="log-col-time">{{ t('logs.time') }}</th>
                <th class="log-col-duration">{{ t('logs.duration') }}</th>
                <th class="log-col-result">{{ t('logs.triggerResult') }}</th>
                <th class="log-col-result">{{ t('logs.execStatus') }}</th>
                <th class="log-col-actions">{{ t('logs.action') }}</th>
              </tr>
            </thead>
            <tbody>
              <tr
                v-for="record in rows"
                :key="record.id"
                class="clickable-row"
                tabindex="0"
                @click="openDetail(record)"
                @keydown.enter="openDetail(record)"
              >
                <td class="log-cell log-cell--job">
                  <span class="cell-main log-ellipsis" :title="record.job_name || ''">{{ record.job_name }}</span>
                  <span class="muted table-sub log-ellipsis" :title="record.executor_handler || ''">
                    {{ record.executor_handler || '—' }}
                  </span>
                </td>
                <td class="mono log-id-cell">#{{ record.job_id }}</td>
                <td class="log-cell">
                  <span class="log-ellipsis" :title="executorLabelFor(record.job_group)">
                    {{ executorLabelFor(record.job_group) }}
                  </span>
                  <span class="muted table-sub log-ellipsis">#{{ record.job_group }}</span>
                </td>
                <td class="mono log-time-cell">{{ formatDateTime(record.trigger_time) }}</td>
                <td class="mono log-duration-cell">{{ durationLabel(record) }}</td>
                <td>
                  <span class="badge" :class="triggerResultInfo(record).cls">
                    <i class="status-dot" />{{ t(triggerResultInfo(record).key) }}
                  </span>
                </td>
                <td class="log-cell">
                  <span class="badge" :class="executionState(record).cls">
                    <i class="status-dot" />{{ t(executionState(record).key) }}
                  </span>
                  <span
                    v-if="isFailedRecord(record)"
                    class="muted table-sub log-ellipsis"
                    :title="recordFailureReason(record)"
                  >
                    {{ recordFailureReason(record) }}
                  </span>
                </td>
                <td class="log-row-actions">
                  <button
                    class="btn btn--small"
                    type="button"
                    @click.stop="openDetail(record)"
                  >
                    <AppIcon name="logs" :size="13" />
                    {{ tab === 'scheduler' ? t('logs.viewDetail') : t('logs.viewLog') }}
                  </button>
                  <button
                    v-if="isFailedRecord(record)"
                    class="btn btn--small log-stack-action"
                    type="button"
                    @click.stop="openDetail(record, true)"
                  >
                    {{ t('logs.viewStack') }}
                  </button>
                  <button
                    v-if="isFailedRecord(record)"
                    class="btn btn--small log-diagnose-action"
                    type="button"
                    @click.stop="openDiagnosis(record)"
                  >
                    <AppIcon name="shield" :size="13" />
                    {{ t('logs.diagnose') }}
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
