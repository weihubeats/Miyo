<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import {
  activeConnection,
  activeConnectionId,
  connectionErrorMessage,
} from '../connections'
import {
  getMessageConsumers,
  searchTopicMessages,
  type MessageConsumerGroup,
  type MessageConsumersResult,
  type TopicMessageSearchResult,
  type TopicMessageView,
} from '../topicInsights'

const props = defineProps<{
  topic: string
  partitions: number[]
}>()

const messageId = ref('')
const partitionFilter = ref<string>('')
const offsetMode = ref<'latest' | 'earliest' | 'offset'>('latest')
const startOffset = ref<string>('')
const maxRecords = ref<number>(100)
const formError = ref('')

const loading = ref(false)
const error = ref('')
const result = ref<TopicMessageSearchResult | null>(null)

const selected = ref<TopicMessageView | null>(null)
const consumers = ref<MessageConsumersResult | null>(null)
const consumersLoading = ref(false)
const consumersError = ref('')

let searchSeq = 0
let consumerSeq = 0
let disposed = false

const isConnected = computed(() => activeConnection.value?.runtime?.state === 'connected')
const messages = computed(() => result.value?.messages ?? [])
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

function prettyValue(value?: string | null): string {
  if (value === null || value === undefined || value === '') return '（空）'
  try {
    return JSON.stringify(JSON.parse(value), null, 2)
  } catch {
    return value
  }
}

function shortPreview(value?: string | null): string {
  if (value === null || value === undefined || value === '') return '—'
  const singleLine = value.replace(/\s+/g, ' ').trim()
  return singleLine.length > 120 ? `${singleLine.slice(0, 120)}…` : singleLine
}

function messageKey(message: TopicMessageView): string {
  return `${message.partition}:${message.offset}`
}

function statusLabel(status: string): string {
  switch (status) {
    case 'consumed':
      return '已提交覆盖'
    case 'pending':
      return '提交位点等于该消息'
    case 'behind':
      return '提交位点落后'
    default:
      return '无法判断'
  }
}

function statusTone(status: string): string {
  switch (status) {
    case 'consumed':
      return 'ok'
    case 'pending':
      return 'warn'
    case 'behind':
      return 'warn'
    default:
      return 'idle'
  }
}

