<script setup lang="ts">
import { computed, watch } from 'vue'
import SectionHeader from '../components/SectionHeader.vue'
import StatePanel from '../components/StatePanel.vue'
import PluginIcon from '../components/PluginIcon.vue'
import { formatTimestamp, type ConnectionConfigView } from '../connections'
import type { ConsumeRuntimeStatus } from '../consumeStatus'
import { favoritesFor, recentGroupsFor, recentTopicsFor } from '../resourcePrefs'
import { consumeActivityFor, produceActivityFor } from '../activity'
import { formatUptime, sidecarHealth, sidecarHealthError, sidecarRuntime } from '../sidecar'
import {
  clusterHealth as health,
  clusterHealthError as healthError,
  clusterHealthLoading as healthLoading,
  groupList,
  groupOverview,
  groupOverviewError,
  groupOverviewLoading,
  groupOverviewProgress,
  loadGroupOverview,
  refreshClusterSnapshot,
  syncClusterSnapshot,
} from '../clusterSnapshot'

type OverviewWorkspace =
  | 'overview'
  | 'topic'
  | 'produce'
  | 'consume'
  | 'groups'
  | 'brokers'
  | 'clusters'
  | 'settings'
type TopicShortcutWorkspace = 'topic' | 'produce' | 'consume'
type MetricTone = 'neutral' | 'ok' | 'warn' | 'danger' | 'muted'

interface MetricItem {
  key: string
  label: string
  value: string
  sub: string
  tone: MetricTone
}

const props = defineProps<{
  connection: ConnectionConfigView | null
  connectionCount: number
  connectedCount: number
  consume: ConsumeRuntimeStatus
  selectedTopic?: string
}>()

const emit = defineEmits<{
  (event: 'open', workspace: OverviewWorkspace): void
  (event: 'toggle-connection', connection: ConnectionConfigView): void
  (event: 'open-topic', topic: string, workspace: TopicShortcutWorkspace): void
  (event: 'open-group', groupId: string): void
  (event: 'stop-consume'): void
}>()

const connectionState = computed(() => props.connection?.runtime?.state ?? 'disconnected')
const connected = computed(() => connectionState.value === 'connected')
const connectionLabel = computed(() => {
  if (connectionState.value === 'connected') return '已连接'
  if (connectionState.value === 'error') return '连接失败'
  return '未连接'
})
const clusterId = computed(() => props.connection?.connection_id ?? '')
const refreshing = computed(() => healthLoading.value)
const lastUpdatedAt = computed(() => health.value?.queried_at_ms ?? 0)

/** 与 App 共用的一次性健康快照；不加载 Topic / Group 全量列表。 */
watch(
  () =>
    [
      clusterId.value,
      connectionState.value,
      props.connection?.runtime?.connected_at_ms ?? null,
    ] as const,
  ([connectionId, state, connectedAt]) => {
    syncClusterSnapshot(connectionId, !!connectionId && state === 'connected', connectedAt ?? null)
  },
  { immediate: true },
)

function refreshDashboard(): void {
  if (connected.value) refreshClusterSnapshot(clusterId.value)
}

function formatNumber(value: number): string {
  if (!Number.isFinite(value)) return '—'
  return value.toLocaleString()
}

function formatClock(ms: number): string {
  if (!ms) return '—'
  try {
    return new Date(ms).toLocaleTimeString()
  } catch {
    return '—'
  }
}

function formatRelativeTime(ms: number): string {
  if (!ms) return '—'
  const diff = Date.now() - ms
  if (diff < 60_000) return '刚刚'
  if (diff < 3_600_000) return `${Math.floor(diff / 60_000)} 分钟前`
  if (diff < 86_400_000) return `${Math.floor(diff / 3_600_000)} 小时前`
  return formatTimestamp(ms)
}

function unavailableMetric(sub: string): Pick<MetricItem, 'value' | 'sub' | 'tone'> {
  return { value: '—', sub, tone: 'muted' }
}

function loadingMetric(): Pick<MetricItem, 'value' | 'sub' | 'tone'> {
  return { value: '…', sub: '正在读取 Kafka Metadata', tone: 'muted' }
}

const brokerMetric = computed(() => {
  if (!connected.value) return unavailableMetric('集群未连接')
  if (health.value) {
    return {
      value: formatNumber(health.value.brokers.length),
      sub: 'Kafka Metadata 在线 Broker',
      tone: 'neutral' as MetricTone,
    }
  }
  if (healthLoading.value) return loadingMetric()
  if (healthError.value) return unavailableMetric('健康快照不可用')
  return unavailableMetric('未获取')
})

const topicMetric = computed(() => {
  if (!connected.value) return unavailableMetric('集群未连接')
  if (health.value) {
    return {
      value: formatNumber(health.value.topic_count),
      sub:
        health.value.internal_topic_count > 0
          ? `含内部 Topic ${formatNumber(health.value.internal_topic_count)} 个`
          : '点击进入 Topics 工作区',
      tone: 'neutral' as MetricTone,
    }
  }
  if (healthLoading.value) return loadingMetric()
  if (healthError.value) return unavailableMetric('健康快照不可用')
  return unavailableMetric('未获取')
})

const partitionMetric = computed(() => {
  if (!connected.value) return unavailableMetric('集群未连接')
  if (health.value) {
    return {
      value: formatNumber(health.value.partition_count),
      sub: `${formatNumber(health.value.topic_count)} 个 Topic 合计`,
      tone: 'neutral' as MetricTone,
    }
  }
  if (healthLoading.value) return loadingMetric()
  if (healthError.value) return unavailableMetric('健康快照不可用')
  return unavailableMetric('未获取')
})

/** Group 数量仅在用户访问过 Groups 工作区后展示已加载值，启动期不触发请求。 */
const groupMetric = computed(() => {
  if (!connected.value) return unavailableMetric('集群未连接')
  if (groupList.value) {
    return {
      value: formatNumber(groupList.value.groups.length),
      sub: 'Consumer Group 列表（已加载）',
      tone: 'neutral' as MetricTone,
    }
  }
  if (groupOverview.value) {
    return {
      value: formatNumber(groupOverview.value.total_group_count ?? groupOverview.value.groups.length),
      sub: 'Consumer Group 概览（已加载）',
      tone: 'neutral' as MetricTone,
    }
  }
  return unavailableMetric('进入 Consumer Groups 按需加载')
})

