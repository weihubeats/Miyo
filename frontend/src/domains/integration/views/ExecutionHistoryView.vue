<script setup lang="ts">
/**
 * ExecutionHistoryView：统一执行历史页（项目级）。
 *
 * - 筛选：场景 / 目录 / 套件 / 批次 / 环境 / 状态 / 时间范围；
 * - 统计：当前筛选下的总运行 / 成功 / 失败 / 取消 / 成功率；
 * - 分页：服务端分页（page_size 固定 20），只读摘要列，不加载响应正文；
 * - 行操作：查看单场景执行详情、打开批次、勾选两条对比、失败已修复标记；
 * - 导出：当前筛选结果 CSV / JSON（响应正文不进入导出）。
 */
import { computed, onMounted, reactive, ref, watch } from 'vue'
import { open as openDialog } from '@tauri-apps/plugin-dialog'
import { useLocaleStore } from '@/stores/locale'
import { useWorkspaceStore } from '@/stores/workspace'
import { useIntegrationStore } from '@/domains/integration/stores/integration'
import { useTestSuitesStore } from '@/domains/integration/stores/testSuites'
import { useMiyoApi } from '@/composables/useMiyoApi'
import { useToast } from '@/composables/useToast'
import { errorText } from '@/utils/errorText'
import { formatDateTime } from '@/utils/dateTime'
import { formatDurationShort } from '@/utils/format'
import { folderPath } from '@/domains/integration/utils/folderTree'
import { failureKindKey } from '@/utils/failureAnalysis'
import { buildRunHistoryCsv, buildRunHistoryJson } from '@/utils/runHistoryExport'
import CustomSelect from '@/components/ui/CustomSelect.vue'
import EmptyState from '@/components/ui/EmptyState.vue'
import Icon from '@/components/ui/Icon.vue'
import IconButton from '@/components/ui/IconButton.vue'
import StatusBadge, { type StatusTone } from '@/components/ui/StatusBadge.vue'
import RunCompareModal from '@/domains/integration/components/integration/RunCompareModal.vue'
import type { RunHistoryPage, RunHistoryRow, RunHistoryTrendBucket } from '@/types/miyoApi.d'

const PAGE_SIZE = 20

/** 失败分类全集（与 miyo_test::failure 常量一致；展示走 failure.* 键）。 */
const FAILURE_KINDS = [
  'http_request',
  'http_status',
  'assertion',
  'extract',
  'script',
  'environment',
  'timeout',
  'other',
] as const

const t = useLocaleStore().t
const workspace = useWorkspaceStore()
const integration = useIntegrationStore()
const suites = useTestSuitesStore()
const api = useMiyoApi()
const toast = useToast()

const filters = reactive({
  scenarioId: null as string | null,
  folderId: null as string | null,
  suiteId: null as string | null,
  batchId: null as string | null,
  environmentId: null as string | null,
  status: null as string | null,
  failureKind: null as string | null,
  recovery: null as string | null,
  range: 'all' as 'all' | '24h' | '7d' | '30d' | 'custom',
  customFrom: '',
  customTo: '',
})

const page = ref(1)
const data = ref<RunHistoryPage | null>(null)
const trend = ref<RunHistoryTrendBucket[]>([])
const loading = ref(false)
const selected = ref<RunHistoryRow[]>([])
const compareOpen = ref(false)

const scenarioOptions = computed(() => [
  { value: '', label: t('history.all') },
  ...integration.libraryItems.map((s) => ({ value: s.id, label: s.name })),
])

const folderOptions = computed(() => [
  { value: '', label: t('history.all') },
  { value: '__none__', label: t('testSuite.uncategorized') },
  ...integration.folders.map((f) => ({
    value: f.id,
    label: folderPath(integration.folders, f.id) || f.name,
  })),
])

const suiteOptions = computed(() => [
  { value: '', label: t('history.all') },
  ...suites.suites.map((s) => ({ value: s.id, label: s.name })),
])

const batchOptions = computed(() => [
  { value: '', label: t('history.all') },
  ...suites.batches.map((b) => ({
    value: b.id,
    label: `${t('integration.navBatch', { id: b.id.slice(0, 8) })} · ${formatDateTime(b.created_at)}`,
  })),
])

