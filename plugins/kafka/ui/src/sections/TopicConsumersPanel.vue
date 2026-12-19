<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from 'vue'
import {
  activeConnection,
  activeConnectionId,
  connectionErrorMessage,
} from '../connections'
import {
  listTopicConsumers,
  type TopicConsumerGroup,
  type TopicConsumersResult,
} from '../topicInsights'

const props = defineProps<{
  topic: string
}>()

const loading = ref(false)
const error = ref('')
const data = ref<TopicConsumersResult | null>(null)
const filter = ref('')
const expanded = ref<Set<string>>(new Set())
let seq = 0
let disposed = false

const isConnected = computed(() => activeConnection.value?.runtime?.state === 'connected')
const groups = computed(() => data.value?.groups ?? [])
const filteredGroups = computed(() => {
  const query = filter.value.trim().toLowerCase()
  if (!query) return groups.value
  return groups.value.filter(
    (group) =>
      group.group_id.toLowerCase().includes(query) ||
      group.state.toLowerCase().includes(query) ||
      group.members.some((member) => member.client_id.toLowerCase().includes(query)),
  )
})
const activeGroups = computed(() => groups.value.filter((group) => group.topic_member_count > 0).length)
const totalLag = computed(() => groups.value.reduce((sum, group) => sum + group.total_lag, 0))

function formatNumber(value?: number | null): string {
  if (value === null || value === undefined || !Number.isFinite(value)) return '—'
  return value.toLocaleString()
}

function stateLabel(state: string): string {
  switch (state.toLowerCase()) {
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
    default:
      return state || 'Unknown'
  }
}

function stateTone(state: string): string {
  switch (state.toLowerCase()) {
    case 'stable':
      return 'ok'
    case 'preparingrebalance':
    case 'completingrebalance':
      return 'warn'
    case 'dead':
      return 'error'
    default:
      return 'idle'
  }
}

function isExpanded(groupId: string): boolean {
  return expanded.value.has(groupId)
}

function toggleExpanded(groupId: string): void {
  const next = new Set(expanded.value)
  if (next.has(groupId)) next.delete(groupId)
  else next.add(groupId)
  expanded.value = next
}

function memberSummary(group: TopicConsumerGroup): string {
  if (!group.members.length) return '无活跃分配成员'
  return group.members.map((member) => member.client_id || member.member_id).join('、')
}

async function load(): Promise<void> {
  const connectionId = activeConnectionId.value
  if (!isConnected.value || !connectionId || !props.topic) return
  const current = ++seq
  loading.value = true
  error.value = ''
  try {
    const result = await listTopicConsumers(connectionId, props.topic)
    if (disposed || current !== seq) return
    data.value = result
    const nextExpanded = new Set(expanded.value)
    for (const groupId of nextExpanded) {
      if (!result.groups.some((group) => group.group_id === groupId)) nextExpanded.delete(groupId)
    }
    expanded.value = nextExpanded
  } catch (err) {
    if (disposed || current !== seq) return
    data.value = null
    error.value = connectionErrorMessage(err)
  } finally {
    if (!disposed && current === seq) loading.value = false
  }
}

watch(
  () => [activeConnectionId.value, activeConnection.value?.runtime?.state, props.topic] as const,
  () => {
    expanded.value = new Set()
    filter.value = ''
    void load()
  },
  { immediate: true },
)

onUnmounted(() => {
  disposed = true
  seq += 1
})
</script>

