<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import AppIcon from '../components/AppIcon.vue'
import AppSelect from '../components/AppSelect.vue'
import AuditDetailDrawer from '../components/AuditDetailDrawer.vue'
import ConfirmDialog from '../components/ConfirmDialog.vue'
import PageHeader from '../components/PageHeader.vue'
import StatePanel from '../components/StatePanel.vue'
import { t, type MessageKey } from '../i18n'
import { formatDateTime } from '../services/display'
import {
  AUDIT_ACTIONS,
  AUDIT_ACTION_LABEL_KEYS,
  auditLoading,
  auditRecordText,
  auditRecords,
  auditStorageError,
  clearAuditRecords,
  loadAuditRecords,
  type AuditAction,
  type AuditRecord,
  type AuditResult,
} from '../stores/audit'

type TimeRange = 'all' | '1h' | '24h' | '7d' | '30d'

const TIME_RANGES: { value: TimeRange; labelKey: MessageKey; ms: number }[] = [
  { value: 'all', labelKey: 'audit.filter.allTimes', ms: 0 },
  { value: '1h', labelKey: 'audit.filter.1h', ms: 60 * 60 * 1000 },
  { value: '24h', labelKey: 'audit.filter.24h', ms: 24 * 60 * 60 * 1000 },
  { value: '7d', labelKey: 'audit.filter.7d', ms: 7 * 24 * 60 * 60 * 1000 },
  { value: '30d', labelKey: 'audit.filter.30d', ms: 30 * 24 * 60 * 60 * 1000 },
]

const timeRange = ref<TimeRange>('all')
const instanceFilter = ref('all')
const actionFilter = ref<'all' | AuditAction>('all')
const resultFilter = ref<'all' | AuditResult>('all')
const selectedRecord = ref<AuditRecord | null>(null)
const showClearConfirm = ref(false)
const clearing = ref(false)
const notice = ref('')
const noticeKind = ref<'success' | 'warn'>('success')
let noticeTimer: ReturnType<typeof setTimeout> | null = null

const instanceOptions = computed(() => {
  const seen = new Map<string, string>()
  for (const record of auditRecords.value) {
    if (!seen.has(record.instanceId)) {
      seen.set(record.instanceId, record.instanceName || record.instanceId || '—')
    }
  }
  return Array.from(seen.entries()).map(([id, name]) => ({ id, name }))
})
const timeRangeOptions = computed(() =>
  TIME_RANGES.map((range) => ({ value: range.value, label: t(range.labelKey) })),
)
const instanceSelectOptions = computed(() => [
  { value: 'all', label: t('audit.filter.allInstances') },
  ...instanceOptions.value.map((option) => ({
    value: option.id,
    label: `${option.name} · ${option.id || '—'}`,
  })),
])
const actionSelectOptions = computed(() => [
  { value: 'all', label: t('audit.filter.allActions') },
  ...AUDIT_ACTIONS.map((action) => ({ value: action, label: actionLabel(action) })),
])
const resultSelectOptions = computed(() => [
  { value: 'all', label: t('audit.filter.allResults') },
  { value: 'success', label: t('audit.result.success') },
  { value: 'failed', label: t('audit.result.failed') },
])
const hasActiveFilters = computed(
  () =>
    timeRange.value !== 'all' ||
    instanceFilter.value !== 'all' ||
    actionFilter.value !== 'all' ||
    resultFilter.value !== 'all',
)
const filteredRecords = computed(() => {
  const now = Date.now()
  const range = TIME_RANGES.find((item) => item.value === timeRange.value)
  const cutoff = range && range.ms > 0 ? now - range.ms : 0
  return auditRecords.value.filter((record) => {
    if (cutoff > 0 && record.timestamp < cutoff) return false
    if (instanceFilter.value !== 'all' && record.instanceId !== instanceFilter.value) return false
    if (actionFilter.value !== 'all' && record.action !== actionFilter.value) return false
    if (resultFilter.value !== 'all' && record.result !== resultFilter.value) return false
    return true
  })
})

function actionLabel(action: AuditAction): string {
  return t(AUDIT_ACTION_LABEL_KEYS[action])
}

function environmentLabel(record: AuditRecord): string {
  return t(`audit.env.${record.environment}` as MessageKey)
}

