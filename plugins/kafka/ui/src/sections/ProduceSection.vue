<script setup lang="ts">
import { computed, onMounted, onUnmounted, reactive, ref, watch } from 'vue'
import EmptyPanel from '../components/EmptyPanel.vue'
import JsonCodeEditor from '../components/JsonCodeEditor.vue'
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
  messageTemplates,
  loadTemplates,
  saveTemplates,
  templateState,
  type MessageTemplate,
} from '../messageTemplates'
import {
  messageFormatLabel,
  messageSizeLabel,
  produceMessage,
  type MessageFormat,
  type ProduceHeader,
  type ProduceInput,
  type ProduceResult,
} from '../produce'
import { listTopics, type TopicSummary } from '../topics'
import { askConfirm } from '../confirm'
import { produceDraft, produceDraftSeq } from '../workbenchDraft'
import { publishProducedMessage } from '../splitLink'
import { recordProduceActivity } from '../activity'
import {
  MAX_IMPORT_FILE_BYTES,
  MAX_IMPORT_MESSAGES,
  batchItemToProduceInput,
  makeBatchItemId,
  moveBatchItem,
  parseBatchImport,
  summarizeBatchItems,
  updateBatchItem,
  type BatchMessageItem,
} from '../batchImport'
import {
  MAX_BATCH_SEND_COUNT,
  MAX_RATE_PER_SEC,
  deliveryStateForResult,
  effectiveDelayMs,
  mergeBatchRecords,
  selectRetryableItemIds,
  summarizeBatchDelivery,
  type BatchDeliveryRecord,
} from '../produceBatch'
import {
  TEMPLATE_CATEGORY_MAX_LEN,
  duplicateTemplate,
  filterTemplates,
  templateCategories,
  templateCategoryLabel,
  withRecentUse,
} from '../templateCatalog'
import {
  REPLAY_SOURCE_LABEL,
  REPLAY_WARNING,
  clearReplayDraft,
  loadReplayRecords,
  recordReplayOutcome,
  replayDraft,
  replayPreviewText,
  replayRecordsForConnection,
  type ReplayDraft,
} from '../messageReplay'

defineOptions({ name: 'ProduceSection' })

const props = defineProps<{
  workbench?: boolean
  initialTopic?: string
  splitPane?: boolean
}>()

const emit = defineEmits<{
  (event: 'topic-change', topic: string): void
  (event: 'toggle-split'): void
}>()

interface FormSnapshot {
  topic: string
  format: MessageFormat
  key: string
  value: string
  headers: ProduceHeader[]
  partition: number | null
  timeout_ms: number
  keyBytes: number
  valueBytes: number
  headerBytes: number
  messageBytes: number
}

interface SendRecord {
  id: number
  item_id?: string
  at: number
  success: boolean
  topic: string
  format: MessageFormat
  key: string
  partition?: number | null
  offset?: number | null
  timestamp_ms?: number | null
  message_bytes: number
  key_bytes: number
  value_bytes: number
  header_count: number
  error?: string
  error_code?: string
  duration_ms: number
}

const FORMATS: { value: MessageFormat; label: string }[] = [
  { value: 'json', label: 'JSON' },
  { value: 'text', label: 'Text' },
  { value: 'raw', label: 'Raw' },
]

// 表单草稿来自独立 store：分屏 / Tab 切换或组件重建后仍保留编辑内容。
const form = reactive({
  topic: produceDraft.topic,
  format: produceDraft.format as MessageFormat,
  key: produceDraft.key,
  value: produceDraft.value,
  partition: produceDraft.partition,
  timeout_ms: produceDraft.timeout_ms,
})
const headers = ref<ProduceHeader[]>(
  produceDraft.headers.map((header) => ({ key: header.key, value: header.value })),
)

function syncDraft(): void {
  produceDraft.topic = form.topic
  produceDraft.format = form.format
  produceDraft.key = form.key
  produceDraft.value = form.value
  produceDraft.partition = form.partition
  produceDraft.timeout_ms = Number(form.timeout_ms) || 10_000
  produceDraft.headers = headers.value.map((header) => ({ key: header.key, value: header.value }))
}

watch(form, syncDraft, { deep: true })
watch(headers, syncDraft, { deep: true })
const formError = ref('')

const topicOptions = ref<TopicSummary[]>([])
const topicsLoading = ref(false)
const topicsError = ref('')

const selectedTemplateId = ref('')
const templateName = ref('')
const templateError = ref('')

const notice = ref('')
let noticeTimer: number | undefined

const sendBusy = ref(false)
const batchSending = ref(false)
const batchCancelRequested = ref(false)
const batchCount = ref(3)
const batchIntervalMs = ref(0)
const batchProgress = reactive({ sent: 0, total: 0, success: 0, failed: 0 })
const results = ref<SendRecord[]>([])
const lastResult = ref<SendRecord | null>(null)

let resultSeq = 0
let topicsSeq = 0
let batchDeliverySeq = 0
const encoder = new TextEncoder()

type ProduceMode = 'single' | 'batch'
const produceMode = ref<ProduceMode>('single')

// 模板目录：分类 / 搜索 / 复制 / 最近使用
const templateQuery = ref('')
const templateCategoryFilter = ref('all')
const templateFormatFilter = ref<'all' | MessageFormat>('all')
const templateCategoryDraft = ref('')
const templateCatalogOpen = ref(false)
const visibleTemplates = computed(() =>
  filterTemplates(messageTemplates.value, {
    query: templateQuery.value,
    category: templateCategoryFilter.value,
    format: templateFormatFilter.value,
  }),
)
const templateCategoryOptions = computed(() => templateCategories(messageTemplates.value))

// 批量导入与发送
const BATCH_PAGE_SIZE = 50
const batchItems = ref<BatchMessageItem[]>([])
const batchPage = ref(1)
const batchImportError = ref('')
const batchImportNotice = ref('')
const editingItemId = ref('')
const editingItem = ref<BatchMessageItem | null>(null)
const batchSendCount = ref(0)
const batchSendIntervalMs = ref(0)
const batchSendRatePerSec = ref(0)
const batchRunBusy = ref(false)
const batchRunCancelRequested = ref(false)
const batchRunProgress = reactive({ sent: 0, total: 0, success: 0, failed: 0, uncertain: 0 })
const batchRecords = ref<BatchDeliveryRecord[]>([])

const isConnected = computed(() => activeConnection.value?.runtime?.state === 'connected')
const connectionState = computed(() => activeConnection.value?.runtime?.state ?? 'disconnected')
const producerTopics = computed(() => topicOptions.value.filter((topic) => !topic.internal))
const canSend = computed(
  () => isConnected.value && !sendBusy.value && !batchSending.value && !batchRunBusy.value,
)
const batchSummary = computed(() => summarizeBatchItems(batchItems.value))
const batchPageCount = computed(() =>
  Math.max(1, Math.ceil(batchItems.value.length / BATCH_PAGE_SIZE)),
)
const batchPageItems = computed(() => {
  const start = (batchPage.value - 1) * BATCH_PAGE_SIZE
  return batchItems.value.slice(start, start + BATCH_PAGE_SIZE)
})
const batchDeliveryStats = computed(() =>
  summarizeBatchDelivery(
    batchItems.value.map((item) => item.id),
    batchRecords.value,
  ),
)
const batchRecordByItem = computed(() => {
  const map = new Map<string, BatchDeliveryRecord>()
  for (const record of batchRecords.value) map.set(record.itemId, record)
  return map
})
const batchEffectiveDelay = computed(() =>
  effectiveDelayMs(batchSendIntervalMs.value, batchSendRatePerSec.value),
)
const retryableIds = computed(() => selectRetryableItemIds(batchRecords.value))
const canStartBatchSend = computed(
  () => isConnected.value && !batchRunBusy.value && batchItems.value.length > 0,
)
const replayContext = ref<ReplayDraft | null>(null)
const replayWarningText = REPLAY_WARNING
const replaySourceOrigin = REPLAY_SOURCE_LABEL
const replayPreview = computed(() => {
  const ctx = replayContext.value
  if (!ctx) return ''
  const current: ReplayDraft = {
    ...ctx,
    targetTopic: form.topic,
    format: form.format,
    key: form.key,
    value: form.value,
    headers: headers.value.map((header) => ({ ...header })),
    useOriginalPartition:
      form.partition !== '' && Number(form.partition) === ctx.source.partition,
  }
  return replayPreviewText(current)
})
const replayHistory = computed(() =>
  replayRecordsForConnection(activeConnectionId.value ?? '').slice(0, 20),
)

const jsonValidation = computed<{ ok: boolean; message: string }>(() => {
  if (form.format !== 'json') return { ok: true, message: '' }
  if (!form.value.trim()) return { ok: false, message: 'JSON Value 不能为空' }
  try {
    const parsed = JSON.parse(form.value)
    const kind = Array.isArray(parsed) ? 'Array' : typeof parsed
    return { ok: true, message: `JSON 有效（${kind}）` }
  } catch (err) {
    return {
      ok: false,
      message: `JSON 无效：${err instanceof Error ? err.message : String(err)}`,
    }
  }
})

const previewJson = computed(() => {
  const partitionResult = parsePartition(form.partition)
  let valuePreview: unknown = form.value
  if (form.format === 'json' && jsonValidation.value.ok) {
    try {
      valuePreview = JSON.parse(form.value)
    } catch {
      valuePreview = form.value
    }
  }
  const serialized =
    typeof valuePreview === 'string' ? valuePreview : JSON.stringify(valuePreview)
  if (serialized.length > 2000) {
    valuePreview = `${serialized.slice(0, 2000)}…（已截断，共 ${serialized.length} 字符）`
  }
  const keyBytes = byteLength(form.key)
  const valueBytes = byteLength(form.value)
  const headerBytes = headers.value.reduce(
    (sum, header) => sum + byteLength(header.key) + byteLength(header.value),
    0,
  )
  return JSON.stringify(
    {
      cluster: activeConnection.value?.name ?? null,
      connection_id: activeConnectionId.value || null,
      topic: form.topic || null,
      partition: partitionResult.value === null ? 'auto (-1)' : partitionResult.value,
      format: form.format,
      key: form.key || null,
      key_bytes: keyBytes,
      value: valuePreview,
      value_bytes: valueBytes,
      value_valid: form.format === 'json' ? jsonValidation.value.ok : true,
      headers: headers.value.map((header) => ({
        key: header.key,
        value: header.value,
      })),
      header_count: headers.value.length,
      message_bytes: keyBytes + valueBytes + headerBytes,
      timeout_ms: Number(form.timeout_ms),
    },
    null,
    2,
  )
})

