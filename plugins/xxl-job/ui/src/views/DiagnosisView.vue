<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import AppIcon from '../components/AppIcon.vue'
import PageHeader from '../components/PageHeader.vue'
import StatePanel from '../components/StatePanel.vue'
import { t, type MessageKey } from '../i18n'
import { navigate, routerState } from '../router'
import { activeInstance, activeInstanceId } from '../stores/instances'
import { executorApi, jobApi, logApi } from '../services/api'
import { formatDateTime, rawLogToRecord } from '../services/display'
import {
  buildDiagnosisReport,
  classifyAdminLoadError,
  isAuthErrorText,
  type DiagnosisCategory,
  type DiagnosisReport,
} from '../services/diagnosis'
import type { ExecutorDetail, JobRecord, LogRecord } from '../types'

const loading = ref(false)
const error = ref('')
const record = ref<LogRecord | null>(null)
const job = ref<JobRecord | null>(null)
const executor = ref<ExecutorDetail | null>(null)
const logContent = ref('')
const jobLoadError = ref('')
const executorLoadError = ref('')
const logLoadError = ref('')
const adminError = ref('')
const adminSessionExpired = ref(false)
const recentLogs = ref<LogRecord[]>([])
const notice = ref('')
const noticeKind = ref<'success' | 'warn'>('success')
const generatedAt = ref(Date.now())
let noticeTimer: ReturnType<typeof setTimeout> | null = null
let loadSeq = 0

const canLoad = computed(() => !!activeInstance.value?.authenticated)

const report = computed<DiagnosisReport | null>(() => {
  const current = record.value
  if (!current) return null
  return buildDiagnosisReport({
    record: current,
    job: job.value,
    executor: executor.value,
    logContent: logContent.value,
    adminError: adminError.value || null,
    adminSessionExpired: adminSessionExpired.value,
    jobLoadError: jobLoadError.value || null,
    executorLoadError: executorLoadError.value || null,
    logLoadError: logLoadError.value || null,
  })
})

const loadFailureCategory = computed<DiagnosisCategory | null>(() => {
  if (!error.value) return null
  return classifyAdminLoadError(error.value)
})

const stackLines = computed(() => report.value?.error.stack.split('\n') ?? [])

const hasRequestedRecord = computed(() => {
  const logId = Number(routerState.params.logId)
  const jobId = Number(routerState.params.jobId)
  return (Number.isFinite(logId) && logId > 0) || (Number.isFinite(jobId) && jobId > 0)
})

