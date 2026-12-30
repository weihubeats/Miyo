<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import AppIcon from './AppIcon.vue'
import ConfirmDialog from './ConfirmDialog.vue'
import { t } from '../i18n'
import { jobApi, logApi } from '../services/api'
import { formatDateTime, rawLogToRecord } from '../services/display'
import { activeInstance } from '../stores/instances'
import { recordAudit } from '../stores/audit'
import type { LogRecord } from '../types'

const props = defineProps<{
  open: boolean
  instanceId: string
  record: LogRecord | null
  jobName: string
  executorName: string
  focusStack?: boolean
}>()

const emit = defineEmits<{
  (event: 'close'): void
  (event: 'changed'): void
  (event: 'open-job', payload: { jobId: number; jobGroup: number }): void
  (event: 'open-executor', payload: { executorId: number }): void
  (event: 'open-diagnosis'): void
}>()

type LogState = 'trigger-failed' | 'running' | 'success' | 'failed'
type DialogAction = 'kill' | 'retry'

const isProduction = computed(() => activeInstance.value?.is_production === true)
const MAX_RENDER_CHARS = 1_500_000
const ERROR_KEYWORDS = /(error|exception|caused by|stacktrace|traceback|fatal|failed|失败|异常|堆栈)/i

const rec = ref<LogRecord | null>(null)
const content = ref('')
const nextFrom = ref(0)
const ended = ref(false)
const truncated = ref(false)
const loading = ref(false)
const error = ref('')
const cancelled = ref(false)
const tracking = ref(false)
const autoScroll = ref(true)
const logBox = ref<HTMLElement | null>(null)
const stackBox = ref<HTMLElement | null>(null)
const searchTerm = ref('')
const appliedSearch = ref('')
const notice = ref('')
const actionError = ref('')
const actionDialog = ref<DialogAction | null>(null)
const actionBusy = ref(false)
const nowMs = ref(Date.now())

let loadController: AbortController | null = null
let loadTimer: ReturnType<typeof setTimeout> | null = null
let trackTimer: ReturnType<typeof setInterval> | null = null
let clockTimer: ReturnType<typeof setInterval> | null = null
let noticeTimer: ReturnType<typeof setTimeout> | null = null
let requestSeq = 0
let cancelReason: 'user' | 'timeout' | '' = ''

