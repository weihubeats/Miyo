<script setup lang="ts">
import AppSelect from '../components/AppSelect.vue'
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import CodeEditor from '../components/CodeEditor.vue'
import ConfirmDialog from '../components/ConfirmDialog.vue'
import DiffViewer from '../components/DiffViewer.vue'
import ManualTriggerDrawer from '../components/ManualTriggerDrawer.vue'
import PageHeader from '../components/PageHeader.vue'
import StatePanel from '../components/StatePanel.vue'
import { t, type MessageKey } from '../i18n'
import { navigate, setNavigationBlocker, type ViewId } from '../router'
import { activeInstance, activeInstanceId } from '../stores/instances'
import { recordAudit } from '../stores/audit'
import { glueApi, jobApi } from '../services/api'
import { formatDateTime, jobName } from '../services/display'
import type { GlueHistoryResult, GlueVersion, JobRecord } from '../types'

const GLUE_TYPES = [
  'GLUE_GROOVY',
  'GLUE_SHELL',
  'GLUE_PYTHON',
  'GLUE_PYTHON2',
  'GLUE_PHP',
  'GLUE_NODEJS',
  'GLUE_POWERSHELL',
] as const
type GlueType = (typeof GLUE_TYPES)[number]
const SCAN_PAGE_SIZE = 100
const MAX_SCAN_PAGES = 5

type EditorLanguage = 'java' | 'javascript' | 'python' | 'text'

const EDITOR_LANGUAGE_KEYS: Record<EditorLanguage, MessageKey> = {
  java: 'glue.lang.java',
  javascript: 'glue.lang.javascript',
  python: 'glue.lang.python',
  text: 'glue.lang.text',
}

const jobs = ref<JobRecord[]>([])
const jobsLoading = ref(false)
const jobsError = ref('')
const jobsTruncated = ref(false)
const scannedTotal = ref(0)
const keyword = ref('')
const typeFilter = ref<'ALL' | GlueType>('ALL')

const selectedId = ref<number | null>(null)
const history = ref<GlueHistoryResult | null>(null)
const loadingDetail = ref(false)
const detailError = ref('')
const source = ref('')
const baseline = ref('')
const tab = ref<'edit' | 'history'>('edit')
const selectedHistoryId = ref<number>(0)
const notice = ref('')

const showSavePreview = ref(false)
const saveRemark = ref('')
const saveError = ref('')
const saving = ref(false)

const historyModal = ref<{ mode: 'compare' | 'rollback'; version: GlueVersion } | null>(null)
const rollbackBusy = ref(false)
const rollbackError = ref('')

const triggerOpen = ref(false)
const showSwitchConfirm = ref(false)
const pendingSwitchId = ref<number | null>(null)
const showLeaveConfirm = ref(false)
const pendingNavigation = ref<{
  id: ViewId
  params: Record<string, string | number | boolean>
} | null>(null)

let jobsController: AbortController | null = null
let detailController: AbortController | null = null
let jobsSeq = 0
let detailSeq = 0
let noticeTimer: number | null = null

