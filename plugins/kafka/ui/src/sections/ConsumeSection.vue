<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, reactive, ref, watch } from 'vue'
import EmptyPanel from '../components/EmptyPanel.vue'
import PluginIcon from '../components/PluginIcon.vue'
import SectionHeader from '../components/SectionHeader.vue'
import TopicPicker from '../components/TopicPicker.vue'
import {
  activeConnection,
  activeConnectionId,
  connectionConfigs,
  connectionErrorCode,
  connectionErrorMessage,
  formatTimestamp,
  loadConnections,
  selectActiveConnection,
} from '../connections'
import {
  consumeMessageSize,
  offsetModeLabel,
  pauseConsume,
  resumeConsume,
  startConsume,
  stopConsume,
  type ConsumeMessage,
  type ConsumeStartInput,
  type ConsumeStartResult,
  type OffsetMode,
} from '../consume'
import { subscribeHostEvent } from '../rpc'
import { consumeStatus } from '../consumeStatus'
import { upsertConsumeActivity } from '../activity'
import { listTopics, type TopicSummary } from '../topics'
import { splitLink, type ProducedSignal } from '../splitLink'

const props = defineProps<{
  workbench?: boolean
  initialTopic?: string
  splitPane?: boolean
  paneVisible?: boolean
}>()

const emit = defineEmits<{
  (event: 'topic-change', topic: string): void
  (event: 'toggle-split'): void
}>()

defineOptions({ name: 'ConsumeSection' })

interface BufferedEvent {
  event: string
  payload: Record<string, unknown>
}

type ConsumeUiState =
  | 'idle'
  | 'starting'
  | 'running'
  | 'paused'
  | 'stopping'
  | 'finished'
  | 'stopped'
  | 'error'

type FilterField = 'all' | 'key' | 'value' | 'headers' | 'offset'

const MEMORY_LIMIT = 2_000
const ROW_HEIGHT = 46
const OVERSCAN = 8

const OFFSET_MODES: { value: OffsetMode; label: string }[] = [
  { value: 'earliest', label: 'Earliest 最早' },
  { value: 'latest', label: 'Latest 最新' },
  { value: 'offset', label: '指定 Offset' },
  { value: 'timestamp', label: '时间定位' },
]

const FILTER_FIELDS: { value: FilterField; label: string }[] = [
  { value: 'all', label: '全部字段' },
  { value: 'key', label: 'Key' },
  { value: 'value', label: 'Value' },
  { value: 'headers', label: 'Headers' },
  { value: 'offset', label: 'Offset' },
]

const form = reactive({
  topic: '',
  partition: '',
  offsetMode: 'earliest' as OffsetMode,
  startOffset: '0',
  startTime: '',
  endTime: '',
  maxMessages: 1_000,
  maxDurationSec: 60,
})

const topicOptions = ref<TopicSummary[]>([])
const topicsLoading = ref(false)
const topicsError = ref('')

const consumeState = ref<ConsumeUiState>('idle')
const activeTaskId = ref('')
const taskInfo = ref<ConsumeStartResult | null>(null)
const consumeError = ref('')
const consumeErrorCode = ref('')
const finishReason = ref('')
const notice = ref('')

const messages = ref<ConsumeMessage[]>([])
const selectedMessage = ref<ConsumeMessage | null>(null)
const searchText = ref('')
const filterField = ref<FilterField>('all')
const consumedCount = ref(0)
const batchCount = ref(0)
const elapsedMs = ref(0)
const detailView = ref<'json' | 'raw'>('json')

const detailExpanded = ref(false)
const listEl = ref<HTMLElement | null>(null)
const scrollTop = ref(0)
const viewportHeight = ref(480)
const highlightedMessageKey = ref('')
const highlightedProducedAt = ref<number | null>(null)
let pendingProducedSignal: ProducedSignal | null = null
let highlightTimer: number | undefined

let topicsSeq = 0
let noticeTimer: number | undefined
let unsubscribeEvents: (() => void) | null = null
let startPending = false
let disposed = false
let earlyEvents: BufferedEvent[] = []

const isConnected = computed(() => activeConnection.value?.runtime?.state === 'connected')
const connectionState = computed(() => activeConnection.value?.runtime?.state ?? 'disconnected')
const readableTopics = computed(() => topicOptions.value.filter((topic) => !topic.internal))
const selectedTopic = computed(
  () => readableTopics.value.find((topic) => topic.name === form.topic) ?? null,
)
const partitionOptions = computed(() =>
  selectedTopic.value
    ? Array.from({ length: selectedTopic.value.partitions }, (_, index) => index)
    : [],
)
const isTaskActive = computed(
  () =>
    consumeState.value === 'starting' ||
    consumeState.value === 'running' ||
    consumeState.value === 'paused' ||
    consumeState.value === 'stopping',
)
const canStart = computed(
  () => isConnected.value && !isTaskActive.value && !!form.topic,
)
const canPause = computed(() => consumeState.value === 'running' && !!activeTaskId.value)
const canResume = computed(() => consumeState.value === 'paused' && !!activeTaskId.value)
const canStop = computed(
  () =>
    !!activeTaskId.value &&
    (consumeState.value === 'running' ||
      consumeState.value === 'paused' ||
      consumeState.value === 'stopping'),
)
const canExport = computed(() => filteredMessages.value.length > 0)

const stateLabelText = computed(() => stateLabel(consumeState.value))
const offsetModeHint = computed(() => {
  switch (form.offsetMode) {
    case 'earliest':
      return '从所选分区当前最早可用的 Offset 开始消费（Earliest）。'
    case 'latest':
      return '从所选分区当前末尾开始消费，只接收启动之后新产生的消息（Latest）。'
    case 'offset':
      return '从指定 Partition 的绝对 Offset 开始；必须选择单个 Partition。'
    default:
      return '通过 Kafka offsets_for_times 将起止时间解析成真实 Offset；结束时间可选，仅消费早于结束时间的消息。'
  }
})

const filteredMessages = computed(() => {
  const query = searchText.value.trim().toLowerCase()
  if (!query) return messages.value
  return messages.value.filter((message) => {
    const key = (message.key ?? '').toLowerCase()
    const value = (message.value ?? '').toLowerCase()
    const headers = (message.headers ?? [])
      .map((header) => `${header.key}=${header.value}`)
      .join(' ')
      .toLowerCase()
    const offset = String(message.offset)
    const partition = String(message.partition)
    if (filterField.value === 'key') return key.includes(query)
    if (filterField.value === 'value') return value.includes(query)
    if (filterField.value === 'headers') return headers.includes(query)
    if (filterField.value === 'offset') return offset.includes(query) || partition.includes(query)
    return (
      key.includes(query) ||
      value.includes(query) ||
      headers.includes(query) ||
      offset.includes(query) ||
      partition.includes(query)
    )
  })
})

const startIndex = computed(() =>
  Math.max(0, Math.floor(scrollTop.value / ROW_HEIGHT) - OVERSCAN),
)
const endIndex = computed(() =>
  Math.min(
    filteredMessages.value.length,
    Math.ceil((scrollTop.value + viewportHeight.value) / ROW_HEIGHT) + OVERSCAN,
  ),
)
const visibleRows = computed(() =>
  filteredMessages.value
    .slice(startIndex.value, endIndex.value)
    .map((message, index) => ({
      message,
      index: startIndex.value + index,
    })),
)

function parseJsonValue(value?: string | null): { ok: boolean; pretty: string; message: string } {
  if (value === null || value === undefined) {
    return { ok: false, pretty: '', message: '消息 Value 为 null（Tombstone）' }
  }
  if (!value.trim()) {
    return { ok: false, pretty: '', message: '消息 Value 为空字符串' }
  }
  try {
    const parsed: unknown = JSON.parse(value)
    return { ok: true, pretty: JSON.stringify(parsed, null, 2), message: '' }
  } catch (err) {
    return {
      ok: false,
      pretty: '',
      message: `不是合法 JSON：${err instanceof Error ? err.message : String(err)}`,
    }
  }
}

