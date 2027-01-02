<script setup lang="ts">
import { computed, toRef, watch } from 'vue'
import { useLocaleStore } from '@/stores/locale'
import CustomSelect from '@/components/ui/CustomSelect.vue'
import Icon from '@/components/ui/Icon.vue'
import IconButton from '@/components/ui/IconButton.vue'
import type { EditorStep } from '@/domains/integration/components/integration/editorTypes'
import type { StepCondition, StepLoop, StepOverrides } from '@/types/miyoApi.d'
import { coerceExpected } from '@/domains/integration/utils/expectedValue'

const props = defineProps<{ step: EditorStep }>()
const step = toRef(props, 'step')
const emit = defineEmits<{ (e: 'edit'): void }>()
watch(
  [
    () => step.value.condition,
    () => step.value.loop,
    () => step.value.parallel,
    () => step.value.waitMs,
    () => step.value.retry,
    () => (step.value.kind === 'inline' ? step.value.inline.spec.timeout_ms : null),
    () => step.value.overrides?.timeout_ms,
  ],
  () => emit('edit'),
  { deep: true },
)
const t = useLocaleStore().t

function ensureOverrides(s: EditorStep): StepOverrides {
  if (!s.overrides) s.overrides = {}
  return s.overrides
}
function condOpOptions(c?: StepCondition) {
  const ops = [
    'eq', 'neq', 'contains', 'not_contains', 'gt', 'gte', 'lt', 'lte',
    'exists', 'not_exists', 'matches', 'not_matches', 'empty', 'not_empty',
  ]
  const cur = c?.op ?? 'eq'
  return ops.map((o) => ({ value: o, label: t(`integration.assertOp.${o}`), header: o === cur ? undefined : undefined }))
}
function condNeedsValue(c?: StepCondition): boolean {
  return !['exists', 'not_exists', 'empty', 'not_empty'].includes(c?.op ?? 'eq')
}
function onCondSourceChange(c: StepCondition, source: string): void {
  c.source = source === 'prevStatus' ? 'prevStatus' : 'var'
  if (c.source === 'prevStatus') c.name = ''
  else if (!c.name) c.name = ''
}
function onLoopModeChange(l: StepLoop, mode: string): void {
  l.mode = mode === 'while' ? 'while' : 'count'
  if (l.mode === 'count' && !l.count) l.count = 3
  if (l.mode === 'while') {
    if (!l.while_condition) l.while_condition = { source: 'var', name: '', op: 'exists', value: null }
    if (!l.max_loops) l.max_loops = 10
  }
}
function numBridge(get: () => number | null, set: (v: number | null) => void) {
  return computed({
    get: () => (get() == null ? '' : String(get())),
    set: (v: string) => {
      const n = Number.parseInt(v, 10)
      set(Number.isFinite(n) && n > 0 ? n : null)
    },
  })
}
const condValueText = computed({
  get: () => (step.value.condition?.value == null ? '' : String(step.value.condition.value)),
  set: (v: string) => {
    const c = step.value.condition
    if (c) c.value = coerceExpected(v)
  },
})
const loopCountText = numBridge(
  () => step.value.loop?.count ?? null,
  (v) => { if (step.value.loop) step.value.loop.count = v },
)
const loopMaxText = numBridge(
  () => step.value.loop?.max_loops ?? null,
  (v) => { if (step.value.loop) step.value.loop.max_loops = v },
)
const retryStatusText = computed({
  get: () => (step.value.retry?.retry_on_status ?? []).join(','),
  set: (v: string) => {
    if (!step.value.retry) return
    step.value.retry.retry_on_status = v
      .split(/[,\s]+/)
      .map((x) => Number.parseInt(x, 10))
      .filter((n) => Number.isFinite(n) && n >= 100 && n <= 599)
  },
})
const loopIntervalText = numBridge(
  () => step.value.loop?.interval_ms ?? null,
  (v) => { if (step.value.loop) step.value.loop.interval_ms = v },
)
const loopCondValueText = computed({
  get: () => (step.value.loop?.while_condition?.value == null ? '' : String(step.value.loop!.while_condition!.value)),
  set: (v: string) => {
    const c = step.value.loop?.while_condition
    if (c) c.value = coerceExpected(v)
  },
})
const waitMsText = numBridge(
  () => step.value.waitMs ?? null,
  (v) => { if (step.value) step.value.waitMs = v },
)
const stepTimeoutText = computed({
  get: () => {
    const s = step.value
    if (s.kind === 'inline') {
      return s.inline.spec.timeout_ms == null ? '' : String(s.inline.spec.timeout_ms)
    }
    return s.overrides?.timeout_ms == null ? '' : String(s.overrides.timeout_ms)
  },
  set: (v: string) => {
    const s = step.value
    const n = Number.parseInt(v, 10)
    const val = Number.isFinite(n) && n > 0 ? n : null
    if (s.kind === 'inline') {
      s.inline.spec.timeout_ms = val
    } else {
      const ov = ensureOverrides(s)
      if (val == null) delete ov.timeout_ms
      else ov.timeout_ms = val
    }
  },
})
const stepTimeoutHint = computed(() => {
  const s = step.value
  const timeout = s.kind === 'inline' ? s.inline.spec.timeout_ms : s.overrides?.timeout_ms
  if (timeout != null) return t('integration.timeoutSetHint')
  return t('integration.timeoutFallbackHint')
})
</script>