const environmentOptions = computed(() => [
  { value: '', label: t('history.all') },
  ...workspace.environments.map((e) => ({ value: e.id, label: e.name })),
])

const statusOptions = computed(() => [
  { value: '', label: t('history.all') },
  { value: 'ok', label: t('integration.statusSuccess') },
  { value: 'fail', label: t('integration.statusFailed') },
  { value: 'cancelled', label: t('scenario.stepStatusCancelled') },
])

const failureKindOptions = computed(() => [
  { value: '', label: t('history.all') },
  ...FAILURE_KINDS.map((k) => ({ value: k, label: t(`failure.${k}`) })),
])

const recoveryOptions = computed(() => [
  { value: '', label: t('history.all') },
  { value: 'recovered', label: t('history.recovered') },
  { value: 'unrecovered', label: t('history.recoveryUnrecovered') },
])

const rangeOptions = computed(() => [
  { value: 'all', label: t('history.rangeAll') },
  { value: '24h', label: t('history.range24h') },
  { value: '7d', label: t('history.range7d') },
  { value: '30d', label: t('history.range30d') },
  { value: 'custom', label: t('history.rangeCustom') },
])

/** datetime-local 值（本地时区）→ RFC3339；空 / 非法输入返回 null。 */
function localInputToIso(value: string): string | null {
  if (!value) return null
  const d = new Date(value)
  return Number.isNaN(d.getTime()) ? null : d.toISOString()
}

/** 时间范围 → 起始时刻（RFC3339）。 */
const fromIso = computed(() => {
  const now = Date.now()
  const map = { '24h': 24, '7d': 24 * 7, '30d': 24 * 30 } as const
  if (filters.range === 'custom') return localInputToIso(filters.customFrom)
  if (filters.range === 'all') return null
  return new Date(now - map[filters.range] * 3600_000).toISOString()
})

/** 自定义结束时刻（预设范围不设上界）。 */
const toIso = computed(() => {
  if (filters.range === 'custom') return localInputToIso(filters.customTo)
  return null
})

/** 趋势窗口：跟随时间筛选；「全部时间」封顶最近 30 天（避免无限桶）。 */
const trendFromIso = computed(() => {
  if (filters.range === 'all') return new Date(Date.now() - 30 * 24 * 3600_000).toISOString()
  return fromIso.value
})

async function load(): Promise<void> {
  const projectId = integration.projectId
  if (!projectId) return
  selected.value = []
  loading.value = true
  const trendBucket = filters.range === '24h' ? 'hour' : 'day'
  try {
    const folderId = filters.folderId
    const args = {
      project_id: projectId,
      scenario_id: filters.scenarioId || null,
      folder_id: folderId && folderId !== '__none__' ? folderId : null,
      uncategorized: folderId === '__none__',
      suite_id: filters.suiteId || null,
      batch_id: filters.batchId || null,
      environment_id: filters.environmentId || null,
      status: filters.status || null,
      failure_kind: filters.failureKind || null,
      recovery: filters.recovery || null,
      to: toIso.value,
    }
    const [pageData, trendBuckets] = await Promise.all([
      api.listRunHistory({ ...args, from: fromIso.value, page: page.value, page_size: PAGE_SIZE }),
      // 趋势失败不影响列表（统计条已有兜底）。
      api
        .listRunHistoryTrend({ ...args, from: trendFromIso.value }, trendBucket)
        .catch(() => [] as RunHistoryTrendBucket[]),
    ])
    data.value = pageData
    trend.value = trendBuckets
  } catch (err) {
    toast.error(t('history.loadFail'), { message: errorText(err) })
    data.value = null
    trend.value = []
  } finally {
    loading.value = false
  }
}

function resetPageAndLoad(): void {
  if (page.value !== 1) page.value = 1
  else void load()
}