const offlineMetric = computed(() => {
  if (!connected.value) return unavailableMetric('集群未连接')
  if (health.value) {
    const count = health.value.offline_partitions
    return {
      value: formatNumber(count),
      sub: count > 0 ? '存在无 Leader / 异常分区' : '无离线分区',
      tone: (count > 0 ? 'danger' : 'ok') as MetricTone,
    }
  }
  if (healthLoading.value) return loadingMetric()
  if (healthError.value) return unavailableMetric('健康快照不可用')
  return unavailableMetric('未获取')
})

const urpMetric = computed(() => {
  if (!connected.value) return unavailableMetric('集群未连接')
  if (health.value) {
    const count = health.value.under_replicated_partitions
    return {
      value: formatNumber(count),
      sub: count > 0 ? 'ISR 少于副本数' : 'ISR 与副本同步',
      tone: (count > 0 ? 'warn' : 'ok') as MetricTone,
    }
  }
  if (healthLoading.value) return loadingMetric()
  if (healthError.value) return unavailableMetric('健康快照不可用')
  return unavailableMetric('未获取')
})

const metrics = computed<MetricItem[]>(() => [
  { key: 'brokers', label: 'Online Brokers', ...brokerMetric.value },
  { key: 'topics', label: 'Topics', ...topicMetric.value },
  { key: 'partitions', label: 'Partitions', ...partitionMetric.value },
  { key: 'groups', label: 'Consumer Groups', ...groupMetric.value },
  { key: 'offline', label: 'Offline Partitions', ...offlineMetric.value },
  { key: 'urp', label: 'Under Replicated Partitions', ...urpMetric.value },
])

const healthTone = computed<MetricTone>(() => {
  if (!connected.value || !health.value) return 'muted'
  if (health.value.offline_partitions > 0) return 'danger'
  if (health.value.under_replicated_partitions > 0) return 'warn'
  return 'ok'
})

const healthBadgeLabel = computed(() => {
  if (!connected.value) return '集群未连接'
  if (health.value) {
    if (health.value.offline_partitions > 0) return `Offline ${health.value.offline_partitions}`
    if (health.value.under_replicated_partitions > 0) {
      return `URP ${health.value.under_replicated_partitions}`
    }
    return 'Metadata 正常'
  }
  if (healthLoading.value) return '加载中'
  if (healthError.value) return '不可用'
  return '未获取'
})

const healthBadgeClass = computed(() => {
  if (!connected.value) return 'idle'
  if (health.value) {
    if (healthTone.value === 'ok') return 'ok'
    if (healthTone.value === 'warn') return 'warn'
    if (healthTone.value === 'danger') return 'error'
  }
  if (healthLoading.value) return 'idle'
  return healthError.value ? 'error' : 'idle'
})

const partitionBar = computed(() => {
  const value = health.value
  if (!value || value.partition_count <= 0) return null
  const total = value.partition_count
  const offline = Math.min(value.offline_partitions, total)
  const healthy = Math.min(value.healthy_partitions, Math.max(0, total - offline))
  const underOnly = Math.max(0, total - offline - healthy)
  return {
    healthy: (healthy / total) * 100,
    under: (underOnly / total) * 100,
    offline: (offline / total) * 100,
  }
})

const urpOnlyCount = computed(() => {
  const value = health.value
  if (!value) return 0
  return Math.max(0, value.partition_count - value.healthy_partitions - value.offline_partitions)
})

const issuePreview = computed(() => health.value?.issue_partitions.slice(0, 6) ?? [])

/**
 * Consumer Lag Top N：仅在用户点击加载或访问过 Groups 工作区后展示真实概览排行。
 * 采用与 Groups 工作区共享的渐进批量概览，部分失败时如实标注已加载数量，不生成假数据。
 */
const TOP_LAG_LIMIT = 5
const topLagRows = computed(() => {
  const groups = groupOverview.value?.groups ?? []
  return groups
    .filter((group) => !group.error && group.lag_known_partition_count > 0 && group.total_lag > 0)
    .sort((a, b) => b.total_lag - a.total_lag || a.group_id.localeCompare(b.group_id))
    .slice(0, TOP_LAG_LIMIT)
})
const topLagLoadedCount = computed(() => groupOverview.value?.groups.length ?? 0)
const topLagTotalCount = computed(
  () => groupOverview.value?.total_group_count ?? groupOverviewProgress.value.total ?? 0,
)
const topLagPartial = computed(
  () =>
    Boolean(groupOverview.value?.partial) ||
    groupOverviewProgress.value.failed > 0 ||
    Boolean(groupOverviewError.value),
)
const topLagLoading = computed(() => groupOverviewLoading.value)

function loadTopLag(): void {
  if (!connected.value) return
  void loadGroupOverview(clusterId.value)
}

const sidecarLabel = computed(() => {
  if (sidecarRuntime.value?.phase === 'error') return 'Sidecar 异常'
  if (sidecarHealthError.value) return 'Sidecar 不可用'
  if (!sidecarHealth.value) return 'Sidecar 检测中'
  if (sidecarHealth.value.simulated) return 'Sidecar 联调中（模拟）'
  if (sidecarHealth.value.real_kafka) return 'Sidecar 运行中'
  return 'Sidecar 已连接 · Kafka 未启用'
})

const sidecarTone = computed<MetricTone>(() => {
  if (sidecarRuntime.value?.phase === 'error' || sidecarHealthError.value) return 'danger'
  if (!sidecarHealth.value) return 'muted'
  if (sidecarHealth.value.simulated || !sidecarHealth.value.real_kafka) return 'warn'
  return 'ok'
})

const sidecarBadgeClass = computed(() => {
  if (sidecarTone.value === 'ok') return 'ok'
  if (sidecarTone.value === 'warn') return 'warn'
  if (sidecarTone.value === 'danger') return 'error'
  return 'idle'
})

const sidecarDotClass = computed(() => {
  if (sidecarTone.value === 'ok') return 'healthy'
  if (sidecarTone.value === 'warn') return 'under'
  if (sidecarTone.value === 'danger') return 'offline'
  return 'idle'
})

const sidecarBackendLabel = computed(() => {
  const value = sidecarHealth.value
  if (!value) return '—'
  if (value.simulated) return `simulated（${value.backend}）`
  if (value.real_kafka) return 'rdkafka（真实 Kafka）'
  return `${value.backend}（未启用真实 Kafka）`
})

