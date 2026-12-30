<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from 'vue'
import AppSelect, { type AppSelectOption } from '../components/AppSelect.vue'
import {
  activeConnection,
  activeConnectionId,
  connectionErrorMessage,
} from '../connections'
import {
  listTopicConsumers,
  type TopicConsumerGroup,
  type TopicConsumerOffset,
  type TopicConsumersResult,
} from '../topicInsights'
import { copyToClipboard } from '../clipboard'
import {
  filterSortTopicGroups,
  groupReferencesPartition,
  offsetMembers,
  offsetProgressPercent,
  paginate,
  topicGroupProgressPercent,
  type TopicGroupFilter,
  type TopicGroupSort,
} from '../topicInsightsView'

const props = defineProps<{
  topic: string
  focusPartition?: number | null
  focusGroupId?: string | null
  focusKey?: number
}>()

const emit = defineEmits<{
  (
    event: 'query-messages',
    payload: {
      topic: string
      partition: number
      offsetMode: 'latest' | 'offset'
      startOffset?: number | null
    },
  ): void
  (event: 'open-group', groupId: string): void
}>()

const PAGE_SIZE = 20

const loading = ref(false)
const error = ref('')
const data = ref<TopicConsumersResult | null>(null)
const filter = ref('')
const sortMode = ref<TopicGroupSort>('lag-desc')
const lagFilter = ref<TopicGroupFilter>('all')

const sortModeOptions: AppSelectOption[] = [
  { label: 'Total Lag 高 → 低', value: 'lag-desc' },
  { label: 'Total Lag 低 → 高', value: 'lag-asc' },
  { label: '成员数多 → 少', value: 'members-desc' },
  { label: 'Group ID', value: 'group-id' },
]

const lagFilterOptions: AppSelectOption[] = [
  { label: '全部 Group', value: 'all' },
  { label: '有 Lag（> 0）', value: 'has-lag' },
  { label: '无 Lag（= 0）', value: 'no-lag' },
  { label: '当前有分配成员', value: 'active' },
  { label: '当前无分配成员', value: 'inactive' },
]
const onlyFocusPartition = ref(true)
const page = ref(1)
const expanded = ref<Set<string>>(new Set())
const selectedOffsetRef = ref<{ groupId: string; partition: number } | null>(null)
const copyNotice = ref('')
let copyTimer: number | undefined
let seq = 0
let disposed = false

const isConnected = computed(() => activeConnection.value?.runtime?.state === 'connected')
const groups = computed(() => data.value?.groups ?? [])

const filteredGroups = computed(() =>
  filterSortTopicGroups(groups.value, {
    query: filter.value,
    sort: sortMode.value,
    filter: lagFilter.value,
    focusPartition: props.focusPartition,
    onlyFocusPartition:
      onlyFocusPartition.value &&
      props.focusPartition !== null &&
      props.focusPartition !== undefined,
  }),
)

const pagedGroups = computed(() => paginate(filteredGroups.value, page.value, PAGE_SIZE))

const selectedOffset = computed<{ group: TopicConsumerGroup; offset: TopicConsumerOffset } | null>(
  () => {
    const selection = selectedOffsetRef.value
    if (!selection) return null
    const group = groups.value.find((item) => item.group_id === selection.groupId)
    const offset = group?.offsets.find((item) => item.partition === selection.partition)
    if (!group || !offset) return null
    return { group, offset }
  },
)

const activeGroups = computed(() => groups.value.filter((group) => group.topic_member_count > 0).length)
const laggingGroupCount = computed(() => groups.value.filter((group) => group.total_lag > 0).length)
const totalLag = computed(() => groups.value.reduce((sum, group) => sum + group.total_lag, 0))