const state = computed<LogState>(() => {
  const r = rec.value
  if (!r) return 'trigger-failed'
  if (r.trigger_code !== 200) return 'trigger-failed'
  if (r.handle_code === 0) return 'running'
  if (r.handle_code === 200) return 'success'
  return 'failed'
})
const isRunning = computed(() => state.value === 'running')
const isFailed = computed(() => state.value === 'failed' || state.value === 'trigger-failed')
const statusLabel = computed(() => {
  if (state.value === 'running') return t('logDetail.running')
  if (state.value === 'success') return t('logDetail.success')
  if (state.value === 'failed') return t('logDetail.failed')
  return t('logDetail.triggerFailed')
})
const statusCls = computed(() =>
  state.value === 'success'
    ? 'badge badge--running'
    : state.value === 'running'
      ? 'badge badge--starting'
      : 'badge badge--error',
)
const jobTitle = computed(() => props.jobName || rec.value?.job_name || `#${rec.value?.job_id ?? ''}`)
const viewed = computed(() => {
  const raw = content.value
  if (raw.length <= MAX_RENDER_CHARS) return { text: raw, limited: false }
  return { text: raw.slice(-MAX_RENDER_CHARS), limited: true }
})
const matchCount = computed(() => {
  const term = appliedSearch.value.trim()
  if (!term || !content.value) return 0
  const re = new RegExp(escapeRegExp(term), 'gi')
  return (content.value.match(re) ?? []).length
})
const viewedStartLine = computed(() => {
  if (!viewed.value.limited) return 1
  const totalLines = content.value.split('\n').length
  const shownLines = viewed.value.text.split('\n').length
  return Math.max(1, totalLines - shownLines + 1)
})
const renderedLog = computed(() =>
  renderLog(viewed.value.text, appliedSearch.value.trim(), viewedStartLine.value),
)
const stackText = computed(() => {
  if (!content.value) return rec.value?.handle_msg?.trim() ?? ''
  const lines = content.value.split('\n')
  const start = lines.findIndex((line) => /(exception|error|caused by|^\s*at\s)/i.test(line))
  if (start >= 0) {
    return lines.slice(start, Math.min(lines.length, start + 300)).join('\n').trim()
  }
  return isFailed.value ? (rec.value?.handle_msg?.trim() ?? '') : ''
})
const loadedLabel = computed(() => {
  if (!content.value) return t('logDetail.noLog')
  return t('logDetail.loadedSize', { size: content.value.length.toLocaleString() })
})
const liveDuration = computed(() => {
  const r = rec.value
  if (!r) return '—'
  const ms = recordDurationMs(r)
  if (ms !== null) return formatDuration(ms)
  if (state.value === 'running') {
    const start = parseDateTimeMs(r.trigger_time)
    if (start !== null) return formatDuration(Math.max(0, nowMs.value - start))
  }
  return '—'
})
const dialogTitle = computed(() =>
  actionDialog.value === 'kill' ? t('logDetail.killTitle') : t('logDetail.retryTitle'),
)
const dialogMessage = computed(() =>
  actionDialog.value === 'kill' ? t('logDetail.killMessage') : t('logDetail.retryMessage'),
)
const dialogConfirmText = computed(() =>
  actionDialog.value === 'kill' ? t('logDetail.killConfirm') : t('logDetail.retryConfirm'),
)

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

function parseDateTimeMs(value: unknown): number | null {
  if (typeof value === 'number' && Number.isFinite(value)) return value
  if (typeof value !== 'string' || !value.trim()) return null
  if (/^\d{10,}$/.test(value.trim())) return Number(value)
  const parsed = Date.parse(value.trim().replace(' ', 'T'))
  return Number.isFinite(parsed) ? parsed : null
}

function recordDurationMs(r: LogRecord): number | null {
  const start = parseDateTimeMs(r.trigger_time)
  const end = parseDateTimeMs(r.handle_time)
  if (start === null || end === null || end < start) return null
  return end - start
}

function formatDuration(ms: number): string {
  if (ms < 1000) return `${Math.round(ms)} ms`
  const seconds = ms / 1000
  if (seconds < 60) return `${seconds.toFixed(seconds < 10 ? 2 : 1)} s`
  const whole = Math.floor(seconds)
  const minutes = Math.floor(whole / 60)
  const remain = whole % 60
  if (minutes < 60) return `${minutes}m ${remain}s`
  const hours = Math.floor(minutes / 60)
  return `${hours}h ${minutes % 60}m ${remain}s`
}

function escapeHtml(value: string): string {
  return value
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#39;')
}

function escapeRegExp(value: string): string {
  return value.replace(/[.*+?^\${}()|[\]\\]/g, '\\$&')
}

function highlightLine(line: string, term: string): string {
  if (!term) return escapeHtml(line)
  const re = new RegExp(escapeRegExp(term), 'gi')
  let out = ''
  let last = 0
  let match: RegExpExecArray | null
  while ((match = re.exec(line)) !== null) {
    out += escapeHtml(line.slice(last, match.index))
    out += `<mark>${escapeHtml(match[0])}</mark>`
    last = match.index + match[0].length
    if (match[0].length === 0) re.lastIndex += 1
  }
  out += escapeHtml(line.slice(last))
  return out
}

function renderLog(text: string, term: string, startLine: number): string {
  if (!text) return ''
  return text
    .split('\n')
    .map((line, index) => {
      const cls = ERROR_KEYWORDS.test(line) ? 'log-line log-line--error' : 'log-line'
      const lineNo = startLine + index
      return `<span class="${cls}"><span class="log-line__no">${lineNo}</span><span class="log-line__text">${highlightLine(line, term)}</span></span>`
    })
    .join('')
}