watch(
  [
    () => integration.projectId,
    () => filters.scenarioId,
    () => filters.folderId,
    () => filters.suiteId,
    () => filters.batchId,
    () => filters.environmentId,
    () => filters.status,
    () => filters.failureKind,
    () => filters.recovery,
    () => filters.range,
    () => filters.customFrom,
    () => filters.customTo,
  ],
  resetPageAndLoad,
)
watch(page, () => void load())

onMounted(async () => {
  void integration.refreshLibrary().catch(() => {})
  void suites.loadSuites().catch(() => {})
  void suites.refreshBatches().catch(() => {})
  await load()
})

const totalPages = computed(() => {
  const total = data.value?.total ?? 0
  return Math.max(1, Math.ceil(total / PAGE_SIZE))
})

const successRate = computed(() => {
  const d = data.value
  if (!d || d.total === 0) return '—'
  return `${Math.round((d.ok_count * 100) / d.total)}%`
})

function folderLabel(row: RunHistoryRow): string {
  if (!row.folder_id) return t('testSuite.uncategorized')
  return folderPath(integration.folders, row.folder_id) || row.folder_id.slice(0, 8)
}

function envLabel(id: string | null | undefined): string {
  if (!id) return '—'
  return workspace.environments.find((e) => e.id === id)?.name ?? id.slice(0, 8)
}

function triggerLabel(trigger: string): string {
  if (trigger === 'batch') return t('history.triggerBatch')
  if (trigger === 'matrix') return t('history.triggerMatrix')
  return t('history.triggerManual')
}

function statusTone(status: string): StatusTone {
  if (status === 'ok') return 'ok'
  if (status === 'fail') return 'fail'
  return 'cancel'
}

function statusLabel(status: string): string {
  if (status === 'ok') return t('integration.statusSuccess')
  if (status === 'fail') return t('integration.statusFailed')
  return t('scenario.stepStatusCancelled')
}

function openRun(row: RunHistoryRow): void {
  integration.openScenarioRun(row.scenario_id, row.id)
}

function openBatch(row: RunHistoryRow): void {
  if (row.batch_id) void suites.openBatch(row.batch_id)
}

/** 对比勾选：只允许同一场景的两条记录。 */
function toggleSelect(row: RunHistoryRow): void {
  const exists = selected.value.some((r) => r.id === row.id)
  if (exists) {
    selected.value = selected.value.filter((r) => r.id !== row.id)
    return
  }
  if (selected.value.length >= 2) {
    toast.info(t('history.compareNeedTwo'))
    return
  }
  if (selected.value[0] && selected.value[0].scenario_id !== row.scenario_id) {
    toast.info(t('history.compareNeedTwo'))
    return
  }
  selected.value = [...selected.value, row]
}

const canCompare = computed(
  () =>
    selected.value.length === 2 &&
    selected.value[0]!.scenario_id === selected.value[1]!.scenario_id,
)

function openCompare(): void {
  if (!canCompare.value) return
  compareOpen.value = true
}

const compareScenarioId = computed(() => selected.value[0]?.scenario_id ?? '')
const compareRunA = computed(() => selected.value[0]?.id ?? null)
const compareRunB = computed(() => selected.value[1]?.id ?? null)

function exportRows(format: 'csv' | 'json'): void {
  const rows = data.value?.rows ?? []
  if (!rows.length) {
    toast.warning(t('history.exportEmpty'))
    return
  }
  if (format === 'csv') {
    void saveTextFile(buildRunHistoryCsv(rows), 'run-history.csv')
  } else {
    void saveTextFile(buildRunHistoryJson(rows), 'run-history.json')
  }
}

/** 走系统目录选择 + 写文件（与场景报告导出一致，WKWebView 下可靠）。 */
async function saveTextFile(content: string, filename: string): Promise<void> {
  try {
    const dir = await openDialog({ directory: true, title: t('history.exportCsv') })
    if (!dir || Array.isArray(dir)) return
    const path = await api.joinPath(dir, filename)
    await api.writeTextFile(path, content)
    toast.success(t('history.exported'), { message: path })
  } catch (err) {
    toast.error(t('history.loadFail'), { message: errorText(err) })
  }
}

/** 失败分类（行内展示；仅在失败行有值）。 */
function failureLabel(kind: string | null | undefined): string {
  return kind ? t(failureKindKey(kind)) : ''
}