const canLoad = computed(() => !!activeInstance.value?.authenticated)
const typeCounts = computed(() => {
  const counts: Record<string, number> = {}
  for (const job of jobs.value) {
    const type = job.glueType ?? ''
    counts[type] = (counts[type] ?? 0) + 1
  }
  return counts
})
const typeSelectOptions = computed(() => [
  { value: 'ALL', label: `${t('glue.allTypes')} (${jobs.value.length})` },
  ...GLUE_TYPES.map((type) => ({
    value: type,
    label: `${glueTypeLabel(type)} (${typeCounts.value[type] ?? 0})`,
  })),
])
const filteredJobs = computed(() => {
  if (typeFilter.value === 'ALL') return jobs.value
  return jobs.value.filter((job) => job.glueType === typeFilter.value)
})
const selectedJob = computed(
  () => jobs.value.find((job) => job.id === selectedId.value) ?? null,
)
const dirty = computed(
  () => selectedId.value !== null && !!history.value && source.value !== baseline.value,
)
const editorLanguage = computed<EditorLanguage>(() =>
  languageFor(selectedJob.value?.glueType ?? history.value?.current.glue_type ?? ''),
)
const editorReady = computed(() => !!history.value)
const editorLanguageLabel = computed(() => t(EDITOR_LANGUAGE_KEYS[editorLanguage.value]))
const saveState = computed<'saved' | 'modified' | 'saving'>(() =>
  saving.value ? 'saving' : dirty.value ? 'modified' : 'saved',
)
const saveStatusLabel = computed(() => t(`glue.status.${saveState.value}` as MessageKey))
const editorLineCount = computed(() => (source.value ? source.value.split('\n').length : 0))
const editorCharCount = computed(() => charCount(source.value))
const saveRemarkValid = computed(() => {
  const count = charCount(saveRemark.value.trim())
  return count >= 4 && count <= 100
})
const saveRemarkInvalid = computed(
  () => saveRemark.value.length > 0 && !saveRemarkValid.value,
)
const selectedHistoryVersion = computed(() => {
  if (selectedHistoryId.value === 0 || !history.value) return null
  return history.value.versions.find((version) => version.id === selectedHistoryId.value) ?? null
})
const viewedSource = computed(() => {
  if (!history.value) return ''
  if (selectedHistoryId.value === 0) return history.value.current.glue_source ?? ''
  return selectedHistoryVersion.value?.glue_source ?? ''
})
const viewedLabel = computed(() => {
  if (selectedHistoryId.value === 0) return t('glue.currentVersion')
  return t('glue.versionId', { id: selectedHistoryId.value })
})
const modalReferenceSource = computed(
  () => history.value?.current.glue_source ?? baseline.value,
)
const rollbackNoChange = computed(() => {
  if (!historyModal.value) return false
  return historyModal.value.version.glue_source === modalReferenceSource.value
})
const rollbackRemarkPreview = computed(() => {
  if (!historyModal.value) return ''
  return t('glue.rollbackRemark', { id: historyModal.value.version.id })
})
const triggerJob = computed(() => selectedJob.value)

function charCount(value: string): number {
  return [...value].length
}

function isGlueJob(job: JobRecord): boolean {
  return (GLUE_TYPES as readonly string[]).includes(job.glueType ?? '')
}

function glueTypeLabel(value: string | undefined): string {
  if (!value) return '—'
  const key = `options.glue.${value}` as MessageKey
  const translated = t(key)
  return translated === key ? value : translated
}

function languageFor(type: string): EditorLanguage {
  switch (type) {
    case 'GLUE_GROOVY':
      return 'java'
    case 'GLUE_NODEJS':
      return 'javascript'
    case 'GLUE_PYTHON':
    case 'GLUE_PYTHON2':
      return 'python'
    default:
      return 'text'
  }
}

function displayName(job: JobRecord): string {
  return jobName(job) || t('tasks.unnamed')
}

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

function showNotice(text: string): void {
  notice.value = text
  if (noticeTimer !== null) window.clearTimeout(noticeTimer)
  noticeTimer = window.setTimeout(() => {
    notice.value = ''
    noticeTimer = null
  }, 6000)
}

async function loadJobs(): Promise<void> {
  const instanceId = activeInstanceId.value
  if (!instanceId || !canLoad.value) {
    jobs.value = []
    scannedTotal.value = 0
    return
  }
  if (jobsController) jobsController.abort()
  const seq = ++jobsSeq
  const controller = new AbortController()
  jobsController = controller
  jobsLoading.value = true
  jobsError.value = ''
  jobsTruncated.value = false
  try {
    const collected: JobRecord[] = []
    let offset = 0
    let total = 0
    for (let pageIndex = 0; pageIndex < MAX_SCAN_PAGES; pageIndex += 1) {
      const result = await jobApi.list(
        {
          instanceId,
          keyword: keyword.value.trim(),
          offset,
          pagesize: SCAN_PAGE_SIZE,
        },
        controller.signal,
      )
      if (seq !== jobsSeq) return
      total = result.total
      collected.push(...result.items.filter(isGlueJob))
      offset += result.items.length
      if (result.items.length < SCAN_PAGE_SIZE || offset >= result.total) break
      if (pageIndex === MAX_SCAN_PAGES - 1 && offset < result.total) jobsTruncated.value = true
    }
    jobs.value = collected
    scannedTotal.value = total
    if (selectedId.value && !collected.some((job) => job.id === selectedId.value)) {
      resetDetail()
    }
  } catch (err) {
    if (seq === jobsSeq && !isCancelled(err)) jobsError.value = errorMessage(err)
  } finally {
    if (seq === jobsSeq) jobsLoading.value = false
  }
}

