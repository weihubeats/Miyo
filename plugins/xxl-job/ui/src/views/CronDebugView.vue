<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import AppSelect from '../components/AppSelect.vue'
import PageHeader from '../components/PageHeader.vue'
import StatePanel from '../components/StatePanel.vue'
import { t, type MessageKey } from '../i18n'
import { navigate } from '../router'
import { activeInstance, activeInstanceId } from '../stores/instances'
import { jobApi } from '../services/api'
import {
  CRON_PRESETS,
  isValidTimeZone,
  nextCronTimesInZone,
  type CronError,
  type CronNextOutcome,
} from '../services/cron'
import { cronFieldRows, type CronFieldRow } from '../services/cronDisplay'

const LOCAL_ZONE = Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC'
const expression = ref('0 0/5 * * * ?')
const timeZone = ref(LOCAL_ZONE)
const localOutcome = ref<CronNextOutcome | null>(null)
const adminTimes = ref<string[]>([])
const adminLoading = ref(false)
const adminChecked = ref(false)
const adminError = ref('')
const localCount = ref(10)
let adminTimer: number | null = null
let adminController: AbortController | null = null
let adminSeq = 0

const supportedZones = (() => {
  const intl = Intl as unknown as { supportedValuesOf?: (key: string) => string[] }
  try {
    const zones = intl.supportedValuesOf?.('timeZone') ?? []
    return zones.length ? zones : [LOCAL_ZONE, 'UTC', 'Asia/Shanghai', 'Asia/Tokyo', 'Europe/London', 'America/New_York']
  } catch {
    return [LOCAL_ZONE, 'UTC', 'Asia/Shanghai', 'Asia/Tokyo', 'Europe/London', 'America/New_York']
  }
})()

const zoneOptions = computed(() => {
  const set = new Set<string>([LOCAL_ZONE, ...supportedZones])
  return Array.from(set).sort((a, b) => a.localeCompare(b))
})
const timeZoneSelectOptions = computed(() =>
  zoneOptions.value.map((zone) => ({
    value: zone,
    label: `${zone}${zone === LOCAL_ZONE ? ` · ${t('cronDebug.localZone')}` : ''}`,
  })),
)
const countSelectOptions = [5, 10, 20].map((count) => ({ value: count, label: String(count) }))

const canUseAdmin = computed(() => !!activeInstance.value?.authenticated)
const localTimes = computed(() => (localOutcome.value?.ok ? localOutcome.value.times : []))
const localFirst = computed(() => localTimes.value[0] ?? '')
const adminFirst = computed(() => adminTimes.value[0] ?? '')
const localError = computed(() => {
  const outcome = localOutcome.value
  if (!outcome || outcome.ok) return ''
  return formatCronError(outcome.error)
})
const localUnsupported = computed(
  () =>
    localOutcome.value !== null &&
    !localOutcome.value.ok &&
    localOutcome.value.error.kind === 'unsupported',
)
const localValid = computed(() => localOutcome.value?.ok === true)
const adminValid = computed(() => adminChecked.value && adminError.value === '' && adminTimes.value.length > 0)
const expressionState = computed<'valid' | 'invalid' | 'unsupported' | 'pending'>(() => {
  if (!localOutcome.value) return 'pending'
  if (localOutcome.value.ok) return 'valid'
  if (localOutcome.value.error.kind === 'unsupported') return 'unsupported'
  return 'invalid'
})
const crossCheckDisabled = computed(
  () => !adminValid.value || !localValid.value || !localFirst.value || !adminFirst.value,
)
const crossCheckMatches = computed(() => {
  if (crossCheckDisabled.value) return false
  return adminTimes.value.every((time, index) => localTimes.value[index] === time)
})
const crossCheckWarning = computed(() => {
  if (crossCheckDisabled.value) return ''
  if (crossCheckMatches.value) return ''
  return timeZone.value === LOCAL_ZONE
    ? t('cronDebug.mismatchAdmin')
    : t('cronDebug.mismatchZone')
})
const comparisonState = computed<'match' | 'mismatch' | 'pending'>(() => {
  if (crossCheckDisabled.value) return 'pending'
  return crossCheckMatches.value ? 'match' : 'mismatch'
})
const fieldRows = computed(() => cronFieldRows(expression.value))
const errorField = computed(() => {
  const outcome = localOutcome.value
  if (!outcome || outcome.ok) return null
  return outcome.error.field ?? null
})
const adminStateLabel = computed(() => {
  if (adminLoading.value) return t('cron.checking')
  if (adminValid.value) return t('cronDebug.adminChecked')
  if (adminError.value) return t('cronDebug.adminFailed')
  return t('cronDebug.adminStateIdle')
})