<template>
  <div class="wf-rules wf-control">
    <!-- 执行条件 -->
    <div class="wf-ctrl-block">
      <div class="wf-ctrl-head">
        <span class="wf-ctrl-title">{{ t('integration.condTitle') }}</span>
        <button
          v-if="!step.condition"
          class="miyo-btn miyo-btn-sm"
          type="button"
          @click="step.condition = { source: 'var', name: '', op: 'exists', value: null }"
        >
          <Icon name="plus" :size="12" /> {{ t('integration.condAdd') }}
        </button>
        <IconButton
          v-else
          name="trash"
          :size="13"
          :title="t('common.delete')"
          @click="step.condition = null"
        />
      </div>
      <p class="wf-ctrl-hint">{{ t('integration.condHint') }}</p>
      <div v-if="step.condition" class="wf-rule-row">
        <CustomSelect
          class="wf-ctrl-src"
          :model-value="String(step.condition.source ?? 'var')"
          :options="[
            { value: 'var', label: t('integration.condSourceVar') },
            { value: 'prevStatus', label: t('integration.condSourcePrevStatus') },
          ]"
          size="sm"
          :pop-min-width="140"
          @update:model-value="(v) => onCondSourceChange(step!.condition!, String(v ?? 'var'))"
        />
        <input
          v-if="(step.condition.source ?? 'var') === 'var'"
          v-model="step.condition.name"
          class="miyo-input wf-rule-name"
          type="text"
          spellcheck="false"
          :placeholder="t('integration.condNamePh')"
        />
        <CustomSelect
          class="wf-rule-op"
          :model-value="String(step.condition.op ?? 'eq')"
          :options="condOpOptions(step.condition)"
          size="sm"
          :pop-min-width="130"
          @update:model-value="(v) => (step!.condition!.op = String(v ?? 'eq'))"
        />
        <input
          v-if="condNeedsValue(step.condition)"
          v-model="condValueText"
          class="miyo-input wf-rule-expected"
          type="text"
          spellcheck="false"
          :placeholder="t('integration.assertExpectedPh')"
        />
      </div>
    </div>

    <!-- 循环 -->
    <div class="wf-ctrl-block">
      <div class="wf-ctrl-head">
        <span class="wf-ctrl-title">{{ t('integration.loopTitle') }}</span>
        <button
          v-if="!step.loop"
          class="miyo-btn miyo-btn-sm"
          type="button"
          @click="step.loop = { mode: 'count', count: 3 }"
        >
          <Icon name="plus" :size="12" /> {{ t('integration.loopAdd') }}
        </button>
        <IconButton
          v-else
          name="trash"
          :size="13"
          :title="t('common.delete')"
          @click="step.loop = null"
        />
      </div>
      <p class="wf-ctrl-hint">{{ t('integration.loopHint') }}</p>
      <template v-if="step.loop">
        <div class="wf-rule-row">
          <CustomSelect
            class="wf-ctrl-src"
            :model-value="String(step.loop.mode)"
            :options="[
              { value: 'count', label: t('integration.loopModeCount') },
              { value: 'while', label: t('integration.loopModeWhile') },
            ]"
            size="sm"
            :pop-min-width="130"
            @update:model-value="(v) => onLoopModeChange(step!.loop!, String(v ?? 'count'))"
          />
          <template v-if="step.loop.mode === 'count'">
            <input
              v-model="loopCountText"
              class="miyo-input wf-ctrl-num"
              type="text"
              inputmode="numeric"
              spellcheck="false"
              :placeholder="t('integration.loopCountPh')"
            />
          </template>
          <template v-else>
            <input
              v-model="loopMaxText"
              class="miyo-input wf-ctrl-num"
              type="text"
              inputmode="numeric"
              spellcheck="false"
              :placeholder="t('integration.loopMaxPh')"
            />
          </template>
          <input
            v-model="loopIntervalText"
            class="miyo-input wf-ctrl-num"
            type="text"
            inputmode="numeric"
            spellcheck="false"
            :placeholder="t('integration.loopIntervalPh')"
          />
        </div>
        <div v-if="step.loop.mode === 'while'" class="wf-rule-row wf-loop-cond">
          <span class="wf-ctrl-inline-label">{{ t('integration.loopWhileCond') }}</span>
          <input
            v-model="step.loop.while_condition!.name"
            class="miyo-input wf-rule-name"
            type="text"
            spellcheck="false"
            :placeholder="t('integration.condNamePh')"
          />
          <CustomSelect
            class="wf-rule-op"
            :model-value="String(step.loop.while_condition?.op ?? 'eq')"
            :options="condOpOptions(step.loop.while_condition ?? undefined)"
            size="sm"
            :pop-min-width="130"
            @update:model-value="(v) => { if (step!.loop!.while_condition) step!.loop!.while_condition.op = String(v ?? 'eq') }"
          />
          <input
            v-if="condNeedsValue(step.loop.while_condition ?? undefined)"
            v-model="loopCondValueText"
            class="miyo-input wf-rule-expected"
            type="text"
            spellcheck="false"
            :placeholder="t('integration.assertExpectedPh')"
          />
        </div>
        <!-- 退出条件：把引擎的终止语义显式写出来，避免用户以为「失败会继续重试」 -->
        <div class="wf-loop-exit">
          <div class="wf-loop-exit-row">
            <span class="wf-loop-exit-badge ok">{{ t('integration.loopExitSuccess') }}</span>
            <span class="wf-loop-exit-text">
              {{ step.loop.mode === 'count' ? t('integration.loopExitCount') : t('integration.loopExitWhile') }}
            </span>
          </div>
          <div class="wf-loop-exit-row">
            <span class="wf-loop-exit-badge fail">{{ t('integration.loopExitFail') }}</span>
            <span class="wf-loop-exit-text">{{ t('integration.loopExitFailText') }}</span>
          </div>
          <div class="wf-loop-exit-row">
            <span class="wf-loop-exit-badge cap">{{ t('integration.loopExitCap') }}</span>
            <span class="wf-loop-exit-text">{{ t('integration.loopExitCapText') }}</span>
          </div>
        </div>
      </template>
    </div>

    <!-- 等待与并行 -->
    <div class="wf-ctrl-block">
      <div class="wf-ctrl-head">
        <span class="wf-ctrl-title">{{ t('integration.waitTitle') }}</span>
      </div>
      <div class="wf-rule-row">
        <input
          v-model="waitMsText"
          class="miyo-input wf-ctrl-num"
          type="text"
          inputmode="numeric"
          spellcheck="false"
          :placeholder="t('integration.waitPh')"
        />
        <label class="wf-ctrl-check">
          <input v-model="step.parallel" type="checkbox" />
          <span>{{ t('integration.parallelCheck') }}</span>
        </label>
      </div>
      <p class="wf-ctrl-hint">{{ t('integration.waitHint') }}</p>
      <p class="wf-ctrl-hint">{{ t('integration.parallelHint') }}</p>

      <!-- 步骤重试策略（显式配置才启用；副作用步骤自动幂等键） -->
      <div class="wf-ctrl-block">
        <div class="wf-ctrl-head">
          <span class="wf-ctrl-label">{{ t('integration.retryTitle') }}</span>
          <button
            v-if="!step.retry"
            class="miyo-btn miyo-btn-sm"
            type="button"
            @click="step.retry = { max_attempts: 3, interval_ms: 500, exponential: false, retry_on_status: [502, 503, 504], retry_on_network: true }"
          >
            <Icon name="plus" :size="12" /> {{ t('integration.retryAdd') }}
          </button>
          <IconButton
            v-else
            name="trash"
            :size="13"
            :title="t('common.delete')"
            @click="step.retry = null"
          />
        </div>
        <p class="wf-ctrl-hint">{{ t('integration.retryHint') }}</p>
        <div v-if="step.retry" class="wf-rule-row wf-retry-grid">
          <label class="wf-ctrl-check">
            <input
              v-model.number="step.retry.max_attempts"
              type="number"
              min="1"
              max="10"
              class="miyo-input"
            />
            <span>{{ t('integration.retryAttempts') }}</span>
          </label>
          <label class="wf-ctrl-check">
            <input
              v-model.number="step.retry.interval_ms"
              type="number"
              min="0"
              class="miyo-input"
            />
            <span>{{ t('integration.retryInterval') }}</span>
          </label>
          <label class="wf-ctrl-check">
            <input v-model="step.retry.exponential" type="checkbox" />
            <span>{{ t('integration.retryExponential') }}</span>
          </label>
          <label class="wf-ctrl-check">
            <input v-model="step.retry.retry_on_network" type="checkbox" />
            <span>{{ t('integration.retryNetwork') }}</span>
          </label>
          <input
            v-model="retryStatusText"
            class="miyo-input"
            type="text"
            spellcheck="false"
            :placeholder="t('integration.retryStatusPh')"
          />
        </div>
      </div>

      <!-- 步骤级超时：内联写 spec.timeout_ms；引用式写 overrides.timeout_ms（不改接口本体）。
           留空 = 沿用接口级 → 全局 → 默认 300s 三级兜底 -->
      <div class="wf-ctrl-block">
        <div class="wf-ctrl-head">
          <span class="wf-ctrl-label">{{ t('integration.timeoutTitle') }}</span>
        </div>
        <div class="wf-rule-row">
          <input
            v-model="stepTimeoutText"
            class="miyo-input wf-ctrl-num"
            type="text"
            inputmode="numeric"
            spellcheck="false"
            :placeholder="t('integration.timeoutPh')"
          />
          <span class="wf-ctrl-inline-label">{{ t('integration.timeoutUnit') }}</span>
        </div>
        <p class="wf-ctrl-hint">{{ stepTimeoutHint }}</p>
      </div>
    </div>
  </div>
