<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, reactive, ref, watch } from 'vue'
import AppIcon from './AppIcon.vue'
import AppSelect from './AppSelect.vue'
import ConfirmDialog from './ConfirmDialog.vue'
import ScheduleEditor from './ScheduleEditor.vue'
import { t, type MessageKey } from '../i18n'
import { glueApi, jobApi } from '../services/api'
import { jobName } from '../services/display'
import { activeInstance } from '../stores/instances'
import { recordAudit } from '../stores/audit'
import type { ExecutorRecord, JobRecord } from '../types'

const bodyRef = ref<HTMLElement | null>(null)
const drawerRef = ref<HTMLElement | null>(null)

let scrollGuardUntil = 0
let scrollGuardTimer: number | null = null

function resetBodyScroll(): void {
  if (bodyRef.value) bodyRef.value.scrollTop = 0
  if (drawerRef.value) drawerRef.value.scrollTop = 0
}

function onBodyScroll(): void {
  if (Date.now() < scrollGuardUntil) resetBodyScroll()
}

function guardBodyScroll(): void {
  scrollGuardUntil = Date.now() + 500
  resetBodyScroll()
  if (scrollGuardTimer !== null) window.clearTimeout(scrollGuardTimer)
  scrollGuardTimer = window.setTimeout(() => {
    scrollGuardUntil = 0
    scrollGuardTimer = null
    resetBodyScroll()
  }, 320)
}

const props = defineProps<{
  open: boolean
  instanceId: string
  job: JobRecord | null
  executors: ExecutorRecord[]
}>()

const emit = defineEmits<{
  (event: 'close'): void
  (event: 'saved', payload: { created: boolean; name: string }): void
  (event: 'open-dependencies'): void
  (event: 'open-diagnosis'): void
}>()

interface JobForm {
  id: number | null
  jobGroup: number
  name: string
  author: string
  alarmEmail: string
  scheduleType: string
  scheduleConf: string
  misfireStrategy: string
  executorRouteStrategy: string
  executorHandler: string
  executorParam: string
  executorBlockStrategy: string
  executorTimeout: number
  executorFailRetryCount: number
  glueType: string
  glueSource: string
  glueRemark: string
  childJobId: string
}

const isProduction = computed(() => activeInstance.value?.is_production === true)

const form = reactive<JobForm>({
  id: null,
  jobGroup: 0,
  name: '',
  author: '',
  alarmEmail: '',
  scheduleType: 'CRON',
  scheduleConf: '0 0 2 * * ?',
  misfireStrategy: 'DO_NOTHING',
  executorRouteStrategy: 'FIRST',
  executorHandler: '',
  executorParam: '',
  executorBlockStrategy: 'SERIAL_EXECUTION',
  executorTimeout: 0,
  executorFailRetryCount: 0,
  glueType: 'BEAN',
  glueSource: '',
  glueRemark: '',
  childJobId: '',
})

const snapshot = ref('')
const error = ref('')
const saving = ref(false)
const showDiscard = ref(false)
const scheduleValid = ref(true)

const isEdit = computed(() => form.id !== null)
const isDirty = computed(() => snapshot.value !== '' && JSON.stringify(form) !== snapshot.value)

const scheduleTypeOptions: Array<{ value: string; key: MessageKey }> = [
  { value: 'NONE', key: 'options.schedule.NONE' },
  { value: 'CRON', key: 'options.schedule.CRON' },
  { value: 'FIX_RATE', key: 'options.schedule.FIX_RATE' },
]
const misfireStrategyOptions: Array<{ value: string; key: MessageKey }> = [
  { value: 'DO_NOTHING', key: 'options.misfire.DO_NOTHING' },
  { value: 'FIRE_ONCE_NOW', key: 'options.misfire.FIRE_ONCE_NOW' },
]
const routeStrategyOptions: Array<{ value: string; key: MessageKey }> = [
  'FIRST',
  'LAST',
  'ROUND',
  'RANDOM',
  'CONSISTENT_HASH',
  'LEAST_FREQUENTLY_USED',
  'LEAST_RECENTLY_USED',
  'FAILOVER',
  'BUSYOVER',
  'SHARDING_BROADCAST',
].map((value) => ({ value, key: `options.route.${value}` as MessageKey }))
const blockStrategyOptions: Array<{ value: string; key: MessageKey }> = [
  'SERIAL_EXECUTION',
  'DISCARD_LATER',
  'COVER_EARLY',
].map((value) => ({ value, key: `options.block.${value}` as MessageKey }))
const glueTypeOptions: Array<{ value: string; key: MessageKey }> = [
  'BEAN',
  'GLUE_GROOVY',
  'GLUE_SHELL',
  'GLUE_PYTHON',
  'GLUE_PHP',
  'GLUE_NODEJS',
  'GLUE_POWERSHELL',
].map((value) => ({ value, key: `options.glue.${value}` as MessageKey }))