function byteLength(value: string): number {
  return encoder.encode(value).length
}

function setNotice(message: string): void {
  notice.value = message
  if (noticeTimer) window.clearTimeout(noticeTimer)
  noticeTimer = window.setTimeout(() => {
    notice.value = ''
  }, 5000)
}

function statusLabel(state: string): string {
  if (state === 'connected') return '已连接'
  if (state === 'error') return '连接失败'
  return '未连接'
}

function parsePartition(raw: string): { value: number | null; error: string } {
  const text = raw.trim()
  if (!text || text === '-1') return { value: null, error: '' }
  if (!/^\d+$/.test(text)) {
    return {
      value: null,
      error: 'Partition 必须为 >= 0 的整数，或留空 / -1 表示自动分配',
    }
  }
  const value = Number(text)
  if (!Number.isSafeInteger(value) || value < 0) {
    return { value: null, error: 'Partition 超出有效范围' }
  }
  return { value, error: '' }
}

function validateForm(): string {
  if (!isConnected.value) return '请先连接 Kafka 集群'
  if (!activeConnectionId.value) return '请选择 Kafka 集群'
  if (!form.topic) return '请选择 Topic'
  if (!form.value.length) return '请填写消息 Value'
  if (form.format === 'json' && !jsonValidation.value.ok) return jsonValidation.value.message
  const partition = parsePartition(form.partition)
  if (partition.error) return partition.error
  for (const header of headers.value) {
    if (!header.key.trim()) return 'Header 名称不能为空；不需要的 Header 请删除'
  }
  const timeout = Number(form.timeout_ms)
  if (!Number.isInteger(timeout) || timeout < 1_000 || timeout > 25_000) {
    return '发送超时时间必须是 1000–25000 之间的整数毫秒'
  }
  return ''
}

function makeSnapshot(): { input: ProduceInput; snapshot: FormSnapshot } {
  const partition = parsePartition(form.partition).value
  const normalizedHeaders = headers.value.map((header) => ({
    key: header.key.trim(),
    value: header.value,
  }))
  const keyBytes = byteLength(form.key)
  const valueBytes = byteLength(form.value)
  const headerBytes = normalizedHeaders.reduce(
    (sum, header) => sum + byteLength(header.key) + byteLength(header.value),
    0,
  )
  return {
    input: {
      connection_id: activeConnectionId.value,
      topic: form.topic,
      key: form.key || null,
      value: form.value,
      value_format: form.format,
      headers: normalizedHeaders,
      partition,
      timeout_ms: Number(form.timeout_ms),
    },
    snapshot: {
      topic: form.topic,
      format: form.format,
      key: form.key,
      value: form.value,
      headers: normalizedHeaders,
      partition,
      timeout_ms: Number(form.timeout_ms),
      keyBytes,
      valueBytes,
      headerBytes,
      messageBytes: keyBytes + valueBytes + headerBytes,
    },
  }
}

function successRecord(
  result: ProduceResult,
  snapshot: FormSnapshot,
  durationMs: number,
  itemId?: string,
): SendRecord {
  return {
    id: ++resultSeq,
    item_id: itemId,
    at: Date.now(),
    success: true,
    topic: result.topic,
    format: snapshot.format,
    key: result.key ?? '',
    partition: result.partition,
    offset: result.offset,
    timestamp_ms: result.timestamp_ms ?? null,
    message_bytes: result.message_bytes,
    key_bytes: result.key_bytes,
    value_bytes: result.value_bytes,
    header_count: result.header_count,
    duration_ms: durationMs,
  }
}

function errorRecord(
  err: unknown,
  snapshot: FormSnapshot,
  durationMs: number,
  itemId?: string,
): SendRecord {
  return {
    id: ++resultSeq,
    item_id: itemId,
    at: Date.now(),
    success: false,
    topic: snapshot.topic,
    format: snapshot.format,
    key: snapshot.key,
    partition: snapshot.partition,
    offset: null,
    timestamp_ms: null,
    message_bytes: snapshot.messageBytes,
    key_bytes: snapshot.keyBytes,
    value_bytes: snapshot.valueBytes,
    header_count: snapshot.headers.length,
    error: err instanceof Error ? err.message : String(err),
    error_code: connectionErrorCode(err),
    duration_ms: durationMs,
  }
}

function addRecord(record: SendRecord): void {
  results.value.unshift(record)
  if (results.value.length > 100) results.value.splice(100)
  lastResult.value = record
  recordProduceActivity(activeConnectionId.value, {
    id: `${record.id}-${record.at}`,
    at: record.at,
    success: record.success,
    topic: record.topic,
    format: record.format,
    partition: record.partition ?? null,
    offset: record.offset ?? null,
    message_bytes: record.message_bytes,
    duration_ms: record.duration_ms,
    error: record.error,
    error_code: record.error_code,
  })
}

async function sendOnce(
  input: ProduceInput,
  snapshot: FormSnapshot,
  itemId?: string,
): Promise<SendRecord> {
  const started = performance.now()
  try {
    const result = await produceMessage(input)
    const record = successRecord(result, snapshot, Math.round(performance.now() - started), itemId)
    addRecord(record)
    publishProducedMessage({
      topic: record.topic,
      partition: record.partition,
      offset: record.offset,
      key: record.key,
      timestampMs: record.timestamp_ms ?? record.at,
    })
    return record
  } catch (err) {
    const record = errorRecord(err, snapshot, Math.round(performance.now() - started), itemId)
    addRecord(record)
    return record
  }
}

async function sendSingle(): Promise<void> {
  if (sendBusy.value || batchSending.value) return
  formError.value = validateForm()
  if (formError.value) return
  const { input, snapshot } = makeSnapshot()
  const context = replayContext.value
  sendBusy.value = true
  try {
    const record = await sendOnce(input, snapshot)
    if (context) {
      recordReplayOutcome(
        context,
        {
          success: record.success,
          topic: record.topic,
          partition: record.partition ?? null,
          offset: record.offset ?? null,
          target_partition: input.partition ?? null,
          error: record.error,
          error_code: record.error_code,
          duration_ms: record.duration_ms,
        },
        activeConnection.value?.name ?? '',
      )
      clearReplayDraft()
      replayContext.value = null
    }
    if (record.success) {
      setNotice(
        context
          ? `回放已重新生产消息：${record.topic} / Partition ${record.partition} / Offset ${record.offset}（原消息未修改，可能产生重复消费）`
          : `发送成功：${record.topic} / Partition ${record.partition} / Offset ${record.offset}`,
      )
    } else {
      setNotice(`发送失败：${record.error ?? '未知错误'}`)
    }
  } finally {
    sendBusy.value = false
  }
}

function confirmReplaySend(): void {
  if (!replayContext.value) return
  const source = replayContext.value.source
  askConfirm({
    title: '确认消息回放（重新生产）',
    message: `将把 ${source.topic} P${source.partition} O${source.offset} 的 Key / Value / Headers 重新生产到目标 Topic「${form.topic}」${form.partition !== '' ? `的指定 Partition ${form.partition}` : '（由 Kafka 自动分配 Partition）'}。`,
    detail: `${REPLAY_WARNING}\n\n发送前完整预览：\n${replayPreview.value}`,
    confirmLabel: '确认回放发送',
    danger: true,
    action: () => {
      void sendSingle()
    },
  })
}

function cancelReplay(): void {
  clearReplayDraft()
  replayContext.value = null
  setNotice('已取消消息回放，编辑器内容已保留，可继续手动修改后再发送。')
}

async function waitInterruptible(ms: number): Promise<void> {
  const deadline = Date.now() + ms
  while (Date.now() < deadline && !batchCancelRequested.value) {
    const remaining = deadline - Date.now()
    await new Promise((resolve) => window.setTimeout(resolve, Math.min(100, remaining)))
  }
}

async function sendBatch(): Promise<void> {
  if (sendBusy.value || batchSending.value) return
  formError.value = validateForm()
  if (formError.value) return
  const count = Number(batchCount.value)
  if (!Number.isInteger(count) || count < 1 || count > 100) {
    formError.value = '连续发送条数必须是 1–100 的整数'
    return
  }
  const interval = Number(batchIntervalMs.value)
  if (!Number.isInteger(interval) || interval < 0 || interval > 5_000) {
    formError.value = '连续发送间隔必须是 0–5000 的整数毫秒'
    return
  }
  const { input, snapshot } = makeSnapshot()
  batchSending.value = true
  sendBusy.value = true
  batchCancelRequested.value = false
  batchProgress.sent = 0
  batchProgress.total = count
  batchProgress.success = 0
  batchProgress.failed = 0
  try {
    for (let index = 0; index < count; index += 1) {
      if (batchCancelRequested.value) break
      const record = await sendOnce(input, snapshot)
      batchProgress.sent += 1
      if (record.success) batchProgress.success += 1
      else batchProgress.failed += 1
      if (index < count - 1 && interval > 0) await waitInterruptible(interval)
    }
    if (batchCancelRequested.value) {
      setNotice(
        `连续发送已停止：已发送 ${batchProgress.sent}/${count} 条，成功 ${batchProgress.success}，失败 ${batchProgress.failed}`,
      )
    } else {
      setNotice(
        `连续发送完成：${batchProgress.success} 条成功，${batchProgress.failed} 条失败`,
      )
    }
  } finally {
    batchSending.value = false
    sendBusy.value = false
    batchCancelRequested.value = false
  }
}

function stopBatch(): void {
  if (!batchSending.value) return
  batchCancelRequested.value = true
  setNotice('正在停止连续发送（等待当前消息确认，或受发送超时约束）…')
}