const ERROR_KEYS: Record<string, MessageKey> = {
  empty: 'cron.error.empty',
  field_count: 'cron.error.field_count',
  question_mark: 'cron.error.question_mark',
  invalid_token: 'cron.error.invalid_token',
  out_of_range: 'cron.error.out_of_range',
  day_relation: 'cron.error.day_relation',
  no_future: 'cron.error.no_future',
  unsupported_syntax: 'cron.error.unsupported_syntax',
}

function formatCronError(error: CronError): string {
  if (error.code === 'invalid_token' && !error.field && error.token) {
    return t('cronDebug.invalidTimeZone')
  }
  const key = ERROR_KEYS[error.code]
  const message = key ? t(key) : error.code
  if (!error.field) return message
  const fieldKey = `cron.field.${error.field}` as MessageKey
  return t('cron.errorAt', {
    field: t(fieldKey),
    message,
    token: error.token ?? '',
  })
}

function fieldLabel(row: CronFieldRow): string {
  return t(`cron.field.${row.field}` as MessageKey)
}

function fieldValueText(row: CronFieldRow): string {
  if (row.isAll) return t('cronDebug.fieldAll')
  if (row.values === null) return t('cronDebug.fieldUnavailable')
  return row.summary || '—'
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

function computeLocal(): void {
  const raw = expression.value.trim()
  if (!raw) {
    localOutcome.value = { ok: false, error: { kind: 'invalid', code: 'empty' } }
    return
  }
  if (!isValidTimeZone(timeZone.value)) {
    localOutcome.value = {
      ok: false,
      error: { kind: 'invalid', code: 'invalid_token', token: timeZone.value },
    }
    return
  }
  localOutcome.value = nextCronTimesInZone(raw, localCount.value, timeZone.value)
}

function cancelAdmin(): void {
  if (adminTimer !== null) {
    window.clearTimeout(adminTimer)
    adminTimer = null
  }
  if (adminController) {
    adminController.abort()
    adminController = null
  }
}

async function checkAdmin(): Promise<void> {
  const currentSeq = ++adminSeq
  adminError.value = ''
  adminChecked.value = false
  adminTimes.value = []
  const raw = expression.value.trim()
  const instanceId = activeInstanceId.value
  if (!canUseAdmin.value || !instanceId) {
    adminLoading.value = false
    return
  }
  if (!raw) {
    adminLoading.value = false
    return
  }
  adminLoading.value = true
  const controller = new AbortController()
  adminController = controller
  try {
    const response = await jobApi.nextTriggerTime(instanceId, 'CRON', raw, controller.signal)
    if (currentSeq !== adminSeq) return
    adminChecked.value = true
    adminTimes.value = response.times ?? []
    if (adminTimes.value.length === 0) adminError.value = t('cron.adminNoTime')
  } catch (err) {
    if (currentSeq === adminSeq && !isCancelled(err)) {
      adminChecked.value = true
      adminError.value = errorMessage(err)
    }
  } finally {
    if (currentSeq === adminSeq) {
      adminLoading.value = false
      adminController = null
    }
  }
}

function scheduleAdmin(): void {
  cancelAdmin()
  adminError.value = ''
  adminChecked.value = false
  adminTimes.value = []
  if (!canUseAdmin.value) return
  adminTimer = window.setTimeout(() => {
    adminTimer = null
    void checkAdmin()
  }, 400)
}

function applyPreset(value: string): void {
  expression.value = value
}

watch(
  [expression, timeZone, localCount],
  () => {
    computeLocal()
    scheduleAdmin()
  },
  { immediate: true },
)

watch(
  () => [activeInstanceId.value, activeInstance.value?.authenticated] as const,
  () => scheduleAdmin(),
)

onBeforeUnmount(() => {
  adminSeq += 1
  cancelAdmin()
})
</script>

<template>
  <div class="view-stack view-wide">
    <PageHeader class="toolbar" :title="t('cronDebug.title')" :description="t('cronDebug.subtitle')">
      <template #actions>
        <button class="btn btn--small" :disabled="!canUseAdmin || adminLoading" @click="scheduleAdmin">
          {{ adminLoading ? t('common.refreshing') : t('cronDebug.recheck') }}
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
        kind="empty"
        :title="t('dashboard.loginRequiredTitle')"
        :message="t('cronDebug.loginRequiredMessage')"
      />
      <div class="actions">
        <button class="btn btn--primary" @click="navigate('instances')">
          {{ t('dashboard.goInstances') }}
        </button>
      </div>
    </section>

    <template v-else>
      <div class="cron-workbench">
        <section class="panel cron-debug-form cron-config-panel">
          <header class="cron-panel-head">
            <div>
              <h3>{{ t('cronDebug.configPanel') }}</h3>
              <p class="muted">{{ t('cronDebug.formatHint') }}</p>
            </div>
          </header>
          <div class="cron-debug-form__main">
            <label class="field">
              <span>{{ t('cron.expression') }}</span>
              <input
                v-model="expression"
                class="input mono cron-debug-expression"
                :class="{
                  'input--invalid': expressionState === 'invalid',
                }"
                :placeholder="t('cron.placeholder')"
                spellcheck="false"
                autocomplete="off"
              />
            </label>
            <div class="cron-presets">
              <span class="muted">{{ t('cron.quick') }}</span>
              <button
                v-for="preset in CRON_PRESETS"
                :key="preset.key"
                type="button"
                class="cron-preset"
                :class="{ 'cron-preset--active': expression.trim() === preset.expr }"
                @click="applyPreset(preset.expr)"
              >
                {{ t(preset.key as MessageKey) }}
              </button>
            </div>
          </div>
          <div class="cron-config-grid cron-debug-form__side">
            <label class="field">
              <span>{{ t('cronDebug.timeZone') }}</span>
              <AppSelect
                v-model="timeZone"
                :options="timeZoneSelectOptions"
                :aria-label="t('cronDebug.timeZone')"
              />
              <span class="muted">{{ t('cronDebug.timeZoneHint') }}</span>
            </label>
            <label class="field">
              <span>{{ t('cronDebug.count') }}</span>
              <AppSelect
                v-model="localCount"
                :options="countSelectOptions"
                :aria-label="t('cronDebug.count')"
              />
              <span class="muted">{{ t('cronDebug.countHint') }}</span>
            </label>
          </div>
        </section>

        <section class="cron-result-panel">
          <section class="panel cron-validation-card">
            <header class="cron-validation-card__head">
              <div>
                <h3>{{ t('cronDebug.validation') }}</h3>
                <p class="muted">{{ t('cronDebug.resultPanel') }}</p>
              </div>
              <div class="cron-status-row">
                <span
                  class="status"
                  :class="{
                    'status--success': expressionState === 'valid',
                    'status--failed': expressionState === 'invalid',
                    'status--running': expressionState === 'unsupported',
                  }"
                >
                  {{ expressionState === 'valid'
                    ? t('cron.valid')
                    : expressionState === 'unsupported'
                      ? t('cron.error.unsupported_syntax')
                      : t('cron.invalid') }}
                </span>
                <span v-if="adminLoading" class="status status--running">{{ t('cron.checking') }}</span>
                <span v-else-if="adminValid" class="status status--success">{{ t('cronDebug.adminChecked') }}</span>
                <span v-else-if="adminError" class="status status--failed">{{ t('cronDebug.adminFailed') }}</span>
                <span v-else class="status status--muted">{{ adminStateLabel }}</span>
              </div>
            </header>
            <p v-if="localError" class="notice notice--warn">{{ t('cron.localError', { message: localError }) }}</p>
            <p v-if="localUnsupported" class="notice notice--info">{{ t('cron.localUnsupported') }}</p>
            <p v-if="adminError" class="notice notice--warn">
              {{ t('cron.adminError', { message: adminError }) }}
            </p>
            <div
              class="cron-diff-card"
              :class="{
                'cron-diff-card--match': comparisonState === 'match',
                'cron-diff-card--mismatch': comparisonState === 'mismatch',
              }"
            >
              <span class="cron-diff-card__label">{{ t('cronDebug.diffLabel') }}</span>
              <span>
                {{ comparisonState === 'pending'
                  ? t('cronDebug.diffPending')
                  : comparisonState === 'mismatch'
                    ? crossCheckWarning
                    : t('cronDebug.timesMatch') }}
              </span>
            </div>
          </section>

          <section class="panel cron-fields-card">
            <header class="cron-section-head">
              <div>
                <h3>{{ t('cronDebug.fieldAnalysis') }}</h3>
                <p class="muted">{{ t('cronDebug.fieldCount', { count: fieldRows.length }) }}</p>
              </div>
            </header>
            <p v-if="fieldRows.length === 0" class="muted cron-fields-empty">{{ t('cronDebug.fieldEmpty') }}</p>
            <div v-else class="cron-fields-grid">
              <div
                v-for="row in fieldRows"
                :key="row.field"
                class="cron-field-row"
                :class="{ 'cron-field-row--error': errorField === row.field || row.error !== null }"
              >
                <div class="cron-field-row__top">
                  <span class="cron-field-row__label">{{ fieldLabel(row) }}</span>
                  <span class="mono cron-field-row__raw">{{ row.raw || '—' }}</span>
                  <span v-if="errorField === row.field || row.error !== null" class="status status--failed">
                    {{ t('cronDebug.fieldError') }}
                  </span>
                </div>
                <div class="cron-field-row__result">
                  <span class="muted">{{ t('cronDebug.fieldValue') }}</span>
                  <span
                    class="mono cron-field-row__value"
                    :class="{ 'cron-field-row__value--muted': row.values === null }"
                  >
                    {{ fieldValueText(row) }}
                  </span>
                </div>
              </div>
            </div>
          </section>

          <div class="cron-result-grid">
            <section class="panel cron-result-card">
              <header class="cron-result-card__head">
                <div>
                  <h3>{{ t('cronDebug.adminResult') }}</h3>
                  <p class="muted">{{ t('cronDebug.adminZoneUnknown') }}</p>
                </div>
                <span class="badge" :class="adminValid ? 'badge--running' : 'badge--idle'">
                  {{ activeInstance.name }}
                </span>
              </header>
              <div v-if="adminLoading" class="cron-result-empty">
                <StatePanel kind="loading" :title="t('cron.checking')" />
              </div>
              <div v-else-if="adminError" class="cron-result-empty">
                <StatePanel kind="error" :title="t('cron.invalid')" :message="adminError" />
              </div>
              <div v-else-if="adminTimes.length === 0" class="cron-result-empty">
                <StatePanel kind="empty" :title="t('cron.adminNoTime')" />
              </div>
              <template v-else>
                <div class="cron-next-highlight">
                  <span class="muted">{{ t('cronDebug.nextSingle') }}</span>
                  <strong class="mono">{{ adminFirst }}</strong>
                </div>
                <ol class="cron-times">
                  <li v-for="(time, index) in adminTimes" :key="`${time}-${index}`">
                    <span class="muted">#{{ index + 1 }}</span>
                    <span class="mono">{{ time }}</span>
                  </li>
                </ol>
              </template>
            </section>

            <section class="panel cron-result-card">
              <header class="cron-result-card__head">
                <div>
                  <h3>{{ t('cronDebug.localResult') }}</h3>
                  <p class="muted">{{ t('cronDebug.localZoneLabel', { zone: timeZone }) }}</p>
                </div>
                <span class="badge badge--idle">{{ t('cronDebug.localBadge') }}</span>
              </header>
              <div v-if="localError" class="cron-result-empty">
                <StatePanel kind="error" :title="t('cronDebug.localErrorTitle')" :message="localError" />
              </div>
              <div v-else-if="localUnsupported" class="cron-result-empty">
                <StatePanel kind="empty" :title="t('cron.error.unsupported_syntax')" :message="t('cron.localUnsupported')" />
              </div>
              <template v-else-if="localValid">
                <div class="cron-next-highlight">
                  <span class="muted">{{ t('cronDebug.nextSingle') }}</span>
                  <strong class="mono">{{ localFirst }}</strong>
                </div>
                <ol class="cron-times">
                  <li v-for="(time, index) in localTimes" :key="`${time}-${index}`">
                    <span class="muted">#{{ index + 1 }}</span>
                    <span class="mono">{{ time }}</span>
                  </li>
                </ol>
              </template>
            </section>
          </div>

          <p class="notice notice--info">{{ t('cronDebug.authorityNote') }}</p>
        </section>
      </div>
    </template>
  </div>
</template>