function applyHistory(result: GlueHistoryResult, resetSource: boolean): void {
  history.value = result
  const currentSource = result.current.glue_source ?? ''
  if (resetSource || !dirty.value) {
    baseline.value = currentSource
    source.value = currentSource
  }
  if (
    selectedHistoryId.value !== 0 &&
    !result.versions.some((version) => version.id === selectedHistoryId.value)
  ) {
    selectedHistoryId.value = 0
  }
}

async function openJob(jobId: number): Promise<void> {
  const instanceId = activeInstanceId.value
  if (!instanceId) return
  if (detailController) detailController.abort()
  const seq = ++detailSeq
  const controller = new AbortController()
  detailController = controller
  selectedId.value = jobId
  loadingDetail.value = true
  detailError.value = ''
  history.value = null
  source.value = ''
  baseline.value = ''
  selectedHistoryId.value = 0
  tab.value = 'edit'
  try {
    const result = await glueApi.history(instanceId, jobId, controller.signal)
    if (seq !== detailSeq) return
    applyHistory(result, true)
  } catch (err) {
    if (seq === detailSeq && !isCancelled(err)) detailError.value = errorMessage(err)
  } finally {
    if (seq === detailSeq) loadingDetail.value = false
  }
}

async function reloadHistory(resetSource: boolean): Promise<boolean> {
  const jobId = selectedId.value
  const instanceId = activeInstanceId.value
  if (!jobId || !instanceId) return false
  const seq = ++detailSeq
  try {
    const result = await glueApi.history(instanceId, jobId)
    if (seq !== detailSeq) return false
    applyHistory(result, resetSource)
    detailError.value = ''
    return true
  } catch (err) {
    if (seq === detailSeq) detailError.value = errorMessage(err)
    return false
  }
}

function resetDetail(): void {
  detailSeq += 1
  detailController?.abort()
  selectedId.value = null
  history.value = null
  loadingDetail.value = false
  detailError.value = ''
  source.value = ''
  baseline.value = ''
  selectedHistoryId.value = 0
  tab.value = 'edit'
}

function requestSelectJob(job: JobRecord): void {
  if (job.id === selectedId.value) return
  if (dirty.value) {
    pendingSwitchId.value = job.id
    showSwitchConfirm.value = true
    return
  }
  void openJob(job.id)
}

function confirmSwitchJob(): void {
  showSwitchConfirm.value = false
  const target = pendingSwitchId.value
  pendingSwitchId.value = null
  if (target !== null) void openJob(target)
}

function cancelSwitchJob(): void {
  showSwitchConfirm.value = false
  pendingSwitchId.value = null
}

function retryDetail(): void {
  if (selectedId.value) void openJob(selectedId.value)
}

function openSavePreview(): void {
  if (!dirty.value || saving.value) return
  saveRemark.value = ''
  saveError.value = ''
  showSavePreview.value = true
}

function closeSavePreview(): void {
  if (saving.value) return
  showSavePreview.value = false
  saveError.value = ''
}

async function confirmSave(): Promise<void> {
  const jobId = selectedId.value
  const instanceId = activeInstanceId.value
  if (!jobId || !instanceId || !saveRemarkValid.value || saving.value) return
  if (!source.value.trim()) {
    saveError.value = t('glue.emptySource')
    return
  }
  saving.value = true
  saveError.value = ''
  const instance = activeInstance.value
  const targetName = jobName(selectedJob.value) || t('glue.unknownJob')
  try {
    await glueApi.save(instanceId, jobId, source.value, saveRemark.value.trim())
    void recordAudit({
      instance,
      action: 'glue.save',
      targetId: jobId,
      targetName,
      result: 'success',
    })
    showSavePreview.value = false
    await reloadHistory(true)
    showNotice(t('glue.saved'))
  } catch (err) {
    void recordAudit({
      instance,
      action: 'glue.save',
      targetId: jobId,
      targetName,
      result: 'failed',
      errorMessage: errorMessage(err),
    })
    saveError.value = errorMessage(err)
  } finally {
    saving.value = false
  }
}

function openCompare(version: GlueVersion): void {
  rollbackError.value = ''
  historyModal.value = { mode: 'compare', version }
}

