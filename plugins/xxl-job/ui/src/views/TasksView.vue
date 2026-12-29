<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue'
import ConfirmDialog from '../components/ConfirmDialog.vue'
import JobEditorDrawer from '../components/JobEditorDrawer.vue'
import ManualTriggerDrawer from '../components/ManualTriggerDrawer.vue'
import StatePanel from '../components/StatePanel.vue'
import { t, type MessageKey } from '../i18n'
import { navigate, routerState } from '../router'
import { activeInstance, activeInstanceId } from '../stores/instances'
import { executorApi, jobApi } from '../services/api'
import { formatDateTime, jobName } from '../services/display'
import type { ExecutorRecord, JobRecord } from '../types'

const jobs = ref<JobRecord[]>([])
const total = ref(0)
const loading = ref(false)
const error = ref('')
const notice = ref('')
const executors = ref<ExecutorRecord[]>([])
const page = ref(0)
const pageSize = ref(20)
const editorOpen = ref(false)
const editingJob = ref<JobRecord | null>(null)
const triggerOpen = ref(false)
const triggerJob = ref<JobRecord | null>(null)
const deleteTarget = ref<JobRecord | null>(null)
const stopTarget = ref<JobRecord | null>(null)
const startTarget = ref<JobRecord | null>(null)
const showDeleteConfirm = ref(false)
const showStopConfirm = ref(false)
const showStartConfirm = ref(false)
const actionBusy = reactive<Record<string, boolean>>({})

const filters = reactive({
  keyword: '',
  jobGroup: -1,
  executorHandler: '',
  triggerStatus: -1,
  author: '',
})

let controller: AbortController | null = null
let requestSeq = 0
let noticeTimer: number | null = null

const canLoad = computed(() => !!activeInstance.value?.authenticated)
const pages = computed(() => Math.max(1, Math.ceil(total.value / pageSize.value)))
const hasPrev = computed(() => page.value > 0)
const hasNext = computed(() => (page.value + 1) * pageSize.value < total.value)

function errorMessage(err: unknown): string {
  if (err && typeof err === 'object') {
    const e = err as { code?: string; message?: string }
    if (e.code || e.message) return `${e.code ? `[${e.code}] ` : ''}${e.message ?? ''}`
  }
  return err instanceof Error ? err.message : String(err)
}

function isCancelled(err: unknown): boolean {
  return !!err && typeof err === 'object' && (err as { code?: string }).code === 'CANCELLED'
}

function resultMessage(value: unknown): string {
  if (typeof value === 'string') return value.trim()
  if (value === null || value === undefined) return ''
  try {
    return JSON.stringify(value)
  } catch {
    return String(value)
  }
}

function showNotice(text: string): void {
  notice.value = text
  if (noticeTimer !== null) window.clearTimeout(noticeTimer)
  noticeTimer = window.setTimeout(() => {
    notice.value = ''
    noticeTimer = null
  }, 6000)
}

function glueLabel(value: string | undefined): string {
  if (!value) return '—'
  return t(`options.glue.${value}` as MessageKey)
}

function scheduleLabel(job: JobRecord): string {
  const type = job.scheduleType || 'NONE'
  const typeLabel = t(`options.schedule.${type}` as MessageKey)
  if (type === 'NONE') return typeLabel
  return `${typeLabel} · ${job.scheduleConf ?? ''}`
}

function executorLabel(jobGroup: number | undefined): string {
  if (!jobGroup) return '—'
  const group = executors.value.find((item) => item.id === jobGroup)
  if (!group) return `#${jobGroup}`
  return group.title || group.appname || `#${group.id}`
}

function rowBusy(id: number): boolean {
  return Object.keys(actionBusy).some((key) => key.startsWith(`${id}:`) && actionBusy[key])
}

function displayName(job: JobRecord): string {
  return jobName(job) || t('tasks.unnamed')
}

