<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import { useDialog } from '../useDialog'
import AppSelect, { type AppSelectOption } from '../components/AppSelect.vue'
import {
  activeConnection,
  activeConnectionId,
  connectionErrorMessage,
} from '../connections'
import {
  getMessageConsumers,
  searchTopicMessages,
  topicMessageKey,
  topicMessageRefLabel,
  type MessageConsumerGroup,
  type MessageConsumersResult,
  type TopicMessageSearchResult,
  type TopicMessageView,
} from '../topicInsights'
import {
  buildMessageCopyPayload,
  formatMessageField,
  isJsonText,
  messageConsumerStatusExplanation,
  messageConsumerStatusLabel,
  messageConsumerStatusTone,
  messageResultStats,
  paginate,
} from '../topicInsightsView'
import { compareMessages, type DiffLineType, type MessageComparison } from '../messageDiff'
import {
  REPLAY_SOURCE_LABEL,
  REPLAY_WARNING,
  activateReplayDraft,
  buildReplayDraft,
  loadReplayRecords,
  replayPreviewData,
  replayRecordsForConnection,
  replaySourceFromMessage,
} from '../messageReplay'
import { applyProduceDraft } from '../workbenchDraft'
import { listTopics, type TopicSummary } from '../topics'

const emit = defineEmits<{
  (event: 'open-producer'): void
  (event: 'open-consumers', payload: { topic: string; partition: number; focusGroupId?: string | null }): void
  (event: 'open-group', groupId: string): void
}>()

const props = defineProps<{
  topic: string
  partitions: number[]
  initialPartition?: number | null
  initialOffsetMode?: 'latest' | 'earliest' | 'offset'
  initialStartOffset?: number | null
  focusKey?: number
}>()

const messageId = ref('')
const partitionFilter = ref<string>(
  props.initialPartition !== null && props.initialPartition !== undefined
    ? String(props.initialPartition)
    : '',
)
const offsetMode = ref<'latest' | 'earliest' | 'offset'>(props.initialOffsetMode ?? 'latest')
const startOffset = ref<string>(
  props.initialStartOffset !== null && props.initialStartOffset !== undefined
    ? String(props.initialStartOffset)
    : '',
)
const maxRecords = ref<number>(100)
const formError = ref('')

const loading = ref(false)
const error = ref('')
const result = ref<TopicMessageSearchResult | null>(null)

const selected = ref<TopicMessageView | null>(null)
const consumers = ref<MessageConsumersResult | null>(null)
const consumersLoading = ref(false)
const consumersError = ref('')

const MESSAGE_PAGE_SIZE = 50
const CONSUMER_PAGE_SIZE = 20
const messagePage = ref(1)
const consumerPage = ref(1)
const prettyFormat = ref(true)
const messageDrawerOpen = ref(false)
const messageDrawerEl = ref<HTMLElement | null>(null)
const consumersSectionEl = ref<HTMLElement | null>(null)
const messageNotice = ref('')
let messageNoticeTimer: number | undefined

// 消息对比：最多选择两条
const compareSelection = ref<string[]>([])
const compareOpen = ref(false)
const onlyChangedDiff = ref(false)
const comparison = computed<MessageComparison | null>(() => {
  if (compareSelection.value.length !== 2) return null
  const left = messages.value.find((item) => topicMessageKey(item) === compareSelection.value[0])
  const right = messages.value.find((item) => topicMessageKey(item) === compareSelection.value[1])
  if (!left || !right) return null
  return compareMessages(left, right)
})

// 消息回放
const replayOpen = ref(false)
const replayTargetTopic = ref('')
const replayUseOriginalPartition = ref(false)
const replayTopics = ref<TopicSummary[]>([])
const replayTopicsLoading = ref(false)
const replayTopicsError = ref('')

const partitionOptions = computed<AppSelectOption[]>(() => [
  { label: '全部 Partition', value: '' },
  ...props.partitions.map((partition) => ({
    label: `Partition ${partition}`,
    value: String(partition),
  })),
])

const replayTargetTopicOptions = computed<AppSelectOption[]>(() => [
  {
    label: replayTopicsLoading.value ? '正在读取 Topic…' : '请选择目标 Topic',
    value: '',
  },
  ...replayTopics.value.map((topic) => ({
    label: `${topic.name}（${topic.partitions} 分区）`,
    value: topic.name,
  })),
])
const replayError = ref('')
const replayNotice = ref('')
const replaySourceLabel = REPLAY_SOURCE_LABEL
const replayWarning = REPLAY_WARNING
const replayHistory = computed(() =>
  replayRecordsForConnection(activeConnectionId.value ?? '')
    .filter((record) => record.source_topic === props.topic)
    .slice(0, 10),
)
const replayPreview = computed(() => {
  if (!selected.value || !activeConnectionId.value) return ''
  const draft = buildReplayDraft(replaySourceFromMessage(selected.value, activeConnectionId.value), 0)
  draft.targetTopic = replayTargetTopic.value
  draft.useOriginalPartition = replayUseOriginalPartition.value
  return JSON.stringify(replayPreviewData(draft), null, 2)
})

let searchSeq = 0
let consumerSeq = 0
let disposed = false

const isConnected = computed(() => activeConnection.value?.runtime?.state === 'connected')
const messages = computed(() => result.value?.messages ?? [])
const pagedMessages = computed(() => paginate(messages.value, messagePage.value, MESSAGE_PAGE_SIZE))
const pagedConsumers = computed(() =>
  paginate(consumers.value?.groups ?? [], consumerPage.value, CONSUMER_PAGE_SIZE),
)
const resultStats = computed(() => (result.value ? messageResultStats(result.value) : null))
const selectedValueIsJson = computed(() => isJsonText(selected.value?.value))
const selectedKeyIsJson = computed(() => isJsonText(selected.value?.key))
const offsetModeHint = computed(() => {
  if (offsetMode.value === 'latest') return '读取每个 Partition 最后 N 条（总数受上限约束）。'
  if (offsetMode.value === 'earliest') return '从最早可用 Offset 开始，最多读取 N 条。'
  return '按指定的 Partition 精确读取单个 Offset 的消息。'
})

