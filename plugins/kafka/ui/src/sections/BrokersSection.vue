<script setup lang="ts">
import { computed, watch } from 'vue'
import SectionHeader from '../components/SectionHeader.vue'
import StatePanel from '../components/StatePanel.vue'
import PluginIcon from '../components/PluginIcon.vue'
import { activeConnection, activeConnectionId } from '../connections'
import {
  clusterHealth,
  clusterHealthError,
  clusterHealthLoading,
  loadClusterHealth,
} from '../clusterSnapshot'

type BrokerWorkspace = 'overview' | 'topic' | 'produce' | 'consume' | 'groups' | 'brokers' | 'clusters' | 'settings'

const emit = defineEmits<{
  (event: 'open', workspace: BrokerWorkspace): void
  (event: 'open-topic', topic: string, workspace: 'topic' | 'produce' | 'consume'): void
}>()

const connected = computed(() => activeConnection.value?.runtime?.state === 'connected')
const connectionId = computed(() => activeConnectionId.value)
const health = computed(() => clusterHealth.value)
const issuePreview = computed(() => health.value?.issue_partitions.slice(0, 10) ?? [])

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

function formatNumber(value: number): string {
  return Number.isFinite(value) ? value.toLocaleString() : '—'
}

function formatClock(ms: number): string {
  if (!ms) return '—'
  try {
    return new Date(ms).toLocaleTimeString()
  } catch {
    return '—'
  }
}

function refresh(): void {
  if (connectionId.value) void loadClusterHealth(connectionId.value, { force: true })
}

watch(
  () => [connectionId.value, activeConnection.value?.runtime?.connected_at_ms ?? null] as const,
  ([id], previous) => {
    if (!previous || previous[0] !== id) return
    // 连接切换 / 重连时拿到新的健康快照（初始加载由 App 的 syncClusterSnapshot 触发）。
    if (id && connected.value) void loadClusterHealth(id)
  },
)
</script>

<template>
  <section class="brokers">
    <SectionHeader
      title="Brokers"
      description="在线 Broker 节点、Leader 分布与分区 ISR 健康状态。"
    >
      <template #actions>
        <span v-if="connected && health?.queried_at_ms" class="updated-at">
          更新于 {{ formatClock(health.queried_at_ms) }}
        </span>
        <button
          v-if="activeConnection"
          class="btn small refresh-btn"
          type="button"
          :disabled="!connected || clusterHealthLoading"
          @click="refresh"
        >
          <PluginIcon name="refresh" :size="13" />
          <span>{{ clusterHealthLoading ? '刷新中…' : '刷新' }}</span>
        </button>
      </template>
    </SectionHeader>

    <StatePanel
      v-if="!activeConnection"
      kind="empty"
      icon="server"
      title="选择一个 Kafka 集群"
      description="从顶部集群选择器选择连接配置。"
    >
      <template #action>
        <button class="btn" type="button" @click="emit('open', 'clusters')">管理集群连接</button>
      </template>
    </StatePanel>

    <StatePanel
      v-else-if="!connected"
      kind="empty"
      icon="server"
      title="集群尚未连接"
      :description="`集群「${activeConnection.name}」当前未连接，无法读取 Broker 元数据。`"
    >
      <template #action>
        <button class="btn primary" type="button" @click="emit('open', 'clusters')">
          前往连接管理
        </button>
      </template>
    </StatePanel>

    <template v-else>
      <div v-if="clusterHealthLoading && !health" class="placeholder">
        <div class="state-spinner" aria-hidden="true"></div>
        <p>正在读取 Broker 与分区元数据…</p>
      </div>
      <StatePanel
        v-else-if="clusterHealthError && !health"
        kind="error"
        icon="server"
        title="读取 Broker 元数据失败"
        :description="clusterHealthError"
      >
        <template #action>
          <button class="btn" type="button" @click="refresh">重试</button>
        </template>
      </StatePanel>
      <template v-else-if="health">
        <div class="broker-metrics" aria-label="Broker 概览">
          <div class="metric-item">
            <span>Online Brokers</span>
            <strong>{{ formatNumber(health.brokers.length) }}</strong>
          </div>
          <div class="metric-item">
            <span>Partitions</span>
            <strong>{{ formatNumber(health.partition_count) }}</strong>
          </div>
          <div class="metric-item" :class="{ warn: health.under_replicated_partitions > 0 }">
            <span>Under Replicated</span>
            <strong>{{ formatNumber(health.under_replicated_partitions) }}</strong>
          </div>
          <div class="metric-item" :class="{ danger: health.offline_partitions > 0 }">
            <span>Offline Partitions</span>
            <strong>{{ formatNumber(health.offline_partitions) }}</strong>
          </div>
        </div>

        <article class="card broker-card">
          <header class="card-head">
            <div>
              <h3>Broker 列表</h3>
              <p class="muted">
                来自 Kafka Metadata 实时快照，仅包含当前在线 Broker；共
                {{ health.brokers.length }} 个。
              </p>
            </div>
          </header>
          <div v-if="health.brokers.length" class="table-wrap">
            <table class="data-table">
              <thead>
                <tr>
                  <th>Broker ID</th>
                  <th>地址</th>
                  <th>Rack</th>
                  <th>Leader 分区</th>
                  <th>副本 / ISR</th>
                  <th>状态</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="broker in health.brokers" :key="broker.id">
                  <td class="mono">#{{ broker.id }}</td>
                  <td class="mono">{{ broker.host }}:{{ broker.port }}</td>
                  <td class="mono">{{ broker.rack || '—' }}</td>
                  <td class="num">{{ formatNumber(broker.leader_partitions) }}</td>
                  <td class="num">
                    {{ formatNumber(broker.replica_partitions) }} /
                    {{ formatNumber(broker.in_sync_replicas) }}
                  </td>
                  <td><span class="tag ok">Metadata 在线</span></td>
                </tr>
              </tbody>
            </table>
          </div>
          <p v-else class="muted">Kafka Metadata 未返回 Broker。</p>
          <p class="muted note">
            Broker 内部健康（磁盘 / GC / 请求延迟）未由 Sidecar 提供；离线 Broker 不在 Metadata 列表中。
          </p>
        </article>

        <article class="card health-card">
          <header class="card-head">
            <div>
              <h3>分区健康分布</h3>
              <p class="muted">
                健康 {{ formatNumber(health.healthy_partitions) }} /
                {{ formatNumber(health.partition_count) }} · 仅 URP
                {{ formatNumber(Math.max(0, health.partition_count - health.healthy_partitions - health.offline_partitions)) }}
                · Offline {{ formatNumber(health.offline_partitions) }}
              </p>
            </div>
          </header>
          <div v-if="partitionBar" class="partition-bar" role="img" aria-label="分区健康分布">
            <span class="seg healthy" :style="{ width: `${partitionBar.healthy}%` }"></span>
            <span class="seg under" :style="{ width: `${partitionBar.under}%` }"></span>
            <span class="seg offline" :style="{ width: `${partitionBar.offline}%` }"></span>
          </div>
          <p v-else class="muted">集群暂无可统计的分区。</p>
          <div class="legend">
            <span><i class="dot healthy"></i>健康</span>
            <span><i class="dot under"></i>仅 URP</span>
            <span><i class="dot offline"></i>Offline</span>
          </div>

          <div class="issue-block">
            <div class="issue-head">
              <h4>问题分区</h4>
              <span class="muted">{{ formatNumber(health.issue_partition_count) }} 个</span>
            </div>
            <div v-if="issuePreview.length" class="issue-list">
              <button
                v-for="issue in issuePreview"
                :key="`${issue.topic}:${issue.partition}`"
                class="issue-row"
                type="button"
                :title="`查看 Topic ${issue.topic}`"
                @click="emit('open-topic', issue.topic, 'topic')"
              >
                <span class="mono ellipsis">{{ issue.topic }}</span>
                <span class="issue-part">P{{ issue.partition }}</span>
                <span class="issue-meta">
                  Leader {{ issue.leader ?? '—' }} · ISR {{ issue.isr.length }}/{{ issue.replicas.length }}
                </span>
                <span v-if="issue.offline" class="tag error">Offline</span>
                <span v-if="issue.under_replicated" class="tag warn">URP</span>
              </button>
            </div>
            <p v-else class="muted">所有分区均有在线 Leader，且 ISR 与副本保持同步。</p>
          </div>
        </article>
      </template>
    </template>
  </section>
