<script setup lang="ts">
import { computed } from 'vue'
import SectionHeader from '../components/SectionHeader.vue'
import StatePanel from '../components/StatePanel.vue'
import PluginIcon from '../components/PluginIcon.vue'
import type { ConnectionConfigView } from '../connections'
import type { ConsumeRuntimeStatus } from '../consumeStatus'

type OverviewWorkspace = 'overview' | 'topic' | 'produce' | 'consume' | 'groups' | 'clusters' | 'settings'

const props = defineProps<{
  connection: ConnectionConfigView | null
  connectionCount: number
  connectedCount: number
  topicCount: number
  groupCount: number
  topicsLoading: boolean
  groupsLoading: boolean
  consume: ConsumeRuntimeStatus
  sidecarLabel: string
  sidecarTone: string
}>()

const emit = defineEmits<{
  (event: 'open', workspace: OverviewWorkspace): void
  (event: 'toggle-connection', connection: ConnectionConfigView): void
}>()

const connectionState = computed(() => props.connection?.runtime?.state ?? 'disconnected')
const connected = computed(() => connectionState.value === 'connected')
const connectionLabel = computed(() => {
  if (connectionState.value === 'connected') return '已连接'
  if (connectionState.value === 'error') return '连接失败'
  return '未连接'
})
const brokers = computed(() => props.connection?.runtime?.brokers ?? [])
const activeConsumers = computed(() => props.connection?.runtime?.active_consumers ?? 0)
const consumeActive = computed(() => props.consume.active)
const consumeLabel = computed(() => {
  switch (props.consume.state) {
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
})

const quickActions: {
  id: OverviewWorkspace
  title: string
  description: string
  metric: string
  icon: 'list' | 'send' | 'play' | 'users'
}[] = [
  {
    id: 'topic',
    title: 'Topic 详情',
    description: '分区、Replica / ISR、配置项与 Topic 管理',
    metric: 'Topic 列表',
    icon: 'list',
  },
  {
    id: 'produce',
    title: '消息生产',
    description: 'JSON / Text / Raw 编辑、Headers、连续发送与模板',
    metric: 'Producer',
    icon: 'send',
  },
  {
    id: 'consume',
    title: '消息消费',
    description: 'Earliest / Latest / Offset / 时间定位与流式消息调试',
    metric: 'Consumer',
    icon: 'play',
  },
  {
    id: 'groups',
    title: 'Consumer Groups',
    description: '状态、成员分配、Committed Offset、LEO 与 Lag',
    metric: '只读观察',
    icon: 'users',
  },
]

function metricText(action: (typeof quickActions)[number]): string {
  if (action.id === 'topic') {
    return props.topicsLoading ? '加载中…' : `${props.topicCount} 个 Topic`
  }
  if (action.id === 'groups') {
    return props.groupsLoading ? '加载中…' : `${props.groupCount} 个 Group`
  }
  if (action.id === 'consume') {
    return consumeActive.value
      ? `${consumeLabel.value} · ${props.consume.consumed} 条`
      : '实时流式'
  }
  return action.metric
}
</script>

<template>
  <section class="overview">
    <SectionHeader
      title="Kafka 调试工作台"
      description="从一个集群开始，在左侧切换 Topic 与 Consumer Group，右侧使用独立工作区完成生产、消费与只读观察。"
    />

    <StatePanel
      v-if="connectionCount === 0"
      kind="empty"
      icon="server"
      title="还没有 Kafka 集群"
      description="先创建并连接一个 Kafka 集群；连接配置会加密保存，凭据不会进入日志或响应。"
      note="未连接时所有 Kafka 操作只显示真实连接引导，不生成假 Topic、假消息或假 Group。"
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
      description="从顶部或左侧集群列表选择一个连接配置。"
    >
      <template #action>
        <button class="btn" type="button" @click="emit('open', 'clusters')">
          管理集群连接
        </button>
      </template>
    </StatePanel>

    <template v-else>
      <article class="card cluster-card" :class="`state-${connectionState}`">
        <div class="cluster-head">
          <div class="cluster-title">
            <div class="cluster-icon">
              <span class="dot" aria-hidden="true"></span>
            </div>
            <div>
              <h3>{{ connection.name }}</h3>
              <p class="mono">{{ connection.bootstrap_servers }}</p>
            </div>
          </div>
          <div class="cluster-actions">
            <span class="state-badge" :class="connected ? 'ok' : connectionState === 'error' ? 'error' : 'idle'">
              {{ connectionLabel }}
            </span>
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
        </div>

        <p v-if="connection.runtime?.last_error" class="cluster-error" role="alert">
          {{ connection.runtime.last_error }}
        </p>

        <dl class="cluster-meta">
          <div>
            <dt>安全协议</dt>
            <dd>{{ connection.security_protocol }}</dd>
          </div>
          <div>
            <dt>SASL 机制</dt>
            <dd>{{ connection.sasl_mechanism || '—' }}</dd>
          </div>
          <div>
            <dt>连接超时</dt>
            <dd>{{ connection.timeout_ms }} ms</dd>
          </div>
          <div>
            <dt>Broker</dt>
            <dd>
              <template v-if="brokers.length">{{ brokers.length }} 个</template>
              <template v-else>—</template>
            </dd>
          </div>
          <div>
            <dt>活跃消费任务</dt>
            <dd>{{ activeConsumers }}</dd>
          </div>
          <div>
            <dt>Sidecar</dt>
            <dd :class="`tone-${sidecarTone}`">{{ sidecarLabel }}</dd>
          </div>
        </dl>

        <div v-if="brokers.length" class="broker-list">
          <span v-for="broker in brokers" :key="broker.id" class="broker-chip">
            Broker {{ broker.id }} · {{ broker.host }}:{{ broker.port }}
          </span>
        </div>
      </article>

      <div v-if="consumeActive" class="consume-banner" role="status">
        <span class="consume-dot" :class="{ paused: consume.paused }" aria-hidden="true"></span>
        <div>
          <strong>消息消费任务{{ consumeLabel }}：{{ consume.topic || '—' }}</strong>
          <p>
            已接收 {{ consume.consumed }} 条 · 运行 {{ (consume.elapsedMs / 1000).toFixed(1) }}s
            <template v-if="consume.offsetMode"> · {{ consume.offsetMode }}</template>
            <template v-if="consume.paused"> · 已暂停拉取</template>
          </p>
        </div>
        <button class="btn small" type="button" @click="emit('open', 'consume')">
          打开消费工作台
        </button>
      </div>

      <div class="quick-grid">
        <button
          v-for="action in quickActions"
          :key="action.id"
          class="quick-card"
          type="button"
          @click="emit('open', action.id)"
        >
          <span class="quick-icon"><PluginIcon :name="action.icon" :size="16" /></span>
          <span class="quick-body">
            <strong>{{ action.title }}</strong>
            <span>{{ action.description }}</span>
          </span>
          <span class="quick-metric">{{ metricText(action) }}</span>
        </button>
      </div>

      <div class="overview-grid">
        <article class="card">
          <div class="card-head">
            <div>
              <h4>当前集群概览</h4>
              <p class="muted">数据来自真实连接状态与左侧列表查询。</p>
            </div>
          </div>
          <dl class="mini-stats">
            <div>
              <dt>Topic 数量</dt>
              <dd>{{ topicsLoading ? '…' : topicCount }}</dd>
            </div>
            <div>
              <dt>Consumer Groups</dt>
              <dd>{{ groupsLoading ? '…' : groupCount }}</dd>
            </div>
            <div>
              <dt>已连接集群</dt>
              <dd>{{ connectedCount }} / {{ connectionCount }}</dd>
            </div>
            <div>
              <dt>集群状态</dt>
              <dd>{{ connectionLabel }}</dd>
            </div>
          </dl>
          <p class="muted overview-note">
            左侧 Topic 与 Consumer Group 列表可直接切换工作对象；顶部标签用于在 Topic 详情、消息生产、消息消费与 Consumer Groups 之间切换。按 <code>⌘/Ctrl+K</code> 可快速跳转。
          </p>
        </article>

        <article class="card">
          <div class="card-head">
            <div>
              <h4>使用路径</h4>
              <p class="muted">按任务选择独立工作区，避免把操作塞在同一页面。</p>
            </div>
          </div>
          <ol class="flow-list">
            <li>
              <span>1</span>
              <div>
                <strong>左侧选择 Topic</strong>
                <p>在 Topic 详情查看分区与配置，或切换到消息生产 / 消息消费。</p>
              </div>
            </li>
            <li>
              <span>2</span>
              <div>
                <strong>独立 Tab 操作</strong>
                <p>消息生产与消息消费各自保留编辑状态；消费任务切换 Tab 后继续运行，并在顶部显示状态。</p>
              </div>
            </li>
            <li>
              <span>3</span>
              <div>
                <strong>只读观察</strong>
                <p>Consumer Groups 查询成员分配、Committed Offset、LEO 与 Lag，不修改业务 Group。</p>
              </div>
            </li>
          </ol>
        </article>
      </div>
    </template>
  </section>
</template>

<style scoped>
.overview {
  min-width: 0;
}

.card {
  padding: 16px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--bg-panel);
}