function formatTime(value?: number | null): string {
  if (!value) return '—'
  return new Date(value).toLocaleString()
}

function formatNumber(value?: number | null): string {
  if (value === null || value === undefined || !Number.isFinite(value)) return '—'
  return value.toLocaleString()
}

function formatBytes(value?: number | null): string {
  if (value === null || value === undefined) return '—'
  if (value < 1024) return `${value} B`
  if (value < 1024 * 1024) return `${(value / 1024).toFixed(1)} KiB`
  return `${(value / 1024 / 1024).toFixed(2)} MiB`
}

function displayValue(value?: string | null): string {
  if (value === null || value === undefined || value === '') return '—（空）'
  return value
}

function shortPreview(value?: string | null): string {
  if (value === null || value === undefined || value === '') return '—'
  const singleLine = value.replace(/\s+/g, ' ').trim()
  return singleLine.length > 120 ? `${singleLine.slice(0, 120)}…` : singleLine
}

function messageKey(message: TopicMessageView): string {
  return `${message.partition}:${message.offset}`
}

function setMessageNotice(text: string): void {
  messageNotice.value = text
  if (messageNoticeTimer) window.clearTimeout(messageNoticeTimer)
  messageNoticeTimer = window.setTimeout(() => {
    messageNotice.value = ''
  }, 4000)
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
  if (!text) {
    setMessageNotice(`没有可复制的 ${label}`)
    return
  }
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
  setMessageNotice(ok ? `已复制 ${label}` : `复制 ${label} 失败：请手动选择文本复制`)
}

function copyMessagePayload(message: TopicMessageView): void {
  void copyText(buildMessageCopyPayload(message), `${topicMessageRefLabel(message)} 消息 JSON`)
}

function copyField(value: string | null | undefined, label: string): void {
  void copyText(value ?? '', label)
}

function closeMessageDrawer(): void {
  messageDrawerOpen.value = false
}

useDialog(messageDrawerOpen, closeMessageDrawer, messageDrawerEl)

function openConsumersForPartition(partition: number, focusGroupId?: string | null): void {
  emit('open-consumers', {
    topic: props.topic,
    partition,
    focusGroupId: focusGroupId ?? null,
  })
}

function openGroupDetail(groupId: string): void {
  emit('open-group', groupId)
}

function locateMessageOffset(message: TopicMessageView): void {
  partitionFilter.value = String(message.partition)
  offsetMode.value = 'offset'
  startOffset.value = String(message.offset)
  messageId.value = ''
  formError.value = ''
  messageDrawerOpen.value = false
  void runSearch()
}

async function openConsumersForMessage(message: TopicMessageView): Promise<void> {
  await selectMessage(message)
  await nextTick()
  consumersSectionEl.value?.scrollIntoView({ behavior: 'smooth', block: 'start' })
}

function statusLabel(status: string): string {
  return messageConsumerStatusLabel(status)
}

function statusTone(status: string): string {
  return messageConsumerStatusTone(status)
}

function statusDescription(group: MessageConsumerGroup): string {
  return messageConsumerStatusExplanation(group, consumers.value?.offset)
}

function membersLabel(group: MessageConsumerGroup): string {
  if (!group.members.length) return '—'
  return group.members
    .map((member) => `${member.client_id || member.member_id}${member.client_host ? ` @ ${member.client_host}` : ''}`)
    .join('、')
}

function validate(): string {
  if (offsetMode.value === 'offset') {
    if (partitionFilter.value === '') return '精确 Offset 查询必须选择 Partition'
    if (!/^\d+$/.test(startOffset.value.trim())) return '起始 Offset 必须是非负整数'
  }
  const max = Number(maxRecords.value)
  if (!Number.isInteger(max) || max < 1 || max > 500) return '最大条数必须是 1–500 的整数'
  return ''
}

async function runSearch(): Promise<void> {
  const connectionId = activeConnectionId.value
  if (!isConnected.value || !connectionId) return
  formError.value = validate()
  if (formError.value) return
  const current = ++searchSeq
  const currentConsumer = ++consumerSeq
  loading.value = true
  error.value = ''
  selected.value = null
  consumers.value = null
  consumersError.value = ''
  consumersLoading.value = false
  messageDrawerOpen.value = false
  messagePage.value = 1
  consumerPage.value = 1
  consumerSeq = currentConsumer
  try {
    const data = await searchTopicMessages(connectionId, props.topic, {
      partition: partitionFilter.value === '' ? null : Number(partitionFilter.value),
      messageId: messageId.value,
      offsetMode: offsetMode.value,
      startOffset: offsetMode.value === 'offset' ? Number(startOffset.value) : null,
      maxRecords: Number(maxRecords.value),
    })
    if (disposed || current !== searchSeq) return
    result.value = data
    messagePage.value = 1
  } catch (err) {
    if (disposed || current !== searchSeq) return
    result.value = null
    error.value = connectionErrorMessage(err)
  } finally {
    if (!disposed && current === searchSeq) loading.value = false
  }
}

async function selectMessage(message: TopicMessageView): Promise<void> {
  const connectionId = activeConnectionId.value
  if (!isConnected.value || !connectionId) return
  const current = ++consumerSeq
  selected.value = message
  messageDrawerOpen.value = true
  messageNotice.value = ''
  consumerPage.value = 1
  consumers.value = null
  consumersError.value = ''
  consumersLoading.value = true
  try {
    const data = await getMessageConsumers(
      connectionId,
      props.topic,
      message.partition,
      message.offset,
    )
    if (disposed || current !== consumerSeq) return
    consumers.value = data
  } catch (err) {
    if (disposed || current !== consumerSeq) return
    consumersError.value = connectionErrorMessage(err)
  } finally {
    if (!disposed && current === consumerSeq) consumersLoading.value = false
  }
}

function isCompareSelected(message: TopicMessageView): boolean {
  return compareSelection.value.includes(topicMessageKey(message))
}

