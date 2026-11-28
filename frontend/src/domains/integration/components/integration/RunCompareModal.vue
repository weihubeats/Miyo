<script setup lang="ts">
/**
 * RunCompareModal：两次执行结果的比较视图。
 *
 * - 选基准运行与对比运行（历史下拉，新→旧）；
 * - 按步骤位次逐行对比：状态（差异高亮）/ 断言通过数 / 状态码 / 耗时；
 * - 数据从 get_scenario_run 回读（历史含响应快照，但比较只看摘要级字段）。
 */
import { computed, ref, watch } from 'vue'
import { useLocaleStore } from '@/stores/locale'
import { useMiyoApi } from '@/composables/useMiyoApi'
import { useToast } from '@/composables/useToast'
import { useWorkspaceStore } from '@/stores/workspace'
import Modal from '@/components/ui/Modal.vue'
import CustomSelect from '@/components/ui/CustomSelect.vue'
import Icon from '@/components/ui/Icon.vue'
import { formatDateTime } from '@/utils/dateTime'
import { formatDurationShort } from '@/utils/format'
import { toneOf } from '@/domains/integration/composables/useScenarioRun'
import type { ScenarioRunDetail, ScenarioRunSummary, ScenarioStepResult } from '@/types/miyoApi.d'
import { errorText } from '@/utils/errorText'

const props = defineProps<{
  scenarioId: string
  /** 从历史页预选的两次运行。 */
  initialRunA?: string | null
  initialRunB?: string | null
}>()
const open = defineModel<boolean>('open', { default: false })

const t = useLocaleStore().t
const api = useMiyoApi()
const toast = useToast()
const workspace = useWorkspaceStore()

const runs = ref<ScenarioRunSummary[]>([])
const runAId = ref<string | null>(null)
const runBId = ref<string | null>(null)
const detailA = ref<ScenarioRunDetail | null>(null)
const detailB = ref<ScenarioRunDetail | null>(null)
const loading = ref(false)

/** 加载序号：快速切换下拉 / 弹窗关闭后，迟到响应不得覆盖新状态
 * （旧详情与选择代次错位）；loading 只反映最新一次加载。 */
let detailSeq = 0

async function loadRuns(): Promise<void> {
  if (!open.value) return
  try {
    runs.value = await api.listScenarioRuns(props.scenarioId)
    // 历史页可能选到最近 20 条之外的运行：按 id 回读并补进下拉。
    for (const id of [props.initialRunA, props.initialRunB]) {
      if (!id || runs.value.some((r) => r.id === id)) continue
      const detail = await api.getScenarioRun(id)
      if (detail) runs.value = [detail, ...runs.value]
    }
    runAId.value = props.initialRunA ?? runAId.value
    runBId.value = props.initialRunB ?? runBId.value
    if (!runAId.value && runs.value[1]) runAId.value = runs.value[1].id
    if (!runBId.value && runs.value[0]) runBId.value = runs.value[0].id
  } catch {
    runs.value = []
  }
}

watch(open, (v) => {
  if (v) {
    void loadRuns()
  } else {
    // 关闭即作废在途加载：迟到的 getScenarioRun 不再 setState。
    detailSeq++
    loading.value = false
  }
})

watch([runAId, runBId], () => {
  void loadDetails()
})

async function loadDetails(): Promise<void> {
  const seq = ++detailSeq
  loading.value = true
  try {
    const a = runAId.value ? await api.getScenarioRun(runAId.value) : null
    const b = runBId.value ? await api.getScenarioRun(runBId.value) : null
    // 两次请求并行在途时，只有最新一次选择可以落状态（乱序丢弃）。
    if (seq !== detailSeq || !open.value) return
    detailA.value = a
    detailB.value = b
  } catch (err) {
    if (seq !== detailSeq || !open.value) return
    toast.error(t('integration.historyMissing'), {
      message: errorText(err),
    })
  } finally {
    if (seq === detailSeq) loading.value = false
  }
}

const runOptions = computed(() =>
  runs.value.map((r) => ({
    value: r.id,
    label: `${formatDateTime(r.finished_at)} · ${t('scenario.summaryOk', { n: r.ok_count })}${r.fail_count ? ` / ${t('scenario.summaryFail', { n: r.fail_count })}` : ''}`,
  })),
)

interface CompareRow {
  index: number
  nameA: string
  nameB: string
  statusA: string
  statusB: string
  diff: boolean
  assertA: string
  assertB: string
  codeA: number | null
  codeB: number | null
  timeA: number | null
  timeB: number | null
  responseA: string
  responseB: string
  varsA: string
  varsB: string
  varsChanged: number
  bodySame: boolean
  perf: string
}