function itemSnapshot(item: BatchMessageItem): FormSnapshot {
  const keyBytes = byteLength(item.key)
  const valueBytes = byteLength(item.value)
  const normalizedHeaders = item.headers.map((header) => ({
    key: header.key.trim(),
    value: header.value,
  }))
  const headerBytes = normalizedHeaders.reduce(
    (sum, header) => sum + byteLength(header.key) + byteLength(header.value),
    0,
  )
  return {
    topic: item.topic,
    format: item.format,
    key: item.key,
    value: item.value,
    headers: normalizedHeaders,
    partition: item.partition,
    timeout_ms: item.timeout_ms,
    keyBytes,
    valueBytes,
    headerBytes,
    messageBytes: keyBytes + valueBytes + headerBytes,
  }
}

async function onBatchFileChange(event: Event): Promise<void> {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  input.value = ''
  if (!file) return
  batchImportError.value = ''
  batchImportNotice.value = ''
  if (file.size > MAX_IMPORT_FILE_BYTES) {
    batchImportError.value = `文件超过 ${(MAX_IMPORT_FILE_BYTES / 1024 / 1024).toFixed(0)} MiB 上限，请拆分后再导入`
    return
  }
  const room = MAX_IMPORT_MESSAGES - batchItems.value.length
  if (room <= 0) {
    batchImportError.value = `单次批量导入最多 ${MAX_IMPORT_MESSAGES} 条，请先清空或删除部分消息`
    return
  }
  try {
    const text = await file.text()
    const parsed = parseBatchImport(text, file.name, form.topic)
    const accepted = parsed.items.slice(0, room)
    if (!accepted.length) {
      batchImportError.value = parsed.errors.join('；') || '未解析到可导入的消息'
      return
    }
    batchItems.value = [...batchItems.value, ...accepted]
    batchPage.value = 1
    const skipped = parsed.omitted + (parsed.items.length - accepted.length)
    const parts = [`已导入 ${accepted.length} 条消息`]
    if (skipped > 0) parts.push(`跳过 ${skipped} 条（超限或格式错误）`)
    if (parsed.errors.length) parts.push(parsed.errors[0])
    batchImportNotice.value = parts.join('；')
    batchImportError.value = parsed.errors.slice(0, 3).join('；')
  } catch (err) {
    batchImportError.value = `读取文件失败：${err instanceof Error ? err.message : String(err)}`
  }
}

function addCurrentFormToBatch(): void {
  batchImportError.value = ''
  batchImportNotice.value = ''
  if (!form.value.length) {
    batchImportError.value = '请填写消息 Value'
    return
  }
  if (form.format === 'json' && !jsonValidation.value.ok) {
    batchImportError.value = jsonValidation.value.message
    return
  }
  const partition = parsePartition(form.partition)
  if (partition.error) {
    batchImportError.value = partition.error
    return
  }
  for (const header of headers.value) {
    if (!header.key.trim()) {
      batchImportError.value = 'Header 名称不能为空；不需要的 Header 请删除'
      return
    }
  }
  if (batchItems.value.length >= MAX_IMPORT_MESSAGES) {
    batchImportError.value = `单次批量导入最多 ${MAX_IMPORT_MESSAGES} 条`
    return
  }
  const item: BatchMessageItem = {
    id: makeBatchItemId(),
    topic: form.topic,
    key: form.key,
    value: form.value,
    format: form.format,
    headers: headers.value.map((header) => ({ key: header.key.trim(), value: header.value })),
    partition: partition.value,
    timeout_ms: Number(form.timeout_ms) || 10_000,
  }
  batchItems.value = [...batchItems.value, item]
  batchPage.value = batchPageCount.value
  batchImportNotice.value = `已将当前消息加入批量列表（共 ${batchItems.value.length} 条）`
}

function startEditItem(item: BatchMessageItem): void {
  editingItemId.value = item.id
  editingItem.value = { ...item, headers: item.headers.map((header) => ({ ...header })) }
  batchImportError.value = ''
}

function cancelEditItem(): void {
  editingItemId.value = ''
  editingItem.value = null
  batchImportError.value = ''
}

function saveEditItem(): void {
  const draft = editingItem.value
  if (!draft) return
  const topic = draft.topic.trim()
  if (!topic) {
    batchImportError.value = 'Topic 不能为空'
    return
  }
  if (!draft.value.length) {
    batchImportError.value = '消息 Value 不能为空'
    return
  }
  if (draft.format === 'json') {
    try {
      JSON.parse(draft.value)
    } catch (err) {
      batchImportError.value = `JSON 无效：${err instanceof Error ? err.message : String(err)}`
      return
    }
  }
  const partition = parsePartition(draft.partition === null ? '' : String(draft.partition))
  if (partition.error) {
    batchImportError.value = partition.error
    return
  }
  const next: BatchMessageItem = {
    ...draft,
    topic,
    partition: partition.value,
    headers: draft.headers
      .map((header) => ({ key: header.key.trim(), value: header.value }))
      .filter((header) => header.key),
    timeout_ms: Number(draft.timeout_ms) || 10_000,
  }
  batchItems.value = updateBatchItem(batchItems.value, next.id, next)
  cancelEditItem()
}

function moveItemAt(globalIndex: number, delta: number): void {
  const next = moveBatchItem(batchItems.value, globalIndex, globalIndex + delta)
  if (next !== batchItems.value) batchItems.value = next
}

function removeBatchItem(id: string): void {
  batchItems.value = batchItems.value.filter((item) => item.id !== id)
  if (editingItemId.value === id) cancelEditItem()
  if (batchPage.value > batchPageCount.value) batchPage.value = batchPageCount.value
}

function clearBatchItems(): void {
  askConfirm({
    title: '清空批量消息列表',
    message: '仅清空待发送的预览列表与本次批量发送结果，不会影响已发送成功的 Kafka 消息。',
    confirmLabel: '清空列表',
    danger: true,
    action: () => {
      batchItems.value = []
      batchRecords.value = []
      batchPage.value = 1
      cancelEditItem()
      batchRunProgress.sent = 0
      batchRunProgress.total = 0
      batchRunProgress.success = 0
      batchRunProgress.failed = 0
      batchRunProgress.uncertain = 0
      batchImportNotice.value = ''
      setNotice('已清空批量消息列表')
    },
  })
}

async function sendBatchTargets(ids: string[], ignoreCountLimit = false): Promise<void> {
  if (batchRunBusy.value) return
  if (!isConnected.value || !activeConnectionId.value) {
    batchImportError.value = '请先连接 Kafka 集群'
    return
  }
  const wanted = new Set(ids)
  let targets = batchItems.value.filter((item) => wanted.has(item.id))
  if (!ignoreCountLimit && batchSendCount.value !== 0) {
    const count = Number(batchSendCount.value)
    if (!Number.isInteger(count) || count < 1 || count > MAX_BATCH_SEND_COUNT) {
      batchImportError.value = `批量发送条数必须是 1–${MAX_BATCH_SEND_COUNT}，或 0 表示全部`
      return
    }
    targets = targets.slice(0, count)
  }
  if (!targets.length) {
    batchImportError.value = '没有可发送的消息'
    return
  }
  const interval = Number(batchSendIntervalMs.value)
  if (!Number.isInteger(interval) || interval < 0 || interval > 5_000) {
    batchImportError.value = '发送间隔必须是 0–5000 的整数毫秒'
    return
  }
  const rate = Number(batchSendRatePerSec.value)
  if (!Number.isInteger(rate) || rate < 0 || rate > MAX_RATE_PER_SEC) {
    batchImportError.value = `速率限制必须是 0（不限速）或 1–${MAX_RATE_PER_SEC} 条/秒`
    return
  }
  const delay = effectiveDelayMs(interval, rate)
  const connectionId = activeConnectionId.value
  batchImportError.value = ''
  batchImportNotice.value = ''
  batchRunBusy.value = true
  batchRunCancelRequested.value = false
  batchRunProgress.sent = 0
  batchRunProgress.total = targets.length
  batchRunProgress.success = 0
  batchRunProgress.failed = 0
  batchRunProgress.uncertain = 0
  try {
    for (let index = 0; index < targets.length; index += 1) {
      if (batchRunCancelRequested.value) break
      const item = targets[index]
      const record = await sendOnce(
        batchItemToProduceInput(item, connectionId),
        itemSnapshot(item),
        item.id,
      )
      const state = deliveryStateForResult(record.success, record.error_code)
      const delivery: BatchDeliveryRecord = {
        itemId: item.id,
        seq: ++batchDeliverySeq,
        at: record.at,
        state,
        topic: record.topic,
        partition: record.partition ?? null,
        offset: record.offset ?? null,
        timestamp_ms: record.timestamp_ms ?? null,
        key: record.key,
        message_bytes: record.message_bytes,
        duration_ms: record.duration_ms,
        error: record.error,
        error_code: record.error_code,
      }
      batchRecords.value = mergeBatchRecords(batchRecords.value, [delivery])
      batchRunProgress.sent += 1
      if (state === 'success') batchRunProgress.success += 1
      else if (state === 'timeout_uncertain') batchRunProgress.uncertain += 1
      else batchRunProgress.failed += 1
      if (index < targets.length - 1 && delay > 0) await waitInterruptible(delay)
    }
    if (batchRunCancelRequested.value) {
      setNotice(
        `批量发送已停止：已处理 ${batchRunProgress.sent}/${targets.length} 条，成功 ${batchRunProgress.success}，失败 ${batchRunProgress.failed}，超时不确定 ${batchRunProgress.uncertain}；已发送的消息不可撤回`,
      )
    } else {
      setNotice(
        `批量发送完成：成功 ${batchRunProgress.success}，失败 ${batchRunProgress.failed}，超时不确定 ${batchRunProgress.uncertain}`,
      )
    }
  } finally {
    batchRunBusy.value = false
    batchRunCancelRequested.value = false
  }
}

function startBatchSend(): void {
  void sendBatchTargets(batchItems.value.map((item) => item.id))
}

function stopBatchRun(): void {
  if (!batchRunBusy.value) return
  batchRunCancelRequested.value = true
  setNotice('正在停止批量发送（等待当前消息确认，或受发送超时约束；已发送的消息不可撤回）…')
}