</template>

<style scoped>
.brokers {
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-width: 0;
}

.mono {
  font-family: var(--font-mono);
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

.muted {
  margin: 3px 0 0;
  color: var(--text-3);
  font-size: 11.5px;
  line-height: 1.5;
}

.note {
  margin-top: 10px;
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

.refresh-btn .icon {
  display: flex;
}

.placeholder {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  min-height: 220px;
  border: 1px dashed var(--border);
  border-radius: var(--radius-lg);
  color: var(--text-2);
  font-size: 12px;
}

.broker-metrics {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(170px, 1fr));
  gap: 10px;
}

.metric-item {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 12px 14px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--bg-panel);
}

.metric-item span {
  color: var(--text-3);
  font-size: 10.5px;
  font-weight: 600;
}

.metric-item strong {
  color: var(--text-1);
  font-size: 22px;
  font-variant-numeric: tabular-nums;
  line-height: 1.15;
}

.metric-item.warn strong {
  color: var(--warning);
}

.metric-item.danger strong {
  color: var(--danger-fg);
}

.broker-card .muted {
  flex: 1 1 auto;
}

.partition-bar {
  display: flex;
  height: 8px;
  margin: 4px 0 8px;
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

.dot {
  display: inline-block;
  width: 6px;
  height: 6px;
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

.issue-block {
  margin-top: 12px;
  padding-top: 10px;
  border-top: 1px solid var(--border);
}

.issue-head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 8px;
  margin-bottom: 6px;
}

.issue-head h4 {
  margin: 0;
  color: var(--text-1);
  font-size: 11.5px;
  font-weight: 650;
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
  padding: 6px 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  color: var(--text-2);
  background: var(--bg-app);
  font: inherit;
  font-size: 10.5px;
  text-align: left;
  cursor: pointer;
}

.issue-row:hover {
  border-color: color-mix(in srgb, var(--accent) 35%, var(--border));
  background: var(--bg-hover);
}

.issue-row .mono {
  flex: 1 1 auto;
  color: var(--text-1);
}

.issue-part,
.issue-meta {
  flex: 0 0 auto;
  color: var(--text-3);
  white-space: nowrap;
}
</style>
