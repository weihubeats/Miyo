<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue'
import AppIcon from '../components/AppIcon.vue'
import AppSelect from '../components/AppSelect.vue'
import BatchJobDialog from '../components/BatchJobDialog.vue'
import ConfirmDialog from '../components/ConfirmDialog.vue'
import JobEditorDrawer from '../components/JobEditorDrawer.vue'
import ManualTriggerDrawer from '../components/ManualTriggerDrawer.vue'
import PageHeader from '../components/PageHeader.vue'
import StatePanel from '../components/StatePanel.vue'
import TaskDependencyDrawer from '../components/TaskDependencyDrawer.vue'
import { t, type MessageKey } from '../i18n'
import { navigate, routerState } from '../router'
import { activeInstance, activeInstanceId } from '../stores/instances'
import { recordAudit } from '../stores/audit'
import { executorApi, jobApi } from '../services/api'
import {
  createBatchJobQueue,
  type BatchAction,
  type BatchJobQueue,
  type BatchJobTarget,
  type BatchProgress,
} from '../services/batchJobs'
import { formatDateTime, jobName } from '../services/display'
import type { ExecutorRecord, JobRecord } from '../types'

const jobs = ref<JobRecord[]>([])
const total = ref(0)
const loading = ref(false)
const error = ref('')
const notice = ref('')
const executors = ref<ExecutorRecord[]>([])
const executorFilterOptions = computed(() => [
  { value: -1, label: t('tasks.filter.allExecutors') },
  ...executors.value.map((executor) => ({
    value: executor.id,
    label: `${executor.title || executor.appname} (#${executor.id})`,
  })),
])
const statusFilterOptions = computed(() => [
  { value: -1, label: t('tasks.filter.allStatuses') },
  { value: 1, label: t('tasks.running') },
  { value: 0, label: t('tasks.stopped') },
])
const pageSizeSelectOptions = [10, 20, 50, 100].map((size) => ({ value: size, label: String(size) }))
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
const openMenuId = ref<number | null>(null)
const menuPosition = ref<{ top: number; right: number } | null>(null)
const menuJob = computed(() => jobs.value.find((job) => job.id === openMenuId.value) ?? null)
const taskStats = reactive<{ running: number | null; stopped: number | null }>({
  running: null,
  stopped: null,
})
const selectedJobs = ref<JobRecord[]>([])
const batchOpen = ref(false)
const batchPhase = ref<'confirm' | 'running' | 'done'>('confirm')
const batchAction = ref<BatchAction>('start')
const batchTargets = ref<BatchJobTarget[]>([])
const batchProgress = ref<BatchProgress | null>(null)
let batchQueue: BatchJobQueue | null = null
let batchRunSeq = 0
const dependencyOpen = ref(false)
const dependencyFocusJob = ref<JobRecord | null>(null)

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

type FilterKey = 'keyword' | 'jobGroup' | 'executorHandler' | 'triggerStatus' | 'author'

const activeFilters = computed<Array<{ key: FilterKey; label: string; value: string }>>(() => {
  const chips: Array<{ key: FilterKey; label: string; value: string }> = []
  if (filters.keyword.trim()) {
    chips.push({ key: 'keyword', label: t('tasks.filter.name'), value: filters.keyword.trim() })
  }
  if (filters.jobGroup !== -1) {
    chips.push({
      key: 'jobGroup',
      label: t('tasks.filter.executor'),
      value: executorLabel(filters.jobGroup),
    })
  }
  if (filters.executorHandler.trim()) {
    chips.push({
      key: 'executorHandler',
      label: t('tasks.filter.handler'),
      value: filters.executorHandler.trim(),
    })
  }
  if (filters.triggerStatus !== -1) {
    chips.push({
      key: 'triggerStatus',
      label: t('tasks.filter.status'),
      value: filters.triggerStatus === 1 ? t('tasks.running') : t('tasks.stopped'),
    })
  }
  if (filters.author.trim()) {
    chips.push({ key: 'author', label: t('tasks.filter.author'), value: filters.author.trim() })
  }
  return chips
})

