<script setup lang="ts">
/**
 * RunDock：AI 工作区的场景执行坞（复用 useScenarioRun 全链路）。
 *
 * store 置 runScenario + 自增 runToken → 本组件 watch 后自动运行；
 * 运行控制条 + RunResultView（逐步请求 / 响应 / 变量 / 断言）+ 失败一键分析。
 */
import { computed, ref, watch } from 'vue'
import { useLocaleStore } from '@/stores/locale'
import { useAiTestStore } from '@/domains/agent/stores/aiTest'
import { useScenarioRun } from '@/domains/integration/composables/useScenarioRun'
import { useMiyoApi } from '@/composables/useMiyoApi'
import { useToast } from '@/composables/useToast'
import { buildRunStepsFromSteps } from '@/utils/runStepBuild'
import { computeVarChain, type VarChainEntry, type VarScanStep } from '@/utils/scenarioVars'
import { mergedVariableMap } from '@/utils/environment'
import RunResultView from '@/domains/integration/components/integration/RunResultView.vue'
import IconButton from '@/components/ui/IconButton.vue'
import Icon from '@/components/ui/Icon.vue'
import type { Endpoint, Scenario } from '@/types/miyoApi.d'

const props = defineProps<{
  scenario: Scenario
  /** 运行令牌：store 自增后自动运行（避免跨组件直调）。 */
  runToken: number
  collapsed?: boolean
}>()
const emit = defineEmits<{ 'toggle-collapse': [] }>()

const t = useLocaleStore().t
const ai = useAiTestStore()
const api = useMiyoApi()
const toast = useToast()
const workspace = ai.workspace
const referencedEndpointIds = computed(() => {
  const rows = [
    ...(props.scenario.steps ?? []),
    ...(props.scenario.setup ?? []),
    ...(props.scenario.teardown ?? []),
  ]
  return [...new Set(rows.map((s) => s.endpoint_id).filter((id): id is string => !!id))]
})
const resolvedEndpoints = computed<Endpoint[]>(() =>
  referencedEndpointIds.value
    .map((id) => workspace.endpointDetail(id))
    .filter((x): x is Endpoint => x !== null),
)
watch(
  referencedEndpointIds,
  (ids) => {
    if (ids.length) void workspace.ensureEndpointDetails(ids)
  },
  { immediate: true },
)

const runner = useScenarioRun({
  store: workspace,
  api,
  toast,
  t,
  scenario: computed(() => ({ id: props.scenario.id, name: props.scenario.name })),
  scenarioId: props.scenario.id,
  buildRunSteps: () => buildRunStepsFromSteps(props.scenario.steps ?? [], resolvedEndpoints.value),
  dirty: computed(() => false),
  save: async () => true,
  openMenuAt: () => {},
  lifecycleSetup: () => buildRunStepsFromSteps(props.scenario.setup ?? [], resolvedEndpoints.value),
  lifecycleTeardown: () => buildRunStepsFromSteps(props.scenario.teardown ?? [], resolvedEndpoints.value),
  lifecycleTeardownEnabled: () => props.scenario.teardown_enabled ?? true,
})

watch(
  () => props.runToken,
  (n) => {
    if (n > 0) void runner.run()
  },
  { immediate: true },
)

/** 修复入口：存在失败步且场景未在跑时出现。 */
const hasFailure = computed(() => (runner.runResult.value?.results ?? []).some((r) => {
  const status = (r as { step_status?: string }).step_status
  return r.ok === false || status === 'failed' || status === 'blocked'
}))
const analyzing = ref(false)
async function analyzeFailure(): Promise<void> {
  if (!runner.runId.value) return
  analyzing.value = true
  try {
    await ai.analyzeRun(runner.runId.value)
  } finally {
    analyzing.value = false
  }
}

/** 模板用解构（setup 顶层 ref 自动解包；script 内仍走 runner.*）。 */
const { running, runId, progress, runResult, currentRunAt, currentRunStartedAt, progressPercent, fullBodyLoader } =
  runner