function retryBatchFailures(): void {
  const ids = retryableIds.value
  if (!ids.length) {
    setNotice('没有可重新发送的失败或超时消息')
    return
  }
  const uncertain = batchRecords.value.filter(
    (record) => ids.includes(record.itemId) && record.state === 'timeout_uncertain',
  ).length
  const run = () => {
    void sendBatchTargets(ids, true)
  }
  if (uncertain > 0) {
    askConfirm({
      title: '重新发送失败 / 超时消息',
      message: `共 ${ids.length} 条需要重发，其中 ${uncertain} 条为发送超时：结果不确定，消息可能已写入 Kafka。重发可能产生重复消息；已发送的消息不可撤回。`,
      confirmLabel: '确认重发',
      danger: true,
      action: run,
    })
    return
  }
  run()
}

function batchStateLabel(state?: BatchDeliveryRecord['state']): string {
  if (state === 'success') return '成功'
  if (state === 'timeout_uncertain') return '超时不确定'
  if (state === 'failed') return '失败'
  return '待发送'
}

function batchStateClass(state?: BatchDeliveryRecord['state']): string {
  if (state === 'success') return 'ok'
  if (state === 'timeout_uncertain') return 'warn'
  if (state === 'failed') return 'error'
  return 'idle'
}

function formatJsonValue(): void {
  if (form.format !== 'json') return
  try {
    form.value = JSON.stringify(JSON.parse(form.value), null, 2)
    formError.value = ''
  } catch (err) {
    formError.value = `JSON 格式化失败：${err instanceof Error ? err.message : String(err)}`
  }
}

function addHeader(): void {
  headers.value.push({ key: '', value: '' })
}

function removeHeader(index: number): void {
  headers.value.splice(index, 1)
}

function messageLabel(template: MessageTemplate): string {
  const topic = template.topic ? ` · ${template.topic}` : ''
  return `${template.name}${topic}`
}

function onClusterChange(event: Event): void {
  selectActiveConnection((event.target as HTMLSelectElement).value)
}

function resetClusterState(): void {
  topicsSeq += 1
  topicOptions.value = []
  topicsError.value = ''
  topicsLoading.value = false
  form.topic = ''
  formError.value = ''
  lastResult.value = null
  results.value = []
  batchItems.value = []
  batchRecords.value = []
  batchPage.value = 1
  cancelEditItem()
  batchImportError.value = ''
  batchImportNotice.value = ''
  batchRunProgress.sent = 0
  batchRunProgress.total = 0
  batchRunProgress.success = 0
  batchRunProgress.failed = 0
  batchRunProgress.uncertain = 0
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
    } else if (!form.topic || !usable.some((topic) => topic.name === form.topic)) {
      form.topic = usable[0]?.name ?? ''
    }
  } catch (err) {
    if (seq !== topicsSeq) return
    topicsError.value = connectionErrorMessage(err)
    topicOptions.value = []
    form.topic = ''
  } finally {
    if (seq === topicsSeq) topicsLoading.value = false
  }
}

async function refreshConnectionAndTopics(): Promise<void> {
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
    if (!previous || previous[0] !== connectionId) resetClusterState()
    if (connectionId && state === 'connected') {
      void loadTopicsForConnection()
    } else {
      topicsSeq += 1
      topicOptions.value = []
      topicsError.value = ''
      topicsLoading.value = false
      form.topic = ''
    }
  },
  { immediate: true },
)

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

watch(produceDraftSeq, (seq) => {
  if (!seq) return
  produceMode.value = 'single'
  form.topic = produceDraft.topic
  form.format = produceDraft.format
  form.key = produceDraft.key
  form.value = produceDraft.value
  form.partition = produceDraft.partition
  form.timeout_ms = produceDraft.timeout_ms
  headers.value = produceDraft.headers.map((header) => ({ ...header }))
  formError.value = ''
  setNotice('已从消息详情复制到 Producer 编辑器：目标 Topic 与 Partition 需手动确认。')
})

watch(
  () => replayDraft.seq,
  (seq) => {
    if (!seq) {
      replayContext.value = null
      return
    }
    replayContext.value = {
      seq,
      source: {
        ...replayDraft.source,
        headers: (replayDraft.source.headers ?? []).map((header) => ({ ...header })),
      },
      targetTopic: replayDraft.targetTopic,
      useOriginalPartition: replayDraft.useOriginalPartition,
      format: replayDraft.format,
      key: replayDraft.key,
      value: replayDraft.value,
      headers: replayDraft.headers.map((header) => ({ ...header })),
    }
    produceMode.value = 'single'
    form.topic = replayDraft.targetTopic
    form.format = replayDraft.format
    form.key = replayDraft.key
    form.value = replayDraft.value
    form.partition = replayDraft.useOriginalPartition
      ? String(replayDraft.source.partition)
      : ''
    form.timeout_ms = 10_000
    headers.value = replayDraft.headers.map((header) => ({ ...header }))
    formError.value = ''
    setNotice('已载入消息回放草稿：请核对完整预览与风险提示后再确认发送。')
  },
  { immediate: true },
)

onMounted(() => {
  void loadTemplates()
  void loadReplayRecords()
  if (!activeConnection.value) void loadConnections({ silent: true })
})

onUnmounted(() => {
  if (noticeTimer) window.clearTimeout(noticeTimer)
  batchCancelRequested.value = true
  batchRunCancelRequested.value = true
})

function applyTemplate(template: MessageTemplate): void {
  form.format = template.format
  form.key = template.key
  form.value = template.value
  form.partition = template.partition
  form.timeout_ms = template.timeout_ms
  headers.value = template.headers.map((header) => ({ ...header }))
  templateName.value = template.name
  templateCategoryDraft.value = template.category ?? ''
  selectedTemplateId.value = template.id
  formError.value = ''
  let topicNotice = ''
  if (template.topic) {
    const exists = producerTopics.value.some((topic) => topic.name === template.topic)
    if (exists || topicsLoading.value) {
      form.topic = template.topic
    } else {
      topicNotice = `模板中的 Topic「${template.topic}」不在当前集群，已保留当前 Topic 选择`
    }
  }
  // 记录最近使用，方便「最近使用」筛选；失败不影响载入
  void saveTemplates(
    messageTemplates.value.map((item) =>
      item.id === template.id ? withRecentUse(item) : item,
    ),
  )
  setNotice(topicNotice || `已载入模板「${template.name}」`)
}

function onTemplateSelect(): void {
  const template = messageTemplates.value.find((item) => item.id === selectedTemplateId.value)
  if (!template) {
    templateName.value = ''
    templateCategoryDraft.value = ''
    return
  }
  applyTemplate(template)
}

async function copyTemplate(template: MessageTemplate): Promise<void> {
  templateError.value = ''
  const copy = duplicateTemplate(
    template,
    messageTemplates.value.map((item) => item.name),
  )
  const ok = await saveTemplates([...messageTemplates.value, copy])
  if (!ok) {
    templateError.value = templateState.error || '复制模板失败'
    return
  }
  selectedTemplateId.value = copy.id
  templateName.value = copy.name
  templateCategoryDraft.value = copy.category
  setNotice(`已复制模板「${copy.name}」`)
}

function templateCategoryText(category?: string): string {
  return templateCategoryLabel(category)
}

function templateUsedText(usedMs: number): string {
  return usedMs > 0 ? formatTimestamp(usedMs) : '未使用'
}

function newTemplateId(): string {
  if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
    return crypto.randomUUID()
  }
  return `tpl-${Date.now()}-${Math.random().toString(16).slice(2)}`
}

async function saveCurrentTemplate(): Promise<void> {
  templateError.value = ''
  const name = templateName.value.trim()
  if (!name) {
    templateError.value = '请填写模板名称'
    return
  }
  const existing = messageTemplates.value.find((item) => item.name === name)
  const timeout = Number(form.timeout_ms)
  const template: MessageTemplate = {
    id: existing?.id ?? newTemplateId(),
    name,
    topic: form.topic,
    format: form.format,
    key: form.key,
    value: form.value,
    headers: headers.value.map((header) => ({ ...header })),
    partition: form.partition,
    timeout_ms:
      Number.isFinite(timeout) && timeout >= 1000 && timeout <= 25000
        ? Math.round(timeout)
        : 10_000,
    saved_at_ms: Date.now(),
    category: templateCategoryDraft.value.trim().slice(0, TEMPLATE_CATEGORY_MAX_LEN),
    last_used_ms: existing?.last_used_ms ?? 0,
  }
  const next = existing
    ? messageTemplates.value.map((item) => (item.id === existing.id ? template : item))
    : [...messageTemplates.value, template]
  const ok = await saveTemplates(next)
  if (!ok) {
    templateError.value = templateState.error || '保存模板失败'
    return
  }
  selectedTemplateId.value = template.id
  setNotice(`模板「${template.name}」已保存`)
}

function requestDeleteTemplate(): void {
  templateError.value = ''
  const template = messageTemplates.value.find((item) => item.id === selectedTemplateId.value)
  if (!template) return
  askConfirm({
    title: `删除消息模板「${template.name}」`,
    message: '删除后该模板将从插件私有 KV 中移除；不会影响已发送的 Kafka 消息，也不会修改集群配置。',
    detail: template.topic ? `模板 Topic：${template.topic}` : '该模板未绑定 Topic。',
    confirmLabel: '删除模板',
    danger: true,
    action: async () => {
      const ok = await saveTemplates(
        messageTemplates.value.filter((item) => item.id !== template.id),
      )
      if (!ok) {
        templateError.value = templateState.error || '删除模板失败'
        throw new Error(templateError.value)
      }
      selectedTemplateId.value = ''
      templateName.value = ''
      templateCategoryDraft.value = ''
      setNotice(`模板「${template.name}」已删除`)
    },
  })
}

function timestampText(value?: number | null): string {
  if (value === null || value === undefined) return '—'
  return `${formatTimestamp(value)}（${value} ms）`
}

function recordErrorText(record: SendRecord): string {
  if (!record.error_code) return record.error ?? '未知错误'
  return `${record.error ?? '未知错误'}（${record.error_code}）`
}
</script>