function openRollback(version: GlueVersion): void {
  rollbackError.value = ''
  historyModal.value = { mode: 'rollback', version }
}

function closeHistoryModal(): void {
  if (rollbackBusy.value) return
  historyModal.value = null
  rollbackError.value = ''
}

async function confirmRollback(): Promise<void> {
  const jobId = selectedId.value
  const instanceId = activeInstanceId.value
  const target = historyModal.value
  if (!jobId || !instanceId || !target || target.mode !== 'rollback' || rollbackBusy.value) return
  if (rollbackNoChange.value) return
  rollbackBusy.value = true
  rollbackError.value = ''
  const instance = activeInstance.value
  const targetName = jobName(selectedJob.value) || t('glue.unknownJob')
  try {
    await glueApi.rollback(instanceId, jobId, target.version.id)
    void recordAudit({
      instance,
      action: 'glue.rollback',
      targetId: jobId,
      targetName,
      result: 'success',
    })
    historyModal.value = null
    selectedHistoryId.value = 0
    await reloadHistory(true)
    showNotice(t('glue.rollbackDone', { id: target.version.id }))
  } catch (err) {
    void recordAudit({
      instance,
      action: 'glue.rollback',
      targetId: jobId,
      targetName,
      result: 'failed',
      errorMessage: errorMessage(err),
    })
    rollbackError.value = errorMessage(err)
  } finally {
    rollbackBusy.value = false
  }
}

function refreshHistory(): void {
  if (loadingDetail.value) return
  void reloadHistory(!dirty.value)
}

function openTrigger(): void {
  if (!triggerJob.value) return
  triggerOpen.value = true
}

function openLogs(): void {
  const job = selectedJob.value
  if (!job) return
  navigate('logs', {
    jobGroup: job.jobGroup ?? 0,
    jobId: job.id,
  })
}

function openLogsFromTrigger(jobId: number): void {
  triggerOpen.value = false
  const job = jobs.value.find((item) => item.id === jobId)
  navigate('logs', {
    jobGroup: job?.jobGroup ?? 0,
    jobId,
  })
}

function guardNavigation(
  target: ViewId,
  params: Record<string, string | number | boolean>,
): boolean {
  if (!dirty.value) return true
  pendingNavigation.value = { id: target, params }
  showLeaveConfirm.value = true
  return false
}

function confirmLeave(): void {
  const target = pendingNavigation.value
  showLeaveConfirm.value = false
  pendingNavigation.value = null
  setNavigationBlocker(null)
  if (target) navigate(target.id, target.params)
}

function cancelLeave(): void {
  showLeaveConfirm.value = false
  pendingNavigation.value = null
}

function onBeforeUnload(event: BeforeUnloadEvent): void {
  if (!dirty.value) return
  event.preventDefault()
  event.returnValue = ''
}

watch(
  [
    () => activeInstanceId.value,
    () => activeInstance.value?.authenticated ?? false,
  ] as const,
  () => {
    resetDetail()
    void loadJobs()
  },
)

watch(dirty, (value) => {
  setNavigationBlocker(value ? guardNavigation : null)
})

onMounted(() => {
  window.addEventListener('beforeunload', onBeforeUnload)
  if (canLoad.value) void loadJobs()
})

onBeforeUnmount(() => {
  jobsSeq += 1
  detailSeq += 1
  jobsController?.abort()
  detailController?.abort()
  if (noticeTimer !== null) window.clearTimeout(noticeTimer)
  setNavigationBlocker(null)
  window.removeEventListener('beforeunload', onBeforeUnload)
})
</script>