const scheduleTypeSelectOptions = computed(() =>
  scheduleTypeOptions.map((option) => ({ value: option.value, label: t(option.key) })),
)
const misfireStrategySelectOptions = computed(() =>
  misfireStrategyOptions.map((option) => ({ value: option.value, label: t(option.key) })),
)
const glueTypeSelectOptions = computed(() =>
  glueTypeOptions.map((option) => ({ value: option.value, label: t(option.key) })),
)
const routeStrategySelectOptions = computed(() =>
  routeStrategyOptions.map((option) => ({ value: option.value, label: t(option.key) })),
)
const blockStrategySelectOptions = computed(() =>
  blockStrategyOptions.map((option) => ({ value: option.value, label: t(option.key) })),
)
const executorSelectOptions = computed(() => [
  { value: 0, label: t('tasks.executorPlaceholder') },
  ...props.executors.map((executor) => ({
    value: executor.id,
    label: `${executor.title || executor.appname} (#${executor.id})`,
  })),
])

function resetForm(): void {
  const job = props.job
  form.id = job?.id ?? null
  form.jobGroup = Number(job?.jobGroup ?? props.executors[0]?.id ?? 0)
  form.name = jobName(job) || ''
  form.author = job?.author ?? activeInstance.value?.username ?? ''
  form.alarmEmail = job?.alarmEmail ?? ''
  form.scheduleType = job?.scheduleType || 'CRON'
  form.scheduleConf = job?.scheduleConf ?? ''
  if (form.scheduleType === 'CRON' && !form.scheduleConf) form.scheduleConf = '0 0 2 * * ?'
  if (form.scheduleType === 'FIX_RATE' && !form.scheduleConf) form.scheduleConf = '60'
  form.misfireStrategy = job?.misfireStrategy || 'DO_NOTHING'
  form.executorRouteStrategy = job?.executorRouteStrategy || 'FIRST'
  form.executorHandler = job?.executorHandler ?? ''
  form.executorParam = job?.executorParam ?? ''
  form.executorBlockStrategy = job?.executorBlockStrategy || 'SERIAL_EXECUTION'
  form.executorTimeout = Number(job?.executorTimeout ?? 0)
  form.executorFailRetryCount = Number(job?.executorFailRetryCount ?? 0)
  form.glueType = job?.glueType || 'BEAN'
  form.glueSource = job?.glueSource ?? ''
  form.glueRemark = job?.glueRemark ?? ''
  form.childJobId = job?.childJobId ?? ''
  scheduleValid.value = form.scheduleType === 'NONE'
  error.value = ''
  showDiscard.value = false
  snapshot.value = JSON.stringify(form)
}

function onScheduleTypeChange(): void {
  if (form.scheduleType === 'NONE') {
    form.scheduleConf = ''
    scheduleValid.value = true
  } else if (form.scheduleType === 'CRON') {
    if (!form.scheduleConf) form.scheduleConf = '0 0 2 * * ?'
    scheduleValid.value = false
  } else if (form.scheduleType === 'FIX_RATE') {
    if (!form.scheduleConf) form.scheduleConf = '60'
    scheduleValid.value = false
  }
}

function onGlueTypeChange(): void {
  if (form.glueType !== 'BEAN') form.executorHandler = ''
}

function requestClose(): void {
  if (saving.value) return
  if (isDirty.value) {
    showDiscard.value = true
    return
  }
  emit('close')
}

