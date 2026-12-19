<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import EmptyPanel from '../components/EmptyPanel.vue'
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
  getConsumerGroupDetail,
  groupStateClass,
  groupStateLabel,
  groupTypeLabel,
  listConsumerGroups,
  partitionLabel,
  progressPercent,
  type ConsumerGroupDetailResult,
  type ConsumerGroupOffset,
  type ConsumerGroupSummary,
} from '../groups'

const props = defineProps<{
  workbench?: boolean
  focusGroupId?: string
}>()

const groups = ref<ConsumerGroupSummary[]>([])
const groupsLoading = ref(false)
const groupsError = ref('')
const lastLoadedAt = ref<number | null>(null)
const groupSearch = ref('')

const selectedGroupId = ref('')
const detail = ref<ConsumerGroupDetailResult | null>(null)
const detailLoading = ref(false)
const detailError = ref('')
const offsetSearch = ref('')
const onlyLagging = ref(false)

let groupsSeq = 0
let detailSeq = 0
let disposed = false

const isConnected = computed(() => activeConnection.value?.runtime?.state === 'connected')
const connectionState = computed(() => activeConnection.value?.runtime?.state ?? 'disconnected')

const filteredGroups = computed(() => {
  const query = groupSearch.value.trim().toLowerCase()
  if (!query) return groups.value
  return groups.value.filter((group) => {
    return (
      group.group_id.toLowerCase().includes(query) ||
      group.state.toLowerCase().includes(query) ||
      group.group_type.toLowerCase().includes(query)
    )
  })
})

const filteredOffsets = computed(() => {
  if (!detail.value) return []
  const query = offsetSearch.value.trim().toLowerCase()
  return detail.value.offsets.filter((offset) => {
    if (onlyLagging.value && !(typeof offset.lag === 'number' && offset.lag > 0)) {
      return false
    }
    if (!query) return true
    return (
      offset.topic.toLowerCase().includes(query) ||
      String(offset.partition).includes(query) ||
      (offset.error ?? '').toLowerCase().includes(query)
    )
  })
})

const aggregateProgress = computed(() => {
  const value = detail.value?.summary.progress_percent
  return typeof value === 'number' && Number.isFinite(value) ? value : null
})

const totalOffsets = computed(() => detail.value?.offsets.length ?? 0)

function statusLabel(state: string): string {
  if (state === 'connected') return '已连接'
  if (state === 'error') return '连接失败'
  return '未连接'
}

function formatNumber(value?: number | null): string {
  if (value === null || value === undefined) return '—'
  return value.toLocaleString()
}

function formatPercent(value?: number | null): string {
  if (value === null || value === undefined || !Number.isFinite(value)) return '—'
  return `${value.toFixed(1)}%`
}

function formatTime(ms?: number | null): string {
  if (!ms) return '—'
  try {
    return new Date(ms).toLocaleString()
  } catch {
    return String(ms)
  }
}

function coordinatorText(): string {
  const coordinator = detail.value?.coordinator
  if (!coordinator) return '—'
  const rack = coordinator.rack ? ` · rack ${coordinator.rack}` : ''
  return `Broker ${coordinator.id} · ${coordinator.host}:${coordinator.port}${rack}`
}

function stateClass(state: string): string {
  return groupStateClass(state)
}

function stateText(state: string): string {
  return groupStateLabel(state)
}

function typeText(type: string): string {
  return groupTypeLabel(type)
}

function offsetProgress(offset: ConsumerGroupOffset): number | null {
  return progressPercent(offset.committed_offset, offset.log_end_offset)
}

function offsetLagText(offset: ConsumerGroupOffset): string {
  if (offset.lag === null || offset.lag === undefined) return '—'
  return formatNumber(offset.lag)
}

function offsetErrorText(offset: ConsumerGroupOffset): string {
  return offset.error ?? ''
}

function resetState(): void {
  groupsSeq += 1
  detailSeq += 1
  groups.value = []
  groupsLoading.value = false
  groupsError.value = ''
  lastLoadedAt.value = null
  groupSearch.value = ''
  selectedGroupId.value = ''
  detail.value = null
  detailLoading.value = false
  detailError.value = ''
  offsetSearch.value = ''
  onlyLagging.value = false
}

