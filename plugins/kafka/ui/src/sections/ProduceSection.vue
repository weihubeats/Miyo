<script setup lang="ts">
import { computed, onMounted, onUnmounted, reactive, ref, watch } from 'vue'
import EmptyPanel from '../components/EmptyPanel.vue'
import JsonCodeEditor from '../components/JsonCodeEditor.vue'
import SectionHeader from '../components/SectionHeader.vue'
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

defineOptions({ name: 'ProduceSection' })

const props = defineProps<{
  workbench?: boolean
  initialTopic?: string
}>()

const emit = defineEmits<{
  (event: 'topic-change', topic: string): void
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

const form = reactive({
  topic: '',
  format: 'json' as MessageFormat,
  key: '',
  value: '',
  partition: '',
  timeout_ms: 10_000,
})
const headers = ref<ProduceHeader[]>([])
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
const encoder = new TextEncoder()

const isConnected = computed(() => activeConnection.value?.runtime?.state === 'connected')
const connectionState = computed(() => activeConnection.value?.runtime?.state ?? 'disconnected')
const producerTopics = computed(() => topicOptions.value.filter((topic) => !topic.internal))
const canSend = computed(() => isConnected.value && !sendBusy.value && !batchSending.value)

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
): SendRecord {
  return {
    id: ++resultSeq,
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

function errorRecord(err: unknown, snapshot: FormSnapshot, durationMs: number): SendRecord {
  return {
    id: ++resultSeq,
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
}

async function sendOnce(input: ProduceInput, snapshot: FormSnapshot): Promise<SendRecord> {
  const started = performance.now()
  try {
    const result = await produceMessage(input)
    const record = successRecord(result, snapshot, Math.round(performance.now() - started))
    addRecord(record)
    return record
  } catch (err) {
    const record = errorRecord(err, snapshot, Math.round(performance.now() - started))
    addRecord(record)
    return record
  }
}

async function sendSingle(): Promise<void> {
  if (sendBusy.value || batchSending.value) return
  formError.value = validateForm()
  if (formError.value) return
  const { input, snapshot } = makeSnapshot()
  sendBusy.value = true
  try {
    const record = await sendOnce(input, snapshot)
    if (record.success) {
      setNotice(
        `发送成功：${record.topic} / Partition ${record.partition} / Offset ${record.offset}`,
      )
    } else {
      setNotice(`发送失败：${record.error ?? '未知错误'}`)
    }
  } finally {
    sendBusy.value = false
  }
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
}

async function loadTopicsForConnection(): Promise<void> {
  if (!isConnected.value || !activeConnectionId.value) return
  const connectionId = activeConnectionId.value
  const seq = ++topicsSeq
  topicsLoading.value = true
  topicsError.value = ''
  try {
    const data = await listTopics(connectionId)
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
  if (isConnected.value) await loadTopicsForConnection()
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

onMounted(() => {
  void loadTemplates()
  if (!activeConnection.value) void loadConnections({ silent: true })
})

onUnmounted(() => {
  if (noticeTimer) window.clearTimeout(noticeTimer)
  batchCancelRequested.value = true
})

function applyTemplate(template: MessageTemplate): void {
  form.format = template.format
  form.key = template.key
  form.value = template.value
  form.partition = template.partition
  form.timeout_ms = template.timeout_ms
  headers.value = template.headers.map((header) => ({ ...header }))
  templateName.value = template.name
  formError.value = ''
  if (template.topic) {
    const exists = producerTopics.value.some((topic) => topic.name === template.topic)
    if (exists || topicsLoading.value) {
      form.topic = template.topic
    } else {
      setNotice(`模板中的 Topic「${template.topic}」不在当前集群，已保留当前 Topic 选择`)
    }
  }
  setNotice(`已载入模板「${template.name}」`)
}

function onTemplateSelect(): void {
  const template = messageTemplates.value.find((item) => item.id === selectedTemplateId.value)
  if (!template) {
    templateName.value = ''
    return
  }
  applyTemplate(template)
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
  <section class="producer">
    <SectionHeader
      title="消息生产"
      description="选择真实 Kafka 集群与 Topic，编辑 Key / Value / Headers，异步发送并等待 Broker 确认；发送结果与历史仅来自真实 Producer。"
    />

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
          <article class="card">
            <div class="card-head">
              <div>
                <h3>消息内容</h3>
                <p class="muted">Key 与 Value 分开编辑；JSON 支持高亮、格式化与实时校验。</p>
              </div>
              <div class="template-bar">
                <select
                  v-model="selectedTemplateId"
                  class="input template-select"
                  aria-label="选择消息模板"
                  @change="onTemplateSelect"
                >
                  <option value="">选择消息模板</option>
                  <option
                    v-for="template in messageTemplates"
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
              </div>
            </div>
            <p v-if="templateError || templateState.error" class="error-inline" role="alert">
              {{ templateError || templateState.error }}
            </p>

            <div class="topic-row">
              <label class="field grow">
                <span>Topic</span>
                <select
                  v-model="form.topic"
                  class="input"
                  :disabled="topicsLoading || !producerTopics.length"
                  aria-label="选择 Topic"
                >
                  <option value="" disabled>
                    {{ topicsLoading ? '正在读取 Topic…' : '选择 Topic' }}
                  </option>
                  <option
                    v-for="topic in producerTopics"
                    :key="topic.name"
                    :value="topic.name"
                  >
                    {{ topic.name }}（{{ topic.partitions }} 分区 · RF {{ topic.replication_factor }}）
                  </option>
                </select>
                <small v-if="topicsError" class="error-text">{{ topicsError }}</small>
                <small v-else-if="!topicsLoading && !producerTopics.length">
                  当前集群没有可用 Topic；请先在 Topic 管理页创建 Topic。
                </small>
                <small v-else>
                  仅列出非内部 Topic；发送时不会自动创建不存在的 Topic。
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
                  @click="sendSingle"
                >
                  {{ sendBusy && !batchSending ? '发送中…' : '发送消息' }}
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
                    <th>大小</th>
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
                    <td>{{ messageSizeLabel(record.message_bytes) }}</td>
                    <td class="history-error" :title="record.error ?? ''">
                      {{ record.success ? '—' : recordErrorText(record) }}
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

.card {
  padding: 16px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--bg-panel);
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

.card-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 10px;
}

.card-head h3,
.card-head h4 {
  margin: 0 0 3px;
  font-size: 14px;
  font-weight: 650;
  color: var(--text-1);
}

.card-head h4 {
  font-size: 13px;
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
  display: flex;
  flex-direction: column;
  gap: 4px;
  margin-top: 12px;
  min-width: 0;
  color: var(--text-2);
  font-size: 12px;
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
  opacity: 0.62;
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

.tag.error {
  border-color: var(--danger-border);
  color: var(--danger-fg);
  background: var(--danger-tint);
}

.table-wrap {
  overflow: auto;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
}

.data-table {
  width: 100%;
  border-collapse: collapse;
  font-size: 11.5px;
}

.data-table th {
  padding: 7px 9px;
  border-bottom: 1px solid var(--border);
  color: var(--text-2);
  background: var(--bg-app);
  font-size: 11px;
  font-weight: 600;
  text-align: left;
  white-space: nowrap;
}

.data-table td {
  padding: 7px 9px;
  border-bottom: 1px solid var(--border);
  color: var(--text-1);
  vertical-align: top;
}

.data-table tr:last-child td {
  border-bottom: 0;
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
  .result-grid {
    grid-template-columns: 1fr;
  }

  .template-select,
  .template-name {
    width: 100%;
  }
}
</style>