function discardAndClose(): void {
  showDiscard.value = false
  emit('close')
}

function validate(): string | null {
  if (!form.jobGroup || form.jobGroup < 1) return t('jobEditor.requiredExecutor')
  if (!form.name.trim()) return t('jobEditor.requiredName')
  if (!form.author.trim()) return t('jobEditor.requiredAuthor')
  if (form.glueType === 'BEAN' && !form.executorHandler.trim()) {
    return t('jobEditor.requiredHandler')
  }
  if (form.scheduleType !== 'NONE') {
    if (!form.scheduleConf.trim()) return t('jobEditor.requiredSchedule')
    if (!scheduleValid.value) return t('jobEditor.requiredSchedule')
  }
  if (!Number.isInteger(form.executorTimeout) || form.executorTimeout < 0) {
    return t('jobEditor.invalidTimeout')
  }
  if (!Number.isInteger(form.executorFailRetryCount) || form.executorFailRetryCount < 0) {
    return t('jobEditor.invalidRetry')
  }
  return null
}

async function save(): Promise<void> {
  if (saving.value) return
  error.value = validate() ?? ''
  if (error.value) return
  saving.value = true
  const action = form.id !== null ? 'task.update' : 'task.create'
  const instance = activeInstance.value
  try {
    const payload: Record<string, unknown> = {
      jobGroup: Number(form.jobGroup),
      name: form.name.trim(),
      author: form.author.trim(),
      alarmEmail: form.alarmEmail.trim(),
      scheduleType: form.scheduleType,
      scheduleConf: form.scheduleType === 'NONE' ? '' : form.scheduleConf.trim(),
      misfireStrategy: form.misfireStrategy,
      executorRouteStrategy: form.executorRouteStrategy,
      executorHandler: form.glueType === 'BEAN' ? form.executorHandler.trim() : '',
      executorParam: form.executorParam,
      executorBlockStrategy: form.executorBlockStrategy,
      executorTimeout: Number(form.executorTimeout) || 0,
      executorFailRetryCount: Number(form.executorFailRetryCount) || 0,
      glueType: form.glueType,
      glueSource: form.glueSource,
      glueRemark: form.glueRemark,
      childJobId: form.childJobId.trim(),
    }
    if (form.id !== null) {
      payload.id = form.id
      await jobApi.update(props.instanceId, payload)
      if (form.glueType !== 'BEAN') {
        await glueApi.save(props.instanceId, form.id, form.glueSource, form.glueRemark)
      }
    } else {
      await jobApi.create(props.instanceId, payload)
    }
    void recordAudit({
      instance,
      action,
      targetId: form.id ?? '',
      targetName: form.name.trim(),
      result: 'success',
    })
    emit('saved', { created: form.id === null, name: form.name.trim() })
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err)
    const code = err && typeof err === 'object' ? (err as { code?: string }).code : ''
    void recordAudit({
      instance,
      action,
      targetId: form.id ?? '',
      targetName: form.name.trim(),
      result: 'failed',
      errorMessage: code ? `[${code}] ${message}` : message,
    })
    error.value = t('jobEditor.saveFailed', {
      message: code ? `[${code}] ${message}` : message,
    })
  } finally {
    saving.value = false
  }
}

watch(
  () => [props.open, props.instanceId, props.job?.id ?? null] as const,
  ([open]) => {
    if (open) {
      resetForm()
      guardBodyScroll()
      void nextTick(() => {
        resetBodyScroll()
        requestAnimationFrame(() => {
          resetBodyScroll()
          window.setTimeout(resetBodyScroll, 220)
        })
      })
    }
  },
  { immediate: true },
)

onBeforeUnmount(() => {
  if (scrollGuardTimer !== null) window.clearTimeout(scrollGuardTimer)
})

</script>

