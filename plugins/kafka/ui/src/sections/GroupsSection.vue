<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import EmptyPanel from '../components/EmptyPanel.vue'
import AppSelect, { type AppSelectOption } from '../components/AppSelect.vue'
import StatePanel from '../components/StatePanel.vue'
import SectionHeader from '../components/SectionHeader.vue'
import {
  activeConnection,
  activeConnectionId,
  connectionConfigs,
  connectionErrorMessage,
  loadConnections,
  selectActiveConnection,
} from '../connections'
import {
  groupList,
  groupListError as listError,
  groupListLoading,
  loadGroupList,
} from '../clusterSnapshot'
import {
  emptyGroupSummary,
  getCachedGroupOverview,
  getConsumerGroupDetail,
  getConsumerGroupOverviewBatch,
  groupPartitionKey,
  groupStateClass,
  groupTypeLabel,
  partitionLabel,
  progressPercent,
  GROUP_OVERVIEW_BATCH_SIZE,
  GROUP_OVERVIEW_CONCURRENCY,
  type ConsumerGroupDetailResult,
  type ConsumerGroupLagSummary,
  type ConsumerGroupOffset,
} from '../groups'
import {
  GROUP_LIST_PAGE_SIZE,
  filterGroupListRows,
  paginateGroupRows,
  sortGroupListRows,
  type GroupListSort,
} from '../groupLoading'
import { analyzeLagTrend, diagnoseGroup, recordLagSamples, type LagSample } from '../groupDiagnostics'
import { GROUP_STATES, recordRecentGroup, type GroupStateFilter } from '../resourcePrefs'
import { copyToClipboard } from '../clipboard'
import type { LagChartPoint } from '../lagTrend'
import {
  ABNORMAL_GROWTH_PER_MIN,
  buildLagChartPoints,
  clearLagHistory,
  formatBytes,
  formatDelta,
  formatGrowth,
  getLagHistory,
  LAG_INTERVAL_OPTIONS,
  LAG_RANGE_OPTIONS,
  sampleLagNow,
  watchLagHistory,
  type LagHistoryGetData,
  type LagHistoryGroupData,
} from '../lagHistory'

type DetailTab = 'detail' | 'trend'
type PartitionSort = 'topic' | 'lag-desc'

const props = defineProps<{
  /** 外部直达指定 Group 详情（命令面板 / Topic 消费者视图）。 */
  focusGroupId?: string
}>()

const emit = defineEmits<{
  (event: 'open-topic', topic: string): void
  (
    event: 'open-topic-messages',
    payload: {
      topic: string
      partition: number
      offsetMode: 'latest' | 'earliest' | 'offset'
      startOffset?: number | null
    },
  ): void
  (event: 'open-topic-consumers', payload: { topic: string; partition: number }): void
}>()

const PARTITION_PAGE_SIZE = 50

// ---------- 列表状态 ----------
const groupSearch = ref('')
const stateFilter = ref<GroupStateFilter[]>([])
const sortMode = ref<GroupListSort>('name')
const page = ref(1)
const overviewById = ref<Map<string, ConsumerGroupLagSummary>>(new Map())
const overviewLoading = ref(false)
const overviewError = ref('')
const overviewProgress = ref({ loaded: 0, total: 0, failed: 0, active: false, all: false })
const groupsError = ref('')
const lastLoadedAt = ref<number | null>(null)
const notice = ref('')
let noticeTimer: number | undefined
let pageAbort: AbortController | null = null
let allAbort: AbortController | null = null
let overviewSeq = 0

// ---------- 详情状态 ----------
const selectedGroupId = ref('')
const detail = ref<ConsumerGroupDetailResult | null>(null)
const detailLoading = ref(false)
const detailError = ref('')
const detailTab = ref<DetailTab>('detail')
const partitionTopic = ref('')
const partitionSearch = ref('')
const onlyProblemPartitions = ref(false)
const partitionSort = ref<PartitionSort>('topic')
const partitionPage = ref(1)
let detailSeq = 0

// ---------- 诊断 / 趋势（只读采样，不写入 Kafka） ----------
const lagHistory = new Map<string, LagSample[]>()
const sampleVersion = ref(0)
let lastSampleQueryAt = 0
let lastSampleConnection = ''
const trendRangeMs = ref<number>(60 * 60 * 1000)
const trendData = ref<LagHistoryGetData | null>(null)
const trendLoading = ref(false)
const trendError = ref('')
const trendNotice = ref('')
const trendActionLoading = ref(false)
const trendSettingsOpen = ref(false)
const trendIntervalMs = ref(30_000)
let trendSeq = 0
let trendPollTimer: number | null = null
let disposed = false

const isConnected = computed(() => activeConnection.value?.runtime?.state === 'connected')
const connectionState = computed(() => activeConnection.value?.runtime?.state ?? 'disconnected')

/** 轻量列表 + 已加载概览合并；未加载概览的行保持 overview_missing=true，不伪造 0。 */
const allRows = computed<ConsumerGroupLagSummary[]>(() => {
  const list = groupList.value?.groups ?? []
  const cache = overviewById.value
  return list.map((summary) => {
    const overview = cache.get(summary.group_id)
    if (!overview) return emptyGroupSummary(summary, null)
    return {
      ...overview,
      state: summary.state || overview.state,
      simple_consumer_group: summary.simple_consumer_group,
      group_type: summary.group_type || overview.group_type,
    }
  })
})

const filteredRows = computed(() =>
  sortGroupListRows(
    filterGroupListRows(allRows.value, {
      query: groupSearch.value,
      states: stateFilter.value,
      sort: sortMode.value,
    }),
    sortMode.value,
  ),
)

const paged = computed(() =>
  paginateGroupRows(filteredRows.value, page.value, GROUP_LIST_PAGE_SIZE),
)

const loadedOverviewCount = computed(
  () => allRows.value.filter((row) => !row.overview_missing).length,
)
const failedOverviewRows = computed(() => filteredRows.value.filter((row) => Boolean(row.error)))
const hasListFilters = computed(
  () =>
    !!groupSearch.value.trim() ||
    stateFilter.value.length > 0 ||
    sortMode.value !== 'name',
)
const needsGlobalSortLoad = computed(
  () =>
    (sortMode.value === 'lag-desc' || sortMode.value === 'lag-asc' || sortMode.value === 'members-desc') &&
    filteredRows.value.some((row) => row.overview_missing || row.error) &&
    !overviewProgress.value.all,
)

/** 按 Lag / 成员数排序依据真实已加载概览（严谨标注覆盖范围，不猜测未加载数据）。 */
const sortedByLoadedCount = computed(
  () => filteredRows.value.filter((row) => !row.overview_missing && !row.error).length,
)

function formatNumber(value?: number | null): string {
  if (value === null || value === undefined || !Number.isFinite(value)) return '—'
  return value.toLocaleString()
}

function formatTime(ms?: number | null): string {
  if (!ms) return '—'
  try {
    return new Date(ms).toLocaleString()
  } catch {
    return String(ms)
  }
}

function formatPercent(value?: number | null): string {
  if (value === null || value === undefined || !Number.isFinite(value)) return '—'
  return `${value.toFixed(1)}%`
}

function statusLabel(state: string): string {
  if (state === 'connected') return '已连接'
  if (state === 'error') return '连接失败'
  return '未连接'
}

function stateClass(state: string): string {
  return groupStateClass(state)
}

function stateText(state: string): string {
  return state || 'Unknown'
}

function typeText(type: string): string {
  return groupTypeLabel(type)
}

function stateFilterLabel(state: GroupStateFilter): string {
  switch (state) {
    case 'stable':
      return 'Stable'
    case 'empty':
      return 'Empty'
    case 'preparingrebalance':
      return 'PreparingRebalance'
    case 'completingrebalance':
      return 'CompletingRebalance'
    case 'dead':
      return 'Dead'
  }
}

function showNotice(message: string): void {
  notice.value = message
  if (noticeTimer) window.clearTimeout(noticeTimer)
  noticeTimer = window.setTimeout(() => {
    if (notice.value === message) notice.value = ''
  }, 2600)
}

async function copyValue(value: string | number | null | undefined, label: string): Promise<void> {
  if (value === null || value === undefined || value === '') return
  const ok = await copyToClipboard(String(value))
  showNotice(ok ? `已复制${label}：${value}` : `复制${label}失败，请手动选择文本`)
}

function toggleState(state: GroupStateFilter): void {
  const next = stateFilter.value.includes(state)
    ? stateFilter.value.filter((item) => item !== state)
    : [...stateFilter.value, state]
  stateFilter.value = GROUP_STATES.filter((item) => next.includes(item))
  page.value = 1
}

function clearFilters(): void {
  groupSearch.value = ''
  stateFilter.value = []
  sortMode.value = 'name'
  page.value = 1
}

function onClusterChange(value: string | number): void {
  if (overviewLoading.value || detailLoading.value) return
  selectActiveConnection(String(value))
}