/** 失败步骤定位（行内展示：第 N 步 · 名称；旧数据缺位次时只显示名称）。 */
function failedStepLabel(row: RunHistoryRow): string {
  if (row.failed_step_index != null) {
    return t('history.failedStep', {
      index: row.failed_step_index + 1,
      name: row.failed_step_name ?? '',
    })
  }
  return t('failure.step', { name: row.failed_step_name ?? '' })
}

/** 趋势桶悬浮提示（日期 / 计数 / 成功率）。 */
function trendTip(b: RunHistoryTrendBucket): string {
  const rate = b.total ? Math.round((b.ok_count * 100) / b.total) : 0
  return [
    b.bucket,
    `${t('history.totalRuns')} ${b.total}`,
    `${t('integration.statusSuccess')} ${b.ok_count}`,
    `${t('integration.statusFailed')} ${b.fail_count}`,
    `${t('scenario.stepStatusCancelled')} ${b.cancelled_count}`,
    `${t('history.successRate')} ${rate}%`,
  ].join(' · ')
}

/** 趋势柱横轴标签：day = MM-DD；hour = HH:00。 */
function trendLabel(bucket: string): string {
  return bucket.includes(' ') ? bucket.slice(6, 11) : bucket.slice(5)
}

/** 分段占比（成功 / 失败 / 取消，堆叠 100%）。 */
function segPct(n: number, total: number): string {
  if (!total) return '0%'
  return `${Math.round((n * 100) / total)}%`
}
</script>