const hasActiveFilters = computed(() => activeFilters.value.length > 0)
const selectedIds = computed(() => new Set(selectedJobs.value.map((job) => job.id)))
const selectedCount = computed(() => selectedJobs.value.length)
const allPageSelected = computed(
  () => jobs.value.length > 0 && jobs.value.every((job) => selectedIds.value.has(job.id)),
)
const somePageSelected = computed(() => jobs.value.some((job) => selectedIds.value.has(job.id)))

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
    if (activeInstanceId.value !== instanceId) return
    executors.value = page.items
  } catch {
    if (activeInstanceId.value === instanceId) executors.value = []
  }
}

async function loadTaskStats(instanceId: string, seq: number, signal: AbortSignal): Promise<void> {
  const base = {
    instanceId,
    keyword: filters.keyword.trim(),
    jobGroup: filters.jobGroup,
    executorHandler: filters.executorHandler.trim(),
    author: filters.author.trim(),
    offset: 0,
    pagesize: 1,
  }
  try {
    const [runningPage, stoppedPage] = await Promise.all([
      jobApi.list({ ...base, triggerStatus: 1 }, signal),
      jobApi.list({ ...base, triggerStatus: 0 }, signal),
    ])
    if (seq !== requestSeq) return
    taskStats.running = runningPage.total
    taskStats.stopped = stoppedPage.total
  } catch (err) {
    if (seq !== requestSeq || isCancelled(err)) return
    taskStats.running = null
    taskStats.stopped = null
  }
}

