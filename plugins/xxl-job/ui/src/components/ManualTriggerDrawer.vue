<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import AppIcon from './AppIcon.vue'
import { t, type MessageKey } from '../i18n'
import { jobApi } from '../services/api'
import { jobName } from '../services/display'
import { activeInstance } from '../stores/instances'
import { recordAudit } from '../stores/audit'
import type { JobRecord } from '../types'

const props = defineProps<{
  open: boolean
  instanceId: string
  job: JobRecord | null
}>()

const emit = defineEmits<{
  (event: 'close'): void
  (event: 'open-logs', jobId: number): void
}>()

const isProduction = computed(() => activeInstance.value?.is_production === true)
const scheduleSummary = computed(() => {
  const job = props.job
  if (!job) return ''
  const type = job.scheduleType || 'NONE'
  const typeLabel = t(`options.schedule.${type}` as MessageKey)
  return type === 'NONE' ? typeLabel : `${typeLabel} · ${job.scheduleConf ?? ''}`
})
const executorParam = ref('')
const addressList = ref('')
const sending = ref(false)
const error = ref('')
const result = ref('')
let seq = 0

function errorMessage(err: unknown): string {
  if (err && typeof err === 'object') {
    const e = err as { code?: string; message?: string }
    if (e.code || e.message) return `${e.code ? `[${e.code}] ` : ''}${e.message ?? ''}`
  }
  return err instanceof Error ? err.message : String(err)
}

function resultMessage(value: unknown): string {
  if (typeof value === 'string') return value
  if (value === null || value === undefined) return ''
  try {
    return JSON.stringify(value)
  } catch {
    return String(value)
  }
}

function reset(): void {
  seq += 1
  executorParam.value = props.job?.executorParam ?? ''
  addressList.value = ''
  sending.value = false
  error.value = ''
  result.value = ''
}

function close(): void {
  if (sending.value) return
  emit('close')
}

async function submit(): Promise<void> {
  if (!props.job || sending.value) return
  const currentSeq = ++seq
  sending.value = true
  error.value = ''
  result.value = ''
  const job = props.job
  const instance = activeInstance.value
  const targetName = jobName(job) || t('tasks.unnamed')
  try {
    const response = await jobApi.trigger(
      props.instanceId,
      job.id,
      executorParam.value,
      addressList.value.trim(),
    )
    void recordAudit({
      instance,
      action: 'task.trigger',
      targetId: job.id,
      targetName,
      result: 'success',
    })
    if (currentSeq !== seq) return
    result.value = resultMessage(response)
  } catch (err) {
    void recordAudit({
      instance,
      action: 'task.trigger',
      targetId: job.id,
      targetName,
      result: 'failed',
      errorMessage: errorMessage(err),
    })
    if (currentSeq === seq) error.value = errorMessage(err)
  } finally {
    if (currentSeq === seq) sending.value = false
  }
}

function openLogs(): void {
  if (!props.job) return
  const jobId = props.job.id
  emit('open-logs', jobId)
}

function onKeydown(event: KeyboardEvent): void {
  if (event.key === 'Escape' && props.open) close()
}

watch(
  () => [props.open, props.job?.id ?? null, props.instanceId] as const,
  ([open]) => {
    if (open) reset()
  },
  { immediate: true },
)

onMounted(() => window.addEventListener('keydown', onKeydown))
onBeforeUnmount(() => {
  seq += 1
  window.removeEventListener('keydown', onKeydown)
})
</script>

