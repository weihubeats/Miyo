<script setup lang="ts">
import { computed, onMounted, onUnmounted, reactive, ref, watch } from 'vue'
import { useDialog } from '../useDialog'
import EmptyPanel from '../components/EmptyPanel.vue'
import StatePanel from '../components/StatePanel.vue'
import SectionHeader from '../components/SectionHeader.vue'
import PluginIcon from '../components/PluginIcon.vue'
import TopicConsumersPanel from './TopicConsumersPanel.vue'
import TopicMessagesPanel from './TopicMessagesPanel.vue'
import {
  activeConnection,
  activeConnectionId,
  connectionErrorMessage,
  loadConnections,
  type BrokerInfo,
} from '../connections'
import { saveSettings, settings, storageState } from '../settings'
import { askConfirm } from '../confirm'
import {
  addTopicPartitions,
  createTopic,
  deleteTopic,
  getTopicDetail,
  listTopics,
  queryTopicRows,
  TOPIC_MAX_CLIENT_ROWS,
  TOPIC_PAGE_SIZE_DEFAULT,
  TOPIC_PAGE_SIZES,
  updateTopicConfig,
  type TopicConfigChange,
  type TopicDetail,
  type TopicListViewRow,
  type TopicSummary,
} from '../topics'
import { produceActivityFor, consumeActivityFor } from '../activity'
import {
  CONFIG_FILTERS,
  buildConfigDiffRows,
  buildTopicConfigRows,
  classifyTopicConfigUpdateError,
  classifyTopicConfigUpdateResult,
  collectDiffRiskWarnings,
  configRiskWarnings,
  countConfigsByFilter,
  type ConfigFilterId,
  type ConfigUpdateResultView,
  type KafkaConfigDoc,
  type TopicConfigEditRow,
  type TopicConfigRowView,
} from '../topicConfigs'
import {
  PARTITION_FILTERS,
  PARTITION_OFFLINE_NOTE,
  buildPartitionRows,
  countPartitionsByFilter,
  filterPartitionRows,
  referenceReplicaCount,
  type PartitionFilterId,
  type PartitionRowView,
} from '../partitionInsights'
import {
  favoritesFor,
  recentTopicsFor,
  resourcePrefs,
  setHideInternal,
  setTopicOnlyFavorite,
  setTopicSort,
  toggleFavorite,
  type TopicSortMode,
} from '../resourcePrefs'

interface ConfigRow {
  key: string
  value: string
}

const COMMON_CONFIGS = [
  {
    key: 'retention.ms',
    label: 'retention.ms · 消息保留时间（毫秒）',
    placeholder: '例如 604800000',
  },
  {
    key: 'retention.bytes',
    label: 'retention.bytes · 单分区保留字节数（-1 不限制）',
    placeholder: '例如 -1',
  },
  {
    key: 'cleanup.policy',
    label: 'cleanup.policy · 清理策略（delete / compact）',
    placeholder: 'delete 或 compact',
  },
  {
    key: 'max.message.bytes',
    label: 'max.message.bytes · 单条消息最大字节数',
    placeholder: '例如 1048588',
  },
  {
    key: 'min.insync.replicas',
    label: 'min.insync.replicas · 最小同步副本数',
    placeholder: '例如 1',
  },
  {
    key: 'segment.bytes',
    label: 'segment.bytes · 日志分段大小',
    placeholder: '例如 1073741824',
  },
  {
    key: 'compression.type',
    label: 'compression.type · 压缩类型',
    placeholder: 'producer / gzip / snappy / lz4 / zstd',
  },
] as const

interface InsightFocus {
  tab: 'consumers' | 'messages'
  topic: string
  partition?: number
  offsetMode?: 'latest' | 'earliest' | 'offset'
  startOffset?: number | null
  seq: number
}

const props = defineProps<{
  selectedTopicName?: string
  insightFocus?: InsightFocus | null
}>()

const emit = defineEmits<{
  (event: 'select-topic', topic: string): void
  (event: 'open-producer'): void
  (event: 'open-group', groupId: string): void
}>()

const topics = ref<TopicSummary[]>([])
const listLoading = ref(false)
const listLoaded = ref(false)
const listError = ref('')
const searchQuery = ref('')
const debouncedSearch = ref('')
const filterOpen = ref(false)
const onlyError = ref(false)
const page = ref(1)
const pageSize = ref<number>(TOPIC_PAGE_SIZE_DEFAULT)
let searchTimer: number | undefined
watch(searchQuery, (value) => {
  if (searchTimer) window.clearTimeout(searchTimer)
  searchTimer = window.setTimeout(() => {
    debouncedSearch.value = value
    page.value = 1
  }, 120)
})

/** 只缓存已加载详情的真实动态配置数，不为列表中的其他 Topic 发起详情请求。 */
const customConfigCountByName = ref<Map<string, number>>(new Map())
const recentNames = computed(() => recentTopicsFor(activeConnectionId.value))
const activityAtByName = computed(() => {
  const map = new Map<string, number>()
  const clusterId = activeConnectionId.value
  for (const item of produceActivityFor(clusterId)) {
    const prev = map.get(item.topic) ?? 0
    if (item.at > prev) map.set(item.topic, item.at)
  }
  for (const item of consumeActivityFor(clusterId)) {
    const prev = map.get(item.topic) ?? 0
    if (item.updatedAt > prev) map.set(item.topic, item.updatedAt)
  }
  return map
})
const hasRecentData = computed(
  () => recentNames.value.length > 0 || activityAtByName.value.size > 0,
)
const selectedTopic = ref('')
const favoriteTopicSet = computed(() => new Set(favoritesFor(activeConnectionId.value).topics))
const topicOnlyFavorite = computed(() => resourcePrefs.topicOnlyFavorite)
const topicSort = computed(() => resourcePrefs.topicSort)
const showInternal = computed(() => !resourcePrefs.hideInternal)
const hasTopicFilters = computed(
  () =>
    !!debouncedSearch.value ||
    topicOnlyFavorite.value ||
    onlyError.value ||
    topicSort.value !== 'name' ||
    !resourcePrefs.hideInternal,
)

function toggleTopicFavorite(name: string): void {
  toggleFavorite(activeConnectionId.value, 'topics', name)
}

function clearTopicFilters(): void {
  searchQuery.value = ''
  debouncedSearch.value = ''
  onlyError.value = false
  setTopicOnlyFavorite(false)
  setTopicSort('name')
  setHideInternal(true)
  page.value = 1
}

function toggleSort(mode: TopicSortMode): void {
  setTopicSort(resourcePrefs.topicSort === mode ? 'name' : mode)
  page.value = 1
}

const topicQuery = computed(() =>
  queryTopicRows(topics.value, {
    search: debouncedSearch.value,
    sort: resourcePrefs.topicSort,
    onlyFavorite: resourcePrefs.topicOnlyFavorite,
    showInternal: !resourcePrefs.hideInternal,
    onlyError: onlyError.value,
    favorites: favoriteTopicSet.value,
    recentNames: recentNames.value,
    activityAtByName: activityAtByName.value,
    customConfigCountByName: customConfigCountByName.value,
    page: page.value,
    pageSize: pageSize.value,
  }),
)
const visibleTopics = computed<TopicListViewRow[]>(() => topicQuery.value.rows)

function formatActivityTime(at: number | null, recentRank: number | null): string {
  if (at) {
    const minutes = Math.floor((Date.now() - at) / 60_000)
    if (minutes < 1) return '刚刚'
    if (minutes < 60) return `${minutes} 分钟前`
    const hours = Math.floor(minutes / 60)
    if (hours < 24) return `${hours} 小时前`
    return `${Math.floor(hours / 24)} 天前`
  }
  if (recentRank !== null) return '最近访问'
  return '—'
}

const detail = ref<TopicDetail | null>(null)
const detailLoading = ref(false)
const detailError = ref('')
const partitionFilter = ref<PartitionFilterId>('all')
const partitionRenderLimit = ref(200)
const configFilter = ref('')
const configFilterKind = ref<ConfigFilterId>('all')
const detailTab = ref<'overview' | 'partitions' | 'configs' | 'consumers' | 'messages'>('overview')
const insightPartition = ref<number | null>(null)
const insightOffsetMode = ref<'latest' | 'earliest' | 'offset'>('latest')
const insightStartOffset = ref<number | null>(null)
const consumerFocusGroupId = ref<string | null>(null)
const insightSeq = ref(0)
let pendingFocus: InsightFocus | null = null

const notice = ref('')
let noticeTimer: number | undefined

const isConnected = computed(() => activeConnection.value?.runtime?.state === 'connected')
const adminUnlocked = computed(() => settings.adminUnlocked)

const brokerMap = computed(() => {
  const map = new Map<number, BrokerInfo>()
  for (const broker of detail.value?.brokers ?? []) map.set(broker.id, broker)
  return map
})

const allPartitionRows = computed<PartitionRowView[]>(() =>
  buildPartitionRows(detail.value?.partitions ?? [], detail.value?.brokers ?? []),
)

const partitionRows = computed<PartitionRowView[]>(() =>
  filterPartitionRows(allPartitionRows.value, partitionFilter.value),
)

const partitionFilterCounts = computed(() => countPartitionsByFilter(allPartitionRows.value))

const visiblePartitionRows = computed<PartitionRowView[]>(() =>
  partitionRows.value.slice(0, partitionRenderLimit.value),
)

const hiddenPartitionCount = computed(() =>
  Math.max(0, partitionRows.value.length - visiblePartitionRows.value.length),
)

const replicationFactor = computed(() =>
  referenceReplicaCount(detail.value?.partitions ?? []),
)

const abnormalPartitionCount = computed(
  () => allPartitionRows.value.filter((row) => !row.healthy).length,
)

const partitionDrawerOpen = ref(false)
const selectedPartitionId = ref<number | null>(null)
const partitionDrawerEl = ref<HTMLElement | null>(null)

const drawerPartition = computed<PartitionRowView | null>(() => {
  const id = selectedPartitionId.value
  if (id === null) return null
  return allPartitionRows.value.find((row) => row.id === id) ?? null
})

function openPartitionDrawer(row: PartitionRowView): void {
  selectedPartitionId.value = row.id
  partitionDrawerOpen.value = true
}

function closePartitionDrawer(): void {
  partitionDrawerOpen.value = false
  selectedPartitionId.value = null
}

useDialog(partitionDrawerOpen, closePartitionDrawer, partitionDrawerEl)

const brokerInfoOpen = ref(false)
const brokerInfoId = ref<number | null>(null)
const brokerInfoModal = ref<HTMLElement | null>(null)

const brokerInfoView = computed(() => {
  const id = brokerInfoId.value
  if (id === null) return null
  const broker = brokerMap.value.get(id) ?? null
  return {
    id,
    broker,
    address: broker ? `${broker.host}:${broker.port}` : '',
  }
})

function openBrokerInfo(id: number): void {
  brokerInfoId.value = id
  brokerInfoOpen.value = true
}

function closeBrokerInfo(): void {
  brokerInfoOpen.value = false
  brokerInfoId.value = null
}

useDialog(brokerInfoOpen, closeBrokerInfo, brokerInfoModal)

function jumpToPartitionMessages(partitionId: number): void {
  insightPartition.value = partitionId
  insightOffsetMode.value = 'latest'
  insightStartOffset.value = null
  consumerFocusGroupId.value = null
  insightSeq.value += 1
  detailTab.value = 'messages'
  closePartitionDrawer()
}

function openMessagesFromConsumers(payload: {
  topic: string
  partition: number
  offsetMode: 'latest' | 'offset'
  startOffset?: number | null
}): void {
  insightPartition.value = payload.partition
  insightOffsetMode.value = payload.offsetMode
  insightStartOffset.value = payload.startOffset ?? null
  consumerFocusGroupId.value = null
  insightSeq.value += 1
  detailTab.value = 'messages'
}

function openConsumersFromMessage(payload: {
  topic: string
  partition: number
  focusGroupId?: string | null
}): void {
  insightPartition.value = payload.partition
  consumerFocusGroupId.value = payload.focusGroupId ?? null
  insightSeq.value += 1
  detailTab.value = 'consumers'
}

function handleOpenGroup(groupId: string): void {
  if (groupId) emit('open-group', groupId)
}

function showMorePartitions(): void {
  partitionRenderLimit.value += 200
}

watch([() => detail.value?.name, partitionFilter], () => {
  partitionRenderLimit.value = 200
})

const headerTopic = computed(() => {
  const name = props.selectedTopicName || ''
  if (!name) return null
  const internal =
    detail.value?.internal ??
    topics.value.find((topic) => topic.name === name)?.internal ??
    false
  return { name, internal }
})

const headerTitle = computed(() => headerTopic.value?.name ?? 'Topics')
const isDetailView = computed(() => !!headerTopic.value)

function recordCustomConfigCount(data: TopicDetail): void {
  const count = data.configs.filter(
    (item) => item.source === 'DYNAMIC_TOPIC' && !item.is_default,
  ).length
  const next = new Map(customConfigCountByName.value)
  next.set(data.name, count)
  customConfigCountByName.value = next
}

const adminStateTitle = computed(() =>
  adminUnlocked.value
    ? '高级管理已启用：创建 Topic、修改配置、增加 Partition、删除 Topic 仍会逐次弹出二次确认；删除不可恢复。'
    : '当前为只读模式。创建 Topic、修改配置、增加 Partition 与删除默认关闭；点击右上角「启用管理操作」后才可执行。',
)

const dynamicConfigCount = computed(
  () =>
    detail.value?.configs.filter(
      (item) => item.source === 'DYNAMIC_TOPIC' && !item.is_default,
    ).length ?? 0,
)