function resultLabel(result: AuditResult): string {
  return result === 'success' ? t('audit.result.success') : t('audit.result.failed')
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

function clearFilters(): void {
  timeRange.value = 'all'
  instanceFilter.value = 'all'
  actionFilter.value = 'all'
  resultFilter.value = 'all'
}

function openDetail(record: AuditRecord): void {
  selectedRecord.value = record
}

async function refresh(): Promise<void> {
  await loadAuditRecords(true)
}

function requestClear(): void {
  if (auditRecords.value.length === 0 || clearing.value) return
  showClearConfirm.value = true
}

async function confirmClear(): Promise<void> {
  if (clearing.value) return
  clearing.value = true
  const ok = await clearAuditRecords()
  clearing.value = false
  showClearConfirm.value = false
  if (ok) showNotice(t('audit.clearSuccess'))
  else showNotice(t('audit.clearFailed', { message: auditStorageError.value || '—' }), 'warn')
}

async function copyRecord(record: AuditRecord): Promise<void> {
  const text = auditRecordText(record)
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text)
    } else {
      fallbackCopy(text)
    }
    showNotice(t('audit.copied'))
  } catch {
    try {
      fallbackCopy(text)
      showNotice(t('audit.copied'))
    } catch {
      showNotice(t('audit.copyFailed'), 'warn')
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

onMounted(() => {
  void loadAuditRecords()
})

onBeforeUnmount(() => {
  if (noticeTimer) clearTimeout(noticeTimer)
})
</script>

<template>
  <div class="view-stack view-wide audit-view">
    <PageHeader class="toolbar" :title="t('audit.title')" :description="t('audit.subtitle')">
      <template #actions>
        <button class="btn btn--small" type="button" :disabled="auditLoading" @click="refresh">
          <AppIcon name="refresh" :size="14" />
          {{ auditLoading ? t('common.refreshing') : t('audit.refresh') }}
        </button>
        <button
          class="btn btn--small btn--danger"
          type="button"
          :disabled="auditRecords.length === 0 || clearing"
          @click="requestClear"
        >
          <AppIcon name="trash" :size="14" />
          {{ clearing ? t('audit.clearing') : t('audit.cleanup') }}
        </button>
      </template>
    </PageHeader>

    <p class="notice notice--info">{{ t('audit.localNote') }}</p>
    <p v-if="notice" class="notice" :class="noticeKind === 'warn' ? 'notice--warn' : 'notice--success'">
      {{ notice }}
    </p>
    <p v-if="auditStorageError" class="notice notice--warn">
      {{ t('audit.storageError', { message: auditStorageError }) }}
      <button class="link-button notice__action" type="button" @click="refresh">
        {{ t('common.retry') }}
      </button>
    </p>

    <section class="panel audit-filter-panel">
      <div class="audit-filter-grid">
        <label class="field">
          <span>{{ t('audit.filter.time') }}</span>
          <AppSelect
            v-model="timeRange"
            :options="timeRangeOptions"
            :aria-label="t('audit.filter.time')"
          />
        </label>
        <label class="field">
          <span>{{ t('audit.filter.instance') }}</span>
          <AppSelect
            v-model="instanceFilter"
            :options="instanceSelectOptions"
            :aria-label="t('audit.filter.instance')"
          />
        </label>
        <label class="field">
          <span>{{ t('audit.filter.action') }}</span>
          <AppSelect
            v-model="actionFilter"
            :options="actionSelectOptions"
            :aria-label="t('audit.filter.action')"
          />
        </label>
        <label class="field">
          <span>{{ t('audit.filter.result') }}</span>
          <AppSelect
            v-model="resultFilter"
            :options="resultSelectOptions"
            :aria-label="t('audit.filter.result')"
          />
        </label>
        <button
          class="btn btn--small audit-filter-clear"
          type="button"
          :disabled="!hasActiveFilters"
          @click="clearFilters"
        >
          {{ t('audit.filter.clear') }}
        </button>
      </div>
    </section>

    <section class="panel table-panel audit-table-panel">
      <div class="table-toolbar audit-table-toolbar">
        <span class="muted">{{ t('audit.total', { count: auditRecords.length }) }}</span>
        <span v-if="hasActiveFilters" class="muted">{{ t('audit.filtered', { count: filteredRecords.length }) }}</span>
      </div>

      <StatePanel
        v-if="auditLoading && auditRecords.length === 0"
        kind="loading"
        :message="t('common.loading')"
      />
      <StatePanel
        v-else-if="filteredRecords.length === 0"
        kind="empty"
        :title="hasActiveFilters ? t('audit.emptyFiltered') : t('audit.empty')"
      >
        <button v-if="hasActiveFilters" class="btn btn--small" type="button" @click="clearFilters">
          {{ t('audit.filter.clear') }}
        </button>
      </StatePanel>
      <div v-else class="table-scroll audit-table-scroll">
        <table class="data-table audit-table">
          <thead>
            <tr>
              <th>{{ t('audit.field.time') }}</th>
              <th>{{ t('audit.field.instance') }}</th>
              <th>{{ t('audit.field.environment') }}</th>
              <th>{{ t('audit.field.action') }}</th>
              <th>{{ t('audit.field.target') }}</th>
              <th>{{ t('audit.field.result') }}</th>
              <th>{{ t('tasks.actions') }}</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="record in filteredRecords" :key="record.id">
              <td class="mono audit-time-cell">{{ formatDateTime(record.timestamp) }}</td>
              <td>
                <span class="audit-instance-name">{{ record.instanceName || '—' }}</span>
                <span v-if="record.instanceId" class="mono muted audit-instance-id">{{ record.instanceId }}</span>
              </td>
              <td>
                <span class="audit-env-tag" :class="`audit-env-tag--${record.environment}`">
                  {{ environmentLabel(record) }}
                </span>
              </td>
              <td>
                <span class="audit-action-label">{{ actionLabel(record.action) }}</span>
              </td>
              <td>
                <span class="audit-target-name" :title="record.targetName">{{ record.targetName || '—' }}</span>
                <span v-if="record.targetId" class="mono muted audit-target-id">#{{ record.targetId }}</span>
              </td>
              <td>
                <span :class="record.result === 'success' ? 'status status--success' : 'status status--failed'">
                  {{ resultLabel(record.result) }}
                </span>
              </td>
              <td>
                <div class="audit-row-actions">
                  <button class="btn btn--small" type="button" @click="openDetail(record)">
                    {{ t('audit.detail') }}
                  </button>
                  <button class="btn btn--small" type="button" @click="copyRecord(record)">
                    {{ t('audit.copy') }}
                  </button>
                </div>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
    </section>

    <AuditDetailDrawer
      :record="selectedRecord"
      @close="selectedRecord = null"
      @copy="copyRecord"
    />

    <ConfirmDialog
      :open="showClearConfirm"
      :title="t('audit.clearConfirmTitle')"
      :message="t('audit.clearConfirmMessage')"
      :confirm-text="t('audit.clearConfirm')"
      :cancel-text="t('common.close')"
      danger
      :busy="clearing"
      @confirm="confirmClear"
      @cancel="showClearConfirm = false"
    />
  </div>
</template>