const detailJson = computed(() => parseJsonValue(selectedMessage.value?.value))
const detailHeaders = computed(() => selectedMessage.value?.headers ?? [])

function byteLength(value: string): number {
  return new TextEncoder().encode(value).length
}

function messageSize(message: ConsumeMessage): number {
  return consumeMessageSize(message)
}

function messageKeyText(message: ConsumeMessage): string {
  if (message.key === null || message.key === undefined) return '(无 Key)'
  if (message.key === '') return '(空 Key)'
  return message.key
}

function summarize(value: string | null | undefined, limit = 120): string {
  if (value === null || value === undefined) return '(null)'
  const compact = value.replace(/\s+/g, ' ').trim()
  const text = compact || '(空)'
  return text.length > limit ? `${text.slice(0, limit)}…` : text
}

function headersSummary(message: ConsumeMessage): string {
  const headers = message.headers ?? []
  if (!headers.length) return '—'
  return headers.map((header) => `${header.key}=${header.value}`).join(', ')
}

function rowKey(message: ConsumeMessage, index: number): string {
  return `${message.partition}:${message.offset}:${index}`
}

function stateLabel(state: ConsumeUiState | string): string {
  switch (state) {
    case 'starting':
      return '启动中'
    case 'running':
      return '消费中'
    case 'paused':
      return '已暂停'
    case 'stopping':
      return '停止中'
    case 'finished':
      return '已完成'
    case 'stopped':
      return '已停止'
    case 'error':
      return '错误'
    default:
      return '未开始'
  }
}

function stateClass(state: ConsumeUiState): string {
  if (state === 'running') return 'ok'
  if (state === 'paused') return 'warn'
  if (state === 'error') return 'error'
  if (state === 'finished' || state === 'stopped') return 'idle'
  return 'idle'
}

function finishReasonLabel(reason: string): string {
  switch (reason) {
    case 'max_messages':
      return '达到最大消费条数'
    case 'max_duration':
      return '达到最大运行时间'
    case 'end_timestamp':
      return '到达结束时间边界'
    case 'cancelled':
      return '手动停止'
    case 'error':
      return '消费错误'
    default:
      return reason || '结束'
  }
}

function formatDuration(ms: number): string {
  if (!Number.isFinite(ms) || ms < 0) return '—'
  if (ms < 1000) return `${Math.round(ms)} ms`
  const seconds = ms / 1000
  if (seconds < 60) return `${seconds.toFixed(1)} s`
  const minutes = Math.floor(seconds / 60)
  return `${minutes} 分 ${(seconds % 60).toFixed(1)} 秒`
}

function timestampText(ms?: number | null): string {
  if (ms === null || ms === undefined) return '—'
  return `${formatTimestamp(ms)}（${ms} ms）`
}

function setNotice(message: string): void {
  notice.value = message
  if (noticeTimer) window.clearTimeout(noticeTimer)
  noticeTimer = window.setTimeout(() => {
    notice.value = ''
  }, 5000)
}

function timestampToMs(value: string): number | null {
  if (!value) return null
  const ms = new Date(value).getTime()
  return Number.isFinite(ms) ? ms : null
}

function validateForm(): string {
  if (!isConnected.value) return '请先连接 Kafka 集群'
  if (!form.topic) return '请选择 Topic'
  if (form.partition !== '') {
    const partition = Number(form.partition)
    if (!Number.isInteger(partition) || !partitionOptions.value.includes(partition)) {
      return 'Partition 不在当前 Topic 的有效范围'
    }
  }
  if (form.offsetMode === 'offset') {
    if (form.partition === '') return '指定 Offset 模式必须选择单个 Partition'
    const raw = String(form.startOffset).trim()
    if (!/^\d+$/.test(raw)) return '起始 Offset 必须为 >= 0 的整数'
  }
  if (form.offsetMode === 'timestamp') {
    const start = timestampToMs(form.startTime)
    if (start === null) return '请选择有效的起始时间'
    if (form.endTime) {
      const end = timestampToMs(form.endTime)
      if (end === null) return '结束时间无效'
      if (end <= start) return '结束时间必须晚于起始时间'
    }
  }
  const maxMessages = Number(form.maxMessages)
  if (!Number.isInteger(maxMessages) || maxMessages < 1 || maxMessages > 10_000) {
    return '最大消费条数必须是 1–10000 的整数'
  }
  const maxDurationSeconds = Number(form.maxDurationSec)
  if (
    !Number.isInteger(maxDurationSeconds) ||
    maxDurationSeconds < 1 ||
    maxDurationSeconds > 3_600
  ) {
    return '最大运行时间必须是 1–3600 秒的整数'
  }
  return ''
}

function buildInput(): ConsumeStartInput {
  const partition = form.partition === '' ? null : Number(form.partition)
  const startOffset =
    form.offsetMode === 'offset' ? Number(String(form.startOffset).trim()) : null
  const startTimestamp =
    form.offsetMode === 'timestamp' ? timestampToMs(form.startTime) : null
  const endTimestamp =
    form.offsetMode === 'timestamp' && form.endTime ? timestampToMs(form.endTime) : null
  return {
    connection_id: activeConnectionId.value,
    topic: form.topic,
    partition,
    offset_mode: form.offsetMode,
    start_offset: startOffset,
    start_timestamp_ms: startTimestamp,
    end_timestamp_ms: endTimestamp,
    max_messages: Number(form.maxMessages),
    max_duration_ms: Number(form.maxDurationSec) * 1000,
  }
}

function resetSessionDisplay(): void {
  messages.value = []
  selectedMessage.value = null
  consumedCount.value = 0
  batchCount.value = 0
  elapsedMs.value = 0
  finishReason.value = ''
  clearProducedHighlight()
}

function addMessages(incoming: ConsumeMessage[]): void {
  if (!incoming.length) return
  consumedCount.value += incoming.length
  messages.value.push(...incoming)
  if (messages.value.length > MEMORY_LIMIT) {
    messages.value.splice(0, messages.value.length - MEMORY_LIMIT)
  }
  if (!selectedMessage.value) {
    selectMessage(incoming[0])
  }
}

function selectMessage(message: ConsumeMessage): void {
  selectedMessage.value = message
  detailView.value = parseJsonValue(message.value).ok ? 'json' : 'raw'
}

function messageIdentity(message: ConsumeMessage): string {
  return `${message.partition}:${message.offset}`
}

function isHighlightedMessage(message: ConsumeMessage): boolean {
  return !!highlightedMessageKey.value && messageIdentity(message) === highlightedMessageKey.value
}

function clearProducedHighlight(): void {
  highlightedMessageKey.value = ''
  highlightedProducedAt.value = null
  pendingProducedSignal = null
  if (highlightTimer) {
    window.clearTimeout(highlightTimer)
    highlightTimer = undefined
  }
}

function findProducedMatch(signal: ProducedSignal): ConsumeMessage | null {
  const list = messages.value
  for (let index = list.length - 1; index >= 0; index -= 1) {
    const message = list[index]
    const topic = message.topic ?? form.topic
    if (signal.topic && topic && topic !== signal.topic) continue
    if (
      signal.partition !== null &&
      signal.offset !== null &&
      message.partition === signal.partition &&
      message.offset === signal.offset
    ) {
      return message
    }
    const messageTimestamp = typeof message.timestamp_ms === 'number' ? message.timestamp_ms : null
    if (
      signal.key &&
      message.key === signal.key &&
      (messageTimestamp === null || Math.abs(messageTimestamp - signal.timestampMs) <= 60_000)
    ) {
      return message
    }
    if (
      messageTimestamp !== null &&
      Math.abs(messageTimestamp - signal.timestampMs) <= 5_000
    ) {
      return message
    }
  }
  return null
}