const rows = computed<CompareRow[]>(() => {
  const ra = detailA.value?.results ?? []
  const rb = detailB.value?.results ?? []
  const len = Math.max(ra.length, rb.length)
  const out: CompareRow[] = []
  for (let i = 0; i < len; i++) {
    const a = ra[i]
    const b = rb[i]
    const statusA = a ? toneOf(a) : 'none'
    const statusB = b ? toneOf(b) : 'none'
    out.push({
      index: i,
      nameA: a?.endpoint_name ?? '',
      nameB: b?.endpoint_name ?? '',
      statusA,
      statusB,
      diff:
        statusA !== statusB ||
        (a?.status ?? null) !== (b?.status ?? null) ||
        assertText(a) !== assertText(b) ||
        responseText(a) !== responseText(b) ||
        bodyOf(a) !== bodyOf(b) ||
        varsChanged(a, b) > 0,
      assertA: assertText(a),
      assertB: assertText(b),
      codeA: a?.status ?? null,
      codeB: b?.status ?? null,
      timeA: a?.duration_ms ?? null,
      timeB: b?.duration_ms ?? null,
      responseA: responseText(a),
      responseB: responseText(b),
      varsA: String(a?.extracted ? Object.keys(a.extracted).length : 0),
      varsB: String(b?.extracted ? Object.keys(b.extracted).length : 0),
      varsChanged: varsChanged(a, b),
      bodySame: bodyOf(a) === bodyOf(b),
      perf: perfHint(a?.duration_ms ?? null, b?.duration_ms ?? null),
    })
  }
  return out
})

function assertText(r: ScenarioStepResult | undefined): string {
  if (!r) return '—'
  const passed = r.outcomes.filter((o) => o.passed).length
  return `${passed}/${r.outcomes.length}`
}

function statusLabel(s: string): string {
  if (s === 'none') return t('integration.compareNotRun')
  if (s === 'success') return t('integration.statusSuccess')
  if (s === 'failed') return t('integration.statusFailed')
  if (s === 'blocked') return t('integration.statusBlocked')
  if (s === 'skipped') return t('integration.statusSkipped')
  if (s === 'cancelled') return t('scenario.stepStatusCancelled')
  return s
}

/** 响应摘要（状态码 + 正文长度；不渲染正文，避免对比表膨胀）。 */
function responseText(r: ScenarioStepResult | undefined): string {
  if (!r?.response) return r?.status != null ? `HTTP ${r.status}` : '—'
  const size = r.response.size_bytes ?? r.response.body?.length ?? 0
  return `HTTP ${r.response.status} · ${size}B`
}

/** 响应正文（未截断时比较全文；历史行最多 64KB）。 */
function bodyOf(r: ScenarioStepResult | undefined): string {
  return r?.response?.body ?? ''
}

/** 提取变量值变化数（键相同值不同 / 键增删均计入）。 */
function varsChanged(a: ScenarioStepResult | undefined, b: ScenarioStepResult | undefined): number {
  const ea = a?.extracted ?? {}
  const eb = b?.extracted ?? {}
  const keys = new Set([...Object.keys(ea), ...Object.keys(eb)])
  let n = 0
  for (const k of keys) if (ea[k] !== eb[k]) n += 1
  return n
}

/** 性能变化提示：耗时明显增加（>20% 且 >50ms）才提示。 */
function perfHint(a: number | null, b: number | null): string {
  if (a == null || b == null) return ''
  const delta = b - a
  if (delta <= 50 || b <= a * 1.2) return ''
  const pct = Math.round((delta / Math.max(a, 1)) * 100)
  return `+${Math.round(delta)}ms (+${pct}%)`
}

const summary = computed(() => {
  const a = detailA.value
  const b = detailB.value
  if (!a || !b) return null
  const diffs = rows.value.filter((r) => r.diff).length
  return {
    durationA: a.duration_ms ?? 0,
    durationB: b.duration_ms ?? 0,
    diffs,
  }
})

void workspace
</script>

