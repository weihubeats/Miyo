<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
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
    <header class="panel toolbar">
      <div>
        <h2>{{ t('cronDebug.title') }}</h2>
        <p class="muted">{{ t('cronDebug.subtitle') }}</p>
      </div>
      <div class="toolbar__actions">
        <button class="btn btn--small" :disabled="!canUseAdmin || adminLoading" @click="scheduleAdmin">
          {{ adminLoading ? t('common.refreshing') : t('cronDebug.recheck') }}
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
      <section class="panel cron-debug-form">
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
              @click="applyPreset(preset.expr)"
            >
              {{ t(preset.key as MessageKey) }}
            </button>
          </div>
          <p class="muted">{{ t('cronDebug.formatHint') }}</p>
        </div>
        <div class="cron-debug-form__side">
          <label class="field">
            <span>{{ t('cronDebug.timeZone') }}</span>
            <select v-model="timeZone" class="select">
              <option v-for="zone in zoneOptions" :key="zone" :value="zone">
                {{ zone }}{{ zone === LOCAL_ZONE ? ` · ${t('cronDebug.localZone')}` : '' }}
              </option>
            </select>
          </label>
          <label class="field">
            <span>{{ t('cronDebug.count') }}</span>
            <select v-model.number="localCount" class="select">
              <option :value="5">5</option>
              <option :value="10">10</option>
              <option :value="20">20</option>
            </select>
          </label>
        </div>
      </section>

      <section class="cron-status-row">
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
        <span v-if="adminLoading" class="muted">{{ t('cron.checking') }}</span>
        <span v-else-if="adminValid" class="status status--success">{{ t('cronDebug.adminChecked') }}</span>
        <span v-else-if="adminError" class="status status--failed">{{ t('cronDebug.adminFailed') }}</span>
      </section>

      <p v-if="localError" class="notice notice--warn">{{ t('cron.localError', { message: localError }) }}</p>
      <p v-if="localUnsupported" class="notice notice--info">{{ t('cron.localUnsupported') }}</p>
      <p v-if="adminError" class="notice notice--warn">
        {{ t('cron.adminError', { message: adminError }) }}
      </p>
      <p v-if="crossCheckWarning" class="notice notice--warn">{{ crossCheckWarning }}</p>
      <p v-else-if="!crossCheckDisabled" class="notice notice--success">{{ t('cronDebug.timesMatch') }}</p>

      <div class="cron-result-grid">
        <section class="panel cron-result-card">
          <header class="cron-result-card__head">
            <div>
              <h3>{{ t('cron.nextTimes') }}</h3>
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
              <h3>{{ t('cronDebug.localTimes') }}</h3>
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
    </template>
  </div>
</template>