async function copyValue(value: string | number | null | undefined, label: string): Promise<void> {
  if (value === null || value === undefined || value === '') return
  const ok = await copyToClipboard(String(value))
  copyNotice.value = ok ? `已复制${label}：${value}` : `复制${label}失败，请手动选择文本`
  if (copyTimer) window.clearTimeout(copyTimer)
  copyTimer = window.setTimeout(() => {
    if (copyNotice.value.startsWith(ok ? '已复制' : '复制')) copyNotice.value = ''
  }, 2600)
}

function formatNumber(value?: number | null): string {
  if (value === null || value === undefined || !Number.isFinite(value)) return '—'
  return value.toLocaleString()
}

function formatPercent(value: number | null): string {
  if (value === null) return '—'
  return `${value.toFixed(1)}%`
}

function progressWidth(value: number | null): string {
  return value === null ? '0%' : `${Math.min(100, Math.max(0, value))}%`
}

function groupProgress(group: TopicConsumerGroup): number | null {
  return topicGroupProgressPercent(group)
}

function offsetProgress(offset: TopicConsumerOffset): number | null {
  return offsetProgressPercent(offset)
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

function partitionMembersLabel(group: TopicConsumerGroup, partition: number): string {
  const members = offsetMembers(group, partition)
  if (!members.length) return '无活跃成员分配'
  return members
    .map((member) => `${member.client_id || member.member_id}${member.client_host ? ` @ ${member.client_host}` : ''}`)
    .join('、')
}

function selectOffset(group: TopicConsumerGroup, offset: TopicConsumerOffset): void {
  selectedOffsetRef.value = { groupId: group.group_id, partition: offset.partition }
}

function closeOffsetDetail(): void {
  selectedOffsetRef.value = null
}

function queryMessages(
  partition: number,
  offsetMode: 'latest' | 'offset',
  startOffset?: number | null,
): void {
  emit('query-messages', {
    topic: props.topic,
    partition,
    offsetMode,
    startOffset: offsetMode === 'offset' ? (startOffset ?? null) : null,
  })
}

function openGroupDetail(groupId: string): void {
  emit('open-group', groupId)
}

function applyFocus(): void {
  const partition = props.focusPartition
  if (props.focusKey === undefined || partition === null || partition === undefined) return
  filter.value = ''
  onlyFocusPartition.value = true
  page.value = 1
  const next = new Set(expanded.value)
  for (const group of groups.value) {
    if (groupReferencesPartition(group, partition)) next.add(group.group_id)
  }
  if (props.focusGroupId) {
    next.add(props.focusGroupId)
    const target = groups.value.find((group) => group.group_id === props.focusGroupId)
    if (target?.offsets.some((offset) => offset.partition === partition)) {
      selectedOffsetRef.value = { groupId: props.focusGroupId, partition }
    }
  }
  expanded.value = next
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
    if (
      selectedOffsetRef.value &&
      !result.groups.some(
        (group) =>
          group.group_id === selectedOffsetRef.value?.groupId &&
          group.offsets.some((offset) => offset.partition === selectedOffsetRef.value?.partition),
      )
    ) {
      selectedOffsetRef.value = null
    }
    applyFocus()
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
    sortMode.value = 'lag-desc'
    lagFilter.value = 'all'
    onlyFocusPartition.value = true
    page.value = 1
    selectedOffsetRef.value = null
    void load()
  },
  { immediate: true },
)

watch([filter, sortMode, lagFilter, () => props.focusPartition, onlyFocusPartition], () => {
  page.value = 1
})

watch(
  () => props.focusKey,
  () => {
    applyFocus()
  },
  { immediate: true },
)

watch(
  () => props.focusGroupId,
  (groupId) => {
    if (!groupId || !groups.value.some((group) => group.group_id === groupId)) return
    const next = new Set(expanded.value)
    next.add(groupId)
    expanded.value = next
  },
)

onUnmounted(() => {
  disposed = true
  seq += 1
  if (copyTimer) window.clearTimeout(copyTimer)
})
</script>