function changePage(next: number): void {
  page.value = Math.min(paged.value.pageCount, Math.max(1, next))
}

function mergeOverviews(rows: readonly ConsumerGroupLagSummary[], queriedAtMs: number): void {
  const next = new Map(overviewById.value)
  for (const row of rows) next.set(row.group_id, row)
  overviewById.value = next
  recordOverviewSamples(rows, queriedAtMs)
}

function recordOverviewSamples(rows: readonly ConsumerGroupLagSummary[], queriedAtMs: number): void {
  const connectionId = activeConnectionId.value
  if (!connectionId || disposed || overviewProgress.value.active) return
  if (lastSampleConnection === connectionId && lastSampleQueryAt === queriedAtMs) return
  const valid = rows.filter((row) => !row.error && !row.overview_missing)
  if (!valid.length) return
  lastSampleConnection = connectionId
  lastSampleQueryAt = queriedAtMs
  recordLagSamples(lagHistory, connectionId, valid, queriedAtMs)
  sampleVersion.value += 1
}

function abortPageOverview(): void {
  pageAbort?.abort()
  pageAbort = null
}

function abortAllOverview(): void {
  allAbort?.abort()
  allAbort = null
}

/** 仅加载当前页 50 个 Group 的概览：1~2 次批量 IPC，缓存命中则不发请求。 */
async function loadPageOverview(force = false): Promise<void> {
  const connectionId = activeConnectionId.value
  if (!isConnected.value || !connectionId || disposed) return
  const ids = paged.value.items.map((row) => row.group_id)
  if (!ids.length) return
  const seq = ++overviewSeq
  abortPageOverview()
  const controller = new AbortController()
  pageAbort = controller
  overviewLoading.value = true
  overviewError.value = ''
  try {
    const result = await getConsumerGroupOverviewBatch(connectionId, ids, {
      force,
      signal: controller.signal,
      batchSize: GROUP_OVERVIEW_BATCH_SIZE,
      concurrency: GROUP_OVERVIEW_CONCURRENCY,
    })
    if (seq !== overviewSeq || disposed) return
    mergeOverviews(result.groups, result.queried_at_ms)
    if (result.failed_group_count) {
      overviewError.value = `本页 ${result.failed_group_count} 个 Group 概览查询失败，其余数据已保留；可单独重试失败项。`
    }
  } finally {
    if (seq === overviewSeq) {
      overviewLoading.value = false
      if (pageAbort === controller) pageAbort = null
    }
  }
}

/** 渐进补全当前筛选结果的概览（全局 Lag / 成员排序按需启用，可随时取消）。 */
async function loadAllOverview(): Promise<void> {
  const connectionId = activeConnectionId.value
  if (!isConnected.value || !connectionId || disposed || overviewProgress.value.active) return
  const ids = filteredRows.value
    .filter((row) => row.overview_missing || row.error)
    .map((row) => row.group_id)
  if (!ids.length) {
    overviewProgress.value = { loaded: filteredRows.value.length, total: filteredRows.value.length, failed: 0, active: false, all: true }
    return
  }
  const seq = ++overviewSeq
  abortPageOverview()
  abortAllOverview()
  const controller = new AbortController()
  allAbort = controller
  const chunkSize = GROUP_OVERVIEW_BATCH_SIZE * 2
  overviewLoading.value = true
  overviewError.value = ''
  overviewProgress.value = { loaded: 0, total: ids.length, failed: 0, active: true, all: false }
  let done = 0
  let failed = 0
  try {
    for (let index = 0; index < ids.length; index += chunkSize) {
      if (seq !== overviewSeq || disposed || controller.signal.aborted) return
      const chunk = ids.slice(index, index + chunkSize)
      const result = await getConsumerGroupOverviewBatch(connectionId, chunk, {
        signal: controller.signal,
        batchSize: GROUP_OVERVIEW_BATCH_SIZE,
        concurrency: GROUP_OVERVIEW_CONCURRENCY,
      })
      if (seq !== overviewSeq || disposed) return
      mergeOverviews(result.groups, result.queried_at_ms)
      done += chunk.length
      failed += result.failed_group_count ?? 0
      overviewProgress.value = { loaded: done, total: ids.length, failed, active: true, all: false }
      if (result.failed_group_count) {
        overviewError.value = `已有 ${failed} 个 Group 概览失败，其余数据已保留；可重试失败项。`
      }
    }
    if (seq === overviewSeq) {
      const remaining = allRows.value.filter((row) => row.overview_missing || row.error).length
      overviewProgress.value = { loaded: done, total: ids.length, failed, active: false, all: remaining === 0 }
    }
  } finally {
    if (seq === overviewSeq) {
      overviewLoading.value = false
      if (allAbort === controller) allAbort = null
    }
  }
}

function cancelAllOverview(): void {
  abortAllOverview()
  overviewProgress.value = { ...overviewProgress.value, active: false }
  overviewLoading.value = false
}

async function retryOverviewGroup(groupId: string): Promise<void> {
  const connectionId = activeConnectionId.value
  if (!isConnected.value || !connectionId) return
  const result = await getConsumerGroupOverviewBatch(connectionId, [groupId], {
    force: true,
    batchSize: GROUP_OVERVIEW_BATCH_SIZE,
  })
  mergeOverviews(result.groups, result.queried_at_ms)
  if (result.failed_group_count) {
    overviewError.value = `Group「${groupId}」概览重试失败：${result.groups[0]?.error ?? '未知错误'}`
  } else if (!failedOverviewRows.value.length) {
    overviewError.value = ''
  }
}

async function retryFailedOverview(): Promise<void> {
  const connectionId = activeConnectionId.value
  if (!isConnected.value || !connectionId) return
  const ids = failedOverviewRows.value.map((row) => row.group_id)
  if (!ids.length) return
  const result = await getConsumerGroupOverviewBatch(connectionId, ids, {
    force: true,
    batchSize: GROUP_OVERVIEW_BATCH_SIZE,
    concurrency: GROUP_OVERVIEW_CONCURRENCY,
  })
  mergeOverviews(result.groups, result.queried_at_ms)
  if (!result.failed_group_count) overviewError.value = ''
  else overviewError.value = `重试后仍有 ${result.failed_group_count} 个 Group 概览失败。`
}

async function loadGroups(force = false): Promise<void> {
  if (!isConnected.value || !activeConnectionId.value) return
  try {
    await loadGroupList(activeConnectionId.value, { force })
    groupsError.value = groupListErrorText()
    if (groupList.value?.queried_at_ms) lastLoadedAt.value = groupList.value.queried_at_ms
  } catch (err) {
    groupsError.value = connectionErrorMessage(err)
  }
}

function groupListErrorText(): string {
  // groupListError 由 clusterSnapshot 写入，这里直接读取以保持单一来源。
  return listError.value
}

async function refreshAll(): Promise<void> {
  if (!isConnected.value) return
  await loadConnections({ silent: true })
  if (isConnected.value) {
    await loadGroups(true)
    await loadPageOverview(true)
    if (selectedGroupId.value) await loadDetail(selectedGroupId.value, true)
  }
}

function resetState(): void {
  overviewSeq += 1
  detailSeq += 1
  trendSeq += 1
  abortPageOverview()
  abortAllOverview()
  stopTrendPolling()
  clearFilters()
  overviewById.value = new Map()
  overviewLoading.value = false
  overviewError.value = ''
  overviewProgress.value = { loaded: 0, total: 0, failed: 0, active: false, all: false }
  groupsError.value = ''
  lastLoadedAt.value = null
  lastSampleConnection = ''
  lastSampleQueryAt = 0
  selectedGroupId.value = ''
  detail.value = null
  detailLoading.value = false
  detailError.value = ''
  detailTab.value = 'detail'
  clearPartitionFilters()
  trendData.value = null
  trendError.value = ''
  trendNotice.value = ''
  trendSettingsOpen.value = false
}

// ---------- 详情工作区 ----------
const detailTopics = computed<string[]>(() => {
  const value = detail.value
  if (!value) return []
  const set = new Set<string>()
  for (const offset of value.offsets) set.add(offset.topic)
  for (const member of value.members) {
    for (const assigned of member.assigned_partitions) set.add(assigned.topic)
  }
  return Array.from(set).sort((a, b) => a.localeCompare(b))
})

const clusterSelectOptions = computed<AppSelectOption[]>(() => [
  { label: '选择集群', value: '', disabled: true },
  ...connectionConfigs.value.map((connection) => ({
    label: `${connection.name}（${statusLabel(connection.runtime?.state ?? 'disconnected')}）`,
    value: connection.connection_id,
  })),
])

const partitionTopicOptions = computed<AppSelectOption[]>(() => [
  { label: '全部 Topic', value: '' },
  ...detailTopics.value.map((topic) => ({ label: topic, value: topic })),
])

const partitionSortOptions: AppSelectOption[] = [
  { label: 'Topic / Partition', value: 'topic' },
  { label: 'Lag 高 → 低', value: 'lag-desc' },
]