const quickEntries: { id: OverviewWorkspace; title: string; desc: string; icon: 'list' | 'send' | 'play' | 'users' | 'server' | 'settings' }[] = [
  { id: 'topic', title: 'Topics', desc: '搜索、收藏并查看分区与配置', icon: 'list' },
  { id: 'produce', title: '消息生产', desc: '单条发送、批量导入与模板', icon: 'send' },
  { id: 'consume', title: '消息消费', desc: '调试消费、分屏联调与消息对比', icon: 'play' },
  { id: 'groups', title: 'Consumer Groups', desc: '成员分配、Lag 与排障', icon: 'users' },
  { id: 'brokers', title: 'Brokers', desc: 'Broker 节点与 Leader / ISR 分布', icon: 'server' },
  { id: 'clusters', title: 'Kafka 集群', desc: '连接配置、测试与切换', icon: 'settings' },
]

const produceRecords = computed(() => produceActivityFor(clusterId.value))
const recentProduces = computed(() => produceRecords.value.slice(0, 3))
const consumeRecords = computed(() => consumeActivityFor(clusterId.value))
const recentConsumes = computed(() => consumeRecords.value.slice(0, 3))
const recentTopics = computed(() => recentTopicsFor(clusterId.value).slice(0, 8))
const recentGroups = computed(() => recentGroupsFor(clusterId.value).slice(0, 6))
const favoriteTopicSet = computed(() => new Set(favoritesFor(clusterId.value).topics))

function consumeStateLabel(state: string): string {
  switch (state) {
    case 'running':
      return '运行中'
    case 'paused':
      return '已暂停'
    case 'starting':
      return '启动中'
    case 'stopping':
      return '停止中'
    case 'finished':
      return '已完成'
    case 'stopped':
      return '已停止'
    case 'error':
      return '异常'
    default:
      return '未开始'
  }
}

function consumeToneClass(state: string): string {
  if (state === 'error') return 'error'
  if (state === 'paused' || state === 'starting' || state === 'stopping') return 'warn'
  if (state === 'running') return 'ok'
  return 'idle'
}
</script>