function errorMessage(err: unknown): string {
  if (err && typeof err === 'object') {
    const e = err as { code?: string; message?: string }
    if (e.code || e.message) return `${e.code ? `[${e.code}] ` : ''}${e.message ?? ''}`
  }
  return err instanceof Error ? err.message : String(err)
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

function display(value: unknown, fallback = '—'): string {
  if (value === null || value === undefined || value === '') return fallback
  return String(value)
}

function asProvided(value: string): string {
  return value || '—'
}

function triggerStateLabel(value: 'success' | 'failed'): string {
  return value === 'success'
    ? t('diagnosis.status.triggerSuccess')
    : t('diagnosis.status.triggerFailed')
}

function handleStateLabel(value: DiagnosisReport['result']['handleState']): string {
  switch (value) {
    case 'success':
      return t('diagnosis.status.handleSuccess')
    case 'failed':
      return t('diagnosis.status.handleFailed')
    case 'running':
      return t('diagnosis.status.handleRunning')
    default:
      return t('diagnosis.status.handleNotRun')
  }
}

function confidenceLabel(value: DiagnosisReport['confidence']): string {
  return t(`diagnosis.confidence.${value}` as MessageKey)
}

function evidenceText(evidence: DiagnosisReport['evidence'][number]): string {
  return t(evidence.key, evidence.params)
}

function isStackErrorLine(line: string): boolean {
  return /(exception|error|caused by|traceback|fatal|^\s*at\s|失败|异常)/i.test(line)
}

function isMessageError(value: string, failed: boolean): boolean {
  return failed && value.trim().length > 0
}

function showNotice(text: string, kind: 'success' | 'warn' = 'success'): void {
  notice.value = text
  noticeKind.value = kind
  if (noticeTimer) clearTimeout(noticeTimer)
  noticeTimer = setTimeout(() => {
    notice.value = ''
    noticeTimer = null
  }, 4200)
}

function pickDiagnosisRecord(records: LogRecord[]): LogRecord | null {
  const failed = records.find(
    (item) =>
      item.trigger_code !== 200 || (item.handle_code !== 0 && item.handle_code !== 200),
  )
  return failed ?? records[0] ?? null
}

function noteContextError(target: string, err: unknown): void {
  const message = errorMessage(err)
  if (isAuthErrorText(message)) {
    adminSessionExpired.value = true
    adminError.value = message
  }
  if (target === 'job') jobLoadError.value = message
  else if (target === 'executor') executorLoadError.value = message
  else if (target === 'log') logLoadError.value = message
}

async function load(): Promise<void> {
  const seq = ++loadSeq
  loading.value = true
  error.value = ''
  record.value = null
  job.value = null
  executor.value = null
  logContent.value = ''
  jobLoadError.value = ''
  executorLoadError.value = ''
  logLoadError.value = ''
  adminError.value = ''
  adminSessionExpired.value = false
  recentLogs.value = []
  generatedAt.value = Date.now()

  const instanceId = activeInstanceId.value
  if (!instanceId || !canLoad.value) {
    loading.value = false
    return
  }

  const logId = Number(routerState.params.logId)
  const jobId = Number(routerState.params.jobId)
  const jobGroup = Number(routerState.params.jobGroup)

  try {
    let target: LogRecord | null = null
    if (Number.isInteger(logId) && logId > 0 && Number.isInteger(jobId) && jobId > 0) {
      const raw = await logApi.get(
        instanceId,
        Number.isInteger(jobGroup) && jobGroup >= 0 ? jobGroup : -1,
        jobId,
        logId,
      )
      target = rawLogToRecord(raw as unknown as Record<string, unknown>)
    } else if (Number.isInteger(jobId) && jobId > 0) {
      const listed = await logApi.list({ instanceId, jobId, pagesize: 20 })
      recentLogs.value = listed.items.map((item) =>
        rawLogToRecord(item as unknown as Record<string, unknown>),
      )
      target = pickDiagnosisRecord(recentLogs.value)
    }

    if (seq !== loadSeq) return
    if (!target) {
      loading.value = false
      return
    }
    record.value = target

    const results = await Promise.allSettled([
      jobApi.get(instanceId, target.job_id),
      target.job_group > 0
        ? executorApi.registry(instanceId, target.job_group)
        : Promise.resolve(null),
      logApi.execDetail(instanceId, target.id, 0),
    ])
    if (seq !== loadSeq) return

    if (results[0].status === 'fulfilled') {
      job.value = results[0].value
    } else {
      noteContextError('job', results[0].reason)
    }
    if (results[1].status === 'fulfilled') {
      executor.value = results[1].value
    } else {
      noteContextError('executor', results[1].reason)
    }
    if (results[2].status === 'fulfilled') {
      logContent.value = results[2].value.log_content ?? ''
    } else {
      noteContextError('log', results[2].reason)
    }
    generatedAt.value = Date.now()
  } catch (err) {
    if (seq !== loadSeq) return
    const message = errorMessage(err)
    error.value = message
    if (isAuthErrorText(message)) {
      adminSessionExpired.value = true
      adminError.value = message
    }
  } finally {
    if (seq === loadSeq) loading.value = false
  }
}

function reportText(current: DiagnosisReport): string {
  const lines: string[] = [
    t('diagnosis.report.heading'),
    `${t('diagnosis.field.generatedAt')}: ${formatDateTime(generatedAt.value)}`,
    t('diagnosis.localRulesNote'),
    '',
    `[${t('diagnosis.summaryTitle')}]`,
    `${t(current.titleKey)} (${confidenceLabel(current.confidence)})`,
    t(current.summaryKey),
    ...current.evidence.map((item) => `- ${evidenceText(item)}`),
    '',
    `[${t('diagnosis.section.basic')}]`,
    `${t('diagnosis.field.logId')}: ${current.basic.logId}`,
    `${t('diagnosis.field.jobId')}: ${current.basic.jobId}`,
    `${t('diagnosis.field.jobGroup')}: ${current.basic.jobGroup}`,
    `${t('diagnosis.field.jobName')}: ${display(current.basic.jobName)}`,
    `${t('diagnosis.field.executor')}: ${display(current.basic.executorName)}`,
    `${t('diagnosis.field.executorAddress')}: ${display(current.basic.executorAddress)}`,
    `${t('diagnosis.field.handler')}: ${display(current.basic.executorHandler)}`,
    `${t('diagnosis.field.triggerTime')}: ${formatDateTime(current.basic.triggerTime)}`,
    `${t('diagnosis.field.handleTime')}: ${formatDateTime(current.basic.handleTime)}`,
    '',
    `[${t('diagnosis.section.result')}]`,
    `${t('diagnosis.field.triggerState')}: ${triggerStateLabel(current.result.triggerState)}`,
    `${t('diagnosis.field.handleState')}: ${handleStateLabel(current.result.handleState)}`,
    `${t('diagnosis.field.triggerCode')}: ${current.result.triggerCode}`,
    `${t('diagnosis.field.handleCode')}: ${current.result.handleCode}`,
    `${t('diagnosis.field.duration')}: ${formatDuration(current.result.durationMs)}`,
    `${t('diagnosis.field.triggerMsg')}: ${display(current.result.triggerMsg)}`,
    `${t('diagnosis.field.handleMsg')}: ${display(current.result.handleMsg)}`,
    '',
    `[${t('diagnosis.section.error')}]`,
    ...(current.error.contextErrors.length
      ? [
          `${t('diagnosis.field.contextErrors')}:`,
          ...current.error.contextErrors.map((item) => `- ${item}`),
        ]
      : [`${t('diagnosis.field.contextErrors')}: ${t('diagnosis.noContextErrors')}`]),
    current.error.hasStack ? current.error.stack : t('diagnosis.noStack'),
    '',
    `[${t('diagnosis.section.config')}]`,
    `${t('diagnosis.field.scheduleType')}: ${display(current.config.scheduleType)}`,
    `${t('diagnosis.field.scheduleConf')}: ${display(current.config.scheduleConf)}`,
    `${t('diagnosis.field.routeStrategy')}: ${display(current.config.executorRouteStrategy)}`,
    `${t('diagnosis.field.blockStrategy')}: ${display(current.config.executorBlockStrategy)}`,
    `${t('diagnosis.field.timeout')}: ${display(current.config.executorTimeout)}`,
    `${t('diagnosis.field.retryCount')}: ${display(current.config.executorFailRetryCount)}`,
    `${t('diagnosis.field.childJobs')}: ${display(current.config.childJobId)}`,
    `${t('diagnosis.field.executorAppname')}: ${display(current.config.executorAppname)}`,
    `${t('diagnosis.field.registryNodes')}: ${display(current.config.registryNodes.join(', '))}`,
    '',
    `[${t('diagnosis.section.recommendations')}]`,
    ...current.recommendations.map((key, index) => `${index + 1}. ${t(key)}`),
  ]
  return lines.join('\n')
}

function fallbackCopy(text: string): void {
  const area = document.createElement('textarea')
  area.value = text
  area.style.position = 'fixed'
  area.style.opacity = '0'
  document.body.appendChild(area)
  area.select()
  const ok = document.execCommand('copy')
  document.body.removeChild(area)
  if (!ok) throw new Error('copy failed')
}

async function copyReport(): Promise<void> {
  const current = report.value
  if (!current) return
  const text = reportText(current)
  try {
    if (navigator.clipboard?.writeText) await navigator.clipboard.writeText(text)
    else fallbackCopy(text)
    showNotice(t('diagnosis.copied'))
  } catch {
    try {
      fallbackCopy(text)
      showNotice(t('diagnosis.copied'))
    } catch {
      showNotice(t('diagnosis.copyFailed'), 'warn')
    }
  }
}

function downloadReport(): void {
  const current = report.value
  if (!current) return
  const blob = new Blob([reportText(current)], { type: 'text/plain;charset=utf-8' })
  const url = URL.createObjectURL(blob)
  const link = document.createElement('a')
  link.href = url
  link.download = `xxl-job-diagnosis-${current.basic.logId}.txt`
  document.body.appendChild(link)
  link.click()
  document.body.removeChild(link)
  setTimeout(() => URL.revokeObjectURL(url), 1000)
  showNotice(t('diagnosis.downloaded'))
}

function openJob(): void {
  const current = record.value
  if (!current) return
  navigate('tasks', { jobId: current.job_id, jobGroup: current.job_group })
}

function openExecutor(): void {
  const current = record.value
  if (!current || current.job_group <= 0) return
  navigate('executors', { executorId: current.job_group })
}

function viewHistory(): void {
  const current = record.value
  if (current) {
    navigate('logs', { jobId: current.job_id })
    return
  }
  const jobId = Number(routerState.params.jobId)
  if (Number.isInteger(jobId) && jobId > 0) navigate('logs', { jobId })
}

function openRecentLog(item: LogRecord): void {
  navigate('diagnosis', {
    logId: item.id,
    jobId: item.job_id,
    jobGroup: item.job_group,
  })
}

watch(
  () => [routerState.params.logId, routerState.params.jobId, routerState.params.jobGroup] as const,
  () => void load(),
)
watch(activeInstanceId, () => void load())
watch(
  () => activeInstance.value?.authenticated,
  (authenticated) => {
    if (authenticated) void load()
  },
)

onMounted(() => {
  void load()
})

onBeforeUnmount(() => {
  loadSeq += 1
  if (noticeTimer) clearTimeout(noticeTimer)
})
</script>

<template>
  <div class="view-stack view-wide diagnosis-view">
    <PageHeader class="toolbar diagnosis-header" :title="t('diagnosis.title')" :description="t('diagnosis.subtitle')">
      <template #actions>
        <button class="btn btn--small" type="button" :disabled="loading || !canLoad" @click="load">
          <AppIcon name="refresh" :size="14" />
          {{ loading ? t('diagnosis.refreshing') : t('diagnosis.refresh') }}
        </button>
        <button v-if="report" class="btn btn--small" type="button" @click="copyReport">
          <AppIcon name="copy" :size="14" />
          {{ t('diagnosis.copy') }}
        </button>
        <button v-if="report" class="btn btn--small" type="button" @click="downloadReport">
          <AppIcon name="download" :size="14" />
          {{ t('diagnosis.download') }}
        </button>
      </template>
    </PageHeader>

    <p class="notice notice--info"><AppIcon name="shield" :size="14" /> {{ t('diagnosis.localRulesNote') }}</p>
    <p v-if="notice" class="notice" :class="noticeKind === 'warn' ? 'notice--warn' : 'notice--success'">
      {{ notice }}
    </p>

    <section v-if="!activeInstance" class="panel">
      <StatePanel kind="empty" :title="t('diagnosis.noInstanceTitle')" :message="t('diagnosis.noInstanceMessage')" />
      <div class="actions">
        <button class="btn btn--primary" type="button" @click="navigate('instances')">
          {{ t('diagnosis.goInstances') }}
        </button>
      </div>
    </section>

    <section v-else-if="!activeInstance.authenticated" class="panel">
      <StatePanel
        kind="error"
        :title="t('diagnosis.loginRequiredTitle')"
        :message="t('diagnosis.loginRequiredMessage')"
      />
      <div class="actions">
        <button class="btn btn--primary" type="button" @click="navigate('instances')">
          {{ t('diagnosis.goInstances') }}
        </button>
      </div>
    </section>

    <section v-else-if="loading && !record" class="panel">
      <StatePanel kind="loading" :message="t('diagnosis.loading')" />
    </section>

    <section v-else-if="error && !record" class="panel diagnosis-error-panel">
      <StatePanel
        kind="error"
        :title="t('diagnosis.loadFailed')"
        :message="error"
      />
      <div class="diagnosis-error-classification">
        <span class="diagnosis-category diagnosis-category--danger">
          {{ t(`diagnosis.category.${loadFailureCategory ?? 'admin_request_error'}` as MessageKey) }}
        </span>
        <p class="muted">{{ t(`diagnosis.summary.${loadFailureCategory ?? 'admin_request_error'}` as MessageKey) }}</p>
      </div>
      <div class="actions">
        <button class="btn btn--primary" type="button" @click="load">{{ t('common.retry') }}</button>
      </div>
    </section>

    <section v-else-if="!record" class="panel">
      <StatePanel
        kind="empty"
        :title="t('diagnosis.noRecordTitle')"
        :message="hasRequestedRecord ? t('diagnosis.noRecordMessage') : t('diagnosis.noRecordMessage')"
      >
        <button v-if="recentLogs.length > 0" class="btn btn--small" type="button" @click="viewHistory">
          {{ t('diagnosis.viewHistory') }}
        </button>
      </StatePanel>
    </section>

    <template v-else-if="report">
      <section
        class="panel diagnosis-summary-panel"
        :class="`diagnosis-summary-panel--${report.severity}`"
        :data-category="report.category"
      >
        <div class="diagnosis-summary-head">
          <div>
            <span class="diagnosis-category" :class="`diagnosis-category--${report.severity}`">
              <AppIcon name="shield" :size="15" />
              {{ t(report.titleKey) }}
            </span>
            <span class="diagnosis-confidence" :class="`diagnosis-confidence--${report.confidence}`">
              {{ confidenceLabel(report.confidence) }}
            </span>
          </div>
          <div class="diagnosis-summary-actions">
            <button class="btn btn--small" type="button" @click="openJob">
              <AppIcon name="tasks" :size="14" />
              {{ t('diagnosis.openJob') }}
            </button>
            <button class="btn btn--small" type="button" :disabled="record.job_group <= 0" @click="openExecutor">
              <AppIcon name="server" :size="14" />
              {{ t('diagnosis.openExecutor') }}
            </button>
            <button class="btn btn--small" type="button" @click="viewHistory">
              <AppIcon name="logs" :size="14" />
              {{ t('diagnosis.viewHistory') }}
            </button>
          </div>
        </div>
        <p class="diagnosis-summary-text">{{ t(report.summaryKey) }}</p>
        <div class="diagnosis-evidence">
          <span class="diagnosis-block-label">{{ t('diagnosis.evidenceTitle') }}</span>
          <ul>
            <li v-for="(item, index) in report.evidence" :key="`${item.key}-${index}`">
              {{ evidenceText(item) }}
            </li>
          </ul>
        </div>
      </section>

      <div class="diagnosis-grid diagnosis-grid--main">
        <section class="panel diagnosis-card">
          <h2>{{ t('diagnosis.section.basic') }}</h2>
          <dl class="diagnosis-kv-grid">
            <div>
              <dt>{{ t('diagnosis.field.logId') }}</dt>
              <dd class="mono">#{{ report.basic.logId }}</dd>
            </div>
            <div>
              <dt>{{ t('diagnosis.field.jobId') }}</dt>
              <dd class="mono">#{{ report.basic.jobId }}</dd>
            </div>
            <div>
              <dt>{{ t('diagnosis.field.jobGroup') }}</dt>
              <dd class="mono">#{{ report.basic.jobGroup }}</dd>
            </div>
            <div>
              <dt>{{ t('diagnosis.field.jobName') }}</dt>
              <dd>{{ display(report.basic.jobName) }}</dd>
            </div>
            <div>
              <dt>{{ t('diagnosis.field.executor') }}</dt>
              <dd>{{ display(report.basic.executorName) }}</dd>
            </div>
            <div>
              <dt>{{ t('diagnosis.field.handler') }}</dt>
              <dd class="mono">{{ display(report.basic.executorHandler) }}</dd>
            </div>
            <div>
              <dt>{{ t('diagnosis.field.triggerTime') }}</dt>
              <dd>{{ formatDateTime(report.basic.triggerTime) }}</dd>
            </div>
            <div>
              <dt>{{ t('diagnosis.field.handleTime') }}</dt>
              <dd>{{ formatDateTime(report.basic.handleTime) }}</dd>
            </div>
          </dl>
        </section>

        <section class="panel diagnosis-card">
          <h2>{{ t('diagnosis.section.result') }}</h2>
          <dl class="diagnosis-kv-grid">
            <div>
              <dt>{{ t('diagnosis.field.triggerState') }}</dt>
              <dd>
                <span class="badge" :class="report.result.triggerState === 'success' ? 'badge--running' : 'badge--error'">
                  <i class="status-dot" />{{ triggerStateLabel(report.result.triggerState) }}
                </span>
              </dd>
            </div>
            <div>
              <dt>{{ t('diagnosis.field.handleState') }}</dt>
              <dd>
                <span
                  class="badge"
                  :class="report.result.handleState === 'success'
                    ? 'badge--running'
                    : report.result.handleState === 'running'
                      ? 'badge--starting'
                      : report.result.handleState === 'failed'
                        ? 'badge--error'
                        : 'badge--idle'"
                >
                  <i class="status-dot" />{{ handleStateLabel(report.result.handleState) }}
                </span>
              </dd>
            </div>
            <div>
              <dt>{{ t('diagnosis.field.triggerCode') }}</dt>
              <dd class="mono">{{ report.result.triggerCode }}</dd>
            </div>
            <div>
              <dt>{{ t('diagnosis.field.handleCode') }}</dt>
              <dd class="mono">{{ report.result.handleCode }}</dd>
            </div>
            <div>
              <dt>{{ t('diagnosis.field.duration') }}</dt>
              <dd>{{ formatDuration(report.result.durationMs) }}</dd>
            </div>
            <div>
              <dt>{{ t('diagnosis.field.executorAddress') }}</dt>
              <dd class="mono diagnosis-ellipsis" :title="report.basic.executorAddress">
                {{ display(report.basic.executorAddress) }}
              </dd>
            </div>
            <div class="diagnosis-kv-grid__wide">
              <dt>{{ t('diagnosis.field.triggerMsg') }}</dt>
              <dd
                class="diagnosis-message"
                :class="{ 'diagnosis-message--error': isMessageError(report.result.triggerMsg, report.facts.triggerFailed) }"
              >
                {{ display(report.result.triggerMsg) }}
              </dd>
            </div>
            <div class="diagnosis-kv-grid__wide">
              <dt>{{ t('diagnosis.field.handleMsg') }}</dt>
              <dd
                class="diagnosis-message"
                :class="{ 'diagnosis-message--error': isMessageError(report.result.handleMsg, report.facts.executionFailed) }"
              >
                {{ display(report.result.handleMsg) }}
              </dd>
            </div>
          </dl>
        </section>
      </div>

      <div class="diagnosis-grid diagnosis-grid--secondary">
        <section class="panel diagnosis-card">
          <h2>{{ t('diagnosis.section.error') }}</h2>
          <p class="muted diagnosis-stack-warning">{{ t('diagnosis.stackWarning') }}</p>
          <div v-if="report.error.contextErrors.length" class="diagnosis-context-errors">
            <span class="diagnosis-block-label">{{ t('diagnosis.field.contextErrors') }}</span>
            <ul>
              <li v-for="(item, index) in report.error.contextErrors" :key="index">{{ item }}</li>
            </ul>
          </div>
          <pre v-if="report.error.hasStack" class="diagnosis-stack"><span
            v-for="(line, index) in stackLines"
            :key="index"
            class="diagnosis-stack-line"
            :class="{ 'diagnosis-stack-line--error': isStackErrorLine(line) }"
          >{{ line }}{{ '\n' }}</span></pre>
          <p v-else class="muted">{{ t('diagnosis.noStack') }}</p>
        </section>

        <section class="panel diagnosis-card">
          <h2>{{ t('diagnosis.section.config') }}</h2>
          <dl class="diagnosis-kv-grid diagnosis-kv-grid--single">
            <div>
              <dt>{{ t('diagnosis.field.scheduleType') }}</dt>
              <dd>{{ asProvided(report.config.scheduleType) }}</dd>
            </div>
            <div>
              <dt>{{ t('diagnosis.field.scheduleConf') }}</dt>
              <dd class="mono">{{ asProvided(report.config.scheduleConf) }}</dd>
            </div>
            <div>
              <dt>{{ t('diagnosis.field.routeStrategy') }}</dt>
              <dd>{{ asProvided(report.config.executorRouteStrategy) }}</dd>
            </div>
            <div>
              <dt>{{ t('diagnosis.field.blockStrategy') }}</dt>
              <dd>{{ asProvided(report.config.executorBlockStrategy) }}</dd>
            </div>
            <div>
              <dt>{{ t('diagnosis.field.timeout') }}</dt>
              <dd class="mono">{{ report.config.executorTimeout === null ? t('diagnosis.field.notProvided') : report.config.executorTimeout }}</dd>
            </div>
            <div>
              <dt>{{ t('diagnosis.field.retryCount') }}</dt>
              <dd class="mono">{{ report.config.executorFailRetryCount === null ? t('diagnosis.field.notProvided') : report.config.executorFailRetryCount }}</dd>
            </div>
            <div>
              <dt>{{ t('diagnosis.field.childJobs') }}</dt>
              <dd class="mono">{{ asProvided(report.config.childJobId) }}</dd>
            </div>
            <div>
              <dt>{{ t('diagnosis.field.executorAppname') }}</dt>
              <dd class="mono">{{ asProvided(report.config.executorAppname) }}</dd>
            </div>
            <div>
              <dt>{{ t('diagnosis.field.registryNodes') }}</dt>
              <dd class="mono">{{ report.config.registryNodes.length ? report.config.registryNodes.join(', ') : t('diagnosis.field.notProvided') }}</dd>
            </div>
          </dl>
        </section>
      </div>

      <section class="panel diagnosis-card diagnosis-recommendations">
        <h2>{{ t('diagnosis.section.recommendations') }}</h2>
        <ol>
          <li v-for="key in report.recommendations" :key="key">{{ t(key) }}</li>
        </ol>
      </section>

      <section v-if="recentLogs.length > 0" class="panel diagnosis-card diagnosis-recent">
        <h2>{{ t('diagnosis.viewHistory') }}</h2>
        <div class="diagnosis-recent-list">
          <button
            v-for="item in recentLogs"
            :key="item.id"
            type="button"
            class="diagnosis-recent-item"
            :class="{ 'diagnosis-recent-item--active': item.id === record.id }"
            @click="openRecentLog(item)"
          >
            <span class="mono">#{{ item.id }}</span>
            <span class="diagnosis-ellipsis">{{ display(item.job_name || job?.name || job?.jobDesc) }}</span>
            <span class="muted">{{ formatDateTime(item.trigger_time) }}</span>
            <span
              class="badge"
              :class="item.handle_code === 200 ? 'badge--running' : item.handle_code === 0 ? 'badge--starting' : 'badge--error'"
            >
              {{ item.handle_code === 200 ? t('diagnosis.status.handleSuccess') : item.handle_code === 0 ? t('diagnosis.status.handleRunning') : t('diagnosis.status.handleFailed') }}
            </span>
          </button>
        </div>
      </section>
    </template>
  </div>
</template>