async function loadExecutors(): Promise<void> {
  const instanceId = activeInstanceId.value
  if (!instanceId || !canLoad.value) {
    executors.value = []
    return
  }
  try {
    const page = await executorApi.list({ instanceId, offset: 0, pagesize: 200 })
    executors.value = page.items
  } catch {
    executors.value = []
  }
}

async function loadJobs(resetPage = false): Promise<void> {
  const instanceId = activeInstanceId.value
  if (!instanceId || !canLoad.value) {
    jobs.value = []
    total.value = 0
    return
  }
  if (resetPage) page.value = 0
  if (controller) controller.abort()
  const seq = ++requestSeq
  controller = new AbortController()
  loading.value = true
  error.value = ''
  try {
    const result = await jobApi.list(
      {
        instanceId,
        keyword: filters.keyword.trim(),
        jobGroup: filters.jobGroup,
        executorHandler: filters.executorHandler.trim(),
        triggerStatus: filters.triggerStatus,
        author: filters.author.trim(),
        offset: page.value * pageSize.value,
        pagesize: pageSize.value,
      },
      controller.signal,
    )
    if (seq !== requestSeq) return
    jobs.value = result.items
    total.value = result.total
    const maxPage = Math.max(0, Math.ceil(result.total / pageSize.value) - 1)
    if (page.value > maxPage) {
      page.value = maxPage
      await loadJobs(false)
    }
  } catch (err) {
    if (seq === requestSeq && !isCancelled(err)) error.value = errorMessage(err)
  } finally {
    if (seq === requestSeq) loading.value = false
  }
}

function applyFilters(): void {
  void loadJobs(true)
}

function resetFilters(): void {
  filters.keyword = ''
  filters.jobGroup = -1
  filters.executorHandler = ''
  filters.triggerStatus = -1
  filters.author = ''
  page.value = 0
}

function clearFilters(): void {
  resetFilters()
  void loadJobs(true)
}

function onPageSizeChange(): void {
  page.value = 0
  void loadJobs(true)
}

function prevPage(): void {
  if (!hasPrev.value) return
  page.value -= 1
  void loadJobs(false)
}

function nextPage(): void {
  if (!hasNext.value) return
  page.value += 1
  void loadJobs(false)
}

function openCreate(): void {
  editingJob.value = null
  editorOpen.value = true
}

function openEdit(job: JobRecord): void {
  editingJob.value = job
  editorOpen.value = true
}

function openTrigger(job: JobRecord): void {
  triggerJob.value = job
  triggerOpen.value = true
}

async function onJobSaved(payload: { created: boolean; name: string }): Promise<void> {
  editorOpen.value = false
  editingJob.value = null
  showNotice(t(payload.created ? 'jobEditor.savedCreate' : 'jobEditor.savedUpdate'))
  await loadJobs(payload.created)
}

async function performAction(
  job: JobRecord,
  action: 'start' | 'stop',
  runner: () => Promise<unknown>,
): Promise<void> {
  const key = `${job.id}:${action}`
  if (actionBusy[key]) return
  actionBusy[key] = true
  error.value = ''
  try {
    const result = await runner()
    const actionLabel = t(action === 'start' ? 'tasks.start' : 'tasks.stop')
    showNotice(
      t('tasks.actionDone', {
        action: actionLabel,
        message: resultMessage(result) || t('tasks.actionSuccess'),
      }),
    )
    await loadJobs(false)
  } catch (err) {
    error.value = errorMessage(err)
  } finally {
    actionBusy[key] = false
  }
}

function startJob(job: JobRecord): void {
  if (activeInstance.value?.is_production) {
    startTarget.value = job
    showStartConfirm.value = true
    return
  }
  void performAction(job, 'start', () => jobApi.start(activeInstanceId.value ?? '', job.id))
}

async function confirmStart(): Promise<void> {
  const job = startTarget.value
  showStartConfirm.value = false
  startTarget.value = null
  if (!job) return
  await performAction(job, 'start', () => jobApi.start(activeInstanceId.value ?? '', job.id))
}

function askStop(job: JobRecord): void {
  stopTarget.value = job
  showStopConfirm.value = true
}