const lagIntervalOptions = computed<AppSelectOption[]>(() =>
  LAG_INTERVAL_OPTIONS.map((option) => ({ label: option.label, value: option.value })),
)

const groupSortOptions: AppSelectOption[] = [
  { label: 'Group ID', value: 'name' },
  { label: 'Total Lag 高 → 低', value: 'lag-desc' },
  { label: 'Total Lag 低 → 高', value: 'lag-asc' },
  { label: '成员数 多 → 少', value: 'members-desc' },
]

const detailSummary = computed<ConsumerGroupLagSummary | null>(() => {
  const value = detail.value
  if (!value) return null
  return {
    group_id: value.group_id,
    state: value.state,
    simple_consumer_group: value.simple_consumer_group,
    group_type: value.group_type,
    member_count: value.summary.member_count,
    topic_count: detailTopics.value.length,
    topics: detailTopics.value,
    partition_count: value.summary.partition_count,
    assigned_partition_count: value.summary.assigned_partition_count,
    committed_partition_count: value.summary.committed_partition_count,
    lag_known_partition_count: value.offsets.filter((offset) => typeof offset.lag === 'number').length,
    unassigned_partition_count: value.offsets.filter((offset) => !offset.assigned).length,
    lagging_partition_count: value.offsets.filter((offset) => (offset.lag ?? 0) > 0).length,
    total_committed_offset: value.summary.total_committed_offset,
    total_log_end_offset: value.summary.total_log_end_offset,
    total_lag: value.summary.total_lag,
    max_lag: value.offsets.reduce((max, offset) => Math.max(max, offset.lag ?? 0), 0),
    error: null,
  }
})

const detailDiagnostics = computed(() => {
  const summary = detailSummary.value
  if (!summary) return null
  const history = lagHistory.get(`${activeConnectionId.value}::${summary.group_id}`) ?? []
  return diagnoseGroup(summary, history)
})

const detailLagTrend = computed(() =>
  detailDiagnostics.value ? detailDiagnostics.value.lagTrend : analyzeLagTrend([]),
)

const partitionMemberMap = computed(() => {
  const map = new Map<string, { client_id: string; member_id: string; client_host: string }>()
  for (const member of detail.value?.members ?? []) {
    for (const assigned of member.assigned_partitions) {
      map.set(groupPartitionKey(assigned.topic, assigned.partition), {
        client_id: member.client_id,
        member_id: member.member_id,
        client_host: member.client_host,
      })
    }
  }
  return map
})

const filteredOffsets = computed(() => {
  const offsets = detail.value?.offsets ?? []
  const query = partitionSearch.value.trim().toLowerCase()
  return offsets
    .filter((offset) => {
      if (partitionTopic.value && offset.topic !== partitionTopic.value) return false
      if (onlyProblemPartitions.value) {
        const problem =
          !offset.assigned ||
          (offset.lag ?? 0) > 0 ||
          !!offset.error ||
          offset.committed_offset === null ||
          offset.committed_offset === undefined
        if (!problem) return false
      }
      if (!query) return true
      return (
        offset.topic.toLowerCase().includes(query) ||
        String(offset.partition).includes(query) ||
        (offset.error ?? '').toLowerCase().includes(query)
      )
    })
    .slice()
    .sort((a, b) => {
      if (partitionSort.value === 'lag-desc') {
        return (b.lag ?? -1) - (a.lag ?? -1) || a.topic.localeCompare(b.topic) || a.partition - b.partition
      }
      return a.topic.localeCompare(b.topic) || a.partition - b.partition
    })
})

const partitionPageCount = computed(() =>
  Math.max(1, Math.ceil(filteredOffsets.value.length / PARTITION_PAGE_SIZE)),
)
const pagedOffsets = computed(() => {
  const start = (partitionPage.value - 1) * PARTITION_PAGE_SIZE
  return filteredOffsets.value.slice(start, start + PARTITION_PAGE_SIZE)
})

function clearPartitionFilters(): void {
  partitionTopic.value = ''
  partitionSearch.value = ''
  onlyProblemPartitions.value = false
  partitionSort.value = 'topic'
  partitionPage.value = 1
}

async function loadDetail(groupId: string, force = false): Promise<void> {
  const connectionId = activeConnectionId.value
  if (!isConnected.value || !connectionId || !groupId) return
  const seq = ++detailSeq
  if (selectedGroupId.value !== groupId) {
    detailTab.value = 'detail'
    clearPartitionFilters()
  }
  selectedGroupId.value = groupId
  recordRecentGroup(connectionId, groupId)
  detailLoading.value = true
  detailError.value = ''
  try {
    const result = await getConsumerGroupDetail(connectionId, groupId, { force })
    if (seq !== detailSeq || disposed) return
    detail.value = result
  } catch (err) {
    if (seq !== detailSeq || disposed) return
    detail.value = null
    detailError.value = connectionErrorMessage(err)
  } finally {
    if (seq === detailSeq) detailLoading.value = false
  }
}

function openGroup(groupId: string): void {
  if (!groupId) return
  if (groupId === selectedGroupId.value && detail.value) return
  void loadDetail(groupId)
}

function backToList(): void {
  detailSeq += 1
  selectedGroupId.value = ''
  detail.value = null
  detailLoading.value = false
  detailError.value = ''
  detailTab.value = 'detail'
  clearPartitionFilters()
  stopTrendPolling()
}

function refreshDetail(): void {
  if (selectedGroupId.value) void loadDetail(selectedGroupId.value, true)
}

function coordinatorText(): string {
  const coordinator = detail.value?.coordinator
  if (!coordinator) return '—'
  const rack = coordinator.rack ? ` · rack ${coordinator.rack}` : ''
  return `Broker ${coordinator.id} · ${coordinator.host}:${coordinator.port}${rack}`
}

function offsetProgress(offset: ConsumerGroupOffset): number | null {
  return progressPercent(offset.committed_offset, offset.log_end_offset)
}

// ---------- 排障联动 ----------
function openTopic(topic: string): void {
  if (topic) emit('open-topic', topic)
}

function openPartitionMessages(offset: ConsumerGroupOffset, mode: 'latest' | 'offset'): void {
  emit('open-topic-messages', {
    topic: offset.topic,
    partition: offset.partition,
    offsetMode: mode,
    startOffset: mode === 'offset' ? (offset.committed_offset ?? null) : null,
  })
}

function onMemberPartitionClick(topic: string, partition: number): void {
  const offset = detail.value?.offsets.find(
    (item) => item.topic === topic && item.partition === partition,
  )
  if (offset) openPartitionMessages(offset, 'offset')
  else emit('open-topic-messages', { topic, partition, offsetMode: 'latest', startOffset: null })
}

// ---------- 趋势（延续真实采样，不写 Kafka） ----------
const isTrendWatched = computed(() =>
  !!selectedGroupId.value && (trendData.value?.watched_groups ?? []).includes(selectedGroupId.value),
)
const selectedGroupTrend = computed<LagHistoryGroupData | null>(() => {
  if (!trendData.value || !selectedGroupId.value) return null
  return trendData.value.groups.find((group) => group.group_id === selectedGroupId.value) ?? null
})
const trendSamples = computed(() => selectedGroupTrend.value?.samples ?? [])
const trendStats = computed(() => selectedGroupTrend.value?.stats ?? null)
const chartPoints = computed<LagChartPoint[]>(() => buildLagChartPoints(trendSamples.value))

const chartGeometry = computed(() => {
  const points = chartPoints.value
  const width = 720
  const height = 196
  const padL = 50
  const padR = 14
  const padT = 14
  const padB = 28
  const plotW = width - padL - padR
  const plotH = height - padT - padB
  if (!points.length) {
    return { width, height, padL, padT, plotW, plotH, maxY: 10, line: '', area: '', abnormalSegments: [] as { x1: number; y1: number; x2: number; y2: number }[], coords: [] as { x: number; y: number; point: LagChartPoint }[] }
  }
  const maxLag = Math.max(10, ...points.map((point) => point.totalLag))
  const maxY = Math.ceil(maxLag * 1.1)
  const minT = points[0].atMs
  const maxT = points[points.length - 1].atMs
  const coords = points.map((point, index) => {
    const ratio = points.length === 1 || maxT <= minT
      ? (points.length === 1 ? 0.5 : index / (points.length - 1))
      : (point.atMs - minT) / (maxT - minT)
    return { x: padL + ratio * plotW, y: padT + plotH * (1 - point.totalLag / maxY), point }
  })
  const line = coords.map((coord, index) => `${index === 0 ? 'M' : 'L'} ${coord.x.toFixed(1)} ${coord.y.toFixed(1)}`).join(' ')
  const area = coords.length > 1
    ? `${line} L ${coords[coords.length - 1].x.toFixed(1)} ${(padT + plotH).toFixed(1)} L ${coords[0].x.toFixed(1)} ${(padT + plotH).toFixed(1)} Z`
    : ''
  const abnormalSegments = coords.slice(1).filter((coord) => coord.point.abnormal).map((coord, index) => ({
    x1: coords[index].x, y1: coords[index].y, x2: coord.x, y2: coord.y,
  }))
  return { width, height, padL, padT, plotW, plotH, maxY, line, area, abnormalSegments, coords }
})