const dockSteps = computed(() => (runResult.value?.results ?? []) as Array<Record<string, unknown>>)
const doneCount = computed(() => dockSteps.value.filter((s) => s.ok === true && s.step_status !== 'failed').length)
const failedCount = computed(() =>
  dockSteps.value.filter((s) => s.ok === false || s.step_status === 'failed' || s.step_status === 'blocked').length,
)
const currentStepLabel = computed(() => {
  const rows = (runResult.value?.results ?? []) as Array<Record<string, unknown>>
  const runningRow = rows.find((s) => s.step_status === 'running' || s.status === 'running')
  if (runningRow) return String(runningRow.name ?? runningRow.step_name ?? '')
  if (running.value) {
    const idx = Math.min(progress.value.done, Math.max(0, progress.value.total - 1))
    const step = props.scenario.steps?.[idx]
    if (step) return step.name || `#${idx + 1}`
    return `${progress.value.done + 1} / ${progress.value.total}`
  }
  const lastFailed = rows.find((s) => s.ok === false || s.step_status === 'failed' || s.step_status === 'blocked')
  if (lastFailed) return String(lastFailed.name ?? lastFailed.step_name ?? '')
  return ''
})
const runStatusLabel = computed(() => {
  if (running.value) return t('ai.runDock.running')
  if (failedCount.value > 0) return t('ai.runDock.failed')
  if (doneCount.value > 0) return t('ai.runDock.success')
  return t('ai.runDock.idle')
})
const resultAnchor = ref<HTMLElement | null>(null)
function focusFailure(): void {
  resultAnchor.value?.scrollIntoView({ behavior: 'smooth', block: 'start' })
}
const runnerRun = () => runner.run()
const runnerStop = () => runner.stop()

/** RunResultView 的变量链（步骤真实配置 → computeVarChain，与编辑器同源）。 */
const varChain = computed<VarChainEntry[]>(() => {
  const scan: VarScanStep[] = (props.scenario.steps ?? []).map((s, i) => {
    const texts: string[] = []
    if (s.request) {
      texts.push(s.request.url, JSON.stringify(s.request.spec ?? {}))
    } else if (s.endpoint_id) {
      const ep = workspace.endpointDetail(s.endpoint_id)
      if (ep) texts.push(ep.path, JSON.stringify(ep.request))
      else {
        const summary = workspace.endpoints.find((e) => e.id === s.endpoint_id)
        if (summary) texts.push(summary.path)
      }
    }
    if (s.overrides) texts.push(JSON.stringify(s.overrides))
    if (s.condition) texts.push(JSON.stringify(s.condition))
    const extracts = (Array.isArray(s.extract) ? s.extract : [])
      .map((r) => r as { name?: string; path?: string; from?: string })
      .filter((r) => r.name?.trim() && r.path?.trim())
      .map((r) => ({
        name: r.name!.trim(),
        from: (r.from ?? 'body') as 'body' | 'header' | 'cookie' | 'body_regex',
        path: r.path!.trim(),
      }))
    return {
      index: i,
      name: s.name || `#${i + 1}`,
      extracts,
      referenceTexts: texts,
    }
  })
  return computeVarChain(
    scan,
    Object.keys(
      mergedVariableMap({
        globalVariables: workspace.globalVariables,
        projectVariables: workspace.project?.variables ?? null,
        env: workspace.environments.find((e) => e.id === workspace.activeEnvId),
      }),
    ),
  )
})
</script>

<template>
  <section class="run-dock" :class="{ 'is-collapsed': collapsed }">
    <header class="dock-head">
      <button
        type="button"
        class="dock-collapse-btn"
        :aria-expanded="!collapsed"
        :title="collapsed ? t('ai.runDock.expand') : t('ai.runDock.collapse')"
        @click="emit('toggle-collapse')"
      >
        <Icon :name="collapsed ? 'chevron-up' : 'chevron-down'" :size="14" />
      </button>
      <div class="dock-title-block">
        <span class="dock-eyebrow">{{ t('ai.runDock.title') }}</span>
        <h3 class="dock-title">{{ scenario.name }}</h3>
      </div>
      <span class="dock-status" :class="{ running, failed: failedCount > 0 && !running }">
        <span class="dock-status-dot" />
        {{ runStatusLabel }}
      </span>
      <div class="dock-actions">
        <IconButton
          v-if="!running"
          name="play"
          :title="t('ai.runScenario')"
          @click="runnerRun()"
        />
        <IconButton
          v-else
          name="stop"
          :title="t('ai.stop')"
          tone="danger"
          @click="runnerStop()"
        />
      </div>
    </header>
    <div v-if="!collapsed" class="dock-body">
      <div class="dock-steps-bar">
        <div v-if="running || progress.total" class="dock-progress">
          <div class="miyo-progress-track">
            <div class="miyo-progress-fill" :style="{ width: `${progressPercent}%` }" />
          </div>
          <span class="dock-progress-text">{{ progress.done }} / {{ progress.total }}</span>
        </div>
        <div class="dock-summary">
          <span class="dock-chip done">
            <Icon name="check" :size="11" /> {{ doneCount }} {{ t('ai.runDock.doneSteps') }}
          </span>
          <span v-if="failedCount" class="dock-chip failed">
            <Icon name="x" :size="11" /> {{ failedCount }} {{ t('ai.runDock.failedSteps') }}
          </span>
          <span v-if="currentStepLabel" class="dock-chip current" :title="currentStepLabel">
            <Icon name="play" :size="10" /> {{ currentStepLabel }}
          </span>
        </div>
      </div>
      <div v-if="hasFailure && !running" class="dock-failure-bar">
        <button type="button" class="link-btn" @click="focusFailure">
          {{ t('ai.runDock.viewFailure') }}
        </button>
        <button
          class="miyo-btn miyo-btn-sm"
          :disabled="analyzing"
          @click="analyzeFailure"
        >
          {{ analyzing ? t('ai.runDock.analyzing') : t('ai.runDock.analyzeFail') }}
        </button>
      </div>
      <div ref="resultAnchor" class="dock-result">
        <RunResultView
          :scenario-name="scenario.name"
          :run-id="runId"
          :running="running"
          :started-at="currentRunStartedAt"
          :finished-at="currentRunAt"
          :result="runResult"
          :var-chain="varChain"
          :full-body-loader="fullBodyLoader"
          @rerun="runnerRun()"
        />
      </div>
    </div>
  </section>