async function loadJobs(resetPage = false): Promise<void> {
  const instanceId = activeInstanceId.value
  if (!instanceId || !canLoad.value) {
    jobs.value = []
    total.value = 0
    taskStats.running = null
    taskStats.stopped = null
    return
  }
  if (resetPage) page.value = 0
  if (controller) controller.abort()
  const seq = ++requestSeq
  controller = new AbortController()
  loading.value = true
  error.value = ''
  void loadTaskStats(instanceId, seq, controller.signal)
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
    if (selectedJobs.value.length > 0) {
      const byId = new Map(jobs.value.map((job) => [job.id, job]))
      selectedJobs.value = selectedJobs.value.map((item) => byId.get(item.id) ?? item)
    }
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

function isSelected(jobId: number): boolean {
  return selectedIds.value.has(jobId)
}

function toggleSelection(job: JobRecord): void {
  const index = selectedJobs.value.findIndex((item) => item.id === job.id)
  if (index >= 0) {
    selectedJobs.value = selectedJobs.value.filter((item) => item.id !== job.id)
  } else {
    selectedJobs.value = [...selectedJobs.value, { ...job }]
  }
}

function togglePageSelection(): void {
  const pageIds = new Set(jobs.value.map((job) => job.id))
  if (allPageSelected.value) {
    selectedJobs.value = selectedJobs.value.filter((item) => !pageIds.has(item.id))
    return
  }
  const merged = new Map(selectedJobs.value.map((item) => [item.id, item]))
  for (const job of jobs.value) {
    if (!merged.has(job.id)) merged.set(job.id, { ...job })
  }
  selectedJobs.value = Array.from(merged.values())
}

function clearSelection(): void {
  selectedJobs.value = []
}

function requestBatchAction(action: BatchAction): void {
  if (selectedJobs.value.length === 0 || batchQueue) return
  closeRowMenu()
  batchAction.value = action
  batchTargets.value = selectedJobs.value.map((job) => ({
    id: job.id,
    name: displayName(job),
    triggerStatus: job.triggerStatus,
  }))
  batchProgress.value = null
  batchPhase.value = 'confirm'
  batchOpen.value = true
}

function closeBatchDialog(): void {
  if (batchPhase.value === 'running') return
  batchOpen.value = false
  batchPhase.value = 'confirm'
  batchProgress.value = null
  batchTargets.value = []
}

function cancelBatchConfirm(): void {
  batchOpen.value = false
  batchPhase.value = 'confirm'
  batchProgress.value = null
  batchTargets.value = []
}

function cancelQueuedBatch(): void {
  batchQueue?.cancelQueued()
}

async function confirmBatchAction(): Promise<void> {
  if (batchQueue || batchPhase.value !== 'confirm') return
  const instanceId = activeInstanceId.value
  if (!instanceId || batchTargets.value.length === 0) return
  const seq = ++batchRunSeq
  const action = batchAction.value
  const auditAction = action === 'start' ? 'task.start' : 'task.stop'
  const instance = activeInstance.value
  const targets = batchTargets.value.map((item) => ({ ...item }))
  batchPhase.value = 'running'
  const queue = createBatchJobQueue({
    action,
    items: targets,
    concurrency: 3,
    execute: async (item) => {
      try {
        const result =
          action === 'start'
            ? await jobApi.start(instanceId, item.id)
            : await jobApi.stop(instanceId, item.id)
        void recordAudit({
          instance,
          action: auditAction,
          targetId: item.id,
          targetName: item.name,
          result: 'success',
        })
        return result
      } catch (err) {
        void recordAudit({
          instance,
          action: auditAction,
          targetId: item.id,
          targetName: item.name,
          result: 'failed',
          errorMessage: errorMessage(err),
        })
        throw err
      }
    },
    isActive: () => seq === batchRunSeq && activeInstanceId.value === instanceId,
    onProgress: (progress) => {
      if (seq === batchRunSeq && activeInstanceId.value === instanceId) {
        batchProgress.value = progress
      }
    },
    formatSuccess: (value) => resultMessage(value) || t('tasks.actionSuccess'),
    formatError: (err) => errorMessage(err),
  })
  batchQueue = queue
  try {
    const summary = await queue.start()
    if (seq !== batchRunSeq || activeInstanceId.value !== instanceId) return
    batchProgress.value = summary
    batchPhase.value = 'done'
    await loadJobs(false)
  } finally {
    if (batchQueue === queue) batchQueue = null
  }
}

function resetBatchForInstance(): void {
  batchRunSeq += 1
  batchQueue?.cancelQueued()
  batchQueue = null
  batchOpen.value = false
  batchPhase.value = 'confirm'
  batchProgress.value = null
  batchTargets.value = []
  selectedJobs.value = []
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

function removeFilter(key: FilterKey): void {
  switch (key) {
    case 'keyword':
      filters.keyword = ''
      break
    case 'jobGroup':
      filters.jobGroup = -1
      break
    case 'executorHandler':
      filters.executorHandler = ''
      break
    case 'triggerStatus':
      filters.triggerStatus = -1
      break
    case 'author':
      filters.author = ''
      break
  }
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
  closeRowMenu()
  editingJob.value = null
  editorOpen.value = true
}

function openEdit(job: JobRecord): void {
  closeRowMenu()
  editingJob.value = job
  editorOpen.value = true
}

function openTrigger(job: JobRecord): void {
  closeRowMenu()
  triggerJob.value = job
  triggerOpen.value = true
}

function closeRowMenu(): void {
  openMenuId.value = null
  menuPosition.value = null
}

function toggleRowMenu(jobId: number, event: MouseEvent): void {
  if (openMenuId.value === jobId) {
    closeRowMenu()
    return
  }
  const rect = (event.currentTarget as HTMLElement).getBoundingClientRect()
  menuPosition.value = {
    top: rect.bottom + 4,
    right: Math.max(8, window.innerWidth - rect.right),
  }
  openMenuId.value = jobId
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
  runner: (instanceId: string) => Promise<unknown>,
): Promise<void> {
  const key = `${job.id}:${action}`
  const instanceId = activeInstanceId.value
  if (actionBusy[key] || !instanceId) return
  actionBusy[key] = true
  error.value = ''
  const instance = activeInstance.value
  const auditAction = action === 'start' ? 'task.start' : 'task.stop'
  const targetName = jobName(job) || t('tasks.unnamed')
  try {
    const result = await runner(instanceId)
    void recordAudit({
      instance,
      action: auditAction,
      targetId: job.id,
      targetName,
      result: 'success',
    })
    if (activeInstanceId.value !== instanceId) return
    const actionLabel = t(action === 'start' ? 'tasks.start' : 'tasks.stop')
    showNotice(
      t('tasks.actionDone', {
        action: actionLabel,
        message: resultMessage(result) || t('tasks.actionSuccess'),
      }),
    )
    await loadJobs(false)
  } catch (err) {
    void recordAudit({
      instance,
      action: auditAction,
      targetId: job.id,
      targetName,
      result: 'failed',
      errorMessage: errorMessage(err),
    })
    if (activeInstanceId.value === instanceId) error.value = errorMessage(err)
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
  void performAction(job, 'start', (instanceId) => jobApi.start(instanceId, job.id))
}

async function confirmStart(): Promise<void> {
  const job = startTarget.value
  showStartConfirm.value = false
  startTarget.value = null
  if (!job) return
  await performAction(job, 'start', (instanceId) => jobApi.start(instanceId, job.id))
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
  await performAction(job, 'stop', (instanceId) => jobApi.stop(instanceId, job.id))
}

function askDelete(job: JobRecord): void {
  closeRowMenu()
  deleteTarget.value = job
  showDeleteConfirm.value = true
}

async function confirmDelete(): Promise<void> {
  const job = deleteTarget.value
  showDeleteConfirm.value = false
  deleteTarget.value = null
  const instanceId = activeInstanceId.value
  if (!job || !instanceId) return
  const key = `${job.id}:delete`
  if (actionBusy[key]) return
  actionBusy[key] = true
  error.value = ''
  const instance = activeInstance.value
  const targetName = jobName(job) || t('tasks.unnamed')
  try {
    const result = await jobApi.remove(instanceId, job.id)
    void recordAudit({
      instance,
      action: 'task.delete',
      targetId: job.id,
      targetName,
      result: 'success',
    })
    if (activeInstanceId.value !== instanceId) return
    selectedJobs.value = selectedJobs.value.filter((item) => item.id !== job.id)
    showNotice(
      t('tasks.actionDone', {
        action: t('tasks.delete'),
        message: resultMessage(result) || t('tasks.deleted'),
      }),
    )
    await loadJobs(false)
  } catch (err) {
    void recordAudit({
      instance,
      action: 'task.delete',
      targetId: job.id,
      targetName,
      result: 'failed',
      errorMessage: errorMessage(err),
    })
    if (activeInstanceId.value === instanceId) error.value = errorMessage(err)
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
  closeRowMenu()
  navigate('logs', { jobId: job.id })
}

function openDiagnosis(job: JobRecord): void {
  closeRowMenu()
  navigate('diagnosis', { jobId: job.id, jobGroup: job.jobGroup ?? 0 })
}

function openDiagnosisFromEditor(): void {
  const job = editingJob.value
  if (!job) return
  editorOpen.value = false
  editingJob.value = null
  navigate('diagnosis', { jobId: job.id, jobGroup: job.jobGroup ?? 0 })
}

function openDependency(job: JobRecord | null): void {
  closeRowMenu()
  dependencyFocusJob.value = job
  dependencyOpen.value = true
}

function openDependencyFromEditor(): void {
  if (editingJob.value) openDependency(editingJob.value)
}

function closeDependency(): void {
  dependencyOpen.value = false
  dependencyFocusJob.value = null
}

function handleDependencyOpenJob(payload: {
  jobId: number
  jobGroup: number | null
  name: string
}): void {
  closeDependency()
  editorOpen.value = false
  editingJob.value = null
  resetFilters()
  if (payload.jobGroup && payload.jobGroup > 0) filters.jobGroup = payload.jobGroup
  filters.keyword = payload.name
  page.value = 0
  void loadJobs(true)
}

function onDocumentClick(event: MouseEvent): void {
  if (openMenuId.value === null) return
  const target = event.target as Element | null
  if (!target || !target.closest('.task-row-more') && !target.closest('.task-row-menu')) {
    closeRowMenu()
  }
}

function onDocumentKeydown(event: KeyboardEvent): void {
  if (event.key === 'Escape') closeRowMenu()
}

function onWindowScroll(): void {
  if (openMenuId.value !== null) closeRowMenu()
}

watch(activeInstanceId, () => {
  resetBatchForInstance()
  closeDependency()
  resetFilters()
  closeRowMenu()
  taskStats.running = null
  taskStats.stopped = null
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
      resetBatchForInstance()
      closeDependency()
      jobs.value = []
      executors.value = []
      taskStats.running = null
      taskStats.stopped = null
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
  const instanceId = activeInstanceId.value
  if (routeJobId === null || !canLoad.value || !instanceId) return
  const targetId = routeJobId
  routeJobId = null
  try {
    const job = await jobApi.get(instanceId, targetId)
    if (activeInstanceId.value !== instanceId) return
    const jobGroup = Number(job.jobGroup)
    if (Number.isFinite(jobGroup) && jobGroup > 0) filters.jobGroup = jobGroup
    filters.keyword = jobName(job)
  } catch {
    // 目标任务可能已被删除，保留 jobGroup 过滤。
  }
}

onMounted(() => {
  document.addEventListener('click', onDocumentClick)
  document.addEventListener('keydown', onDocumentKeydown)
  window.addEventListener('scroll', onWindowScroll, true)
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
  batchRunSeq += 1
  batchQueue?.cancelQueued()
  batchQueue = null
  if (controller) controller.abort()
  if (noticeTimer !== null) window.clearTimeout(noticeTimer)
  document.removeEventListener('click', onDocumentClick)
  document.removeEventListener('keydown', onDocumentKeydown)
  window.removeEventListener('scroll', onWindowScroll, true)
})
</script>

<template>
  <div class="view-stack view-wide task-workbench">
    <PageHeader class="toolbar task-header" :title="t('tasks.title')" :description="t('tasks.subtitle')">
      <template #actions>
        <div class="task-stats">
          <div class="task-stat task-stat--instance">
            <span>{{ t('tasks.currentInstance') }}</span>
            <strong :title="activeInstance?.name">{{ activeInstance?.name ?? '—' }}</strong>
          </div>
          <div class="task-stat">
            <span>{{ t('tasks.statsTotal') }}</span>
            <strong>{{ total }}</strong>
          </div>
          <div class="task-stat task-stat--ok">
            <span>{{ t('tasks.statsRunning') }}</span>
            <strong>{{ taskStats.running ?? '—' }}</strong>
          </div>
          <div class="task-stat task-stat--muted">
            <span>{{ t('tasks.statsStopped') }}</span>
            <strong>{{ taskStats.stopped ?? '—' }}</strong>
          </div>
        </div>
        <button class="btn btn--small" :disabled="loading || !canLoad" @click="loadJobs(false)">
          <AppIcon name="refresh" :size="15" />
          {{ loading ? t('common.refreshing') : t('tasks.refresh') }}
        </button>
        <button class="btn btn--small" :disabled="!canLoad" @click="openDependency(null)">
          <AppIcon name="link" :size="15" />
          {{ t('tasks.dependencies.entry') }}
        </button>
        <button class="btn btn--primary" :disabled="!canLoad" @click="openCreate">
          <AppIcon name="plus" :size="15" />
          {{ t('tasks.new') }}
        </button>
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

    <template v-else>
      <section class="panel task-filter-bar task-filter-panel">
        <div class="task-filter-grid">
          <label class="field task-filter-field task-filter-field--name">
            <span>{{ t('tasks.filter.name') }}</span>
            <input
              v-model="filters.keyword"
              class="input"
              :placeholder="t('tasks.searchPlaceholder')"
              autocomplete="off"
              @keyup.enter="applyFilters"
            />
          </label>
          <label class="field task-filter-field">
            <span>{{ t('tasks.filter.executor') }}</span>
            <AppSelect
              v-model="filters.jobGroup"
              :options="executorFilterOptions"
              :aria-label="t('tasks.filter.executor')"
            />
          </label>
          <label class="field task-filter-field">
            <span>{{ t('tasks.filter.handler') }}</span>
            <input
              v-model="filters.executorHandler"
              class="input mono"
              placeholder="demoJobHandler"
              autocomplete="off"
              @keyup.enter="applyFilters"
            />
          </label>
          <label class="field task-filter-field task-filter-field--status">
            <span>{{ t('tasks.filter.status') }}</span>
            <AppSelect
              v-model="filters.triggerStatus"
              :options="statusFilterOptions"
              :aria-label="t('tasks.filter.status')"
            />
          </label>
          <label class="field task-filter-field task-filter-field--author">
            <span>{{ t('tasks.filter.author') }}</span>
            <input
              v-model="filters.author"
              class="input"
              autocomplete="off"
              @keyup.enter="applyFilters"
            />
          </label>
        </div>

        <div class="task-filter-footer">
          <div v-if="hasActiveFilters" class="task-filter-chips">
            <span class="task-filter-chips__label">{{ t('tasks.filter.active') }}</span>
            <span v-for="chip in activeFilters" :key="chip.key" class="filter-chip">
              <span class="filter-chip__label">{{ chip.label }}</span>
              <span class="filter-chip__value" :title="chip.value">{{ chip.value }}</span>
              <button
                type="button"
                class="filter-chip__remove"
                :aria-label="`${t('tasks.filter.remove')}: ${chip.label}`"
                :title="t('tasks.filter.remove')"
                @click="removeFilter(chip.key)"
              >
                <AppIcon name="x" :size="12" />
              </button>
            </span>
            <button type="button" class="link-button task-filter-clear-link" @click="clearFilters">
              {{ t('tasks.filter.clearAll') }}
            </button>
          </div>
          <span v-else class="task-filter-empty">{{ t('tasks.total', { total }) }}</span>

          <div class="task-filter-bar__actions">
            <button class="btn btn--primary" :disabled="loading" type="button" @click="applyFilters">
              <AppIcon name="search" :size="15" />
              {{ t('tasks.filter.search') }}
            </button>
            <button class="btn" type="button" @click="clearFilters">
              <AppIcon name="x" :size="14" />
              {{ t('tasks.filter.clear') }}
            </button>
          </div>
        </div>
      </section>

      <p v-if="notice" class="notice">{{ notice }}</p>
      <p v-if="error" class="notice notice--warn">
        {{ error }}
        <button class="link-button notice__action" @click="loadJobs(false)">{{ t('common.retry') }}</button>
      </p>

      <section class="panel table-panel task-table-panel">
        <div v-if="selectedCount > 0" class="task-batch-bar task-batch-bar--active">
          <div class="task-batch-bar__selection">
            <span class="task-batch-bar__count">
              {{ selectedCount > 0 ? t('tasks.batch.selectedCount', { count: selectedCount }) : t('tasks.batch.noSelected') }}
            </span>
            <button
              v-if="selectedCount > 0"
              type="button"
              class="link-button"
              :disabled="batchOpen"
              @click="clearSelection"
            >
              {{ t('tasks.batch.clearSelection') }}
            </button>
          </div>
          <div class="task-batch-bar__actions">
            <button
              class="btn btn--small"
              type="button"
              :disabled="selectedCount === 0 || batchOpen || !canLoad"
              @click="requestBatchAction('start')"
            >
              {{ t('tasks.batch.startButton') }}
            </button>
            <button
              class="btn btn--small"
              type="button"
              :disabled="selectedCount === 0 || batchOpen || !canLoad"
              @click="requestBatchAction('stop')"
            >
              {{ t('tasks.batch.stopButton') }}
            </button>
          </div>
        </div>
        <StatePanel v-if="loading && jobs.length === 0" kind="loading" :message="t('common.loading')" />
        <div v-else-if="jobs.length === 0 && !error" class="task-empty-wrap">
          <StatePanel
            kind="empty"
            :title="hasActiveFilters ? t('tasks.emptyFiltered') : t('tasks.empty')"
            :message="hasActiveFilters ? t('tasks.filter.active') : undefined"
          >
            <button v-if="hasActiveFilters" class="btn btn--small" @click="clearFilters">
              {{ t('tasks.filter.clearAll') }}
            </button>
          </StatePanel>
        </div>
        <div v-else class="table-scroll task-table-scroll">
          <table class="data-table task-table task-table--modern">
            <thead>
              <tr>
                <th class="task-col-select">
                  <input
                    type="checkbox"
                    class="task-select-checkbox"
                    :checked="allPageSelected"
                    :indeterminate="somePageSelected && !allPageSelected"
                    :aria-label="t('tasks.batch.selectPage')"
                    :title="t('tasks.batch.selectPage')"
                    @change="togglePageSelection"
                  />
                </th>
                <th class="task-col-id">{{ t('tasks.id') }}</th>
                <th class="task-col-name">{{ t('tasks.name') }}</th>
                <th class="task-col-executor">{{ t('tasks.filter.executor') }}</th>
                <th class="task-col-handler">{{ t('tasks.handler') }}</th>
                <th class="task-col-schedule">{{ t('tasks.schedule') }}</th>
                <th class="task-col-status">{{ t('tasks.status') }}</th>
                <th class="task-col-updated">{{ t('tasks.updatedAt') }}</th>
                <th class="task-col-actions">{{ t('tasks.actions') }}</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="job in jobs" :key="job.id" :class="{ 'task-row--selected': isSelected(job.id) }">
                <td class="task-select-cell">
                  <input
                    type="checkbox"
                    class="task-select-checkbox"
                    :checked="isSelected(job.id)"
                    :aria-label="t('tasks.batch.selectJob', { name: displayName(job) })"
                    @change="toggleSelection(job)"
                  />
                </td>
                <td class="mono task-id">{{ job.id }}</td>
                <td class="task-cell task-cell--name">
                  <span class="cell-main task-ellipsis" :title="displayName(job)">{{ displayName(job) }}</span>
                  <span
                    v-if="job.author || job.alarmEmail"
                    class="muted table-sub task-ellipsis"
                    :title="[job.author, job.alarmEmail].filter(Boolean).join(' · ')"
                  >
                    {{ [job.author, job.alarmEmail].filter(Boolean).join(' · ') }}
                  </span>
                </td>
                <td class="task-cell">
                  <span class="task-ellipsis" :title="executorLabel(job.jobGroup)">{{ executorLabel(job.jobGroup) }}</span>
                </td>
                <td class="task-cell task-cell--code">
                  <div class="task-handler-cell">
                    <span class="mono task-ellipsis" :title="job.executorHandler || '—'">
                      {{ job.executorHandler || '—' }}
                    </span>
                    <span class="badge task-mode-badge">{{ glueLabel(job.glueType) }}</span>
                  </div>
                </td>
                <td class="task-cell task-cell--schedule">
                  <span class="mono task-ellipsis" :title="scheduleLabel(job)">{{ scheduleLabel(job) }}</span>
                </td>
                <td>
                  <span class="badge" :class="job.triggerStatus === 1 ? 'badge--running' : 'badge--idle'">
                    <i class="status-dot" />
                    {{ job.triggerStatus === 1 ? t('tasks.running') : t('tasks.stopped') }}
                  </span>
                </td>
                <td class="mono task-updated">{{ formatDateTime(job.updateTime) }}</td>
                <td class="task-actions-cell">
                  <div class="task-row-actions">
                    <button
                      class="btn btn--small"
                      :disabled="rowBusy(job.id)"
                      @click="openEdit(job)"
                    >
                      {{ t('tasks.edit') }}
                    </button>
                    <button
                      v-if="job.triggerStatus === 1"
                      class="btn btn--small task-row-danger"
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
                    <div class="task-row-more">
                      <button
                        class="btn btn--small task-more-trigger"
                        type="button"
                        :disabled="rowBusy(job.id)"
                        :aria-expanded="openMenuId === job.id"
                        aria-haspopup="menu"
                        :aria-label="t('tasks.more')"
                        :title="t('tasks.more')"
                        @click.stop="toggleRowMenu(job.id, $event)"
                      >
                        <AppIcon name="more" :size="16" />
                      </button>
                    </div>
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
        </div>

        <div class="task-table-footer">
          <label class="inline-field task-page-size">
            <span class="muted">{{ t('tasks.pageSize') }}</span>
            <AppSelect
              v-model="pageSize"
              :options="pageSizeSelectOptions"
              compact
              :aria-label="t('tasks.pageSize')"
              @change="onPageSizeChange"
            />
          </label>
          <div class="pager task-pager">
            <button class="btn btn--small" :disabled="!hasPrev || loading" @click="prevPage">
              {{ t('tasks.prev') }}
            </button>
            <span class="muted">{{ t('tasks.pageInfo', { page: page + 1, pages }) }}</span>
            <button class="btn btn--small" :disabled="!hasNext || loading" @click="nextPage">
              {{ t('tasks.next') }}
            </button>
          </div>
        </div>
      </section>
    </template>

    <BatchJobDialog
      :open="batchOpen"
      :phase="batchPhase"
      :action="batchAction"
      :instance-name="activeInstance?.name ?? '—'"
      :is-production="!!activeInstance?.is_production"
      :targets="batchTargets"
      :progress="batchProgress"
      @confirm="confirmBatchAction"
      @cancel="cancelBatchConfirm"
      @cancel-queue="cancelQueuedBatch"
      @close="closeBatchDialog"
    />

    <JobEditorDrawer
      :open="editorOpen"
      :instance-id="activeInstanceId ?? ''"
      :job="editingJob"
      :executors="executors"
      @close="editorOpen = false"
      @saved="onJobSaved"
      @open-dependencies="openDependencyFromEditor"
      @open-diagnosis="openDiagnosisFromEditor"
    />

    <TaskDependencyDrawer
      :open="dependencyOpen"
      :instance-id="activeInstanceId ?? ''"
      :instance-name="activeInstance?.name ?? '—'"
      :focus-job="dependencyFocusJob"
      :executors="executors"
      @close="closeDependency"
      @open-job="handleDependencyOpenJob"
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

    <Teleport to="body">
      <div
        v-if="openMenuId !== null && menuJob && menuPosition"
        class="task-row-menu task-row-menu--floating"
        role="menu"
        :style="{ top: `${menuPosition.top}px`, right: `${menuPosition.right}px` }"
        @click.stop
      >
        <button type="button" class="task-row-menu__item" role="menuitem" @click="openLogs(menuJob)">
          <AppIcon name="logs" :size="15" />
          {{ t('tasks.viewLogs') }}
        </button>
        <button type="button" class="task-row-menu__item" role="menuitem" @click="openDiagnosis(menuJob)">
          <AppIcon name="shield" :size="15" />
          {{ t('tasks.diagnose') }}
        </button>
        <button type="button" class="task-row-menu__item" role="menuitem" @click="openDependency(menuJob)">
          <AppIcon name="link" :size="15" />
          {{ t('tasks.dependencies.menu') }}
        </button>
        <button
          type="button"
          class="task-row-menu__item task-row-menu__item--danger"
          role="menuitem"
          :disabled="rowBusy(menuJob.id)"
          @click="askDelete(menuJob)"
        >
          <AppIcon name="trash" :size="15" />
          {{ t('tasks.delete') }}
        </button>
      </div>
    </Teleport>
  </div>
</template>