async function loadTrend(): Promise<void> {
  const connectionId = activeConnectionId.value
  const groupId = selectedGroupId.value
  if (!isConnected.value || !connectionId || !groupId) return
  const seq = ++trendSeq
  trendLoading.value = true
  trendError.value = ''
  try {
    const data = await getLagHistory(connectionId, { groupId, rangeMs: trendRangeMs.value })
    if (seq !== trendSeq || disposed) return
    trendData.value = data
    trendIntervalMs.value = data.sample_interval_ms
  } catch (err) {
    if (seq !== trendSeq || disposed) return
    trendError.value = connectionErrorMessage(err)
  } finally {
    if (seq === trendSeq) trendLoading.value = false
  }
}

function stopTrendPolling(): void {
  if (trendPollTimer !== null) {
    window.clearInterval(trendPollTimer)
    trendPollTimer = null
  }
}

function startTrendPolling(): void {
  stopTrendPolling()
  if (!isConnected.value || detailTab.value !== 'trend' || !selectedGroupId.value) return
  void loadTrend()
  trendPollTimer = window.setInterval(() => {
    if (document.visibilityState !== 'visible') return
    if (!disposed && detailTab.value === 'trend' && isConnected.value) void loadTrend()
  }, 10_000)
}

async function toggleTrendWatch(): Promise<void> {
  const connectionId = activeConnectionId.value
  const groupId = selectedGroupId.value
  if (!isConnected.value || !connectionId || !groupId || trendActionLoading.value) return
  const current = trendData.value?.watched_groups ?? []
  const next = isTrendWatched.value ? current.filter((id) => id !== groupId) : [...current, groupId]
  trendActionLoading.value = true
  trendNotice.value = ''
  try {
    await watchLagHistory(connectionId, { group_ids: next, sample_interval_ms: trendIntervalMs.value })
    if (!isTrendWatched.value) {
      const status = await sampleLagNow(connectionId, groupId)
      trendNotice.value = status.ok
        ? '已加入关注并完成首次真实采样。'
        : `已加入关注，但首次采样失败：${status.error ?? '未知错误'}`
    } else {
      trendNotice.value = '已停止对该 Group 的自动采样，历史曲线已保留。'
    }
    await loadTrend()
  } catch (err) {
    trendError.value = connectionErrorMessage(err)
  } finally {
    trendActionLoading.value = false
  }
}

async function sampleTrendNow(): Promise<void> {
  const connectionId = activeConnectionId.value
  const groupId = selectedGroupId.value
  if (!isConnected.value || !connectionId || !groupId || trendActionLoading.value) return
  trendActionLoading.value = true
  trendNotice.value = ''
  try {
    const status = await sampleLagNow(connectionId, groupId)
    trendNotice.value = status.ok
      ? `已完成 ${status.sampled_groups} 个 Group 的真实采样。`
      : `采样失败：${status.error ?? '未知错误'}`
    await loadTrend()
  } catch (err) {
    trendError.value = connectionErrorMessage(err)
  } finally {
    trendActionLoading.value = false
  }
}

async function saveTrendInterval(): Promise<void> {
  const connectionId = activeConnectionId.value
  if (!isConnected.value || !connectionId || trendActionLoading.value) return
  trendActionLoading.value = true
  trendNotice.value = ''
  try {
    await watchLagHistory(connectionId, {
      group_ids: trendData.value?.watched_groups ?? [],
      sample_interval_ms: trendIntervalMs.value,
    })
    trendNotice.value = '采样间隔已更新，后台任务将在下一个节拍生效。'
    await loadTrend()
  } catch (err) {
    trendError.value = connectionErrorMessage(err)
  } finally {
    trendActionLoading.value = false
  }
}

async function clearTrendHistory(): Promise<void> {
  const connectionId = activeConnectionId.value
  const groupId = selectedGroupId.value
  if (!isConnected.value || !connectionId || !groupId || trendActionLoading.value) return
  trendActionLoading.value = true
  trendNotice.value = ''
  try {
    await clearLagHistory(connectionId, groupId)
    trendNotice.value = '已清空该 Group 的本地历史采样。'
    await loadTrend()
  } catch (err) {
    trendError.value = connectionErrorMessage(err)
  } finally {
    trendActionLoading.value = false
  }
}

function formatChartTime(ms: number): string {
  try {
    return new Date(ms).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' })
  } catch {
    return String(ms)
  }
}

// ---------- 响应式联动 ----------
watch(
  () => [activeConnectionId.value, activeConnection.value?.runtime?.state, activeConnection.value?.runtime?.connected_at_ms] as const,
  ([connectionId, state], previous) => {
    if (!previous || previous[0] !== connectionId) resetState()
    if (connectionId && state === 'connected') {
      if (props.focusGroupId) void loadDetail(props.focusGroupId)
      void loadGroups()
    } else {
      resetState()
    }
  },
  { immediate: true },
)

watch(groupList, (value) => {
  if (!isConnected.value || disposed) return
  if (value?.queried_at_ms) lastLoadedAt.value = value.queried_at_ms
  page.value = Math.min(page.value, paged.value.pageCount)
  const cached: ConsumerGroupLagSummary[] = []
  for (const summary of value?.groups ?? []) {
    const hit = activeConnectionId.value ? getCachedGroupOverview(activeConnectionId.value, summary.group_id) : null
    if (hit) cached.push({ ...hit, state: summary.state || hit.state, group_type: summary.group_type || hit.group_type })
  }
  overviewById.value = new Map(cached.map((row) => [row.group_id, row]))
  void loadPageOverview()
})

watch([groupSearch, stateFilter, sortMode, page], () => {
  if (!isConnected.value || disposed) return
  void loadPageOverview()
})

watch(
  () => props.focusGroupId,
  (groupId) => {
    if (!groupId) {
      backToList()
      return
    }
    if (groupId === selectedGroupId.value && detail.value?.group_id === groupId) return
    void loadDetail(groupId)
  },
  { immediate: true },
)

watch(
  () => [detailTab.value, trendRangeMs.value, selectedGroupId.value, isConnected.value] as const,
  () => startTrendPolling(),
)

onMounted(() => {
  disposed = false
  if (!activeConnection.value) void loadConnections({ silent: true })
})

onUnmounted(() => {
  disposed = true
  abortPageOverview()
  abortAllOverview()
  stopTrendPolling()
  overviewSeq += 1
  detailSeq += 1
  trendSeq += 1
  if (noticeTimer) window.clearTimeout(noticeTimer)
})
</script>

