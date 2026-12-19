<script setup lang="ts">
import { computed, onMounted, onUnmounted, reactive, ref, watch } from 'vue'
import EmptyPanel from '../components/EmptyPanel.vue'
import StatePanel from '../components/StatePanel.vue'
import SectionHeader from '../components/SectionHeader.vue'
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
  updateTopicConfig,
  type TopicConfigChange,
  type TopicDetail,
  type TopicSummary,
} from '../topics'

interface ConfigRow {
  key: string
  value: string
}

interface EditConfigRow {
  name: string
  value: string
  original?: string
  isNew: boolean
  reset: boolean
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

const props = defineProps<{
  workbench?: boolean
  selectedTopicName?: string
}>()

const emit = defineEmits<{
  (event: 'select-topic', topic: string): void
}>()

const CONFIG_SOURCE_LABELS: Record<string, string> = {
  DYNAMIC_TOPIC: 'Topic 动态覆盖',
  DYNAMIC_BROKER: 'Broker 动态',
  DYNAMIC_DEFAULT_BROKER: 'Broker 默认动态',
  STATIC_BROKER: 'Broker 静态',
  DEFAULT: 'Broker 默认',
  UNKNOWN: '未知来源',
}

const CONFIG_SOURCE_ORDER: Record<string, number> = {
  DYNAMIC_TOPIC: 0,
  DYNAMIC_BROKER: 1,
  DYNAMIC_DEFAULT_BROKER: 2,
  STATIC_BROKER: 3,
  DEFAULT: 4,
  UNKNOWN: 5,
}

const topics = ref<TopicSummary[]>([])
const listLoading = ref(false)
const listLoaded = ref(false)
const listError = ref('')
const searchQuery = ref('')
const showInternal = ref(false)
const selectedTopic = ref('')

const detail = ref<TopicDetail | null>(null)
const detailLoading = ref(false)
const detailError = ref('')
const configFilter = ref('')
const detailTab = ref<'overview' | 'consumers' | 'messages'>('overview')

const notice = ref('')
let noticeTimer: number | undefined

const isConnected = computed(() => activeConnection.value?.runtime?.state === 'connected')
const adminUnlocked = computed(() => settings.adminUnlocked)

const filteredTopics = computed(() => {
  const query = searchQuery.value.trim().toLowerCase()
  return topics.value
    .filter((topic) => showInternal.value || !topic.internal)
    .filter((topic) => !query || topic.name.toLowerCase().includes(query))
    .slice()
    .sort(
      (a, b) =>
        Number(a.internal) - Number(b.internal) || a.name.localeCompare(b.name),
    )
})

const brokerMap = computed(() => {
  const map = new Map<number, BrokerInfo>()
  for (const broker of detail.value?.brokers ?? []) map.set(broker.id, broker)
  return map
})

const replicationFactor = computed(() => {
  const first = detail.value?.partitions[0]
  return first ? first.replicas.length : 0
})

const dynamicConfigCount = computed(
  () =>
    detail.value?.configs.filter(
      (item) => item.source === 'DYNAMIC_TOPIC' && !item.is_default,
    ).length ?? 0,
)

const filteredConfigs = computed(() => {
  const query = configFilter.value.trim().toLowerCase()
  return (detail.value?.configs ?? [])
    .filter((item) => {
      if (!query) return true
      return (
        item.name.toLowerCase().includes(query) ||
        (item.value ?? '').toLowerCase().includes(query) ||
        configSourceLabel(item.source).toLowerCase().includes(query)
      )
    })
    .slice()
    .sort(
      (a, b) =>
        (CONFIG_SOURCE_ORDER[a.source] ?? 9) - (CONFIG_SOURCE_ORDER[b.source] ?? 9) ||
        a.name.localeCompare(b.name),
    )
})

function setNotice(message: string): void {
  notice.value = message
  if (noticeTimer) window.clearTimeout(noticeTimer)
  noticeTimer = window.setTimeout(() => {
    notice.value = ''
  }, 5000)
}

function configSourceLabel(source: string): string {
  return CONFIG_SOURCE_LABELS[source] ?? source
}

function brokerLabel(id?: number | null): string {
  if (id === null || id === undefined) return '—（无 Leader）'
  const broker = brokerMap.value.get(id)
  if (!broker) return `Broker ${id}`
  return `Broker ${id} · ${broker.host}:${broker.port}`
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
  configFilter.value = ''
  detailTab.value = 'overview'
}

async function loadDetail(topicName: string, silent = false): Promise<void> {
  const connectionId = activeConnectionId.value
  if (!isConnected.value || !connectionId || !topicName) {
    clearDetail()
    return
  }
  const seq = ++detailSeq
  if (!silent) detailLoading.value = true
  detailError.value = ''
  try {
    const data = await getTopicDetail(connectionId, topicName)
    if (seq !== detailSeq) return
    selectedTopic.value = topicName
    detail.value = data
  } catch (err) {
    if (seq !== detailSeq) return
    detail.value = null
    detailError.value = connectionErrorMessage(err)
  } finally {
    if (seq === detailSeq) detailLoading.value = false
  }
}

async function selectTopic(topicName: string): Promise<void> {
  if (topicName === selectedTopic.value && detail.value?.name === topicName) return
  selectedTopic.value = topicName
  detail.value = null
  configFilter.value = ''
  detailTab.value = 'overview'
  await loadDetail(topicName)
}

async function refreshTopics(preferredTopic?: string): Promise<void> {
  if (!isConnected.value || !activeConnectionId.value) {
    topics.value = []
    listError.value = ''
    listLoaded.value = true
    selectedTopic.value = ''
    clearDetail()
    return
  }
  const connectionId = activeConnectionId.value
  const seq = ++listSeq
  listLoading.value = true
  listError.value = ''
  try {
    const data = await listTopics(connectionId)
    if (seq !== listSeq) return
    topics.value = data
    listLoaded.value = true
    const preferred = preferredTopic ?? (props.workbench ? props.selectedTopicName : undefined)
    const exists = (name?: string): name is string =>
      !!name && data.some((topic) => topic.name === name)
    const chosen = exists(preferred)
      ? preferred
      : exists(selectedTopic.value)
        ? selectedTopic.value
        : props.workbench
          ? ''
          : (filteredTopics.value[0]?.name ?? data[0]?.name ?? '')
    if (!chosen) {
      selectedTopic.value = ''
      clearDetail()
      return
    }
    if (chosen !== selectedTopic.value) {
      selectedTopic.value = chosen
      detail.value = null
      detailTab.value = 'overview'
    }
    await loadDetail(chosen, !!detail.value && detail.value.name === chosen)
  } catch (err) {
    if (seq !== listSeq) return
    listError.value = connectionErrorMessage(err)
    topics.value = []
    selectedTopic.value = ''
    clearDetail()
  } finally {
    if (seq === listSeq) listLoading.value = false
  }
}

function resetForConnection(): void {
  listSeq += 1
  topics.value = []
  listLoaded.value = false
  listError.value = ''
  listLoading.value = false
  searchQuery.value = ''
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

watch(
  () => props.selectedTopicName,
  (name) => {
    if (!props.workbench) return
    if (!name) {
      selectedTopic.value = ''
      clearDetail()
      return
    }
    if (name === selectedTopic.value && detail.value?.name === name) return
    void selectTopic(name)
  },
)

watch(selectedTopic, (name) => {
  if (props.workbench && name) emit('select-topic', name)
})

onMounted(() => {
  if (!activeConnection.value) void loadConnections({ silent: true })
})

onUnmounted(() => {
  if (noticeTimer) window.clearTimeout(noticeTimer)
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
        await refreshTopics(name)
      } catch (err) {
        createError.value = connectionErrorMessage(err)
        throw err
      } finally {
        createBusy.value = false
      }
    },
  })
}