</template>

<style scoped>
.wf-rules {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.wf-control {
  gap: 14px;
}

.wf-ctrl-block {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.wf-ctrl-head {
  display: flex;
  align-items: center;
  gap: 8px;
}

.wf-ctrl-title {
  flex: 1;
  font-size: var(--fs-xs);
  font-weight: 600;
  color: var(--text-2);
}

.wf-ctrl-label {
  flex: 1;
  font-size: var(--fs-xs);
  font-weight: 600;
  color: var(--text-2);
}

.wf-retry-grid {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.wf-ctrl-hint {
  margin: 0;
  font-size: var(--fs-xxs);
  color: var(--text-3);
  line-height: 1.5;
}

.wf-ctrl-src {
  flex: none;
  width: 128px;
}

.wf-ctrl-num {
  width: 110px;
  flex: none;
}

.wf-ctrl-inline-label {
  flex: none;
  font-size: var(--fs-xxs);
  color: var(--text-3);
}

.wf-loop-cond {
  padding-left: 2px;
}

.wf-ctrl-check {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: var(--fs-xs);
  color: var(--text-1);
  cursor: pointer;
  margin-left: auto;
}

.wf-rule-row {
  display: flex;
  align-items: center;
  gap: 6px;
}

.wf-rule-name {
  flex: none;
  width: 110px;
}

.wf-rule-op {
  flex: none;
  width: 116px;
}

.wf-rule-expected {
  flex: 1;
  min-width: 0;
}

.wf-loop-exit {
  display: flex;
  flex-direction: column;
  gap: 4px;
  margin-top: 6px;
  padding: 6px 8px;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
}

.wf-loop-exit-row {
  display: flex;
  align-items: baseline;
  gap: 6px;
  font-size: var(--fs-xxs);
  color: var(--text-2);
}

.wf-loop-exit-badge {
  flex: none;
  padding: 0 5px;
  border-radius: var(--radius-sm);
  font-size: var(--fs-xxs);
  line-height: 15px;
}

.wf-loop-exit-badge.ok {
  background: color-mix(in srgb, var(--success) 18%, transparent);
  color: var(--success);
}

.wf-loop-exit-badge.fail {
  background: color-mix(in srgb, var(--danger) 18%, transparent);
  color: var(--danger);
}

.wf-loop-exit-badge.cap {
  background: color-mix(in srgb, var(--warning) 20%, transparent);
  color: var(--warning);
}

.wf-loop-exit-text {
  flex: 1;
  min-width: 0;
  line-height: 1.5;
}
</style>