<template>
  <div class="consumers-panel">
    <article class="card info-card">
      <div class="card-head">
        <div>
          <h4>
            消费此 Topic 的 Consumer Groups
            <button class="copy-inline" type="button" :aria-label="`复制 Topic ${topic}`" title="复制 Topic" @click="copyValue(topic, 'Topic')">⧉</button>
          </h4>
          <p class="muted">
            只读查询：通过 Kafka Admin 读取 Group 成员分配、committed offset 与 LEO，不会加入 Group、提交或修改 Offset。
            当前活跃分配与历史已提交 Offset 的 Group 都会列出。
          </p>
        </div>
        <button class="btn small" type="button" :disabled="loading || !isConnected" @click="load">
          {{ loading ? '查询中…' : '刷新' }}
        </button>
      </div>
      <p v-if="copyNotice" class="copy-notice" role="status">{{ copyNotice }}</p>
      <p class="semantic-note">
        Committed Offset 仅用于推断消费进度，不代表对应消息已成功执行业务逻辑；本面板不会加入业务 Consumer Group，也不会提交或重置 Offset。
      </p>
      <p v-if="focusPartition !== null && focusPartition !== undefined" class="focus-note">
        来自消息查询 / Consumer Group 排障：已聚焦 Partition {{ focusPartition }}
        <template v-if="focusGroupId"> · Group {{ focusGroupId }}</template>
        的 Consumer 分配与提交位点。
        <button
          v-if="onlyFocusPartition"
          class="btn small ghost"
          type="button"
          @click="onlyFocusPartition = false"
        >
          显示全部 Group
        </button>
        <button
          v-else
          class="btn small ghost"
          type="button"
          @click="onlyFocusPartition = true"
        >
          只看该 Partition 相关 Group
        </button>
      </p>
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
          <dt>有 Lag 的 Group</dt>
          <dd>{{ laggingGroupCount }}</dd>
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
          placeholder="筛选 Group ID、状态、client_id 或 member_id…"
          aria-label="筛选 Topic Consumer Group"
        />
        <label class="inline-field">
          <span>排序</span>
          <AppSelect
            v-model="sortMode"
            compact
            :options="sortModeOptions"
            aria-label="Group 排序"
          />
        </label>
        <label class="inline-field">
          <span>过滤</span>
          <AppSelect
            v-model="lagFilter"
            compact
            :options="lagFilterOptions"
            aria-label="Group 过滤"
          />
        </label>
        <span class="muted">
          显示 {{ pagedGroups.total }} / {{ groups.length }} 个 Group
        </span>
      </div>
    </article>

    <article v-if="data?.partial" class="card state-card warn" role="status">
      <strong>部分 Group 查询失败（{{ data.failed_group_count ?? 0 }} 个）</strong>
      <p>
        已保留成功查询的 Consumer Group；失败 Group 未展示。原始错误：{{ data.error || '未知错误' }}
      </p>
      <button class="btn small" type="button" :disabled="loading" @click="load">重试</button>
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
    <article v-else-if="!filteredGroups.length" class="card state-card">
      没有匹配当前条件的 Consumer Group。
    </article>

    <template v-else>
      <article v-for="group in pagedGroups.items" :key="group.group_id" class="card group-card">
        <div class="group-head">
          <div class="group-title">
            <h4>
              <button class="group-title-link mono" type="button" title="跳转 Group 详情" @click="openGroupDetail(group.group_id)">
                {{ group.group_id }}
              </button>
              <button class="copy-inline" type="button" :aria-label="`复制 Group ID ${group.group_id}`" title="复制 Group ID" @click="copyValue(group.group_id, 'Group ID')">⧉</button>
            </h4>
            <div class="badges">
              <span class="tag" :class="stateTone(group.state)">{{ stateLabel(group.state) }}</span>
              <span class="tag">{{ group.group_type }}</span>
              <span v-if="group.simple_consumer_group" class="tag warn">Simple</span>
              <span v-if="group.total_lag > 0" class="tag warn">Lag {{ formatNumber(group.total_lag) }}</span>
            </div>
          </div>
          <div class="group-actions">
            <button
              class="btn small ghost"
              type="button"
              @click="openGroupDetail(group.group_id)"
            >
              查看 Group 详情
            </button>
            <button class="btn small" type="button" @click="toggleExpanded(group.group_id)">
              {{ isExpanded(group.group_id) ? '收起详情' : '展开详情' }}
            </button>
          </div>
        </div>

        <dl class="group-stats">
          <div>
            <dt>Group 状态</dt>
            <dd>{{ stateLabel(group.state) }}</dd>
          </div>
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
            <dt>Total Lag</dt>
            <dd :class="{ 'lag-positive': group.total_lag > 0 }">{{ formatNumber(group.total_lag) }}</dd>
          </div>
        </dl>

        <div class="group-progress-row">
          <span class="muted">本 Topic 消费进度（Committed / LEO 近似）</span>
          <div class="progress-track" role="progressbar" :aria-valuenow="groupProgress(group) ?? 0" aria-valuemin="0" aria-valuemax="100">
            <div class="progress-fill" :style="{ width: progressWidth(groupProgress(group)) }"></div>
          </div>
          <span class="mono">{{ formatPercent(groupProgress(group)) }}</span>
        </div>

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
            <div class="section-head">
              <h5>Partition Offset · LEO · Lag</h5>
              <span class="muted">点击行查看 Offset 详情，或直接跳转消息查询</span>
            </div>
            <div v-if="!group.offsets.length" class="muted">没有本 Topic 的 Offset 记录。</div>
            <div v-else class="table-wrap">
              <table class="data-table">
                <thead>
                  <tr>
                    <th>Partition</th>
                    <th>Committed Offset</th>
                    <th>Log End Offset</th>
                    <th>Lag</th>
                    <th>消费进度</th>
                    <th>当前分配</th>
                    <th>错误</th>
                    <th>操作</th>
                  </tr>
                </thead>
                <tbody>
                  <tr
                    v-for="offset in group.offsets"
                    :key="offset.partition"
                    class="clickable-row"
                    :class="{
                      'focus-row': focusPartition === offset.partition,
                      selected:
                        selectedOffsetRef?.groupId === group.group_id &&
                        selectedOffsetRef?.partition === offset.partition,
                    }"
                    @click="selectOffset(group, offset)"
                  >
                    <td class="mono">
                      <button class="partition-link" type="button" title="跳转到消息查询" @click.stop="queryMessages(offset.partition, 'latest')">
                        {{ offset.partition }}
                      </button>
                    </td>
                    <td class="mono with-copy">
                      <span>{{ formatNumber(offset.committed_offset) }}</span>
                      <button
                        v-if="offset.committed_offset !== null && offset.committed_offset !== undefined"
                        class="copy-inline"
                        type="button"
                        aria-label="复制 Committed Offset"
                        title="复制 Committed Offset"
                        @click.stop="copyValue(offset.committed_offset, 'Committed Offset')"
                      >⧉</button>
                    </td>
                    <td class="mono with-copy">
                      <span>{{ formatNumber(offset.log_end_offset) }}</span>
                      <button
                        v-if="offset.log_end_offset !== null && offset.log_end_offset !== undefined"
                        class="copy-inline"
                        type="button"
                        aria-label="复制 Log End Offset"
                        title="复制 Log End Offset"
                        @click.stop="copyValue(offset.log_end_offset, 'Log End Offset')"
                      >⧉</button>
                    </td>
                    <td class="mono" :class="{ 'lag-positive': (offset.lag ?? 0) > 0 }">
                      {{ formatNumber(offset.lag) }}
                    </td>
                    <td class="progress-cell">
                      <div class="progress-track small">
                        <div class="progress-fill" :style="{ width: progressWidth(offsetProgress(offset)) }"></div>
                      </div>
                      <span class="mono">{{ formatPercent(offsetProgress(offset)) }}</span>
                    </td>
                    <td>{{ offset.assigned ? '是' : '否' }}</td>
                    <td class="error-cell">{{ offset.error || '—' }}</td>
                    <td class="row-actions" @click.stop>
                      <button class="btn small ghost" type="button" @click="selectOffset(group, offset)">
                        详情
                      </button>
                      <button
                        class="btn small ghost"
                        type="button"
                        @click="queryMessages(offset.partition, 'latest')"
                      >
                        查消息
                      </button>
                      <button
                        class="btn small ghost"
                        type="button"
                        :disabled="offset.committed_offset === null || offset.committed_offset === undefined"
                        :title="
                          offset.committed_offset === null || offset.committed_offset === undefined
                            ? '该 Partition 没有 Committed Offset'
                            : `按 Committed Offset ${offset.committed_offset} 精确查询消息`
                        "
                        @click="queryMessages(offset.partition, 'offset', offset.committed_offset)"
                      >
                        按 Offset 查
                      </button>
                    </td>
                  </tr>
                </tbody>
              </table>
            </div>
          </section>
        </div>
      </article>

      <div v-if="pagedGroups.pageCount > 1" class="pagination-row">
        <button
          class="btn small"
          type="button"
          :disabled="pagedGroups.page <= 1"
          @click="page = pagedGroups.page - 1"
        >
          上一页
        </button>
        <span class="muted">
          第 {{ pagedGroups.page }} / {{ pagedGroups.pageCount }} 页 · 共 {{ pagedGroups.total }} 个 Group · 每页 {{ PAGE_SIZE }} 个
        </span>
        <button
          class="btn small"
          type="button"
          :disabled="pagedGroups.page >= pagedGroups.pageCount"
          @click="page = pagedGroups.page + 1"
        >
          下一页
        </button>
      </div>
    </template>

    <article v-if="selectedOffset" class="card offset-detail-card">
      <div class="card-head">
        <div>
          <h4>
            Offset 详情 · {{ selectedOffset.group.group_id }} · Partition {{ selectedOffset.offset.partition }}
          </h4>
          <p class="muted">
            Topic {{ topic }} · 只读查询结果，来自 Kafka Admin 的 Group 提交位点与 ListOffsets LEO。
          </p>
        </div>
        <button class="btn small" type="button" @click="closeOffsetDetail">关闭</button>
      </div>
      <dl class="detail-grid">
        <div class="span-2">
          <dt>Group ID</dt>
          <dd class="mono with-copy">
            <span>{{ selectedOffset.group.group_id }}</span>
            <button class="copy-inline" type="button" title="复制 Group ID" @click="copyValue(selectedOffset.group.group_id, 'Group ID')">⧉</button>
          </dd>
        </div>
        <div class="span-2">
          <dt>Topic</dt>
          <dd class="mono with-copy">
            <span>{{ topic }}</span>
            <button class="copy-inline" type="button" title="复制 Topic" @click="copyValue(topic, 'Topic')">⧉</button>
          </dd>
        </div>
        <div>
          <dt>Group 状态</dt>
          <dd>
            <span class="tag" :class="stateTone(selectedOffset.group.state)">
              {{ stateLabel(selectedOffset.group.state) }}
            </span>
          </dd>
        </div>
        <div>
          <dt>成员数量</dt>
          <dd>
            {{ selectedOffset.group.member_count }}（本 Topic {{ selectedOffset.group.topic_member_count }}）
          </dd>
        </div>
        <div>
          <dt>Group Total Lag</dt>
          <dd :class="{ 'lag-positive': selectedOffset.group.total_lag > 0 }">
            {{ formatNumber(selectedOffset.group.total_lag) }}
          </dd>
        </div>
        <div>
          <dt>Committed Offset</dt>
          <dd class="mono with-copy">
            <span>{{ formatNumber(selectedOffset.offset.committed_offset) }}</span>
            <button
              v-if="selectedOffset.offset.committed_offset !== null && selectedOffset.offset.committed_offset !== undefined"
              class="copy-inline"
              type="button"
              title="复制 Committed Offset"
              @click="copyValue(selectedOffset.offset.committed_offset, 'Committed Offset')"
            >⧉</button>
          </dd>
        </div>
        <div>
          <dt>Log End Offset</dt>
          <dd class="mono with-copy">
            <span>{{ formatNumber(selectedOffset.offset.log_end_offset) }}</span>
            <button
              v-if="selectedOffset.offset.log_end_offset !== null && selectedOffset.offset.log_end_offset !== undefined"
              class="copy-inline"
              type="button"
              title="复制 Log End Offset"
              @click="copyValue(selectedOffset.offset.log_end_offset, 'Log End Offset')"
            >⧉</button>
          </dd>
        </div>
        <div>
          <dt>Partition Lag</dt>
          <dd class="mono" :class="{ 'lag-positive': (selectedOffset.offset.lag ?? 0) > 0 }">
            {{ formatNumber(selectedOffset.offset.lag) }}
          </dd>
        </div>
        <div>
          <dt>Partition 消费进度</dt>
          <dd>
            {{ formatPercent(offsetProgress(selectedOffset.offset)) }}
          </dd>
        </div>
        <div>
          <dt>是否已分配</dt>
          <dd>{{ selectedOffset.offset.assigned ? '是' : '否' }}</dd>
        </div>
        <div class="span-2">
          <dt>当前分配成员</dt>
          <dd>{{ partitionMembersLabel(selectedOffset.group, selectedOffset.offset.partition) }}</dd>
        </div>
        <div class="span-2">
          <dt>错误</dt>
          <dd class="error-cell">{{ selectedOffset.offset.error || '—' }}</dd>
        </div>
      </dl>
      <p class="semantic-note">
        Committed Offset 仅表示 Group 已提交的消费位点，用于推断消费进度，不代表该位点之前的消息业务逻辑已成功执行。
      </p>
      <div class="detail-actions">
        <button
          class="btn small"
          type="button"
          @click="queryMessages(selectedOffset.offset.partition, 'latest')"
        >
          查询该 Partition 最新消息
        </button>
        <button
          class="btn small primary"
          type="button"
          :disabled="
            selectedOffset.offset.committed_offset === null ||
            selectedOffset.offset.committed_offset === undefined
          "
          @click="
            queryMessages(
              selectedOffset.offset.partition,
              'offset',
              selectedOffset.offset.committed_offset,
            )
          "
        >
          按 Committed Offset 查询消息
        </button>
        <button
          class="btn small"
          type="button"
          @click="openGroupDetail(selectedOffset.group.group_id)"
        >
          跳转 Group 详情
        </button>
      </div>
    </article>
  </div>