.cluster-card {
  margin-bottom: 14px;
}

.cluster-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
}

.cluster-title {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
}

.cluster-icon {
  display: grid;
  place-items: center;
  width: 36px;
  height: 36px;
  flex: 0 0 auto;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.dot {
  width: 10px;
  height: 10px;
  border-radius: 50%;
  background: var(--text-3);
}

.cluster-card.state-connected .dot {
  background: var(--success);
}

.cluster-card.state-error .dot {
  background: var(--danger);
}

.cluster-title h3 {
  margin: 0 0 2px;
  color: var(--text-1);
  font-size: 16px;
  font-weight: 650;
  overflow-wrap: anywhere;
}

.cluster-title p {
  margin: 0;
  color: var(--text-2);
  font-size: 11.5px;
  overflow-wrap: anywhere;
}

.mono {
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
}

.cluster-actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 7px;
}

.state-badge {
  display: inline-flex;
  padding: 3px 8px;
  border: 1px solid var(--border);
  border-radius: 999px;
  color: var(--text-2);
  background: var(--bg-hover);
  font-size: 11px;
  white-space: nowrap;
}

.state-badge.ok {
  border-color: color-mix(in srgb, var(--success) 35%, transparent);
  color: var(--success);
  background: color-mix(in srgb, var(--success) 10%, transparent);
}