<template>
  <section class="producer" :class="{ 'split-pane': splitPane }">
    <SectionHeader
      v-if="!splitPane"
      title="消息生产"
      description="选择真实 Kafka 集群与 Topic，编辑 Key / Value / Headers，异步发送并等待 Broker 确认；发送结果与历史仅来自真实 Producer。"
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
        icon="send"
        title="连接 Kafka 集群后发送消息"
        description="请先在 Kafka 集群页新建并连接 Kafka 集群，再回到消息生产页发送真实消息。"
        note="Producer 只使用真实 Kafka；未连接时不会显示模拟 Topic 或发送结果。"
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
          :disabled="topicsLoading"
          @click="refreshConnectionAndTopics"
        >
          {{ topicsLoading ? '刷新中…' : '刷新连接 / Topic' }}
        </button>
      </div>

      <EmptyPanel
        v-if="!isConnected"
        icon="send"
        title="当前集群尚未连接"
        :description="`集群「${activeConnection?.name ?? '未选择'}」当前状态：${statusLabel(connectionState)}。请先在 Kafka 集群页连接后再发送消息。`"
        note="发送消息需要真实 Kafka Producer；未连接时不会生成假发送结果。"
      />

      <div v-else class="producer-layout">
        <div class="producer-main">
          <div class="mode-bar card" role="tablist" aria-label="生产模式">
            <button
              class="mode-tab"
              :class="{ active: produceMode === 'single' }"
              type="button"
              role="tab"
              :aria-selected="produceMode === 'single'"
              @click="produceMode = 'single'"
            >
              单条 / 连续发送
            </button>
            <button
              class="mode-tab"
              :class="{ active: produceMode === 'batch' }"
              type="button"
              role="tab"
              :aria-selected="produceMode === 'batch'"
              @click="produceMode = 'batch'"
            >
              批量导入与发送
              <span v-if="batchItems.length" class="mode-count">{{ batchItems.length }}</span>
            </button>
            <span class="spacer"></span>
            <span class="muted">均通过真实 Delivery Report 确认结果</span>
          </div>

          <article v-if="replayContext" class="card replay-confirm-card">
            <div class="card-head">
              <div>
                <h3>消息回放确认（重新生产，不修改原消息）</h3>
                <p class="muted">
                  原始消息来源：{{ replaySourceOrigin }} ·
                  原始 Topic <code>{{ replayContext.source.topic }}</code> ·
                  原始 Partition {{ replayContext.source.partition }} ·
                  原始 Offset {{ replayContext.source.offset }}
                </p>
              </div>
              <button class="btn small" type="button" @click="cancelReplay">取消回放</button>
            </div>
            <p class="replay-warning">{{ replayWarningText }}</p>
            <div class="batch-import-bar">
              <span class="tag">目标 Topic：<code>{{ form.topic || '未选择' }}</code></span>
              <span class="tag">
                目标 Partition：{{ form.partition === '' ? '自动（Kafka 分配）' : form.partition }}
              </span>
              <span class="tag">保留原始 Key / Value / Headers</span>
            </div>
            <h4 class="replay-preview-title">发送前完整预览</h4>
            <pre class="preview-block replay-preview-block">{{ replayPreview }}</pre>
          </article>

          <article v-if="produceMode === 'single'" class="card">
            <div class="card-head">
              <div>
                <h3>消息内容</h3>
                <p class="muted">Key 与 Value 分开编辑；JSON 支持高亮、格式化与实时校验。</p>
              </div>
            </div>
            <div class="template-toolbar">
              <div class="template-bar">
                <select
                  v-model="selectedTemplateId"
                  class="input template-select"
                  aria-label="选择消息模板"
                  @change="onTemplateSelect"
                >
                  <option value="">选择消息模板</option>
                  <option
                    v-for="template in visibleTemplates"
                    :key="template.id"
                    :value="template.id"
                  >
                    {{ messageLabel(template) }}
                  </option>
                </select>
                <input
                  v-model="templateName"
                  class="input template-name"
                  type="text"
                  autocomplete="off"
                  placeholder="模板名称"
                  aria-label="模板名称"
                />
                <input
                  v-model="templateCategoryDraft"
                  class="input template-category"
                  type="text"
                  autocomplete="off"
                  :maxlength="TEMPLATE_CATEGORY_MAX_LEN"
                  list="template-category-options"
                  placeholder="分类（可选）"
                  aria-label="模板分类"
                />
                <datalist id="template-category-options">
                  <option v-for="category in templateCategoryOptions" :key="category" :value="category" />
                </datalist>
                <button
                  class="btn small"
                  type="button"
                  :disabled="templateState.saving"
                  @click="saveCurrentTemplate"
                >
                  保存模板
                </button>
                <button
                  class="btn small"
                  type="button"
                  :disabled="!selectedTemplateId || templateState.saving"
                  @click="requestDeleteTemplate"
                >
                  删除
                </button>
                <button
                  class="btn small"
                  type="button"
                  :disabled="!selectedTemplateId || templateState.saving"
                  @click="() => {
                    const item = messageTemplates.find((t) => t.id === selectedTemplateId)
                    if (item) void copyTemplate(item)
                  }"
                >
                  复制
                </button>
                <button
                  class="btn small"
                  type="button"
                  :aria-expanded="templateCatalogOpen"
                  @click="templateCatalogOpen = !templateCatalogOpen"
                >
                  {{ templateCatalogOpen ? '收起模板目录' : `模板目录（${messageTemplates.length}）` }}
                </button>
              </div>
              <div v-if="templateCatalogOpen" class="template-catalog">
                <div class="catalog-filters">
                  <input
                    v-model="templateQuery"
                    class="input catalog-search"
                    type="search"
                    autocomplete="off"
                    placeholder="搜索模板名称 / Topic / Key / Value / 分类"
                    aria-label="搜索模板"
                  />
                  <select
                    v-model="templateCategoryFilter"
                    class="input catalog-select"
                    aria-label="模板分类筛选"
                  >
                    <option value="all">全部分类</option>
                    <option value="recent">最近使用</option>
                    <option value="uncategorized">未分类</option>
                    <option
                      v-for="category in templateCategoryOptions"
                      :key="category"
                      :value="category"
                    >
                      {{ category }}
                    </option>
                  </select>
                  <select
                    v-model="templateFormatFilter"
                    class="input catalog-select"
                    aria-label="模板格式筛选"
                  >
                    <option value="all">全部格式</option>
                    <option value="json">JSON</option>
                    <option value="text">Text</option>
                    <option value="raw">Raw</option>
                  </select>
                  <span class="muted">{{ visibleTemplates.length }} / {{ messageTemplates.length }} 个</span>
                </div>
                <p v-if="!visibleTemplates.length" class="muted">没有匹配的模板；可调整筛选或保存当前消息为新模板。</p>
                <div v-else class="catalog-list">
                  <div v-for="template in visibleTemplates" :key="template.id" class="catalog-row">
                    <div class="catalog-info">
                      <strong>{{ template.name }}</strong>
                      <span class="tag">{{ templateCategoryText(template.category) }}</span>
                      <span class="tag">{{ messageFormatLabel(template.format) }}</span>
                      <span v-if="template.topic" class="muted">Topic: {{ template.topic }}</span>
                      <span class="muted">最近使用：{{ templateUsedText(template.last_used_ms ?? 0) }}</span>
                    </div>
                    <div class="catalog-actions">
                      <button class="btn small" type="button" @click="applyTemplate(template)">载入</button>
                      <button class="btn small" type="button" @click="() => void copyTemplate(template)">复制</button>
                      <button class="btn small" type="button" @click="() => {
                        selectedTemplateId = template.id
                        requestDeleteTemplate()
                      }">删除</button>
                    </div>
                  </div>
                </div>
              </div>
            </div>
            <p v-if="templateError || templateState.error" class="error-inline" role="alert">
              {{ templateError || templateState.error }}
            </p>

            <div class="topic-row">
              <label class="field grow">
                <span>Topic</span>
                <TopicPicker
                  v-model="form.topic"
                  :topics="producerTopics"
                  :loading="topicsLoading"
                  :disabled="!producerTopics.length"
                  placeholder="选择 Topic（可输入关键字筛选）"
                  empty-text="暂无匹配 Topic"
                />
                <small v-if="topicsError" class="error-text">{{ topicsError }}</small>
                <small v-else-if="!topicsLoading && !producerTopics.length">
                  当前集群没有可用 Topic；请先在 Topic 管理页创建 Topic。
                </small>
                <small v-else>
                  输入关键字模糊筛选（支持多词）；仅列出非内部 Topic；发送时不会自动创建不存在的 Topic。
                </small>
              </label>
              <div class="format-block">
                <span class="field-label">消息格式</span>
                <div class="segmented" role="group" aria-label="消息格式">
                  <button
                    v-for="format in FORMATS"
                    :key="format.value"
                    class="segment"
                    :class="{ active: form.format === format.value }"
                    type="button"
                    :aria-pressed="form.format === format.value"
                    @click="form.format = format.value"
                  >
                    {{ format.label }}
                  </button>
                </div>
              </div>
            </div>

            <div class="field">
              <span>Message Key（可选）</span>
              <textarea
                v-model="form.key"
                class="input key-textarea"
                rows="2"
                spellcheck="false"
                autocomplete="off"
                placeholder="可选；留空表示无 Key，按 UTF-8 原样发送"
              ></textarea>
              <small>Key 与 Value 分开编辑；Key 会随消息一起发送并显示在结果中。</small>
            </div>

            <div class="field value-field">
              <div class="value-head">
                <span>Message Value · {{ messageFormatLabel(form.format) }}</span>
                <div class="value-tools">
                  <template v-if="form.format === 'json'">
                    <span class="validation" :class="jsonValidation.ok ? 'ok' : 'error'">
                      {{ jsonValidation.message }}
                    </span>
                    <button
                      class="btn small"
                      type="button"
                      :disabled="!jsonValidation.ok"
                      @click="formatJsonValue"
                    >
                      格式化 JSON
                    </button>
                  </template>
                  <span v-else class="muted">Text / Raw 按 UTF-8 原样发送，不做 JSON 解析。</span>
                </div>
              </div>
              <JsonCodeEditor
                v-if="form.format === 'json'"
                v-model="form.value"
                placeholder='{
  "message": "hello Kafka",
  "count": 1
}'
                aria-label="Message Value JSON 编辑器"
              />
              <textarea
                v-else
                v-model="form.value"
                class="input value-textarea"
                spellcheck="false"
                autocomplete="off"
                placeholder="输入消息 Value；支持大文本，按 UTF-8 原样发送"
              ></textarea>
            </div>

            <div class="headers-box">
              <div class="section-row">
                <div>
                  <h4>Headers</h4>
                  <p class="muted">支持动态添加 / 删除；Header 值允许为空字符串。</p>
                </div>
                <button class="btn small" type="button" @click="addHeader">添加 Header</button>
              </div>
              <p v-if="!headers.length" class="muted">未设置 Header。</p>
              <div v-else class="header-rows">
                <div v-for="(header, index) in headers" :key="index" class="header-row">
                  <input
                    v-model="header.key"
                    class="input"
                    type="text"
                    autocomplete="off"
                    placeholder="Header 名称"
                  />
                  <input
                    v-model="header.value"
                    class="input"
                    type="text"
                    autocomplete="off"
                    placeholder="Header 值"
                  />
                  <button class="btn small" type="button" @click="removeHeader(index)">
                    删除
                  </button>
                </div>
              </div>
            </div>

            <div class="options-grid">
              <label class="field">
                <span>Partition（可选）</span>
                <input
                  v-model="form.partition"
                  class="input"
                  type="text"
                  inputmode="numeric"
                  autocomplete="off"
                  placeholder="自动（留空或 -1）"
                />
                <small>指定 >= 0 的 Partition；留空或 -1 由 Kafka 分区器决定。</small>
              </label>
              <label class="field">
                <span>发送超时（ms）</span>
                <input
                  v-model.number="form.timeout_ms"
                  class="input"
                  type="number"
                  min="1000"
                  max="25000"
                  step="1000"
                />
                <small>1000–25000 ms；异步等待 Broker delivery ack。</small>
              </label>
            </div>

            <p v-if="formError" class="error-inline" role="alert">{{ formError }}</p>

            <div class="send-box">
              <div class="send-actions">
                <button
                  class="btn primary"
                  type="button"
                  :disabled="!canSend"
                  @click="replayContext ? confirmReplaySend() : sendSingle()"
                >
                  {{
                    sendBusy && !batchSending
                      ? '发送中…'
                      : replayContext
                        ? '确认回放并发送'
                        : '发送消息'
                  }}
                </button>
                <button
                  class="btn"
                  type="button"
                  :disabled="!canSend"
                  @click="sendBatch"
                >
                  {{ batchSending ? '连续发送中…' : '连续发送' }}
                </button>
                <button
                  v-if="batchSending"
                  class="btn danger"
                  type="button"
                  @click="stopBatch"
                >
                  停止连续发送
                </button>
              </div>
              <div class="batch-fields">
                <label class="field">
                  <span>连续发送条数</span>
                  <input
                    v-model.number="batchCount"
                    class="input"
                    type="number"
                    min="1"
                    max="100"
                    step="1"
                    :disabled="batchSending"
                  />
                </label>
                <label class="field">
                  <span>间隔（ms）</span>
                  <input
                    v-model.number="batchIntervalMs"
                    class="input"
                    type="number"
                    min="0"
                    max="5000"
                    step="100"
                    :disabled="batchSending"
                  />
                </label>
              </div>
              <p v-if="batchProgress.total" class="muted" role="status">
                最近连续发送：{{ batchProgress.sent }}/{{ batchProgress.total }} 条，成功
                {{ batchProgress.success }}，失败 {{ batchProgress.failed }}
              </p>
              <p class="muted">
                连续发送会重复发送当前消息，可随时停止；当前正在等待确认的消息仍受发送超时约束。
              </p>
            </div>
          </article>

          <article v-else class="card batch-card">
            <div class="card-head">
              <div>
                <h3>批量消息导入与发送</h3>
                <p class="muted">
                  导入 JSON / NDJSON / CSV 文件后预览、编辑、删除与重排，再按条数、间隔与速率限制逐条发送；结果逐条来自真实 Delivery Report。
                </p>
              </div>
            </div>

            <div class="batch-import-bar">
              <label class="file-pick">
                <input
                  class="file-input"
                  type="file"
                  accept=".json,.jsonl,.ndjson,.csv,.tsv,application/json,text/csv"
                  :disabled="batchRunBusy"
                  @change="onBatchFileChange"
                />
                <span>导入 JSON / CSV 文件</span>
              </label>
              <button
                class="btn small"
                type="button"
                :disabled="batchRunBusy || batchItems.length >= MAX_IMPORT_MESSAGES"
                @click="addCurrentFormToBatch"
              >
                从当前表单添加
              </button>
              <button
                class="btn small"
                type="button"
                :disabled="batchRunBusy || !batchItems.length"
                @click="clearBatchItems"
              >
                清空列表
              </button>
              <span class="spacer"></span>
              <span class="muted">
                共 {{ batchSummary.total }} / {{ MAX_IMPORT_MESSAGES }} 条 ·
                {{ messageSizeLabel(batchSummary.totalBytes) }}
              </span>
            </div>
            <p v-if="batchSummary.topics.length" class="muted">
              涉及 Topic：
              <span v-for="entry in batchSummary.topics" :key="entry.topic" class="mini-chip">
                {{ entry.topic }} ×{{ entry.count }}
              </span>
            </p>
            <p class="muted">
              JSON 支持数组、&#123; "messages": [...] &#125; 或 NDJSON；CSV 支持表头
              topic,key,value,format,partition,headers,timeout_ms（Value 含引号或逗号请加双引号）。单次最多
              {{ MAX_IMPORT_MESSAGES }} 条 / 2 MiB，超出将跳过并提示。
            </p>
            <p v-if="batchImportNotice" class="banner ok" role="status">{{ batchImportNotice }}</p>
            <p v-if="batchImportError" class="error-inline" role="alert">{{ batchImportError }}</p>

            <div v-if="!batchItems.length" class="batch-empty">
              <EmptyPanel
                icon="send"
                title="尚未导入批量消息"
                description="选择 JSON 或 CSV 文件导入消息列表，或把当前单条表单加入列表。"
                note="仅展示待发送消息；发送结果来自真实 Kafka Producer 的 delivery report。"
              />
            </div>
            <template v-else>
              <div class="table-wrap batch-preview-wrap">
                <table class="data-table batch-table">
                  <thead>
                    <tr>
                      <th>#</th>
                      <th>Topic</th>
                      <th>格式</th>
                      <th>Key</th>
                      <th>Value 预览</th>
                      <th>Partition</th>
                      <th>状态</th>
                      <th>操作</th>
                    </tr>
                  </thead>
                  <tbody>
                    <tr
                      v-for="(item, pageIndex) in batchPageItems"
                      :key="item.id"
                      :class="{ 'row-active': editingItemId === item.id }"
                    >
                      <td class="nowrap">{{ (batchPage - 1) * BATCH_PAGE_SIZE + pageIndex + 1 }}</td>
                      <td><code>{{ item.topic }}</code></td>
                      <td>{{ messageFormatLabel(item.format) }}</td>
                      <td class="mono cell-clip">{{ item.key || '—' }}</td>
                      <td class="mono cell-clip" :title="item.value">{{ item.value.replace(/\s+/g, ' ').slice(0, 90) }}</td>
                      <td>{{ item.partition === null ? '自动' : item.partition }}</td>
                      <td>
                        <span class="tag" :class="batchStateClass(batchRecordByItem.get(item.id)?.state)">
                          {{ batchStateLabel(batchRecordByItem.get(item.id)?.state) }}
                        </span>
                      </td>
                      <td class="nowrap">
                        <button
                          class="btn small"
                          type="button"
                          :disabled="batchRunBusy"
                          @click="startEditItem(item)"
                        >
                          编辑
                        </button>
                        <button
                          class="btn small"
                          type="button"
                          :disabled="batchRunBusy || (batchPage - 1) * BATCH_PAGE_SIZE + pageIndex === 0"
                          @click="moveItemAt((batchPage - 1) * BATCH_PAGE_SIZE + pageIndex, -1)"
                        >
                          上移
                        </button>
                        <button
                          class="btn small"
                          type="button"
                          :disabled="batchRunBusy || (batchPage - 1) * BATCH_PAGE_SIZE + pageIndex === batchItems.length - 1"
                          @click="moveItemAt((batchPage - 1) * BATCH_PAGE_SIZE + pageIndex, 1)"
                        >
                          下移
                        </button>
                        <button
                          class="btn small"
                          type="button"
                          :disabled="batchRunBusy"
                          @click="removeBatchItem(item.id)"
                        >
                          删除
                        </button>
                      </td>
                    </tr>
                  </tbody>
                </table>
              </div>
              <div v-if="batchPageCount > 1" class="pager">
                <button
                  class="btn small"
                  type="button"
                  :disabled="batchPage <= 1"
                  @click="batchPage -= 1"
                >
                  上一页
                </button>
                <span class="muted">第 {{ batchPage }} / {{ batchPageCount }} 页（每页 {{ BATCH_PAGE_SIZE }} 条）</span>
                <button
                  class="btn small"
                  type="button"
                  :disabled="batchPage >= batchPageCount"
                  @click="batchPage += 1"
                >
                  下一页
                </button>
              </div>

              <div v-if="editingItem" class="edit-panel">
                <div class="section-row">
                  <h4>编辑待发送消息</h4>
                  <button class="btn small" type="button" @click="cancelEditItem">取消</button>
                </div>
                <div class="options-grid">
                  <label class="field">
                    <span>Topic</span>
                    <input
                      v-model="editingItem.topic"
                      class="input"
                      type="text"
                      list="producer-topic-options"
                      autocomplete="off"
                    />
                    <datalist id="producer-topic-options">
                      <option v-for="topic in producerTopics" :key="topic.name" :value="topic.name" />
                    </datalist>
                  </label>
                  <label class="field">
                    <span>格式</span>
                    <select v-model="editingItem.format" class="input">
                      <option v-for="format in FORMATS" :key="format.value" :value="format.value">
                        {{ format.label }}
                      </option>
                    </select>
                  </label>
                  <label class="field">
                    <span>Partition（留空 / -1 自动）</span>
                    <input v-model="editingItem.partition" class="input" type="text" autocomplete="off" />
                  </label>
                  <label class="field">
                    <span>发送超时（ms）</span>
                    <input v-model.number="editingItem.timeout_ms" class="input" type="number" min="1000" max="25000" />
                  </label>
                </div>
                <label class="field">
                  <span>Key</span>
                  <input v-model="editingItem.key" class="input mono" type="text" autocomplete="off" />
                </label>
                <label class="field">
                  <span>Value</span>
                  <textarea
                    v-model="editingItem.value"
                    class="input value-textarea edit-value"
                    spellcheck="false"
                  ></textarea>
                </label>
                <div class="section-row">
                  <div>
                    <h4>Headers（{{ editingItem.headers.length }}）</h4>
                    <p class="muted">Header 值允许为空字符串，名称不能为空。</p>
                  </div>
                  <button
                    class="btn small"
                    type="button"
                    @click="editingItem?.headers.push({ key: '', value: '' })"
                  >
                    添加 Header
                  </button>
                </div>
                <div v-if="editingItem.headers.length" class="header-rows">
                  <div v-for="(header, index) in editingItem.headers" :key="index" class="header-row">
                    <input v-model="header.key" class="input" type="text" placeholder="Header 名称" />
                    <input v-model="header.value" class="input" type="text" placeholder="Header 值" />
                    <button class="btn small" type="button" @click="editingItem?.headers.splice(index, 1)">
                      删除
                    </button>
                  </div>
                </div>
                <div class="send-actions edit-footer">
                  <button class="btn primary small" type="button" @click="saveEditItem">保存修改</button>
                </div>
              </div>

              <div class="batch-run-box">
                <div class="batch-run-fields">
                  <label class="field">
                    <span>发送条数（0 = 全部）</span>
                    <input
                      v-model.number="batchSendCount"
                      class="input"
                      type="number"
                      min="0"
                      :max="MAX_BATCH_SEND_COUNT"
                      step="1"
                      :disabled="batchRunBusy"
                    />
                  </label>
                  <label class="field">
                    <span>发送间隔（ms）</span>
                    <input
                      v-model.number="batchSendIntervalMs"
                      class="input"
                      type="number"
                      min="0"
                      max="5000"
                      step="100"
                      :disabled="batchRunBusy"
                    />
                  </label>
                  <label class="field">
                    <span>速率限制（条/秒，0 = 不限）</span>
                    <input
                      v-model.number="batchSendRatePerSec"
                      class="input"
                      type="number"
                      min="0"
                      :max="MAX_RATE_PER_SEC"
                      step="1"
                      :disabled="batchRunBusy"
                    />
                  </label>
                </div>
                <div class="send-actions">
                  <button
                    class="btn primary"
                    type="button"
                    :disabled="!canStartBatchSend"
                    @click="startBatchSend"
                  >
                    {{ batchRunBusy ? '批量发送中…' : '开始批量发送' }}
                  </button>
                  <button
                    v-if="batchRunBusy"
                    class="btn danger"
                    type="button"
                    @click="stopBatchRun"
                  >
                    停止批量发送
                  </button>
                  <button
                    class="btn"
                    type="button"
                    :disabled="batchRunBusy || !retryableIds.length"
                    @click="retryBatchFailures"
                  >
                    重发失败 / 超时（{{ retryableIds.length }}）
                  </button>
                </div>
                <p v-if="batchRunProgress.total" class="muted" role="status">
                  本次进度：{{ batchRunProgress.sent }}/{{ batchRunProgress.total }} 条，成功
                  {{ batchRunProgress.success }}，失败 {{ batchRunProgress.failed }}，超时不确定
                  {{ batchRunProgress.uncertain }}
                </p>
                <p class="muted">
                  列表状态统计：成功 {{ batchDeliveryStats.success }} · 失败
                  {{ batchDeliveryStats.failed }} · 超时不确定 {{ batchDeliveryStats.uncertain }} ·
                  待发送 {{ batchDeliveryStats.pending }}；实际最小间隔
                  {{ batchEffectiveDelay }} ms（间隔与速率取更严格值），停止后不会再发送新消息。
                </p>
                <p class="safety-note">
                  发送超时仅表示本地等待 Broker 确认结束，消息可能已到达 Kafka，也可能未到达，结果不确定；请勿假设未发送而盲目重发，已确认发送的消息不可撤回。
                </p>
              </div>

              <article v-if="batchRecords.length" class="card batch-results">
                <div class="card-head">
                  <h4>批量发送结果</h4>
                  <span class="muted">最近 {{ Math.min(batchRecords.length, 50) }} / {{ batchRecords.length }} 条</span>
                </div>
                <div class="table-wrap">
                  <table class="data-table">
                    <thead>
                      <tr>
                        <th>#</th>
                        <th>状态</th>
                        <th>Topic</th>
                        <th>Partition / Offset</th>
                        <th>Timestamp</th>
                        <th>Key</th>
                        <th>大小</th>
                        <th>耗时</th>
                        <th>错误</th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="record in [...batchRecords].sort((a, b) => b.seq - a.seq).slice(0, 50)"
                        :key="`${record.itemId}-${record.seq}`"
                      >
                        <td>{{ record.seq }}</td>
                        <td>
                          <span class="tag" :class="batchStateClass(record.state)">
                            {{ batchStateLabel(record.state) }}
                          </span>
                        </td>
                        <td><code>{{ record.topic }}</code></td>
                        <td>P{{ record.partition ?? '—' }} / O{{ record.offset ?? '—' }}</td>
                        <td class="nowrap">{{ timestampText(record.timestamp_ms) }}</td>
                        <td class="mono cell-clip">{{ record.key || '—' }}</td>
                        <td>{{ messageSizeLabel(record.message_bytes) }}</td>
                        <td class="nowrap">{{ record.duration_ms }} ms</td>
                        <td class="history-error" :title="record.error ?? ''">
                          {{ record.error ?? '—' }}
                        </td>
                      </tr>
                    </tbody>
                  </table>
                </div>
              </article>
            </template>
          </article>
        </div>

        <div class="producer-side">
          <article class="card">
            <div class="card-head">
              <div>
                <h4>发送前最终消息结构</h4>
                <p class="muted">预览实际发送的 Topic、Partition、Key、Value、Headers 与字节数。</p>
              </div>
            </div>
            <pre class="preview-block">{{ previewJson }}</pre>
          </article>

          <article v-if="lastResult" class="card result-card" :class="lastResult.success ? 'ok' : 'error'">
            <div class="card-head">
              <h4>最近发送结果</h4>
              <span class="tag" :class="lastResult.success ? 'ok' : 'error'">
                {{ lastResult.success ? '发送成功' : '发送失败' }}
              </span>
            </div>
            <dl class="result-grid">
              <div>
                <dt>Topic</dt>
                <dd>{{ lastResult.topic || '—' }}</dd>
              </div>
              <div>
                <dt>Partition</dt>
                <dd>{{ lastResult.partition ?? '—' }}</dd>
              </div>
              <div>
                <dt>Offset</dt>
                <dd>{{ lastResult.offset ?? '—' }}</dd>
              </div>
              <div>
                <dt>Timestamp</dt>
                <dd>{{ timestampText(lastResult.timestamp_ms) }}</dd>
              </div>
              <div>
                <dt>Key</dt>
                <dd class="mono">{{ lastResult.key || '—' }}</dd>
              </div>
              <div>
                <dt>消息大小</dt>
                <dd>
                  {{ messageSizeLabel(lastResult.message_bytes) }}
                  <small>
                    （{{ lastResult.message_bytes }} B；Key {{ lastResult.key_bytes }} B / Value
                    {{ lastResult.value_bytes }} B / Headers {{ lastResult.header_count }}）
                  </small>
                </dd>
              </div>
            </dl>
            <p v-if="lastResult.error" class="error-inline" role="alert">
              {{ recordErrorText(lastResult) }}
            </p>
            <p class="muted">耗时 {{ lastResult.duration_ms }} ms · 格式 {{ messageFormatLabel(lastResult.format) }}</p>
          </article>
          <article v-else class="card empty-result">
            <h4>发送结果</h4>
            <p class="muted">尚未发送消息。发送后将在此展示是否成功、Topic、Partition、Offset、Timestamp、Key、消息大小与错误信息。</p>
          </article>

          <article v-if="results.length" class="card">
            <div class="card-head">
              <h4>发送历史</h4>
              <span class="muted">最近 {{ Math.min(results.length, 20) }} 条</span>
            </div>
            <div class="table-wrap">
              <table class="data-table history-table">
                <thead>
                  <tr>
                    <th>时间</th>
                    <th>状态</th>
                    <th>Topic / Partition / Offset</th>
                    <th>Timestamp</th>
                    <th>Key</th>
                    <th>大小</th>
                    <th>耗时</th>
                    <th>错误</th>
                  </tr>
                </thead>
                <tbody>
                  <tr v-for="record in results.slice(0, 20)" :key="record.id">
                    <td class="nowrap">{{ formatTimestamp(record.at) }}</td>
                    <td>
                      <span class="tag" :class="record.success ? 'ok' : 'error'">
                        {{ record.success ? '成功' : '失败' }}
                      </span>
                    </td>
                    <td>
                      <code>{{ record.topic }}</code>
                      <div class="history-meta">
                        P{{ record.partition ?? '—' }} / O{{ record.offset ?? '—' }}
                      </div>
                    </td>
                    <td class="nowrap">{{ timestampText(record.timestamp_ms) }}</td>
                    <td class="mono cell-clip">{{ record.key || '—' }}</td>
                    <td>{{ messageSizeLabel(record.message_bytes) }}</td>
                    <td class="nowrap">{{ record.duration_ms }} ms</td>
                    <td class="history-error" :title="record.error ?? ''">
                      {{ record.success ? '—' : recordErrorText(record) }}
                    </td>
                  </tr>
                </tbody>
              </table>
            </div>
          </article>

          <article v-if="replayHistory.length" class="card">
            <div class="card-head">
              <h4>回放记录</h4>
              <span class="muted">最近 {{ replayHistory.length }} 条</span>
            </div>
            <div class="table-wrap">
              <table class="data-table">
                <thead>
                  <tr>
                    <th>回放时间</th>
                    <th>原始消息来源</th>
                    <th>原始 Topic / P / O</th>
                    <th>目标 Topic</th>
                    <th>新 P / O</th>
                    <th>结果</th>
                  </tr>
                </thead>
                <tbody>
                  <tr v-for="record in replayHistory" :key="record.id">
                    <td class="nowrap">{{ formatTimestamp(record.at) }}</td>
                    <td>
                      {{ record.source_origin }}
                      <span v-if="record.source_connection_name" class="muted">
                        · {{ record.source_connection_name }}
                      </span>
                    </td>
                    <td>
                      <code>{{ record.source_topic }}</code>
                      <div class="history-meta">
                        P{{ record.source_partition }} / O{{ record.source_offset }}
                      </div>
                    </td>
                    <td><code>{{ record.target_topic }}</code></td>
                    <td class="nowrap">P{{ record.new_partition ?? '—' }} / O{{ record.new_offset ?? '—' }}</td>
                    <td>
                      <span class="tag" :class="record.success ? 'ok' : 'error'">
                        {{ record.success ? '成功' : (record.error ?? '失败') }}
                      </span>
                    </td>
                  </tr>
                </tbody>
              </table>
            </div>
          </article>
        </div>
      </div>
    </template>
  </section>