const configRows = computed<TopicConfigRowView[]>(() =>
  buildTopicConfigRows(detail.value?.configs ?? [], configFilterKind.value, configFilter.value),
)

const configFilterCounts = computed(() => countConfigsByFilter(detail.value?.configs ?? []))

const detailTabs = computed(() => [
  { id: 'overview' as const, label: '概览', count: null as number | null },
  { id: 'partitions' as const, label: 'Partitions', count: detail.value?.partitions.length ?? null },
  { id: 'configs' as const, label: '配置', count: detail.value?.configs.length ?? null },
  { id: 'consumers' as const, label: '消费者', count: null as number | null },
  { id: 'messages' as const, label: '消息查询', count: null as number | null },
])

const configDocTip = ref<{ doc: KafkaConfigDoc; x: number; y: number } | null>(null)

function showConfigDocTip(doc: KafkaConfigDoc, event: MouseEvent | FocusEvent): void {
  const target = event.currentTarget as HTMLElement | null
  const rect = target?.getBoundingClientRect()
  const viewportWidth = typeof window === 'undefined' ? 1024 : window.innerWidth
  const viewportHeight = typeof window === 'undefined' ? 768 : window.innerHeight
  const x = rect ? Math.min(Math.max(8, rect.left), Math.max(8, viewportWidth - 320)) : 16
  const below = rect ? rect.bottom + 6 : 16
  const y = rect && below + 220 > viewportHeight ? Math.max(8, rect.top - 216) : below
  configDocTip.value = { doc, x, y }
}

function hideConfigDocTip(): void {
  configDocTip.value = null
}

function setNotice(message: string): void {
  notice.value = message
  if (noticeTimer) window.clearTimeout(noticeTimer)
  noticeTimer = window.setTimeout(() => {
    notice.value = ''
  }, 5000)
}

function copyFallback(text: string): boolean {
  const area = document.createElement('textarea')
  area.value = text
  area.style.position = 'fixed'
  area.style.top = '-9999px'
  area.style.opacity = '0'
  document.body.appendChild(area)
  area.select()
  let ok = false
  try {
    ok = document.execCommand('copy')
  } catch {
    ok = false
  }
  area.remove()
  return ok
}

async function copyText(text: string, label: string): Promise<void> {
  if (!text) return
  let ok = false
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text)
      ok = true
    }
  } catch {
    ok = false
  }
  if (!ok) ok = copyFallback(text)
  if (ok) setNotice(`已复制 ${label}`)
  else setNotice(`复制 ${label} 失败：浏览器拒绝访问剪贴板，请手动选择文本复制`)
}

function statusLabel(state?: string): string {
  if (state === 'connected') return '已连接'
  if (state === 'error') return '连接失败'
  return '未连接'
}

function quickPlaceholder(key: string): string {
  return COMMON_CONFIGS.find((item) => item.key === key)?.placeholder ?? '配置值'
}

let listSeq = 0
let detailSeq = 0

function clearDetail(): void {
  detailSeq += 1
  detail.value = null
  detailLoading.value = false
  detailError.value = ''
  partitionFilter.value = 'all'
  partitionRenderLimit.value = 200
  partitionDrawerOpen.value = false
  selectedPartitionId.value = null
  brokerInfoOpen.value = false
  brokerInfoId.value = null
  configFilter.value = ''
  configFilterKind.value = 'all'
  configDocTip.value = null
  consumerFocusGroupId.value = null
  detailTab.value = 'overview'
}

async function loadDetail(topicName: string, silent = false): Promise<void> {
  const connectionId = activeConnectionId.value
  if (!isConnected.value || !connectionId || !topicName) {
    clearDetail()
    return
  }
  const seq = ++detailSeq
  const refreshingCurrent = detail.value?.name === topicName
  if (!silent) detailLoading.value = true
  detailError.value = ''
  try {
    const data = await getTopicDetail(connectionId, topicName)
    if (seq !== detailSeq) return
    selectedTopic.value = topicName
    detail.value = data
    recordCustomConfigCount(data)
  } catch (err) {
    if (seq !== detailSeq) return
    const message = connectionErrorMessage(err)
    if (refreshingCurrent) {
      detailError.value = ''
      setNotice(`刷新 Topic「${topicName}」详情失败：${message}`)
    } else {
      detail.value = null
      detailError.value = message
    }
  } finally {
    if (seq === detailSeq) detailLoading.value = false
  }
}

function refreshDetail(): void {
  const name = props.selectedTopicName || detail.value?.name
  if (!name) return
  void loadDetail(name)
}

function manageActionTitle(): string {
  if (!adminUnlocked.value) return '请先启用 Topic 管理操作'
  if (!detail.value) return '正在读取 Topic 详情…'
  return ''
}

function openTopicDetail(topicName: string): void {
  if (!topicName) {
    emit('select-topic', '')
    return
  }
  if (pendingFocus && pendingFocus.topic !== topicName) pendingFocus = null
  emit('select-topic', topicName)
}

async function refreshTopics(preferredTopic?: string, force = false): Promise<void> {
  if (!isConnected.value || !activeConnectionId.value) {
    topics.value = []
    listError.value = ''
    listLoaded.value = true
    clearDetail()
    return
  }
  const connectionId = activeConnectionId.value
  const seq = ++listSeq
  listLoading.value = true
  listError.value = ''
  try {
    const data = await listTopics(connectionId, { force })
    if (seq !== listSeq) return
    topics.value = data
    listLoaded.value = true
    if (preferredTopic && data.some((topic) => topic.name === preferredTopic)) {
      openTopicDetail(preferredTopic)
    }
  } catch (err) {
    if (seq !== listSeq) return
    listError.value = connectionErrorMessage(err)
    topics.value = []
    clearDetail()
  } finally {
    if (seq === listSeq) listLoading.value = false
  }
}

function resetForConnection(): void {
  listSeq += 1
  topics.value = []
  customConfigCountByName.value = new Map()
  listLoaded.value = false
  listError.value = ''
  listLoading.value = false
  searchQuery.value = ''
  debouncedSearch.value = ''
  filterOpen.value = false
  page.value = 1
  selectedTopic.value = ''
  clearDetail()
}

watch(
  () =>
    [
      activeConnectionId.value,
      activeConnection.value?.runtime?.state,
      activeConnection.value?.runtime?.connected_at_ms,
    ] as const,
  ([connectionId, state], previous) => {
    if (!previous || previous[0] !== connectionId) resetForConnection()
    if (connectionId && state === 'connected') {
      void refreshTopics()
    } else {
      topics.value = []
      listLoaded.value = true
      listError.value = ''
      selectedTopic.value = ''
      clearDetail()
    }
  },
  { immediate: true },
)

// 详情元数据仅在进入详情（props.selectedTopicName 有值）时按需加载。
watch(
  () => props.selectedTopicName,
  (name) => {
    selectedTopic.value = name ?? ''
    if (!name) {
      clearDetail()
      return
    }
    if (detail.value?.name === name) return
    clearDetail()
    selectedTopic.value = name
    void loadDetail(name)
  },
  { immediate: true },
)

function applyInsightFocus(focus: InsightFocus): void {
  if (detail.value?.name !== focus.topic) {
    pendingFocus = focus
    return
  }
  pendingFocus = null
  detailTab.value = focus.tab
  insightPartition.value = focus.partition ?? null
  insightOffsetMode.value = focus.offsetMode ?? 'latest'
  insightStartOffset.value = focus.startOffset ?? null
  consumerFocusGroupId.value = null
  insightSeq.value = focus.seq
}

watch(
  () => props.insightFocus,
  (focus) => {
    if (focus) applyInsightFocus(focus)
  },
  { immediate: true },
)

watch(detail, (value) => {
  if (value && pendingFocus) applyInsightFocus(pendingFocus)
})

onMounted(() => {
  if (!activeConnection.value) void loadConnections({ silent: true })
})

onUnmounted(() => {
  if (noticeTimer) window.clearTimeout(noticeTimer)
  if (searchTimer) window.clearTimeout(searchTimer)
})

async function toggleAdminMode(): Promise<void> {
  if (settings.adminUnlocked) {
    const previous = settings.adminUnlocked
    settings.adminUnlocked = false
    const ok = await saveSettings()
    if (!ok) {
      settings.adminUnlocked = previous
      setNotice(`锁定管理操作失败：${storageState.error || '无法保存设置'}`)
      return
    }
    setNotice('已锁定 Topic 管理操作，当前恢复只读模式')
    return
  }
  askConfirm({
    title: '启用 Topic 管理操作',
    message:
      '启用后允许在当前集群创建 Topic、修改 Topic 配置、增加 Partition 与删除 Topic。所有变更仍会逐次二次确认；删除属于不可逆操作。',
    detail: '请确认当前连接的集群与操作权限；该开关保存在插件设置中，默认关闭。',
    confirmLabel: '启用管理操作',
    danger: true,
    action: async () => {
      settings.adminUnlocked = true
      const ok = await saveSettings()
      if (!ok) {
        settings.adminUnlocked = false
        throw new Error(storageState.error || '无法保存设置')
      }
      setNotice('已启用 Topic 管理操作')
    },
  })
}

// 创建 Topic
const createOpen = ref(false)
const createModal = ref<HTMLElement | null>(null)
const createForm = reactive({
  name: '',
  partitions: 1,
  replication_factor: 1,
})
const createRows = ref<ConfigRow[]>([])
const createQuickKey = ref('')
const createQuickValue = ref('')
const createError = ref('')
const createBusy = ref(false)

function openCreate(): void {
  if (!adminUnlocked.value) return
  createForm.name = ''
  createForm.partitions = 1
  createForm.replication_factor = 1
  createRows.value = []
  createQuickKey.value = ''
  createQuickValue.value = ''
  createError.value = ''
  createOpen.value = true
}

function closeCreate(): void {
  if (createBusy.value) return
  createOpen.value = false
  createError.value = ''
}

useDialog(createOpen, closeCreate, createModal)

function addQuickCreateConfig(): void {
  createError.value = ''
  const key = createQuickKey.value
  const value = createQuickValue.value
  if (!key || !value.trim()) return
  if (createRows.value.some((row) => row.key.trim() === key)) {
    createError.value = `配置项「${key}」已存在`
    return
  }
  createRows.value.push({ key, value })
  createQuickValue.value = ''
}

function addCustomCreateRow(): void {
  createError.value = ''
  createRows.value.push({ key: '', value: '' })
}

function removeCreateRow(index: number): void {
  createRows.value.splice(index, 1)
}

function validateCreate(): string {
  const name = createForm.name
  if (!name.trim()) return '请填写 Topic Name'
  if (name !== name.trim()) return 'Topic Name 不能包含首尾空白'
  const partitions = Number(createForm.partitions)
  if (!Number.isInteger(partitions) || partitions < 1) {
    return 'Partition 数量必须是大于等于 1 的整数'
  }
  const replication = Number(createForm.replication_factor)
  if (!Number.isInteger(replication) || replication < 1) {
    return 'Replication Factor 必须是大于等于 1 的整数'
  }
  const seen = new Set<string>()
  for (const row of createRows.value) {
    const key = row.key.trim()
    if (!key) return '配置项名称不能为空'
    if (seen.has(key)) return `配置项「${key}」重复`
    seen.add(key)
    if (!row.value.trim()) return `配置项「${key}」的值不能为空`
  }
  return ''
}

function submitCreate(): void {
  createError.value = validateCreate()
  if (createError.value) return
  const name = createForm.name
  const configs: Record<string, string> = {}
  for (const row of createRows.value) configs[row.key.trim()] = row.value
  const configLines = Object.entries(configs).map(([key, value]) => `${key} = ${value}`)
  askConfirm({
    title: '确认创建 Topic',
    message: `将创建 Topic「${name}」：${createForm.partitions} 个 Partition，Replication Factor ${createForm.replication_factor}，自定义配置 ${configLines.length} 项。`,
    detail: configLines.length
      ? `配置项：\n${configLines.join('\n')}`
      : '未配置额外 Topic 参数，将使用 Broker 默认值。',
    confirmLabel: '创建 Topic',
    danger: true,
    action: async () => {
      createBusy.value = true
      try {
        await createTopic(activeConnectionId.value, {
          name,
          partitions: Number(createForm.partitions),
          replication_factor: Number(createForm.replication_factor),
          configs,
          confirm: true,
        })
        createOpen.value = false
        createError.value = ''
        setNotice(`Topic「${name}」已创建`)
        await refreshTopics(name, true)
      } catch (err) {
        createError.value = connectionErrorMessage(err)
        throw err
      } finally {
        createBusy.value = false
      }
    },
  })
}

// 查看完整配置值（长值默认省略，点击后完整查看与复制）
const configValueOpen = ref(false)
const configValueModal = ref<HTMLElement | null>(null)
const configValueTarget = ref<TopicConfigRowView | null>(null)

function openConfigValue(row: TopicConfigRowView): void {
  if (row.isSensitive || !row.hasValue) return
  configValueTarget.value = row
  configValueOpen.value = true
}

function closeConfigValue(): void {
  configValueOpen.value = false
  configValueTarget.value = null
}

useDialog(configValueOpen, closeConfigValue, configValueModal)

// 修改 Topic 配置
const configEditOpen = ref(false)
const configEditModal = ref<HTMLElement | null>(null)
const configEditTopic = ref('')
const configEditRows = ref<TopicConfigEditRow[]>([])
const configEditQuickKey = ref('')
const configEditQuickValue = ref('')
const configEditError = ref('')
const configEditBusy = ref(false)
const configEditResult = ref<ConfigUpdateResultView | null>(null)

const configEditRowWarnings = computed(() =>
  configEditRows.value.map((row) =>
    configRiskWarnings(row.isNew ? row.name.trim() : row.name, {
      reset: !row.isNew && row.reset,
    }),
  ),
)