<template>
  <div class="hist-root">
    <header class="hist-head">
      <div class="hist-titles">
        <h2 class="hist-title">{{ t('history.title') }}</h2>
        <p class="hist-subtitle">{{ t('history.subtitle') }}</p>
      </div>
      <div class="hist-actions">
        <button
          class="miyo-btn miyo-btn-sm"
          type="button"
          :disabled="!canCompare"
          @click="openCompare"
        >
          {{ t('history.compare') }}
        </button>
        <button class="miyo-btn miyo-btn-sm" type="button" @click="exportRows('csv')">
          <Icon name="download" :size="12" /> {{ t('history.exportCsv') }}
        </button>
        <button class="miyo-btn miyo-btn-sm" type="button" @click="exportRows('json')">
          <Icon name="download" :size="12" /> {{ t('history.exportJson') }}
        </button>
      </div>
    </header>

    <!-- 筛选 -->
    <div class="hist-filters">
      <label class="hist-filter">
        <span>{{ t('history.filterScenario') }}</span>
        <CustomSelect v-model="filters.scenarioId" :options="scenarioOptions" size="sm" />
      </label>
      <label class="hist-filter">
        <span>{{ t('history.filterFolder') }}</span>
        <CustomSelect v-model="filters.folderId" :options="folderOptions" size="sm" />
      </label>
      <label class="hist-filter">
        <span>{{ t('history.filterSuite') }}</span>
        <CustomSelect v-model="filters.suiteId" :options="suiteOptions" size="sm" />
      </label>
      <label class="hist-filter">
        <span>{{ t('history.filterBatch') }}</span>
        <CustomSelect v-model="filters.batchId" :options="batchOptions" size="sm" />
      </label>
      <label class="hist-filter">
        <span>{{ t('history.filterEnvironment') }}</span>
        <CustomSelect v-model="filters.environmentId" :options="environmentOptions" size="sm" />
      </label>
      <label class="hist-filter hist-filter-narrow">
        <span>{{ t('history.filterStatus') }}</span>
        <CustomSelect v-model="filters.status" :options="statusOptions" size="sm" />
      </label>
      <label class="hist-filter hist-filter-narrow">
        <span>{{ t('history.filterFailure') }}</span>
        <CustomSelect v-model="filters.failureKind" :options="failureKindOptions" size="sm" />
      </label>
      <label class="hist-filter hist-filter-narrow">
        <span>{{ t('history.filterRecovery') }}</span>
        <CustomSelect v-model="filters.recovery" :options="recoveryOptions" size="sm" />
      </label>
      <label class="hist-filter hist-filter-narrow">
        <span>{{ t('history.filterTime') }}</span>
        <CustomSelect v-model="filters.range" :options="rangeOptions" size="sm" />
      </label>
      <label v-if="filters.range === 'custom'" class="hist-filter">
        <span>{{ t('history.customRange') }}</span>
        <span class="hist-custom-range">
          <input
            v-model="filters.customFrom"
            type="datetime-local"
            class="hist-datetime"
            :aria-label="t('history.customRangeStart')"
          >
          <span class="hist-datetime-sep">–</span>
          <input
            v-model="filters.customTo"
            type="datetime-local"
            class="hist-datetime"
            :aria-label="t('history.customRangeEnd')"
          >
        </span>
      </label>
    </div>

    <!-- 统计 -->
    <div class="hist-stats">
      <div class="hist-stat">
        <span class="hist-stat-value">{{ data?.total ?? 0 }}</span>
        <span class="hist-stat-label">{{ t('history.totalRuns') }}</span>
      </div>
      <div class="hist-stat ok">
        <span class="hist-stat-value">{{ data?.ok_count ?? 0 }}</span>
        <span class="hist-stat-label">{{ t('integration.statusSuccess') }}</span>
      </div>
      <div class="hist-stat fail">
        <span class="hist-stat-value">{{ data?.fail_count ?? 0 }}</span>
        <span class="hist-stat-label">{{ t('integration.statusFailed') }}</span>
      </div>
      <div class="hist-stat cancel">
        <span class="hist-stat-value">{{ data?.cancelled_count ?? 0 }}</span>
        <span class="hist-stat-label">{{ t('scenario.stepStatusCancelled') }}</span>
      </div>
      <div class="hist-stat accent">
        <span class="hist-stat-value">{{ successRate }}</span>
        <span class="hist-stat-label">{{ t('history.successRate') }}</span>
      </div>
    </div>

    <!-- 成功率趋势（按筛选口径分桶；day = MM-DD / hour = HH:00） -->
    <div v-if="trend.length" class="hist-trend">
      <span class="hist-trend-title">{{ t('history.trendTitle') }}</span>
      <div class="hist-trend-bars">
        <div v-for="b in trend" :key="b.bucket" class="hist-trend-col" :title="trendTip(b)">
          <div class="hist-trend-stack">
            <div class="hist-trend-seg ok" :style="{ height: segPct(b.ok_count, b.total) }"></div>
            <div
              class="hist-trend-seg fail"
              :style="{ height: segPct(b.fail_count, b.total) }"
            ></div>
            <div
              class="hist-trend-seg cancel"
              :style="{ height: segPct(b.cancelled_count, b.total) }"
            ></div>
          </div>
          <span class="hist-trend-label">{{ trendLabel(b.bucket) }}</span>
        </div>
      </div>
    </div>

    <!-- 列表 -->
    <div class="hist-table-wrap">
      <div class="hist-row hist-head-row">
        <span class="c-check"></span>
        <span class="c-scenario">{{ t('history.colScenario') }}</span>
        <span class="c-folder">{{ t('history.colFolder') }}</span>
        <span class="c-env">{{ t('history.colEnvironment') }}</span>
        <span class="c-status">{{ t('history.colStatus') }}</span>
        <span class="c-duration">{{ t('history.colDuration') }}</span>
        <span class="c-started">{{ t('history.colStarted') }}</span>
        <span class="c-finished">{{ t('history.colFinished') }}</span>
        <span class="c-trigger">{{ t('history.colTrigger') }}</span>
        <span class="c-batch">{{ t('history.colBatch') }}</span>
        <span class="c-tools"></span>
      </div>

      <EmptyState v-if="!loading && !data?.rows.length" icon="history" :title="t('history.emptyRuns')" compact />
      <div
        v-for="row in data?.rows ?? []"
        v-else
        :key="row.id"
        class="hist-row"
        :class="{ checked: selected.some((r) => r.id === row.id) }"
        role="button"
        tabindex="0"
        @click="openRun(row)"
        @keydown.enter="openRun(row)"
      >
        <span class="c-check" @click.stop>
          <input
            type="checkbox"
            :checked="selected.some((r) => r.id === row.id)"
            :aria-label="row.scenario_name"
            @change="toggleSelect(row)"
          >
        </span>
        <span class="c-scenario" :title="row.scenario_name">{{ row.scenario_name }}</span>
        <span class="c-folder" :title="folderLabel(row)">{{ folderLabel(row) }}</span>
        <span class="c-env">{{ envLabel(row.environment_id) }}</span>
        <span class="c-status">
          <StatusBadge :tone="statusTone(row.status)" :label="statusLabel(row.status)" />
          <span v-if="row.recovered" class="hist-fixed">{{ t('history.recovered') }}</span>
          <span v-if="row.failure_kind" class="hist-kind" :title="failureLabel(row.failure_kind)">
            {{ failureLabel(row.failure_kind) }}
          </span>
          <span
            v-if="row.failed_step_name"
            class="hist-step"
            :title="failedStepLabel(row)"
          >
            {{ failedStepLabel(row) }}
          </span>
        </span>
        <span class="c-duration num">
          {{ row.duration_ms != null ? formatDurationShort(row.duration_ms) : '—' }}
        </span>
        <span class="c-started">
          {{ row.started_at ? formatDateTime(row.started_at) : '—' }}
        </span>
        <span class="c-finished">{{ formatDateTime(row.finished_at) }}</span>
        <span class="c-trigger">{{ triggerLabel(row.trigger) }}</span>
        <span class="c-batch">
          <button
            v-if="row.batch_id"
            type="button"
            class="hist-batch-link"
            :title="t('history.openBatch')"
            @click.stop="openBatch(row)"
          >
            #{{ row.batch_id.slice(0, 8) }}
          </button>
          <span v-else>—</span>
        </span>
        <span class="c-tools" @click.stop>
          <IconButton
            name="arrow-up-right"
            :size="13"
            :title="t('history.openRun')"
            @click="openRun(row)"
          />
        </span>
      </div>
    </div>

    <!-- 分页 -->
    <footer class="hist-pager">
      <span class="hist-page-info">
        {{ t('history.pageInfo', { page: data?.page ?? 1, pages: totalPages, total: data?.total ?? 0 }) }}
      </span>
      <button
        class="miyo-btn miyo-btn-sm"
        type="button"
        :disabled="page <= 1 || loading"
        @click="page -= 1"
      >
        {{ t('history.prev') }}
      </button>
      <button
        class="miyo-btn miyo-btn-sm"
        type="button"
        :disabled="page >= totalPages || loading"
        @click="page += 1"
      >
        {{ t('history.next') }}
      </button>
    </footer>

    <RunCompareModal
      v-if="compareOpen"
      v-model:open="compareOpen"
      :scenario-id="compareScenarioId"
      :initial-run-a="compareRunA"
      :initial-run-b="compareRunB"
    />
  </div>