<template>
  <section class="groups-workspace">
    <SectionHeader
      title="Consumer Groups"
      description="只读消费排障工作台：按 Group / Topic / Partition 定位消费积压、无活跃消费者与成员分配，所有查询均不修改业务消费状态。"
    />

    <div v-if="!connectionConfigs.length" class="card">
      <EmptyPanel
        icon="users"
        title="连接 Kafka 集群后查看 Consumer Group"
        description="请先在 Kafka 集群页新建并连接 Kafka 集群，再回到 Consumer Groups 页查询真实消费组。"
      />
    </div>

    <template v-else>
      <div class="toolbar card">
        <label class="cluster-select">
          <span>Kafka 集群</span>
          <AppSelect
            :model-value="activeConnectionId"
            :options="clusterSelectOptions"
            aria-label="选择 Kafka 集群"
            :disabled="overviewLoading || detailLoading"
            @update:model-value="onClusterChange"
          />
        </label>
        <span class="status-chip" :class="isConnected ? 'ok' : 'idle'">
          {{ statusLabel(connectionState) }}
        </span>
        <span class="spacer"></span>
        <span v-if="lastLoadedAt" class="updated-at">最近查询 {{ formatTime(lastLoadedAt) }}</span>
        <button class="btn small" type="button" :disabled="!isConnected || overviewLoading" @click="refreshAll">
          {{ overviewLoading ? '查询中…' : '刷新' }}
        </button>
      </div>

      <EmptyPanel
        v-if="!isConnected"
        icon="users"
        title="当前集群尚未连接"
        :description="`集群「${activeConnection?.name ?? '未选择'}」当前状态：${statusLabel(connectionState)}。请先在 Kafka 集群页连接后再查询 Consumer Group。`"
      />

      <template v-else>
        <p v-if="notice" class="notice" role="status">{{ notice }}</p>
        <p class="readonly-banner">
          <strong>只读查询</strong>
          仅通过 Kafka Admin 只读接口读取 Group 描述、成员分配与提交 Offset；不会加入业务 Group、不会提交或重置 Offset、不会触发 Rebalance。Lag = max(Log End Offset − Committed Offset, 0)，全部数据来自当前集群真实返回。
        </p>

        <!-- ============ Group 详情工作区 ============ -->
        <article v-if="selectedGroupId" class="card detail-workspace">
          <div class="detail-nav">
            <button class="btn small ghost" type="button" @click="backToList">← 返回 Group 列表</button>
            <span class="muted">Consumer Groups / {{ selectedGroupId }}</span>
          </div>

          <p v-if="detailError" class="banner error" role="alert">
            读取 Group 详情失败：{{ detailError }}
            <button class="btn small" type="button" @click="refreshDetail">重试详情</button>
          </p>
          <StatePanel
            v-if="detailLoading && !detail"
            kind="loading"
            flat
            title="正在读取 Consumer Group 详情…"
          />
          <StatePanel
            v-else-if="detailError && !detail"
            kind="error"
            flat
            icon="users"
            title="读取 Group 详情失败"
            :description="detailError"
          />
          <template v-else-if="detail">
            <div class="detail-head">
                <div class="detail-title">
                  <h3>{{ detail.group_id }}</h3>
                  <button class="btn small ghost" type="button" @click="copyValue(detail.group_id, 'Group ID')">
                    复制 Group ID
                  </button>
                  <span class="tag" :class="stateClass(detail.state)">{{ stateText(detail.state) }}</span>
                  <span class="tag">{{ typeText(detail.group_type) }}</span>
                  <span v-if="detail.simple_consumer_group" class="tag warn">Simple</span>
                </div>
                <button class="btn small" type="button" :disabled="detailLoading" @click="refreshDetail">
                  {{ detailLoading ? '读取中…' : '刷新详情' }}
                </button>
              </div>

              <dl class="basic-grid">
                <div>
                  <dt>Group ID</dt>
                  <dd class="mono with-copy">
                    <span :title="detail.group_id">{{ detail.group_id }}</span>
                    <button class="copy-btn" type="button" aria-label="复制 Group ID" @click="copyValue(detail.group_id, 'Group ID')">⧉</button>
                  </dd>
                </div>
                <div>
                  <dt>State</dt>
                  <dd><span class="tag" :class="stateClass(detail.state)">{{ stateText(detail.state) }}</span></dd>
                </div>
                <div>
                  <dt>Group 类型</dt>
                  <dd>{{ typeText(detail.group_type) }} <span v-if="detail.simple_consumer_group" class="muted">· Simple</span></dd>
                </div>
                <div>
                  <dt>成员数量</dt>
                  <dd class="mono">{{ formatNumber(detail.summary.member_count) }}</dd>
                </div>
                <div>
                  <dt>Total Lag</dt>
                  <dd class="mono" :class="{ 'lag-positive': detail.summary.total_lag > 0 }">
                    {{ formatNumber(detail.summary.total_lag) }}
                  </dd>
                </div>
                <div>
                  <dt>Partition Assignor</dt>
                  <dd class="mono">{{ detail.partition_assignor || '—' }}</dd>
                </div>
                <div class="span-2">
                  <dt>Coordinator</dt>
                  <dd class="mono">{{ coordinatorText() }}</dd>
                </div>
                <div>
                  <dt>查询时间</dt>
                  <dd>{{ formatTime(detail.queried_at_ms) }}</dd>
                </div>
              </dl>

              <nav class="detail-tabs" role="tablist" aria-label="Group 详情区域">
                <button
                  class="detail-tab"
                  :class="{ active: detailTab === 'detail' }"
                  type="button"
                  role="tab"
                  :aria-selected="detailTab === 'detail'"
                  @click="detailTab = 'detail'"
                >
                  消费详情
                </button>
                <button
                  class="detail-tab"
                  :class="{ active: detailTab === 'trend' }"
                  type="button"
                  role="tab"
                  :aria-selected="detailTab === 'trend'"
                  @click="detailTab = 'trend'"
                >
                  Lag 趋势{{ isTrendWatched ? ' · 已关注' : '' }}
                </button>
              </nav>

              <div v-if="detailTab === 'detail'" class="tab-body">
                <!-- 订阅 Topic -->
                <section class="detail-section">
                  <div class="section-title-row">
                    <h4>订阅 Topic（{{ detailTopics.length }}）</h4>
                    <span class="muted">点击 Topic 跳转 Topic 详情，点击 ⧉ 复制 Topic 名称</span>
                  </div>
                  <div v-if="!detailTopics.length" class="muted">该 Group 暂无已提交 Offset 或成员分配记录。</div>
                  <div v-else class="topic-chips">
                    <span v-for="topic in detailTopics" :key="topic" class="topic-chip">
                      <button class="topic-link mono" type="button" :title="`跳转到 Topic ${topic} 详情`" @click="openTopic(topic)">
                        {{ topic }}
                      </button>
                      <button class="copy-btn" type="button" :aria-label="`复制 Topic ${topic}`" @click="copyValue(topic, 'Topic')">⧉</button>
                    </span>
                  </div>
                </section>

                <!-- 成员列表与 Partition Assignment -->
                <section class="detail-section">
                  <div class="section-title-row">
                    <h4>成员列表 · Partition Assignment（{{ detail.members.length }} 个成员）</h4>
                    <span class="muted">点击分配分区跳转消息查询并定位到 Committed Offset</span>
                  </div>
                  <p v-if="!detail.members.length" class="muted section-empty">
                    当前 Group 没有活跃成员（通常表示 Empty / Dead 状态）；已提交 Offset 仍可在下方分区表查看。
                  </p>
                  <div v-else class="table-wrap">
                    <table class="data-table">
                      <thead>
                        <tr>
                          <th>Member ID</th>
                          <th>Client ID</th>
                          <th>Host</th>
                          <th>Group Instance ID</th>
                          <th>Partition Assignment</th>
                        </tr>
                      </thead>
                      <tbody>
                        <tr v-for="member in detail.members" :key="member.member_id">
                          <td class="mono with-copy">
                            <span :title="member.member_id">{{ member.member_id || '—' }}</span>
                            <button v-if="member.member_id" class="copy-btn" type="button" aria-label="复制 Member ID" @click="copyValue(member.member_id, 'Member ID')">⧉</button>
                          </td>
                          <td>{{ member.client_id || '—' }}</td>
                          <td class="mono">{{ member.client_host || '—' }}</td>
                          <td class="mono">{{ member.group_instance_id || '—' }}</td>
                          <td>
                            <div v-if="member.assigned_partitions.length" class="chips">
                              <button
                                v-for="assigned in member.assigned_partitions"
                                :key="partitionLabel(assigned)"
                                class="chip chip-btn mono"
                                type="button"
                                :title="`查询 ${partitionLabel(assigned)} 的消息`"
                                @click="onMemberPartitionClick(assigned.topic, assigned.partition)"
                              >
                                {{ partitionLabel(assigned) }}
                              </button>
                            </div>
                            <span v-else class="muted">未分配 Partition</span>
                          </td>
                        </tr>
                      </tbody>
                    </table>
                  </div>
                </section>

                <!-- Committed Offset / Log End Offset / Lag -->
                <section class="detail-section">
                  <div class="section-title-row">
                    <h4>Partition 消费进度 · Committed Offset · Log End Offset · Lag</h4>
                    <span class="muted">{{ filteredOffsets.length }} / {{ detail.offsets.length }} 行 · 点击 Partition 跳转消息查询</span>
                  </div>
                  <div v-if="detail.offsets.length" class="offset-toolbar">
                    <label class="field-inline">
                      <span>Topic</span>
                      <AppSelect
                        v-model="partitionTopic"
                        compact
                        :options="partitionTopicOptions"
                        aria-label="按 Topic 筛选 Partition"
                      />
                    </label>
                    <input
                      v-model="partitionSearch"
                      class="input search-input"
                      type="search"
                      autocomplete="off"
                      placeholder="搜索 Topic、Partition 或错误…"
                      aria-label="搜索 Offset 分区"
                    />
                    <label class="field-inline">
                      <span>排序</span>
                      <AppSelect
                        v-model="partitionSort"
                        compact
                        :options="partitionSortOptions"
                        aria-label="Partition 排序"
                      />
                    </label>
                    <label class="checkbox-label">
                      <input v-model="onlyProblemPartitions" type="checkbox" />
                      <span>只看异常分区</span>
                    </label>
                  </div>
                  <div v-if="!detail.offsets.length" class="muted section-empty">
                    该 Group 没有已提交 Offset，也没有成员分配记录。
                  </div>
                  <div v-else-if="!filteredOffsets.length" class="muted section-empty">
                    没有符合筛选条件的 Offset 分区。
                  </div>
                  <template v-else>
                    <div class="table-wrap">
                      <table class="data-table">
                        <thead>
                          <tr>
                            <th>Topic</th>
                            <th>Partition</th>
                            <th>活跃消费者</th>
                            <th>Committed Offset</th>
                            <th>Log End Offset</th>
                            <th>Lag</th>
                            <th>消费进度</th>
                            <th>操作</th>
                          </tr>
                        </thead>
                        <tbody>
                          <tr v-for="offset in pagedOffsets" :key="groupPartitionKey(offset.topic, offset.partition)">
                            <td class="mono with-copy">
                              <button class="topic-link" type="button" :title="`跳转到 Topic ${offset.topic} 详情`" @click="openTopic(offset.topic)">
                                {{ offset.topic }}
                              </button>
                              <button class="copy-btn" type="button" :aria-label="`复制 Topic ${offset.topic}`" @click="copyValue(offset.topic, 'Topic')">⧉</button>
                            </td>
                            <td class="mono">
                              <button
                                class="partition-link"
                                type="button"
                                :title="`跳转到消息查询：${offset.topic}[${offset.partition}]`"
                                @click="openPartitionMessages(offset, 'offset')"
                              >
                                {{ offset.partition }}
                              </button>
                            </td>
                            <td>
                              <span v-if="partitionMemberMap.get(groupPartitionKey(offset.topic, offset.partition))" class="tag">
                                {{ partitionMemberMap.get(groupPartitionKey(offset.topic, offset.partition))?.client_id || '已分配' }}
                              </span>
                              <span v-else class="tag warn">无活跃消费者</span>
                            </td>
                            <td class="mono with-copy">
                              <span>{{ formatNumber(offset.committed_offset) }}</span>
                              <button
                                v-if="offset.committed_offset !== null && offset.committed_offset !== undefined"
                                class="copy-btn"
                                type="button"
                                aria-label="复制 Committed Offset"
                                @click="copyValue(offset.committed_offset, 'Committed Offset')"
                              >⧉</button>
                            </td>
                            <td class="mono with-copy">
                              <span>{{ formatNumber(offset.log_end_offset) }}</span>
                              <button
                                v-if="offset.log_end_offset !== null && offset.log_end_offset !== undefined"
                                class="copy-btn"
                                type="button"
                                aria-label="复制 Log End Offset"
                                @click="copyValue(offset.log_end_offset, 'Log End Offset')"
                              >⧉</button>
                            </td>
                            <td class="mono" :class="{ 'lag-positive': (offset.lag ?? 0) > 0 }">
                              {{ formatNumber(offset.lag) }}
                            </td>
                            <td>{{ formatPercent(offsetProgress(offset)) }}</td>
                            <td class="row-actions">
                              <button class="btn small ghost" type="button" @click="openPartitionMessages(offset, 'latest')">
                                查最新消息
                              </button>
                              <button
                                class="btn small ghost"
                                type="button"
                                :disabled="offset.committed_offset === null || offset.committed_offset === undefined"
                                @click="openPartitionMessages(offset, 'offset')"
                              >
                                按 Offset 查
                              </button>
                            </td>
                          </tr>
                        </tbody>
                      </table>
                    </div>
                    <div v-if="partitionPageCount > 1" class="pager">
                      <span class="muted">第 {{ partitionPage }} / {{ partitionPageCount }} 页 · 每页 {{ PARTITION_PAGE_SIZE }} 行</span>
                      <div class="pager-actions">
                        <button class="btn small" type="button" :disabled="partitionPage <= 1" @click="partitionPage -= 1">上一页</button>
                        <button class="btn small" type="button" :disabled="partitionPage >= partitionPageCount" @click="partitionPage += 1">下一页</button>
                      </div>
                    </div>
                  </template>
                </section>
              </div>

              <!-- Lag 趋势 -->
              <div v-else class="tab-body trend-body">
                <div class="trend-toolbar">
                  <div class="range-group" role="group" aria-label="趋势时间范围">
                    <button
                      v-for="option in LAG_RANGE_OPTIONS"
                      :key="option.value"
                      class="range-btn"
                      :class="{ active: trendRangeMs === option.value }"
                      type="button"
                      @click="trendRangeMs = option.value"
                    >
                      {{ option.label }}
                    </button>
                  </div>
                  <span class="spacer"></span>
                  <button class="btn small" :class="{ primary: !isTrendWatched }" type="button" :disabled="trendActionLoading" @click="toggleTrendWatch">
                    {{ isTrendWatched ? '停止自动采样' : '关注并采样此 Group' }}
                  </button>
                  <button class="btn small" type="button" :disabled="trendActionLoading || !isTrendWatched" @click="sampleTrendNow">
                    立即采样一次
                  </button>
                  <button class="btn small" type="button" @click="trendSettingsOpen = !trendSettingsOpen">采样设置</button>
                  <button class="btn small" type="button" :disabled="trendLoading" @click="loadTrend">
                    {{ trendLoading ? '读取中…' : '刷新' }}
                  </button>
                </div>

                <div v-if="trendSettingsOpen" class="trend-settings">
                  <div class="settings-row">
                    <label class="field-inline">
                      <span>采样间隔</span>
                      <AppSelect
                        :model-value="trendIntervalMs"
                        compact
                        :options="lagIntervalOptions"
                        aria-label="采样间隔"
                        @update:model-value="trendIntervalMs = Number($event)"
                      />
                    </label>
                    <button class="btn small" type="button" :disabled="trendActionLoading" @click="saveTrendInterval">保存间隔</button>
                    <span class="muted">仅关注列表中的 Group 会被采样（上限 50）；本地历史文件上限 32 MiB。</span>
                  </div>
                  <div class="settings-row">
                    <span class="muted">
                      已关注 {{ trendData?.watched_groups.length ?? 0 }} 个 Group ·
                      本地存储 {{ formatBytes(trendData?.file_size_bytes ?? 0) }}
                    </span>
                    <button class="btn small" type="button" :disabled="trendActionLoading || !trendSamples.length" @click="clearTrendHistory">
                      清空此 Group 历史
                    </button>
                  </div>
                </div>

                <p v-if="trendError" class="banner error" role="alert">{{ trendError }}</p>
                <p v-if="trendNotice" class="trend-notice">{{ trendNotice }}</p>

                <div v-if="!trendSamples.length" class="list-state compact trend-empty">
                  <strong>暂无历史采样数据</strong>
                  <p class="muted">趋势曲线只使用真实 Kafka 只读采样生成，不会伪造历史数据。</p>
                </div>
                <template v-else>
                  <div class="trend-metrics">
                    <div class="metric-item">
                      <span>当前 Lag</span>
                      <strong :class="{ 'lag-positive': (trendStats?.current_lag ?? 0) > 0 }">{{ formatNumber(trendStats?.current_lag) }}</strong>
                    </div>
                    <div class="metric-item">
                      <span>最大 Lag</span>
                      <strong>{{ formatNumber(trendStats?.max_lag) }}</strong>
                    </div>
                    <div class="metric-item" :class="{ 'abnormal-metric': trendStats?.abnormal_growth }">
                      <span>Lag 增长速度</span>
                      <strong>{{ formatGrowth(trendStats?.growth_per_min ?? 0) }}</strong>
                    </div>
                    <div class="metric-item">
                      <span>最近一段时间变化</span>
                      <strong :class="{ 'lag-positive': (trendStats?.delta_lag ?? 0) > 0 }">{{ formatDelta(trendStats?.delta_lag ?? 0) }}</strong>
                    </div>
                    <div class="metric-item">
                      <span>采样点数</span>
                      <strong>{{ trendStats?.sample_count ?? 0 }}</strong>
                    </div>
                  </div>
                  <p v-if="trendStats?.abnormal_growth" class="trend-alert" role="alert">
                    异常增长：当前窗口 Lag 平均增速 {{ formatGrowth(trendStats.growth_per_min) }}，超过阈值 {{ ABNORMAL_GROWTH_PER_MIN }} 条/分钟。
                  </p>
                  <section class="chart-card">
                    <div class="section-title-row">
                      <h4>Total Lag 历史曲线</h4>
                      <span class="chart-legend"><span class="legend-item"><i class="legend-line"></i>真实采样</span></span>
                    </div>
                    <svg class="lag-chart" :viewBox="`0 0 ${chartGeometry.width} ${chartGeometry.height}`" role="img" aria-label="Consumer Lag 历史曲线">
                      <line
                        v-for="ratio in [0, 0.5, 1]"
                        :key="`grid-${ratio}`"
                        :x1="chartGeometry.padL"
                        :x2="chartGeometry.padL + chartGeometry.plotW"
                        :y1="chartGeometry.padT + chartGeometry.plotH * ratio"
                        :y2="chartGeometry.padT + chartGeometry.plotH * ratio"
                        class="chart-grid"
                      />
                      <text
                        v-for="ratio in [0, 0.5, 1]"
                        :key="`label-${ratio}`"
                        :x="chartGeometry.padL - 6"
                        :y="chartGeometry.padT + chartGeometry.plotH * ratio + 3"
                        text-anchor="end"
                        class="chart-label"
                      >
                        {{ formatNumber(Math.round(chartGeometry.maxY * (1 - ratio))) }}
                      </text>
                      <path v-if="chartGeometry.area" :d="chartGeometry.area" class="chart-area" />
                      <path v-if="chartGeometry.line" :d="chartGeometry.line" class="chart-line" />
                      <line
                        v-for="(segment, index) in chartGeometry.abnormalSegments"
                        :key="`abn-${index}`"
                        :x1="segment.x1"
                        :x2="segment.x2"
                        :y1="segment.y1"
                        :y2="segment.y2"
                        class="chart-line-danger"
                      />
                      <circle
                        v-for="(coord, index) in chartGeometry.coords"
                        :key="`pt-${index}`"
                        :cx="coord.x"
                        :cy="coord.y"
                        :r="coord.point.abnormal ? 3.2 : 2.2"
                        :class="coord.point.abnormal ? 'chart-point-danger' : 'chart-point'"
                      >
                        <title>{{ formatTime(coord.point.atMs) }} · Lag {{ formatNumber(coord.point.totalLag) }}</title>
                      </circle>
                      <text :x="chartGeometry.padL" :y="chartGeometry.height - 6" class="chart-label">
                        {{ formatChartTime(trendSamples[0].at_ms) }}
                      </text>
                      <text :x="chartGeometry.padL + chartGeometry.plotW" :y="chartGeometry.height - 6" text-anchor="end" class="chart-label">
                        {{ formatChartTime(trendSamples[trendSamples.length - 1].at_ms) }}
                      </text>
                    </svg>
                  </section>
                  <p class="muted">
                    基于 {{ detailLagTrend.sampleCount }} 次真实采样，实时状态与历史推断严格分开。
                  </p>
                </template>
              </div>
          </template>
        </article>

        <!-- ============ Group 列表工作区（完整宽度） ============ -->
        <template v-else>
          <p v-if="groupsError" class="banner error" role="alert">
            {{ groupsError }}
            <button class="btn small" type="button" @click="loadGroups(true)">重试列表</button>
          </p>
          <p v-if="overviewError" class="banner warning" role="status">
            {{ overviewError }}
            <button class="btn small" type="button" :disabled="overviewLoading" @click="retryFailedOverview">
              重试失败项（{{ failedOverviewRows.length }}）
            </button>
          </p>
          <p v-if="overviewProgress.active" class="banner info" role="status">
            正在分批加载概览：{{ overviewProgress.loaded }} / {{ overviewProgress.total }}（部分失败 {{ overviewProgress.failed }}）
            <button class="btn small ghost" type="button" @click="cancelAllOverview">停止加载</button>
          </p>

          <article class="card list-workspace">
            <div class="card-head">
              <div>
                <h3>Consumer Groups 列表</h3>
                <p class="muted">
                  共 {{ allRows.length }} 个 Group · 已加载概览 {{ loadedOverviewCount }} / {{ allRows.length }} · 当前匹配 {{ filteredRows.length }} 个
                </p>
              </div>
              <button class="btn small" type="button" :disabled="!isConnected || overviewLoading" @click="loadPageOverview(true)">
                {{ overviewLoading ? '加载中…' : '刷新当前页概览' }}
              </button>
            </div>

            <div class="filter-bar">
              <input
                v-model="groupSearch"
                class="input search-input"
                type="search"
                autocomplete="off"
                placeholder="模糊搜索 Group ID…"
                aria-label="搜索 Group ID"
              />
              <label class="field-inline">
                <span>排序</span>
                <AppSelect
                  v-model="sortMode"
                  compact
                  :options="groupSortOptions"
                  aria-label="Group 排序方式"
                />
              </label>
              <button v-if="hasListFilters" class="btn small ghost" type="button" @click="clearFilters">清空筛选</button>
            </div>

            <div class="state-filter-row" role="group" aria-label="Group 状态过滤（仅 Kafka 真实状态）">
              <span class="filter-label">状态</span>
              <label
                v-for="state in GROUP_STATES"
                :key="state"
                class="state-chip-toggle"
                :class="{ active: stateFilter.includes(state) }"
              >
                <input type="checkbox" :checked="stateFilter.includes(state)" @change="toggleState(state)" />
                <span class="tag" :class="stateClass(state)">{{ stateFilterLabel(state) }}</span>
              </label>
              <span v-if="!stateFilter.length" class="muted">未选择表示全部状态</span>
            </div>

            <p v-if="needsGlobalSortLoad" class="sort-hint">
              按 Lag / 成员数排序基于已加载的 {{ sortedByLoadedCount }} 个真实概览，其余 Group 排在末尾且显示「—」。
              <button class="btn small ghost" type="button" :disabled="overviewProgress.active" @click="loadAllOverview">
                渐进加载全部概览以全局排序
              </button>
            </p>

            <StatePanel
              v-if="(groupListLoading || overviewLoading) && !allRows.length"
              kind="loading"
              flat
              compact
              title="正在查询 Consumer Group 列表…"
            />
            <StatePanel
              v-else-if="groupsError && !allRows.length"
              kind="error"
              flat
              compact
              icon="users"
              title="查询 Consumer Group 失败"
              :description="groupsError"
            />
            <StatePanel
              v-else-if="!allRows.length"
              kind="empty"
              flat
              compact
              icon="users"
              title="当前集群没有可查询的 Consumer Group"
              description="请先让业务 Consumer 启动并加入 Group。"
            />
            <StatePanel
              v-else-if="!filteredRows.length"
              kind="empty"
              flat
              compact
              icon="users"
              title="没有符合筛选条件的 Consumer Group"
            />
            <div v-else class="table-wrap group-table-wrap">
              <table class="data-table group-table">
                <thead>
                  <tr>
                    <th>Group ID</th>
                    <th>State</th>
                    <th>Member Count</th>
                    <th>订阅 Topic</th>
                    <th>Total Lag</th>
                    <th>Group 类型</th>
                    <th>操作</th>
                  </tr>
                </thead>
                <tbody>
                  <tr v-for="row in paged.items" :key="row.group_id" :class="{ 'selected-row': selectedGroupId === row.group_id }">
                    <td class="mono group-id-cell with-copy">
                      <span :title="row.group_id">{{ row.group_id }}</span>
                      <button class="copy-btn" type="button" :aria-label="`复制 Group ID ${row.group_id}`" @click="copyValue(row.group_id, 'Group ID')">⧉</button>
                    </td>
                    <td>
                      <span class="tag" :class="stateClass(row.state)">{{ stateText(row.state) }}</span>
                    </td>
                    <td class="mono">{{ row.overview_missing || row.error ? '—' : formatNumber(row.member_count) }}</td>
                    <td>
                      <div v-if="row.overview_missing || row.error" class="muted">—</div>
                      <div v-else-if="row.topics.length" class="chips">
                        <button
                          v-for="topic in row.topics.slice(0, 3)"
                          :key="topic"
                          class="chip chip-btn mono"
                          type="button"
                          :title="`跳转到 Topic ${topic} 详情`"
                          @click.stop="openTopic(topic)"
                        >
                          {{ topic }}
                        </button>
                        <span v-if="row.topics.length > 3" class="muted" :title="row.topics.join(', ')">+{{ row.topics.length - 3 }}</span>
                      </div>
                      <span v-else class="muted">—</span>
                    </td>
                    <td class="mono" :class="{ 'lag-positive': !row.overview_missing && !row.error && row.total_lag > 0 }">
                      {{ row.overview_missing || row.error ? '—' : formatNumber(row.total_lag) }}
                    </td>
                    <td>
                      <span>{{ typeText(row.group_type) }}</span>
                      <span v-if="row.simple_consumer_group" class="tag warn simple-tag">Simple</span>
                    </td>
                    <td class="row-actions">
                      <button class="btn small" type="button" @click="openGroup(row.group_id)">查看详情</button>
                      <button
                        v-if="row.error"
                        class="btn small ghost"
                        type="button"
                        :disabled="overviewLoading"
                        :title="row.error"
                        @click="retryOverviewGroup(row.group_id)"
                      >
                        重试概览
                      </button>
                    </td>
                  </tr>
                </tbody>
              </table>
            </div>

            <div class="pager">
              <span class="muted">
                第 {{ paged.page }} / {{ paged.pageCount }} 页 · 每页 {{ GROUP_LIST_PAGE_SIZE }} 个 · 共 {{ filteredRows.length }} 个
              </span>
              <div class="pager-actions">
                <button class="btn small" type="button" :disabled="paged.page <= 1" @click="changePage(paged.page - 1)">上一页</button>
                <button class="btn small" type="button" :disabled="paged.page >= paged.pageCount" @click="changePage(paged.page + 1)">下一页</button>
              </div>
            </div>
          </article>
        </template>
      </template>
    </template>
  </section>