const configEditDiff = computed(() =>
  buildConfigDiffRows(configEditRows.value, detail.value?.configs ?? []),
)

const configEditWarnings = computed(() => collectDiffRiskWarnings(configEditDiff.value))

function openConfigEdit(focus?: { name: string; reset?: boolean }): void {
  if (!adminUnlocked.value || !detail.value) return
  configEditTopic.value = detail.value.name
  const rows: TopicConfigEditRow[] = detail.value.configs
    .filter(
      (item) =>
        item.source === 'DYNAMIC_TOPIC' && !item.is_read_only && !item.is_sensitive,
    )
    .map((item) => ({
      name: item.name,
      value: item.value ?? '',
      original: item.value ?? '',
      isNew: false,
      reset: false,
      canReset: true,
    }))
  if (focus) {
    const existing = rows.find((row) => row.name === focus.name)
    if (existing) {
      if (focus.reset && existing.canReset) existing.reset = true
    } else {
      const item = detail.value.configs.find((config) => config.name === focus.name)
      if (item && !item.is_read_only && !item.is_sensitive) {
        rows.push({
          name: item.name,
          value: item.value ?? '',
          original: item.value ?? '',
          isNew: false,
          reset: false,
          canReset: item.source === 'DYNAMIC_TOPIC',
        })
      }
    }
  }
  configEditRows.value = rows
  configEditQuickKey.value = ''
  configEditQuickValue.value = ''
  configEditError.value = ''
  configEditResult.value = null
  configEditOpen.value = true
}

function editConfigRow(row: TopicConfigRowView): void {
  openConfigEdit({ name: row.name })
}

function resetConfigRow(row: TopicConfigRowView): void {
  openConfigEdit({ name: row.name, reset: true })
}

function closeConfigEdit(): void {
  if (configEditBusy.value) return
  configEditOpen.value = false
  configEditError.value = ''
  configEditResult.value = null
}

useDialog(configEditOpen, closeConfigEdit, configEditModal)

function addQuickConfigEdit(): void {
  configEditError.value = ''
  configEditResult.value = null
  const key = configEditQuickKey.value
  const value = configEditQuickValue.value
  if (!key || !value.trim()) return
  const existing = configEditRows.value.find((row) => row.name === key)
  if (existing) {
    existing.reset = false
    existing.value = value
    configEditQuickValue.value = ''
    return
  }
  configEditRows.value.push({
    name: key,
    value,
    isNew: true,
    reset: false,
  })
  configEditQuickValue.value = ''
}

function addCustomConfigEditRow(): void {
  configEditError.value = ''
  configEditResult.value = null
  configEditRows.value.push({
    name: '',
    value: '',
    isNew: true,
    reset: false,
  })
}

function removeConfigEditRow(index: number): void {
  const row = configEditRows.value[index]
  if (!row || !row.isNew) return
  configEditResult.value = null
  configEditRows.value.splice(index, 1)
}

function toggleConfigReset(row: TopicConfigEditRow): void {
  if (row.isNew || row.canReset === false) return
  configEditResult.value = null
  row.reset = !row.reset
}

function buildConfigChanges(): { changes: TopicConfigChange[]; error: string } {
  const changes: TopicConfigChange[] = []
  const seen = new Set<string>()
  for (const row of configEditRows.value) {
    const name = row.isNew ? row.name.trim() : row.name
    if (!name) return { changes, error: '配置项名称不能为空' }
    if (seen.has(name)) return { changes, error: `配置项「${name}」重复` }
    seen.add(name)
    if (!row.isNew && row.reset) {
      changes.push({ name, value: null })
      continue
    }
    if (row.isNew) {
      if (!row.value.trim()) return { changes, error: `配置项「${name}」的值不能为空` }
      changes.push({ name, value: row.value })
      continue
    }
    if (row.value !== row.original) {
      changes.push({
        name,
        value: row.value.trim() === '' ? null : row.value,
      })
    }
  }
  if (!changes.length) return { changes, error: '没有配置变更' }
  return { changes, error: '' }
}

function submitConfigEdit(): void {
  const { changes, error } = buildConfigChanges()
  configEditError.value = error
  if (error) return
  const topic = configEditTopic.value
  const diffLines = configEditDiff.value.map((diff) => {
    const suffix = diff.isReset ? '（恢复默认）' : ''
    return `${diff.name}: ${diff.originalDisplay} → ${diff.newDisplay}${suffix}`
  })
  const detailLines = diffLines.length
    ? diffLines
    : changes.map((change) => {
        if (change.value === null || change.value === '') {
          return `${change.name} → 恢复默认`
        }
        return `${change.name} = ${change.value}`
      })
  if (configEditWarnings.value.length) {
    detailLines.push('', '风险提示：')
    for (const warning of configEditWarnings.value) {
      detailLines.push(`- [${warning.label}] ${warning.text}`)
    }
  }
  detailLines.push('', '保存后将重新读取 Broker 实际配置校验生效结果。')
  askConfirm({
    title: '确认修改 Topic 配置',
    message: `将修改 Topic「${topic}」的 ${changes.length} 项配置。未提交的动态配置会保留，不会被重置。`,
    detail: detailLines.join('\n'),
    confirmLabel: '保存配置',
    danger: true,
    action: async () => {
      configEditBusy.value = true
      configEditError.value = ''
      configEditResult.value = null
      const beforeConfigs = detail.value?.configs ?? []
      try {
        const result = await updateTopicConfig(activeConnectionId.value, topic, changes, true)
        const view = classifyTopicConfigUpdateResult(result, changes, beforeConfigs)
        configEditResult.value = view
        // 无论请求返回成功与否，都重新读取 Broker 实际配置，避免只凭请求结果假设生效。
        await refreshTopics(undefined, true)
        if (props.selectedTopicName === topic) await loadDetail(topic, true)
        if (view.status === 'success') {
          configEditOpen.value = false
          configEditResult.value = null
          setNotice(`Topic「${topic}」配置修改成功，已从 Broker 读回确认全部 ${changes.length} 项变更`)
        } else {
          setNotice(`Topic「${topic}」配置修改结果：${view.title}（已重新读取 Broker 实际配置）`)
        }
      } catch (err) {
        const view = classifyTopicConfigUpdateError(err, changes, beforeConfigs)
        configEditResult.value = view
        await refreshTopics(undefined, true)
        if (props.selectedTopicName === topic) await loadDetail(topic, true)
        setNotice(`Topic「${topic}」配置修改结果：${view.title}（已重新读取 Broker 实际配置）`)
      } finally {
        configEditBusy.value = false
      }
    },
  })
}

// 增加 Partition
const addPartitionsOpen = ref(false)
const addPartitionsModal = ref<HTMLElement | null>(null)
const addPartitionsTopic = ref('')
const addPartitionsCurrent = ref(0)
const addPartitionsCount = ref(1)
const addPartitionsError = ref('')
const addPartitionsBusy = ref(false)

function openAddPartitions(): void {
  if (!adminUnlocked.value || !detail.value) return
  addPartitionsTopic.value = detail.value.name
  addPartitionsCurrent.value = detail.value.partitions.length
  addPartitionsCount.value = detail.value.partitions.length + 1
  addPartitionsError.value = ''
  addPartitionsOpen.value = true
}

function closeAddPartitions(): void {
  if (addPartitionsBusy.value) return
  addPartitionsOpen.value = false
  addPartitionsError.value = ''
}

useDialog(addPartitionsOpen, closeAddPartitions, addPartitionsModal)

function submitAddPartitions(): void {
  addPartitionsError.value = ''
  const next = Number(addPartitionsCount.value)
  if (!Number.isInteger(next) || next <= addPartitionsCurrent.value) {
    addPartitionsError.value = `新的 Partition 数量必须大于当前数量（当前 ${addPartitionsCurrent.value}）`
    return
  }
  const topic = addPartitionsTopic.value
  const previous = addPartitionsCurrent.value
  askConfirm({
    title: '确认增加 Partition',
    message: `Topic「${topic}」将从 ${previous} 个 Partition 增加到 ${next} 个。`,
    detail:
      'Kafka 不支持减少 Partition，此操作不可撤销。新增分区后已有消息不会重新分布，但新消息可按 Key 写入新分区。',
    confirmLabel: '增加 Partition',
    danger: true,
    action: async () => {
      addPartitionsBusy.value = true
      try {
        await addTopicPartitions(activeConnectionId.value, topic, next, true)
        addPartitionsOpen.value = false
        addPartitionsError.value = ''
        setNotice(`Topic「${topic}」已增加到 ${next} 个 Partition`)
        await refreshTopics(undefined, true)
        if (props.selectedTopicName === topic) await loadDetail(topic, true)
      } catch (err) {
        addPartitionsError.value = connectionErrorMessage(err)
        throw err
      } finally {
        addPartitionsBusy.value = false
      }
    },
  })
}

// 删除 Topic（危险操作：输入完整 Topic 名称）
function requestDeleteTopic(topicName?: string): void {
  if (!adminUnlocked.value) return
  const topic = topicName ?? detail.value?.name
  if (!topic) return
  if (topic.startsWith('__')) {
    setNotice('内部 Topic 由 Kafka 管理，禁止通过插件删除')
    return
  }
  askConfirm({
    title: `删除 Topic「${topic}」`,
    message:
      '此操作不可逆：将永久删除该 Topic 的全部分区、消息数据与配置，删除后无法恢复。',
    detail:
      '请确认目标集群与 Topic 名称。删除期间 Producer / Consumer 可能失败；如果集群开启了删除保护，Broker 会返回真实错误。',
    confirmLabel: '永久删除 Topic',
    danger: true,
    requireText: topic,
    action: async () => {
      try {
        await deleteTopic(activeConnectionId.value, topic, true, topic)
        setNotice(`Topic「${topic}」已删除`)
          if (selectedTopic.value === topic) {
            selectedTopic.value = ''
            clearDetail()
            emit('select-topic', '')
          }
        await refreshTopics(undefined, true)
      } catch (err) {
        throw err
      }
    },
  })
}
</script>