function toggleCompare(message: TopicMessageView): void {
  const key = topicMessageKey(message)
  const index = compareSelection.value.indexOf(key)
  if (index >= 0) {
    compareSelection.value = compareSelection.value.filter((item) => item !== key)
    return
  }
  if (compareSelection.value.length < 2) {
    compareSelection.value = [...compareSelection.value, key]
  } else {
    // 已满两条时替换最早选中的那条
    compareSelection.value = [compareSelection.value[1], key]
  }
}

function diffLineLabel(type: DiffLineType): string {
  if (type === 'added') return '+'
  if (type === 'removed') return '-'
  if (type === 'changed') return '~'
  return ' '
}

function visibleDiffLines(field: MessageComparison['fields'][number]): MessageComparison['fields'][number]['lines'] {
  if (onlyChangedDiff.value) return field.lines.filter((line) => line.type !== 'same')
  return field.lines
}

async function loadReplayTopics(): Promise<void> {
  const connectionId = activeConnectionId.value
  if (!connectionId) return
  replayTopicsLoading.value = true
  replayTopicsError.value = ''
  try {
    replayTopics.value = (await listTopics(connectionId)).filter(
      (topic) => !topic.internal,
    )
  } catch (err) {
    replayTopicsError.value = connectionErrorMessage(err)
  } finally {
    replayTopicsLoading.value = false
  }
}

function openReplayConfig(message: TopicMessageView): void {
  selected.value = message
  messageDrawerOpen.value = false
  replayOpen.value = true
  // 绝不默认将消息发送回原 Topic
  replayTargetTopic.value = ''
  replayUseOriginalPartition.value = false
  replayError.value = ''
  replayNotice.value = ''
  compareOpen.value = false
  void loadReplayTopics()
  void loadReplayRecords()
}

function copyToProducerEditor(message: TopicMessageView): void {
  const source = replaySourceFromMessage(message, activeConnectionId.value ?? '')
  applyProduceDraft({
    topic: '',
    format: buildReplayDraft(source, 0).format,
    key: source.key ?? '',
    value: source.value ?? '',
    headers: (source.headers ?? []).map((header) => ({
      key: header.key,
      value: header.value ?? '',
    })),
    partition: '',
    timeout_ms: 10_000,
  })
  emit('open-producer')
}

function sendReplayDraft(): void {
  if (!selected.value || !activeConnectionId.value) return
  const target = replayTargetTopic.value.trim()
  if (!target) {
    replayError.value = '请选择目标 Topic；消息回放不会默认发送回原 Topic。'
    return
  }
  const topicInfo = replayTopics.value.find((item) => item.name === target)
  if (replayUseOriginalPartition.value && topicInfo && selected.value.partition >= topicInfo.partitions) {
    replayError.value = `目标 Topic 只有 ${topicInfo.partitions} 个 Partition，无法指定原始 Partition ${selected.value.partition}。`
    return
  }
  replayError.value = ''
  activateReplayDraft(replaySourceFromMessage(selected.value, activeConnectionId.value), {
    targetTopic: target,
    useOriginalPartition: replayUseOriginalPartition.value,
  })
  replayNotice.value = '已载入 Producer 的回放确认面板，发送前请再次核对完整预览与风险提示。'
  emit('open-producer')
}

function replayResultLabel(record: { success: boolean; error?: string }): string {
  return record.success ? '成功' : (record.error ?? '失败')
}

function resetState(): void {
  compareSelection.value = []
  compareOpen.value = false
  replayOpen.value = false
  replayTargetTopic.value = ''
  replayUseOriginalPartition.value = false
  replayError.value = ''
  replayNotice.value = ''
  searchSeq += 1
  consumerSeq += 1
  result.value = null
  error.value = ''
  formError.value = ''
  selected.value = null
  consumers.value = null
  consumersError.value = ''
  loading.value = false
  consumersLoading.value = false
  partitionFilter.value = ''
  offsetMode.value = 'latest'
  startOffset.value = ''
  messageId.value = ''
  maxRecords.value = 100
  messagePage.value = 1
  consumerPage.value = 1
  prettyFormat.value = true
  messageDrawerOpen.value = false
  messageNotice.value = ''
  if (messageNoticeTimer) window.clearTimeout(messageNoticeTimer)
}

watch(
  () => props.topic,
  () => {
    resetState()
  },
)

watch(
  () => offsetMode.value,
  (mode) => {
    formError.value = ''
    if (mode === 'offset' && partitionFilter.value === '') {
      const first = props.partitions[0]
      if (first !== undefined) partitionFilter.value = String(first)
    }
  },
)

watch(
  () => props.focusKey,
  () => {
    if (props.focusKey === undefined) return
    partitionFilter.value =
      props.initialPartition !== null && props.initialPartition !== undefined
        ? String(props.initialPartition)
        : ''
    offsetMode.value = props.initialOffsetMode ?? 'latest'
    startOffset.value =
      props.initialStartOffset !== null && props.initialStartOffset !== undefined
        ? String(props.initialStartOffset)
        : ''
    formError.value = ''
    void runSearch()
  },
  { immediate: true },
)

onMounted(() => {
  disposed = false
  if (isConnected.value && !result.value && props.focusKey === undefined) void runSearch()
})

onUnmounted(() => {
  disposed = true
  searchSeq += 1
  consumerSeq += 1
  if (messageNoticeTimer) window.clearTimeout(messageNoticeTimer)
})
</script>