// 修改 Topic 配置
const configEditOpen = ref(false)
const configEditTopic = ref('')
const configEditRows = ref<EditConfigRow[]>([])
const configEditQuickKey = ref('')
const configEditQuickValue = ref('')
const configEditError = ref('')
const configEditBusy = ref(false)

function openConfigEdit(): void {
  if (!adminUnlocked.value || !detail.value) return
  configEditTopic.value = detail.value.name
  configEditRows.value = detail.value.configs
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
    }))
  configEditQuickKey.value = ''
  configEditQuickValue.value = ''
  configEditError.value = ''
  configEditOpen.value = true
}

function closeConfigEdit(): void {
  if (configEditBusy.value) return
  configEditOpen.value = false
  configEditError.value = ''
}

function addQuickConfigEdit(): void {
  configEditError.value = ''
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
  configEditRows.value.splice(index, 1)
}

function toggleConfigReset(row: EditConfigRow): void {
  if (row.isNew) return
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
  const lines = changes.map((change) => {
    if (change.value === null || change.value === '') {
      return `${change.name} → 恢复默认`
    }
    return `${change.name} = ${change.value}`
  })
  askConfirm({
    title: '确认修改 Topic 配置',
    message: `将修改 Topic「${topic}」的 ${changes.length} 项配置。未提交的动态配置会保留，不会被重置。`,
    detail: lines.join('\n'),
    confirmLabel: '保存配置',
    danger: true,
    action: async () => {
      configEditBusy.value = true
      try {
        await updateTopicConfig(activeConnectionId.value, topic, changes, true)
        configEditOpen.value = false
        configEditError.value = ''
        setNotice(`Topic「${topic}」配置已更新`)
        await refreshTopics(topic)
      } catch (err) {
        configEditError.value = connectionErrorMessage(err)
        throw err
      } finally {
        configEditBusy.value = false
      }
    },
  })
}