function showNotice(message: string): void {
  notice.value = message
  if (noticeTimer) clearTimeout(noticeTimer)
  noticeTimer = setTimeout(() => {
    notice.value = ''
  }, 4000)
}

function resetLogState(): void {
  requestSeq += 1
  stopTracking()
  if (loadController) {
    loadController.abort()
    loadController = null
  }
  if (loadTimer) {
    clearTimeout(loadTimer)
    loadTimer = null
  }
  content.value = ''
  nextFrom.value = 0
  ended.value = false
  truncated.value = false
  loading.value = false
  error.value = ''
  cancelled.value = false
  autoScroll.value = true
  searchTerm.value = ''
  appliedSearch.value = ''
  notice.value = ''
  actionError.value = ''
  actionDialog.value = null
  actionBusy.value = false
  cancelReason = ''
  rec.value = props.record ? { ...props.record } : null
}

async function scrollToBottom(force = false): Promise<void> {
  if (!force && !autoScroll.value) return
  await nextTick()
  if (logBox.value) logBox.value.scrollTop = logBox.value.scrollHeight
}

function appendChunk(chunk: { log_content: string }): void {
  const text = chunk.log_content
  if (!text) return
  if (content.value && !content.value.endsWith('\n')) content.value += '\n'
  content.value += text
}

async function loadChunk(from: number, silent = false): Promise<void> {
  const r = rec.value
  if (!r || !props.instanceId || loading.value) return
  if (!silent) error.value = ''
  cancelled.value = false
  requestSeq += 1
  const seq = requestSeq
  if (loadController) loadController.abort()
  loadController = new AbortController()
  cancelReason = ''
  loading.value = true
  loadTimer = setTimeout(() => {
    cancelReason = 'timeout'
    loadController?.abort()
  }, 25_000)
  try {
    const chunk = await logApi.execDetail(props.instanceId, r.id, from, loadController.signal)
    if (seq !== requestSeq) return
    appendChunk(chunk)
    if (chunk.log_content) truncated.value = chunk.truncated && !chunk.is_end
    else truncated.value = false
    ended.value = chunk.is_end
    nextFrom.value = chunk.next_from_line_num ?? from
    if (ended.value) {
      stopTracking()
      void refreshRecord(true)
    }
    if (!silent) error.value = ''
    await scrollToBottom()
    if (props.focusStack) {
      await nextTick()
      stackBox.value?.scrollIntoView({ block: 'center' })
    }
  } catch (err) {
    if (seq !== requestSeq) return
    const reason = cancelReason as 'user' | 'timeout' | ''
    if (reason === 'user') {
      cancelled.value = true
      return
    }
    if (reason === 'timeout') {
      error.value = t('logDetail.timeout')
      return
    }
    if (isCancelled(err)) return
    error.value = `${t('logDetail.loadFailed')}：${errorMessage(err)}`
  } finally {
    if (seq === requestSeq) {
      loading.value = false
      if (loadTimer) {
        clearTimeout(loadTimer)
        loadTimer = null
      }
      loadController = null
      cancelReason = ''
    }
  }
}

function cancelRequest(): void {
  if (!loading.value) return
  cancelReason = 'user'
  stopTracking()
  loadController?.abort()
}

function stopTracking(): void {
  tracking.value = false
  if (trackTimer) {
    clearInterval(trackTimer)
    trackTimer = null
  }
}

function startTracking(): void {
  if (!isRunning.value || tracking.value) return
  tracking.value = true
  void loadChunk(nextFrom.value)
  if (trackTimer) clearInterval(trackTimer)
  trackTimer = setInterval(() => {
    if (!tracking.value || loading.value) return
    if (ended.value) {
      stopTracking()
      return
    }
    void loadChunk(nextFrom.value)
  }, 2000)
}