async function confirmStop(): Promise<void> {
  const job = stopTarget.value
  showStopConfirm.value = false
  stopTarget.value = null
  if (!job) return
  await performAction(job, 'stop', () => jobApi.stop(activeInstanceId.value ?? '', job.id))
}

function askDelete(job: JobRecord): void {
  deleteTarget.value = job
  showDeleteConfirm.value = true
}

async function confirmDelete(): Promise<void> {
  const job = deleteTarget.value
  showDeleteConfirm.value = false
  deleteTarget.value = null
  if (!job) return
  const key = `${job.id}:delete`
  actionBusy[key] = true
  error.value = ''
  try {
    const result = await jobApi.remove(activeInstanceId.value ?? '', job.id)
    showNotice(
      t('tasks.actionDone', {
        action: t('tasks.delete'),
        message: resultMessage(result) || t('tasks.deleted'),
      }),
    )
    await loadJobs(false)
  } catch (err) {
    error.value = errorMessage(err)
  } finally {
    actionBusy[key] = false
  }
}

function openLogsFromTrigger(jobId: number): void {
  triggerOpen.value = false
  triggerJob.value = null
  navigate('logs', { jobId })
}

function openLogs(job: JobRecord): void {
  navigate('logs', { jobId: job.id })
}

watch(activeInstanceId, () => {
  resetFilters()
  void loadExecutors()
  void loadJobs(true)
})

watch(
  () => activeInstance.value?.authenticated,
  (authenticated) => {
    if (authenticated) {
      void (async () => {
        await applyRouteJob()
        void loadExecutors()
        void loadJobs(true)
      })()
    } else {
      jobs.value = []
      executors.value = []
    }
  },
)

let routeJobId: number | null = null

function applyRouteParams(): void {
  const jobGroup = Number(routerState.params.jobGroup)
  if (Number.isInteger(jobGroup) && jobGroup > 0) filters.jobGroup = jobGroup
  const jobId = Number(routerState.params.jobId)
  routeJobId = Number.isInteger(jobId) && jobId > 0 ? jobId : null
}

async function applyRouteJob(): Promise<void> {
  if (routeJobId === null || !canLoad.value || !activeInstanceId.value) return
  const targetId = routeJobId
  routeJobId = null
  try {
    const job = await jobApi.get(activeInstanceId.value, targetId)
    const jobGroup = Number(job.jobGroup)
    if (Number.isFinite(jobGroup) && jobGroup > 0) filters.jobGroup = jobGroup
    filters.keyword = jobName(job)
  } catch {
    // 目标任务可能已被删除，保留 jobGroup 过滤。
  }
}

onMounted(() => {
  applyRouteParams()
  if (canLoad.value) {
    void (async () => {
      await applyRouteJob()
      void loadExecutors()
      void loadJobs(true)
    })()
  }
})

onBeforeUnmount(() => {
  requestSeq += 1
  if (controller) controller.abort()
  if (noticeTimer !== null) window.clearTimeout(noticeTimer)
})
</script>