// 增加 Partition
const addPartitionsOpen = ref(false)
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
        await refreshTopics(topic)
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
          if (props.workbench) emit('select-topic', '')
        }
        await refreshTopics()
      } catch (err) {
        throw err
      }
    },
  })
}
</script>

<template>
  <section class="topics">
    <SectionHeader
      :title="workbench ? 'Topic 详情' : 'Topic 管理'"
      :description="
        workbench
          ? '查看当前 Topic 的分区、Leader、Replica、ISR 与配置项；切换左侧 Topic 或关闭 Topic 标签即可在多个 Topic 间切换。'
          : '查看真实 Kafka Topic、分区、Leader、Replica、ISR 与配置项；创建、修改配置、增加 Partition、删除均需先启用管理操作并二次确认。'
      "
    >
      <template #actions>
        <span class="admin-state" :class="adminUnlocked ? 'unlocked' : 'locked'">
          {{ adminUnlocked ? '管理操作已启用' : '管理操作已锁定' }}
        </span>
        <button
          v-if="workbench"
          class="btn small"
          type="button"
          :disabled="!adminUnlocked"
          :title="!adminUnlocked ? '请先启用 Topic 管理操作' : ''"
          @click="openCreate"
        >
          新建 Topic
        </button>
        <button class="btn small" type="button" @click="toggleAdminMode">
          {{ adminUnlocked ? '锁定管理操作' : '启用管理操作' }}
        </button>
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
      <p v-else class="banner" role="status">
        当前为只读模式。创建 Topic、修改配置、增加 Partition 与删除默认关闭；点击右上角「启用管理操作」后才可执行。
      </p>

      <div class="topics-layout" :class="{ workbench: workbench }">
        <aside v-if="!workbench" class="card topic-side">
          <div class="side-head">
            <div>
              <h3>Topic 列表</h3>
              <p class="muted">共 {{ topics.length }} 个，当前显示 {{ filteredTopics.length }} 个</p>
            </div>
            <button
              class="btn small"
              type="button"
              :disabled="listLoading"
              @click="refreshTopics()"
            >
              {{ listLoading ? '刷新中…' : '刷新' }}
            </button>
          </div>
          <input
            v-model="searchQuery"
            class="input"
            type="search"
            placeholder="搜索 Topic 名称"
            aria-label="搜索 Topic 名称"
          />
          <label class="check-row small">
            <input v-model="showInternal" type="checkbox" />
            <span>显示内部 Topic（__ 开头，默认隐藏）</span>
          </label>
          <p v-if="listError" class="error-inline" role="alert">{{ listError }}</p>
          <p v-if="listLoading && !topics.length" class="muted side-hint">正在读取 Topic 列表…</p>
          <p v-else-if="!filteredTopics.length" class="muted side-hint">
            {{ topics.length ? '没有匹配的 Topic' : '当前集群暂无 Topic' }}
          </p>
          <div v-else class="topic-items">
            <button
              v-for="topic in filteredTopics"
              :key="topic.name"
              class="topic-item"
              :class="{ active: topic.name === selectedTopic }"
              type="button"
              @click="selectTopic(topic.name)"
            >
              <span class="topic-name">{{ topic.name }}</span>
              <span class="topic-meta">
                {{ topic.partitions }} 分区 · RF {{ topic.replication_factor }}
                <template v-if="topic.internal"> · 内部</template>
                <template v-if="topic.error"> · 元数据异常</template>
              </span>
            </button>
          </div>
        </aside>

        <div class="topic-main">
          <StatePanel
            v-if="listLoading && !topics.length"
            kind="loading"
            title="正在读取 Topic 列表与集群元数据…"
          />
          <StatePanel
            v-else-if="listError && !topics.length"
            kind="error"
            icon="list"
            title="读取 Topic 列表失败"
            :description="listError"
          >
            <template #action>
              <button class="btn" type="button" :disabled="listLoading" @click="refreshTopics()">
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
          <StatePanel
            v-else-if="detailLoading && !detail"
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
                :disabled="detailLoading || !selectedTopic"
                @click="loadDetail(selectedTopic)"
              >
                重试
              </button>
            </template>
          </StatePanel>

          <template v-else-if="detail">
            <article class="card detail-head">
              <div class="detail-title-row">
                <div>
                  <h3>
                    {{ detail.name }}
                    <span v-if="detail.internal" class="tag">内部 Topic</span>
                  </h3>
                  <p class="muted">
                    集群：{{ activeConnection?.name }} · {{ activeConnection?.bootstrap_servers }}
                  </p>
                </div>
                <div class="detail-actions">
                  <button
                    class="btn small"
                    type="button"
                    :disabled="detailLoading"
                    @click="loadDetail(detail.name)"
                  >
                    {{ detailLoading ? '刷新中…' : '刷新详情' }}
                  </button>
                  <button
                    class="btn small"
                    type="button"
                    :disabled="!adminUnlocked"
                    :title="!adminUnlocked ? '请先启用 Topic 管理操作' : ''"
                    @click="openConfigEdit"
                  >
                    修改配置
                  </button>
                  <button
                    class="btn small"
                    type="button"
                    :disabled="!adminUnlocked"
                    :title="!adminUnlocked ? '请先启用 Topic 管理操作' : ''"
                    @click="openAddPartitions"
                  >
                    增加 Partition
                  </button>
                  <button
                    class="btn small danger"
                    type="button"
                    :disabled="!adminUnlocked || detail.internal"
                    :title="
                      detail.internal
                        ? '内部 Topic 由 Kafka 管理，禁止删除'
                        : !adminUnlocked
                          ? '请先启用 Topic 管理操作'
                          : ''
                    "
                    @click="requestDeleteTopic(detail.name)"
                  >
                    删除 Topic
                  </button>
                </div>
              </div>
              <dl class="overview-grid">
                <div>
                  <dt>Topic 名称</dt>
                  <dd>{{ detail.name }}</dd>
                </div>
                <div>
                  <dt>Partition 数量</dt>
                  <dd>{{ detail.partitions.length }}</dd>
                </div>
                <div>
                  <dt>Replication Factor</dt>
                  <dd>{{ replicationFactor }}</dd>
                </div>
                <div>
                  <dt>Broker 数量</dt>
                  <dd>{{ detail.brokers.length }}</dd>
                </div>
              </dl>
              <p v-if="!adminUnlocked" class="muted locked-hint">
                当前为只读模式；创建、修改配置、增加 Partition 与删除需先启用管理操作。
              </p>
            </article>

            <nav class="topic-tabs" role="tablist" aria-label="Topic 视图">
              <button
                class="topic-tab"
                :class="{ active: detailTab === 'overview' }"
                type="button"
                role="tab"
                :aria-selected="detailTab === 'overview'"
                @click="detailTab = 'overview'"
              >
                概览与配置
              </button>
              <button
                class="topic-tab"
                :class="{ active: detailTab === 'consumers' }"
                type="button"
                role="tab"
                :aria-selected="detailTab === 'consumers'"
                @click="detailTab = 'consumers'"
              >
                消费者
              </button>
              <button
                class="topic-tab"
                :class="{ active: detailTab === 'messages' }"
                type="button"
                role="tab"
                :aria-selected="detailTab === 'messages'"
                @click="detailTab = 'messages'"
              >
                消息查询
              </button>
            </nav>

            <template v-if="detailTab === 'overview'">
            <article class="card">
              <div class="card-head">
                <div>
                  <h4>Partition / Replica / ISR</h4>
                  <p class="muted">Leader、Replica 与 ISR 均来自真实 Kafka 元数据。</p>
                </div>
                <span class="muted">{{ detail.partitions.length }} 个 Partition</span>
              </div>
              <div class="table-wrap">
                <table class="data-table">
                  <thead>
                    <tr>
                      <th>Partition ID</th>
                      <th>Leader Broker</th>
                      <th>Replica</th>
                      <th>ISR</th>
                      <th>状态</th>
                    </tr>
                  </thead>
                  <tbody>
                    <tr v-for="partition in detail.partitions" :key="partition.id">
                      <td>{{ partition.id }}</td>
                      <td>{{ brokerLabel(partition.leader) }}</td>
                      <td><code>{{ partition.replicas.length ? partition.replicas.join(', ') : '—' }}</code></td>
                      <td><code>{{ partition.isr.length ? partition.isr.join(', ') : '—' }}</code></td>
                      <td>
                        <span v-if="partition.leader === null || partition.leader === undefined" class="tag warn">无 Leader</span>
                        <span
                          v-else-if="partition.isr.length < partition.replicas.length"
                          class="tag warn"
                        >
                          ISR 不足
                        </span>
                        <span v-else class="tag ok">正常</span>
                        <span v-if="partition.error" class="error-text">{{ partition.error }}</span>
                      </td>
                    </tr>
                  </tbody>
                </table>
              </div>
            </article>

            <article class="card">
              <div class="card-head">
                <div>
                  <h4>Topic 配置项</h4>
                  <p class="muted">
                    共 {{ detail.configs.length }} 项，动态覆盖 {{ dynamicConfigCount }} 项；来源与只读/敏感标记来自 Broker。
                  </p>
                </div>
                <input
                  v-model="configFilter"
                  class="input config-search"
                  type="search"
                  placeholder="过滤配置项"
                  aria-label="过滤配置项"
                />
              </div>
              <p v-if="!filteredConfigs.length" class="muted">没有匹配的配置项。</p>
              <div v-else class="table-wrap config-table-wrap">
                <table class="data-table">
                  <thead>
                    <tr>
                      <th>配置项</th>
                      <th>值</th>
                      <th>来源</th>
                      <th>属性</th>
                    </tr>
                  </thead>
                  <tbody>
                    <tr v-for="item in filteredConfigs" :key="item.name">
                      <td><code>{{ item.name }}</code></td>
                      <td class="config-value">
                        <span v-if="item.is_sensitive">已隐藏（敏感）</span>
                        <span v-else-if="item.value === null || item.value === undefined">—（未设置）</span>
                        <code v-else>{{ item.value }}</code>
                      </td>
                      <td>
                        <span
                          class="tag"
                          :class="item.source === 'DYNAMIC_TOPIC' ? 'dynamic' : ''"
                        >
                          {{ configSourceLabel(item.source) }}
                        </span>
                      </td>
                      <td>
                        {{ item.is_read_only ? '只读' : item.is_default ? '默认值' : '可修改' }}
                      </td>
                    </tr>
                  </tbody>
                </table>
              </div>
            </article>
            </template>

            <TopicConsumersPanel
              v-else-if="detailTab === 'consumers'"
              :key="`consumers-${detail.name}`"
              :topic="detail.name"
            />

            <TopicMessagesPanel
              v-else
              :key="`messages-${detail.name}`"
              :topic="detail.name"
              :partitions="detail.partitions.map((partition) => partition.id)"
            />
          </template>

          <StatePanel
            v-else
            kind="empty"
            icon="list"
            :title="workbench ? '从左侧 Topic 列表选择 Topic' : '请选择左侧 Topic'"
            :description="
              workbench
                ? '选择后在此查看分区、Leader、Replica、ISR 与配置项；也可先启用管理操作并新建 Topic。'
                : '选择后查看分区、Leader、Replica / ISR 与配置项。'
            "
          >
            <template #action>
              <button
                v-if="workbench && adminUnlocked"
                class="btn primary"
                type="button"
                @click="openCreate"
              >
                新建 Topic
              </button>
            </template>
          </StatePanel>
        </div>
      </div>
    </template>

    <!-- 创建 Topic -->
    <div v-if="createOpen" class="modal-backdrop" @click.self="closeCreate">
      <div class="modal card" role="dialog" aria-modal="true" aria-labelledby="create-topic-title">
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

    <!-- 修改 Topic 配置 -->
    <div v-if="configEditOpen" class="modal-backdrop" @click.self="closeConfigEdit">
      <div class="modal card" role="dialog" aria-modal="true" aria-labelledby="edit-config-title">
        <header class="modal-head">
          <div>
            <h3 id="edit-config-title">修改配置 · {{ configEditTopic }}</h3>
            <p>
              仅提交变更项；后端会保留其他动态覆盖配置。清空已有值或点击「恢复默认」会将该配置项重置为 Broker 默认值。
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
          <div v-for="(row, index) in configEditRows" :key="`${row.name}-${index}`" class="config-row">
            <input
              v-if="row.isNew"
              v-model="row.name"
              class="input"
              type="text"
              list="kafka-common-config-keys"
              autocomplete="off"
              placeholder="配置项名称"
            />
            <code v-else class="config-key">{{ row.name }}</code>
            <input
              v-model="row.value"
              class="input"
              type="text"
              autocomplete="off"
              :disabled="!row.isNew && row.reset"
              :placeholder="!row.isNew && row.reset ? '保存后恢复 Broker 默认值' : '配置值'"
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
              v-else
              class="btn small"
              :class="{ danger: !row.reset }"
              type="button"
              @click="toggleConfigReset(row)"
            >
              {{ row.reset ? '取消重置' : '恢复默认' }}
            </button>
          </div>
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

        <p v-if="configEditError" class="error-inline" role="alert">{{ configEditError }}</p>

        <footer class="modal-foot">
          <span class="spacer"></span>
          <button
            class="btn"
            type="button"
            :disabled="configEditBusy"
            @click="closeConfigEdit"
          >
            取消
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

    <!-- 增加 Partition -->
    <div v-if="addPartitionsOpen" class="modal-backdrop" @click.self="closeAddPartitions">
      <div class="modal small card" role="dialog" aria-modal="true" aria-labelledby="add-partitions-title">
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