<template>
  <div class="messages-panel">
    <article class="card search-card">
      <div class="card-head">
        <div>
          <h4>消息查询</h4>
          <p class="muted">
            Kafka 没有内置全局 messageId：可用 Partition + Offset 精确定位；按业务 messageId 搜索时会在
            Key、Header 与 Value 中做不区分大小写的子串匹配，扫描范围受「最大条数」与 8 秒超时限制。
            建议生产方把业务唯一 ID 写入消息 Key 或 Header。
          </p>
        </div>
      </div>

      <p class="semantic-note">
        只读查询：消息查询使用独立临时只读 Consumer，不加入业务 Consumer Group、不提交 Offset；
        结果中的消费组来自集群 Committed Offset 推断，不代表业务处理成功。
      </p>

      <p v-if="initialPartition !== null && initialPartition !== undefined" class="focus-note">
        来自 Consumer Group 排障：已聚焦 Partition {{ initialPartition }}
        <template v-if="offsetMode === 'offset' && initialStartOffset !== null && initialStartOffset !== undefined">
          · Committed Offset {{ initialStartOffset }}
        </template>
        。可切换定位方式或修改分区继续排查。
      </p>

      <div class="mode-switch" role="group" aria-label="消息定位方式">
        <button
          class="mode-btn"
          :class="{ active: offsetMode === 'latest' }"
          type="button"
          :aria-pressed="offsetMode === 'latest'"
          @click="offsetMode = 'latest'"
        >
          最新 N 条
        </button>
        <button
          class="mode-btn"
          :class="{ active: offsetMode === 'earliest' }"
          type="button"
          :aria-pressed="offsetMode === 'earliest'"
          @click="offsetMode = 'earliest'"
        >
          最早 N 条
        </button>
        <button
          class="mode-btn"
          :class="{ active: offsetMode === 'offset' }"
          type="button"
          :aria-pressed="offsetMode === 'offset'"
          @click="offsetMode = 'offset'"
        >
          精确 Partition + Offset
        </button>
      </div>

      <div class="search-grid">
        <label v-if="offsetMode !== 'offset'" class="field wide">
          <span>messageId / 关键字（可选）</span>
          <input
            v-model="messageId"
            class="input"
            type="search"
            autocomplete="off"
            placeholder="例如 order-20261218-001；留空读取全部消息"
            @keyup.enter="runSearch"
          />
        </label>
        <label class="field">
          <span>Partition</span>
          <AppSelect
            v-model="partitionFilter"
            :options="partitionOptions"
            aria-label="选择 Partition"
          />
        </label>
        <label v-if="offsetMode === 'offset'" class="field">
          <span>Offset（精确单条）</span>
          <input
            v-model="startOffset"
            class="input"
            type="number"
            min="0"
            step="1"
            placeholder="例如 42"
            @keyup.enter="runSearch"
          />
        </label>
        <label v-else class="field">
          <span>最大条数（1–500）</span>
          <input v-model.number="maxRecords" class="input" type="number" min="1" max="500" step="1" />
        </label>
      </div>

      <div class="search-foot">
        <p class="muted">{{ offsetModeHint }}</p>
        <div class="head-actions">
          <button
            class="btn small ghost"
            type="button"
            :disabled="loading"
            @click="messageId = ''; startOffset = ''; offsetMode = 'latest'; maxRecords = 100"
          >
            重置条件
          </button>
          <button class="btn primary" type="button" :disabled="loading || !isConnected" @click="runSearch">
            {{ loading ? '查询中…' : '查询消息' }}
          </button>
        </div>
      </div>
      <p v-if="formError" class="error-inline" role="alert">{{ formError }}</p>
      <p v-if="error" class="error-inline" role="alert">
        {{ error }}
        <button class="btn small" type="button" :disabled="loading" @click="runSearch">重试</button>
      </p>
    </article>

    <article v-if="result" class="card result-card">
      <div class="card-head">
        <div>
          <h4>查询结果</h4>
          <p class="muted">
            {{ result.offset_mode === 'offset' ? '精确 Offset 查询' : result.offset_mode === 'latest' ? '最新消息' : '最早消息' }}
            <span v-if="result.partitions.length"> · Partition {{ result.partitions.join(', ') }}</span>
            <span v-if="result.truncated" class="tag warn">已达到条数 / 时间上限，结果可能被截断</span>
          </p>
        </div>
        <div class="head-actions">
          <button
            class="btn small"
            type="button"
            :disabled="compareSelection.length !== 2"
            @click="compareOpen = true"
          >
            对比所选消息（{{ compareSelection.length }}/2）
          </button>
        </div>
      </div>

      <div class="quick-locate">
        <span class="quick-label">Partition / Offset 快速定位</span>
        <AppSelect
          v-model="partitionFilter"
          compact
          :options="partitionOptions"
          aria-label="快速定位 Partition"
        />
        <input
          v-model="startOffset"
          class="input quick-offset"
          type="number"
          min="0"
          step="1"
          placeholder="Offset，例如 42"
          aria-label="快速定位 Offset"
          @keyup.enter="offsetMode = 'offset'; runSearch()"
        />
        <button
          class="btn small"
          type="button"
          :disabled="partitionFilter === '' || !/^\d+$/.test(startOffset.trim()) || loading"
          @click="offsetMode = 'offset'; runSearch()"
        >
          定位该 Offset
        </button>
      </div>

      <dl v-if="resultStats" class="result-stats">
        <div>
          <dt>扫描条数</dt>
          <dd>{{ formatNumber(resultStats.scanned) }}</dd>
        </div>
        <div>
          <dt>命中条数</dt>
          <dd>{{ formatNumber(resultStats.matched) }}</dd>
        </div>
        <div>
          <dt>返回条数</dt>
          <dd>{{ formatNumber(resultStats.returned) }}</dd>
        </div>
        <div>
          <dt>涉及 Partition</dt>
          <dd>{{ resultStats.partitionCount }}</dd>
        </div>
        <div>
          <dt>查询时间</dt>
          <dd>{{ formatTime(resultStats.queriedAtMs) }}</dd>
        </div>
        <div>
          <dt>结果状态</dt>
          <dd>
            <span class="tag" :class="resultStats.truncated ? 'warn' : 'ok'">
              {{ resultStats.truncated ? '已截断' : '完整返回' }}
            </span>
          </dd>
        </div>
      </dl>

      <div v-if="!messages.length" class="empty-line">
        {{ messageId.trim() ? `未在扫描范围内找到匹配「${messageId.trim()}」的消息。` : '该查询范围内没有消息。' }}
        <span v-if="result.truncated" class="muted"> 可增大最大条数、切换定位方式，或指定 Partition / Offset 缩小范围。</span>
      </div>
      <div v-else class="table-wrap result-table-wrap">
        <table class="data-table">
          <thead>
            <tr>
              <th>对比</th>
              <th>时间</th>
              <th>Partition</th>
              <th>Offset</th>
              <th>Key</th>
              <th>Value</th>
              <th>Headers</th>
              <th>操作</th>
            </tr>
          </thead>
          <tbody>
            <tr
              v-for="message in pagedMessages.items"
              :key="messageKey(message)"
              class="message-row"
              :class="{ active: selected && selected.partition === message.partition && selected.offset === message.offset }"
              tabindex="0"
              @click="selectMessage(message)"
              @keyup.enter="selectMessage(message)"
            >
              <td class="nowrap" @click.stop>
                <input
                  type="checkbox"
                  :checked="isCompareSelected(message)"
                  aria-label="选择消息用于对比"
                  @change="toggleCompare(message)"
                />
              </td>
              <td class="nowrap">{{ formatTime(message.timestamp_ms) }}</td>
              <td>{{ message.partition }}</td>
              <td class="mono">{{ message.offset }}</td>
              <td class="preview-cell" :title="message.key ?? ''">{{ shortPreview(message.key) }}</td>
              <td class="preview-cell" :title="message.value ?? ''">{{ shortPreview(message.value) }}</td>
              <td class="nowrap">{{ message.headers?.length ?? message.header_count ?? 0 }} 个</td>
              <td class="row-actions" @click.stop>
                <button class="btn small ghost" type="button" @click="selectMessage(message)">
                  详情
                </button>
                <button class="btn small ghost" type="button" @click="openConsumersForMessage(message)">
                  消费组
                </button>
                <button class="btn small ghost" type="button" @click="copyMessagePayload(message)">
                  复制
                </button>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
      <div v-if="pagedMessages.pageCount > 1" class="pagination-row">
        <button
          class="btn small"
          type="button"
          :disabled="pagedMessages.page <= 1"
          @click="messagePage = pagedMessages.page - 1"
        >
          上一页
        </button>
        <span class="muted">
          第 {{ pagedMessages.page }} / {{ pagedMessages.pageCount }} 页 · 共 {{ pagedMessages.total }} 条 · 每页 {{ MESSAGE_PAGE_SIZE }} 条
        </span>
        <button
          class="btn small"
          type="button"
          :disabled="pagedMessages.page >= pagedMessages.pageCount"
          @click="messagePage = pagedMessages.page + 1"
        >
          下一页
        </button>
      </div>
      <p v-if="result.truncated" class="muted">
        当前仅渲染并统计本次查询上限内的结果；可增大最大条数、缩小 Partition 范围或使用 Partition + Offset 精确定位。
      </p>
    </article>

    <article v-if="compareOpen && comparison" class="card compare-card">
      <div class="card-head">
        <div>
          <h4>消息对比</h4>
          <p class="muted">
            A：{{ comparison.leftRef }} · B：{{ comparison.rightRef }} ·
            {{ comparison.equal ? '全部字段相同' : `差异字段：${comparison.changedFields.join('、')}` }}
            · Value 使用{{ comparison.valueMode === 'json' ? 'JSON 结构化 Diff' : '文本行 Diff' }}
          </p>
        </div>
        <div class="head-actions">
          <label class="diff-filter">
            <input v-model="onlyChangedDiff" type="checkbox" /> 仅看差异
          </label>
          <button class="btn small" type="button" @click="compareOpen = false">收起</button>
        </div>
      </div>
      <div v-for="field in comparison.fields" :key="field.field" class="diff-field">
        <div class="diff-field-head">
          <h5>{{ field.label }}</h5>
          <span class="tag" :class="field.changed ? 'warn' : ''">
            {{ field.changed ? '有差异' : '相同' }}
          </span>
          <span v-if="field.mode === 'json' || field.mode === 'headers'" class="muted">
            {{ field.mode === 'json' ? '结构化 Diff' : 'Headers 结构化 Diff' }}
          </span>
          <span v-else-if="field.mode === 'text'" class="muted">文本 Diff</span>
        </div>
        <div v-if="field.mode === 'scalar'" class="scalar-compare">
          <span>A：<code>{{ field.left }}</code></span>
          <span>B：<code>{{ field.right }}</code></span>
        </div>
        <div v-else class="table-wrap diff-table-wrap">
          <table class="data-table diff-table">
            <thead>
              <tr>
                <th>标记</th>
                <th>路径 / 行</th>
                <th>A（{{ comparison.leftRef }}）</th>
                <th>B（{{ comparison.rightRef }}）</th>
              </tr>
            </thead>
            <tbody>
              <tr
                v-for="(line, index) in visibleDiffLines(field)"
                :key="index"
                :class="`diff-${line.type}`"
              >
                <td class="diff-sign">{{ diffLineLabel(line.type) }}</td>
                <td class="mono">{{ line.path ?? '—' }}</td>
                <td class="mono diff-cell">{{ line.left ?? '' }}</td>
                <td class="mono diff-cell">{{ line.right ?? '' }}</td>
              </tr>
            </tbody>
          </table>
        </div>
        <p v-if="field.truncated" class="muted">差异行数超过上限，已截断显示。</p>
      </div>
    </article>

    <Teleport to="body">
      <div
        v-if="messageDrawerOpen && selected"
        class="message-drawer-backdrop"
        @click.self="closeMessageDrawer"
      >
        <aside
          ref="messageDrawerEl"
          class="message-drawer"
          role="dialog"
          aria-modal="true"
          aria-labelledby="message-drawer-title"
        >
          <header class="message-drawer-head">
            <div>
              <h3 id="message-drawer-title">
                消息详情 · Partition {{ selected.partition }} · Offset {{ selected.offset }}
              </h3>
              <p class="muted">
                Topic {{ selected.topic || props.topic }} · 时间 {{ formatTime(selected.timestamp_ms) }}
                · Key {{ formatBytes(selected.key_bytes) }} · Value {{ formatBytes(selected.value_bytes) }}
              </p>
            </div>
            <button class="btn small" type="button" @click="closeMessageDrawer">关闭</button>
          </header>
          <div class="message-drawer-body">
            <p v-if="messageNotice" class="banner ok" role="status">{{ messageNotice }}</p>
            <div class="drawer-actions">
              <button class="btn small" type="button" @click="copyMessagePayload(selected)">
                复制消息 JSON
              </button>
              <button
                class="btn small"
                type="button"
                :class="{ primary: isCompareSelected(selected) }"
                @click="toggleCompare(selected)"
              >
                {{ isCompareSelected(selected) ? '已选入对比' : '加入对比' }}
              </button>
              <button
                class="btn small"
                type="button"
                :class="{ active: prettyFormat }"
                @click="prettyFormat = !prettyFormat"
              >
                {{ prettyFormat ? '格式化 JSON：开' : '格式化 JSON：关' }}
              </button>
              <button class="btn small" type="button" @click="locateMessageOffset(selected)">
                按此 P/O 重新查询
              </button>
              <button class="btn small" type="button" @click="copyToProducerEditor(selected)">
                复制到 Producer 编辑器
              </button>
              <button class="btn small primary" type="button" @click="openReplayConfig(selected)">
                消息回放
              </button>
              <button class="btn small" type="button" @click="selectMessage(selected)">
                刷新消费状态
              </button>
            </div>

            <div class="payload-grid">
              <section>
                <div class="section-head">
                  <h5>
                    Key
                    <span v-if="selectedKeyIsJson" class="tag ok">JSON</span>
                  </h5>
                  <button class="btn small ghost" type="button" @click="copyField(selected.key, 'Key')">
                    复制 Key
                  </button>
                </div>
                <pre class="payload">{{ formatMessageField(selected.key, prettyFormat) }}</pre>
              </section>
              <section>
                <div class="section-head">
                  <h5>
                    Value
                    <span v-if="selectedValueIsJson" class="tag ok">JSON</span>
                  </h5>
                  <button class="btn small ghost" type="button" @click="copyField(selected.value, 'Value')">
                    复制 Value
                  </button>
                </div>
                <pre class="payload value">{{ formatMessageField(selected.value, prettyFormat) }}</pre>
              </section>
            </div>

            <section class="headers-section">
              <div class="section-head">
                <h5>Headers（{{ selected.headers?.length ?? 0 }}）</h5>
                <button
                  v-if="selected.headers?.length"
                  class="btn small ghost"
                  type="button"
                  @click="copyField(JSON.stringify(selected.headers, null, 2), 'Headers JSON')"
                >
                  复制 Headers JSON
                </button>
              </div>
              <p v-if="!selected.headers?.length" class="muted">该消息没有 Header。</p>
              <div v-else class="table-wrap">
                <table class="data-table">
                  <thead>
                    <tr>
                      <th>Header Key</th>
                      <th>Header Value</th>
                    </tr>
                  </thead>
                  <tbody>
                    <tr v-for="(header, index) in selected.headers" :key="`${header.key}-${index}`">
                      <td class="mono">{{ header.key }}</td>
                      <td class="header-value">{{ displayValue(header.value) }}</td>
                    </tr>
                  </tbody>
                </table>
              </div>
            </section>

            <section ref="consumersSectionEl" class="consumers-section">
              <div class="card-head">
                <div>
                  <h5>哪些 Consumer Group 消费了这条消息</h5>
                  <p class="muted">
                    以 Topic Consumer Groups 的 committed offset 对比该消息 Offset 推断。
                    Committed Offset 只能用于推断消费进度，不代表某条消息已经成功执行业务逻辑。
                  </p>
                </div>
                <div class="head-actions">
                  <button
                    class="btn small"
                    type="button"
                    @click="openConsumersForPartition(selected.partition)"
                  >
                    查看 Partition 消费进度
                  </button>
                </div>
              </div>
              <p class="semantic-note">
                只读语义：消息查询使用独立临时只读 Consumer，不加入业务 Consumer Group、不提交 Offset；
                下表「已提交覆盖 / 领先」仅表示 Group 的 Committed Offset 与消息 Offset 的相对位置，不等于业务处理成功。
              </p>

              <p v-if="consumersLoading" class="muted">正在查询 Consumer Groups…</p>
              <p v-else-if="consumersError" class="error-inline" role="alert">
                {{ consumersError }}
                <button class="btn small" type="button" @click="selectMessage(selected)">重试</button>
              </p>
              <div v-else-if="consumers">
                <p v-if="!consumers.groups.length" class="muted">
                  当前没有 Consumer Group 在此 Topic 上有成员分配或已提交 Offset；因此无法从 Cluster 元数据判断消费情况。
                </p>
                <div v-else class="table-wrap">
                  <table class="data-table">
                    <thead>
                      <tr>
                        <th>Consumer Group</th>
                        <th>状态推断</th>
                        <th>Committed Offset</th>
                        <th>Log End Offset</th>
                        <th>Lag</th>
                        <th>当前分配成员</th>
                        <th>说明</th>
                        <th>操作</th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr v-for="group in pagedConsumers.items" :key="group.group_id">
                        <td class="group-id-cell">
                          <strong>{{ group.group_id }}</strong>
                          <span class="muted">{{ group.state }} · {{ group.group_type }}</span>
                        </td>
                        <td>
                          <span class="tag" :class="statusTone(group.status)">{{ statusLabel(group.status) }}</span>
                          <span v-if="group.assigned" class="tag">本分区已分配</span>
                        </td>
                        <td class="mono">{{ formatNumber(group.committed_offset) }}</td>
                        <td class="mono">{{ formatNumber(group.log_end_offset) }}</td>
                        <td class="mono" :class="{ 'lag-positive': (group.lag ?? 0) > 0 }">
                          {{ formatNumber(group.lag) }}
                        </td>
                        <td class="members-cell">{{ membersLabel(group) }}</td>
                        <td class="explain-cell">{{ statusDescription(group) }}</td>
                        <td class="row-actions">
                          <button
                            class="btn small ghost"
                            type="button"
                            @click="openConsumersForPartition(selected.partition, group.group_id)"
                          >
                            Partition 进度
                          </button>
                          <button
                            class="btn small ghost"
                            type="button"
                            @click="openGroupDetail(group.group_id)"
                          >
                            跳转 Group 详情
                          </button>
                        </td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <div v-if="pagedConsumers.pageCount > 1" class="pagination-row">
                  <button
                    class="btn small"
                    type="button"
                    :disabled="pagedConsumers.page <= 1"
                    @click="consumerPage = pagedConsumers.page - 1"
                  >
                    上一页
                  </button>
                  <span class="muted">
                    第 {{ pagedConsumers.page }} / {{ pagedConsumers.pageCount }} 页 · 共 {{ pagedConsumers.total }} 个 Group
                  </span>
                  <button
                    class="btn small"
                    type="button"
                    :disabled="pagedConsumers.page >= pagedConsumers.pageCount"
                    @click="consumerPage = pagedConsumers.page + 1"
                  >
                    下一页
                  </button>
                </div>
                <p class="muted footnote">
                  「本分区已分配」表示当前成员正在消费该 Partition，不代表已经处理该条消息；
                  committed offset 可能由已下线成员提交，因此历史消费进度与当前活跃成员需分开看待。
                </p>
              </div>
            </section>
          </div>
        </aside>
      </div>
    </Teleport>

    <article v-if="replayOpen && selected" class="card replay-card">
      <div class="card-head">
        <div>
          <h4>消息回放 · 从 {{ topicMessageRefLabel(selected) }} 重新生产</h4>
          <p class="muted">
            原始消息来源：{{ replaySourceLabel }} · 保留原始 Key / Value / Headers；
            回放将创建一条新消息，不会修改或删除原消息。
          </p>
        </div>
        <button class="btn small" type="button" @click="replayOpen = false">收起</button>
      </div>
      <p class="replay-warning">{{ replayWarning }}</p>

      <div class="replay-grid">
        <label class="field wide">
          <span>目标 Topic（默认留空，不发送回原 Topic）</span>
          <AppSelect
            v-model="replayTargetTopic"
            :options="replayTargetTopicOptions"
            :disabled="replayTopicsLoading"
            aria-label="选择目标 Topic"
          />
          <small v-if="replayTopicsError" class="error-inline">{{ replayTopicsError }}</small>
        </label>
        <label class="field replay-check">
          <input v-model="replayUseOriginalPartition" type="checkbox" />
          <span>指定原始 Partition {{ selected.partition }}（不勾选则由 Kafka 自动分配）</span>
        </label>
      </div>

      <div class="replay-preview">
        <h5>发送前完整预览</h5>
        <pre class="payload">{{ replayPreview }}</pre>
      </div>
      <div class="replay-actions">
        <button
          class="btn primary"
          type="button"
          :disabled="!replayTargetTopic.trim()"
          @click="sendReplayDraft"
        >
          载入 Producer 并确认回放
        </button>
        <button class="btn" type="button" @click="copyToProducerEditor(selected)">
          仅复制到 Producer 编辑器
        </button>
      </div>
      <p v-if="replayError" class="error-inline" role="alert">{{ replayError }}</p>
      <p v-if="replayNotice" class="banner ok" role="status">{{ replayNotice }}</p>

      <section v-if="replayHistory.length" class="replay-history">
        <h5>当前 Topic 的最近回放记录</h5>
        <div class="table-wrap">
          <table class="data-table">
            <thead>
              <tr>
                <th>回放时间</th>
                <th>原始来源</th>
                <th>原始 P / O</th>
                <th>目标 Topic</th>
                <th>新 P / O</th>
                <th>结果</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="record in replayHistory" :key="record.id">
                <td class="nowrap">{{ formatTime(record.at) }}</td>
                <td>{{ record.source_origin }}{{ record.source_connection_name ? ` · ${record.source_connection_name}` : '' }}</td>
                <td class="mono">P{{ record.source_partition }} / O{{ record.source_offset }}</td>
                <td><code>{{ record.target_topic }}</code></td>
                <td class="mono">P{{ record.new_partition ?? '—' }} / O{{ record.new_offset ?? '—' }}</td>
                <td>
                  <span class="tag" :class="record.success ? 'ok' : 'error'">
                    {{ replayResultLabel(record) }}
                  </span>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </section>
    </article>
  </div>