<template>
  <section class="topics">
    <SectionHeader :title="headerTitle" :compact="isDetailView">
      <template #title>
        <template v-if="headerTopic">
          <span class="topic-title-text">{{ headerTopic.name }}</span>
          <button
            class="icon-btn"
            type="button"
            title="复制 Topic 名称"
            aria-label="复制 Topic 名称"
            @click="copyText(headerTopic.name, 'Topic 名称')"
          >
            <PluginIcon name="copy" :size="13" />
          </button>
          <span v-if="headerTopic.internal" class="tag">内部 Topic</span>
        </template>
        <template v-else>
          <span>Topics</span>
          <span class="count-pill" :title="`共 ${topics.length} 个 Topic`">{{ topics.length }}</span>
        </template>
      </template>
      <template #subtitle>
        <span v-if="isDetailView && activeConnection" class="topic-cluster">
          <span class="topic-cluster-name">{{ activeConnection.name }}</span>
          <span class="topic-cluster-sep" aria-hidden="true">·</span>
          <code class="topic-cluster-bootstrap">{{ activeConnection.bootstrap_servers }}</code>
          <button
            class="icon-btn"
            type="button"
            title="复制 Bootstrap Servers"
            aria-label="复制 Bootstrap Servers"
            @click="copyText(activeConnection.bootstrap_servers ?? '', 'Bootstrap Servers')"
          >
            <PluginIcon name="copy" :size="12" />
          </button>
        </span>
        <span v-else class="muted">
          在完整工作区搜索、筛选与收藏 Topic；进入详情后查看分区、配置、消费者与消息。
        </span>
      </template>
      <template #actions>
        <span
          class="admin-state"
          :class="adminUnlocked ? 'unlocked' : 'locked'"
          :title="adminStateTitle"
          :aria-label="adminStateTitle"
        >
          <PluginIcon v-if="!adminUnlocked" name="lock" :size="11" />
          <span v-else class="admin-dot" aria-hidden="true"></span>
          {{ adminUnlocked ? '管理已启用' : '只读模式' }}
        </span>
        <button class="btn small" type="button" @click="toggleAdminMode">
          {{ adminUnlocked ? '锁定管理操作' : '启用管理操作' }}
        </button>
        <template v-if="!isDetailView">
          <button
            class="btn small ghost"
            type="button"
            :disabled="listLoading"
            :aria-busy="listLoading"
            @click="refreshTopics(undefined, true)"
          >
            <PluginIcon name="refresh" :size="12" :class="{ 'icon-spin': listLoading }" />
            {{ listLoading ? '刷新中…' : '刷新' }}
          </button>
          <button
            class="btn small primary"
            type="button"
            :disabled="!adminUnlocked"
            :title="!adminUnlocked ? '请先启用 Topic 管理操作' : ''"
            @click="openCreate"
          >
            新建 Topic
          </button>
        </template>
        <template v-else>
          <span class="action-divider" aria-hidden="true"></span>
          <button
            class="btn small ghost"
            type="button"
            :disabled="detailLoading"
            :aria-busy="detailLoading"
            :title="detailLoading ? '正在刷新 Topic 详情' : '刷新 Topic 详情'"
            @click="refreshDetail"
          >
            <PluginIcon name="refresh" :size="12" :class="{ 'icon-spin': detailLoading }" />
            {{ detailLoading ? '刷新中…' : '刷新' }}
          </button>
          <button
            class="btn small ghost"
            type="button"
            :disabled="!adminUnlocked || !detail"
            :title="manageActionTitle()"
            @click="openConfigEdit()"
          >
            修改配置
          </button>
          <button
            class="btn small ghost"
            type="button"
            :disabled="!adminUnlocked || !detail"
            :title="manageActionTitle()"
            @click="openAddPartitions"
          >
            增加 Partition
          </button>
          <button
            class="btn small ghost danger"
            type="button"
            :disabled="!adminUnlocked || !detail || detail.internal"
            :title="
              detail?.internal
                ? '内部 Topic 由 Kafka 管理，禁止删除'
                : manageActionTitle()
            "
            @click="requestDeleteTopic(detail?.name)"
          >
            删除 Topic
          </button>
        </template>
      </template>
    </SectionHeader>

    <p v-if="notice" class="banner ok" role="status">{{ notice }}</p>

    <EmptyPanel
      v-if="!isConnected"
      icon="list"
      title="连接 Kafka 集群后管理 Topic"
      :description="
        activeConnection
          ? `当前集群「${activeConnection.name}」状态：${statusLabel(activeConnection.runtime?.state)}。请先在 Kafka 集群页连接后再查看 Topic。`
          : '请先在 Kafka 集群页新建并连接 Kafka 集群。'
      "
      note="Topic 管理只读取真实 Kafka；未连接时不会显示模拟数据。"
    />

    <template v-else>
      <p v-if="adminUnlocked" class="banner warning" role="status">
        高级管理已启用：创建 Topic、修改配置、增加 Partition、删除 Topic 仍会逐次弹出二次确认；删除不可恢复。
      </p>

      <!-- Topic 列表首页（完整宽度） -->
      <div v-if="!isDetailView" class="topic-list-view">
        <div class="list-toolbar">
          <div class="search-wrap">
            <PluginIcon name="search" :size="14" />
            <input
              v-model="searchQuery"
              class="input search-input"
              type="search"
              placeholder="搜索 Topic 名称…"
              aria-label="搜索 Topic 名称"
            />
          </div>
          <button
            class="btn small"
            :class="{ 'toolbar-active': filterOpen }"
            type="button"
            :aria-expanded="filterOpen"
            @click="filterOpen = !filterOpen"
          >
            <PluginIcon name="filter" :size="12" />
            筛选
            <span v-if="hasTopicFilters" class="filter-dot" aria-hidden="true"></span>
          </button>
          <button
            class="btn small"
            :class="{ 'toolbar-active': topicOnlyFavorite }"
            type="button"
            :aria-pressed="topicOnlyFavorite"
            @click="setTopicOnlyFavorite(!topicOnlyFavorite); page = 1"
          >
            <PluginIcon name="star" :size="12" />
            收藏筛选
            <span class="filter-count">{{ favoriteTopicSet.size }}</span>
          </button>
          <span class="toolbar-spacer"></span>
          <span class="list-summary">共 {{ topics.length }} 个 · 匹配 {{ topicQuery.matched }} 个</span>
        </div>

        <div v-if="filterOpen" class="card filter-panel">
          <label class="field-inline">
            <span>排序</span>
            <select
              class="input compact-select"
              :value="topicSort"
              aria-label="Topic 排序方式"
              @change="setTopicSort(($event.target as HTMLSelectElement).value as TopicSortMode); page = 1"
            >
              <option value="name">名称 A → Z</option>
              <option value="name-desc">名称 Z → A</option>
              <option value="partitions-desc">Partition 多 → 少</option>
              <option value="partitions-asc">Partition 少 → 多</option>
              <option value="recent">最近访问优先</option>
            </select>
          </label>
          <label class="check-row">
            <input
              type="checkbox"
              :checked="showInternal"
              aria-label="显示内部 Topic"
              @change="setHideInternal(!($event.target as HTMLInputElement).checked); page = 1"
            />
            <span>显示内部 Topic</span>
          </label>
          <label class="check-row">
            <input
              v-model="onlyError"
              type="checkbox"
              aria-label="只看元数据异常"
              @change="page = 1"
            />
            <span>只看元数据异常</span>
          </label>
          <button v-if="hasTopicFilters" class="btn small" type="button" @click="clearTopicFilters">
            清空筛选
          </button>
        </div>

        <p v-if="listError" class="error-inline" role="alert">{{ listError }}</p>

        <StatePanel
          v-if="listLoading && !topics.length"
          kind="loading"
          title="正在读取 Topic 列表…"
        />
        <StatePanel
          v-else-if="listError && !topics.length"
          kind="error"
          icon="list"
          title="读取 Topic 列表失败"
          :description="listError"
        >
          <template #action>
            <button class="btn" type="button" :disabled="listLoading" @click="refreshTopics(undefined, true)">
              重试
            </button>
          </template>
        </StatePanel>
        <StatePanel
          v-else-if="listLoaded && !topics.length"
          kind="empty"
          icon="list"
          title="该集群暂无 Topic"
          :description="`当前集群没有可展示的 Topic。${
            adminUnlocked ? '可以创建第一个 Topic。' : '启用管理操作后可创建 Topic。'
          }`"
        >
          <template #action>
            <button
              class="btn primary"
              type="button"
              :disabled="!adminUnlocked"
              @click="openCreate"
            >
              创建 Topic
            </button>
          </template>
        </StatePanel>
        <div v-else class="card table-card">
          <div class="table-wrap topic-table-wrap">
            <table class="data-table topic-table">
              <thead>
                <tr>
                  <th class="fav-col" aria-label="收藏"></th>
                  <th>
                    <button
                      class="sort-head"
                      type="button"
                      :aria-label="topicSort === 'name-desc' ? '按名称降序排列' : '按名称升序排列'"
                      @click="toggleSort('name')"
                    >
                      Topic 名称
                      <span
                        class="sort-arrow"
                        :class="{ active: topicSort === 'name' || topicSort === 'name-desc' }"
                      >{{ topicSort === 'name-desc' ? '↓' : '↑' }}</span>
                    </button>
                  </th>
                  <th>
                    <button class="sort-head" type="button" @click="toggleSort('partitions-desc')">
                      Partition 数量
                      <span
                        class="sort-arrow"
                        :class="{ active: topicSort === 'partitions-desc' || topicSort === 'partitions-asc' }"
                      >{{ topicSort === 'partitions-asc' ? '↑' : '↓' }}</span>
                    </button>
                  </th>
                  <th>Replication Factor</th>
                  <th>Topic 状态</th>
                  <th>自定义配置数量</th>
                  <th v-if="hasRecentData">最近访问</th>
                </tr>
              </thead>
              <tbody>
                <tr
                  v-for="row in visibleTopics"
                  :key="row.name"
                  class="topic-row"
                  :class="{ 'row-error': row.status === 'error' }"
                  tabindex="0"
                  @click="openTopicDetail(row.name)"
                  @keydown.enter.self="openTopicDetail(row.name)"
                >
                  <td class="fav-col">
                    <button
                      class="topic-star"
                      type="button"
                      :aria-label="row.favorite ? '取消收藏' : '收藏 Topic'"
                      :title="row.favorite ? '取消收藏' : '收藏 Topic'"
                      @click.stop="toggleTopicFavorite(row.name)"
                    >
                      <PluginIcon name="star" :size="13" :class="{ filled: row.favorite }" />
                    </button>
                  </td>
                  <td class="name-col">
                    <div class="topic-name-cell">
                      <button
                        class="topic-name-btn"
                        type="button"
                        :title="row.name"
                        @click.stop="openTopicDetail(row.name)"
                      >{{ row.name }}</button>
                      <button
                        class="icon-btn topic-copy-btn"
                        type="button"
                        title="复制 Topic 名称"
                        aria-label="复制 Topic 名称"
                        @click.stop="copyText(row.name, 'Topic 名称')"
                      >
                        <PluginIcon name="copy" :size="12" />
                      </button>
                      <span v-if="row.error" class="row-error-hint" :title="row.error">元数据异常</span>
                    </div>
                  </td>
                  <td class="num-col">{{ row.partitions }}</td>
                  <td class="num-col">{{ row.replication_factor }}</td>
                  <td>
                    <span
                      class="tag"
                      :class="row.status === 'error' ? 'error' : row.status === 'internal' ? 'idle' : 'ok'"
                    >{{ row.statusLabel }}</span>
                  </td>
                  <td
                    class="num-col config-count-cell"
                    :title="row.customConfigCount === null ? '进入详情后显示 Broker 实际动态配置数量' : `${row.customConfigCount} 项动态覆盖配置`"
                  >{{ row.customConfigCount ?? '—' }}</td>
                  <td v-if="hasRecentData" class="muted-inline">
                    {{ formatActivityTime(row.lastActivityAt, row.recentRank) }}
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
          <p v-if="!visibleTopics.length" class="empty-table">
            没有匹配的 Topic，试试调整搜索或筛选条件。
          </p>
          <div class="pagination">
            <span class="muted-inline">
              显示 {{ topicQuery.matched ? (topicQuery.page - 1) * pageSize + 1 : 0 }}–{{
                Math.min(topicQuery.page * pageSize, topicQuery.matched)
              }}
              / {{ topicQuery.matched }} 个
            </span>
            <label class="page-size">
              每页
              <select
                class="input compact-select"
                :value="pageSize"
                aria-label="每页显示数量"
                @change="pageSize = Number(($event.target as HTMLSelectElement).value); page = 1"
              >
                <option v-for="size in TOPIC_PAGE_SIZES" :key="size" :value="size">{{ size }}</option>
              </select>
            </label>
            <button
              class="btn small"
              type="button"
              :disabled="topicQuery.page <= 1"
              @click="page = topicQuery.page - 1"
            >上一页</button>
            <span class="page-indicator">{{ topicQuery.page }} / {{ topicQuery.pageCount }}</span>
            <button
              class="btn small"
              type="button"
              :disabled="topicQuery.page >= topicQuery.pageCount"
              @click="page = topicQuery.page + 1"
            >下一页</button>
          </div>
          <p v-if="topicQuery.capped" class="muted cap-note">
            为保证渲染性能，客户端最多处理 {{ TOPIC_MAX_CLIENT_ROWS }} 个匹配项；请使用搜索缩小范围。
          </p>
        </div>
      </div>

      <!-- Topic 独立详情工作区 -->
      <div v-else class="topic-detail-view">
        <StatePanel
          v-if="detailLoading && !detail"
          kind="loading"
          title="正在读取 Topic 详情、分区与配置项…"
        />
        <StatePanel
          v-else-if="detailError"
          kind="error"
          icon="list"
          title="读取 Topic 详情失败"
          :description="detailError"
        >
          <template #action>
            <button
              class="btn"
              type="button"
              :disabled="detailLoading || !headerTopic"
              @click="loadDetail(headerTopic?.name ?? '')"
            >重试</button>
          </template>
        </StatePanel>

        <template v-else-if="detail">
          <dl class="topic-metrics compact-metrics" aria-label="Topic 基础指标" :aria-busy="detailLoading">
            <div class="metric-item">
              <dt>Partition 数量</dt>
              <dd>{{ detail.partitions.length }}</dd>
            </div>
            <div class="metric-item">
              <dt>Replication Factor</dt>
              <dd>{{ replicationFactor }}</dd>
            </div>
            <div v-if="abnormalPartitionCount > 0" class="metric-item metric-warn">
              <dt>异常 Partition</dt>
              <dd>{{ abnormalPartitionCount }}</dd>
            </div>
            <div v-else class="metric-item">
              <dt>分区状态</dt>
              <dd class="metric-ok">正常</dd>
            </div>
          </dl>

          <nav class="detail-tabs" role="tablist" aria-label="Topic 详情视图">
            <button
              v-for="tab in detailTabs"
              :key="tab.id"
              class="detail-tab"
              :class="{ active: detailTab === tab.id }"
              type="button"
              role="tab"
              :aria-selected="detailTab === tab.id"
              @click="detailTab = tab.id"
            >
              {{ tab.label }}
              <span v-if="tab.count !== null" class="filter-count">{{ tab.count }}</span>
            </button>
          </nav>

          <template v-if="detailTab === 'overview'">
            <div class="overview-grid">
              <article class="card">
                <div class="card-head">
                  <div>
                    <h4>分区健康</h4>
                    <p class="muted">
                      来自真实 Kafka Metadata。ISR 少于 Replica 不等同于 Offline Replica。
                    </p>
                  </div>
                </div>
                <div class="health-summary">
                  <div class="health-stat">
                    <span class="health-value">{{ allPartitionRows.length - abnormalPartitionCount }}</span>
                    <span class="muted-inline">正常分区</span>
                  </div>
                  <div class="health-stat" :class="{ warn: abnormalPartitionCount > 0 }">
                    <span class="health-value">{{ abnormalPartitionCount }}</span>
                    <span class="muted-inline">异常分区</span>
                  </div>
                  <div class="health-stat">
                    <span class="health-value">{{ detail.brokers.length }}</span>
                    <span class="muted-inline">Broker</span>
                  </div>
                </div>
                <div class="config-filters" role="group" aria-label="Partition 健康分布">
                  <button
                    v-for="option in PARTITION_FILTERS"
                    :key="option.id"
                    class="filter-chip"
                    type="button"
                    @click="partitionFilter = option.id; detailTab = 'partitions'"
                  >
                    {{ option.label }}
                    <span class="filter-count">{{ partitionFilterCounts[option.id] }}</span>
                  </button>
                </div>
                <button class="btn small" type="button" @click="detailTab = 'partitions'">
                  查看 Partitions
                </button>
              </article>

              <article class="card">
                <div class="card-head">
                  <div>
                    <h4>配置摘要</h4>
                    <p class="muted">来源、只读与敏感标记来自 Broker，敏感值由后端隐藏。</p>
                  </div>
                </div>
                <div class="health-summary">
                  <div class="health-stat">
                    <span class="health-value">{{ detail.configs.length }}</span>
                    <span class="muted-inline">配置项</span>
                  </div>
                  <div class="health-stat">
                    <span class="health-value">{{ dynamicConfigCount }}</span>
                    <span class="muted-inline">动态覆盖</span>
                  </div>
                </div>
                <div class="config-filters" role="group" aria-label="配置来源分布">
                  <button
                    v-for="option in CONFIG_FILTERS"
                    :key="option.id"
                    class="filter-chip"
                    type="button"
                    @click="configFilterKind = option.id; detailTab = 'configs'"
                  >
                    {{ option.label }}
                    <span class="filter-count">{{ configFilterCounts[option.id] }}</span>
                  </button>
                </div>
                <button class="btn small" type="button" @click="detailTab = 'configs'">
                  查看配置
                </button>
              </article>
            </div>
            <div class="overview-links">
              <button class="btn small ghost" type="button" @click="detailTab = 'consumers'">
                <PluginIcon name="users" :size="12" /> 查看消费者
              </button>
              <button class="btn small ghost" type="button" @click="detailTab = 'messages'">
                <PluginIcon name="play" :size="12" /> 消息查询
              </button>
            </div>
          </template>

          <article v-else-if="detailTab === 'partitions'" class="card">
            <div class="card-head">
              <div>
                <h4>Partition / Replica / ISR</h4>
                <p class="muted">
                  Leader、Replica、ISR 与错误信息均来自真实 Kafka 元数据；当前显示 {{ partitionRows.length }} / {{ detail.partitions.length }} 个 Partition。ISR 少于 Replica 不等同于 Offline Replica。
                </p>
              </div>
              <span class="muted">{{ detail.partitions.length }} 个 Partition</span>
            </div>
            <div class="config-filters partition-filters" role="group" aria-label="Partition 健康筛选">
              <button
                v-for="option in PARTITION_FILTERS"
                :key="option.id"
                class="filter-chip"
                :class="{ active: partitionFilter === option.id }"
                type="button"
                :aria-pressed="partitionFilter === option.id"
                @click="partitionFilter = option.id"
              >
                {{ option.label }}
                <span class="filter-count">{{ partitionFilterCounts[option.id] }}</span>
              </button>
            </div>
            <p v-if="!partitionRows.length" class="muted">没有匹配的 Partition。</p>
            <div v-else class="table-wrap partition-table-wrap">
              <table class="data-table partition-table">
                <thead>
                  <tr>
                    <th>Partition ID</th>
                    <th>Leader Broker</th>
                    <th>Replicas</th>
                    <th>ISR</th>
                    <th>Replica 数量</th>
                    <th>ISR 数量</th>
                    <th>状态</th>
                  </tr>
                </thead>
                <tbody>
                  <tr
                    v-for="row in visiblePartitionRows"
                    :key="row.id"
                    v-memo="[row]"
                    class="partition-row"
                    tabindex="0"
                    @click="openPartitionDrawer(row)"
                    @keydown.enter.self="openPartitionDrawer(row)"
                  >
                    <td class="partition-id-cell">
                      <button
                        class="partition-id-btn"
                        type="button"
                        title="查看 Partition 详情"
                        @click.stop="openPartitionDrawer(row)"
                      >
                        {{ row.id }}
                      </button>
                      <button
                        class="icon-btn"
                        type="button"
                        title="复制 Partition ID"
                        aria-label="复制 Partition ID"
                        @click.stop="copyText(String(row.id), 'Partition ID')"
                      >
                        <PluginIcon name="copy" :size="12" />
                      </button>
                    </td>
                    <td>
                      <button
                        v-if="row.leaderChip"
                        class="broker-chip"
                        type="button"
                        :title="row.leaderChip.title"
                        @click.stop="openBrokerInfo(row.leaderChip.id)"
                      >
                        {{ row.leaderChip.fullLabel }}
                      </button>
                      <span v-else class="muted-inline">—（无 Leader）</span>
                    </td>
                    <td>
                      <div v-if="row.replicaChips.length" class="partition-broker-list">
                        <button
                          v-for="chip in row.replicaChips"
                          :key="chip.id"
                          class="broker-chip"
                          :class="{ unknown: !chip.known }"
                          type="button"
                          :title="chip.title"
                          @click.stop="openBrokerInfo(chip.id)"
                        >
                          {{ chip.id }}
                        </button>
                      </div>
                      <span v-else class="muted-inline">—</span>
                    </td>
                    <td>
                      <div v-if="row.isrChips.length" class="partition-broker-list">
                        <button
                          v-for="chip in row.isrChips"
                          :key="chip.id"
                          class="broker-chip"
                          :class="{
                            unknown: !chip.known,
                            warn: !row.replicaIds.includes(chip.id),
                          }"
                          type="button"
                          :title="chip.title"
                          @click.stop="openBrokerInfo(chip.id)"
                        >
                          {{ chip.id }}
                        </button>
                      </div>
                      <span v-else class="muted-inline">—</span>
                    </td>
                    <td
                      class="partition-count-cell"
                      :class="{ warn: row.issues.includes('replica_count_mismatch') }"
                    >
                      {{ row.replicaCount }}
                      <span v-if="row.issues.includes('replica_count_mismatch')" class="count-hint">
                        / 参考 {{ row.expectedReplicaCount }}
                      </span>
                    </td>
                    <td
                      class="partition-count-cell"
                      :class="{ warn: row.issues.includes('isr_incomplete') }"
                    >
                      {{ row.isrCount }}
                      <span v-if="row.issues.includes('isr_incomplete')" class="count-hint">
                        / {{ row.replicaCount }}
                      </span>
                    </td>
                    <td class="partition-status-cell">
                      <span v-if="row.healthy" class="tag ok">正常</span>
                      <template v-else>
                        <span
                          v-for="(issue, index) in row.issues"
                          :key="issue"
                          class="tag"
                          :class="issue === 'metadata_error' ? 'error' : 'warn'"
                        >
                          {{ row.issueLabels[index] }}
                        </span>
                      </template>
                    </td>
                  </tr>
                </tbody>
              </table>
            </div>
            <div v-if="hiddenPartitionCount > 0" class="partition-more">
              <span class="muted-inline">
                已显示 {{ visiblePartitionRows.length }} / {{ partitionRows.length }} 个 Partition
              </span>
              <button class="btn small" type="button" @click="showMorePartitions">
                再显示 200 个（剩余 {{ hiddenPartitionCount }}）
              </button>
            </div>
            <p v-if="detail.partitions.length" class="partition-table-note">{{ PARTITION_OFFLINE_NOTE }}</p>
          </article>

          <article v-else-if="detailTab === 'configs'" class="card">
            <div class="card-head">
              <div>
                <h4>Topic 配置项</h4>
                <p class="muted">
                  共 {{ detail.configs.length }} 项，动态覆盖 {{ dynamicConfigCount }} 项，当前筛选 {{ configRows.length }} 项；来源、只读与敏感标记来自 Broker，敏感值由后端隐藏。
                </p>
              </div>
              <input
                v-model="configFilter"
                class="input config-search"
                type="search"
                placeholder="搜索配置名称或值"
                aria-label="搜索配置名称或值"
              />
            </div>
            <div class="config-filters" role="group" aria-label="配置过滤">
              <button
                v-for="option in CONFIG_FILTERS"
                :key="option.id"
                class="filter-chip"
                :class="{ active: configFilterKind === option.id }"
                type="button"
                :aria-pressed="configFilterKind === option.id"
                @click="configFilterKind = option.id"
              >
                {{ option.label }}
                <span class="filter-count">{{ configFilterCounts[option.id] }}</span>
              </button>
            </div>
            <p v-if="!configRows.length" class="muted">没有匹配的配置项。</p>
            <div v-else class="table-wrap config-table-wrap">
              <table class="data-table config-table">
                <thead>
                  <tr>
                    <th>配置名称</th>
                    <th>当前生效值</th>
                    <th>配置来源</th>
                    <th>修改权限</th>
                    <th>操作</th>
                  </tr>
                </thead>
                <tbody>
                  <tr
                    v-for="row in configRows"
                    :key="row.name"
                    v-memo="[
                      row.name,
                      row.valueDisplay,
                      row.sourceLabel,
                      row.permissionLabel,
                      row.isSensitive,
                      adminUnlocked,
                    ]"
                  >
                    <td class="config-name-cell">
                      <code class="config-name">{{ row.name }}</code>
                      <span v-if="row.doc" class="config-doc">
                        <span
                          class="config-doc-icon"
                          tabindex="0"
                          role="note"
                          :aria-label="`${row.name} 说明：${row.doc.summary}`"
                          @mouseenter="showConfigDocTip(row.doc, $event)"
                          @mouseleave="hideConfigDocTip"
                          @focus="showConfigDocTip(row.doc, $event)"
                          @blur="hideConfigDocTip"
                        >i</span>
                      </span>
                    </td>
                    <td class="config-value">
                      <span v-if="row.isSensitive" class="tag warn">已隐藏（敏感）</span>
                      <span v-else-if="row.isUnset" class="muted-inline">—（未设置）</span>
                      <button
                        v-else
                        class="config-value-btn"
                        type="button"
                        :title="`点击查看并复制完整值：${row.valueDisplay}`"
                        @click="openConfigValue(row)"
                      >
                        <code class="config-value-text">{{ row.valueDisplay }}</code>
                      </button>
                    </td>
                    <td>
                      <span class="tag" :class="row.sourceTone">
                        {{ row.sourceLabel }}
                      </span>
                    </td>
                    <td>
                      <span class="tag" :class="row.isEditable ? 'ok' : 'idle'">
                        {{ row.permissionLabel }}
                      </span>
                    </td>
                    <td class="config-actions">
                      <button
                        v-if="row.canView"
                        class="btn small ghost"
                        type="button"
                        @click="openConfigValue(row)"
                      >
                        查看
                      </button>
                      <button
                        v-if="row.canCopy"
                        class="btn small ghost"
                        type="button"
                        @click="copyText(row.value ?? '', `${row.name} 的值`)"
                      >
                        复制
                      </button>
                      <button
                        v-if="row.isEditable"
                        class="btn small ghost"
                        type="button"
                        :disabled="!adminUnlocked"
                        :title="adminUnlocked ? '修改此配置' : '请先启用 Topic 管理操作'"
                        @click="editConfigRow(row)"
                      >
                        修改
                      </button>
                      <button
                        v-if="row.canReset"
                        class="btn small ghost danger"
                        type="button"
                        :disabled="!adminUnlocked"
                        :title="adminUnlocked ? '恢复为 Broker 默认值' : '请先启用 Topic 管理操作'"
                        @click="resetConfigRow(row)"
                      >
                        恢复默认
                      </button>
                      <span
                        v-if="!row.canView && !row.canCopy && !row.isEditable && !row.canReset"
                        class="muted-inline"
                      >—</span>
                    </td>
                  </tr>
                </tbody>
              </table>
            </div>
          </article>

          <TopicConsumersPanel
            v-else-if="detailTab === 'consumers'"
            :key="`consumers-${detail.name}`"
            :topic="detail.name"
            :focus-partition="insightPartition"
            :focus-group-id="consumerFocusGroupId"
            :focus-key="insightSeq"
            @query-messages="openMessagesFromConsumers"
            @open-group="handleOpenGroup"
          />

          <TopicMessagesPanel
            v-else
            :key="`messages-${detail.name}`"
            :topic="detail.name"
            :partitions="detail.partitions.map((partition) => partition.id)"
            :initial-partition="insightPartition"
            :initial-offset-mode="insightOffsetMode"
            :initial-start-offset="insightStartOffset"
            :focus-key="insightSeq"
            @open-producer="emit('open-producer')"
            @open-consumers="openConsumersFromMessage"
            @open-group="handleOpenGroup"
          />
        </template>
      </div>
    </template>

    <!-- 创建 Topic -->
    <div v-if="createOpen" class="modal-backdrop" @click.self="closeCreate">
      <div
        ref="createModal"
        class="modal card"
        role="dialog"
        aria-modal="true"
        aria-labelledby="create-topic-title"
      >
        <header class="modal-head">
          <div>
            <h3 id="create-topic-title">创建 Topic</h3>
            <p>所有参数会原样提交给 Kafka Broker；非法配置会展示 Broker 返回的真实错误。</p>
          </div>
          <button class="btn small" type="button" :disabled="createBusy" @click="closeCreate">
            关闭
          </button>
        </header>

        <div class="form-grid">
          <label class="field span-2">
            <span>Topic Name</span>
            <input
              v-model="createForm.name"
              class="input"
              type="text"
              autocomplete="off"
              placeholder="例如：orders.events"
            />
          </label>
          <label class="field">
            <span>Partition 数量</span>
            <input
              v-model.number="createForm.partitions"
              class="input"
              type="number"
              min="1"
              step="1"
            />
          </label>
          <label class="field">
            <span>Replication Factor</span>
            <input
              v-model.number="createForm.replication_factor"
              class="input"
              type="number"
              min="1"
              step="1"
            />
            <small>不能超过集群可用 Broker 数量；否则 Broker 会返回真实错误。</small>
          </label>
        </div>

        <div class="config-editor">
          <div class="config-editor-head">
            <div>
              <h4>可配置参数（可选）</h4>
              <p class="muted">可从常用参数快速添加，也可添加任意自定义配置项；留空使用 Broker 默认值。</p>
            </div>
          </div>
          <div v-if="createRows.length" class="config-rows">
            <div v-for="(row, index) in createRows" :key="index" class="config-row">
              <input
                v-model="row.key"
                class="input"
                type="text"
                list="kafka-common-config-keys"
                autocomplete="off"
                placeholder="配置项名称"
              />
              <input
                v-model="row.value"
                class="input"
                type="text"
                autocomplete="off"
                placeholder="配置值"
              />
              <button class="btn small" type="button" @click="removeCreateRow(index)">
                移除
              </button>
            </div>
          </div>
          <datalist id="kafka-common-config-keys">
            <option v-for="config in COMMON_CONFIGS" :key="config.key" :value="config.key"></option>
          </datalist>
          <div class="quick-row">
            <select v-model="createQuickKey" class="input" aria-label="选择常用配置">
              <option value="">选择常用配置</option>
              <option v-for="config in COMMON_CONFIGS" :key="config.key" :value="config.key">
                {{ config.label }}
              </option>
            </select>
            <input
              v-model="createQuickValue"
              class="input"
              type="text"
              autocomplete="off"
              :placeholder="quickPlaceholder(createQuickKey)"
            />
            <button
              class="btn small"
              type="button"
              :disabled="!createQuickKey || !createQuickValue.trim()"
              @click="addQuickCreateConfig"
            >
              添加
            </button>
          </div>
          <button class="btn small" type="button" @click="addCustomCreateRow">
            添加自定义配置
          </button>
        </div>

        <p v-if="createError" class="error-inline" role="alert">{{ createError }}</p>

        <footer class="modal-foot">
          <span class="spacer"></span>
          <button class="btn" type="button" :disabled="createBusy" @click="closeCreate">取消</button>
          <button class="btn primary" type="button" :disabled="createBusy" @click="submitCreate">
            创建 Topic
          </button>
        </footer>
      </div>
    </div>

    <!-- Partition 详情抽屉 -->
    <Teleport to="body">
      <div
        v-if="partitionDrawerOpen && drawerPartition"
        class="drawer-backdrop"
        @click.self="closePartitionDrawer"
      >
        <aside
          ref="partitionDrawerEl"
          class="partition-drawer"
          role="dialog"
          aria-modal="true"
          aria-labelledby="partition-drawer-title"
        >
          <header class="partition-drawer-head">
            <div>
              <h3 id="partition-drawer-title">
                Partition 详情 · {{ detail?.name }} / P{{ drawerPartition.id }}
              </h3>
              <p class="muted">数据来自真实 Kafka Metadata（Leader / Replica / ISR / 错误）。</p>
            </div>
            <button class="btn small" type="button" @click="closePartitionDrawer">关闭</button>
          </header>
          <div class="partition-drawer-body">
            <div class="partition-health-row">
              <span v-if="drawerPartition.healthy" class="tag ok">正常</span>
              <template v-else>
                <span
                  v-for="(issue, index) in drawerPartition.issues"
                  :key="issue"
                  class="tag"
                  :class="issue === 'metadata_error' ? 'error' : 'warn'"
                >
                  {{ drawerPartition.issueLabels[index] }}
                </span>
              </template>
            </div>
            <p class="partition-offline-note">{{ PARTITION_OFFLINE_NOTE }}</p>

            <dl class="partition-detail-grid">
              <div>
                <dt>Partition ID</dt>
                <dd class="partition-id-inline">
                  <code>{{ drawerPartition.id }}</code>
                  <button
                    class="btn small ghost"
                    type="button"
                    @click="copyText(String(drawerPartition.id), 'Partition ID')"
                  >
                    复制
                  </button>
                </dd>
              </div>
              <div>
                <dt>Leader Broker</dt>
                <dd>
                  <button
                    v-if="drawerPartition.leaderChip"
                    class="broker-chip"
                    type="button"
                    :title="drawerPartition.leaderChip.title"
                    @click="openBrokerInfo(drawerPartition.leaderChip.id)"
                  >
                    {{ drawerPartition.leaderChip.fullLabel }}
                  </button>
                  <span v-else class="muted-inline">—（无 Leader）</span>
                </dd>
              </div>
              <div>
                <dt>Replica 数量</dt>
                <dd>
                  {{ drawerPartition.replicaCount }}
                  <span
                    v-if="drawerPartition.issues.includes('replica_count_mismatch')"
                    class="count-hint"
                  >
                    （参考 {{ drawerPartition.expectedReplicaCount }}）
                  </span>
                </dd>
              </div>
              <div>
                <dt>ISR 数量</dt>
                <dd>{{ drawerPartition.isrCount }} / {{ drawerPartition.replicaCount }}</dd>
              </div>
            </dl>

            <section class="partition-drawer-section">
              <h4>Replica Broker 列表</h4>
              <div v-if="drawerPartition.replicaChips.length" class="broker-chip-list">
                <button
                  v-for="chip in drawerPartition.replicaChips"
                  :key="chip.id"
                  class="broker-chip"
                  :class="{ unknown: !chip.known }"
                  type="button"
                  :title="chip.title"
                  @click="openBrokerInfo(chip.id)"
                >
                  {{ chip.fullLabel }}
                </button>
              </div>
              <p v-else class="muted">无 Replica 元数据。</p>
            </section>

            <section class="partition-drawer-section">
              <h4>ISR Broker 列表</h4>
              <div v-if="drawerPartition.isrChips.length" class="broker-chip-list">
                <button
                  v-for="chip in drawerPartition.isrChips"
                  :key="chip.id"
                  class="broker-chip"
                  :class="{
                    unknown: !chip.known,
                    warn: !drawerPartition.replicaIds.includes(chip.id),
                  }"
                  type="button"
                  :title="chip.title"
                  @click="openBrokerInfo(chip.id)"
                >
                  {{ chip.fullLabel }}
                </button>
              </div>
              <p v-else class="muted">ISR 为空。</p>
            </section>

            <section class="partition-drawer-section">
              <h4>Replica 与 ISR 对比</h4>
              <div v-if="drawerPartition.replicaComparison.length" class="table-wrap">
                <table class="data-table partition-compare-table">
                  <thead>
                    <tr>
                      <th>Broker</th>
                      <th>是否在 ISR</th>
                    </tr>
                  </thead>
                  <tbody>
                    <tr v-for="item in drawerPartition.replicaComparison" :key="item.id">
                      <td>
                        <button
                          class="broker-chip"
                          :class="{ unknown: !item.known }"
                          type="button"
                          :title="item.title"
                          @click="openBrokerInfo(item.id)"
                        >
                          {{ item.fullLabel }}
                        </button>
                      </td>
                      <td>
                        <span class="tag" :class="item.inSync ? 'ok' : 'warn'">
                          {{ item.inSync ? '在 ISR' : '未在 ISR' }}
                        </span>
                      </td>
                    </tr>
                  </tbody>
                </table>
              </div>
              <p v-else class="muted">无 Replica 元数据可对比。</p>
              <div v-if="drawerPartition.isrNotInReplicas.length" class="partition-extra-isr">
                <p class="muted">ISR 中存在但不在 Replica 列表中的 Broker：</p>
                <div class="broker-chip-list">
                  <button
                    v-for="chip in drawerPartition.isrNotInReplicas"
                    :key="chip.id"
                    class="broker-chip warn"
                    :class="{ unknown: !chip.known }"
                    type="button"
                    :title="chip.title"
                    @click="openBrokerInfo(chip.id)"
                  >
                    {{ chip.fullLabel }}
                  </button>
                </div>
              </div>
            </section>

            <section class="partition-drawer-section">
              <h4>Partition 错误信息</h4>
              <p v-if="drawerPartition.error" class="partition-error-text">{{ drawerPartition.error }}</p>
              <p v-else class="muted">无 Partition 级元数据错误。</p>
            </section>

            <div class="partition-drawer-actions">
              <button
                class="btn primary"
                type="button"
                @click="jumpToPartitionMessages(drawerPartition.id)"
              >
                查询该 Partition 消息
              </button>
            </div>
          </div>
        </aside>
      </div>

      <div
        v-if="brokerInfoOpen && brokerInfoView"
        class="modal-backdrop top"
        @click.self="closeBrokerInfo"
      >
        <div
          ref="brokerInfoModal"
          class="modal small card"
          role="dialog"
          aria-modal="true"
          aria-labelledby="broker-info-title"
        >
          <header class="modal-head">
            <div>
              <h3 id="broker-info-title">Broker {{ brokerInfoView.id }} 信息</h3>
              <p>来自当前 Topic 元数据返回的 Broker 列表。</p>
            </div>
            <button class="btn small" type="button" @click="closeBrokerInfo">关闭</button>
          </header>
          <dl class="broker-info-list">
            <div>
              <dt>Broker ID</dt>
              <dd><code>{{ brokerInfoView.id }}</code></dd>
            </div>
            <template v-if="brokerInfoView.broker">
              <div>
                <dt>地址</dt>
                <dd><code>{{ brokerInfoView.address }}</code></dd>
              </div>
              <div>
                <dt>Rack</dt>
                <dd>{{ brokerInfoView.broker.rack || '—' }}</dd>
              </div>
              <div>
                <dt>来源</dt>
                <dd>当前 Metadata Broker 列表</dd>
              </div>
            </template>
            <template v-else>
              <div>
                <dt>状态</dt>
                <dd class="error-text">当前元数据未返回该 Broker 信息</dd>
              </div>
            </template>
          </dl>
          <footer class="modal-foot">
            <span class="spacer"></span>
            <button
              v-if="brokerInfoView.broker"
              class="btn small"
              type="button"
              @click="copyText(brokerInfoView.address, 'Broker 地址')"
            >
              复制地址
            </button>
            <button class="btn small primary" type="button" @click="closeBrokerInfo">关闭</button>
          </footer>
        </div>
      </div>
    </Teleport>

    <!-- 查看完整配置值 -->
    <div v-if="configValueOpen && configValueTarget" class="modal-backdrop" @click.self="closeConfigValue">
      <div
        ref="configValueModal"
        class="modal card config-value-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="config-value-title"
      >
        <header class="modal-head">
          <div>
            <h3 id="config-value-title">配置值 · {{ configValueTarget.name }}</h3>
            <p>
              来源：{{ configValueTarget.sourceLabel }} · 修改权限：{{ configValueTarget.permissionLabel }}
            </p>
          </div>
          <button class="btn small" type="button" @click="closeConfigValue">关闭</button>
        </header>
        <p v-if="configValueTarget.doc" class="config-value-doc">
          {{ configValueTarget.doc.summary }}
        </p>
        <pre class="config-value-full">{{ configValueTarget.value ?? '' }}</pre>
        <footer class="modal-foot">
          <span class="spacer"></span>
          <button
            class="btn small"
            type="button"
            @click="copyText(configValueTarget.value ?? '', `${configValueTarget.name} 的值`)"
          >
            复制完整值
          </button>
          <button class="btn small primary" type="button" @click="closeConfigValue">关闭</button>
        </footer>
      </div>
    </div>

    <!-- 修改 Topic 配置 -->
    <div v-if="configEditOpen" class="modal-backdrop" @click.self="closeConfigEdit">
      <div
        ref="configEditModal"
        class="modal card"
        role="dialog"
        aria-modal="true"
        aria-labelledby="edit-config-title"
      >
        <header class="modal-head">
          <div>
            <h3 id="edit-config-title">修改配置 · {{ configEditTopic }}</h3>
            <p>
              仅提交变更项；后端会保留其他动态覆盖配置。清空已有值或点击「恢复默认」会将该配置项重置为 Broker 默认值。保存后会重新读取 Broker 实际配置校验生效结果。
            </p>
          </div>
          <button
            class="btn small"
            type="button"
            :disabled="configEditBusy"
            @click="closeConfigEdit"
          >
            关闭
          </button>
        </header>

        <p v-if="!configEditRows.length" class="muted">
          当前 Topic 没有动态覆盖配置；可通过下方常用参数或自定义配置添加。
        </p>
        <div v-else class="config-rows edit-rows">
          <template v-for="(row, index) in configEditRows" :key="`${row.name}-${index}`">
            <div class="config-row">
              <input
                v-if="row.isNew"
                v-model="row.name"
                class="input"
                type="text"
                list="kafka-common-config-keys"
                autocomplete="off"
                placeholder="配置项名称"
                @input="configEditResult = null"
              />
              <code v-else class="config-key">{{ row.name }}</code>
              <input
                v-model="row.value"
                class="input"
                type="text"
                autocomplete="off"
                :disabled="!row.isNew && row.reset"
                :placeholder="!row.isNew && row.reset ? '保存后恢复 Broker 默认值' : '配置值'"
                @input="configEditResult = null"
              />
              <button
                v-if="row.isNew"
                class="btn small"
                type="button"
                @click="removeConfigEditRow(index)"
              >
                移除
              </button>
              <button
                v-else-if="row.canReset !== false"
                class="btn small"
                :class="{ danger: !row.reset }"
                type="button"
                @click="toggleConfigReset(row)"
              >
                {{ row.reset ? '取消重置' : '恢复默认' }}
              </button>
            </div>
            <p v-if="configEditRowWarnings[index]?.length" class="config-row-risk">
              <span class="tag warn">{{ configEditRowWarnings[index][0].label }}</span>
              {{ configEditRowWarnings[index][0].text }}
            </p>
          </template>
        </div>

        <div class="quick-row">
          <select v-model="configEditQuickKey" class="input" aria-label="选择常用配置">
            <option value="">选择常用配置</option>
            <option v-for="config in COMMON_CONFIGS" :key="config.key" :value="config.key">
              {{ config.label }}
            </option>
          </select>
          <input
            v-model="configEditQuickValue"
            class="input"
            type="text"
            autocomplete="off"
            :placeholder="quickPlaceholder(configEditQuickKey)"
          />
          <button
            class="btn small"
            type="button"
            :disabled="!configEditQuickKey || !configEditQuickValue.trim()"
            @click="addQuickConfigEdit"
          >
            添加
          </button>
        </div>
        <button class="btn small" type="button" @click="addCustomConfigEditRow">
          添加自定义配置
        </button>

        <div v-if="configEditDiff.length" class="config-diff">
          <div class="config-diff-head">
            <h4>变更预览（原值 → 新值）</h4>
            <p class="muted">保存后将重新读取 Broker 实际配置校验生效结果。</p>
          </div>
          <div class="config-diff-rows">
            <div
              v-for="diff in configEditDiff"
              :key="diff.name"
              class="config-diff-row"
              :class="{ reset: diff.isReset }"
            >
              <div class="config-diff-line">
                <code class="config-name">{{ diff.name }}</code>
                <span v-if="diff.isReset" class="tag warn">恢复默认</span>
              </div>
              <div class="config-diff-values">
                <code class="config-diff-old">{{ diff.originalDisplay }}</code>
                <span class="config-diff-arrow" aria-hidden="true">→</span>
                <code class="config-diff-new" :class="{ reset: diff.isReset }">{{ diff.newDisplay }}</code>
              </div>
              <ul v-if="diff.warnings.length" class="config-risk-list">
                <li
                  v-for="warning in diff.warnings"
                  :key="warning.text"
                  class="config-risk"
                  :class="warning.level"
                >
                  <span class="tag warn">{{ warning.label }}</span>
                  <span>{{ warning.text }}</span>
                </li>
              </ul>
            </div>
          </div>
        </div>

        <div
          v-if="configEditResult"
          class="config-result"
          :class="configEditResult.tone"
          role="status"
        >
          <div class="config-result-head">
            <strong>{{ configEditResult.title }}</strong>
            <span
              class="tag"
              :class="configEditResult.tone === 'ok' ? 'ok' : configEditResult.tone === 'warn' ? 'warn' : 'error'"
            >
              {{ configEditResult.verified ? 'Broker 读回已验证' : '未完全验证' }}
            </span>
          </div>
          <p class="config-result-desc">{{ configEditResult.description }}</p>
          <ul v-if="configEditResult.items.length" class="config-result-items">
            <li v-for="item in configEditResult.items" :key="item.name" class="config-result-item">
              <div class="config-result-item-head">
                <code class="config-name">{{ item.name }}</code>
                <span class="tag" :class="item.tone">{{ item.statusLabel }}</span>
              </div>
              <div class="config-result-values">
                <code>{{ item.beforeDisplay }}</code>
                <span aria-hidden="true">→</span>
                <code>{{ item.afterDisplay }}</code>
                <span v-if="item.sourceLabel" class="muted-inline">读回来源：{{ item.sourceLabel }}</span>
              </div>
              <p v-if="item.message" class="config-result-message">{{ item.message }}</p>
            </li>
          </ul>
        </div>

        <p v-if="configEditError" class="error-inline" role="alert">{{ configEditError }}</p>

        <footer class="modal-foot">
          <span class="spacer"></span>
          <button
            class="btn"
            type="button"
            :disabled="configEditBusy"
            @click="closeConfigEdit"
          >
            {{ configEditResult ? '关闭' : '取消' }}
          </button>
          <button
            class="btn primary"
            type="button"
            :disabled="configEditBusy"
            @click="submitConfigEdit"
          >
            保存配置
          </button>
        </footer>
      </div>
    </div>

    <Teleport to="body">
      <div
        v-if="configDocTip"
        class="config-doc-tooltip"
        role="tooltip"
        :style="{ left: `${configDocTip.x}px`, top: `${configDocTip.y}px` }"
      >
        <strong>{{ configDocTip.doc.name }}</strong>
        <span>{{ configDocTip.doc.summary }}</span>
        <span v-if="configDocTip.doc.detail" class="config-doc-tooltip-detail">
          {{ configDocTip.doc.detail }}
        </span>
        <span v-if="configDocTip.doc.risk" class="config-doc-tooltip-risk">
          风险：{{ configDocTip.doc.risk }}
        </span>
      </div>
    </Teleport>

    <!-- 增加 Partition -->
    <div v-if="addPartitionsOpen" class="modal-backdrop" @click.self="closeAddPartitions">
      <div
        ref="addPartitionsModal"
        class="modal small card"
        role="dialog"
        aria-modal="true"
        aria-labelledby="add-partitions-title"
      >
        <h3 id="add-partitions-title">增加 Partition · {{ addPartitionsTopic }}</h3>
        <p class="muted">当前共有 {{ addPartitionsCurrent }} 个 Partition。Kafka 不支持减少 Partition。</p>
        <label class="field">
          <span>新的 Partition 总数</span>
          <input
            v-model.number="addPartitionsCount"
            class="input"
            type="number"
            :min="addPartitionsCurrent + 1"
            step="1"
          />
          <small>需要大于当前数量 {{ addPartitionsCurrent }}；执行前还会再次确认。</small>
        </label>
        <p v-if="addPartitionsError" class="error-inline" role="alert">{{ addPartitionsError }}</p>
        <footer class="modal-foot">
          <span class="spacer"></span>
          <button
            class="btn"
            type="button"
            :disabled="addPartitionsBusy"
            @click="closeAddPartitions"
          >
            取消
          </button>
          <button
            class="btn primary"
            type="button"
            :disabled="addPartitionsBusy"
            @click="submitAddPartitions"
          >
            增加 Partition
          </button>
        </footer>
      </div>
    </div>

  </section>
</template>

<style scoped>
.topics {
  min-width: 0;
}

.banner {
  display: flex;
  gap: 8px;
  margin: 0 0 12px;
  padding: 9px 11px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  color: var(--text-2);
  background: var(--bg-panel);
  font-size: 12.5px;
  line-height: 1.55;
}

.banner.ok {
  border-color: color-mix(in srgb, var(--success) 35%, transparent);
  color: var(--text-1);
  background: color-mix(in srgb, var(--success) 10%, transparent);
}

.banner.warning {
  border-color: color-mix(in srgb, var(--warning) 38%, transparent);
  color: var(--text-1);
  background: color-mix(in srgb, var(--warning) 10%, transparent);
}

.admin-state {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 3px 8px;
  border: 1px solid var(--border);
  border-radius: 999px;
  color: var(--text-3);
  background: transparent;
  font-size: 11px;
  line-height: 1.5;
  white-space: nowrap;
}

.admin-state.locked {
  color: var(--text-3);
}

.admin-state.unlocked {
  border-color: color-mix(in srgb, var(--warning) 38%, transparent);
  color: var(--warning);
  background: color-mix(in srgb, var(--warning) 8%, transparent);
}

.admin-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: currentColor;
}

.topic-title-text {
  min-width: 0;
  overflow-wrap: anywhere;
}

.topic-cluster {
  display: inline-flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 5px;
  min-width: 0;
  color: var(--text-2);
}

.topic-cluster-name {
  color: var(--text-2);
  font-weight: 550;
}

.topic-cluster-sep {
  color: var(--text-3);
}

.topic-cluster-bootstrap {
  padding: 1px 6px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  color: var(--text-2);
  font-size: 11.5px;
  overflow-wrap: anywhere;
}

.action-divider {
  align-self: center;
  width: 1px;
  height: 18px;
  margin: 0 2px;
  background: var(--border);
}

.field-inline {
  display: flex;
  align-items: center;
  gap: 8px;
  color: var(--text-2);
  font-size: 12px;
}

.field-inline > span {
  white-space: nowrap;
  font-weight: 600;
}

.compact-select {
  width: auto;
  min-width: 130px;
}

.muted {
  margin: 3px 0 0;
  color: var(--text-3);
  font-size: 12px;
  line-height: 1.55;
}

.check-row {
  display: flex;
  align-items: center;
  gap: 6px;
  color: var(--text-2);
  font-size: 12px;
  cursor: pointer;
}

.check-row input {
  accent-color: var(--accent);
}

.topic-list-view,
.topic-detail-view {
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-width: 0;
  width: 100%;
}

.list-toolbar {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
}

.search-wrap {
  display: flex;
  align-items: center;
  gap: 8px;
  flex: 1 1 280px;
  max-width: 440px;
  min-width: 200px;
  padding-left: 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  color: var(--text-3);
  background: var(--bg-panel);
}

.search-wrap:focus-within {
  border-color: var(--accent);
}

.search-input {
  flex: 1 1 auto;
  min-width: 0;
  border: 0;
  background: transparent;
}

.search-input:focus {
  border: 0;
  outline: none;
}

.toolbar-spacer {
  flex: 1 1 auto;
}

.list-summary {
  color: var(--text-3);
  font-size: 11.5px;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.filter-panel {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 12px 18px;
  padding: 10px 14px;
}

.topic-table-wrap {
  max-height: min(62vh, 680px);
  border: 0;
  border-radius: 0;
}

.topic-table {
  min-width: 720px;
}

.topic-table th,
.topic-table td {
  padding: 9px 12px;
}

.fav-col {
  width: 38px;
  text-align: center !important;
}

.topic-star {
  display: inline-grid;
  place-items: center;
  width: 24px;
  height: 24px;
  padding: 0;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  color: var(--text-3);
  background: transparent;
  cursor: pointer;
}

.topic-star:hover {
  border-color: var(--border);
  color: var(--warning);
  background: var(--bg-hover);
}

.topic-star .filled {
  color: var(--warning);
  fill: currentColor;
}

.topic-row {
  cursor: pointer;
}

.topic-row:hover td {
  background: var(--bg-hover);
}

.topic-row:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: -2px;
}

.topic-row.row-error td {
  background: color-mix(in srgb, var(--danger-tint) 45%, transparent);
}

.name-col {
  max-width: 420px;
  overflow: hidden;
}

.topic-name-cell {
  display: flex;
  align-items: center;
  gap: 2px;
  min-width: 0;
}

.topic-name-btn {
  display: inline-block;
  flex: 0 1 auto;
  min-width: 0;
  max-width: 100%;
  padding: 0;
  border: 0;
  color: var(--text-1);
  background: transparent;
  font-family: var(--font-mono);
  font-size: 12px;
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
  overflow: hidden;
  vertical-align: bottom;
  cursor: pointer;
}

.topic-name-btn:hover {
  color: var(--accent);
}

.topic-copy-btn {
  width: 22px;
  height: 22px;
  margin-left: 2px;
  opacity: 0.55;
}

.topic-row:hover .topic-copy-btn,
.topic-copy-btn:focus-visible {
  opacity: 1;
}

.topic-copy-btn:hover {
  opacity: 1;
}

.row-error-hint {
  flex: 0 0 auto;
  margin-left: 4px;
  color: var(--danger-fg);
  font-size: 10.5px;
  white-space: nowrap;
}

.num-col {
  font-variant-numeric: tabular-nums;
}

.config-count-cell {
  color: var(--text-2);
}

.empty-table {
  margin: 0;
  padding: 24px 12px;
  color: var(--text-3);
  font-size: 12px;
  text-align: center;
}

.page-size {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  margin-left: auto;
  color: var(--text-3);
  font-size: 11.5px;
}

.cap-note {
  margin: 0;
  padding: 0 12px 10px;
}

.overview-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 12px;
}

.health-summary {
  display: flex;
  flex-wrap: wrap;
  gap: 10px 28px;
  margin-bottom: 12px;
}

.health-stat {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.health-value {
  color: var(--text-1);
  font-size: 20px;
  font-weight: 650;
  font-variant-numeric: tabular-nums;
  line-height: 1.2;
}

.health-stat.warn .health-value {
  color: var(--warning);
}

.overview-links {
  display: flex;
  gap: 8px;
}

@media (max-width: 900px) {
  .overview-grid {
    grid-template-columns: 1fr;
  }
}

.compact-metrics {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0;
  margin: 0;
  padding: 7px 2px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-panel);
}

.metric-item {
  min-width: 0;
  padding: 1px 16px;
  border-left: 1px solid var(--border);
}

.metric-item:first-child {
  border-left: 0;
}

.metric-item dt {
  margin-bottom: 2px;
  color: var(--text-3);
  font-size: 11px;
  line-height: 1.4;
  white-space: nowrap;
}

.metric-item dd {
  margin: 0;
  color: var(--text-1);
  font-size: 16px;
  font-weight: 650;
  line-height: 1.3;
  font-variant-numeric: tabular-nums;
}

.metric-item.metric-warn dt,
.metric-item.metric-warn dd {
  color: var(--warning);
}

.metric-item dd.metric-ok {
  color: var(--success-fg);
  font-size: 14px;
}

.config-table-wrap {
  max-height: 420px;
}

.config-table {
  min-width: 780px;
}

.data-table th {
  position: sticky;
  top: 0;
  z-index: 1;
}

.data-table td {
  vertical-align: middle;
}

code {
  padding: 1px 5px;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  font-size: 11.5px;
  overflow-wrap: anywhere;
}

.config-name {
  font-family: var(--font-mono);
  font-weight: 550;
  white-space: nowrap;
}

.config-name-cell {
  white-space: nowrap;
}

.config-doc {
  display: inline-flex;
  align-items: center;
  margin-left: 5px;
  vertical-align: middle;
}

.config-doc-icon {
  display: inline-grid;
  place-items: center;
  width: 15px;
  height: 15px;
  border: 1px solid var(--border-strong);
  border-radius: 50%;
  color: var(--text-3);
  background: transparent;
  font-size: 10px;
  font-weight: 700;
  line-height: 1;
  cursor: help;
}

.config-doc-icon:hover,
.config-doc-icon:focus-visible {
  border-color: var(--accent);
  color: var(--accent);
  outline: none;
}

.config-doc-tooltip {
  position: fixed;
  z-index: 2000;
  display: flex;
  flex-direction: column;
  gap: 4px;
  width: min(310px, calc(100vw - 16px));
  padding: 9px 10px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  color: var(--text-2);
  background: var(--bg-panel);
  box-shadow: 0 10px 28px rgba(0, 0, 0, 0.32);
  font-size: 11.5px;
  line-height: 1.55;
  text-align: left;
  white-space: normal;
  pointer-events: none;
}

.config-doc-tooltip strong {
  color: var(--text-1);
  font-family: var(--font-mono);
  font-size: 11.5px;
}

.config-doc-tooltip-detail {
  color: var(--text-3);
}

.config-doc-tooltip-risk {
  padding-top: 4px;
  border-top: 1px solid var(--border);
  color: var(--warning);
}

.config-filters {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  margin-bottom: 10px;
}

.filter-chip {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 4px 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  color: var(--text-2);
  background: transparent;
  font-size: 11.5px;
  line-height: 1.45;
  cursor: pointer;
}

.filter-chip:hover {
  color: var(--text-1);
  background: var(--bg-hover);
}

.filter-chip.active {
  border-color: color-mix(in srgb, var(--accent) 45%, var(--border));
  color: var(--accent);
  background: var(--accent-tint);
}

.filter-count {
  padding: 0 5px;
  border-radius: var(--radius-pill);
  background: var(--bg-hover);
  color: var(--text-3);
  font-size: 10.5px;
  font-variant-numeric: tabular-nums;
}

.filter-chip.active .filter-count {
  color: var(--accent);
  background: color-mix(in srgb, var(--accent) 16%, transparent);
}

.config-value {
  max-width: 360px;
  overflow-wrap: anywhere;
}

.config-value-btn {
  display: inline-flex;
  align-items: center;
  max-width: 100%;
  padding: 0;
  border: 0;
  color: inherit;
  background: transparent;
  text-align: left;
  cursor: pointer;
}

.config-value-btn:hover .config-value-text {
  border-color: var(--accent);
  color: var(--accent);
}

.config-value-text {
  display: inline-block;
  max-width: 340px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  vertical-align: bottom;
}

.config-actions {
  white-space: nowrap;
}

.config-actions .btn {
  margin-right: 2px;
}

.muted-inline {
  color: var(--text-3);
  font-size: 11.5px;
  white-space: nowrap;
}

.config-key {
  display: inline-flex;
  align-items: center;
  min-height: 32px;
  padding: 0 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-hover);
  color: var(--text-1);
  font-size: 11.5px;
}

.config-search {
  width: 240px;
  flex: 0 0 auto;
}

.config-value-modal {
  width: min(640px, 100%);
}

.config-value-doc {
  margin: 0 0 8px;
  color: var(--text-2);
  font-size: 12px;
  line-height: 1.55;
}

.config-value-full {
  max-height: 340px;
  margin: 0;
  padding: 10px 12px;
  overflow: auto;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  color: var(--text-1);
  background: var(--bg-app);
  font-family: var(--font-mono);
  font-size: 12px;
  line-height: 1.6;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.config-row-risk {
  display: flex;
  align-items: flex-start;
  gap: 6px;
  margin: -2px 0 2px;
  color: var(--text-3);
  font-size: 11px;
  line-height: 1.5;
}

.config-diff {
  margin-top: 12px;
  padding-top: 12px;
  border-top: 1px solid var(--border);
}

.config-diff-head h4 {
  margin: 0 0 3px;
  color: var(--text-1);
  font-size: 13px;
}

.config-diff-head p {
  margin: 0;
}

.config-diff-rows {
  display: flex;
  flex-direction: column;
  gap: 7px;
  margin-top: 8px;
}

.config-diff-row {
  display: flex;
  flex-direction: column;
  gap: 5px;
  padding: 8px 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.config-diff-row.reset {
  border-color: color-mix(in srgb, var(--warning) 38%, var(--border));
  background: color-mix(in srgb, var(--warning) 6%, var(--bg-app));
}

.config-diff-line {
  display: flex;
  align-items: center;
  gap: 6px;
}

.config-diff-values {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
  min-width: 0;
}

.config-diff-old,
.config-diff-new {
  max-width: 100%;
  overflow-wrap: anywhere;
}

.config-diff-old {
  color: var(--text-2);
  text-decoration: line-through;
}

.config-diff-new {
  color: var(--success-fg);
  border-color: color-mix(in srgb, var(--success) 35%, transparent);
  background: color-mix(in srgb, var(--success) 10%, transparent);
}

.config-diff-new.reset {
  color: var(--warning);
  border-color: color-mix(in srgb, var(--warning) 38%, transparent);
  background: color-mix(in srgb, var(--warning) 10%, transparent);
}

.config-diff-arrow {
  color: var(--text-3);
}

.config-risk-list {
  display: flex;
  flex-direction: column;
  gap: 4px;
  margin: 0;
  padding: 0;
  list-style: none;
}

.config-risk {
  display: flex;
  align-items: flex-start;
  gap: 6px;
  color: var(--warning);
  font-size: 11px;
  line-height: 1.5;
}

.config-risk.danger {
  color: var(--danger-fg);
}

.config-result {
  display: flex;
  flex-direction: column;
  gap: 6px;
  margin-top: 12px;
  padding: 9px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.config-result.ok {
  border-color: color-mix(in srgb, var(--success) 35%, transparent);
  background: color-mix(in srgb, var(--success) 8%, var(--bg-app));
}

.config-result.warn {
  border-color: color-mix(in srgb, var(--warning) 38%, transparent);
  background: color-mix(in srgb, var(--warning) 8%, var(--bg-app));
}

.config-result.error {
  border-color: var(--danger-border);
  background: color-mix(in srgb, var(--danger-tint) 55%, var(--bg-app));
}

.config-result-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.config-result-head strong {
  color: var(--text-1);
  font-size: 12.5px;
}

.config-result-desc {
  margin: 0;
  color: var(--text-2);
  font-size: 11.5px;
  line-height: 1.55;
}

.config-result-items {
  display: flex;
  flex-direction: column;
  gap: 5px;
  margin: 0;
  padding: 0;
  list-style: none;
}

.config-result-item {
  display: flex;
  flex-direction: column;
  gap: 3px;
  padding: 6px 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-panel);
}

.config-result-item-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.config-result-values {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 5px;
  color: var(--text-2);
  font-size: 11.5px;
}

.config-result-message {
  margin: 0;
  color: var(--text-3);
  font-size: 11px;
  line-height: 1.5;
}

.error-text {
  display: inline-block;
  margin-left: 6px;
  color: var(--danger-fg);
  font-size: 11px;
}

.placeholder {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 8px;
  min-height: 180px;
  justify-content: center;
  color: var(--text-2);
  font-size: 12.5px;
  line-height: 1.6;
}

.placeholder p {
  margin: 0;
}

.error-box {
  border-color: var(--danger-border);
  background: color-mix(in srgb, var(--danger-tint) 55%, var(--bg-panel));
}

.error-box h3,
.error-box p {
  color: var(--danger-fg);
}

.error-inline {
  margin: 8px 0 0;
}

.partition-table-wrap {
  max-height: 460px;
}

.partition-table {
  min-width: 860px;
}

.partition-row {
  cursor: pointer;
}

.partition-row:hover td {
  background: var(--bg-hover);
}

.partition-row:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: -2px;
}

.partition-id-cell {
  white-space: nowrap;
}

.partition-id-btn {
  padding: 0;
  border: 0;
  color: var(--accent);
  background: transparent;
  font-family: var(--font-mono);
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
}

.partition-id-btn:hover {
  text-decoration: underline;
}

.partition-id-cell .icon-btn {
  margin-left: 4px;
  vertical-align: middle;
}

.broker-chip {
  display: inline-flex;
  align-items: center;
  padding: 2px 6px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  color: var(--text-1);
  background: var(--bg-hover);
  font-family: var(--font-mono);
  font-size: 11px;
  line-height: 1.4;
  white-space: nowrap;
  cursor: pointer;
}

.broker-chip:hover {
  border-color: var(--accent);
  color: var(--accent);
}

.broker-chip.warn {
  border-color: color-mix(in srgb, var(--warning) 40%, transparent);
  color: var(--warning);
  background: color-mix(in srgb, var(--warning) 8%, transparent);
}

.broker-chip.unknown {
  border-style: dashed;
  color: var(--text-3);
}

.partition-broker-list {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
  max-width: 260px;
}

.partition-count-cell {
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.partition-count-cell.warn {
  color: var(--warning);
}

.count-hint {
  color: var(--text-3);
  font-size: 10.5px;
}

.partition-status-cell {
  min-width: 150px;
  white-space: normal;
}

.partition-status-cell .tag {
  margin: 1px 3px 1px 0;
}

.partition-more {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin-top: 8px;
}

.partition-table-note,
.partition-offline-note {
  margin: 8px 0 0;
  color: var(--text-3);
  font-size: 11px;
  line-height: 1.55;
}

.drawer-backdrop {
  position: fixed;
  inset: 0;
  z-index: 25;
  display: flex;
  justify-content: flex-end;
  background: rgba(6, 7, 12, 0.5);
}

.partition-drawer {
  display: flex;
  flex-direction: column;
  width: min(520px, 100%);
  height: 100%;
  border-left: 1px solid var(--border-strong);
  background: var(--bg-panel);
  box-shadow: -18px 0 50px rgba(0, 0, 0, 0.35);
}

.partition-drawer-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 10px;
  padding: 16px 18px 12px;
  border-bottom: 1px solid var(--border);
}

.partition-drawer-head h3 {
  margin: 0;
  color: var(--text-1);
  font-size: 15px;
  font-weight: 650;
  overflow-wrap: anywhere;
}

.partition-drawer-head p {
  margin: 3px 0 0;
}

.partition-drawer-body {
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-height: 0;
  padding: 14px 18px 18px;
  overflow: auto;
}

.partition-health-row {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
}

.partition-drawer-body .partition-offline-note {
  margin: 0;
  padding: 7px 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.partition-detail-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 8px 12px;
  margin: 0;
}

.partition-detail-grid > div {
  min-width: 0;
  padding: 8px 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.partition-detail-grid dt {
  margin-bottom: 4px;
  color: var(--text-3);
  font-size: 11px;
}

.partition-detail-grid dd {
  margin: 0;
  min-width: 0;
  color: var(--text-1);
  font-size: 12px;
  overflow-wrap: anywhere;
}

.partition-id-inline {
  display: flex;
  align-items: center;
  gap: 6px;
}

.partition-drawer-section {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding-top: 10px;
  border-top: 1px solid var(--border);
}

.partition-drawer-section h4 {
  margin: 0;
  color: var(--text-1);
  font-size: 12.5px;
  font-weight: 650;
}

.broker-chip-list {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
}

.partition-compare-table {
  min-width: 0;
}

.partition-extra-isr {
  margin-top: 4px;
}

.partition-error-text {
  margin: 0;
  padding: 8px 9px;
  border: 1px solid var(--danger-border);
  border-radius: var(--radius-md);
  color: var(--danger-fg);
  background: var(--danger-tint);
  font-family: var(--font-mono);
  font-size: 11.5px;
  line-height: 1.55;
  overflow-wrap: anywhere;
}

.partition-drawer-actions {
  display: flex;
  justify-content: flex-end;
  padding-top: 10px;
  border-top: 1px solid var(--border);
}

.broker-info-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
  margin: 0;
}

.broker-info-list > div {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  padding: 7px 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.broker-info-list dt {
  color: var(--text-3);
  font-size: 11.5px;
}

.broker-info-list dd {
  margin: 0;
  min-width: 0;
  color: var(--text-1);
  font-size: 12px;
  text-align: right;
  overflow-wrap: anywhere;
}

.modal-backdrop.top {
  z-index: 45;
}

.form-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 11px 12px;
}

.field.span-2 {
  grid-column: 1 / -1;
}

.config-editor {
  display: flex;
  flex-direction: column;
  gap: 8px;
  margin-top: 14px;
  padding-top: 12px;
  border-top: 1px solid var(--border);
}

.config-editor-head h4 {
  margin: 0 0 3px;
  font-size: 13px;
  color: var(--text-1);
}

.config-editor-head p {
  margin: 0;
}

.config-rows {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.edit-rows {
  max-height: 260px;
  overflow: auto;
  padding-right: 2px;
}

.config-row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1fr) auto;
  gap: 6px;
  align-items: center;
}

.quick-row {
  display: grid;
  grid-template-columns: minmax(0, 1.5fr) minmax(0, 1fr) auto;
  gap: 6px;
  margin-top: 10px;
}

.confirm-message {
  margin: 0 0 8px;
  color: var(--text-1);
  font-size: 12.5px;
  line-height: 1.6;
}

.confirm-detail {
  margin: 0 0 10px;
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  color: var(--text-2);
  background: var(--bg-app);
  font-size: 11.5px;
  line-height: 1.55;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.confirm-input {
  margin-top: 4px;
}

@media (max-width: 620px) {
  .form-grid,
  .config-row,
  .quick-row {
    grid-template-columns: 1fr;
  }

  .compact-metrics {
    gap: 6px 0;
  }

  .metric-item:nth-child(odd) {
    border-left: 0;
  }

  .card-head {
    flex-direction: column;
  }

  .config-search {
    width: 100%;
  }
}

.detail-tabs {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
  padding: 4px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--bg-card);
}

.detail-tab {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 6px 14px;
  border: 1px solid transparent;
  border-radius: var(--radius-md);
  color: var(--text-2);
  background: transparent;
  font-size: 12px;
  font-weight: 550;
  cursor: pointer;
}

.detail-tab:hover {
  color: var(--text-1);
  background: var(--bg-hover);
}

.detail-tab.active {
  border-color: color-mix(in srgb, var(--accent) 35%, var(--border));
  color: var(--accent);
  background: var(--accent-tint);
}

.detail-tab:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 1px;
}

</style>