</template>

<style scoped>
.groups-workspace {
  min-width: 0;
}

.toolbar {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-bottom: 12px;
  padding: 10px 14px;
}

.cluster-select,
.field-inline {
  display: flex;
  align-items: center;
  gap: 8px;
  color: var(--text-2);
  font-size: 12px;
}

.cluster-select > span,
.field-inline > span {
  white-space: nowrap;
  font-weight: 600;
}

.cluster-select :deep(.app-select) {
  min-width: 280px;
}

.compact-select {
  width: auto;
  min-width: 140px;
}

.search-input {
  flex: 1 1 260px;
  max-width: 420px;
}

.spacer {
  flex: 1 1 auto;
}

.status-chip {
  display: inline-flex;
  align-items: center;
  padding: 4px 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  color: var(--text-2);
  background: var(--bg-hover);
  font-size: 11.5px;
  white-space: nowrap;
}

.status-chip.ok {
  border-color: color-mix(in srgb, var(--success) 38%, transparent);
  color: var(--success);
  background: color-mix(in srgb, var(--success) 9%, transparent);
}

.updated-at,
.muted {
  color: var(--text-3);
  font-size: 11.5px;
}

.muted {
  margin: 0;
}

.mono {
  font-family: var(--font-mono);
}

.readonly-banner {
  margin: 0 0 12px;
  padding: 9px 11px;
  border: 1px solid color-mix(in srgb, var(--accent) 28%, transparent);
  border-radius: var(--radius-md);
  color: var(--text-2);
  background: var(--accent-tint);
  font-size: 11.5px;
  line-height: 1.55;
}