</template>

<style scoped>
.messages-panel {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.muted {
  margin: 0;
  color: var(--text-3);
  font-size: 11.5px;
  line-height: 1.55;
}

h5 {
  margin: 0 0 6px;
  color: var(--text-1);
  font-size: 12px;
}

.focus-note {
  margin: 0 0 10px;
  padding: 7px 9px;
  border: 1px solid color-mix(in srgb, var(--accent) 30%, transparent);
  border-radius: var(--radius-md);
  color: var(--text-2);
  background: var(--accent-tint);
  font-size: 11.5px;
  line-height: 1.5;
}

.semantic-note {
  margin: 8px 0 10px;
  padding: 7px 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  color: var(--text-2);
  background: var(--bg-app);
  font-size: 11.5px;
  line-height: 1.55;
}

.mode-switch {
  display: inline-flex;
  flex-wrap: wrap;
  gap: 4px;
  margin-bottom: 10px;
  padding: 3px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.mode-btn {
  padding: 5px 10px;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  color: var(--text-2);
  background: transparent;
  font-size: 11.5px;
  cursor: pointer;
}

.mode-btn:hover {
  color: var(--text-1);
  background: var(--bg-hover);
}

.mode-btn.active {
  border-color: color-mix(in srgb, var(--accent) 40%, transparent);
  color: var(--accent);
  background: var(--accent-tint);
}

.search-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(160px, 1fr));
  gap: 8px;
  margin-bottom: 10px;
}