</template>

<style scoped>
.producer {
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

.cluster-select .input {
  min-width: 280px;
}

.cluster-select > span {
  white-space: nowrap;
  font-weight: 600;
}

.toolbar .spacer {
  flex: 1 1 auto;
}

.status-chip {
  display: inline-flex;
  align-items: center;
  padding: 4px 9px;
  border: 1px solid var(--border);
  border-radius: 999px;
  font-size: 11.5px;
  white-space: nowrap;
}

.status-chip.ok {
  border-color: color-mix(in srgb, var(--success) 38%, transparent);
  color: var(--success);
  background: color-mix(in srgb, var(--success) 9%, transparent);
}

.status-chip.idle {
  color: var(--text-2);
  background: var(--bg-hover);
}

.producer-layout {
  display: grid;
  grid-template-columns: minmax(0, 1.25fr) minmax(360px, 0.85fr);
  gap: 14px;
  align-items: start;
}

.producer-main,
.producer-side {
  display: flex;
  flex-direction: column;
  gap: 14px;
  min-width: 0;
}

.muted {
  margin: 0;
  color: var(--text-3);
  font-size: 12px;
  line-height: 1.55;
}

.template-bar {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 6px;
  align-items: center;
}

.template-select {
  width: 180px;
}

.template-name {
  width: 130px;
}

.topic-row {
  display: flex;
  align-items: flex-start;
  gap: 14px;
}

.topic-row .grow {
  flex: 1 1 auto;
}

.format-block {
  display: flex;
  flex-direction: column;
  gap: 4px;
  flex: 0 0 auto;
}

.field-label {
  color: var(--text-2);
  font-size: 12px;
  font-weight: 550;
}

.segmented {
  display: inline-flex;
  padding: 3px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.segment {
  padding: 6px 12px;
  border: 0;
  border-radius: var(--radius);
  color: var(--text-2);
  background: transparent;
  font: inherit;
  font-size: 12px;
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

.field {
  margin-top: 12px;
}

.key-textarea {
  min-height: 54px;
  resize: vertical;
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: 12px;
  line-height: 1.5;
}

.value-textarea {
  min-height: 260px;
  resize: vertical;
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: 12px;
  line-height: 1.55;
}

.value-field {
  margin-top: 14px;
}

.value-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 10px;
}

.value-tools {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
}

.validation {
  font-size: 11.5px;
  line-height: 1.45;
}

.validation.ok {
  color: var(--success);
}

.validation.error,
.error-text {
  color: var(--danger-fg);
}

.headers-box {
  margin-top: 14px;
  padding-top: 12px;
  border-top: 1px solid var(--border);
}

.section-row {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 8px;
}

.section-row h4 {
  margin: 0 0 3px;
  font-size: 13px;
  color: var(--text-1);
}

.header-rows {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.header-row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1.4fr) auto;
  gap: 6px;
  align-items: center;
}

.options-grid {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  gap: 12px;
}

.send-box {
  display: flex;
  flex-direction: column;
  gap: 8px;
  margin-top: 14px;
  padding-top: 12px;
  border-top: 1px solid var(--border);
}

.send-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}