.readonly-banner strong {
  margin-right: 6px;
  color: var(--text-1);
}

.notice {
  margin: 0 0 10px;
  padding: 7px 10px;
  border: 1px solid color-mix(in srgb, var(--success) 30%, transparent);
  border-radius: var(--radius-md);
  color: var(--success);
  background: color-mix(in srgb, var(--success) 8%, transparent);
  font-size: 11.5px;
}

.banner {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
  margin: 0 0 10px;
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  color: var(--text-2);
  font-size: 11.5px;
  line-height: 1.5;
}

.banner.error {
  border-color: var(--danger-border);
  color: var(--danger-fg);
  background: var(--danger-tint);
}

.banner.warning {
  border-color: color-mix(in srgb, var(--warning) 40%, transparent);
  background: color-mix(in srgb, var(--warning) 8%, var(--bg-panel));
}

.banner.info {
  border-color: color-mix(in srgb, var(--accent) 35%, transparent);
  background: var(--accent-tint);
}

.filter-bar {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 10px;
  margin-top: 12px;
}

.state-filter-row {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
  margin-top: 10px;
}

.filter-label {
  color: var(--text-2);
  font-size: 11.5px;
  font-weight: 600;
}

.state-chip-toggle {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  cursor: pointer;
}

.state-chip-toggle input {
  margin: 0;
}