function applyProducedSignal(signal: ProducedSignal): void {
  const match = findProducedMatch(signal)
  if (!match) return
  pendingProducedSignal = null
  highlightedMessageKey.value = messageIdentity(match)
  highlightedProducedAt.value = signal.timestampMs
  const index = filteredMessages.value.indexOf(match)
  if (index >= 0) {
    const targetTop = Math.max(0, index * ROW_HEIGHT - ROW_HEIGHT * 2)
    if (listEl.value) {
      listEl.value.scrollTop = targetTop
      scrollTop.value = targetTop
    }
  }
  selectMessage(match)
  if (highlightTimer) window.clearTimeout(highlightTimer)
  highlightTimer = window.setTimeout(() => {
    highlightedMessageKey.value = ''
    highlightedProducedAt.value = null
  }, 8000)
}

function processTaskEvent(event: string, payload: Record<string, unknown>): void {
  if (event === 'task.started') {
    if (payload.task_type && payload.task_type !== 'consume') return
    if (consumeState.value === 'starting') consumeState.value = 'running'
    return
  }
  if (event === 'consume.state') {
    const state = payload.state
    if (state === 'paused') consumeState.value = 'paused'
    else if (state === 'running' && consumeState.value !== 'stopping') {
      consumeState.value = 'running'
    }
    return
  }
  if (event === 'consume.batch') {
    const incoming = Array.isArray(payload.messages)
      ? (payload.messages as ConsumeMessage[])
      : []
    const seq = Number(payload.batch_seq)
    if (Number.isFinite(seq) && seq > batchCount.value) batchCount.value = seq
    addMessages(incoming)
    return
  }
  if (event === 'task.progress') {
    if (typeof payload.consumed === 'number') {
      consumedCount.value = Math.max(consumedCount.value, payload.consumed)
    }
    if (typeof payload.elapsed_ms === 'number') elapsedMs.value = payload.elapsed_ms
    if (typeof payload.batches === 'number') {
      batchCount.value = Math.max(batchCount.value, payload.batches)
    }
    if (payload.state === 'paused' && consumeState.value !== 'stopping') {
      consumeState.value = 'paused'
    } else if (
      payload.state === 'running' &&
      consumeState.value !== 'stopping' &&
      consumeState.value !== 'paused'
    ) {
      consumeState.value = 'running'
    }
    return
  }
  if (event === 'task.finished') {
    const reason = typeof payload.reason === 'string' ? payload.reason : 'finished'
    finishReason.value = reason
    if (typeof payload.consumed === 'number') consumedCount.value = payload.consumed
    if (typeof payload.elapsed_ms === 'number') elapsedMs.value = payload.elapsed_ms
    consumeState.value = 'finished'
    setNotice(
      `消费已结束（${finishReasonLabel(reason)}）：共接收 ${consumedCount.value} 条，耗时 ${formatDuration(elapsedMs.value)}`,
    )
    return
  }
  if (event === 'task.cancelled') {
    finishReason.value = 'cancelled'
    if (typeof payload.consumed === 'number') {
      consumedCount.value = Math.max(consumedCount.value, payload.consumed)
    }
    if (typeof payload.elapsed_ms === 'number') elapsedMs.value = payload.elapsed_ms
    consumeState.value = 'stopped'
    setNotice(`消费已停止：共接收 ${consumedCount.value} 条`)
    return
  }
  if (event === 'task.error') {
    consumeState.value = 'error'
    consumeError.value =
      typeof payload.message === 'string' ? payload.message : 'Kafka Consumer 发生错误'
    consumeErrorCode.value = typeof payload.code === 'string' ? payload.code : ''
    setNotice(`消费失败：${consumeError.value}`)
  }
}

function isConsumeTaskEvent(event: string): boolean {
  return (
    event === 'task.started' ||
    event === 'task.progress' ||
    event === 'task.finished' ||
    event === 'task.cancelled' ||
    event === 'task.error' ||
    event === 'consume.batch' ||
    event === 'consume.state'
  )
}

function handleHostEvent(raw: unknown): void {
  if (!raw || typeof raw !== 'object') return
  const record = raw as { event?: unknown; payload?: unknown }
  if (typeof record.event !== 'string' || !record.payload || typeof record.payload !== 'object') {
    return
  }
  const event = record.event
  if (!isConsumeTaskEvent(event)) return
  const payload = record.payload as Record<string, unknown>
  if (!activeTaskId.value && startPending) {
    earlyEvents.push({ event, payload })
    return
  }
  const taskId = typeof payload.task_id === 'string' ? payload.task_id : ''
  if (!activeTaskId.value || taskId !== activeTaskId.value) return
  processTaskEvent(event, payload)
}

async function startTask(): Promise<void> {
  if (isTaskActive.value) return
  consumeError.value = ''
  consumeErrorCode.value = ''
  const validation = validateForm()
  if (validation) {
    consumeError.value = validation
    consumeErrorCode.value = 'INVALID_REQUEST'
    return
  }
  const input = buildInput()
  consumeState.value = 'starting'
  activeTaskId.value = ''
  taskInfo.value = null
  finishReason.value = ''
  searchText.value = ''
  filterField.value = 'all'
  resetSessionDisplay()
  startPending = true
  earlyEvents = []
  try {
    const result = await startConsume(input)
    if (disposed) {
      startPending = false
      earlyEvents = []
      void stopConsume(result.task_id).catch(() => undefined)
      return
    }
    activeTaskId.value = result.task_id
    taskInfo.value = result
    consumeState.value = 'running'
    setNotice(
      `消费任务已启动：Topic ${result.topic}，${offsetModeLabel(form.offsetMode)}，最大 ${result.max_messages} 条 / ${formatDuration(result.max_duration_ms)}`,
    )
    startPending = false
    const buffered = earlyEvents.splice(0)
    for (const item of buffered) {
      if ((item.payload.task_id as string | undefined) === result.task_id) {
        processTaskEvent(item.event, item.payload)
      }
    }
  } catch (err) {
    startPending = false
    earlyEvents = []
    consumeState.value = 'error'
    consumeError.value = connectionErrorMessage(err)
    consumeErrorCode.value = connectionErrorCode(err)
  }
}

async function stopTask(): Promise<void> {
  if (!activeTaskId.value || !isTaskActive.value) return
  const previous = consumeState.value
  consumeState.value = 'stopping'
  try {
    await stopConsume(activeTaskId.value)
    if (consumeState.value === 'stopping') consumeState.value = 'stopped'
    setNotice(`消费已停止：共接收 ${consumedCount.value} 条`)
  } catch (err) {
    if (connectionErrorCode(err) === 'TASK_NOT_FOUND') {
      consumeState.value = 'stopped'
      if (previous !== 'stopping') setNotice('消费任务已结束')
      return
    }
    consumeState.value = previous === 'paused' ? 'paused' : 'error'
    consumeError.value = connectionErrorMessage(err)
    consumeErrorCode.value = connectionErrorCode(err)
  }
}

async function pauseTask(): Promise<void> {
  if (!canPause.value) return
  try {
    await pauseConsume(activeTaskId.value)
    if (consumeState.value === 'running') consumeState.value = 'paused'
    setNotice('消费已暂停；暂停期间不会拉取新消息')
  } catch (err) {
    setNotice(`暂停失败：${connectionErrorMessage(err)}`)
  }
}

async function resumeTask(): Promise<void> {
  if (!canResume.value) return
  try {
    await resumeConsume(activeTaskId.value)
    if (consumeState.value === 'paused') consumeState.value = 'running'
    setNotice('消费已继续')
  } catch (err) {
    setNotice(`继续失败：${connectionErrorMessage(err)}`)
  }
}

function clearMessages(): void {
  messages.value = []
  selectedMessage.value = null
  if (!isTaskActive.value) {
    resetSessionDisplay()
  }
}

function onListScroll(event: Event): void {
  const target = event.target as HTMLElement
  scrollTop.value = target.scrollTop
  viewportHeight.value = target.clientHeight || viewportHeight.value
}

function updateViewportHeight(): void {
  if (listEl.value) viewportHeight.value = listEl.value.clientHeight || 480
}

function scrollToTop(): void {
  scrollTop.value = 0
  if (listEl.value) listEl.value.scrollTop = 0
}

watch([searchText, filterField], () => {
  scrollToTop()
})

watch(selectedTopic, (topic) => {
  if (!topic) {
    form.partition = ''
    return
  }
  if (form.partition !== '' && Number(form.partition) >= topic.partitions) {
    form.partition = ''
  }
})