async function refreshRecord(silent = false): Promise<void> {
  const r = rec.value
  if (!r || !props.instanceId) return
  try {
    const raw = await logApi.get(props.instanceId, r.job_group, r.job_id, r.id)
    const updated = rawLogToRecord(raw as unknown as Record<string, unknown>)
    rec.value = { ...r, ...updated }
    if (tracking.value && state.value !== 'running') stopTracking()
    if (!silent) showNotice(t('logDetail.refreshed'))
  } catch (err) {
    if (!silent) actionError.value = errorMessage(err)
  }
}

async function reload(): Promise<void> {
  stopTracking()
  if (loadController) loadController.abort()
  requestSeq += 1
  content.value = ''
  nextFrom.value = 0
  ended.value = false
  truncated.value = false
  error.value = ''
  cancelled.value = false
  loading.value = false
  void refreshRecord(true)
  await loadChunk(0)
}

async function copyLog(): Promise<void> {
  const text = content.value
  if (!text) return
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text)
    } else {
      fallbackCopy(text)
    }
    showNotice(t('logDetail.copied'))
  } catch {
    try {
      fallbackCopy(text)
      showNotice(t('logDetail.copied'))
    } catch {
      showNotice(t('logDetail.copyFailed'))
    }
  }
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

function downloadLog(): void {
  if (!content.value || !rec.value) return
  const blob = new Blob([content.value], { type: 'text/plain;charset=utf-8' })
  const url = URL.createObjectURL(blob)
  const link = document.createElement('a')
  link.href = url
  link.download = `xxl-job-log-${rec.value.id}.log`
  document.body.appendChild(link)
  link.click()
  document.body.removeChild(link)
  setTimeout(() => URL.revokeObjectURL(url), 1000)
  showNotice(t('logDetail.downloaded'))
}

function toggleAutoScroll(): void {
  autoScroll.value = !autoScroll.value
  if (autoScroll.value) void scrollToBottom(true)
}

function applySearch(): void {
  appliedSearch.value = searchTerm.value.trim()
  void nextTick(() => {
    const mark = logBox.value?.querySelector('mark')
    mark?.scrollIntoView({ block: 'center' })
  })
}

function clearSearch(): void {
  searchTerm.value = ''
  appliedSearch.value = ''
}

function requestKill(): void {
  if (!isRunning.value) return
  actionError.value = ''
  actionDialog.value = 'kill'
}

function requestRetry(): void {
  if (!isFailed.value) return
  actionError.value = ''
  actionDialog.value = 'retry'
}

async function confirmAction(): Promise<void> {
  const action = actionDialog.value
  const r = rec.value
  if (!action || !r || actionBusy.value) return
  actionBusy.value = true
  actionError.value = ''
  const instance = activeInstance.value
  const targetName = props.jobName || '—'
  try {
    if (action === 'kill') {
      await logApi.kill(props.instanceId, r.id)
      void recordAudit({
        instance,
        action: 'log.kill',
        targetId: r.id,
        targetName,
        result: 'success',
      })
      showNotice(t('logDetail.killDone'))
      await refreshRecord(true)
    } else {
      await jobApi.trigger(
        props.instanceId,
        r.job_id,
        r.executor_param ?? '',
        r.executor_address ?? '',
      )
      void recordAudit({
        instance,
        action: 'log.retry',
        targetId: r.job_id,
        targetName,
        result: 'success',
      })
      showNotice(t('logDetail.retryDone'))
    }
    emit('changed')
    actionDialog.value = null
  } catch (err) {
    void recordAudit({
      instance,
      action: action === 'kill' ? 'log.kill' : 'log.retry',
      targetId: action === 'kill' ? r.id : r.job_id,
      targetName,
      result: 'failed',
      errorMessage: errorMessage(err),
    })
    actionError.value = t(action === 'kill' ? 'logDetail.killFailed' : 'logDetail.retryFailed', {
      message: errorMessage(err),
    })
    actionDialog.value = null
  } finally {
    actionBusy.value = false
  }
}