.quick-locate {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  margin-bottom: 10px;
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.quick-label {
  color: var(--text-2);
  font-size: 11.5px;
  font-weight: 550;
}

.compact-select {
  width: auto;
  min-width: 150px;
}

.quick-offset {
  width: 160px;
}

.result-stats {
  display: grid;
  grid-template-columns: repeat(6, minmax(0, 1fr));
  gap: 8px;
  margin: 0 0 10px;
}

.result-stats > div {
  min-width: 0;
  padding: 7px 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.result-stats dt {
  margin-bottom: 3px;
  color: var(--text-3);
  font-size: 10.5px;
}

.result-stats dd {
  margin: 0;
  color: var(--text-1);
  font-size: 12px;
  font-weight: 600;
  overflow-wrap: anywhere;
}

.row-actions {
  white-space: nowrap;
}

.row-actions .btn {
  margin-right: 2px;
}

.pagination-row {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 10px;
  margin-top: 10px;
}

.section-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin-bottom: 6px;
}

.section-head h5 {
  margin: 0;
}

.message-drawer-backdrop {
  position: fixed;
  inset: 0;
  z-index: 25;
  display: flex;
  justify-content: flex-end;
  background: rgba(6, 7, 12, 0.5);
}

.message-drawer {
  display: flex;
  flex-direction: column;
  width: min(760px, 100%);
  height: 100%;
  border-left: 1px solid var(--border-strong);
  background: var(--bg-panel);
  box-shadow: -18px 0 50px rgba(0, 0, 0, 0.35);
}

.message-drawer-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 10px;
  padding: 16px 18px 12px;
  border-bottom: 1px solid var(--border);
}