.state-chip-toggle.active .tag {
  outline: 1px solid var(--accent);
  outline-offset: 1px;
}

.sort-hint {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
  margin: 10px 0 0;
  padding: 7px 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
  color: var(--text-2);
  font-size: 11.5px;
}

.group-table-wrap {
  margin-top: 12px;
}

.group-id-cell {
  max-width: 340px;
  overflow-wrap: anywhere;
}

.with-copy {
  display: flex;
  align-items: center;
  gap: 5px;
  min-width: 0;
}

.with-copy > span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.copy-btn {
  flex: 0 0 auto;
  padding: 1px 4px;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  color: var(--text-3);
  background: transparent;
  font-size: 12px;
  line-height: 1.2;
  cursor: pointer;
}

.copy-btn:hover {
  color: var(--accent);
  border-color: color-mix(in srgb, var(--accent) 30%, transparent);
  background: var(--accent-tint);
}

.simple-tag {
  margin-left: 5px;
}

.chips {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 5px;
}

.chip-btn {
  cursor: pointer;
}

.topic-chips {
  display: flex;
  flex-wrap: wrap;
  gap: 7px;
}

.topic-chip {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  padding: 4px 7px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.topic-link,
.partition-link {
  padding: 0;
  border: 0;
  color: var(--accent);
  background: transparent;
  font: inherit;
  text-align: left;
  cursor: pointer;
}

.topic-link:hover,
.partition-link:hover {
  text-decoration: underline;
}

.row-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
  white-space: nowrap;
}

.selected-row {
  background: var(--accent-tint);
}

.lag-positive {
  color: var(--warning);
  font-weight: 600;
}

.pager {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 8px;
  margin-top: 12px;
}

.pager-actions {
  display: flex;
  gap: 6px;
}

/* 详情工作区 */
.detail-workspace {
  padding: 16px;
}

.detail-nav {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-bottom: 12px;
}

.detail-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 10px;
}

.detail-title {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
  min-width: 0;
}

.detail-title h3 {
  margin: 0;
  color: var(--text-1);
  font-family: var(--font-mono);
  font-size: 15px;
  overflow-wrap: anywhere;
}

.basic-grid {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 8px;
  margin: 14px 0 0;
}

.basic-grid > div {
  min-width: 0;
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.basic-grid .span-2 {
  grid-column: span 2;
}

.basic-grid dt {
  margin-bottom: 3px;
  color: var(--text-3);
  font-size: 10.5px;
}

.basic-grid dd {
  margin: 0;
  color: var(--text-1);
  font-size: 12px;
  overflow-wrap: anywhere;
}

.detail-tabs {
  display: flex;
  gap: 4px;
  margin-top: 14px;
  border-bottom: 1px solid var(--border);
}

.detail-tab {
  padding: 7px 12px;
  border: 0;
  border-bottom: 2px solid transparent;
  color: var(--text-2);
  background: transparent;
  font: inherit;
  font-size: 12px;
  cursor: pointer;
}

.detail-tab.active {
  color: var(--accent);
  border-bottom-color: var(--accent);
  font-weight: 600;
}

.tab-body {
  display: flex;
  flex-direction: column;
  gap: 16px;
  margin-top: 14px;
}

.section-title-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 8px;
  margin-bottom: 8px;
}

.section-title-row h4 {
  margin: 0;
  color: var(--text-1);
  font-size: 13px;
}

.detail-section {
  min-width: 0;
}

.section-empty {
  padding: 10px;
  border: 1px dashed var(--border);
  border-radius: var(--radius-md);
}

.offset-toolbar {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 10px;
  margin-bottom: 10px;
}

.checkbox-label {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  color: var(--text-2);
  font-size: 11.5px;
  white-space: nowrap;
  cursor: pointer;
}

.checkbox-label input {
  margin: 0;
}

/* 趋势 */
.trend-toolbar {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
}

.range-group {
  display: inline-flex;
  gap: 3px;
}

.range-btn {
  padding: 5px 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  color: var(--text-2);
  background: var(--bg-app);
  font: inherit;
  font-size: 11px;
  cursor: pointer;
}

.range-btn.active {
  color: var(--accent);
  border-color: color-mix(in srgb, var(--accent) 40%, transparent);
  background: var(--accent-tint);
}

.trend-settings {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.settings-row {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
}

.trend-notice,
.trend-alert {
  margin: 0;
  padding: 7px 9px;
  border: 1px solid color-mix(in srgb, var(--success) 30%, transparent);
  border-radius: var(--radius-md);
  color: var(--success);
  font-size: 11.5px;
}

.trend-alert {
  border-color: color-mix(in srgb, var(--warning) 40%, transparent);
  color: var(--warning);
  background: color-mix(in srgb, var(--warning) 8%, transparent);
}

.list-state.compact {
  padding: 16px;
  border: 1px dashed var(--border);
  border-radius: var(--radius-md);
  text-align: center;
}

.trend-empty strong {
  color: var(--text-1);
  font-size: 12.5px;
}

.trend-metrics {
  display: grid;
  grid-template-columns: repeat(5, minmax(0, 1fr));
  gap: 8px;
}

.metric-item {
  display: flex;
  flex-direction: column;
  gap: 3px;
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.metric-item span {
  color: var(--text-3);
  font-size: 10.5px;
}

.metric-item strong {
  color: var(--text-1);
  font-size: 13px;
}

.metric-item.abnormal-metric {
  border-color: color-mix(in srgb, var(--warning) 40%, transparent);
}

.chart-card {
  padding: 12px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.chart-legend {
  display: flex;
  gap: 12px;
  color: var(--text-3);
  font-size: 10.5px;
}

.legend-item {
  display: inline-flex;
  align-items: center;
  gap: 5px;
}

.legend-line {
  width: 14px;
  height: 2px;
  background: var(--accent);
}

.lag-chart {
  display: block;
  width: 100%;
  height: auto;
}

.chart-grid {
  stroke: var(--border);
  stroke-width: 1;
}

.chart-label {
  fill: var(--text-3);
  font-size: 10px;
}

.chart-area {
  fill: var(--accent-tint);
}

.chart-line {
  fill: none;
  stroke: var(--accent);
  stroke-width: 2;
}

.chart-line-danger {
  stroke: var(--warning);
  stroke-width: 2.5;
}

.chart-point {
  fill: var(--accent);
}

.chart-point-danger {
  fill: var(--warning);
}

@media (max-width: 960px) {
  .basic-grid,
  .trend-metrics {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .cluster-select :deep(.app-select) {
    min-width: 180px;
  }
}
</style>