</template>

<style scoped>
.hist-root {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding: 16px 18px;
  overflow: hidden;
}

.hist-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
}

.hist-title {
  margin: 0;
  font-size: var(--fs-md);
  font-weight: 600;
  color: var(--text-1);
}

.hist-subtitle {
  margin: 2px 0 0;
  font-size: var(--fs-xs);
  color: var(--text-3);
}

.hist-actions {
  display: flex;
  align-items: center;
  gap: 6px;
  flex: none;
}

.hist-filters {
  display: flex;
  flex-wrap: wrap;
  gap: 10px;
}

.hist-filter {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 150px;
  font-size: var(--fs-xxs);
  color: var(--text-3);
}

.hist-filter-narrow {
  min-width: 120px;
}

.hist-stats {
  display: flex;
  flex-wrap: wrap;
  gap: 10px;
}

.hist-stat {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 96px;
  padding: 8px 12px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-panel);
}

.hist-stat-value {
  font-size: var(--fs-md);
  font-weight: 600;
  font-family: var(--font-mono);
  color: var(--text-1);
}

.hist-stat.ok .hist-stat-value {
  color: var(--success);
}

.hist-stat.fail .hist-stat-value {
  color: var(--danger);
}

.hist-stat.cancel .hist-stat-value {
  color: var(--warning);
}