<template>
  <div v-if="open" class="drawer-overlay" @click.self="requestClose">
    <aside ref="drawerRef" class="detail-drawer detail-drawer--wide job-editor-drawer" role="dialog" @animationend="resetBodyScroll" aria-modal="true" :aria-label="isEdit ? t('jobEditor.editTitle') : t('jobEditor.newTitle')">
      <header class="detail-drawer__head job-editor__head">
        <div>
          <h2>{{ isEdit ? t('jobEditor.editTitle') : t('jobEditor.newTitle') }}</h2>
          <p class="muted">{{ t('jobEditor.subtitle') }}</p>
        </div>
        <div class="job-editor__head-actions">
          <span v-if="isDirty" class="badge badge--starting">{{ t('jobEditor.dirty') }}</span>
          <button
            v-if="isEdit && job"
            class="btn btn--small"
            type="button"
            :disabled="saving"
            @click="emit('open-dependencies')"
          >
            <AppIcon name="link" :size="14" />
            {{ t('tasks.dependencies.entry') }}
          </button>
          <button
            v-if="isEdit"
            class="btn btn--small"
            type="button"
            :disabled="saving"
            @click="emit('open-diagnosis')"
          >
            <AppIcon name="shield" :size="14" />
            {{ t('tasks.diagnose') }}
          </button>
          <button class="btn btn--small" :disabled="saving" @click="requestClose">
            {{ t('common.close') }}
          </button>
        </div>
      </header>

      <div ref="bodyRef" class="detail-drawer__body job-editor__body" @scroll="onBodyScroll">
        <p v-if="isProduction" class="notice notice--danger" role="alert">{{ t('prod.banner') }}</p>

        <section class="form-section job-form-section">
          <h3>{{ t('jobEditor.group.basic') }}</h3>
          <div class="form-grid">
            <label class="field field--wide">
              <span>{{ t('jobEditor.name') }}</span>
              <input
                v-model="form.name"
                class="input"
                maxlength="255"
                :placeholder="t('jobEditor.namePlaceholder')"
                autocomplete="off"
              />
            </label>
            <label class="field">
              <span>{{ t('jobEditor.author') }}</span>
              <input v-model="form.author" class="input" maxlength="64" autocomplete="off" />
            </label>
            <label class="field">
              <span>{{ t('jobEditor.childJobId') }}</span>
              <input
                v-model="form.childJobId"
                class="input mono"
                :placeholder="t('jobEditor.childJobIdHint')"
                autocomplete="off"
              />
            </label>
          </div>
        </section>

        <section class="form-section job-form-section">
          <h3>{{ t('jobEditor.group.schedule') }}</h3>
          <div class="form-grid">
            <label class="field">
              <span>{{ t('jobEditor.scheduleType') }}</span>
              <AppSelect
                v-model="form.scheduleType"
                :options="scheduleTypeSelectOptions"
                :aria-label="t('jobEditor.scheduleType')"
                @change="onScheduleTypeChange"
              />
            </label>
            <label class="field">
              <span>{{ t('jobEditor.misfireStrategy') }}</span>
              <AppSelect
                v-model="form.misfireStrategy"
                :options="misfireStrategySelectOptions"
                :aria-label="t('jobEditor.misfireStrategy')"
              />
            </label>
          </div>
          <ScheduleEditor
            v-if="form.scheduleType !== 'NONE'"
            :instance-id="instanceId"
            :schedule-type="form.scheduleType"
            :model-value="form.scheduleConf"
            @update:model-value="form.scheduleConf = $event"
            @validation-change="scheduleValid = $event"
          />
        </section>

        <section class="form-section job-form-section">
          <h3>{{ t('jobEditor.group.executor') }}</h3>
          <div class="form-grid">
            <label class="field">
              <span>{{ t('jobEditor.executor') }}</span>
              <AppSelect
                v-model="form.jobGroup"
                :options="executorSelectOptions"
                :aria-label="t('jobEditor.executor')"
              />
            </label>
            <label class="field">
              <span>{{ t('jobEditor.glueType') }}</span>
              <AppSelect
                v-model="form.glueType"
                :options="glueTypeSelectOptions"
                :disabled="isEdit"
                :aria-label="t('jobEditor.glueType')"
                @change="onGlueTypeChange"
              />
            </label>
            <label class="field">
              <span>{{ t('jobEditor.routeStrategy') }}</span>
              <AppSelect
                v-model="form.executorRouteStrategy"
                :options="routeStrategySelectOptions"
                :aria-label="t('jobEditor.routeStrategy')"
              />
            </label>
            <label class="field">
              <span>{{ t('jobEditor.blockStrategy') }}</span>
              <AppSelect
                v-model="form.executorBlockStrategy"
                :options="blockStrategySelectOptions"
                :aria-label="t('jobEditor.blockStrategy')"
              />
            </label>
            <label v-if="form.glueType === 'BEAN'" class="field field--wide">
              <span>{{ t('jobEditor.handler') }}</span>
              <input
                v-model="form.executorHandler"
                class="input mono"
                :placeholder="t('jobEditor.handlerPlaceholder')"
                autocomplete="off"
              />
            </label>
          </div>
          <p v-if="isEdit" class="field__hint job-editor__hint">{{ t('jobEditor.glueTypeImmutable') }}</p>
          <p v-if="form.glueType !== 'BEAN'" class="field__hint job-editor__hint">{{ t('jobEditor.glueModeHint') }}</p>
          <label class="field field--wide job-editor__spacer">
            <span>{{ t('jobEditor.executorParam') }}</span>
            <textarea
              v-model="form.executorParam"
              class="textarea"
              rows="3"
              :placeholder="t('jobEditor.executorParamPlaceholder')"
              spellcheck="false"
            />
          </label>
          <template v-if="form.glueType !== 'BEAN'">
            <label class="field field--wide job-editor__spacer">
              <span>{{ t('jobEditor.glueSource') }}</span>
              <textarea
                v-model="form.glueSource"
                class="textarea mono"
                rows="10"
                :placeholder="t('jobEditor.glueSourcePlaceholder')"
                spellcheck="false"
              />
            </label>
            <label class="field field--wide job-editor__spacer">
              <span>{{ t('jobEditor.glueRemark') }}</span>
              <input
                v-model="form.glueRemark"
                class="input"
                :placeholder="t('jobEditor.glueRemarkPlaceholder')"
              />
            </label>
          </template>
        </section>

        <section class="form-section job-form-section">
          <h3>{{ t('jobEditor.group.failure') }}</h3>
          <div class="form-grid">
            <label class="field">
              <span>{{ t('jobEditor.timeout') }}</span>
              <input
                v-model.number="form.executorTimeout"
                class="input"
                type="number"
                min="0"
                step="1"
                :title="t('jobEditor.timeoutHint')"
              />
            </label>
            <label class="field">
              <span>{{ t('jobEditor.retryCount') }}</span>
              <input
                v-model.number="form.executorFailRetryCount"
                class="input"
                type="number"
                min="0"
                step="1"
              />
            </label>
          </div>
          <p class="field__hint job-editor__hint">{{ t('jobEditor.failureHint') }}</p>
        </section>

        <section class="form-section job-form-section">
          <h3>{{ t('jobEditor.group.alarm') }}</h3>
          <label class="field field--wide">
            <span>{{ t('jobEditor.alarmEmail') }}</span>
            <input
              v-model="form.alarmEmail"
              class="input"
              :placeholder="t('jobEditor.alarmEmailPlaceholder')"
              autocomplete="off"
            />
          </label>
          <p class="field__hint job-editor__hint">{{ t('jobEditor.alarmHint') }}</p>
        </section>
      </div>

      <div v-if="error" class="job-editor__feedback">
        <p class="notice notice--warn">{{ error }}</p>
      </div>

      <footer class="job-editor__footer">
        <button class="btn" :disabled="saving" @click="requestClose">{{ t('common.close') }}</button>
        <button class="btn btn--primary" :disabled="saving" @click="save">
          {{ saving ? t('jobEditor.saving') : t('jobEditor.save') }}
        </button>
      </footer>
    </aside>

    <ConfirmDialog
      :open="showDiscard"
      :title="t('jobEditor.discardTitle')"
      :message="t('jobEditor.discardMessage')"
      :confirm-text="t('jobEditor.discardConfirm')"
      :cancel-text="t('common.close')"
      danger
      @confirm="discardAndClose"
      @cancel="showDiscard = false"
    />
  </div>
</template>