.message-drawer-head h3 {
  margin: 0;
  color: var(--text-1);
  font-size: 15px;
  font-weight: 650;
  overflow-wrap: anywhere;
}

.message-drawer-head p {
  margin: 3px 0 0;
}

.message-drawer-body {
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-height: 0;
  padding: 14px 18px 18px;
  overflow: auto;
}

.drawer-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.drawer-actions .btn.active {
  border-color: color-mix(in srgb, var(--accent) 40%, transparent);
  color: var(--accent);
  background: var(--accent-tint);
}

.field.wide {
  grid-column: span 2;
}

.search-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
}

.empty-line {
  padding: 10px 0;
  color: var(--text-2);
  font-size: 12px;
}

.result-table-wrap {
  max-height: 340px;
}

.data-table th {
  position: sticky;
  top: 0;
  z-index: 1;
}

.data-table td {
  vertical-align: top;
}

.message-row {
  cursor: pointer;
}

.message-row:hover,
.message-row.active {
  background: var(--bg-hover);
}

.message-row:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: -2px;
}

.preview-cell {
  max-width: 260px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-family: var(--font-mono);
}

.nowrap {
  white-space: nowrap;
}

.mono {
  font-family: var(--font-mono);
}

.payload-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 10px;
}

.payload {
  max-height: 260px;
  margin: 0;
  padding: 9px 10px;
  overflow: auto;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
  color: var(--text-1);
  font-family: var(--font-mono);
  font-size: 11.5px;
  line-height: 1.55;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.payload.value {
  min-height: 48px;
}

.headers-section,
.consumers-section {
  margin-top: 12px;
  padding-top: 12px;
  border-top: 1px solid var(--border);
}

.header-value,
.explain-cell {
  max-width: 360px;
  overflow-wrap: anywhere;
}

.group-id-cell,
.members-cell,
.explain-cell {
  min-width: 120px;
}

.group-id-cell strong {
  display: block;
  overflow-wrap: anywhere;
}

.group-id-cell .muted {
  display: block;
  margin-top: 2px;
  font-size: 10.5px;
}

.tag {
  margin: 0 4px 3px 0;
}

.lag-positive {
  color: var(--warning);
}

.footnote {
  margin-top: 8px;
}

.head-actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: flex-end;
  gap: 6px;
}