<template>
  <section class="overview">
    <SectionHeader
      title="Kafka 调试工作台"
      description="集群健康总览与工作区快捷入口。"
    >
      <template #actions>
        <span v-if="connection && connected && lastUpdatedAt" class="updated-at">
          更新于 {{ formatClock(lastUpdatedAt) }}
        </span>
        <button
          v-if="connection"
          class="btn small refresh-btn"
          type="button"
          :disabled="!connected || refreshing"
          @click="refreshDashboard"
        >
          <PluginIcon name="refresh" :size="13" />
          <span>{{ refreshing ? '刷新中…' : '刷新' }}</span>
        </button>
      </template>
    </SectionHeader>

    <StatePanel
      v-if="connectionCount === 0"
      kind="empty"
      icon="server"
      title="还没有 Kafka 集群"
      description="先创建并连接一个 Kafka 集群；连接配置会加密保存，凭据不会进入日志或响应。"
    >
      <template #action>
        <button class="btn primary" type="button" @click="emit('open', 'clusters')">
          新建 / 管理集群
        </button>
      </template>
    </StatePanel>

    <StatePanel
      v-else-if="!connection"
      kind="empty"
      icon="server"
      title="选择一个 Kafka 集群"
      description="从顶部集群选择器选择一个连接配置。"
    >
      <template #action>
        <button class="btn" type="button" @click="emit('open', 'clusters')">
          管理集群连接
        </button>
      </template>
    </StatePanel>

    <template v-else>
      <div class="context-bar">
        <span
          class="dot"
          :class="connected ? 'healthy' : connectionState === 'error' ? 'offline' : 'idle'"
          aria-hidden="true"
        ></span>
        <div class="context-identity">
          <strong :title="connection.name">{{ connection.name }}</strong>
          <span class="mono context-address" :title="connection.bootstrap_servers">
            {{ connection.bootstrap_servers }}
          </span>
        </div>
        <span
          class="state-badge"
          :class="connected ? 'ok' : connectionState === 'error' ? 'error' : 'idle'"
        >
          {{ connectionLabel }}
        </span>
        <span class="context-spacer"></span>
        <button class="btn small" type="button" @click="emit('open', 'clusters')">
          连接管理
        </button>
        <button
          class="btn small"
          :class="connected ? 'danger' : 'primary'"
          type="button"
          @click="emit('toggle-connection', connection)"
        >
          {{ connected ? '断开连接' : connectionState === 'error' ? '重试连接' : '连接集群' }}
        </button>
      </div>

      <div v-if="!connected" class="disconnected-banner" role="status">
        <PluginIcon name="info" :size="14" />
        <span>集群当前未连接，Kafka 集群健康与 Consumer 指标不可用；Sidecar 状态仅代表插件进程。</span>
      </div>

      <div class="metrics-grid" aria-label="集群核心指标">
        <article
          v-for="metric in metrics"
          :key="metric.key"
          class="metric-card"
          :class="`tone-${metric.tone}`"
        >
          <span class="metric-label">{{ metric.label }}</span>
          <strong class="metric-value">{{ metric.value }}</strong>
          <span class="metric-sub" :title="metric.sub">{{ metric.sub }}</span>
        </article>
      </div>

      <div class="dash-grid">
        <article class="card health-card">
          <header class="card-head">
            <div class="card-title">
              <h3>集群健康</h3>
              <p class="card-sub">Broker / Partition / ISR 来自 Kafka Metadata 实时快照。</p>
            </div>
            <span class="state-badge" :class="healthBadgeClass">{{ healthBadgeLabel }}</span>
          </header>

          <div v-if="!connected" class="dash-empty">
            集群未连接，无法读取 Kafka Metadata 健康数据。
          </div>
          <div v-else-if="healthLoading && !health" class="dash-empty">
            正在读取 Kafka Metadata…
          </div>
          <div v-else-if="healthError && !health" class="dash-empty error">
            <span>健康快照读取失败：{{ healthError }}</span>
            <button class="btn small" type="button" @click="refreshDashboard">重试</button>
          </div>
          <template v-else-if="health">
            <div class="health-summary">
              <div class="health-stat">
                <span>健康分区</span>
                <strong>
                  {{ formatNumber(health.healthy_partitions) }}
                  <small>/ {{ formatNumber(health.partition_count) }}</small>
                </strong>
              </div>
              <div class="health-stat">
                <span>Under Replicated</span>
                <strong :class="{ danger: health.under_replicated_partitions > 0 }">
                  {{ formatNumber(health.under_replicated_partitions) }}
                </strong>
              </div>
              <div class="health-stat">
                <span>Offline Partitions</span>
                <strong :class="{ danger: health.offline_partitions > 0 }">
                  {{ formatNumber(health.offline_partitions) }}
                </strong>
              </div>
              <div class="health-stat">
                <span>ISR 状态</span>
                <strong :class="{ warn: health.under_replicated_partitions > 0 }">
                  {{
                    health.under_replicated_partitions === 0
                      ? '全部同步'
                      : `${health.under_replicated_partitions} 个分区 ISR 不足`
                  }}
                </strong>
              </div>
            </div>

            <div
              v-if="partitionBar"
              class="partition-bar"
              role="img"
              :aria-label="`分区健康分布：健康 ${health.healthy_partitions}，仅 URP ${urpOnlyCount}，Offline ${health.offline_partitions}`"
            >
              <span class="seg healthy" :style="{ width: `${partitionBar.healthy}%` }"></span>
              <span class="seg under" :style="{ width: `${partitionBar.under}%` }"></span>
              <span class="seg offline" :style="{ width: `${partitionBar.offline}%` }"></span>
            </div>
            <p v-else class="card-note">集群暂无可统计的分区。</p>

            <div class="legend">
              <span><i class="dot healthy"></i>健康 {{ formatNumber(health.healthy_partitions) }}</span>
              <span><i class="dot under"></i>仅 URP {{ formatNumber(urpOnlyCount) }}</span>
              <span><i class="dot offline"></i>Offline {{ formatNumber(health.offline_partitions) }}</span>
            </div>

            <section class="sub-section">
              <div class="sub-head">
                <h4>Broker 列表</h4>
                <span class="sub-meta">
                  {{ health.brokers.length }} 个在线 Broker（Metadata）
                </span>
                <button class="btn small ghost" type="button" @click="emit('open', 'brokers')">
                  查看 Brokers
                </button>
              </div>
              <div v-if="health.brokers.length" class="broker-table">
                <div class="broker-row broker-head">
                  <span>Broker</span>
                  <span>地址</span>
                  <span>Leader</span>
                  <span>副本 / ISR</span>
                  <span>状态</span>
                </div>
                <div v-for="broker in health.brokers" :key="broker.id" class="broker-row">
                  <span class="mono">#{{ broker.id }}</span>
                  <span class="mono ellipsis" :title="`${broker.host}:${broker.port}`">
                    {{ broker.host }}:{{ broker.port }}
                  </span>
                  <span class="num">{{ formatNumber(broker.leader_partitions) }}</span>
                  <span class="num">
                    {{ formatNumber(broker.replica_partitions) }} /
                    {{ formatNumber(broker.in_sync_replicas) }}
                  </span>
                  <span class="broker-status"><i class="dot healthy"></i>Metadata 在线</span>
                </div>
              </div>
              <p v-else class="card-note">Kafka Metadata 未返回 Broker。</p>
            </section>

            <section class="sub-section">
              <div class="sub-head">
                <h4>Partition 健康</h4>
                <span class="sub-meta">{{ formatNumber(health.issue_partition_count) }} 个问题分区</span>
              </div>
              <div v-if="issuePreview.length" class="issue-list">
                <button
                  v-for="issue in issuePreview"
                  :key="`${issue.topic}:${issue.partition}`"
                  class="issue-row"
                  type="button"
                  :title="issue.error ? `查看 Topic ${issue.topic} · ${issue.error}` : `查看 Topic ${issue.topic}`"
                  @click="emit('open-topic', issue.topic, 'topic')"
                >
                  <span class="issue-topic">
                    <span class="mono ellipsis">{{ issue.topic }}</span>
                    <span class="issue-part">P{{ issue.partition }}</span>
                  </span>
                  <span class="issue-meta">
                    Leader {{ issue.leader ?? '—' }} · ISR {{ issue.isr.length }}/{{ issue.replicas.length }}
                  </span>
                  <span class="issue-badges">
                    <span v-if="issue.offline" class="mini-badge danger">Offline</span>
                    <span v-if="issue.under_replicated" class="mini-badge warn">URP</span>
                  </span>
                </button>
                <p v-if="health.issue_partition_count > issuePreview.length" class="card-note">
                  仅显示前 {{ issuePreview.length }} 个问题分区（共
                  {{ formatNumber(health.issue_partition_count) }} 个，后端最多返回 50 个）。
                </p>
              </div>
              <p v-else class="card-note">
                所有分区均有在线 Leader，且 ISR 与副本保持同步。
              </p>
            </section>
          </template>
        </article>

        <article class="card status-card">
          <header class="card-head">
            <div class="card-title">
              <h3>连接与运行状态</h3>
              <p class="card-sub">集群连接与 Sidecar 进程分开呈现，互不替代。</p>
            </div>
          </header>

          <section class="status-block">
            <div class="status-head">
              <span class="status-name">
                <i
                  class="dot"
                  :class="connected ? 'healthy' : connectionState === 'error' ? 'offline' : 'idle'"
                ></i>
                Kafka 集群连接
              </span>
              <span
                class="state-badge"
                :class="connected ? 'ok' : connectionState === 'error' ? 'error' : 'idle'"
              >
                {{ connectionLabel }}
              </span>
            </div>
            <p v-if="connection.runtime?.last_error" class="cluster-error" role="alert">
              {{ connection.runtime.last_error }}
            </p>
            <dl class="meta-grid">
              <div><dt>协议</dt><dd>{{ connection.security_protocol }}</dd></div>
              <div><dt>SASL</dt><dd>{{ connection.sasl_mechanism || '—' }}</dd></div>
              <div><dt>超时</dt><dd>{{ connection.timeout_ms }} ms</dd></div>
              <div>
                <dt>连接延迟</dt>
                <dd>
                  {{
                    connection.runtime?.latency_ms != null
                      ? `${connection.runtime.latency_ms} ms`
                      : '—'
                  }}
                </dd>
              </div>
              <div>
                <dt>连接时间</dt>
                <dd>
                  {{
                    connection.runtime?.connected_at_ms
                      ? formatTimestamp(connection.runtime.connected_at_ms)
                      : '—'
                  }}
                </dd>
              </div>
              <div><dt>活跃 Consumer</dt><dd>{{ connection.runtime?.active_consumers ?? 0 }}</dd></div>
            </dl>
          </section>

          <section class="status-block sidecar-block">
            <div class="status-head">
              <span class="status-name">
                <i class="dot" :class="sidecarDotClass"></i>
                Sidecar 进程
              </span>
              <span class="state-badge" :class="sidecarBadgeClass">{{ sidecarLabel }}</span>
            </div>
            <p class="card-note">仅反映插件 Sidecar 进程与后端能力，不代表 Kafka 集群健康。</p>
            <p v-if="sidecarHealthError" class="cluster-error" role="alert">
              {{ sidecarHealthError }}
            </p>
            <p
              v-else-if="sidecarRuntime?.phase === 'error' && sidecarRuntime.lastError"
              class="cluster-error"
              role="alert"
            >
              {{ sidecarRuntime.lastError }}
            </p>
            <dl class="meta-grid">
              <div><dt>后端</dt><dd>{{ sidecarBackendLabel }}</dd></div>
              <div>
                <dt>版本</dt>
                <dd>{{ sidecarHealth?.sidecar_version || sidecarRuntime?.sidecarVersion || '—' }}</dd>
              </div>
              <div>
                <dt>运行时长</dt>
                <dd>{{ sidecarHealth ? formatUptime(sidecarHealth.uptime_ms) : '—' }}</dd>
              </div>
              <div>
                <dt>活跃任务</dt>
                <dd>{{ sidecarHealth ? sidecarHealth.active_tasks : '—' }}</dd>
              </div>
              <div>
                <dt>运行连接</dt>
                <dd>{{ sidecarHealth ? sidecarHealth.connections : '—' }}</dd>
              </div>
              <div><dt>重启次数</dt><dd>{{ sidecarRuntime?.restarts ?? 0 }}</dd></div>
            </dl>
          </section>
        </article>

        <article class="card entries-card">
          <header class="card-head">
            <div class="card-title">
              <h3>快速开始</h3>
              <p class="card-sub">按任务进入工作区，资源列表仅在对应工作区按需加载。</p>
            </div>
          </header>
          <div class="entry-grid">
            <button
              v-for="entry in quickEntries"
              :key="entry.id"
              class="entry-tile"
              type="button"
              @click="emit('open', entry.id)"
            >
              <span class="entry-icon"><PluginIcon :name="entry.icon" :size="16" /></span>
              <span class="entry-body">
                <strong>{{ entry.title }}</strong>
                <small>{{ entry.desc }}</small>
              </span>
            </button>
          </div>

          <section class="activity-block">
            <div class="sub-head">
              <h4>最近访问的 Topic</h4>
              <span class="sub-meta">{{ recentTopics.length }} 个 · 本机记录</span>
            </div>
            <div v-if="recentTopics.length" class="recent-list">
              <button
                v-for="name in recentTopics"
                :key="name"
                class="recent-chip"
                :class="{ active: selectedTopic === name }"
                type="button"
                :title="`打开 Topic ${name}`"
                @click="emit('open-topic', name, 'topic')"
              >
                <PluginIcon
                  :name="favoriteTopicSet.has(name) ? 'star' : 'list'"
                  :size="12"
                  :class="{ 'fav-icon': favoriteTopicSet.has(name) }"
                />
                <span class="mono ellipsis">{{ name }}</span>
              </button>
            </div>
            <p v-else class="card-note">暂无最近访问的 Topic，可使用 ⌘K / Ctrl+K 快速跳转。</p>
          </section>

          <section v-if="recentGroups.length" class="activity-block">
            <div class="sub-head">
              <h4>最近访问的 Consumer Group</h4>
              <span class="sub-meta">{{ recentGroups.length }} 个 · 本机记录</span>
            </div>
            <div class="recent-list">
              <button
                v-for="groupId in recentGroups"
                :key="groupId"
                class="recent-chip"
                type="button"
                :title="`打开 Group ${groupId}`"
                @click="emit('open-group', groupId)"
              >
                <PluginIcon name="users" :size="12" />
                <span class="mono ellipsis">{{ groupId }}</span>
              </button>
            </div>
          </section>
        </article>

        <article class="card activity-card">
          <header class="card-head">
            <div class="card-title">
              <h3>最近活动</h3>
              <p class="card-sub">来自本机真实操作记录，按当前集群隔离。</p>
            </div>
            <div class="activity-head-actions">
              <button
                v-if="consume.active"
                class="btn small"
                type="button"
                aria-label="打开消费工作台"
                title="打开消费工作台"
                @click="emit('open', 'consume')"
              >
                消费中 · {{ consume.consumed }} 条
              </button>
              <button
                v-if="consume.active"
                class="btn small danger"
                type="button"
                title="安全停止当前消费任务"
                @click="emit('stop-consume')"
              >
                停止
              </button>
            </div>
          </header>

          <section class="activity-block">
            <div class="sub-head">
              <h4>最近消息发送</h4>
              <span class="sub-meta">{{ produceRecords.length }} 条记录</span>
            </div>
            <div v-if="recentProduces.length" class="activity-list">
              <button
                v-for="record in recentProduces"
                :key="record.id"
                class="activity-row"
                type="button"
                :title="`打开 ${record.topic} 生产`"
                @click="emit('open-topic', record.topic, 'produce')"
              >
                <span
                  class="activity-dot"
                  :class="record.success ? 'ok' : 'error'"
                  aria-hidden="true"
                ></span>
                <span class="activity-main">
                  <span class="mono ellipsis">{{ record.topic }}</span>
                  <small v-if="record.success">
                    P{{ record.partition ?? '—' }} · O{{ record.offset ?? '—' }} ·
                    {{ formatRelativeTime(record.at) }}
                  </small>
                  <small v-else class="error-text">
                    {{ record.error || '发送失败' }} · {{ formatRelativeTime(record.at) }}
                  </small>
                </span>
                <span class="mini-badge" :class="record.success ? 'ok' : 'error'">
                  {{ record.success ? '成功' : '失败' }}
                </span>
              </button>
            </div>
            <p v-else class="card-note">暂无发送记录。</p>
          </section>

          <section class="activity-block">
            <div class="sub-head">
              <h4>最近消费任务</h4>
              <span class="sub-meta">{{ consumeRecords.length }} 条记录</span>
            </div>
            <div v-if="recentConsumes.length" class="activity-list">
              <button
                v-for="task in recentConsumes"
                :key="task.taskId"
                class="activity-row"
                type="button"
                aria-label="打开消费工作台"
                title="打开消费工作台"
                @click="emit('open', 'consume')"
              >
                <span
                  class="activity-dot"
                  :class="consumeToneClass(task.state)"
                  aria-hidden="true"
                ></span>
                <span class="activity-main">
                  <span class="mono ellipsis">{{ task.topic }}</span>
                  <small>{{ consumeStateLabel(task.state) }} · {{ formatNumber(task.consumed) }} 条</small>
                  <small v-if="task.error" class="error-text">{{ task.error }}</small>
                </span>
                <span class="activity-time">{{ formatRelativeTime(task.updatedAt) }}</span>
              </button>
            </div>
            <p v-else class="card-note">暂无消费任务记录。</p>
          </section>
        </article>

        <article class="card lag-card">
          <header class="card-head">
            <div class="card-title">
              <h3>Consumer Lag Top N</h3>
              <p class="card-sub">
                按已加载的真实 Group 概览 Total Lag 排序，最多展示前 {{ TOP_LAG_LIMIT }} 名。
              </p>
            </div>
            <div class="lag-actions">
              <span v-if="topLagLoadedCount" class="sub-meta">
                已加载 {{ formatNumber(topLagLoadedCount) }}
                <template v-if="topLagTotalCount"> / {{ formatNumber(topLagTotalCount) }}</template>
              </span>
              <button
                class="btn small"
                type="button"
                :disabled="!connected || topLagLoading"
                @click="loadTopLag"
              >
                {{ topLagLoading ? '加载中…' : topLagLoadedCount ? '刷新概览' : '加载 Lag 排行' }}
              </button>
            </div>
          </header>

          <div v-if="!connected" class="dash-empty">
            集群未连接，Consumer Lag 数据不可用。
          </div>
          <div v-else-if="!topLagLoadedCount" class="dash-empty">
            <span>尚未加载 Consumer Group 概览，点击右上角按需加载真实 Lag 排行。</span>
            <button class="btn small" type="button" @click="loadTopLag">加载 Lag 排行</button>
          </div>
          <template v-else>
            <div v-if="topLagPartial" class="lag-partial" role="status">
              部分 Group 概览查询失败，当前排行仅基于已成功加载的真实数据（
              {{ formatNumber(topLagLoadedCount) }} / {{ formatNumber(topLagTotalCount) }}）。
              <button class="btn small ghost" type="button" @click="loadTopLag">重试</button>
            </div>
            <p v-if="topLagLoading" class="card-note">
              正在渐进加载概览：{{ formatNumber(groupOverviewProgress.loaded) }} /
              {{ formatNumber(groupOverviewProgress.total) }}
            </p>
            <div v-if="topLagRows.length" class="lag-table">
              <div class="lag-row lag-head">
                <span>Group ID</span>
                <span>State</span>
                <span>订阅 Topic</span>
                <span class="num">Total Lag</span>
                <span class="num">Max Lag</span>
                <span></span>
              </div>
              <button
                v-for="row in topLagRows"
                :key="row.group_id"
                class="lag-row lag-item"
                type="button"
                :title="`查看 Group ${row.group_id} 详情`"
                @click="emit('open-group', row.group_id)"
              >
                <span class="mono ellipsis">{{ row.group_id }}</span>
                <span class="state-badge" :class="row.state === 'Stable' ? 'ok' : 'idle'">
                  {{ row.state }}
                </span>
                <span class="mono ellipsis" :title="row.topics.join(', ')">
                  {{ row.topics.length ? row.topics.join(', ') : '—' }}
                </span>
                <span class="num lag-value">{{ formatNumber(row.total_lag) }}</span>
                <span class="num">{{ formatNumber(row.max_lag) }}</span>
                <span class="lag-open">详情</span>
              </button>
            </div>
            <p v-else class="card-note">
              已加载的 {{ formatNumber(topLagLoadedCount) }} 个 Group 暂无可计算的 Lag（全部已消费或 Lag 不可用）。
            </p>
            <p class="card-note">
              排行来自 Kafka Admin 只读查询，不加入 Group、不提交 Offset；点击行可进入 Group 详情排障。
            </p>
          </template>
        </article>
      </div>
    </template>
  </section>