<template>
  <div class="consumers-panel">
    <article class="card info-card">
      <div class="card-head">
        <div>
          <h4>消费此 Topic 的 Consumer Groups</h4>
          <p class="muted">
            只读查询：通过 Kafka Admin 读取 Group 成员分配与 committed offset，不会加入 Group、提交或修改 Offset。
            当前活跃分配与历史已提交 Offset 的 Group 都会列出。
          </p>
        </div>
        <button class="btn small" type="button" :disabled="loading || !isConnected" @click="load">
          {{ loading ? '查询中…' : '刷新' }}
        </button>
      </div>
      <dl class="summary-grid">
        <div>
          <dt>Group 数量</dt>
          <dd>{{ groups.length }}</dd>
        </div>
        <div>
          <dt>当前有分配成员</dt>
          <dd>{{ activeGroups }}</dd>
        </div>
        <div>
          <dt>合计 Lag</dt>
          <dd>{{ formatNumber(totalLag) }}</dd>
        </div>
        <div>
          <dt>查询时间</dt>
          <dd>{{ data ? new Date(data.queried_at_ms).toLocaleString() : '—' }}</dd>
        </div>
      </dl>
    </article>

    <article class="card controls-card">
      <div class="controls-row">
        <input
          v-model="filter"
          class="input search-input"
          type="search"
          autocomplete="off"
          placeholder="筛选 Group ID、状态或 client_id…"
          aria-label="筛选 Topic Consumer Group"
        />
        <span class="muted">{{ filteredGroups.length }} / {{ groups.length }} 个 Group</span>
      </div>
    </article>

    <article v-if="loading && !data" class="card state-card">正在查询 Topic 下的 Consumer Groups…</article>
    <article v-else-if="error" class="card state-card error" role="alert">
      <strong>查询 Topic Consumer Groups 失败</strong>
      <p>{{ error }}</p>
      <button class="btn small" type="button" :disabled="loading" @click="load">重试</button>
    </article>
    <article v-else-if="!groups.length" class="card state-card">
      <strong>没有 Consumer Group 引用此 Topic</strong>
      <p class="muted">
        当前没有 Group 在此 Topic 上拥有成员分配或已提交 Offset。业务 Consumer 启动并提交 Offset 后刷新即可看到。
      </p>
    </article>
    <article v-else-if="!filteredGroups.length" class="card state-card">没有匹配的 Consumer Group。</article>

    <template v-else>
    <article v-for="group in filteredGroups" :key="group.group_id" class="card group-card">
      <div class="group-head">
        <div class="group-title">
          <h4>{{ group.group_id }}</h4>
          <div class="badges">
            <span class="tag" :class="stateTone(group.state)">{{ stateLabel(group.state) }}</span>
            <span class="tag">{{ group.group_type }}</span>
            <span v-if="group.simple_consumer_group" class="tag warn">Simple</span>
          </div>
        </div>
        <button class="btn small" type="button" @click="toggleExpanded(group.group_id)">
          {{ isExpanded(group.group_id) ? '收起详情' : '展开详情' }}
        </button>
      </div>

      <dl class="group-stats">
        <div>
          <dt>总成员数</dt>
          <dd>{{ group.member_count }}</dd>
        </div>
        <div>
          <dt>本 Topic 成员</dt>
          <dd>{{ group.topic_member_count }}</dd>
        </div>
        <div>
          <dt>已分配 Partition</dt>
          <dd>{{ group.assigned_partition_count }}</dd>
        </div>
        <div>
          <dt>已提交 Partition</dt>
          <dd>{{ group.committed_partition_count }}</dd>
        </div>
        <div>
          <dt>Max Lag</dt>
          <dd :class="{ 'lag-positive': group.max_lag > 0 }">{{ formatNumber(group.max_lag) }}</dd>
        </div>
        <div>
          <dt>合计 Lag</dt>
          <dd :class="{ 'lag-positive': group.total_lag > 0 }">{{ formatNumber(group.total_lag) }}</dd>
        </div>
      </dl>

      <p class="muted member-line">当前分配成员：{{ memberSummary(group) }}</p>

      <div v-if="isExpanded(group.group_id)" class="group-detail">
        <section>
          <h5>成员与分配 Partition</h5>
          <p v-if="!group.members.length" class="muted">当前没有成员分配到本 Topic（Group 可能为空闲状态）。</p>
          <div v-else class="member-grid">
            <div v-for="member in group.members" :key="member.member_id" class="member-card">
              <strong>{{ member.client_id || '—' }}</strong>
              <span class="muted mono">{{ member.client_host || '—' }}</span>
              <span class="muted member-id" :title="member.member_id">{{ member.member_id }}</span>
              <span class="chips">
                <code v-for="partition in member.assigned_partitions" :key="partition">
                  P{{ partition }}
                </code>
              </span>
            </div>
          </div>
        </section>

        <section>
          <h5>Partition Offset · LEO · Lag</h5>
          <div v-if="!group.offsets.length" class="muted">没有本 Topic 的 Offset 记录。</div>
          <div v-else class="table-wrap">
            <table class="data-table">
              <thead>
                <tr>
                  <th>Partition</th>
                  <th>Committed Offset</th>
                  <th>Log End Offset</th>
                  <th>Lag</th>
                  <th>当前分配</th>
                  <th>错误</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="offset in group.offsets" :key="offset.partition">
                  <td>{{ offset.partition }}</td>
                  <td class="mono">{{ formatNumber(offset.committed_offset) }}</td>
                  <td class="mono">{{ formatNumber(offset.log_end_offset) }}</td>
                  <td class="mono" :class="{ 'lag-positive': (offset.lag ?? 0) > 0 }">
                    {{ formatNumber(offset.lag) }}
                  </td>
                  <td>{{ offset.assigned ? '是' : '否' }}</td>
                  <td class="error-cell">{{ offset.error || '—' }}</td>
                </tr>
              </tbody>
            </table>
          </div>
        </section>
      </div>
    </article>
    </template>
  </div>