<template>
  <div class="view-stack view-wide">
    <header class="panel toolbar">
      <div>
        <h2>{{ t('tasks.title') }}</h2>
        <p class="muted">{{ t('tasks.subtitle') }}</p>
      </div>
      <div class="toolbar__actions">
        <span class="muted">{{ t('tasks.total', { total }) }}</span>
        <button class="btn btn--small" :disabled="loading || !canLoad" @click="loadJobs(false)">
          {{ loading ? t('common.refreshing') : t('tasks.refresh') }}
        </button>
        <button class="btn btn--primary" :disabled="!canLoad" @click="openCreate">
          {{ t('tasks.new') }}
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

    <template v-else>
      <div class="panel task-filter-bar">
        <label class="field">
          <span>{{ t('tasks.filter.name') }}</span>
          <input v-model="filters.keyword" class="input" :placeholder="t('tasks.searchPlaceholder')" @keyup.enter="applyFilters" />
        </label>
        <label class="field">
          <span>{{ t('tasks.filter.executor') }}</span>
          <select v-model.number="filters.jobGroup" class="select">
            <option :value="-1">{{ t('tasks.filter.allExecutors') }}</option>
            <option v-for="executor in executors" :key="executor.id" :value="executor.id">
              {{ executor.title || executor.appname }} (#{{ executor.id }})
            </option>
          </select>
        </label>
        <label class="field">
          <span>{{ t('tasks.filter.handler') }}</span>
          <input v-model="filters.executorHandler" class="input" placeholder="demoJobHandler" @keyup.enter="applyFilters" />
        </label>
        <label class="field">
          <span>{{ t('tasks.filter.status') }}</span>
          <select v-model.number="filters.triggerStatus" class="select">
            <option :value="-1">{{ t('tasks.filter.allStatuses') }}</option>
            <option :value="1">{{ t('tasks.running') }}</option>
            <option :value="0">{{ t('tasks.stopped') }}</option>
          </select>
        </label>
        <label class="field">
          <span>{{ t('tasks.filter.author') }}</span>
          <input v-model="filters.author" class="input" @keyup.enter="applyFilters" />
        </label>
        <div class="task-filter-bar__actions">
          <button class="btn btn--primary" :disabled="loading" type="button" @click="applyFilters">
            {{ t('tasks.filter.search') }}
          </button>
          <button class="btn" type="button" @click="clearFilters">{{ t('tasks.filter.clear') }}</button>
        </div>
      </div>

      <p v-if="notice" class="notice">{{ notice }}</p>
      <p v-if="error" class="notice notice--warn">
        {{ error }}
        <button class="link-button notice__action" @click="loadJobs(false)">{{ t('common.retry') }}</button>
      </p>

      <section class="panel table-panel">
        <div class="table-toolbar">
          <label class="inline-field">
            <span class="muted">{{ t('tasks.pageSize') }}</span>
            <select v-model.number="pageSize" class="select" @change="onPageSizeChange">
              <option :value="10">10</option>
              <option :value="20">20</option>
              <option :value="50">50</option>
              <option :value="100">100</option>
            </select>
          </label>
          <span class="muted">{{ t('tasks.pageInfo', { page: page + 1, pages }) }}</span>
        </div>

        <StatePanel v-if="loading && jobs.length === 0" kind="loading" :message="t('common.loading')" />
        <div v-else-if="jobs.length === 0 && !error" class="chart-empty">{{ t('tasks.empty') }}</div>
        <div v-else class="table-scroll">
          <table class="data-table task-table">
            <thead>
              <tr>
                <th>{{ t('tasks.id') }}</th>
                <th>{{ t('tasks.name') }}</th>
                <th>{{ t('tasks.filter.executor') }}</th>
                <th>{{ t('tasks.mode') }}</th>
                <th>{{ t('tasks.status') }}</th>
                <th>{{ t('tasks.schedule') }}</th>
                <th>{{ t('tasks.handler') }}</th>
                <th>{{ t('tasks.author') }}</th>
                <th>{{ t('tasks.createdAt') }}</th>
                <th>{{ t('tasks.updatedAt') }}</th>
                <th>{{ t('tasks.actions') }}</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="job in jobs" :key="job.id">
                <td class="mono">{{ job.id }}</td>
                <td>
                  <span class="cell-main">{{ displayName(job) }}</span>
                  <span v-if="job.alarmEmail" class="muted table-sub">{{ job.alarmEmail }}</span>
                </td>
                <td>{{ executorLabel(job.jobGroup) }}</td>
                <td><span class="status status--muted">{{ glueLabel(job.glueType) }}</span></td>
                <td>
                  <span :class="job.triggerStatus === 1 ? 'status status--success' : 'status status--muted'">
                    {{ job.triggerStatus === 1 ? t('tasks.running') : t('tasks.stopped') }}
                  </span>
                </td>
                <td class="mono cell-ellipsis" :title="scheduleLabel(job)">{{ scheduleLabel(job) }}</td>
                <td class="mono">{{ job.executorHandler || '—' }}</td>
                <td>{{ job.author || '—' }}</td>
                <td class="mono">{{ formatDateTime(job.addTime) }}</td>
                <td class="mono">{{ formatDateTime(job.updateTime) }}</td>
                <td>
                  <div class="row-actions">
                    <button
                      class="btn btn--small"
                      :disabled="rowBusy(job.id)"
                      @click="openEdit(job)"
                    >
                      {{ t('tasks.edit') }}
                    </button>
                    <button
                      v-if="job.triggerStatus === 1"
                      class="btn btn--small btn--danger"
                      :disabled="rowBusy(job.id)"
                      @click="askStop(job)"
                    >
                      {{ t('tasks.stop') }}
                    </button>
                    <button
                      v-else
                      class="btn btn--small"
                      :disabled="rowBusy(job.id)"
                      @click="startJob(job)"
                    >
                      {{ t('tasks.start') }}
                    </button>
                    <button
                      class="btn btn--small"
                      :disabled="rowBusy(job.id)"
                      @click="openTrigger(job)"
                    >
                      {{ t('tasks.trigger') }}
                    </button>
                    <button class="btn btn--small" @click="openLogs(job)">
                      {{ t('tasks.viewLogs') }}
                    </button>
                    <button
                      class="btn btn--small btn--danger"
                      :disabled="rowBusy(job.id)"
                      @click="askDelete(job)"
                    >
                      {{ t('tasks.delete') }}
                    </button>
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
        </div>

        <div class="pager">
          <button class="btn btn--small" :disabled="!hasPrev || loading" @click="prevPage">
            {{ t('tasks.prev') }}
          </button>
          <span class="muted">{{ t('tasks.pageInfo', { page: page + 1, pages }) }}</span>
          <button class="btn btn--small" :disabled="!hasNext || loading" @click="nextPage">
            {{ t('tasks.next') }}
          </button>
        </div>
      </section>
    </template>

    <JobEditorDrawer
      :open="editorOpen"
      :instance-id="activeInstanceId ?? ''"
      :job="editingJob"
      :executors="executors"
      @close="editorOpen = false"
      @saved="onJobSaved"
    />

    <ManualTriggerDrawer
      :open="triggerOpen"
      :instance-id="activeInstanceId ?? ''"
      :job="triggerJob"
      @close="triggerOpen = false"
      @open-logs="openLogsFromTrigger"
    />

    <ConfirmDialog
      :open="showDeleteConfirm"
      :title="t('tasks.confirmDeleteTitle')"
      :message="t('tasks.confirmDeleteMessage', { name: deleteTarget ? displayName(deleteTarget) : '' })"
      :confirm-text="t('tasks.confirmDelete')"
      :cancel-text="t('common.close')"
      danger
      :production="!!activeInstance?.is_production"
      :busy="!!deleteTarget && rowBusy(deleteTarget.id)"
      @confirm="confirmDelete"
      @cancel="showDeleteConfirm = false"
    />

    <ConfirmDialog
      :open="showStartConfirm"
      :title="t('tasks.confirmStartTitle')"
      :message="t('tasks.confirmStartMessage', { name: startTarget ? displayName(startTarget) : '' })"
      :confirm-text="t('tasks.confirmStart')"
      :cancel-text="t('common.close')"
      :production="!!activeInstance?.is_production"
      :busy="!!startTarget && rowBusy(startTarget.id)"
      @confirm="confirmStart"
      @cancel="showStartConfirm = false"
    />

    <ConfirmDialog
      :open="showStopConfirm"
      :title="t('tasks.confirmStopTitle')"
      :message="t('tasks.confirmStopMessage', { name: stopTarget ? displayName(stopTarget) : '' })"
      :confirm-text="t('tasks.confirmStop')"
      :cancel-text="t('common.close')"
      :production="!!activeInstance?.is_production"
      :busy="!!stopTarget && rowBusy(stopTarget.id)"
      @confirm="confirmStop"
      @cancel="showStopConfirm = false"
    />
  </div>
</template>