function statusLabel(state: string): string {
  if (state === 'connected') return '已连接'
  if (state === 'error') return '连接失败'
  return '未连接'
}

function onClusterChange(event: Event): void {
  if (isTaskActive.value) return
  selectActiveConnection((event.target as HTMLSelectElement).value)
}

function resetClusterState(): void {
  topicsSeq += 1
  topicOptions.value = []
  topicsError.value = ''
  topicsLoading.value = false
  form.topic = ''
  form.partition = ''
  consumeState.value = 'idle'
  activeTaskId.value = ''
  taskInfo.value = null
  consumeError.value = ''
  consumeErrorCode.value = ''
  finishReason.value = ''
  searchText.value = ''
  filterField.value = 'all'
  resetSessionDisplay()
}

async function loadTopicsForConnection(force = false): Promise<void> {
  if (!isConnected.value || !activeConnectionId.value) return
  const connectionId = activeConnectionId.value
  const seq = ++topicsSeq
  topicsLoading.value = true
  topicsError.value = ''
  try {
    const data = await listTopics(connectionId, { force })
    if (seq !== topicsSeq) return
    topicOptions.value = data
    const usable = data.filter((topic) => !topic.internal)
    const preferred =
      props.workbench && props.initialTopic && usable.some((topic) => topic.name === props.initialTopic)
        ? props.initialTopic
        : ''
    if (preferred) {
      form.topic = preferred
      if (form.partition !== '' && Number(form.partition) >= (selectedTopic.value?.partitions ?? 0)) {
        form.partition = ''
      }
    } else if (!form.topic || !usable.some((topic) => topic.name === form.topic)) {
      form.topic = usable[0]?.name ?? ''
      form.partition = ''
    }
  } catch (err) {
    if (seq !== topicsSeq) return
    topicsError.value = connectionErrorMessage(err)
    topicOptions.value = []
    form.topic = ''
    form.partition = ''
  } finally {
    if (seq === topicsSeq) topicsLoading.value = false
  }
}

async function refreshConnectionAndTopics(): Promise<void> {
  if (isTaskActive.value) return
  await loadConnections({ silent: true })
  if (isConnected.value) await loadTopicsForConnection(true)
}

watch(
  () =>
    [
      activeConnectionId.value,
      activeConnection.value?.runtime?.state,
      activeConnection.value?.runtime?.connected_at_ms,
    ] as const,
  ([connectionId, state], previous) => {
    if (!previous || previous[0] !== connectionId) {
      if (activeTaskId.value && isTaskActive.value) {
        const previousTask = activeTaskId.value
        void stopConsume(previousTask).catch(() => undefined)
      }
      detailExpanded.value = false
      resetClusterState()
    }
    if (connectionId && state === 'connected') {
      void loadTopicsForConnection()
    } else {
      topicsSeq += 1
      topicOptions.value = []
      topicsError.value = ''
      topicsLoading.value = false
      if (!isTaskActive.value) {
        form.topic = ''
        form.partition = ''
      }
    }
  },
  { immediate: true },
)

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
  if (ok) setNotice(`已复制${label}`)
  else setNotice(`复制${label}失败：浏览器拒绝访问剪贴板，请手动选择文本复制`)
}

function messageAsJson(message: ConsumeMessage): string {
  return JSON.stringify(message, null, 2)
}

function downloadFile(content: string, filename: string, mime: string): void {
  const blob = new Blob([content], { type: mime })
  const url = URL.createObjectURL(blob)
  const anchor = document.createElement('a')
  anchor.href = url
  anchor.download = filename
  anchor.style.display = 'none'
  document.body.appendChild(anchor)
  anchor.click()
  anchor.remove()
  window.setTimeout(() => URL.revokeObjectURL(url), 1000)
}

function exportFilename(extension: string): string {
  const stamp = new Date().toISOString().replace(/[:.]/g, '-')
  const topic = (form.topic || 'kafka').replace(/[^a-zA-Z0-9._-]/g, '_')
  return `kafka-${topic}-${stamp}.${extension}`
}

function exportJson(): void {
  const payload = {
    exported_at: new Date().toISOString(),
    connection: activeConnection.value?.name ?? null,
    connection_id: activeConnectionId.value || null,
    topic: form.topic,
    offset_mode: form.offsetMode,
    task_id: activeTaskId.value || null,
    consumed: consumedCount.value,
    filtered_count: filteredMessages.value.length,
    messages: filteredMessages.value,
  }
  downloadFile(JSON.stringify(payload, null, 2), exportFilename('json'), 'application/json;charset=utf-8')
  setNotice(`已导出 JSON：${filteredMessages.value.length} 条`)
}

function csvCell(value: unknown): string {
  const text = value === null || value === undefined ? '' : String(value)
  return `"${text.replace(/"/g, '""')}"`
}

function exportCsv(): void {
  const rows: string[] = []
  rows.push(
    [
      'timestamp_ms',
      'topic',
      'partition',
      'offset',
      'key',
      'value',
      'headers',
      'message_bytes',
    ].join(','),
  )
  for (const message of filteredMessages.value) {
    rows.push(
      [
        message.timestamp_ms ?? '',
        message.topic ?? form.topic,
        message.partition,
        message.offset,
        message.key ?? '',
        message.value ?? '',
        JSON.stringify(message.headers ?? []),
        messageSize(message),
      ]
        .map(csvCell)
        .join(','),
    )
  }
  downloadFile(
    `\uFEFF${rows.join('\r\n')}\r\n`,
    exportFilename('csv'),
    'text/csv;charset=utf-8',
  )
  setNotice(`已导出 CSV：${filteredMessages.value.length} 条`)
}

watch(
  () => props.initialTopic,
  (topic) => {
    if (!props.workbench || !topic) return
    if (form.topic !== topic) form.topic = topic
  },
)

watch(
  () => form.topic,
  (topic) => {
    if (props.workbench && topic) emit('topic-change', topic)
  },
)

watch(
  () => splitLink.lastProduced?.token,
  () => {
    const signal = splitLink.lastProduced
    if (!signal) return
    pendingProducedSignal = signal
    applyProducedSignal(signal)
  },
)

watch(
  () => {
    const list = messages.value
    const last = list[list.length - 1]
    return last ? messageIdentity(last) : ''
  },
  () => {
    if (!pendingProducedSignal) return
    applyProducedSignal(pendingProducedSignal)
  },
)

watch(
  () => props.paneVisible,
  (visible) => {
    if (visible !== false) void nextTick(updateViewportHeight)
  },
)

watch(selectedMessage, (message) => {
  if (!message) detailExpanded.value = false
})

watch(
  () => [
    activeTaskId.value,
    consumeState.value,
    taskInfo.value?.topic ?? form.topic,
    taskInfo.value?.offset_mode ?? form.offsetMode,
    taskInfo.value?.group_id ?? '',
    consumedCount.value,
    batchCount.value,
    elapsedMs.value,
    consumeError.value,
  ],
  () => {
    consumeStatus.taskId = activeTaskId.value
    consumeStatus.state = consumeState.value
    consumeStatus.topic = taskInfo.value?.topic || form.topic
    consumeStatus.offsetMode = taskInfo.value?.offset_mode || form.offsetMode
    consumeStatus.groupId = taskInfo.value?.group_id ?? ''
    consumeStatus.consumed = consumedCount.value
    consumeStatus.batches = batchCount.value
    consumeStatus.elapsedMs = elapsedMs.value
    consumeStatus.error = consumeError.value
    consumeStatus.active = isTaskActive.value
    consumeStatus.paused = consumeState.value === 'paused'
    if (consumeStatus.taskId) {
      upsertConsumeActivity(activeConnectionId.value, {
        taskId: consumeStatus.taskId,
        state: consumeStatus.state,
        topic: consumeStatus.topic,
        offsetMode: consumeStatus.offsetMode,
        groupId: consumeStatus.groupId,
        consumed: consumeStatus.consumed,
        elapsedMs: consumeStatus.elapsedMs,
        error: consumeStatus.error,
      })
    }
  },
  { immediate: true },
)