</template>

<style scoped>
.consumers-panel {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.group-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
}

.group-actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 6px;
}

.group-card h4 {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 4px;
  margin: 0 0 4px;
  color: var(--text-1);
  font-size: 13px;
}

.group-title-link,
.partition-link {
  padding: 0;
  border: 0;
  color: var(--accent);
  background: transparent;
  font: inherit;
  text-align: left;
  cursor: pointer;
}

.group-title-link:hover,
.partition-link:hover {
  text-decoration: underline;
}

.copy-inline {
  padding: 1px 4px;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  color: var(--text-3);
  background: transparent;
  font-size: 11px;
  line-height: 1.2;
  cursor: pointer;
}

.copy-inline:hover {
  color: var(--accent);
  border-color: color-mix(in srgb, var(--accent) 30%, transparent);
  background: var(--accent-tint);
}

.with-copy {
  display: flex;
  align-items: center;
  gap: 4px;
  white-space: nowrap;
}

.copy-notice {
  margin: 8px 0 0;
  padding: 6px 9px;
  border: 1px solid color-mix(in srgb, var(--success) 30%, transparent);
  border-radius: var(--radius-md);
  color: var(--success);
  font-size: 11.5px;
}

.muted {
  margin: 0;
  color: var(--text-3);
  font-size: 11.5px;
  line-height: 1.55;
}

