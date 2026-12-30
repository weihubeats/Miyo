<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { t, type MessageKey } from '../i18n'
import { jobApi } from '../services/api'
import { CRON_PRESETS, nextCronTimes, parseCron, type CronError } from '../services/cron'

const props = defineProps<{
  instanceId: string
  scheduleType: string
  modelValue: string
  disabled?: boolean
}>()

const emit = defineEmits<{
  (event: 'update:modelValue', value: string): void
  (event: 'validation-change', valid: boolean): void
}>()

const value = computed({
  get: () => props.modelValue,
  set: (next: string) => emit('update:modelValue', next),
})

const valid = ref(false)
const adminLoading = ref(false)
const adminChecked = ref(false)
const adminTimes = ref<string[]>([])
const adminError = ref('')
const localError = ref('')
const localUnsupported = ref(false)
const mismatch = ref(false)
let lastScheduleType = props.scheduleType

let timer: number | null = null
let controller: AbortController | null = null
let seq = 0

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

function errorText(err: unknown): string {
  if (err && typeof err === 'object') {
    const e = err as { code?: string; message?: string }
    if (e.code || e.message) return `${e.code ? `[${e.code}] ` : ''}${e.message ?? ''}`
  }
  return err instanceof Error ? err.message : String(err)
}

function isCancelled(err: unknown): boolean {
  return !!err && typeof err === 'object' && (err as { code?: string }).code === 'CANCELLED'
}

function formatLocalError(err: CronError): string {
  const key = ERROR_KEYS[err.code]
  const message = key ? t(key) : err.code
  if (!err.field) return message
  const fieldKey = `cron.field.${err.field}` as MessageKey
  return t('cron.errorAt', {
    field: t(fieldKey),
    message,
    token: err.token ?? '',
  })
}

function setValid(next: boolean): void {
  if (valid.value !== next) {
    valid.value = next
    emit('validation-change', next)
  }
}

function clearTimer(): void {
  if (timer !== null) {
    window.clearTimeout(timer)
    timer = null
  }
}

function compareTimes(admin: string[], local: string[]): boolean {
  if (admin.length === 0 || local.length === 0) return true
  const length = Math.min(admin.length, local.length)
  for (let i = 0; i < length; i += 1) {
    const a = Date.parse(admin[i].replace(' ', 'T'))
    const b = Date.parse(local[i].replace(' ', 'T'))
    if (!Number.isFinite(a) || !Number.isFinite(b) || Math.abs(a - b) > 3000) {
      return false
    }
  }
  return true
}

async function validateNow(): Promise<void> {
  const currentSeq = ++seq
  clearTimer()
  if (controller) {
    controller.abort()
    controller = null
  }
  adminError.value = ''
  localError.value = ''
  localUnsupported.value = false
  mismatch.value = false
  adminChecked.value = false
  if (lastScheduleType !== props.scheduleType) {
    lastScheduleType = props.scheduleType
    adminTimes.value = []
  }

  if (props.scheduleType === 'NONE') {
    adminLoading.value = false
    adminTimes.value = []
    valid.value = true
    emit('validation-change', true)
    return
  }

  const raw = value.value.trim()
  let localTimes: string[] = []

  if (props.scheduleType === 'CRON') {
    const parsed = parseCron(raw)
    if (!parsed.ok) {
      if (parsed.error.kind === 'unsupported') {
        localUnsupported.value = true
      } else {
        localError.value = formatLocalError(parsed.error)
      }
    } else {
      const next = nextCronTimes(raw, 5)
      if (next.ok) {
        localTimes = next.times
      } else {
        localError.value = formatLocalError(next.error)
      }
    }
  } else if (props.scheduleType === 'FIX_RATE') {
    if (!/^\d+$/.test(raw) || Number(raw) < 1) {
      localError.value = t('cron.fixRateInvalid')
    }
  }

  if (localError.value) {
    adminTimes.value = []
  }

  if (!raw) {
    adminLoading.value = false
    adminTimes.value = []
    if (!localError.value) localError.value = formatLocalError({ kind: 'invalid', code: 'empty' })
    setValid(false)
    return
  }

  adminLoading.value = true
  controller = new AbortController()
  try {
    const response = await jobApi.nextTriggerTime(
      props.instanceId,
      props.scheduleType,
      raw,
      controller.signal,
    )
    if (currentSeq !== seq) return
    adminChecked.value = true
    const times = response.times ?? []
    adminTimes.value = times
    adminTimes.value = times
    if (times.length === 0) {
      adminError.value = t('cron.adminNoTime')
      setValid(false)
    } else {
      adminError.value = ''
      if (props.scheduleType === 'CRON' && localTimes.length > 0) {
        mismatch.value = !compareTimes(times, localTimes)
      }
      setValid(true)
    }
  } catch (err) {
    if (currentSeq === seq && !isCancelled(err)) {
      adminTimes.value = []
      adminError.value = errorText(err)
      setValid(false)
    }
  } finally {
    if (currentSeq === seq) {
      adminLoading.value = false
      controller = null
    }
  }
}