function onKeydown(event: KeyboardEvent): void {
  if (event.key === 'Escape' && detailExpanded.value) {
    detailExpanded.value = false
    event.stopPropagation()
  }
}

onMounted(async () => {
  disposed = false
  if (!activeConnection.value) void loadConnections({ silent: true })
  window.addEventListener('resize', updateViewportHeight)
  window.addEventListener('keydown', onKeydown)
  void nextTick(updateViewportHeight)
  try {
    const unsubscribe = await subscribeHostEvent('sidecar.event', handleHostEvent)
    if (disposed) unsubscribe()
    else unsubscribeEvents = unsubscribe
  } catch (err) {
    consumeError.value = `无法订阅消费事件：${connectionErrorMessage(err)}`
  }
})

onUnmounted(() => {
  disposed = true
  if (noticeTimer) window.clearTimeout(noticeTimer)
  if (highlightTimer) window.clearTimeout(highlightTimer)
  window.removeEventListener('resize', updateViewportHeight)
  window.removeEventListener('keydown', onKeydown)
  unsubscribeEvents?.()
  if (activeTaskId.value && isTaskActive.value) {
    void stopConsume(activeTaskId.value).catch(() => undefined)
  }
})
</script>

<template>
  <section class="consume" :class="{ 'split-pane': splitPane }">
    <SectionHeader
      v-if="!splitPane"
      title="消息消费"
      description="使用独立调试 Consumer 手动 Assign 分区，支持 Earliest / Latest / Offset / 时间范围定位、暂停继续、实时流式消费与消息调试。"
    >
      <template #actions>
        <button
          class="btn small split-toggle"
          type="button"
          aria-label="开启分屏联调"
          title="分屏联调：左侧生产，右侧消费同一 Topic"
          @click="emit('toggle-split')"
        >
          <PluginIcon name="panel" :size="13" />
          <span>分屏联调</span>
        </button>
      </template>
    </SectionHeader>

    <p v-if="notice" class="banner ok" role="status">{{ notice }}</p>

    <div v-if="!connectionConfigs.length" class="card">
      <EmptyPanel
        icon="play"
        title="连接 Kafka 集群后开始消费"
        description="请先在 Kafka 集群页新建并连接 Kafka 集群，再回到消息消费页启动真实调试消费者。"
        note="调试消费者不会加入业务 Consumer Group，也不会提交业务 Offset。"
      />
    </div>

    <template v-else>
      <div v-if="!workbench" class="toolbar card">
        <label class="cluster-select">
          <span>Kafka 集群</span>
          <select
            class="input"
            :value="activeConnectionId"
            aria-label="选择 Kafka 集群"
            :disabled="isTaskActive"
            @change="onClusterChange"
          >
            <option value="" disabled>选择集群</option>
            <option
              v-for="connection in connectionConfigs"
              :key="connection.connection_id"
              :value="connection.connection_id"
            >
              {{ connection.name }}（{{ statusLabel(connection.runtime?.state ?? 'disconnected') }}）
            </option>
          </select>
        </label>
        <span class="status-chip" :class="isConnected ? 'ok' : 'idle'">
          {{ statusLabel(connectionState) }}
        </span>
        <span class="spacer"></span>
        <button
          class="btn small"
          type="button"
          :disabled="topicsLoading || isTaskActive"
          @click="refreshConnectionAndTopics"
        >
          {{ topicsLoading ? '刷新中…' : '刷新连接 / Topic' }}
        </button>
      </div>

      <EmptyPanel
        v-if="!isConnected"
        icon="play"
        title="当前集群尚未连接"
        :description="`集群「${activeConnection?.name ?? '未选择'}」当前状态：${statusLabel(connectionState)}。请先在 Kafka 集群页连接后再开始消费。`"
        note="消费只使用真实 Kafka Consumer；未连接时不会显示模拟消息。"
      />

      <template v-else>
        <div
          v-if="isTaskActive || consumeState === 'finished' || consumeState === 'stopped' || consumeState === 'error'"
          class="task-strip"
          :class="stateClass(consumeState)"
          role="status"
        >
          <span class="task-strip-dot" aria-hidden="true"></span>
          <strong>{{ stateLabelText }}</strong>
          <span v-if="taskInfo" class="task-strip-topic">{{ taskInfo.topic }}</span>
          <span class="task-strip-meta">{{ consumedCount }} 条 · {{ formatDuration(elapsedMs) }}</span>
          <span class="spacer"></span>
          <button v-if="canPause" class="btn small" type="button" @click="pauseTask">暂停</button>
          <button v-if="canResume" class="btn small" type="button" @click="resumeTask">继续</button>
          <button v-if="canStop" class="btn small danger" type="button" @click="stopTask">停止</button>
        </div>

        <article class="card config-card">
          <div class="config-head">
            <div>
              <h3>调试消费者设置</h3>
              <p class="muted">
                手动 Assign 分区，独立调试 Group，不订阅业务 Topic、不参与 Rebalance、不提交 Offset。
              </p>
            </div>
            <div class="state-line">
              <span class="status-chip" :class="stateClass(consumeState)">{{ stateLabelText }}</span>
              <span v-if="taskInfo" class="task-meta">任务 {{ taskInfo.task_id }}</span>
            </div>
          </div>

          <div class="policy-box">
            <strong>Offset 提交策略</strong>
            <span>
              手动 Assign 分区；独立调试 Group ID；<code>enable.auto.commit=false</code> 且
              <code>enable.auto.offset.store=false</code>，全程不提交 Offset，不影响任何业务 Consumer Group。
              <template v-if="taskInfo?.group_id">
                当前调试 Group：<code>{{ taskInfo.group_id }}</code>。
              </template>
              <template v-else>启动后显示本次调试 Group ID。</template>
            </span>
          </div>

          <div class="form-grid">
            <label class="field topic-field">
              <span>Topic</span>
              <TopicPicker
                v-model="form.topic"
                :topics="readableTopics"
                :loading="topicsLoading"
                :disabled="isTaskActive || !readableTopics.length"
                placeholder="选择 Topic（可输入关键字筛选）"
                empty-text="暂无匹配 Topic"
              />
              <small v-if="topicsError" class="error-text">{{ topicsError }}</small>
              <small v-else-if="!topicsLoading && !readableTopics.length">
                当前集群没有可用 Topic；请先在 Topic 管理页创建并写入消息。
              </small>
              <small v-else>
                输入关键字模糊筛选（支持多词）；仅列出非内部 Topic；Consumer 不自动创建 Topic。
              </small>
            </label>

            <label class="field">
              <span>Partition</span>
              <select
                v-model="form.partition"
                class="input"
                :disabled="isTaskActive || !selectedTopic"
                aria-label="选择 Partition"
              >
                <option value="">全部分区（手动 Assign）</option>
                <option v-for="partition in partitionOptions" :key="partition" :value="String(partition)">
                  Partition {{ partition }}
                </option>
              </select>
              <small>留空表示手动 Assign 当前 Topic 的全部等分区。</small>
            </label>

            <label class="field">
              <span>Offset 定位</span>
              <select
                v-model="form.offsetMode"
                class="input"
                :disabled="isTaskActive"
                aria-label="Offset 定位方式"
              >
                <option v-for="mode in OFFSET_MODES" :key="mode.value" :value="mode.value">
                  {{ mode.label }}
                </option>
              </select>
              <small>{{ offsetModeHint }}</small>
            </label>

            <label v-if="form.offsetMode === 'offset'" class="field">
              <span>起始 Offset</span>
              <input
                v-model="form.startOffset"
                class="input"
                type="number"
                min="0"
                step="1"
                :disabled="isTaskActive"
                placeholder="例如 0"
              />
              <small>必须同时选择单个 Partition；Offset 为该分区的绝对位点。</small>
            </label>

            <template v-if="form.offsetMode === 'timestamp'">
              <label class="field">
                <span>起始时间</span>
                <input
                  v-model="form.startTime"
                  class="input"
                  type="datetime-local"
                  step="1"
                  :disabled="isTaskActive"
                />
                <small>按本地时间输入，通过 Kafka offsets_for_times 定位起始 Offset。</small>
              </label>
              <label class="field">
                <span>结束时间（可选）</span>
                <input
                  v-model="form.endTime"
                  class="input"
                  type="datetime-local"
                  step="1"
                  :disabled="isTaskActive"
                />
                <small>只消费时间戳早于该时间点的消息；留空则不设结束边界。</small>
              </label>
            </template>

            <label class="field">
              <span>最大消费条数</span>
              <input
                v-model.number="form.maxMessages"
                class="input"
                type="number"
                min="1"
                max="10000"
                step="1"
                :disabled="isTaskActive"
              />
              <small>达到后自动结束并释放 Consumer；范围 1–10000。</small>
            </label>

            <label class="field">
              <span>最大运行时间（秒）</span>
              <input
                v-model.number="form.maxDurationSec"
                class="input"
                type="number"
                min="1"
                max="3600"
                step="1"
                :disabled="isTaskActive"
              />
              <small>达到后自动结束并释放 Consumer；范围 1–3600 秒。</small>
            </label>
          </div>

          <p v-if="!isTaskActive" class="muted memory-note">
            前端消息列表最多保留 {{ MEMORY_LIMIT }} 条，超过后丢弃最早消息以限制内存；总消费数量仍会继续统计。
            暂停时停止拉取新消息，停止后立即释放 Consumer。
          </p>
          <p v-if="consumeError" class="error-inline" role="alert">
            {{ consumeError }}<span v-if="consumeErrorCode">（{{ consumeErrorCode }}）</span>
          </p>

          <div class="action-row">
            <button
              class="btn primary"
              type="button"
              :disabled="!canStart"
              @click="startTask"
            >
              {{ consumeState === 'starting' ? '启动中…' : '开始消费' }}
            </button>
            <button class="btn" type="button" :disabled="!canPause" @click="pauseTask">
              暂停
            </button>
            <button class="btn" type="button" :disabled="!canResume" @click="resumeTask">
              继续
            </button>
            <button class="btn danger" type="button" :disabled="!canStop" @click="stopTask">
              {{ consumeState === 'stopping' ? '停止中…' : '停止消费' }}
            </button>
            <span class="spacer"></span>
            <button class="btn small" type="button" @click="clearMessages">清空消息列表</button>
          </div>

          <div class="stats-row">
            <div class="stat">
              <span class="stat-label">任务状态</span>
              <strong>{{ stateLabelText }}</strong>
            </div>
            <div class="stat">
              <span class="stat-label">已接收</span>
              <strong>{{ consumedCount }} 条</strong>
            </div>
            <div class="stat">
              <span class="stat-label">列表保留</span>
              <strong>{{ messages.length }} / {{ MEMORY_LIMIT }}</strong>
            </div>
            <div class="stat">
              <span class="stat-label">批次</span>
              <strong>{{ batchCount }}</strong>
            </div>
            <div class="stat">
              <span class="stat-label">运行时间</span>
              <strong>{{ formatDuration(elapsedMs) }}</strong>
            </div>
            <div v-if="finishReason" class="stat">
              <span class="stat-label">结束原因</span>
              <strong>{{ finishReasonLabel(finishReason) }}</strong>
            </div>
            <div v-if="taskInfo?.partitions?.length" class="stat">
              <span class="stat-label">Assign 分区</span>
              <strong>{{ taskInfo.partitions.join(', ') }}</strong>
            </div>
          </div>
        </article>

        <div class="consume-layout">
          <article class="card list-card">
            <div class="list-head">
              <div>
                <h3>消息列表</h3>
                <p class="muted">
                  虚拟滚动仅渲染可见行；搜索与过滤作用于已接收并保留在内存中的消息。
                </p>
              </div>
              <div class="list-actions">
                <button class="btn small" type="button" :disabled="!canExport" @click="exportJson">
                  导出 JSON
                </button>
                <button class="btn small" type="button" :disabled="!canExport" @click="exportCsv">
                  导出 CSV
                </button>
              </div>
            </div>

            <div class="filter-bar">
              <select
                v-model="filterField"
                class="input filter-field"
                aria-label="过滤字段"
              >
                <option v-for="field in FILTER_FIELDS" :key="field.value" :value="field.value">
                  {{ field.label }}
                </option>
              </select>
              <input
                v-model="searchText"
                class="input search-input"
                type="search"
                autocomplete="off"
                placeholder="搜索 Key、Value、Headers 或 Offset…"
                aria-label="搜索消息"
              />
              <span class="filter-count">
                {{ filteredMessages.length }} / {{ messages.length }} 条
              </span>
            </div>

            <p v-if="highlightedMessageKey" class="produced-banner" role="status">
              <span class="produced-banner-dot" aria-hidden="true"></span>
              已高亮最新到达的匹配消息
              <template v-if="highlightedProducedAt">
                · 发送时间 {{ formatTimestamp(highlightedProducedAt) }}
              </template>
            </p>

            <div class="table-head message-grid">
              <span>时间</span>
              <span>Partition</span>
              <span>Offset</span>
              <span>Key</span>
              <span>Value 摘要</span>
              <span>Headers</span>
              <span>大小</span>
            </div>

            <div class="message-list-wrap">
              <div
                v-if="filteredMessages.length"
                ref="listEl"
                class="message-list"
                role="list"
                aria-label="Kafka 消息列表"
                @scroll="onListScroll"
              >
                <div
                  class="virtual-spacer"
                  :style="{ height: `${filteredMessages.length * ROW_HEIGHT}px` }"
                >
                  <div
                    v-for="row in visibleRows"
                    :key="rowKey(row.message, row.index)"
                    class="message-row message-grid"
                    :class="{
                      selected: selectedMessage === row.message,
                      highlighted: isHighlightedMessage(row.message),
                    }"
                    :style="{
                      top: `${row.index * ROW_HEIGHT}px`,
                      height: `${ROW_HEIGHT}px`,
                    }"
                    role="listitem"
                    tabindex="0"
                    @click="selectMessage(row.message)"
                    @keydown.enter="selectMessage(row.message)"
                  >
                    <span class="cell nowrap" :title="timestampText(row.message.timestamp_ms)">
                      {{ formatTimestamp(row.message.timestamp_ms) }}
                    </span>
                    <span class="cell">{{ row.message.partition }}</span>
                    <span class="cell mono">{{ row.message.offset }}</span>
                    <span class="cell mono ellipsis" :title="messageKeyText(row.message)">
                      {{ messageKeyText(row.message) }}
                    </span>
                    <span class="cell ellipsis" :title="row.message.value ?? '(null)'">
                      <span v-if="isHighlightedMessage(row.message)" class="produced-mark">新</span>
                      {{ summarize(row.message.value) }}
                    </span>
                    <span class="cell ellipsis" :title="headersSummary(row.message)">
                      {{ headersSummary(row.message) }}
                    </span>
                    <span class="cell nowrap">{{ messageSize(row.message) }} B</span>
                  </div>
                </div>
              </div>
              <div v-else class="list-empty">
                <p v-if="!messages.length">
                  {{
                    isTaskActive
                      ? '等待新消息… 当前 Consumer 正在按所选 Offset 定位拉取。'
                      : '尚无消息。选择 Topic 与 Offset 定位方式后点击“开始消费”。'
                  }}
                </p>
                <p v-else>没有符合当前搜索条件的消息。</p>
              </div>
            </div>
          </article>

          <div v-if="detailExpanded" class="detail-backdrop" @click="detailExpanded = false"></div>
          <article class="card detail-card" :class="{ expanded: detailExpanded }">
            <template v-if="selectedMessage">
              <div class="detail-head">
                <div>
                  <h3>消息详情</h3>
                  <p class="muted">
                    Partition {{ selectedMessage.partition }} · Offset {{ selectedMessage.offset }}
                  </p>
                </div>
                <div class="detail-head-actions">
                  <button
                    class="btn small"
                    type="button"
                    @click="detailExpanded = !detailExpanded"
                  >
                    {{ detailExpanded ? '退出放大' : '放大阅读' }}
                  </button>
                  <button
                    class="btn small"
                    type="button"
                    @click="copyText(messageAsJson(selectedMessage), '完整消息 JSON')"
                  >
                    复制完整消息
                  </button>
                </div>
              </div>

              <dl class="detail-meta">
                <div>
                  <dt>Topic</dt>
                  <dd>{{ selectedMessage.topic ?? form.topic }}</dd>
                </div>
                <div>
                  <dt>Partition</dt>
                  <dd>{{ selectedMessage.partition }}</dd>
                </div>
                <div>
                  <dt>Offset</dt>
                  <dd>{{ selectedMessage.offset }}</dd>
                </div>
                <div>
                  <dt>Timestamp</dt>
                  <dd>{{ timestampText(selectedMessage.timestamp_ms) }}</dd>
                </div>
                <div>
                  <dt>消息大小</dt>
                  <dd>
                    {{ messageSize(selectedMessage) }} B
                    <small>
                      Key {{ selectedMessage.key_bytes ?? byteLength(selectedMessage.key ?? '') }} B
                      / Value
                      {{ selectedMessage.value_bytes ?? byteLength(selectedMessage.value ?? '') }} B
                      / Headers {{ detailHeaders.length }}
                    </small>
                  </dd>
                </div>
                <div>
                  <dt>Headers 数量</dt>
                  <dd>{{ detailHeaders.length }}</dd>
                </div>
              </dl>

              <div class="detail-block">
                <div class="detail-label">
                  <span>Key</span>
                  <button class="btn small" type="button" @click="copyText(selectedMessage.key ?? '', 'Key')">
                    复制 Key
                  </button>
                </div>
                <pre class="detail-pre">{{ selectedMessage.key ?? '(无 Key)' }}</pre>
              </div>

              <div class="detail-block">
                <div class="detail-label">
                  <span>Value</span>
                  <div class="value-actions">
                    <div class="segmented" role="group" aria-label="Value 展示方式">
                      <button
                        class="segment"
                        :class="{ active: detailView === 'json' }"
                        type="button"
                        :aria-pressed="detailView === 'json'"
                        @click="detailView = 'json'"
                      >
                        格式化 JSON
                      </button>
                      <button
                        class="segment"
                        :class="{ active: detailView === 'raw' }"
                        type="button"
                        :aria-pressed="detailView === 'raw'"
                        @click="detailView = 'raw'"
                      >
                        Raw
                      </button>
                    </div>
                    <button
                      class="btn small"
                      type="button"
                      @click="copyText(selectedMessage.value ?? '', 'Value')"
                    >
                      复制 Value
                    </button>
                  </div>
                </div>
                <p v-if="detailView === 'json' && !detailJson.ok" class="json-hint">
                  {{ detailJson.message }}；以下显示 Raw 内容。
                </p>
                <pre class="detail-pre value-pre">{{
                  detailView === 'json' && detailJson.ok
                    ? detailJson.pretty
                    : selectedMessage.value === null || selectedMessage.value === undefined
                      ? '(null payload)'
                      : selectedMessage.value || '(空字符串)'
                }}</pre>
              </div>

              <div class="detail-block">
                <div class="detail-label">
                  <span>Headers</span>
                </div>
                <p v-if="!detailHeaders.length" class="muted">该消息没有 Headers。</p>
                <div v-else class="headers-list">
                  <div v-for="(header, index) in detailHeaders" :key="`${header.key}-${index}`" class="header-item">
                    <code>{{ header.key }}</code>
                    <span>{{ header.value || '(空字符串)' }}</span>
                  </div>
                </div>
              </div>
            </template>
            <div v-else class="detail-empty">
              <h3>选择一条消息查看详情</h3>
              <p class="muted">
                消息详情支持格式化 JSON、Raw 内容、Headers、Key、Value、Timestamp、Partition 与 Offset，并可复制单条消息。
              </p>
            </div>
          </article>
        </div>
      </template>
    </template>
  </section>