</template>

<style scoped>
.overview {
  min-width: 0;
}

.mono {
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
}

.num {
  font-variant-numeric: tabular-nums;
}

.ellipsis {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.updated-at {
  color: var(--text-3);
  font-size: 10.5px;
  white-space: nowrap;
}

.refresh-btn {
  gap: 5px;
}

.refresh-btn span {
  display: inline-flex;
}

.refresh-btn .icon,
.recent-chip .icon,
.entry-icon .icon {
  display: flex;
}

.dot {
  display: inline-block;
  width: 7px;
  height: 7px;
  flex: 0 0 auto;
  border-radius: 50%;
  background: var(--text-3);
}

.dot.healthy {
  background: var(--success);
}

.dot.under {
  background: var(--warning);
}

.dot.offline {
  background: var(--danger);
}

.dot.idle {
  background: var(--text-3);
}

.state-badge {
  display: inline-flex;
  align-items: center;
  flex: 0 0 auto;
  padding: 2px 7px;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  color: var(--text-2);
  background: var(--bg-hover);
  font-size: 10px;
  line-height: 1.4;
  white-space: nowrap;
}

.state-badge.ok {
  border-color: color-mix(in srgb, var(--success) 35%, transparent);
  color: var(--success);
  background: color-mix(in srgb, var(--success) 10%, transparent);
}

.state-badge.warn {
  border-color: color-mix(in srgb, var(--warning) 35%, transparent);
  color: var(--warning);
  background: color-mix(in srgb, var(--warning) 10%, transparent);
}

.state-badge.error {
  border-color: var(--danger-border);
  color: var(--danger-fg);
  background: var(--danger-tint);
}

.context-bar {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
  margin-bottom: 10px;
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-panel);
}