function statusDescription(group: MessageConsumerGroup): string {
  if (group.status === 'consumed') {
    return `Committed ${formatNumber(group.committed_offset)} > Message Offset ${formatNumber(consumers.value?.offset)}；只证明已提交位点越过该消息，不证明业务处理成功。`
  }
  if (group.status === 'pending') {
    return `Committed Offset 等于该消息 Offset：该消息是下一个待消费位点，尚未提交消费。`
  }
  if (group.status === 'behind') {
    return `Committed ${formatNumber(group.committed_offset)} ≤ Message Offset ${formatNumber(consumers.value?.offset)}：该 Group 尚未消费到这条消息。`
  }
  return '该 Group 在此 Partition 上没有 committed Offset 记录，或无法读取；不能推断是否消费。'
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

function resetState(): void {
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

onMounted(() => {
  disposed = false
  if (isConnected.value && !result.value) void runSearch()
})

onUnmounted(() => {
  disposed = true
  searchSeq += 1
  consumerSeq += 1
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

      <div class="search-grid">
        <label class="field wide">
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
          <span>定位方式</span>
          <select v-model="offsetMode" class="input">
            <option value="latest">最新 N 条</option>
            <option value="earliest">最早 N 条</option>
            <option value="offset">精确 Offset（单条）</option>
          </select>
        </label>
        <label class="field">
          <span>Partition</span>
          <select v-model="partitionFilter" class="input">
            <option value="">全部 Partition</option>
            <option v-for="partition in partitions" :key="partition" :value="String(partition)">
              Partition {{ partition }}
            </option>
          </select>
        </label>
        <label v-if="offsetMode === 'offset'" class="field">
          <span>Offset</span>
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
        <button class="btn primary" type="button" :disabled="loading || !isConnected" @click="runSearch">
          {{ loading ? '查询中…' : '查询消息' }}
        </button>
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
            · 扫描 {{ result.scanned }} 条 · 命中 {{ result.matched }} 条
            <span v-if="result.partitions.length"> · Partition {{ result.partitions.join(', ') }}</span>
            <span v-if="result.truncated" class="tag warn">已达到条数 / 时间上限，结果可能被截断</span>
          </p>
        </div>
        <span class="muted">点击某条消息查看各 Consumer Group 的提交进度</span>
      </div>

      <div v-if="!messages.length" class="empty-line">
        {{ messageId.trim() ? `未在扫描范围内找到匹配「${messageId.trim()}」的消息。` : '该查询范围内没有消息。' }}
        <span v-if="result.truncated" class="muted"> 可增大最大条数、切换定位方式，或指定 Partition / Offset 缩小范围。</span>
      </div>
      <div v-else class="table-wrap result-table-wrap">
        <table class="data-table">
          <thead>
            <tr>
              <th>时间</th>
              <th>Partition</th>
              <th>Offset</th>
              <th>Key</th>
              <th>Value</th>
              <th>Headers</th>
            </tr>
          </thead>
          <tbody>
            <tr
              v-for="message in messages"
              :key="messageKey(message)"
              class="message-row"
              :class="{ active: selected && selected.partition === message.partition && selected.offset === message.offset }"
              tabindex="0"
              @click="selectMessage(message)"
              @keyup.enter="selectMessage(message)"
            >
              <td class="nowrap">{{ formatTime(message.timestamp_ms) }}</td>
              <td>{{ message.partition }}</td>
              <td class="mono">{{ message.offset }}</td>
              <td class="preview-cell" :title="message.key ?? ''">{{ shortPreview(message.key) }}</td>
              <td class="preview-cell" :title="message.value ?? ''">{{ shortPreview(message.value) }}</td>
              <td class="nowrap">{{ message.headers?.length ?? message.header_count ?? 0 }} 个</td>
            </tr>
          </tbody>
        </table>
      </div>
    </article>

    <article v-if="selected" class="card detail-card">
      <div class="card-head">
        <div>
          <h4>消息详情 · Partition {{ selected.partition }} · Offset {{ selected.offset }}</h4>
          <p class="muted">
            Topic {{ selected.topic || props.topic }} · 时间 {{ formatTime(selected.timestamp_ms) }}
            · Key {{ formatBytes(selected.key_bytes) }} · Value {{ formatBytes(selected.value_bytes) }}
          </p>
        </div>
        <button class="btn small" type="button" @click="selectMessage(selected)">刷新消费状态</button>
      </div>

      <div class="payload-grid">
        <section>
          <h5>Key</h5>
          <pre class="payload">{{ prettyValue(selected.key) }}</pre>
        </section>
        <section>
          <h5>Value</h5>
          <pre class="payload value">{{ prettyValue(selected.value) }}</pre>
        </section>
      </div>

      <section class="headers-section">
        <h5>Headers（{{ selected.headers?.length ?? 0 }}）</h5>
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

      <section class="consumers-section">
        <div class="card-head">
          <div>
            <h5>哪些 Consumer Group 消费了这条消息</h5>
            <p class="muted">
              以 Topic Consumer Groups 的 committed offset 对比该消息 Offset 推断。
              Kafka 只保存 Group 的提交位点，不保存逐条消息的消费确认或业务处理结果。
            </p>
          </div>
        </div>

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
                </tr>
              </thead>
              <tbody>
                <tr v-for="group in consumers.groups" :key="group.group_id">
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
                </tr>
              </tbody>
            </table>
          </div>
          <p class="muted footnote">
            「本分区已分配」表示当前成员正在消费该 Partition，不代表已经处理该条消息；
            committed offset 可能由已下线成员提交，因此历史消费进度与当前活跃成员需分开看待。
          </p>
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

.card {
  padding: 12px 14px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--bg-card);
}

.card-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 10px;
}

.card-head h4 {
  margin: 0 0 4px;
  color: var(--text-1);
  font-size: 13px;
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

.search-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(160px, 1fr));
  gap: 8px;
  margin-bottom: 10px;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
  color: var(--text-2);
  font-size: 11px;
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

.error-inline {
  margin: 8px 0 0;
  color: var(--danger-fg);
  font-size: 11.5px;
}

.empty-line {
  padding: 10px 0;
  color: var(--text-2);
  font-size: 12px;
}

.table-wrap {
  overflow: auto;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
}

.result-table-wrap {
  max-height: 340px;
}

.data-table {
  width: 100%;
  border-collapse: collapse;
  font-size: 11.5px;
}

.data-table th {
  position: sticky;
  top: 0;
  z-index: 1;
  padding: 8px 9px;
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
  display: inline-flex;
  align-items: center;
  margin: 0 4px 3px 0;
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

.lag-positive {
  color: var(--warning);
}

.footnote {
  margin-top: 8px;
}

@media (max-width: 900px) {
  .search-grid,
  .payload-grid {
    grid-template-columns: minmax(0, 1fr);
  }

  .field.wide {
    grid-column: auto;
  }

  .search-foot,
  .card-head {
    flex-direction: column;
    align-items: flex-start;
  }
}
</style>