.card {
  padding: 16px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--bg-panel);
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
  padding: 4px 9px;
  border: 1px solid var(--border);
  border-radius: 999px;
  font-size: 11.5px;
  white-space: nowrap;
}

.admin-state.locked {
  color: var(--text-2);
  background: var(--bg-hover);
}

.admin-state.unlocked {
  border-color: color-mix(in srgb, var(--warning) 40%, transparent);
  color: var(--text-1);
  background: color-mix(in srgb, var(--warning) 12%, transparent);
}

.topics-layout {
  display: grid;
  grid-template-columns: 280px minmax(0, 1fr);
  gap: 14px;
  align-items: start;
}

.topics-layout.workbench {
  grid-template-columns: minmax(0, 1fr);
}

.topic-side {
  position: sticky;
  top: 0;
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.side-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 8px;
}

.side-head h3,
.detail-head h3,
.placeholder h3 {
  margin: 0;
  font-size: 14px;
  font-weight: 650;
  color: var(--text-1);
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

.side-hint {
  margin: 4px 0 0;
}

.topic-items {
  display: flex;
  flex-direction: column;
  gap: 5px;
  max-height: 540px;
  overflow: auto;
  padding-right: 2px;
}

.topic-item {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 4px;
  width: 100%;
  padding: 8px 10px;
  border: 1px solid transparent;
  border-radius: var(--radius-md);
  color: var(--text-1);
  background: transparent;
  text-align: left;
  cursor: pointer;
}

.topic-item:hover {
  border-color: var(--border);
  background: var(--bg-hover);
}

.topic-item.active {
  border-color: color-mix(in srgb, var(--accent) 45%, transparent);
  background: var(--accent-tint);
}

.topic-name {
  width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 12.5px;
  font-weight: 600;
}

.topic-meta {
  font-size: 11px;
  color: var(--text-3);
}

.topic-main {
  display: flex;
  flex-direction: column;
  gap: 14px;
  min-width: 0;
}

.detail-head {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.detail-title-row {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
}

.detail-title-row h3 {
  display: flex;
  align-items: center;
  gap: 8px;
  overflow-wrap: anywhere;
}

.detail-actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 6px;
  flex: 0 0 auto;
}

.btn.danger {
  border-color: var(--danger-border);
  color: var(--danger-fg);
  background: var(--danger-tint);
}

.btn.danger:hover:not(:disabled) {
  border-color: var(--danger-fg);
  background: color-mix(in srgb, var(--danger-fg) 14%, transparent);
}

.btn.small {
  padding: 4px 9px;
  font-size: 11.5px;
}

.overview-grid {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 10px;
  margin: 0;
}

.overview-grid > div {
  min-width: 0;
  padding: 9px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.overview-grid dt {
  margin-bottom: 4px;
  color: var(--text-3);
  font-size: 11px;
}

.overview-grid dd {
  margin: 0;
  color: var(--text-1);
  font-size: 13px;
  font-weight: 600;
  overflow-wrap: anywhere;
}

.locked-hint {
  margin: 0;
}

.card-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 10px;
}

.card-head h4 {
  margin: 0;
  font-size: 13px;
  font-weight: 650;
  color: var(--text-1);
}

.table-wrap {
  overflow: auto;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
}

.config-table-wrap {
  max-height: 360px;
}

.data-table {
  width: 100%;
  border-collapse: collapse;
  font-size: 12px;
}

.data-table th {
  position: sticky;
  top: 0;
  z-index: 1;
  padding: 8px 10px;
  border-bottom: 1px solid var(--border);
  color: var(--text-2);
  background: var(--bg-app);
  font-size: 11.5px;
  font-weight: 600;
  text-align: left;
  white-space: nowrap;
}

.data-table td {
  padding: 7px 10px;
  border-bottom: 1px solid var(--border);
  color: var(--text-1);
  vertical-align: top;
}

.data-table tr:last-child td {
  border-bottom: 0;
}

code {
  padding: 1px 5px;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  font-size: 11.5px;
  overflow-wrap: anywhere;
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

.config-value {
  max-width: 440px;
  overflow-wrap: anywhere;
}

.config-search {
  width: 220px;
  flex: 0 0 auto;
}

.tag {
  display: inline-flex;
  align-items: center;
  padding: 2px 7px;
  border: 1px solid var(--border);
  border-radius: 999px;
  color: var(--text-2);
  background: var(--bg-hover);
  font-size: 10.5px;
  white-space: nowrap;
}

.tag.ok {
  border-color: color-mix(in srgb, var(--success) 35%, transparent);
  color: var(--success);
  background: color-mix(in srgb, var(--success) 8%, transparent);
}

.tag.warn {
  border-color: color-mix(in srgb, var(--warning) 40%, transparent);
  color: var(--text-1);
  background: color-mix(in srgb, var(--warning) 10%, transparent);
}

.tag.dynamic {
  border-color: color-mix(in srgb, var(--accent) 40%, transparent);
  color: var(--accent);
  background: var(--accent-tint);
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
  padding: 8px 10px;
  border: 1px solid var(--danger-border);
  border-radius: var(--radius-md);
  color: var(--danger-fg);
  background: var(--danger-tint);
  font-size: 12px;
  line-height: 1.5;
  overflow-wrap: anywhere;
}

.modal-backdrop {
  position: fixed;
  inset: 0;
  z-index: 20;
  display: flex;
  align-items: flex-start;
  justify-content: center;
  padding: 32px 18px;
  overflow: auto;
  background: rgba(6, 7, 12, 0.62);
}

.modal-backdrop.top {
  z-index: 30;
}

.modal {
  width: min(720px, 100%);
  padding: 18px;
  box-shadow: 0 18px 50px rgba(0, 0, 0, 0.35);
}

.modal.small {
  width: min(460px, 100%);
}

.modal-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 14px;
}

.modal h3 {
  margin: 0 0 6px;
  font-size: 15px;
  color: var(--text-1);
}

.modal-head p {
  margin: 0;
  color: var(--text-2);
  font-size: 12px;
  line-height: 1.55;
}

.form-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 11px 12px;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
  color: var(--text-2);
  font-size: 12px;
}