.batch-fields {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  gap: 12px;
}

.batch-fields .field {
  margin-top: 0;
}

.preview-block {
  max-height: 300px;
  margin: 0;
  padding: 10px 12px;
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

.result-card {
  border-color: var(--border);
}

.result-card.ok {
  border-color: color-mix(in srgb, var(--success) 35%, transparent);
}

.result-card.error {
  border-color: var(--danger-border);
}

.result-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 8px 12px;
  margin: 0;
}

.result-grid > div {
  min-width: 0;
  padding: 8px 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.result-grid dt {
  margin-bottom: 3px;
  color: var(--text-3);
  font-size: 11px;
}

.result-grid dd {
  margin: 0;
  color: var(--text-1);
  font-size: 12px;
  line-height: 1.45;
  overflow-wrap: anywhere;
}

.result-grid dd small {
  display: block;
  margin-top: 3px;
  color: var(--text-3);
  font-size: 10.5px;
  line-height: 1.4;
}

.mono {
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
}

.empty-result h4 {
  margin: 0 0 6px;
  font-size: 13px;
  color: var(--text-1);
}

.data-table td {
  vertical-align: top;
}

.nowrap {
  white-space: nowrap;
}

.history-meta {
  margin-top: 3px;
  color: var(--text-3);
  font-size: 10.5px;
}

.history-error {
  max-width: 220px;
  color: var(--danger-fg);
  overflow-wrap: anywhere;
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

.producer.split-pane .producer-layout {
  grid-template-columns: 1fr;
}

.mode-bar {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 8px 10px;
}

.mode-bar .spacer {
  flex: 1 1 auto;
}

.mode-tab {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 6px 12px;
  border: 1px solid transparent;
  border-radius: var(--radius-md);
  color: var(--text-2);
  background: transparent;
  font: inherit;
  font-size: 12.5px;
  font-weight: 600;
  cursor: pointer;
}

.mode-tab:hover {
  color: var(--text-1);
  background: var(--bg-hover);
}

.mode-tab.active {
  border-color: color-mix(in srgb, var(--accent) 35%, transparent);
  color: var(--accent);
  background: var(--accent-tint);
}

.mode-count {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 18px;
  padding: 0 5px;
  border-radius: 999px;
  color: var(--accent);
  background: var(--accent-tint);
  font-size: 10.5px;
}

.template-toolbar {
  display: flex;
  flex-direction: column;
  gap: 8px;
  margin-bottom: 10px;
  padding-bottom: 10px;
  border-bottom: 1px solid var(--border);
}

.template-category {
  width: 120px;
}

.template-catalog {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.catalog-filters {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
}

.catalog-search {
  flex: 1 1 220px;
  min-width: 160px;
}

.catalog-select {
  width: 140px;
}

.catalog-list {
  display: flex;
  flex-direction: column;
  gap: 6px;
  max-height: 240px;
  overflow: auto;
}

.catalog-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 7px 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-panel);
}

.catalog-info {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
  min-width: 0;
  font-size: 11.5px;
}

.catalog-info strong {
  color: var(--text-1);
  font-size: 12px;
}

.catalog-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
  flex: 0 0 auto;
}