.diff-filter,
.replay-check {
  display: inline-flex;
  flex-direction: row;
  align-items: center;
  gap: 6px;
  color: var(--text-2);
  font-size: 11.5px;
}

.compare-card,
.replay-card {
  border-color: color-mix(in srgb, var(--accent) 30%, transparent);
}

.diff-field {
  margin-top: 12px;
  padding-top: 10px;
  border-top: 1px solid var(--border);
}

.diff-field-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  margin-bottom: 6px;
}

.diff-field-head h5 {
  margin: 0;
}

.diff-table-wrap {
  max-height: 260px;
}

.diff-table td {
  font-size: 11px;
  line-height: 1.5;
}

.diff-sign {
  width: 28px;
  font-family: var(--font-mono);
  font-weight: 700;
  text-align: center;
  white-space: nowrap;
}

.diff-cell {
  max-width: 340px;
  overflow-wrap: anywhere;
  white-space: pre-wrap;
}

.diff-added,
.diff-added .diff-sign {
  color: var(--success);
  background: color-mix(in srgb, var(--success) 8%, transparent);
}

.diff-removed,
.diff-removed .diff-sign {
  color: var(--danger-fg);
  background: color-mix(in srgb, var(--danger-fg) 8%, transparent);
}

.diff-changed,
.diff-changed .diff-sign {
  color: var(--warning);
  background: color-mix(in srgb, var(--warning) 10%, transparent);
}

.scalar-compare {
  display: flex;
  flex-wrap: wrap;
  gap: 16px;
  color: var(--text-1);
  font-size: 11.5px;
}

.banner.ok {
  margin: 8px 0 0;
  padding: 7px 9px;
  border: 1px solid color-mix(in srgb, var(--success) 35%, transparent);
  border-radius: var(--radius-md);
  color: var(--text-1);
  background: color-mix(in srgb, var(--success) 8%, transparent);
  font-size: 11.5px;
}

.replay-warning {
  margin: 0 0 10px;
  padding: 8px 10px;
  border: 1px solid color-mix(in srgb, var(--warning) 45%, transparent);
  border-radius: var(--radius-md);
  color: var(--text-1);
  background: color-mix(in srgb, var(--warning) 12%, transparent);
  font-size: 11.5px;
  line-height: 1.55;
}

.replay-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 8px;
  margin-bottom: 10px;
}

.replay-grid .wide {
  grid-column: span 2;
}

.replay-preview {
  margin-top: 8px;
}

.replay-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  margin-top: 10px;
}

.replay-history {
  margin-top: 12px;
  padding-top: 12px;
  border-top: 1px solid var(--border);
}

@media (max-width: 900px) {
  .search-grid,
  .payload-grid,
  .replay-grid,
  .result-stats {
    grid-template-columns: minmax(0, 1fr);
  }

  .field.wide,
  .replay-grid .wide {
    grid-column: auto;
  }

  .search-foot,
  .card-head,
  .head-actions {
    flex-direction: column;
    align-items: flex-start;
  }

  .message-drawer {
    width: 100%;
  }
}
</style>