function scheduleValidate(): void {
  clearTimer()
  adminLoading.value = true
  adminError.value = ''
  localError.value = ''
  timer = window.setTimeout(() => {
    timer = null
    void validateNow()
  }, 400)
}

function applyPreset(expr: string): void {
  value.value = expr
}

watch(
  () => [props.scheduleType, props.modelValue, props.instanceId] as const,
  () => scheduleValidate(),
  { immediate: true },
)

onBeforeUnmount(() => {
  seq += 1
  clearTimer()
  if (controller) controller.abort()
})
</script>

<template>
  <div class="schedule-editor">
    <template v-if="scheduleType === 'CRON'">
      <label class="field">
        <span>{{ t('cron.expression') }}</span>
        <input
          v-model="value"
          class="input mono"
          :class="{ 'input--invalid': !valid && (adminError || localError) }"
          :placeholder="t('cron.placeholder')"
          :disabled="disabled"
          spellcheck="false"
          autocomplete="off"
        />
      </label>
      <div class="cron-presets">
        <span class="muted">{{ t('cron.quick') }}</span>
        <button
          v-for="preset in CRON_PRESETS"
          :key="preset.expr"
          type="button"
          class="status-tab"
          :class="{ 'status-tab--active': modelValue.trim() === preset.expr }"
          :disabled="disabled"
          @click="applyPreset(preset.expr)"
        >
          {{ t(preset.key as MessageKey) }}
        </button>
      </div>
    </template>

    <label v-else-if="scheduleType === 'FIX_RATE'" class="field">
      <span>{{ t('cron.fixRate') }}</span>
      <input
        v-model="value"
        class="input mono"
        :class="{ 'input--invalid': !valid && (adminError || localError) }"
        :placeholder="t('cron.fixRatePlaceholder')"
        :disabled="disabled"
        inputmode="numeric"
        autocomplete="off"
      />
    </label>

    <div class="cron-status-line">
      <span class="muted" :class="{ 'cron-status--ok': valid && adminChecked, 'cron-status--bad': !valid && (adminError || localError) }">
        {{ adminLoading ? t('cron.checking') : valid ? t('cron.valid') : t('cron.invalid') }}
      </span>
    </div>

    <p v-if="adminError" class="notice notice--warn">{{ t('cron.adminError', { message: adminError }) }}</p>
    <p v-if="localError" class="notice notice--warn">{{ t('cron.localError', { message: localError }) }}</p>
    <p v-if="localUnsupported" class="muted">{{ t('cron.localUnsupported') }}</p>
    <p v-else-if="mismatch" class="notice notice--warn">{{ t('cron.crossCheckMismatch') }}</p>

    <div v-if="adminTimes.length > 0" class="cron-next" :class="{ 'cron-next--pending': adminLoading }">
      <span class="muted">{{ t('cron.nextTimes') }}</span>
      <ul class="cron-next__list">
        <li v-for="time in adminTimes" :key="time" class="mono">{{ time }}</li>
      </ul>
    </div>
  </div>
</template>