</template>

<style scoped>
.consume {
  min-width: 0;
}

.banner {
  margin: 0 0 12px;
  padding: 9px 11px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  color: var(--text-1);
  background: var(--bg-panel);
  font-size: 12.5px;
  line-height: 1.55;
  overflow-wrap: anywhere;
}

.banner.ok {
  border-color: color-mix(in srgb, var(--success) 35%, transparent);
  background: color-mix(in srgb, var(--success) 10%, transparent);
}

.toolbar {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-bottom: 12px;
  padding: 10px 14px;
}

.cluster-select {
  display: flex;
  align-items: center;
  gap: 8px;
  color: var(--text-2);
  font-size: 12px;
}

.cluster-select > span {
  white-space: nowrap;
  font-weight: 600;
}

.cluster-select .input {
  min-width: 280px;
}

.spacer {
  flex: 1 1 auto;
}

.status-chip {
  display: inline-flex;
  align-items: center;
  padding: 4px 9px;
  border: 1px solid var(--border);
  border-radius: 999px;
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

.status-chip.warn {
  border-color: color-mix(in srgb, var(--warning) 40%, transparent);
  color: var(--warning);
  background: color-mix(in srgb, var(--warning) 10%, transparent);
}

.status-chip.error {
  border-color: var(--danger-border);
  color: var(--danger-fg);
  background: var(--danger-tint);
}

.config-card {
  margin-bottom: 14px;
}

.config-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 10px;
}