.field.span-2 {
  grid-column: 1 / -1;
}

.field > span {
  color: var(--text-2);
  font-weight: 550;
}

.field small {
  color: var(--text-3);
  font-size: 11px;
  line-height: 1.45;
}

.input {
  width: 100%;
  min-height: 32px;
  padding: 6px 8px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  color: var(--text-1);
  background: var(--bg-app);
  font: inherit;
  font-size: 12.5px;
}

.input:focus {
  outline: 2px solid var(--accent);
  outline-offset: 1px;
  border-color: var(--accent);
}

.input:disabled {
  opacity: 0.65;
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

.modal-foot {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-top: 16px;
}

.modal-foot .spacer {
  flex: 1 1 auto;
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

@media (max-width: 900px) {
  .topics-layout {
    grid-template-columns: 1fr;
  }

  .topic-side {
    position: static;
  }

  .topic-items {
    max-height: 240px;
  }

  .overview-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .detail-title-row {
    flex-direction: column;
  }

  .detail-actions {
    justify-content: flex-start;
  }
}

@media (max-width: 620px) {
  .form-grid,
  .config-row,
  .quick-row {
    grid-template-columns: 1fr;
  }

  .overview-grid {
    grid-template-columns: 1fr;
  }

  .card-head {
    flex-direction: column;
  }

  .config-search {
    width: 100%;
  }
}

.topic-tabs {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
  padding: 4px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--bg-card);
}

.topic-tab {
  padding: 6px 14px;
  border: 1px solid transparent;
  border-radius: var(--radius-md);
  color: var(--text-2);
  background: transparent;
  font-size: 12px;
  font-weight: 550;
  cursor: pointer;
}

.topic-tab:hover {
  color: var(--text-1);
  background: var(--bg-hover);
}

.topic-tab.active {
  border-color: color-mix(in srgb, var(--accent) 35%, var(--border));
  color: var(--accent);
  background: var(--accent-tint);
}

.topic-tab:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 1px;
}

</style>