</template>

<style scoped>
.run-dock {
  display: flex;
  flex-direction: column;
  min-height: 0;
  height: 100%;
}
.run-dock.is-collapsed {
  height: auto;
}
.dock-head {
  flex: none;
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  padding: var(--sp-2) 0;
}
.dock-collapse-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 24px;
  height: 24px;
  border: none;
  border-radius: var(--radius-sm);
  background: none;
  color: var(--text-3);
  cursor: pointer;
}
.dock-collapse-btn:hover {
  background: var(--bg-hover);
  color: var(--text-1);
}
.dock-title-block {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: baseline;
  gap: var(--sp-2);
}
.dock-eyebrow {
  font-size: var(--fs-2xxs);
  color: var(--text-3);
  text-transform: uppercase;
  letter-spacing: 0.04em;
  flex: none;
}
.dock-title {
  margin: 0;
  font-size: var(--fs-sm);
  font-weight: 600;
  color: var(--text-1);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.dock-status {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 2px 8px;
  border-radius: var(--radius-pill);
  background: var(--bg-hover);
  color: var(--text-3);
  font-size: var(--fs-2xxs);
  white-space: nowrap;
  flex: none;
}
.dock-status-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--text-3);
}
.dock-status.running {
  color: var(--accent);
  background: var(--accent-tint);
}
.dock-status.running .dock-status-dot {
  background: var(--accent);
  animation: dock-pulse 1s ease infinite;
}
.dock-status.failed {
  color: var(--danger);
  background: var(--danger-tint);
}
.dock-status.failed .dock-status-dot {
  background: var(--danger);
}
@keyframes dock-pulse {
  50% {
    opacity: 0.35;
  }
}
@media (prefers-reduced-motion: reduce) {
  .dock-status.running .dock-status-dot {
    animation: none;
  }
}
.dock-body {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
}
.dock-steps-bar {
  flex: none;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-3);
  padding-bottom: var(--sp-2);
}
.dock-summary {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
  margin-left: auto;
}
.dock-chip {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  max-width: 220px;
  padding: 1px 6px;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  color: var(--text-3);
  font-size: var(--fs-2xxs);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.dock-chip.done {
  color: var(--success);
}
.dock-chip.failed {
  color: var(--danger);
  background: var(--danger-tint);
}
.dock-chip.current {
  color: var(--accent);
  background: var(--accent-tint);
}
.dock-failure-bar {
  flex: none;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-2);
  padding: 6px 10px;
  margin-bottom: var(--sp-2);
  border-radius: var(--radius-md);
  background: var(--danger-tint);
}
.link-btn {
  border: none;
  background: none;
  padding: 0;
  color: var(--danger);
  font-size: var(--fs-xs);
  font-weight: 600;
  cursor: pointer;
  text-decoration: underline;
  text-underline-offset: 2px;
}
.dock-result {
  flex: 1;
  min-height: 0;
  overflow: auto;
}
.dock-actions {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  flex: none;
}
.dock-progress {
  flex: none;
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  padding-bottom: var(--sp-2);
}
.miyo-progress-track {
  flex: 1;
  height: 4px;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  overflow: hidden;
}
.miyo-progress-fill {
  height: 100%;
  background: var(--grad-primary);
  transition: width 0.2s ease;
}
.dock-progress-text {
  font-size: var(--fs-xxs);
  color: var(--text-3);
  font-variant-numeric: tabular-nums;
}
</style>