.config-head h3,
.list-head h3,
.detail-head h3,
.detail-empty h3 {
  margin: 0 0 3px;
  color: var(--text-1);
  font-size: 13px;
  font-weight: 650;
}

.state-line {
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  gap: 4px;
}

.task-meta {
  color: var(--text-3);
  font-size: 10.5px;
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
}

.policy-box {
  display: flex;
  flex-wrap: wrap;
  gap: 6px 10px;
  margin-bottom: 12px;
  padding: 9px 11px;
  border: 1px solid color-mix(in srgb, var(--accent) 28%, transparent);
  border-radius: var(--radius-md);
  color: var(--text-2);
  background: var(--accent-tint);
  font-size: 11.5px;
  line-height: 1.55;
}

.policy-box strong {
  color: var(--text-1);
}

.policy-box code {
  font-size: 10.5px;
}

.form-grid {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 10px 12px;
}

.topic-field {
  grid-column: span 2;
}

.error-text {
  color: var(--danger-fg);
}

.muted {
  margin: 0;
  color: var(--text-3);
  font-size: 12px;
  line-height: 1.55;
}

.memory-note {
  margin-top: 10px;
}

.error-inline {
  margin: 8px 0 0;
}

.action-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  margin-top: 12px;
  padding-top: 12px;
  border-top: 1px solid var(--border);
}

.stats-row {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  margin-top: 12px;
  padding-top: 10px;
  border-top: 1px solid var(--border);
}

.stat {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 88px;
  padding: 6px 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.stat-label {
  color: var(--text-3);
  font-size: 10.5px;
}

.stat strong {
  color: var(--text-1);
  font-size: 12px;
  font-weight: 600;
}

.consume-layout {
  display: grid;
  grid-template-columns: minmax(0, 1.25fr) minmax(360px, 0.85fr);
  gap: 14px;
  align-items: start;
}

.list-card,
.detail-card {
  min-width: 0;
}

.list-head,
.detail-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 10px;
  margin-bottom: 10px;
}

.list-actions,
.value-actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: flex-end;
  gap: 6px;
}

.filter-field {
  width: 120px;
  flex: 0 0 auto;
}

.filter-count {
  color: var(--text-3);
  font-size: 11px;
  white-space: nowrap;
}

.message-grid {
  display: grid;
  grid-template-columns: 126px 56px 64px minmax(70px, 0.9fr) minmax(100px, 1.5fr) minmax(70px, 1fr) 64px;
  gap: 8px;
  align-items: center;
}

.table-head {
  padding: 7px 10px;
  border: 1px solid var(--border);
  border-bottom: 0;
  border-radius: var(--radius-md) var(--radius-md) 0 0;
  color: var(--text-2);
  background: var(--bg-app);
  font-size: 11px;
  font-weight: 600;
  white-space: nowrap;
}