.state-badge.error {
  border-color: var(--danger-border);
  color: var(--danger-fg);
  background: var(--danger-tint);
}

.cluster-error {
  margin: 10px 0 0;
  padding: 8px 10px;
  border: 1px solid var(--danger-border);
  border-radius: var(--radius-md);
  color: var(--danger-fg);
  background: var(--danger-tint);
  font-size: 12px;
  line-height: 1.5;
  overflow-wrap: anywhere;
}

.cluster-meta {
  display: grid;
  grid-template-columns: repeat(6, minmax(0, 1fr));
  gap: 8px;
  margin: 12px 0 0;
}

.cluster-meta > div,
.mini-stats > div {
  min-width: 0;
  padding: 7px 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.cluster-meta dt,
.mini-stats dt {
  margin-bottom: 2px;
  color: var(--text-3);
  font-size: 10px;
}

.cluster-meta dd,
.mini-stats dd {
  margin: 0;
  color: var(--text-1);
  font-size: 11.5px;
  font-weight: 600;
  overflow-wrap: anywhere;
}

.cluster-meta dd.tone-ok {
  color: var(--success);
}

.cluster-meta dd.tone-error {
  color: var(--danger-fg);
}

.cluster-meta dd.tone-pending {
  color: var(--warning);
}

.broker-list {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
  margin-top: 9px;
}

.broker-chip {
  padding: 2px 7px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  color: var(--text-2);
  background: var(--bg-app);
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: 10.5px;
}

.consume-banner {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-bottom: 14px;
  padding: 10px 12px;
  border: 1px solid color-mix(in srgb, var(--success) 35%, transparent);
  border-radius: var(--radius-lg);
  background: color-mix(in srgb, var(--success) 8%, var(--bg-panel));
}

.consume-dot {
  width: 9px;
  height: 9px;
  flex: 0 0 auto;
  border-radius: 50%;
  background: var(--success);
}

.consume-dot.paused {
  background: var(--warning);
}

.consume-banner > div {
  flex: 1 1 auto;
  min-width: 0;
}

.consume-banner strong {
  color: var(--text-1);
  font-size: 12.5px;
}

.consume-banner p {
  margin: 2px 0 0;
  color: var(--text-2);
  font-size: 11px;
}

.quick-grid {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 10px;
  margin-bottom: 14px;
}

.quick-card {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 8px;
  min-width: 0;
  padding: 12px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  color: var(--text-1);
  background: var(--bg-panel);
  text-align: left;
  cursor: pointer;
  font: inherit;
}

.quick-card:hover {
  border-color: var(--accent);
  background: var(--bg-hover);
}

.quick-card:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 1px;
}

.quick-icon {
  display: grid;
  place-items: center;
  width: 30px;
  height: 30px;
  border-radius: var(--radius-md);
  color: var(--accent);
  background: var(--accent-tint);
  font-size: 15px;
}

.quick-body {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 0;
}

.quick-body strong {
  color: var(--text-1);
  font-size: 12.5px;
}

.quick-body span {
  color: var(--text-3);
  font-size: 11px;
  line-height: 1.5;
}

.quick-metric {
  margin-top: auto;
  color: var(--text-2);
  font-size: 10.5px;
  white-space: nowrap;
}

.overview-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 14px;
}

.card-head h4 {
  margin: 0 0 3px;
  color: var(--text-1);
  font-size: 13px;
  font-weight: 650;
}

.muted {
  margin: 0;
  color: var(--text-3);
  font-size: 11.5px;
  line-height: 1.55;
}

.mini-stats {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 8px;
  margin: 10px 0 0;
}

.overview-note {
  margin-top: 10px;
}

.overview-note code {
  padding: 1px 4px;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  font-size: 10.5px;
}

.flow-list {
  display: flex;
  flex-direction: column;
  gap: 9px;
  margin: 10px 0 0;
  padding: 0;
  list-style: none;
}

.flow-list li {
  display: flex;
  align-items: flex-start;
  gap: 9px;
}

.flow-list li > span {
  display: grid;
  place-items: center;
  width: 21px;
  height: 21px;
  flex: 0 0 auto;
  border: 1px solid var(--border);
  border-radius: 50%;
  color: var(--accent);
  background: var(--accent-tint);
  font-size: 10.5px;
  font-weight: 650;
}

.flow-list strong {
  color: var(--text-1);
  font-size: 11.5px;
}

.flow-list p {
  margin: 2px 0 0;
  color: var(--text-3);
  font-size: 11px;
  line-height: 1.5;
}

@media (max-width: 1100px) {
  .cluster-meta {
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }

  .quick-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

@media (max-width: 700px) {
  .cluster-meta,
  .mini-stats {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .quick-grid,
  .overview-grid {
    grid-template-columns: 1fr;
  }
}
</style>