.batch-import-bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  margin-bottom: 10px;
}

.batch-import-bar .spacer {
  flex: 1 1 auto;
}

.file-pick {
  position: relative;
  display: inline-flex;
  align-items: center;
  padding: 5px 11px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  color: var(--text-1);
  background: var(--accent-tint);
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
}

.file-pick:hover {
  border-color: var(--accent);
}

.file-input {
  position: absolute;
  width: 1px;
  height: 1px;
  padding: 0;
  border: 0;
  opacity: 0;
  overflow: hidden;
  pointer-events: none;
}

.mini-chip {
  display: inline-flex;
  align-items: center;
  margin: 0 4px 4px 0;
  padding: 1px 6px;
  border: 1px solid var(--border);
  border-radius: 999px;
  background: var(--bg-hover);
  font-size: 10.5px;
}

.batch-empty {
  margin-top: 10px;
}

.batch-preview-wrap {
  max-height: 380px;
  margin-top: 10px;
}

.batch-table th {
  position: sticky;
  top: 0;
  z-index: 1;
}

.batch-table td {
  font-size: 11px;
}

.batch-table .btn.small {
  margin-right: 3px;
}

.row-active td {
  background: var(--accent-tint);
}

.cell-clip {
  max-width: 160px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.pager {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
  margin-top: 8px;
}

.edit-panel {
  display: flex;
  flex-direction: column;
  gap: 6px;
  margin-top: 12px;
  padding: 12px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.edit-value {
  min-height: 160px;
}

.edit-footer {
  justify-content: flex-end;
  margin-top: 6px;
}

.batch-run-box {
  display: flex;
  flex-direction: column;
  gap: 8px;
  margin-top: 12px;
  padding-top: 12px;
  border-top: 1px solid var(--border);
}

.batch-run-fields {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 10px;
}

.batch-run-fields .field {
  margin-top: 0;
}

.safety-note {
  margin: 0;
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  color: var(--text-2);
  background: var(--bg-hover);
  font-size: 11.5px;
  line-height: 1.55;
}

.batch-results {
  margin-top: 12px;
  padding: 12px;
}

.replay-confirm-card {
  border-color: color-mix(in srgb, var(--warning) 45%, transparent);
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

.replay-preview-title {
  margin: 10px 0 6px;
  color: var(--text-1);
  font-size: 12px;
}

.replay-preview-block {
  max-height: 260px;
}

@media (max-width: 1100px) {
  .producer-layout {
    grid-template-columns: 1fr;
  }

  .template-bar {
    justify-content: flex-start;
  }

  .card-head {
    flex-direction: column;
  }
}

@media (max-width: 720px) {
  .toolbar {
    flex-wrap: wrap;
  }

  .cluster-select {
    width: 100%;
  }

  .cluster-select .input {
    min-width: 0;
    flex: 1 1 auto;
  }

  .topic-row {
    flex-direction: column;
    gap: 0;
  }

  .value-head {
    flex-direction: column;
  }

  .value-tools {
    justify-content: flex-start;
  }

  .header-row,
  .options-grid,
  .batch-fields,
  .batch-run-fields,
  .result-grid {
    grid-template-columns: 1fr;
  }

  .template-select,
  .template-name,
  .template-category,
  .catalog-select {
    width: 100%;
  }

  .catalog-row {
    flex-direction: column;
    align-items: flex-start;
  }
}
</style>
