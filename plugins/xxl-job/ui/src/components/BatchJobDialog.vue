<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { t } from '../i18n'
import type {
  BatchAction,
  BatchJobResult,
  BatchJobStatus,
  BatchJobTarget,
  BatchProgress,
  BatchSkipReason,
} from '../services/batchJobs'

const props = defineProps<{
  open: boolean
  phase: 'confirm' | 'running' | 'done'
  action: BatchAction
  instanceName: string
  isProduction: boolean
  targets: BatchJobTarget[]
  progress: BatchProgress | null
}>()

const emit = defineEmits<{
  (event: 'confirm'): void
  (event: 'cancel'): void
  (event: 'cancel-queue'): void
  (event: 'close'): void
}>()

const productionChecked = ref(false)

const title = computed(() =>
  props.phase === 'confirm'
    ? t(props.action === 'start' ? 'tasks.batch.titleStart' : 'tasks.batch.titleStop')
    : props.phase === 'running'
      ? t('tasks.batch.runningTitle')
      : t('tasks.batch.doneTitle'),
)
const actionLabel = computed(() =>
  t(props.action === 'start' ? 'tasks.start' : 'tasks.stop'),
)
const confirmLabel = computed(() =>
  t(props.action === 'start' ? 'tasks.batch.startAction' : 'tasks.batch.stopAction'),
)
const canConfirm = computed(() => !props.isProduction || productionChecked.value)
const canCancelQueue = computed(
  () =>
    props.phase === 'running' &&
    !props.progress?.cancelled &&
    (props.progress?.pending ?? 0) > 0,
)
const progressPercent = computed(() => {
  const total = props.progress?.total ?? 0
  if (total === 0) return 0
  return Math.min(100, Math.round(((props.progress?.completed ?? 0) / total) * 100))
})
const resultProgressLabel = computed(() =>
  t('tasks.batch.progressCount', {
    completed: props.progress?.completed ?? 0,
    total: props.progress?.total ?? props.targets.length,
  }),
)
const results = computed<BatchJobResult[]>(
  () =>
    props.progress?.results ??
    props.targets.map((target) => ({
      id: target.id,
      name: target.name,
      status: 'pending' as const,
    })),
)

function statusLabel(status: BatchJobStatus): string {
  switch (status) {
    case 'running':
      return t('tasks.batch.statusRunning')
    case 'success':
      return t('tasks.batch.statusSuccess')
    case 'failed':
      return t('tasks.batch.statusFailed')
    case 'skipped':
      return t('tasks.batch.statusSkipped')
    default:
      return t('tasks.batch.statusPending')
  }
}

function statusClass(status: BatchJobStatus): string {
  switch (status) {
    case 'success':
      return 'status status--success'
    case 'failed':
      return 'status status--failed'
    case 'running':
      return 'status status--running'
    default:
      return 'status status--muted'
  }
}

function reasonLabel(reason: BatchSkipReason): string {
  switch (reason) {
    case 'alreadyInTargetState':
      return t('tasks.batch.reasonAlready')
    case 'contextChanged':
      return t('tasks.batch.reasonContextChanged')
    default:
      return t('tasks.batch.reasonCancelled')
  }
}

function resultMessage(result: BatchJobResult): string {
  if (result.message) return result.message
  return result.reason ? reasonLabel(result.reason) : ''
}

function targetStateLabel(target: BatchJobTarget): string {
  return target.triggerStatus === 1 ? t('tasks.running') : t('tasks.stopped')
}

function targetStateClass(target: BatchJobTarget): string {
  return target.triggerStatus === 1 ? 'status status--success' : 'status status--muted'
}

watch(
  () => [props.open, props.action, props.targets.map((item) => item.id).join(',')] as const,
  () => {
    productionChecked.value = false
  },
)
</script>