async function loadDetail(groupId: string): Promise<void> {
  if (!isConnected.value || !activeConnectionId.value || !groupId) return
  const connectionId = activeConnectionId.value
  const seq = ++detailSeq
  if (selectedGroupId.value !== groupId) detail.value = null
  selectedGroupId.value = groupId
  detailLoading.value = true
  detailError.value = ''
  try {
    const result = await getConsumerGroupDetail(connectionId, groupId)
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

async function loadGroups(): Promise<void> {
  if (!isConnected.value || !activeConnectionId.value) return
  const connectionId = activeConnectionId.value
  const seq = ++groupsSeq
  groupsLoading.value = true
  groupsError.value = ''
  try {
    const result = await listConsumerGroups(connectionId)
    if (seq !== groupsSeq || disposed) return
    groups.value = result.groups
    lastLoadedAt.value = result.queried_at_ms
    const nextGroupId = groups.value.some((group) => group.group_id === selectedGroupId.value)
      ? selectedGroupId.value
      : (groups.value[0]?.group_id ?? '')
    if (nextGroupId) {
      void loadDetail(nextGroupId)
    } else {
      detailSeq += 1
      selectedGroupId.value = ''
      detail.value = null
      detailLoading.value = false
      detailError.value = ''
      offsetSearch.value = ''
      onlyLagging.value = false
    }
  } catch (err) {
    if (seq !== groupsSeq || disposed) return
    groups.value = []
    groupsError.value = connectionErrorMessage(err)
    selectedGroupId.value = ''
    detailSeq += 1
    detail.value = null
    detailLoading.value = false
    detailError.value = ''
    lastLoadedAt.value = null
  } finally {
    if (seq === groupsSeq) groupsLoading.value = false
  }
}

async function refreshAll(): Promise<void> {
  if (!isConnected.value) return
  await loadConnections({ silent: true })
  if (isConnected.value) await loadGroups()
}

function selectGroup(groupId: string): void {
  if (!groupId) return
  offsetSearch.value = ''
  onlyLagging.value = false
  void loadDetail(groupId)
}

function refreshDetail(): void {
  if (!selectedGroupId.value) return
  void loadDetail(selectedGroupId.value)
}

function onClusterChange(event: Event): void {
  if (groupsLoading.value || detailLoading.value) return
  selectActiveConnection((event.target as HTMLSelectElement).value)
}

watch(
  () =>
    [
      activeConnectionId.value,
      activeConnection.value?.runtime?.state,
      activeConnection.value?.runtime?.connected_at_ms,
    ] as const,
  ([connectionId, state], previous) => {
    if (!previous || previous[0] !== connectionId) resetState()
    if (connectionId && state === 'connected') {
      if (props.workbench) {
        if (props.focusGroupId) void loadDetail(props.focusGroupId)
      } else {
        void loadGroups()
      }
    } else {
      resetState()
    }
  },
  { immediate: true },
)

watch(
  () => props.focusGroupId,
  (groupId) => {
    if (!props.workbench) return
    if (!groupId) {
      detailSeq += 1
      selectedGroupId.value = ''
      detail.value = null
      detailError.value = ''
      detailLoading.value = false
      return
    }
    if (groupId === selectedGroupId.value && detail.value?.group_id === groupId) return
    offsetSearch.value = ''
    onlyLagging.value = false
    void loadDetail(groupId)
  },
)

onMounted(() => {
  disposed = false
  if (!activeConnection.value) void loadConnections({ silent: true })
})

onUnmounted(() => {
  disposed = true
  groupsSeq += 1
  detailSeq += 1
})
</script>

<template>
  <section class="groups">
    <SectionHeader
      title="Consumer Groups"
      description="只读查看 Kafka Consumer Group 状态、成员分配、已提交 Offset、Log End Offset 与消费 Lag。"
    />

    <div v-if="!connectionConfigs.length" class="card">
      <EmptyPanel
        icon="users"
        title="连接 Kafka 集群后查看 Consumer Group"
        description="请先在 Kafka 集群页新建并连接 Kafka 集群，再回到 Consumer Groups 页查询真实消费组。"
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
            :disabled="groupsLoading || detailLoading"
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
        <span v-if="lastLoadedAt" class="updated-at">最近查询 {{ formatTime(lastLoadedAt) }}</span>
        <button
          class="btn small"
          type="button"
          :disabled="!isConnected || groupsLoading"
          @click="refreshAll"
        >
          {{ groupsLoading ? '查询中…' : '刷新列表' }}
        </button>
      </div>

      <EmptyPanel
        v-if="!isConnected"
        icon="users"
        title="当前集群尚未连接"
        :description="`集群「${activeConnection?.name ?? '未选择'}」当前状态：${statusLabel(connectionState)}。请先在 Kafka 集群页连接后再查询 Consumer Group。`"
      />

      <template v-else>
        <p class="readonly-banner">
          <strong>只读查询</strong>
          查询通过 Kafka Admin 只读接口读取 Group 描述、成员分配与提交 Offset；不会加入 Group、不会提交 Offset、不会重置 Offset，也不会修改 Group 状态或成员关系。Lag = max(Log End Offset − Committed Offset, 0)。
        </p>

        <p v-if="groupsError" class="banner error" role="alert">
          {{ groupsError }}
        </p>

        <div class="groups-layout" :class="{ workbench: workbench }">
          <aside v-if="!workbench" class="card group-list-card">
            <div class="card-head">
              <div>
                <h3>Consumer Groups</h3>
                <p class="muted">{{ groups.length }} 个 Group</p>
              </div>
              <button
                class="btn small"
                type="button"
                :disabled="groupsLoading"
                @click="loadGroups"
              >
                {{ groupsLoading ? '刷新中…' : '刷新' }}
              </button>
            </div>

            <input
              v-model="groupSearch"
              class="input search-input"
              type="search"
              autocomplete="off"
              placeholder="搜索 Group ID、状态或类型…"
              aria-label="搜索 Consumer Group"
            />

            <StatePanel
              v-if="groupsLoading && !groups.length"
              kind="loading"
              flat
              compact
              title="正在查询 Consumer Group…"
            />
            <StatePanel
              v-else-if="groupsError && !groups.length"
              kind="error"
              flat
              compact
              icon="users"
              title="查询 Consumer Group 失败"
              :description="groupsError"
            />
            <StatePanel
              v-else-if="!groups.length"
              kind="empty"
              flat
              compact
              icon="users"
              title="当前集群没有可查询的 Consumer Group"
              description="请先让业务 Consumer 启动并加入 Group。"
            />
            <StatePanel
              v-else-if="!filteredGroups.length"
              kind="empty"
              flat
              compact
              icon="users"
              title="没有符合搜索条件的 Consumer Group"
            />
            <div v-else class="group-list" role="listbox" aria-label="Consumer Group 列表">
              <button
                v-for="group in filteredGroups"
                :key="group.group_id"
                class="group-row"
                :class="{ selected: selectedGroupId === group.group_id }"
                type="button"
                role="option"
                :aria-selected="selectedGroupId === group.group_id"
                @click="selectGroup(group.group_id)"
              >
                <span class="group-id" :title="group.group_id">{{ group.group_id }}</span>
                <span class="group-meta">
                  <span class="state-badge" :class="stateClass(group.state)">
                    {{ stateText(group.state) }}
                  </span>
                  <span class="type-label">{{ typeText(group.group_type) }}</span>
                </span>
              </button>
            </div>
          </aside>

          <article class="card detail-card">
            <StatePanel
              v-if="detailLoading && !detail"
              kind="loading"
              flat
              title="正在读取 Consumer Group 详情…"
            />
            <StatePanel
              v-else-if="detailError"
              kind="error"
              flat
              icon="users"
              title="读取 Group 详情失败"
              :description="detailError"
            >
              <template #action>
                <button
                  v-if="selectedGroupId"
                  class="btn small"
                  type="button"
                  @click="refreshDetail"
                >
                  重试
                </button>
              </template>
            </StatePanel>
            <StatePanel
              v-else-if="!detail"
              kind="empty"
              flat
              icon="users"
              :title="workbench ? '从左侧选择 Consumer Group' : '选择一个 Consumer Group 查看详情'"
              description="详情展示 Group 状态、Coordinator、成员信息、成员分配的 Partition、已提交 Offset、Log End Offset（LEO）、Consumer Lag 与消费进度。"
            />

            <template v-else>
              <div class="detail-head">
                <div class="detail-title">
                  <h3>{{ detail.group_id }}</h3>
                  <div class="detail-badges">
                    <span class="state-badge" :class="stateClass(detail.state)">
                      {{ stateText(detail.state) }}
                    </span>
                    <span class="type-label">{{ typeText(detail.group_type) }}</span>
                    <span class="flag-label">
                      Simple Consumer Group：{{ detail.simple_consumer_group ? '是' : '否' }}
                    </span>
                  </div>
                </div>
                <button
                  class="btn small"
                  type="button"
                  :disabled="detailLoading"
                  @click="refreshDetail"
                >
                  {{ detailLoading ? '读取中…' : '刷新详情' }}
                </button>
              </div>

              <p class="muted detail-timestamp">
                查询时间 {{ formatTime(detail.queried_at_ms) }} · Group ID
                <code>{{ detail.group_id }}</code>
              </p>

              <div class="summary-grid">
                <div class="summary-item">
                  <span>Group 状态</span>
                  <strong>{{ stateText(detail.state) }}</strong>
                </div>
                <div class="summary-item">
                  <span>成员数</span>
                  <strong>{{ formatNumber(detail.summary.member_count) }}</strong>
                </div>
                <div class="summary-item">
                  <span>分配 Partition</span>
                  <strong>{{ formatNumber(detail.summary.assigned_partition_count) }}</strong>
                </div>
                <div class="summary-item">
                  <span>已提交 Partition</span>
                  <strong>
                    {{ formatNumber(detail.summary.committed_partition_count) }} /
                    {{ formatNumber(totalOffsets) }}
                  </strong>
                </div>
                <div class="summary-item">
                  <span>合计 Committed Offset</span>
                  <strong>{{ formatNumber(detail.summary.total_committed_offset) }}</strong>
                </div>
                <div class="summary-item">
                  <span>合计 Log End Offset</span>
                  <strong>{{ formatNumber(detail.summary.total_log_end_offset) }}</strong>
                </div>
                <div class="summary-item" :class="{ alert: detail.summary.total_lag > 0 }">
                  <span>合计 Consumer Lag</span>
                  <strong>{{ formatNumber(detail.summary.total_lag) }}</strong>
                </div>
                <div class="summary-item">
                  <span>协调者 Coordinator</span>
                  <strong class="summary-text">{{ coordinatorText() }}</strong>
                </div>
                <div class="summary-item">
                  <span>Partition Assignor</span>
                  <strong class="summary-text">{{ detail.partition_assignor || '—' }}</strong>
                </div>
                <div class="summary-item">
                  <span>Group 类型</span>
                  <strong>{{ typeText(detail.group_type) }}</strong>
                </div>
              </div>

              <div class="progress-card">
                <div class="progress-head">
                  <div>
                    <strong>消费进度</strong>
                    <span class="muted">按已提交 Offset 合计 / Log End Offset 合计近似</span>
                  </div>
                  <strong class="progress-value">{{ formatPercent(aggregateProgress) }}</strong>
                </div>
                <div class="progress-track" role="progressbar" :aria-valuenow="aggregateProgress ?? 0" aria-valuemin="0" aria-valuemax="100">
                  <div
                    class="progress-fill"
                    :style="{ width: `${aggregateProgress ?? 0}%` }"
                  ></div>
                </div>
                <p class="muted progress-note">
                  合计 {{ formatNumber(detail.summary.total_committed_offset) }} /
                  {{ formatNumber(detail.summary.total_log_end_offset) }}；
                  未提交 Offset 或 LEO 不可用的分区不计入进度分母的提交侧。进度为分区汇总近似值，单个分区请查看下表。
                </p>
              </div>

              <section class="detail-section">
                <div class="section-title-row">
                  <h4>成员与分配 Partition</h4>
                  <span class="muted">{{ detail.members.length }} 个成员</span>
                </div>
                <p v-if="!detail.members.length" class="muted section-empty">
                  当前 Group 没有活跃成员（通常表示 Empty / Dead 状态）；已提交 Offset 仍可在下方查看。
                </p>
                <div v-else class="members-list">
                  <div
                    v-for="member in detail.members"
                    :key="member.member_id"
                    class="member-card"
                  >
                    <div class="member-head">
                      <strong>{{ member.client_id || '—' }}</strong>
                      <span class="muted member-id" :title="member.member_id">{{ member.member_id }}</span>
                    </div>
                    <dl class="member-meta">
                      <div>
                        <dt>Client Host</dt>
                        <dd>{{ member.client_host || '—' }}</dd>
                      </div>
                      <div>
                        <dt>Group Instance ID</dt>
                        <dd>{{ member.group_instance_id || '—' }}</dd>
                      </div>
                    </dl>
                    <div class="assignment-row">
                      <span class="assignment-label">分配 Partition</span>
                      <div v-if="member.assigned_partitions.length" class="chips">
                        <span
                          v-for="assigned in member.assigned_partitions"
                          :key="`${assigned.topic}-${assigned.partition}`"
                          class="chip"
                        >
                          {{ partitionLabel(assigned) }}
                        </span>
                      </div>
                      <span v-else class="muted">未分配 Partition</span>
                    </div>
                  </div>
                </div>
              </section>

              <section class="detail-section">
                <div class="section-title-row">
                  <h4>Partition Offset · LEO · Lag</h4>
                  <span class="muted">{{ filteredOffsets.length }} / {{ totalOffsets }} 行</span>
                </div>
                <div v-if="totalOffsets" class="offset-toolbar">
                  <input
                    v-model="offsetSearch"
                    class="input search-input"
                    type="search"
                    autocomplete="off"
                    placeholder="搜索 Topic、Partition 或错误…"
                    aria-label="搜索 Offset 分区"
                  />
                  <label class="checkbox-label">
                    <input v-model="onlyLagging" type="checkbox" />
                    <span>只看 Lag &gt; 0</span>
                  </label>
                </div>
                <div v-if="!totalOffsets" class="list-state compact">
                  该 Group 没有已提交 Offset，也没有成员分配记录。
                </div>
                <div v-else-if="!filteredOffsets.length" class="list-state compact">
                  没有符合筛选条件的 Offset 分区。
                </div>
                <div v-else class="offset-table-wrap">
                  <table class="offset-table">
                    <thead>
                      <tr>
                        <th>Topic</th>
                        <th>Partition</th>
                        <th>Committed Offset</th>
                        <th>Log End Offset</th>
                        <th>Consumer Lag</th>
                        <th>消费进度</th>
                        <th>分配</th>
                        <th>错误</th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr v-for="offset in filteredOffsets" :key="`${offset.topic}-${offset.partition}`">
                        <td class="mono topic-cell" :title="offset.topic">{{ offset.topic }}</td>
                        <td class="mono">{{ offset.partition }}</td>
                        <td class="mono">{{ formatNumber(offset.committed_offset) }}</td>
                        <td class="mono">{{ formatNumber(offset.log_end_offset) }}</td>
                        <td class="mono" :class="{ 'lag-positive': (offset.lag ?? 0) > 0 }">
                          {{ offsetLagText(offset) }}
                        </td>
                        <td>
                          <div v-if="offsetProgress(offset) !== null" class="mini-progress">
                            <div class="mini-track">
                              <div
                                class="mini-fill"
                                :style="{ width: `${offsetProgress(offset) ?? 0}%` }"
                              ></div>
                            </div>
                            <span>{{ formatPercent(offsetProgress(offset)) }}</span>
                          </div>
                          <span v-else class="muted">—</span>
                        </td>
                        <td>
                          <span v-if="offset.assigned" class="chip small">已分配</span>
                          <span v-else class="muted">—</span>
                        </td>
                        <td class="error-cell" :title="offsetErrorText(offset)">
                          {{ offset.error || '—' }}
                        </td>
                      </tr>
                    </tbody>
                  </table>
                </div>
              </section>
            </template>
          </article>
        </div>
      </template>
    </template>
  </section>
</template>

<style scoped>
.groups {
  min-width: 0;
}

.card {
  padding: 16px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--bg-panel);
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

.updated-at {
  color: var(--text-3);
  font-size: 11px;
  white-space: nowrap;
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

.btn.small {
  padding: 4px 9px;
  font-size: 11.5px;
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

.banner.error {
  margin: 0 0 12px;
  padding: 9px 11px;
  border: 1px solid var(--danger-border);
  border-radius: var(--radius-md);
  color: var(--danger-fg);
  background: var(--danger-tint);
  font-size: 12px;
  line-height: 1.55;
  overflow-wrap: anywhere;
}

.groups-layout {
  display: grid;
  grid-template-columns: minmax(280px, 0.36fr) minmax(0, 1fr);
  gap: 14px;
  align-items: start;
}

.groups-layout.workbench {
  grid-template-columns: minmax(0, 1fr);
}

.group-list-card,
.detail-card {
  min-width: 0;
}

.card-head,
.detail-head,
.section-title-row {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 10px;
}

.card-head {
  margin-bottom: 10px;
}

.card-head h3,
.detail-head h3,
.member-head strong {
  margin: 0;
  color: var(--text-1);
  font-size: 14px;
  font-weight: 650;
}

.muted {
  margin: 0;
  color: var(--text-3);
  font-size: 12px;
  line-height: 1.55;
}

.search-input {
  margin-bottom: 8px;
}

.group-list {
  display: flex;
  flex-direction: column;
  gap: 4px;
  max-height: 620px;
  overflow: auto;
}

.group-row {
  display: flex;
  flex-direction: column;
  align-items: stretch;
  gap: 5px;
  width: 100%;
  padding: 8px 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  color: var(--text-1);
  background: var(--bg-app);
  text-align: left;
  cursor: pointer;
  font: inherit;
}

.group-row:hover {
  border-color: var(--border-strong);
  background: var(--bg-hover);
}

.group-row.selected {
  border-color: var(--accent);
  background: var(--accent-tint);
}

.group-row:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 1px;
}

.group-id {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: 11.5px;
  font-weight: 600;
}

.group-meta {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 5px;
}

.state-badge {
  display: inline-flex;
  align-items: center;
  padding: 2px 6px;
  border: 1px solid var(--border);
  border-radius: 999px;
  color: var(--text-2);
  background: var(--bg-hover);
  font-size: 10.5px;
  line-height: 1.4;
  white-space: nowrap;
}

.state-badge.ok {
  border-color: color-mix(in srgb, var(--success) 35%, transparent);
  color: var(--success);
  background: color-mix(in srgb, var(--success) 10%, transparent);
}

.state-badge.warn {
  border-color: color-mix(in srgb, var(--warning) 40%, transparent);
  color: var(--warning);
  background: color-mix(in srgb, var(--warning) 10%, transparent);
}

.state-badge.error {
  border-color: var(--danger-border);
  color: var(--danger-fg);
  background: var(--danger-tint);
}

.type-label,
.flag-label {
  color: var(--text-3);
  font-size: 10.5px;
}

.list-state,
.detail-state {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 6px;
  min-height: 240px;
  padding: 22px 14px;
  color: var(--text-3);
  font-size: 12.5px;
  line-height: 1.65;
  text-align: center;
}

.list-state.compact {
  min-height: 80px;
  padding: 14px;
  border: 1px dashed var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.error-text,
.error-state p {
  color: var(--danger-fg);
  overflow-wrap: anywhere;
}

.detail-state h3 {
  margin: 0;
  color: var(--text-1);
  font-size: 14px;
}

.detail-state p {
  max-width: 560px;
  margin: 0;
}

.detail-head {
  align-items: flex-start;
  margin-bottom: 4px;
}

.detail-title {
  min-width: 0;
}

.detail-title h3 {
  margin-bottom: 6px;
  overflow-wrap: anywhere;
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: 15px;
}

.detail-badges {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 7px;
}

.detail-timestamp {
  margin-bottom: 12px;
}

.detail-timestamp code {
  padding: 1px 5px;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  font-size: 10.5px;
  overflow-wrap: anywhere;
}

.summary-grid {
  display: grid;
  grid-template-columns: repeat(5, minmax(0, 1fr));
  gap: 8px;
}

.summary-item {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 0;
  padding: 8px 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.summary-item > span {
  color: var(--text-3);
  font-size: 10.5px;
}

.summary-item strong {
  color: var(--text-1);
  font-size: 12px;
  font-weight: 600;
  overflow-wrap: anywhere;
}

.summary-item.alert strong {
  color: var(--warning);
}

.summary-text {
  font-weight: 500 !important;
  font-size: 11px !important;
  line-height: 1.45;
}

.progress-card {
  margin-top: 12px;
  padding: 10px 11px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.progress-head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 10px;
}

.progress-head > div {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 6px;
}

.progress-head strong {
  color: var(--text-1);
  font-size: 12.5px;
}

.progress-value {
  font-size: 15px !important;
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
}

.progress-track,
.mini-track {
  overflow: hidden;
  border-radius: 999px;
  background: var(--bg-hover);
}

.progress-track {
  height: 7px;
  margin-top: 8px;
}

.progress-fill,
.mini-fill {
  height: 100%;
  border-radius: 999px;
  background: var(--accent);
}

.progress-note {
  margin-top: 6px;
  font-size: 10.5px;
}

.detail-section {
  margin-top: 14px;
  padding-top: 12px;
  border-top: 1px solid var(--border);
}

.section-title-row {
  align-items: baseline;
  margin-bottom: 8px;
}

.section-title-row h4 {
  margin: 0;
  color: var(--text-1);
  font-size: 12.5px;
  font-weight: 650;
}

.section-empty {
  padding: 10px;
  border: 1px dashed var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.members-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.member-card {
  padding: 9px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.member-head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 8px;
  margin-bottom: 6px;
}

.member-id {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: 10px;
}

.member-meta {
  display: flex;
  flex-wrap: wrap;
  gap: 6px 18px;
  margin: 0 0 7px;
}

.member-meta dt {
  margin-bottom: 1px;
  color: var(--text-3);
  font-size: 10px;
}

.member-meta dd {
  margin: 0;
  color: var(--text-1);
  font-size: 11px;
  overflow-wrap: anywhere;
}

.assignment-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
}

.assignment-label {
  color: var(--text-3);
  font-size: 10.5px;
}

.chips {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
}

.chip {
  display: inline-flex;
  align-items: center;
  max-width: 100%;
  padding: 2px 6px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  color: var(--text-1);
  background: var(--bg-hover);
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: 10.5px;
  overflow-wrap: anywhere;
}

.chip.small {
  padding: 1px 5px;
  font-family: inherit;
  font-size: 10px;
}

.offset-toolbar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 10px;
  margin-bottom: 8px;
}

.offset-toolbar .search-input {
  flex: 1 1 180px;
  min-width: 140px;
  margin-bottom: 0;
}

.checkbox-label {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  color: var(--text-2);
  font-size: 11.5px;
  white-space: nowrap;
}

.offset-table-wrap {
  overflow: auto;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.offset-table {
  width: 100%;
  min-width: 760px;
  border-collapse: collapse;
  font-size: 11.5px;
}

.offset-table th,
.offset-table td {
  padding: 7px 8px;
  border-bottom: 1px solid var(--border);
  text-align: left;
  vertical-align: middle;
  white-space: nowrap;
}

.offset-table th {
  color: var(--text-2);
  background: var(--bg-hover);
  font-size: 10.5px;
  font-weight: 600;
}

.offset-table tr:last-child td {
  border-bottom: 0;
}

.offset-table td.mono {
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
}

.topic-cell {
  max-width: 190px;
  overflow: hidden;
  text-overflow: ellipsis;
}

.lag-positive {
  color: var(--warning);
  font-weight: 600;
}

.mini-progress {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 96px;
}

.mini-track {
  flex: 1 1 auto;
  height: 5px;
}

.mini-progress span {
  color: var(--text-3);
  font-size: 10.5px;
  white-space: nowrap;
}

.error-cell {
  max-width: 220px;
  overflow: hidden;
  text-overflow: ellipsis;
  color: var(--danger-fg);
}

@media (max-width: 1200px) {
  .groups-layout {
    grid-template-columns: 1fr;
  }

  .summary-grid {
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }

  .group-list {
    max-height: 300px;
  }
}

@media (max-width: 760px) {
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

  .summary-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}
</style>