<template>
  <div v-if="open && job" class="drawer-overlay" @click.self="close">
    <aside class="detail-drawer trigger-drawer" role="dialog" aria-modal="true" :aria-label="t('trigger.title')">
      <header class="detail-drawer__head">
        <div>
          <h2>{{ t('trigger.title') }}</h2>
          <p class="muted">{{ t('trigger.subtitle') }}</p>
        </div>
        <button class="btn btn--small" :disabled="sending" @click="close">{{ t('common.close') }}</button>
      </header>

      <div class="detail-drawer__body trigger-body">
        <p v-if="isProduction" class="notice notice--danger" role="alert">{{ t('prod.banner') }}</p>

        <section class="trigger-hero">
          <div class="trigger-hero__identity">
            <span class="trigger-hero__icon"><AppIcon name="activity" :size="18" /></span>
            <div class="trigger-hero__copy">
              <strong :title="jobName(job) || t('tasks.unnamed')">{{ jobName(job) || t('tasks.unnamed') }}</strong>
              <span class="mono">#{{ job.id }} · {{ job.executorHandler || '—' }}</span>
            </div>
            <span class="badge" :class="job.triggerStatus === 1 ? 'badge--running' : 'badge--idle'">
              <i class="status-dot" />
              {{ job.triggerStatus === 1 ? t('tasks.running') : t('tasks.stopped') }}
            </span>
          </div>
          <div class="trigger-hero__meta">
            <span class="tag-soft">{{ scheduleSummary }}</span>
            <span class="tag-soft">{{ t('trigger.executorGroup') }} #{{ job.jobGroup }}</span>
          </div>
        </section>

        <section class="trigger-section">
          <div class="trigger-section__head">
            <h3>{{ t('trigger.paramsSection') }}</h3>
            <p>{{ t('trigger.addressHint') }}</p>
          </div>
          <label class="field">
            <span>{{ t('trigger.param') }}</span>
            <textarea
              v-model="executorParam"
              class="textarea mono"
              rows="4"
              :placeholder="t('trigger.paramPlaceholder')"
              spellcheck="false"
              :disabled="sending"
            />
          </label>
          <label class="field trigger-address-field">
            <span>{{ t('trigger.address') }}</span>
            <input
              v-model="addressList"
              class="input mono"
              :placeholder="t('trigger.addressPlaceholder')"
              :disabled="sending"
              autocomplete="off"
            />
          </label>
        </section>

        <section class="trigger-preview">
          <div class="trigger-preview__head">
            <h3>{{ t('trigger.preview') }}</h3>
            <span class="tag-soft">{{ job.triggerStatus === 1 ? t('tasks.running') : t('tasks.stopped') }}</span>
          </div>
          <dl class="detail-grid trigger-preview__grid">
            <div>
              <dt>{{ t('trigger.previewJob') }}</dt>
              <dd>{{ jobName(job) || t('tasks.unnamed') }} (#{{ job.id }})</dd>
            </div>
            <div>
              <dt>{{ t('trigger.currentStatus') }}</dt>
              <dd>{{ job.triggerStatus === 1 ? t('tasks.running') : t('tasks.stopped') }}</dd>
            </div>
            <div>
              <dt>{{ t('trigger.schedule') }}</dt>
              <dd class="mono preview-value">{{ scheduleSummary }}</dd>
            </div>
            <div>
              <dt>{{ t('trigger.executorGroup') }}</dt>
              <dd class="mono">#{{ job.jobGroup }}</dd>
            </div>
            <div class="detail-grid__wide">
              <dt>{{ t('trigger.previewParam') }}</dt>
              <dd class="preview-value mono">
                {{ executorParam.trim() || t('trigger.previewEmpty') }}
              </dd>
            </div>
            <div class="detail-grid__wide">
              <dt>{{ t('trigger.previewAddress') }}</dt>
              <dd class="preview-value mono">
                {{ addressList.trim() || t('trigger.previewEmpty') }}
              </dd>
            </div>
          </dl>
          <p class="notice notice--warn trigger-preview__note">
            <AppIcon name="shield" :size="15" />
            {{ t('trigger.confirmNote') }}
          </p>
        </section>

        <section v-if="result" class="trigger-result trigger-result--success">
          <div class="trigger-result__head">
            <span class="trigger-result__icon"><AppIcon name="check" :size="16" /></span>
            <div>
              <h3>{{ t('trigger.successTitle') }}</h3>
              <p>{{ t('trigger.successBody') }}</p>
            </div>
          </div>
          <p class="mono trigger-result__detail">{{ t('trigger.successDetail', { message: result }) }}</p>
          <p class="notice trigger-result__hint">{{ t('trigger.resultHint') }}</p>
          <div class="actions">
            <button class="btn btn--primary" @click="openLogs">
              <AppIcon name="logs" :size="15" />
              {{ t('trigger.openLogs') }}
            </button>
            <button class="btn" @click="close">{{ t('common.close') }}</button>
          </div>
        </section>

        <section v-if="error" class="trigger-result trigger-result--error">
          <div class="trigger-result__head">
            <span class="trigger-result__icon"><AppIcon name="x" :size="16" /></span>
            <div>
              <h3>{{ t('trigger.failureTitle') }}</h3>
              <p class="mono">{{ error }}</p>
            </div>
          </div>
          <div class="actions">
            <button class="btn btn--primary" :disabled="sending" @click="submit">
              {{ sending ? t('trigger.submitting') : t('trigger.retry') }}
            </button>
          </div>
        </section>
      </div>

      <footer v-if="!result" class="job-editor__footer trigger-footer">
        <button class="btn" :disabled="sending" @click="close">{{ t('common.close') }}</button>
        <button class="btn btn--primary" :disabled="sending" @click="submit">
          {{ sending ? t('trigger.submitting') : t('trigger.submit') }}
        </button>
      </footer>
    </aside>
  </div>
</template>