.context-identity {
  display: flex;
  flex-direction: column;
  gap: 1px;
  min-width: 0;
  flex: 0 1 auto;
}

.context-identity strong {
  overflow: hidden;
  color: var(--text-1);
  font-size: 12.5px;
  font-weight: 650;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.context-address {
  overflow: hidden;
  color: var(--text-3);
  font-size: 10.5px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.context-spacer {
  flex: 1 1 auto;
}

.disconnected-banner {
  display: flex;
  align-items: center;
  gap: 6px;
  margin-bottom: 10px;
  padding: 8px 10px;
  border: 1px solid color-mix(in srgb, var(--warning) 35%, transparent);
  border-radius: var(--radius-md);
  color: var(--warning);
  background: color-mix(in srgb, var(--warning) 9%, transparent);
  font-size: 11.5px;
  line-height: 1.5;
}

.metrics-grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(168px, 1fr));
  gap: 10px;
  margin-bottom: 12px;
}

.metric-card {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
  padding: 11px 12px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--bg-panel);
}

.metric-card.tone-ok {
  border-color: color-mix(in srgb, var(--success) 24%, var(--border));
}

.metric-card.tone-warn {
  border-color: color-mix(in srgb, var(--warning) 35%, var(--border));
}

.metric-card.tone-danger {
  border-color: var(--danger-border);
  background: color-mix(in srgb, var(--danger-tint) 35%, var(--bg-panel));
}