<template>
  <div v-if="open" class="dialog-backdrop batch-dialog-backdrop" role="dialog" aria-modal="true">
    <div class="dialog batch-dialog">
      <header class="batch-dialog__head">
        <div>
          <h3 class="dialog__title">{{ title }}</h3>
          <p class="muted batch-dialog__subtitle">
            {{ actionLabel }} · {{ instanceName }}
          </p>
        </div>
        <span
          class="status"
          :class="{
            'status--success': phase === 'done',
            'status--running': phase === 'running',
            'status--muted': phase === 'confirm',
          }"
        >
          {{ phase === 'confirm'
            ? t('tasks.batch.phaseConfirm')
            : phase === 'running'
              ? t('tasks.batch.phaseRunning')
              : t('tasks.batch.phaseDone') }}
        </span>
      </header>

      <p v-if="isProduction" class="notice notice--danger" role="alert">{{ t('prod.banner') }}</p>

      <template v-if="phase === 'confirm'">
        <dl class="batch-summary-grid">
          <div>
            <dt>{{ t('tasks.batch.currentInstance') }}</dt>
            <dd>{{ instanceName }}</dd>
          </div>
          <div>
            <dt>{{ t('tasks.batch.actionType') }}</dt>
            <dd>{{ actionLabel }}</dd>
          </div>
          <div>
            <dt>{{ t('tasks.batch.jobCount') }}</dt>
            <dd>{{ targets.length }}</dd>
          </div>
        </dl>

        <div class="batch-target-list">
          <div class="batch-target-list__head">
            <span>{{ t('tasks.batch.jobNames') }}</span>
          </div>
          <ul>
            <li v-for="target in targets" :key="target.id">
              <span class="mono muted">#{{ target.id }}</span>
              <span class="batch-target-list__name">{{ target.name }}</span>
              <span :class="targetStateClass(target)">{{ targetStateLabel(target) }}</span>
            </li>
          </ul>
        </div>

        <p class="notice notice--info">
          {{ t(action === 'start' ? 'tasks.batch.startHint' : 'tasks.batch.stopHint') }}
        </p>

        <label v-if="isProduction" class="batch-prod-confirm">
          <input v-model="productionChecked" type="checkbox" />
          <span>{{ t('tasks.batch.productionConfirm') }}</span>
        </label>

        <div class="dialog__actions">
          <button class="btn" type="button" @click="emit('cancel')">
            {{ t('tasks.batch.confirmCancel') }}
          </button>
          <button
            class="btn btn--primary"
            type="button"
            :disabled="!canConfirm"
            @click="emit('confirm')"
          >
            {{ confirmLabel }}
          </button>
        </div>
      </template>

      <template v-else>
        <div class="batch-progress">
          <div class="batch-progress__head">
            <span>{{ t('tasks.batch.progress') }}</span>
            <span class="muted">{{ resultProgressLabel }}</span>
          </div>
          <div
            class="batch-progress__bar"
            role="progressbar"
            :aria-valuemin="0"
            :aria-valuemax="100"
            :aria-valuenow="progressPercent"
          >
            <span :style="{ width: `${progressPercent}%` }" />
          </div>
          <div class="batch-progress__counts">
            <span class="status status--success">
              {{ t('tasks.batch.success') }}: {{ progress?.success ?? 0 }}
            </span>
            <span class="status status--failed">
              {{ t('tasks.batch.failed') }}: {{ progress?.failed ?? 0 }}
            </span>
            <span class="status status--muted">
              {{ t('tasks.batch.skipped') }}: {{ progress?.skipped ?? 0 }}
            </span>
            <span class="status status--running">
              {{ t('tasks.batch.pending') }}: {{ (progress?.pending ?? 0) + (progress?.running ?? 0) }}
            </span>
          </div>
        </div>

        <p v-if="phase === 'running'" class="muted">{{ t('tasks.batch.runningHint') }}</p>
        <p v-if="progress?.cancelled" class="notice notice--warn">
          {{ t('tasks.batch.queueCancelledHint') }}
        </p>

        <div class="batch-result-list">
          <div class="batch-result-list__head">
            <span>{{ t('tasks.batch.resultTitle') }}</span>
          </div>
          <ul>
            <li v-for="result in results" :key="result.id" :class="`batch-result--${result.status}`">
              <div class="batch-result__main">
                <span class="mono muted">#{{ result.id }}</span>
                <span class="batch-result__name">{{ result.name }}</span>
                <span :class="statusClass(result.status)">{{ statusLabel(result.status) }}</span>
              </div>
              <span v-if="resultMessage(result)" class="batch-result__message mono">
                {{ resultMessage(result) }}
              </span>
            </li>
          </ul>
        </div>

        <div class="dialog__actions">
          <button
            v-if="phase === 'running'"
            class="btn"
            type="button"
            :disabled="!canCancelQueue"
            @click="emit('cancel-queue')"
          >
            {{ progress?.cancelled ? t('tasks.batch.queueCancelled') : t('tasks.batch.cancelQueue') }}
          </button>
          <button
            v-else
            class="btn btn--primary"
            type="button"
            @click="emit('close')"
          >
            {{ t('tasks.batch.close') }}
          </button>
        </div>
      </template>
    </div>
  </div>
</template>