.semantic-note {
  margin: 8px 0 0;
  padding: 7px 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  color: var(--text-2);
  background: var(--bg-app);
  font-size: 11.5px;
  line-height: 1.55;
}

.focus-note {
  margin: 8px 0 0;
  padding: 7px 9px;
  border: 1px solid color-mix(in srgb, var(--accent) 30%, transparent);
  border-radius: var(--radius-md);
  color: var(--text-2);
  background: var(--accent-tint);
  font-size: 11.5px;
  line-height: 1.5;
}

.focus-note .btn {
  margin-left: 6px;
}

.summary-grid,
.group-stats {
  display: grid;
  gap: 8px;
  margin: 10px 0 0;
}

.summary-grid {
  grid-template-columns: repeat(5, minmax(0, 1fr));
}

.group-stats {
  grid-template-columns: repeat(7, minmax(0, 1fr));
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
  flex-wrap: wrap;
  align-items: center;
  gap: 10px;
}

.inline-field {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  color: var(--text-2);
  font-size: 11.5px;
}

.compact-select {
  width: auto;
  min-width: 140px;
}

.search-input {
  flex: 1 1 240px;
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

.state-card.warn {
  border-color: color-mix(in srgb, var(--warning) 38%, transparent);
  color: var(--text-1);
  background: color-mix(in srgb, var(--warning) 8%, var(--bg-panel));
}

.state-card p {
  margin: 6px 0 8px;
}

.badges {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
}

.group-progress-row {
  display: grid;
  grid-template-columns: minmax(0, auto) minmax(120px, 1fr) auto;
  align-items: center;
  gap: 8px;
  margin-top: 10px;
}

.progress-track {
  height: 6px;
  overflow: hidden;
  border-radius: var(--radius-pill);
  background: var(--bg-hover);
}

.progress-track.small {
  width: 80px;
  height: 5px;
  display: inline-block;
  margin-right: 6px;
  vertical-align: middle;
}

.progress-fill {
  height: 100%;
  border-radius: inherit;
  background: var(--accent);
}

.progress-cell {
  white-space: nowrap;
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

.data-table tr.focus-row {
  background: var(--accent-tint);
}

.data-table tr.selected {
  background: color-mix(in srgb, var(--accent) 12%, transparent);
}

.clickable-row {
  cursor: pointer;
}

.clickable-row:hover {
  background: var(--bg-hover);
}

.row-actions {
  white-space: nowrap;
}

.row-actions .btn {
  margin-right: 2px;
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

.pagination-row {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 10px;
}

.offset-detail-card {
  border-color: color-mix(in srgb, var(--accent) 30%, transparent);
}

.detail-grid {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 8px;
  margin: 10px 0 0;
}

.detail-grid > div {
  min-width: 0;
  padding: 8px 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.detail-grid .span-2 {
  grid-column: span 2;
}

.detail-grid dt {
  margin-bottom: 3px;
  color: var(--text-3);
  font-size: 10.5px;
}

.detail-grid dd {
  margin: 0;
  overflow-wrap: anywhere;
  color: var(--text-1);
  font-size: 12px;
}

.detail-actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 6px;
  margin-top: 10px;
}

@media (max-width: 900px) {
  .summary-grid,
  .group-stats,
  .detail-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .group-head {
    flex-direction: column;
  }

  .group-progress-row {
    grid-template-columns: 1fr auto;
  }

  .group-progress-row .muted {
    grid-column: 1 / -1;
  }
}
</style>