</template>

<style scoped>
.consumers-panel {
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

.card-head,
.group-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
}

.card-head h4,
.group-card h4 {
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

.summary-grid,
.group-stats {
  display: grid;
  gap: 8px;
  margin: 10px 0 0;
}

.summary-grid {
  grid-template-columns: repeat(4, minmax(0, 1fr));
}

.group-stats {
  grid-template-columns: repeat(6, minmax(0, 1fr));
}

.summary-grid > div,
.group-stats > div {
  min-width: 0;
  padding: 7px 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.summary-grid dt,
.group-stats dt {
  margin-bottom: 3px;
  color: var(--text-3);
  font-size: 10.5px;
}

.summary-grid dd,
.group-stats dd {
  margin: 0;
  overflow-wrap: anywhere;
  color: var(--text-1);
  font-size: 12px;
  font-weight: 600;
}

.controls-row {
  display: flex;
  align-items: center;
  gap: 10px;
}

.search-input {
  flex: 1;
  max-width: 460px;
}

.state-card {
  color: var(--text-2);
  font-size: 12px;
}

.state-card.error {
  border-color: var(--danger-border);
  color: var(--danger-fg);
}

.state-card p {
  margin: 6px 0 8px;
}

.badges {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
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

.tag.error {
  border-color: var(--danger-border);
  color: var(--danger-fg);
  background: var(--danger-tint);
}

.member-line {
  margin-top: 8px;
  overflow-wrap: anywhere;
}

.group-detail {
  display: flex;
  flex-direction: column;
  gap: 12px;
  margin-top: 10px;
  padding-top: 10px;
  border-top: 1px solid var(--border);
}

.group-detail h5 {
  margin: 0 0 6px;
  color: var(--text-1);
  font-size: 12px;
}

.member-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
  gap: 8px;
}

.member-card {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 0;
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
  font-size: 11.5px;
}

.member-id {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.chips {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
  margin-top: 2px;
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

.data-table th,
.data-table td {
  padding: 7px 9px;
  border-bottom: 1px solid var(--border);
  text-align: left;
  white-space: nowrap;
}

.data-table th {
  color: var(--text-2);
  background: var(--bg-app);
  font-size: 11px;
  font-weight: 600;
}

.data-table tr:last-child td {
  border-bottom: 0;
}

.mono {
  font-family: var(--font-mono);
}

.error-cell {
  max-width: 260px;
  overflow-wrap: anywhere;
  color: var(--danger-fg);
}

.lag-positive {
  color: var(--warning);
}

@media (max-width: 900px) {
  .summary-grid,
  .group-stats {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .group-head {
    flex-direction: column;
  }
}
</style>