<template>
  <Modal v-model:open="open" :title="t('integration.compareTitle')" width="720px">
    <div class="cmp-picks">
      <div class="cmp-pick">
        <span class="cmp-label">{{ t('integration.compareRunA') }}</span>
        <CustomSelect
          v-model="runAId"
          :options="runOptions"
          size="sm"
          :pop-min-width="260"
        />
      </div>
      <Icon name="arrow-up-right" :size="14" class="cmp-arrow" />
      <div class="cmp-pick">
        <span class="cmp-label">{{ t('integration.compareRunB') }}</span>
        <CustomSelect
          v-model="runBId"
          :options="runOptions"
          size="sm"
          :pop-min-width="260"
        />
      </div>
    </div>

    <div v-if="summary" class="cmp-summary">
      <span>{{ t('integration.metaDuration') }}: {{ formatDurationShort(summary.durationA) }} → {{ formatDurationShort(summary.durationB) }}</span>
      <span :class="summary.diffs ? 'cmp-diff-count' : 'cmp-same-count'">
        {{ summary.diffs ? t('integration.compareChanged') : t('integration.compareSame') }} · {{ summary.diffs }}
      </span>
    </div>

    <div class="cmp-table">
      <div class="cmp-row cmp-head">
        <span class="c-idx">#</span>
        <span class="c-name">{{ t('integration.compareStepCol') }}</span>
        <span class="c-status">{{ t('integration.compareStatusCol') }}</span>
        <span class="c-code">{{ t('integration.assertType.status') }}</span>
        <span class="c-assert">{{ t('integration.compareAssertCol') }}</span>
        <span class="c-response">{{ t('integration.compareResponse') }}</span>
        <span class="c-vars">{{ t('integration.compareVars') }}</span>
        <span class="c-time">{{ t('integration.compareTimeCol') }}</span>
      </div>
      <div
        v-for="r in rows"
        :key="r.index"
        class="cmp-row"
        :class="{ diff: r.diff }"
      >
        <span class="c-idx num">{{ r.index + 1 }}</span>
        <span class="c-name" :title="r.nameB || r.nameA">{{ r.nameB || r.nameA }}</span>
        <span class="c-status">
          <span class="cmp-status" :class="{ bad: r.statusA !== r.statusB }">{{ statusLabel(r.statusA) }}</span>
          <span class="cmp-sep">→</span>
          <span class="cmp-status" :class="{ bad: r.statusA !== r.statusB }">{{ statusLabel(r.statusB) }}</span>
        </span>
        <span class="c-code num" :class="{ bad: r.codeA !== r.codeB }">
          {{ r.codeA ?? '—' }} → {{ r.codeB ?? '—' }}
        </span>
        <span class="c-assert num" :class="{ bad: r.assertA !== r.assertB }">
          {{ r.assertA }} → {{ r.assertB }}
        </span>
        <span class="c-response" :class="{ bad: r.responseA !== r.responseB || !r.bodySame }">
          {{ r.responseA }} → {{ r.responseB }}
          <span v-if="!r.bodySame" class="cmp-perf">{{ t('integration.compareBodyChanged') }}</span>
        </span>
        <span class="c-vars num" :class="{ bad: r.varsChanged > 0 }">
          {{ r.varsA }} → {{ r.varsB }}<template v-if="r.varsChanged"> ({{ t('integration.compareVarsChanged', { n: r.varsChanged }) }})</template>
        </span>
        <span class="c-time num">
          {{ r.timeA != null ? formatDurationShort(r.timeA) : '—' }} →
          {{ r.timeB != null ? formatDurationShort(r.timeB) : '—' }}
          <span v-if="r.perf" class="cmp-perf" :title="t('integration.comparePerf', { delta: r.perf })">{{ r.perf }}</span>
        </span>
      </div>
      <p v-if="!rows.length && !loading" class="cmp-empty">{{ t('integration.compareEmpty') }}</p>
    </div>
  </Modal>
</template>

<style scoped>
.cmp-picks {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-bottom: 12px;
}

.cmp-pick {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.cmp-label {
  font-size: var(--fs-xxs);
  color: var(--text-3);
}

.cmp-arrow {
  flex: none;
  color: var(--text-3);
  margin-top: 14px;
}

.cmp-summary {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  font-size: var(--fs-xxs);
  color: var(--text-2);
  margin-bottom: 8px;
}

.cmp-diff-count {
  color: var(--warning);
}

.cmp-same-count {
  color: var(--success);
}

.cmp-table {
  display: flex;
  flex-direction: column;
  gap: 2px;
  max-height: 46vh;
  overflow: auto;
}

.cmp-row {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 5px 8px;
  border-radius: var(--radius-sm);
  font-size: var(--fs-xxs);
  min-width: 0;
}

.cmp-row.diff {
  background: var(--warning-tint);
}

.cmp-head {
  color: var(--text-3);
  position: sticky;
  top: 0;
  background: var(--bg-elevated);
  z-index: 1;
}

.c-idx {
  flex: none;
  width: 24px;
  color: var(--text-3);
}

.c-name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text-1);
}

.c-status {
  flex: none;
  display: inline-flex;
  align-items: center;
  gap: 4px;
}

.cmp-status.bad {
  color: var(--warning);
  font-weight: 600;
}

.cmp-sep {
  color: var(--text-3);
}

.c-code,
.c-assert,
.c-response,
.c-vars,
.c-time {
  flex: none;
  font-family: var(--font-mono);
  color: var(--text-2);
}

.c-code.bad,
.c-assert.bad,
.c-response.bad,
.c-vars.bad {
  color: var(--warning);
}

.c-response {
  flex: 0 0 150px;
  font-family: var(--font-mono);
  color: var(--text-2);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.c-vars {
  flex: 0 0 90px;
  font-family: var(--font-mono);
  color: var(--text-2);
}

.cmp-perf {
  margin-left: 5px;
  color: var(--warning);
  font-size: var(--fs-2xxs);
}

.c-time {
  width: 110px;
  text-align: right;
}

.cmp-empty {
  margin: 0;
  padding: 16px;
  text-align: center;
  font-size: var(--fs-xxs);
  color: var(--text-3);
}
</style>
