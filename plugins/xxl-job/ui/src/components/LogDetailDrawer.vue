<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { t } from '../i18n'
import { logApi } from '../services/api'
import { formatDateTime, statusClass } from '../services/display'
import type { LogRecord } from '../types'

const props = defineProps<{
  open: boolean
  instanceId: string
  record: LogRecord | null
}>()

const emit = defineEmits<{
  (event: 'close'): void
}>()

const logContent = ref('')
const loading = ref(false)
const error = ref('')
const ended = ref(false)
const nextFromLine = ref(0)
let requestSeq = 0
let controller: AbortController | null = null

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

function reset(): void {
  requestSeq += 1
  if (controller) {
    controller.abort()
    controller = null
  }
  logContent.value = ''
  loading.value = false
  error.value = ''
  ended.value = false
  nextFromLine.value = 0
}

async function loadNext(): Promise<void> {
  if (!props.record || loading.value || ended.value) return
  const seq = ++requestSeq
  if (controller) controller.abort()
  controller = new AbortController()
  loading.value = true
  error.value = ''
  try {
    const chunk = await logApi.execDetail(
      props.instanceId,
      props.record.id,
      nextFromLine.value,
      controller.signal,
    )
    if (seq !== requestSeq) return
    if (chunk.log_content) {
      const prefix = logContent.value && !logContent.value.endsWith('\n') ? '\n' : ''
      logContent.value += prefix + chunk.log_content
    }
    if (chunk.is_end) {
      ended.value = true
    }
    const next = Math.max(nextFromLine.value + 1, chunk.to_line_num + 1)
    if (!chunk.is_end && next <= nextFromLine.value) {
      ended.value = true
    } else {
      nextFromLine.value = next
    }
  } catch (err) {
    if (seq === requestSeq && !isCancelled(err)) {
      error.value = errorMessage(err)
    }
  } finally {
    if (seq === requestSeq) {
      loading.value = false
      controller = null
    }
  }
}

function close(): void {
  reset()
  emit('close')
}

function onKeydown(event: KeyboardEvent): void {
  if (event.key === 'Escape' && props.open) close()
}

watch(
  () => [props.open, props.record?.id ?? null, props.instanceId] as const,
  ([open]) => {
    reset()
    if (open && props.record && props.instanceId) {
      void loadNext()
    }
  },
  { immediate: true },
)

onMounted(() => window.addEventListener('keydown', onKeydown))
onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKeydown)
  reset()
})
</script>

<template>
  <div v-if="open && record" class="drawer-overlay" @click.self="close">
    <aside class="detail-drawer" role="dialog" aria-modal="true" :aria-label="t('detail.title')">
      <header class="detail-drawer__head">
        <div>
          <h2>{{ t('detail.title') }}</h2>
          <p class="muted">{{ t('detail.subtitle', { id: record.id }) }}</p>
        </div>
        <button class="btn btn--small" @click="close">{{ t('detail.close') }}</button>
      </header>

      <div class="detail-drawer__body">
        <dl class="detail-grid">
          <div>
            <dt>{{ t('detail.job') }}</dt>
            <dd>{{ record.job_name || `#${record.job_id}` }}</dd>
          </div>
          <div>
            <dt>{{ t('detail.triggerTime') }}</dt>
            <dd>{{ formatDateTime(record.trigger_time) }}</dd>
          </div>
          <div>
            <dt>{{ t('detail.handleTime') }}</dt>
            <dd>{{ formatDateTime(record.handle_time) }}</dd>
          </div>
          <div>
            <dt>{{ t('detail.status') }}</dt>
            <dd>
              <span :class="statusClass(record.handle_code)">
                {{
                  record.handle_code === 0
                    ? t('detail.running')
                    : record.handle_code === 200
                      ? t('detail.success')
                      : t('detail.failed')
                }}
              </span>
            </dd>
          </div>
          <div>
            <dt>{{ t('detail.triggerCode') }}</dt>
            <dd class="mono">{{ record.trigger_code }}</dd>
          </div>
          <div>
            <dt>{{ t('detail.handleCode') }}</dt>
            <dd class="mono">{{ record.handle_code }}</dd>
          </div>
          <div class="detail-grid__wide">
            <dt>{{ t('detail.executor') }}</dt>
            <dd class="mono">{{ record.executor_address || '—' }}</dd>
          </div>
          <div class="detail-grid__wide">
            <dt>{{ t('detail.triggerMsg') }}</dt>
            <dd class="detail-msg">{{ record.trigger_msg || '—' }}</dd>
          </div>
          <div class="detail-grid__wide">
            <dt>{{ t('detail.handleMsg') }}</dt>
            <dd class="detail-msg">{{ record.handle_msg || '—' }}</dd>
          </div>
        </dl>

        <section class="detail-log">
          <h3>{{ t('detail.log') }}</h3>
          <div v-if="loading && !logContent" class="chart-empty">{{ t('detail.loading') }}</div>
          <div v-else-if="error && !logContent" class="notice notice--warn">
            {{ t('detail.loadFailed') }}：{{ error }}
          </div>
          <pre v-else-if="logContent" class="detail-log__content">{{ logContent }}</pre>
          <div v-else-if="ended" class="chart-empty">{{ t('detail.noLog') }}</div>

          <div v-if="error" class="notice notice--warn">{{ t('detail.loadFailed') }}：{{ error }}</div>
          <div class="detail-log__actions">
            <span v-if="loading" class="muted">{{ t('detail.loading') }}</span>
            <span v-else-if="ended" class="muted">{{ t('detail.end') }}</span>
            <button v-else class="btn btn--small" :disabled="loading" @click="loadNext">
              {{ t('detail.loadMore') }}
            </button>
            <button v-if="error" class="btn btn--small" @click="loadNext">{{ t('common.retry') }}</button>
          </div>
        </section>
      </div>
    </aside>
  </div>
</template>