<template>
  <div class="view-stack view-wide glue-view">
    <PageHeader class="toolbar" :title="t('glue.title')" :description="t('glue.subtitle')">
      <template #actions>
        <span v-if="jobs.length" class="muted">
          {{ t('glue.jobCount', { count: filteredJobs.length, total: jobs.length }) }}
        </span>
        <button class="btn btn--small" :disabled="jobsLoading || !canLoad" @click="loadJobs">
          {{ jobsLoading ? t('common.refreshing') : t('common.refresh') }}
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
      <div class="glue-workbench">
        <aside class="panel glue-list-panel">
          <div class="glue-list-filters">
            <label class="field">
              <span>{{ t('glue.search') }}</span>
              <input
                v-model="keyword"
                class="input"
                :placeholder="t('glue.searchPlaceholder')"
                @keyup.enter="loadJobs"
              />
            </label>
            <label class="field">
              <span>{{ t('glue.typeFilter') }}</span>
              <AppSelect
                v-model="typeFilter"
                :options="typeSelectOptions"
                :aria-label="t('glue.typeFilter')"
                @change="loadJobs"
              />
            </label>
          </div>
          <p v-if="jobsTruncated" class="notice notice--warn">
            {{ t('glue.scanTruncated', { count: scannedTotal }) }}
          </p>
          <p v-if="jobsError" class="notice notice--warn">
            {{ jobsError }}
            <button class="link-button" @click="loadJobs">{{ t('common.retry') }}</button>
          </p>
          <div v-if="jobsLoading" class="glue-list-state">
            <StatePanel kind="loading" :title="t('common.loading')" />
          </div>
          <div v-else-if="filteredJobs.length === 0" class="glue-list-state">
            <StatePanel kind="empty" :title="t('glue.emptyJobsTitle')" :message="t('glue.emptyJobsMessage')" />
          </div>
          <div v-else class="glue-job-list">
            <button
              v-for="job in filteredJobs"
              :key="job.id"
              type="button"
              class="glue-job-card"
              :class="{ 'glue-job-card--active': job.id === selectedId }"
              @click="requestSelectJob(job)"
            >
              <span class="glue-job-card__top">
                <strong class="glue-job-card__name">{{ displayName(job) }}</strong>
                <span class="glue-type-tag">{{ glueTypeLabel(job.glueType) }}</span>
              </span>
              <span class="glue-job-card__meta">
                #{{ job.id }} · {{ t('glue.updatedAt') }} {{ formatDateTime(job.glueUpdatetime ?? job.updateTime) }}
              </span>
              <span class="glue-job-card__remark">
                {{ job.glueRemark || t('glue.noRemark') }}
              </span>
            </button>
          </div>
        </aside>

        <section class="panel glue-detail-panel">
          <div v-if="!selectedId" class="glue-detail-empty">
            <StatePanel kind="empty" :title="t('glue.selectTitle')" :message="t('glue.selectMessage')" />
          </div>
          <div v-else-if="loadingDetail" class="glue-detail-empty">
            <StatePanel kind="loading" :title="t('glue.loadingDetail')" />
          </div>
          <div v-else-if="detailError && !history" class="glue-detail-empty">
            <StatePanel kind="error" :title="t('glue.loadFailed')" :message="detailError" />
            <div class="actions">
              <button class="btn btn--primary" @click="retryDetail">{{ t('common.retry') }}</button>
            </div>
          </div>
          <template v-else-if="history">
            <header class="glue-detail-head">
              <div class="glue-detail-head__title">
                <div class="glue-detail-head__name-row">
                  <h3>{{ selectedJob ? displayName(selectedJob) : t('glue.unknownJob') }}</h3>
                  <span class="glue-type-tag">{{ glueTypeLabel(history.current.glue_type) }}</span>
                  <span v-if="dirty" class="glue-dirty">{{ t('glue.unsaved') }}</span>
                  <span
                    class="glue-save-state"
                    :class="{
                      'glue-save-state--saved': saveState === 'saved',
                      'glue-save-state--modified': saveState === 'modified',
                      'glue-save-state--saving': saveState === 'saving',
                    }"
                  >
                    {{ saveStatusLabel }}
                  </span>
                </div>
                <p class="muted">
                  #{{ selectedId }} · {{ t('glue.currentRemark') }} {{ history.current.glue_remark || t('glue.noRemark') }}
                </p>
              </div>
              <div class="glue-detail-actions">
                <button class="btn btn--small" :disabled="loadingDetail" @click="refreshHistory">
                  {{ loadingDetail ? t('common.refreshing') : t('common.refresh') }}
                </button>
                <button class="btn btn--small" :disabled="!triggerJob" @click="openTrigger">
                  {{ t('glue.trigger') }}
                </button>
                <button class="btn btn--small" @click="openLogs">
                  {{ t('glue.logs') }}
                </button>
              </div>
            </header>

            <section class="glue-task-info" :aria-label="t('glue.taskInfo')">
              <dl class="glue-task-info__grid">
                <div>
                  <dt>{{ t('trigger.executorGroup') }}</dt>
                  <dd class="mono">#{{ selectedJob?.jobGroup ?? '—' }}</dd>
                </div>
                <div>
                  <dt>{{ t('glue.handler') }}</dt>
                  <dd class="mono">{{ selectedJob?.executorHandler || '—' }}</dd>
                </div>
                <div>
                  <dt>{{ t('glue.updatedAt') }}</dt>
                  <dd>{{ formatDateTime(history.current.glue_updatetime) }}</dd>
                </div>
                <div>
                  <dt>{{ t('glue.statusLabel') }}</dt>
                  <dd>
                    <span
                      class="glue-save-state"
                      :class="{
                        'glue-save-state--saved': saveState === 'saved',
                        'glue-save-state--modified': saveState === 'modified',
                        'glue-save-state--saving': saveState === 'saving',
                      }"
                    >
                      {{ saveStatusLabel }}
                    </span>
                  </dd>
                </div>
              </dl>
            </section>

            <p v-if="notice" class="notice notice--success">{{ notice }}</p>
            <p v-if="detailError" class="notice notice--warn">{{ detailError }}</p>

            <div class="glue-tabs" role="tablist">
              <button
                type="button"
                class="glue-tab"
                :class="{ 'glue-tab--active': tab === 'edit' }"
                @click="tab = 'edit'"
              >
                {{ t('glue.tab.edit') }}
              </button>
              <button
                type="button"
                class="glue-tab"
                :class="{ 'glue-tab--active': tab === 'history' }"
                @click="tab = 'history'"
              >
                {{ t('glue.tab.history') }} ({{ history.versions.length }})
              </button>
              <span class="glue-tabs__spacer"></span>
              <span v-if="tab === 'edit'" class="muted glue-editor-hint">
                {{ t('glue.formatUnsupported') }}
              </span>
            </div>

            <div v-if="tab === 'edit'" class="glue-editor-pane">
              <div class="glue-editor-toolbar">
                <div class="glue-editor-toolbar__meta">
                  <span class="glue-type-tag">{{ glueTypeLabel(history.current.glue_type) }}</span>
                  <span class="glue-editor-pill">{{ t('glue.language') }}: {{ editorLanguageLabel }}</span>
                  <span class="glue-editor-pill">{{ t('glue.editorStatusLabel') }}: {{ t('glue.editorEditable') }}</span>
                  <span class="muted glue-editor-toolbar__hint">{{ t('glue.editorHint') }}</span>
                </div>
                <div class="glue-editor-toolbar__actions">
                  <button class="btn btn--small" :disabled="saving || !dirty" @click="source = baseline">
                    {{ t('glue.reset') }}
                  </button>
                  <button
                    class="btn btn--small btn--primary"
                    :disabled="!dirty || saving"
                    @click="openSavePreview"
                  >
                    {{ t('glue.save') }}
                  </button>
                </div>
              </div>
              <p class="notice notice--warn glue-risk-note">{{ t('glue.saveRisk') }}</p>
              <div class="glue-editor-shell">
                <div class="glue-editor-wrap">
                  <CodeEditor
                    v-if="editorReady"
                    v-model="source"
                    :language="editorLanguage"
                    :placeholder-text="t('glue.editorPlaceholder')"
                  />
                </div>
                <footer class="glue-editor-statusbar">
                  <span class="glue-editor-statusbar__item">{{ editorLanguageLabel }}</span>
                  <span class="glue-editor-statusbar__item">{{ t('glue.lineCount', { count: editorLineCount }) }}</span>
                  <span class="glue-editor-statusbar__item">{{ t('glue.charCount', { count: editorCharCount }) }}</span>
                  <span class="glue-editor-statusbar__spacer"></span>
                  <span
                    class="glue-editor-statusbar__save"
                    :class="{
                      'glue-editor-statusbar__save--modified': saveState === 'modified',
                      'glue-editor-statusbar__save--saving': saveState === 'saving',
                    }"
                  >
                    {{ t('glue.statusLabel') }}: {{ saveStatusLabel }}
                  </span>
                </footer>
              </div>
            </div>

            <div v-else class="glue-history-pane">
              <p class="notice notice--info">{{ t('glue.historyNotice') }}</p>
              <div class="glue-history-layout">
                <aside class="glue-history-list">
                  <div class="glue-history-list__head">
                    <span>{{ t('glue.tab.history') }}</span>
                    <span class="muted">{{ history.versions.length }}</span>
                  </div>
                  <button
                    type="button"
                    class="glue-version-card"
                    :class="{ 'glue-version-card--active': selectedHistoryId === 0 }"
                    @click="selectedHistoryId = 0"
                  >
                    <span class="glue-version-card__head">
                      <strong>{{ t('glue.currentVersion') }}</strong>
                      <span class="glue-type-tag">{{ t('glue.currentBadge') }}</span>
                    </span>
                    <span class="glue-version-card__remark">
                      {{ history.current.glue_remark || t('glue.noRemark') }}
                    </span>
                    <span class="glue-version-card__meta">
                      {{ t('glue.updatedAt') }} {{ formatDateTime(history.current.glue_updatetime) }}
                    </span>
                  </button>
                  <p v-if="history.versions.length === 0" class="muted glue-history-empty">
                    {{ t('glue.noHistory') }}
                  </p>
                  <button
                    v-for="version in history.versions"
                    :key="version.id"
                    type="button"
                    class="glue-version-card"
                    :class="{ 'glue-version-card--active': selectedHistoryId === version.id }"
                    @click="selectedHistoryId = version.id"
                  >
                    <span class="glue-version-card__head">
                      <strong>{{ t('glue.versionId', { id: version.id }) }}</strong>
                      <span class="glue-version-card__time">
                        {{ t('glue.savedAt') }} {{ version.add_time || t('glue.timeUnavailable') }}
                      </span>
                    </span>
                    <span class="glue-version-card__remark">
                      {{ version.glue_remark || t('glue.noRemark') }}
                    </span>
                    <span class="glue-version-card__meta">
                      {{ t('glue.operatorUnavailable') }}
                    </span>
                  </button>
                </aside>

                <div class="glue-history-detail">
                  <div class="glue-history-detail__head">
                    <div>
                      <h4>{{ t('glue.sourcePreview') }} · {{ viewedLabel }}</h4>
                      <p class="muted">
                        {{
                          selectedHistoryVersion
                            ? t('glue.versionDetailMeta', {
                                time: selectedHistoryVersion.add_time || t('glue.timeUnavailable'),
                                remark: selectedHistoryVersion.glue_remark || t('glue.noRemark'),
                              })
                            : t('glue.currentVersionHint')
                        }}
                      </p>
                    </div>
                    <div class="glue-history-detail__actions">
                      <button
                        class="btn btn--small"
                        :disabled="!selectedHistoryVersion"
                        @click="selectedHistoryVersion && openCompare(selectedHistoryVersion)"
                      >
                        {{ t('glue.compareWithCurrent') }}
                      </button>
                      <button
                        class="btn btn--small btn--danger"
                        :disabled="!selectedHistoryVersion"
                        @click="selectedHistoryVersion && openRollback(selectedHistoryVersion)"
                      >
                        {{ t('glue.rollback') }}
                      </button>
                    </div>
                  </div>
                  <div class="glue-history-editor-bar">
                    <span class="glue-type-tag">{{ glueTypeLabel(history.current.glue_type) }}</span>
                    <span class="glue-editor-pill">{{ t('glue.language') }}: {{ editorLanguageLabel }}</span>
                    <span class="glue-editor-pill">{{ t('glue.editorStatusLabel') }}: {{ t('glue.editorReadonly') }}</span>
                    <span class="muted">{{ t('glue.historyEditorHint') }}</span>
                  </div>
                  <div class="glue-history-editor">
                    <CodeEditor
                      :model-value="viewedSource"
                      :language="editorLanguage"
                      readonly
                    />
                  </div>
                </div>
              </div>
            </div>
          </template>
        </section>
      </div>
    </template>

    <ManualTriggerDrawer
      :open="triggerOpen"
      :instance-id="activeInstanceId ?? ''"
      :job="triggerJob"
      @close="triggerOpen = false"
      @open-logs="openLogsFromTrigger"
    />

    <div
      v-if="showSavePreview"
      class="dialog-backdrop"
      role="dialog"
      aria-modal="true"
      @click.self="closeSavePreview"
    >
      <div class="dialog glue-dialog">
        <h3 class="dialog__title">{{ t('glue.savePreviewTitle') }}</h3>
        <p class="muted">{{ t('glue.savePreviewHint') }}</p>
        <DiffViewer :previous="baseline" :next="source" />
        <label class="field">
          <span>{{ t('glue.remark') }}</span>
          <input
            v-model="saveRemark"
            class="input"
            :class="{ 'input--invalid': saveRemarkInvalid }"
            maxlength="100"
            :placeholder="t('glue.remarkPlaceholder')"
            :disabled="saving"
          />
          <span class="muted">{{ t('glue.remarkHint') }}</span>
        </label>
        <p v-if="activeInstance?.is_production" class="notice notice--danger" role="alert">
          {{ t('prod.banner') }}
        </p>
        <p class="notice notice--warn">{{ t('glue.saveRisk') }}</p>
        <p v-if="saveError" class="notice notice--warn">{{ t('glue.saveFailed', { message: saveError }) }}</p>
        <div class="dialog__actions">
          <button class="btn" :disabled="saving" @click="closeSavePreview">
            {{ t('common.close') }}
          </button>
          <button
            class="btn btn--primary"
            :disabled="saving || !saveRemarkValid"
            @click="confirmSave"
          >
            {{ saving ? t('glue.saving') : t('glue.confirmSave') }}
          </button>
        </div>
      </div>
    </div>

    <div
      v-if="historyModal"
      class="dialog-backdrop"
      role="dialog"
      aria-modal="true"
      @click.self="closeHistoryModal"
    >
      <div class="dialog glue-dialog">
        <h3 class="dialog__title">
          {{
            historyModal.mode === 'rollback'
              ? t('glue.rollbackTitle', { id: historyModal.version.id })
              : t('glue.compareTitle', { id: historyModal.version.id })
          }}
        </h3>
        <p class="muted">
          {{
            historyModal.mode === 'rollback'
              ? t('glue.rollbackHint')
              : t('glue.compareHint')
          }}
        </p>
        <div class="glue-modal-meta">
          <span>{{ t('glue.targetRemark') }} {{ historyModal.version.glue_remark || t('glue.noRemark') }}</span>
          <span>{{ t('glue.targetTime') }} {{ historyModal.version.add_time || t('glue.timeUnavailable') }}</span>
          <span>{{ t('glue.operatorUnavailable') }}</span>
        </div>
        <DiffViewer :previous="modalReferenceSource" :next="historyModal.version.glue_source" />
        <p v-if="activeInstance?.is_production" class="notice notice--danger" role="alert">
          {{ t('prod.banner') }}
        </p>
        <p v-if="historyModal.mode === 'rollback'" class="notice notice--warn">
          {{ t('glue.rollbackRisk', { remark: rollbackRemarkPreview }) }}
        </p>
        <p v-if="rollbackNoChange" class="notice notice--info">{{ t('glue.rollbackNoChange') }}</p>
        <p v-if="rollbackError" class="notice notice--warn">
          {{ t('glue.rollbackFailed', { message: rollbackError }) }}
        </p>
        <div class="dialog__actions">
          <button class="btn" :disabled="rollbackBusy" @click="closeHistoryModal">
            {{ t('common.close') }}
          </button>
          <button
            v-if="historyModal.mode === 'rollback'"
            class="btn btn--danger"
            :disabled="rollbackBusy || rollbackNoChange"
            @click="confirmRollback"
          >
            {{ rollbackBusy ? t('glue.rollingBack') : t('glue.confirmRollback') }}
          </button>
        </div>
      </div>
    </div>

    <ConfirmDialog
      :open="showSwitchConfirm"
      :title="t('glue.discardTitle')"
      :message="t('glue.discardSwitchMessage')"
      :confirm-text="t('glue.discardConfirm')"
      :cancel-text="t('common.close')"
      danger
      @confirm="confirmSwitchJob"
      @cancel="cancelSwitchJob"
    />

    <ConfirmDialog
      :open="showLeaveConfirm"
      :title="t('glue.leaveTitle')"
      :message="t('glue.leaveMessage')"
      :confirm-text="t('glue.leaveConfirm')"
      :cancel-text="t('common.close')"
      danger
      @confirm="confirmLeave"
      @cancel="cancelLeave"
    />
  </div>
</template>