function openTask(): void {
  const r = rec.value
  if (r) emit('open-job', { jobId: r.job_id, jobGroup: r.job_group })
}

function openExecutor(): void {
  const r = rec.value
  if (r && r.job_group > 0) emit('open-executor', { executorId: r.job_group })
}

function close(): void {
  stopTracking()
  if (loadController) loadController.abort()
  if (loadTimer) clearTimeout(loadTimer)
  emit('close')
}

watch(
  () => [props.open, props.record?.id ?? null, props.instanceId] as const,
  ([open]) => {
    resetLogState()
    if (open && props.record && props.instanceId) {
      void loadChunk(0)
      void refreshRecord(true)
    }
  },
  { immediate: true },
)

watch(isRunning, (running) => {
  if (!running) stopTracking()
})

onMounted(() => {
  clockTimer = setInterval(() => {
    nowMs.value = Date.now()
  }, 1000)
})

onBeforeUnmount(() => {
  requestSeq += 1
  stopTracking()
  if (loadController) loadController.abort()
  if (loadTimer) clearTimeout(loadTimer)
  if (clockTimer) clearInterval(clockTimer)
  if (noticeTimer) clearTimeout(noticeTimer)
})
</script>

<template>
  <section v-if="open && rec" class="panel log-detail-workspace log-detail-workspace--modern">
    <header class="log-detail-workspace__head">
      <div class="log-detail-workspace__heading">
        <button class="btn btn--small" @click="close">
          <AppIcon name="chevron-left" :size="14" />
          {{ t('logDetail.back') }}
        </button>
        <div class="log-detail-workspace__title-block">
          <div class="log-detail-workspace__title-row">
            <h2>{{ jobTitle }}</h2>
            <span class="badge" :class="statusCls">
              <i class="status-dot" />{{ statusLabel }}
            </span>
            <span class="tag-soft">{{ liveDuration }}</span>
          </div>
          <div class="log-detail-workspace__submeta">
            <span>{{ t('logDetail.logId') }} <b class="mono">#{{ rec.id }}</b></span>
            <span>{{ formatDateTime(rec.trigger_time) }}</span>
            <span>{{ t('logDetail.handler') }} <b class="mono">{{ rec.executor_handler || '—' }}</b></span>
            <span>{{ t('logDetail.duration') }} <b>{{ liveDuration }}</b></span>
          </div>
        </div>
      </div>
      <div class="log-detail-workspace__actions">
        <button
          v-if="isRunning"
          class="btn btn--small btn--danger"
          :disabled="actionBusy"
          :title="t('logDetail.killMessage')"
          @click="requestKill"
        >
          <AppIcon name="x" :size="14" />
          {{ t('logDetail.kill') }}
        </button>
        <button v-if="isFailed" class="btn btn--small" :disabled="actionBusy" @click="requestRetry">
          <AppIcon name="refresh" :size="14" />
          {{ t('logDetail.retry') }}
        </button>
        <button v-if="isFailed" class="btn btn--small" @click="emit('open-diagnosis')">
          <AppIcon name="shield" :size="14" />
          {{ t('logDetail.diagnose') }}
        </button>
        <button class="btn btn--small" @click="openTask">
          <AppIcon name="tasks" :size="14" />
          {{ t('logDetail.openTask') }}
        </button>
        <button class="btn btn--small" :disabled="rec.job_group <= 0" @click="openExecutor">
          <AppIcon name="server" :size="14" />
          {{ t('logDetail.openExecutor') }}
        </button>
        <button class="btn btn--small" :disabled="loading" @click="reload">
          <AppIcon name="refresh" :size="14" />
          {{ loading ? t('logDetail.refreshing') : t('logDetail.refresh') }}
        </button>
      </div>
    </header>

    <p class="muted log-detail-workspace__hint">
      <AppIcon name="shield" :size="14" />
      {{ t('logDetail.actionHint') }}
    </p>
    <p v-if="isProduction" class="notice notice--danger" role="alert">{{ t('prod.banner') }}</p>
    <p v-if="notice" class="notice notice--success">{{ notice }}</p>
    <p v-if="actionError" class="notice notice--warn">{{ actionError }}</p>

    <div class="log-detail-workspace__body">
      <div class="log-detail-workspace__main">
        <section class="log-card log-viewer-card">
          <header class="log-card__head">
            <div>
              <h3>{{ t('logDetail.logContent') }}</h3>
              <p class="muted log-viewer__caption">
                {{ loadedLabel }}
              </p>
            </div>
            <div class="log-card__tools">
              <label class="log-search-wrap">
                <AppIcon name="search" :size="14" />
                <input
                  v-model="searchTerm"
                  class="input log-search"
                  :placeholder="t('logDetail.searchPlaceholder')"
                  @keyup.enter="applySearch"
                />
              </label>
              <button class="btn btn--small" @click="applySearch">{{ t('logDetail.search') }}</button>
              <button v-if="appliedSearch" class="btn btn--small" @click="clearSearch">
                {{ t('logDetail.clearSearch') }}
              </button>
              <span v-if="appliedSearch" class="muted log-search-count">
                {{ matchCount > 0 ? t('logDetail.matches', { count: matchCount }) : t('logDetail.searchNoMatch') }}
              </span>
            </div>
          </header>

          <div class="log-viewer__toolbar">
            <div class="log-viewer__state">
              <span v-if="loading" class="muted">{{ t('logDetail.loading') }}</span>
              <button v-if="loading" class="btn btn--small btn--danger" @click="cancelRequest">
                {{ t('logDetail.cancelRequest') }}
              </button>
              <span v-else-if="tracking" class="badge badge--starting">{{ t('logDetail.tracking') }}</span>
              <span v-else-if="ended" class="muted">{{ t('logDetail.end') }}</span>
              <span v-else-if="cancelled" class="muted">{{ t('logDetail.cancelled') }}</span>
            </div>
            <span class="log-viewer__spacer" />
            <button class="btn btn--small" @click="toggleAutoScroll">
              {{ autoScroll ? t('logDetail.pauseScroll') : t('logDetail.resumeScroll') }}
            </button>
            <button
              v-if="isRunning && !tracking"
              class="btn btn--small"
              :disabled="loading"
              @click="startTracking"
            >
              {{ t('logDetail.startTracking') }}
            </button>
            <button v-if="tracking" class="btn btn--small" @click="stopTracking">
              {{ t('logDetail.stopTracking') }}
            </button>
            <button
              v-if="!ended && !tracking"
              class="btn btn--small"
              :disabled="loading"
              @click="loadChunk(nextFrom)"
            >
              {{ t('logDetail.loadMore') }}
            </button>
            <button class="btn btn--small" :disabled="!content" @click="copyLog">
              {{ t('logDetail.copy') }}
            </button>
            <button class="btn btn--small" :disabled="!content" @click="downloadLog">
              {{ t('logDetail.download') }}
            </button>
          </div>

          <p v-if="isRunning && !tracking" class="muted log-viewer__hint">{{ t('logDetail.trackHint') }}</p>
          <p v-if="viewed.limited" class="notice notice--warn">
            {{ t('logDetail.renderLimit', { size: '1.5 MB' }) }}
          </p>
          <p v-if="truncated" class="notice notice--warn">{{ t('logDetail.truncated') }}</p>
          <p v-if="error" class="notice notice--warn">
            {{ error }}
            <button class="link-button notice__action" @click="loadChunk(nextFrom)">{{ t('common.retry') }}</button>
          </p>

          <div ref="logBox" class="log-viewer">
            <div v-if="!content && loading" class="chart-empty">{{ t('logDetail.loading') }}</div>
            <div v-else-if="!content && error" class="chart-empty">{{ t('logDetail.loadFailed') }}</div>
            <div v-else-if="!content && ended" class="chart-empty">{{ t('logDetail.noLog') }}</div>
            <pre v-else class="log-viewer__content" v-html="renderedLog" />
          </div>
        </section>
      </div>

      <aside class="log-detail-workspace__side">
        <div class="log-side-panel">
          <section class="log-side-section">
            <h3><AppIcon name="code" :size="14" />{{ t('logDetail.params') }}</h3>
            <pre class="log-param">{{ rec.executor_param || '—' }}</pre>
          </section>

          <section class="log-side-section">
            <h3><AppIcon name="logs" :size="14" />{{ t('logDetail.scheduleInfo') }}</h3>
            <dl class="log-meta">
              <div>
                <dt>{{ t('logDetail.jobId') }}</dt>
                <dd class="mono">#{{ rec.job_id }}</dd>
              </div>
              <div>
                <dt>{{ t('logDetail.logId') }}</dt>
                <dd class="mono">#{{ rec.id }}</dd>
              </div>
              <div>
                <dt>{{ t('logDetail.executor') }}</dt>
                <dd>{{ executorName || '—' }}</dd>
              </div>
              <div>
                <dt>{{ t('logDetail.handler') }}</dt>
                <dd class="mono">{{ rec.executor_handler || '—' }}</dd>
              </div>
              <div>
                <dt>{{ t('logDetail.executionTime') }}</dt>
                <dd>{{ formatDateTime(rec.trigger_time) }}</dd>
              </div>
              <div>
                <dt>{{ t('logDetail.duration') }}</dt>
                <dd>{{ liveDuration }}</dd>
              </div>
              <div class="log-meta__wide">
                <dt>{{ t('logDetail.triggerMsg') }}</dt>
                <dd class="log-meta__pre">{{ rec.trigger_msg || '—' }}</dd>
              </div>
              <div class="log-meta__wide">
                <dt>{{ t('logDetail.handleMsg') }}</dt>
                <dd class="log-meta__pre">{{ rec.handle_msg || '—' }}</dd>
              </div>
            </dl>
          </section>

          <section class="log-side-section">
            <h3><AppIcon name="link" :size="14" />{{ t('logDetail.executorAddress') }}</h3>
            <p class="mono log-side-address">{{ rec.executor_address || '—' }}</p>
          </section>

          <section class="log-side-section">
            <h3><AppIcon name="check" :size="14" />{{ t('logDetail.returnCode') }}</h3>
            <div class="log-code-grid">
              <div>
                <span>{{ t('logDetail.triggerCode') }}</span>
                <strong class="mono">{{ rec.trigger_code }}</strong>
              </div>
              <div>
                <span>{{ t('logDetail.returnCode') }}</span>
                <strong class="mono">{{ rec.handle_code }}</strong>
              </div>
            </div>
          </section>

          <section ref="stackBox" class="log-side-section">
            <h3><AppIcon name="shield" :size="14" />{{ t('logDetail.errorStack') }}</h3>
            <pre v-if="stackText" class="log-stack">{{ stackText }}</pre>
            <p v-else class="muted">{{ t('logDetail.noStack') }}</p>
            <p v-if="stackText && content && isFailed" class="muted log-card__caption">
              {{ t('logDetail.stackLines') }}
            </p>
          </section>
        </div>
      </aside>
    </div>

    <ConfirmDialog
      :open="actionDialog !== null"
      :title="dialogTitle"
      :message="dialogMessage"
      :confirm-text="dialogConfirmText"
      :cancel-text="t('common.close')"
      :danger="actionDialog === 'kill'"
      :busy="actionBusy"
      :production="isProduction"
      @confirm="confirmAction"
      @cancel="actionDialog = null"
    />
  </section>
</template>