.hist-stat.accent .hist-stat-value {
  color: var(--accent);
}

.hist-stat-label {
  font-size: var(--fs-xxs);
  color: var(--text-3);
}

.hist-trend {
  display: flex;
  align-items: flex-end;
  gap: 14px;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-panel);
}

.hist-trend-title {
  flex: none;
  font-size: var(--fs-xxs);
  color: var(--text-3);
  padding-bottom: 12px;
}

.hist-trend-bars {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: flex-end;
  gap: 3px;
  overflow-x: auto;
}

.hist-trend-col {
  flex: none;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 3px;
  min-width: 14px;
}

.hist-trend-stack {
  display: flex;
  flex-direction: column;
  justify-content: flex-end;
  width: 14px;
  height: 56px;
  border-radius: var(--radius-sm);
  overflow: hidden;
  background: var(--bg-hover);
}

.hist-trend-seg {
  width: 100%;
  min-height: 0;
}

.hist-trend-seg.ok {
  background: var(--success);
}

.hist-trend-seg.fail {
  background: var(--danger);
}

.hist-trend-seg.cancel {
  background: var(--warning);
}

.hist-trend-label {
  font-size: var(--fs-2xxs);
  font-family: var(--font-mono);
  color: var(--text-3);
  white-space: nowrap;
}

.hist-table-wrap {
  flex: 1;
  min-height: 0;
  overflow: auto;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-panel);
}

.hist-row {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 7px 10px;
  border-bottom: 1px solid var(--border);
  font-size: var(--fs-xxs);
  color: var(--text-2);
  cursor: pointer;
  min-width: 980px;
}

.hist-row:last-child {
  border-bottom: none;
}

.hist-row:hover {
  background: var(--bg-hover);
}

.hist-row.checked {
  background: var(--accent-tint);
}

.hist-head-row {
  position: sticky;
  top: 0;
  z-index: 1;
  background: var(--bg-elevated);
  color: var(--text-3);
  font-weight: 600;
  cursor: default;
}

.c-check {
  flex: none;
  width: 20px;
  display: flex;
  justify-content: center;
}

.c-check input {
  accent-color: var(--accent);
}

.c-scenario {
  flex: 1 1 160px;
  min-width: 120px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text-1);
}

.c-folder {
  flex: 0 1 110px;
  min-width: 80px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.c-env {
  flex: 0 0 100px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.c-status {
  flex: 0 0 auto;
  display: inline-flex;
  align-items: center;
  gap: 5px;
}

.hist-fixed {
  font-size: var(--fs-2xxs);
  padding: 0 5px;
  border-radius: var(--radius-pill);
  background: var(--success-tint);
  color: var(--success);
}

.hist-kind {
  font-size: var(--fs-2xxs);
  color: var(--text-3);
}

.hist-step {
  font-size: var(--fs-2xxs);
  color: var(--danger);
  max-width: 160px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.hist-custom-range {
  display: flex;
  align-items: center;
  gap: 4px;
}

.hist-datetime {
  min-width: 0;
  padding: 3px 6px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-panel);
  color: var(--text-1);
  font-size: var(--fs-xxs);
  font-family: var(--font-mono);
}

.hist-datetime:focus {
  outline: none;
  border-color: var(--accent);
}

.hist-datetime-sep {
  color: var(--text-3);
}

.c-duration {
  flex: 0 0 70px;
  text-align: right;
}

.c-started,
.c-finished {
  flex: 0 0 130px;
}

.c-trigger {
  flex: 0 0 60px;
}

.c-batch {
  flex: 0 0 80px;
}

.hist-batch-link {
  padding: 0;
  border: none;
  background: transparent;
  color: var(--accent);
  font-size: var(--fs-xxs);
  font-family: var(--font-mono);
  cursor: pointer;
}

.c-tools {
  flex: none;
  width: 24px;
}

.hist-pager {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
}

.hist-page-info {
  margin-right: auto;
  font-size: var(--fs-xxs);
  color: var(--text-3);
}
</style>