.metric-label {
  color: var(--text-3);
  font-size: 10.5px;
  font-weight: 600;
  line-height: 1.3;
}

.metric-value {
  color: var(--text-1);
  font-size: 24px;
  font-weight: 700;
  font-variant-numeric: tabular-nums;
  line-height: 1.1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.metric-card.tone-warn .metric-value {
  color: var(--warning);
}

.metric-card.tone-danger .metric-value {
  color: var(--danger-fg);
}

.metric-card.tone-muted .metric-value {
  color: var(--text-3);
}

.metric-sub {
  overflow: hidden;
  color: var(--text-3);
  font-size: 10px;
  line-height: 1.4;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.dash-grid {
  display: grid;
  grid-template-columns: minmax(0, 1.45fr) minmax(320px, 1fr);
  grid-template-areas:
    'health status'
    'entries activity'
    'lag lag';
  gap: 12px;
  align-items: start;
}

.health-card {
  grid-area: health;
}

.status-card {
  grid-area: status;
}

.entries-card {
  grid-area: entries;
}

.activity-card {
  grid-area: activity;
}

.lag-card {
  grid-area: lag;
}

.lag-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}

.lag-actions .btn span {
  display: inline-flex;
}

.lag-partial {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
  margin-bottom: 8px;
  padding: 6px 9px;
  border: 1px solid color-mix(in srgb, var(--warning) 35%, transparent);
  border-radius: var(--radius-md);
  color: var(--warning);
  background: color-mix(in srgb, var(--warning) 8%, transparent);
  font-size: 10.5px;
}

.lag-table {
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  overflow: hidden;
}

.lag-row {
  display: grid;
  grid-template-columns: minmax(140px, 1.4fr) 110px minmax(120px, 1.2fr) 92px 92px 44px;
  align-items: center;
  gap: 8px;
  width: 100%;
  padding: 7px 10px;
  border: 0;
  border-bottom: 1px solid var(--border);
  color: var(--text-2);
  background: var(--bg-panel);
  font: inherit;
  font-size: 11px;
  text-align: left;
}

.lag-row:last-child {
  border-bottom: 0;
}

.lag-head {
  color: var(--text-3);
  background: var(--bg-hover);
  font-size: 10px;
  font-weight: 600;
}

.lag-item {
  cursor: pointer;
}

.lag-item:hover {
  background: var(--bg-hover);
}

.lag-item .mono {
  color: var(--text-1);
}

.lag-value {
  color: var(--warning);
  font-weight: 650;
}

.lag-open {
  color: var(--accent);
  text-align: right;
  white-space: nowrap;
}

.card {
  min-width: 0;
}

.card-head {
  flex-wrap: wrap;
  gap: 8px 10px;
}

.card-title {
  min-width: 0;
}

.card-title h3 {
  margin: 0 0 3px;
  color: var(--text-1);
  font-size: 13px;
  font-weight: 650;
}

.card-sub {
  margin: 0;
  color: var(--text-3);
  font-size: 11px;
  line-height: 1.5;
}

.card-note {
  margin: 8px 0 0;
  color: var(--text-3);
  font-size: 10.5px;
  line-height: 1.5;
  overflow-wrap: anywhere;
}

.dash-empty {
  display: flex;
  align-items: center;
  justify-content: center;
  flex-wrap: wrap;
  gap: 8px;
  min-height: 120px;
  padding: 16px;
  border: 1px dashed var(--border);
  border-radius: var(--radius-md);
  color: var(--text-2);
  background: color-mix(in srgb, var(--bg-app) 55%, transparent);
  font-size: 11.5px;
  line-height: 1.5;
  text-align: center;
}

.dash-empty.error {
  border-color: var(--danger-border);
  color: var(--danger-fg);
  background: var(--danger-tint);
}

.health-summary {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 8px;
  margin-bottom: 10px;
}

.health-stat {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
  padding: 8px 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.health-stat span {
  color: var(--text-3);
  font-size: 9.5px;
  line-height: 1.4;
}

.health-stat strong {
  overflow: hidden;
  color: var(--text-1);
  font-size: 12.5px;
  font-weight: 650;
  font-variant-numeric: tabular-nums;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.health-stat strong small {
  color: var(--text-3);
  font-size: 10px;
  font-weight: 500;
}

.health-stat strong.danger {
  color: var(--danger-fg);
}

.health-stat strong.warn {
  color: var(--warning);
}

.partition-bar {
  display: flex;
  height: 8px;
  margin: 2px 0 7px;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  background: var(--bg-hover);
  overflow: hidden;
}

.seg {
  display: flex;
  height: 100%;
}

.seg.healthy {
  background: var(--success);
}

.seg.under {
  background: var(--warning);
}

.seg.offline {
  background: var(--danger);
}

.legend {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 12px;
  color: var(--text-3);
  font-size: 10px;
}

.legend span {
  display: inline-flex;
  align-items: center;
  gap: 4px;
}

.legend .dot {
  width: 6px;
  height: 6px;
}

.sub-section {
  margin-top: 12px;
  padding-top: 10px;
  border-top: 1px solid var(--border);
}

.sub-head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 8px;
  margin-bottom: 6px;
  min-width: 0;
}

.sub-head h4 {
  margin: 0;
  flex: 0 0 auto;
  color: var(--text-1);
  font-size: 11.5px;
  font-weight: 650;
}

.sub-meta {
  min-width: 0;
  overflow: hidden;
  color: var(--text-3);
  font-size: 10px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.broker-table {
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
  overflow-x: auto;
}

.broker-row {
  display: grid;
  grid-template-columns: 56px minmax(130px, 1.5fr) 58px 86px minmax(110px, auto);
  align-items: center;
  gap: 8px;
  min-width: 420px;
  padding: 6px 8px;
  border-top: 1px solid var(--border);
  color: var(--text-2);
  font-size: 10.5px;
}

.broker-head {
  border-top: 0;
  color: var(--text-3);
  background: var(--bg-hover);
  font-size: 9.5px;
  font-weight: 600;
}

.broker-status {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  color: var(--success);
  font-size: 10px;
  white-space: nowrap;
}

.issue-list {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.issue-row {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
  min-width: 0;
  padding: 6px 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  color: var(--text-2);
  background: var(--bg-app);
  font: inherit;
  text-align: left;
  cursor: pointer;
}

.issue-row:hover {
  border-color: color-mix(in srgb, var(--accent) 35%, var(--border));
  background: var(--bg-hover);
}

.issue-topic {
  display: flex;
  align-items: center;
  gap: 5px;
  flex: 1 1 auto;
  min-width: 0;
}

.issue-topic .mono {
  color: var(--text-1);
  font-size: 10.5px;
}

.issue-part {
  flex: 0 0 auto;
  color: var(--text-3);
  font-size: 9.5px;
}

.issue-meta {
  display: flex;
  align-items: center;
  flex: 0 0 auto;
  color: var(--text-3);
  font-size: 10px;
  white-space: nowrap;
}

.issue-badges {
  display: flex;
  align-items: center;
  gap: 4px;
  flex: 0 0 auto;
}

.mini-badge {
  display: inline-flex;
  align-items: center;
  padding: 1px 5px;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  color: var(--text-2);
  background: var(--bg-hover);
  font-size: 9.5px;
  line-height: 1.4;
  white-space: nowrap;
}

.mini-badge.ok {
  border-color: color-mix(in srgb, var(--success) 32%, transparent);
  color: var(--success);
  background: color-mix(in srgb, var(--success) 10%, transparent);
}

.mini-badge.warn {
  border-color: color-mix(in srgb, var(--warning) 32%, transparent);
  color: var(--warning);
  background: color-mix(in srgb, var(--warning) 10%, transparent);
}

.mini-badge.error,
.mini-badge.danger {
  border-color: var(--danger-border);
  color: var(--danger-fg);
  background: var(--danger-tint);
}

.status-card {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.status-block {
  display: flex;
  flex-direction: column;
  gap: 6px;
  min-width: 0;
}

.sidecar-block {
  padding-top: 12px;
  border-top: 1px solid var(--border);
}

.status-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 6px 8px;
}

.status-name {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  color: var(--text-1);
  font-size: 11.5px;
  font-weight: 650;
}

.meta-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 6px 8px;
  margin: 0;
  padding: 0;
}

.meta-grid > div {
  display: flex;
  flex-direction: column;
  gap: 1px;
  min-width: 0;
  padding: 6px 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-app);
}

.meta-grid dt {
  color: var(--text-3);
  font-size: 9.5px;
}

.meta-grid dd {
  margin: 0;
  color: var(--text-1);
  font-size: 11px;
  font-weight: 500;
  overflow-wrap: anywhere;
}

.cluster-error {
  margin: 0;
  padding: 7px 9px;
  border: 1px solid var(--danger-border);
  border-radius: var(--radius-md);
  color: var(--danger-fg);
  background: var(--danger-tint);
  font-size: 11px;
  line-height: 1.5;
  overflow-wrap: anywhere;
}

.entry-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 8px;
}

.entry-tile {
  display: flex;
  align-items: flex-start;
  gap: 9px;
  min-width: 0;
  padding: 9px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  color: var(--text-2);
  background: var(--bg-app);
  font: inherit;
  text-align: left;
  cursor: pointer;
}

.entry-tile:hover {
  color: var(--text-1);
  border-color: color-mix(in srgb, var(--accent) 40%, var(--border));
  background: var(--accent-tint);
}

.entry-icon {
  display: grid;
  place-items: center;
  width: 28px;
  height: 28px;
  flex: 0 0 auto;
  border-radius: var(--radius-md);
  color: var(--accent);
  background: var(--accent-tint);
}

.entry-body {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.entry-body strong {
  color: var(--text-1);
  font-size: 12px;
  font-weight: 650;
}

.entry-body small {
  color: var(--text-3);
  font-size: 10px;
  line-height: 1.4;
}

.activity-head-actions {
  display: flex;
  align-items: center;
  gap: 6px;
  flex: 0 0 auto;
}

.activity-block + .activity-block {
  margin-top: 10px;
  padding-top: 10px;
  border-top: 1px solid var(--border);
}

.activity-list {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.activity-row {
  display: flex;
  align-items: center;
  gap: 7px;
  width: 100%;
  min-width: 0;
  padding: 5px 6px;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  color: var(--text-2);
  background: transparent;
  font: inherit;
  text-align: left;
  cursor: pointer;
}

.activity-row:hover {
  color: var(--text-1);
  background: var(--bg-hover);
}

.activity-row:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 0;
}

.activity-dot {
  display: inline-flex;
  width: 6px;
  height: 6px;
  flex: 0 0 auto;
  border-radius: 50%;
  background: var(--text-3);
}

.activity-dot.ok {
  background: var(--success);
}

.activity-dot.warn {
  background: var(--warning);
}

.activity-dot.error {
  background: var(--danger);
}

.activity-main {
  display: flex;
  flex-direction: column;
  gap: 1px;
  flex: 1 1 auto;
  min-width: 0;
}

.activity-main > .mono {
  color: var(--text-1);
  font-size: 11px;
}

.activity-main small {
  overflow: hidden;
  color: var(--text-3);
  font-size: 10px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.activity-main small.error-text {
  color: var(--danger-fg);
}

.activity-time {
  display: flex;
  align-items: center;
  flex: 0 0 auto;
  color: var(--text-3);
  font-size: 9.5px;
  white-space: nowrap;
}

.recent-list {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
}

.recent-chip {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  max-width: 100%;
  min-width: 0;
  padding: 3px 7px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  color: var(--text-2);
  background: var(--bg-app);
  font: inherit;
  font-size: 10.5px;
  cursor: pointer;
}

.recent-chip:hover,
.recent-chip.active {
  color: var(--accent);
  border-color: color-mix(in srgb, var(--accent) 35%, transparent);
  background: var(--accent-tint);
}

.recent-chip .mono {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.recent-chip .fav-icon {
  color: var(--warning);
  fill: currentColor;
}

@media (max-width: 1120px) {
  .dash-grid {
    grid-template-columns: 1fr;
    grid-template-areas:
      'health'
      'status'
      'entries'
      'activity'
      'lag';
  }
}

@media (max-width: 720px) {
  .health-summary {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .lag-row {
    grid-template-columns: minmax(110px, 1.2fr) 90px 90px 36px;
  }

  .lag-row > :nth-child(3),
  .lag-row > :nth-child(5) {
    display: none;
  }

  .meta-grid,
  .entry-grid {
    grid-template-columns: 1fr;
  }
}

@media (max-width: 520px) {
  .metrics-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .metric-value {
    font-size: 20px;
  }
}
</style>