.message-list-wrap {
  position: relative;
  min-height: 520px;
  border: 1px solid var(--border);
  border-radius: 0 0 var(--radius-md) var(--radius-md);
  background: var(--bg-app);
  overflow: hidden;
}

.message-list {
  height: 520px;
  overflow: auto;
}

.virtual-spacer {
  position: relative;
  width: 100%;
}

.message-row {
  position: absolute;
  left: 0;
  right: 0;
  padding: 0 10px;
  border-bottom: 1px solid var(--border);
  color: var(--text-1);
  font-size: 11.5px;
  cursor: pointer;
  box-sizing: border-box;
}

.message-row:hover {
  background: var(--bg-hover);
}

.message-row.selected {
  background: var(--accent-tint);
}

.message-row:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: -2px;
}

.cell {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.ellipsis {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.nowrap {
  white-space: nowrap;
}

.mono {
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
}

.list-empty {
  display: flex;
  align-items: center;
  justify-content: center;
  height: 520px;
  padding: 24px;
  color: var(--text-3);
  font-size: 12.5px;
  line-height: 1.7;
  text-align: center;
}

.detail-empty {
  padding: 30px 8px;
  text-align: center;
}

.detail-empty h3 {
  margin-bottom: 6px;
}

.detail-meta {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 7px;
  margin: 0 0 12px;
}

.detail-meta > div {
  min-width: 0;
  padding: 7px 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.detail-meta dt {
  margin-bottom: 2px;
  color: var(--text-3);
  font-size: 10.5px;
}

.detail-meta dd {
  margin: 0;
  color: var(--text-1);
  font-size: 11.5px;
  line-height: 1.45;
  overflow-wrap: anywhere;
}

.detail-meta dd small {
  display: block;
  margin-top: 2px;
  color: var(--text-3);
  font-size: 10px;
}

.detail-block {
  margin-top: 12px;
  padding-top: 10px;
  border-top: 1px solid var(--border);
}

.detail-label {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  margin-bottom: 6px;
  color: var(--text-2);
  font-size: 12px;
  font-weight: 600;
}

.detail-pre {
  max-height: 240px;
  margin: 0;
  padding: 9px 10px;
  overflow: auto;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  color: var(--text-1);
  background: var(--bg-app);
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: 11.5px;
  line-height: 1.55;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.value-pre {
  max-height: 340px;
}

.json-hint {
  margin: 0 0 6px;
  color: var(--text-3);
  font-size: 11px;
  line-height: 1.5;
}

.headers-list {
  display: flex;
  flex-direction: column;
  gap: 4px;
  max-height: 180px;
  overflow: auto;
}

.header-item {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  align-items: baseline;
  padding: 5px 7px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
  color: var(--text-1);
  font-size: 11.5px;
  line-height: 1.5;
  overflow-wrap: anywhere;
}

.header-item code {
  color: var(--accent);
  font-size: 10.5px;
}

.segmented {
  display: inline-flex;
  padding: 3px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.segment {
  padding: 5px 9px;
  border: 0;
  border-radius: var(--radius);
  color: var(--text-2);
  background: transparent;
  font: inherit;
  font-size: 11.5px;
  cursor: pointer;
}

.segment:hover {
  color: var(--text-1);
  background: var(--bg-hover);
}

.segment.active {
  color: var(--accent);
  background: var(--accent-tint);
}

code {
  padding: 1px 5px;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  font-size: 11px;
  overflow-wrap: anywhere;
}

.split-toggle {
  display: inline-flex;
  align-items: center;
  gap: 5px;
}

.consume.split-pane .consume-layout {
  grid-template-columns: 1fr;
}

.consume.split-pane .form-grid {
  grid-template-columns: repeat(2, minmax(0, 1fr));
}

.consume.split-pane .message-grid {
  grid-template-columns: 92px 44px 56px minmax(60px, 0.8fr) minmax(100px, 1.5fr);
  gap: 6px;
}

.consume.split-pane .message-grid > :nth-child(6),
.consume.split-pane .message-grid > :nth-child(7) {
  display: none;
}

.produced-banner {
  display: flex;
  align-items: center;
  gap: 6px;
  margin: 0 0 8px;
  padding: 6px 9px;
  border: 1px solid color-mix(in srgb, var(--success) 35%, transparent);
  border-radius: var(--radius-md);
  color: var(--success);
  background: color-mix(in srgb, var(--success) 10%, transparent);
  font-size: 11px;
  overflow-wrap: anywhere;
}

.produced-banner-dot {
  width: 6px;
  height: 6px;
  flex: 0 0 auto;
  border-radius: 50%;
  background: var(--success);
}

.produced-mark {
  display: inline-block;
  margin-right: 4px;
  padding: 0 4px;
  border-radius: var(--radius-sm);
  color: var(--success);
  background: color-mix(in srgb, var(--success) 16%, transparent);
  font-size: 9px;
  line-height: 13px;
  vertical-align: 1px;
}

.message-row.highlighted {
  background: color-mix(in srgb, var(--success) 15%, transparent);
  box-shadow: inset 3px 0 0 var(--success);
  animation: produced-flash 1.1s ease-out;
}

@keyframes produced-flash {
  from {
    background: color-mix(in srgb, var(--success) 34%, transparent);
  }
  to {
    background: color-mix(in srgb, var(--success) 15%, transparent);
  }
}

@media (max-width: 1200px) {
  .form-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .consume-layout {
    grid-template-columns: 1fr;
  }
}

@media (max-width: 760px) {
  .toolbar,
  .config-head,
  .list-head,
  .detail-head {
    flex-wrap: wrap;
  }

  .cluster-select {
    width: 100%;
  }

  .cluster-select .input {
    min-width: 0;
    flex: 1 1 auto;
  }

  .form-grid {
    grid-template-columns: 1fr;
  }

  .topic-field {
    grid-column: auto;
  }

  .state-line {
    align-items: flex-start;
  }

  .message-grid {
    grid-template-columns: 112px 44px 54px minmax(60px, 0.8fr) minmax(90px, 1.4fr) minmax(60px, 0.9fr) 58px;
    gap: 6px;
  }

  .detail-meta {
    grid-template-columns: 1fr;
  }
}
</style>


<style scoped>
.task-strip {
  position: sticky;
  top: 0;
  z-index: 6;
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  margin-bottom: 12px;
  padding: 8px 11px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  color: var(--text-2);
  background: var(--bg-panel);
  box-shadow: 0 2px 10px rgba(0, 0, 0, 0.12);
  font-size: 11.5px;
}

.task-strip.ok {
  border-color: color-mix(in srgb, var(--success) 35%, transparent);
}

.task-strip.warn {
  border-color: color-mix(in srgb, var(--warning) 40%, transparent);
}

.task-strip.error {
  border-color: var(--danger-border);
}

.task-strip-dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--text-3);
}

.task-strip.ok .task-strip-dot {
  background: var(--success);
}

.task-strip.warn .task-strip-dot {
  background: var(--warning);
}

.task-strip.error .task-strip-dot {
  background: var(--danger);
}

.task-strip strong {
  color: var(--text-1);
  font-size: 12px;
}

.task-strip-topic {
  max-width: 240px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text-1);
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
}

.task-strip-meta {
  color: var(--text-3);
  white-space: nowrap;
}

.detail-head-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  justify-content: flex-end;
}

.detail-backdrop {
  position: fixed;
  inset: 0;
  z-index: 35;
  background: rgba(4, 5, 12, 0.5);
}

.detail-card.expanded {
  position: fixed;
  inset: 24px;
  z-index: 40;
  width: min(1100px, calc(100vw - 48px));
  max-height: calc(100vh - 48px);
  margin: auto;
  overflow: auto;
  box-shadow: 0 24px 70px rgba(0, 0, 0, 0.4);
}

.detail-card.expanded .detail-pre,
.detail-card.expanded .value-pre {
  max-height: 56vh;
}
</style>
