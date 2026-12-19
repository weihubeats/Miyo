<script setup lang="ts">
import { computed, onMounted, onUnmounted, reactive, ref, watch } from 'vue'
import SectionHeader from '../components/SectionHeader.vue'
import {
  activeConnection,
  activeConnectionId,
  connectConnection,
  connectedCount,
  connectionConfigs,
  connectionErrorCode,
  connectionErrorDetails,
  connectionErrorMessage,
  connectionListError,
  connectionListLoading,
  defaultConnectionId,
  deleteConnectionConfig,
  disconnectConnection,
  duplicateConnectionConfig,
  fetchClusterMetadata,
  formatTimestamp,
  loadConnections,
  saveConnectionConfig,
  selectActiveConnection,
  setDefaultConnection,
  testConnectionById,
  testConnectionDraft,
  type BrokerInfo,
  type ClusterMetadata,
  type ConnectionConfigInput,
  type ConnectionConfigView,
  type ConnectionTestResult,
} from '../connections'
import { settings } from '../settings'
import { askConfirm } from '../confirm'

interface FormState {
  name: string
  bootstrap_servers: string
  security_protocol: string
  sasl_mechanism: string
  username: string
  password: string
  ca_cert: string
  client_cert: string
  client_key: string
  timeout_ms: number
  clearPassword: boolean
  clearClientKey: boolean
}

interface LastTestState {
  name: string
  ok: boolean
  result?: ConnectionTestResult
  error?: string
}

function emptyForm(): FormState {
  return {
    name: '',
    bootstrap_servers: 'localhost:9092',
    security_protocol: 'PLAINTEXT',
    sasl_mechanism: 'PLAIN',
    username: '',
    password: '',
    ca_cert: '',
    client_cert: '',
    client_key: '',
    timeout_ms: 10_000,
    clearPassword: false,
    clearClientKey: false,
  }
}

const form = reactive<FormState>(emptyForm())
const formOpen = ref(false)
const editingId = ref<string | null>(null)
const formError = ref('')
const formTestResult = ref<{ ok: boolean; result?: ConnectionTestResult; error?: string } | null>(null)
const saving = ref(false)
const testingForm = ref(false)
const busy = ref(false)
const notice = ref('')
const actionError = ref('')

const metadata = ref<ClusterMetadata | null>(null)
const metadataConnectionId = ref('')
const metadataBusy = ref(false)
const metadataError = ref('')

const lastTest = ref<LastTestState | null>(null)

const editingConfig = computed<ConnectionConfigView | null>(() =>
  editingId.value
    ? connectionConfigs.value.find((c) => c.connection_id === editingId.value) ?? null
    : null,
)
const editingHasPassword = computed(() => editingConfig.value?.has_password ?? false)
const editingHasClientKey = computed(() => editingConfig.value?.has_client_key ?? false)
const usesSasl = computed(
  () => form.security_protocol === 'SASL_PLAINTEXT' || form.security_protocol === 'SASL_SSL',
)
const usesSsl = computed(
  () => form.security_protocol === 'SSL' || form.security_protocol === 'SASL_SSL',
)
const passwordPlaceholder = computed(() =>
  editingHasPassword.value ? '留空保持已保存密码' : '输入密码',
)
const clientKeyPlaceholder = computed(() =>
  editingHasClientKey.value ? '留空保持已保存私钥' : '-----BEGIN PRIVATE KEY-----',
)

const isConnected = computed(() => activeConnection.value?.runtime?.state === 'connected')
const metadataForActive = computed<ClusterMetadata | null>(() =>
  metadata.value && metadataConnectionId.value === activeConnectionId.value ? metadata.value : null,
)
const activeBrokers = computed<BrokerInfo[]>(
  () => metadataForActive.value?.brokers ?? activeConnection.value?.runtime?.brokers ?? [],
)
function runtimeState(config: ConnectionConfigView): string {
  return config.runtime?.state ?? 'disconnected'
}

function statusText(state: string): string {
  switch (state) {
    case 'connected':
      return '已连接'
    case 'error':
      return '连接失败'
    default:
      return '未连接'
  }
}

function statusTone(state: string): string {
  switch (state) {
    case 'connected':
      return 'ok'
    case 'error':
      return 'error'
    default:
      return 'idle'
  }
}

function protocolSummary(config: ConnectionConfigView): string {
  if (config.sasl_mechanism) {
    return `${config.security_protocol} · SASL/${config.sasl_mechanism}`
  }
  return config.security_protocol
}

function authSummary(config: ConnectionConfigView): string {
  if (!config.security_protocol.startsWith('SASL')) return '无（非 SASL）'
  const user = config.username ? ` · ${config.username}` : ''
  return `${config.sasl_mechanism ?? '未设置'}${user}`
}

function brokerSummary(brokers: BrokerInfo[]): string {
  if (!brokers.length) return '—'
  return brokers.map((b) => `${b.host}:${b.port}`).join('、')
}

function validateForm(): boolean {
  formError.value = ''
  if (!form.name.trim()) {
    formError.value = '请填写连接名称'
    return false
  }
  if (!form.bootstrap_servers.trim()) {
    formError.value = '请填写 Bootstrap Servers'
    return false
  }
  const timeout = Number(form.timeout_ms)
  if (!Number.isFinite(timeout) || timeout < 1000 || timeout > 20_000) {
    formError.value = '连接超时时间必须在 1000–20000 毫秒之间'
    return false
  }
  if (usesSasl.value) {
    if (!form.sasl_mechanism) {
      formError.value = '请选择 SASL 认证方式'
      return false
    }
    if (!form.username.trim()) {
      formError.value = '请填写 SASL Username'
      return false
    }
    const hasPassword =
      !form.clearPassword && (form.password.length > 0 || editingHasPassword.value)
    if (!hasPassword) {
      formError.value = '请填写 SASL Password'
      return false
    }
  }
  if (usesSsl.value) {
    const certPresent = form.client_cert.trim().length > 0
    const keyPresent =
      !form.clearClientKey &&
      (form.client_key.trim().length > 0 || editingHasClientKey.value)
    if (certPresent !== keyPresent) {
      formError.value = '客户端证书与客户端私钥必须成对配置'
      return false
    }
  }
  return true
}

function buildInput(): ConnectionConfigInput {
  const sasl = usesSasl.value
  const ssl = usesSsl.value
  const password = sasl
    ? form.clearPassword
      ? ''
      : form.password.length > 0
        ? form.password
        : undefined
    : undefined
  const input: ConnectionConfigInput = {
    name: form.name.trim(),
    bootstrap_servers: form.bootstrap_servers.trim(),
    security_protocol: form.security_protocol,
    sasl_mechanism: sasl ? form.sasl_mechanism : null,
    username: sasl ? form.username.trim() : null,
    timeout_ms: Number(form.timeout_ms),
    ssl: ssl
      ? {
          ca_cert: form.ca_cert.trim() || null,
          client_cert: form.client_cert.trim() || null,
          client_key: form.clearClientKey
            ? ''
            : form.client_key.trim().length > 0
              ? form.client_key
              : undefined,
        }
      : null,
  }
  if (sasl) input.password = password
  return input
}

function openCreate(): void {
  Object.assign(form, emptyForm())
  editingId.value = null
  formError.value = ''
  formTestResult.value = null
  formOpen.value = true
}

function openEdit(config: ConnectionConfigView): void {
  selectActiveConnection(config.connection_id)
  Object.assign(form, emptyForm(), {
    name: config.name,
    bootstrap_servers: config.bootstrap_servers,
    security_protocol: config.security_protocol || 'PLAINTEXT',
    sasl_mechanism: config.sasl_mechanism || 'PLAIN',
    username: config.username ?? '',
    ca_cert: config.ssl.ca_cert ?? '',
    client_cert: config.ssl.client_cert ?? '',
    timeout_ms: config.timeout_ms || 10_000,
  })
  editingId.value = config.connection_id
  formError.value = ''
  formTestResult.value = null
  formOpen.value = true
}

function closeForm(): void {
  if (saving.value) return
  formOpen.value = false
  editingId.value = null
  formError.value = ''
  formTestResult.value = null
}

async function submitForm(): Promise<void> {
  if (saving.value || !validateForm()) return
  saving.value = true
  formError.value = ''
  try {
    const result = await saveConnectionConfig(editingId.value, buildInput())
    notice.value = result.disconnected
      ? '连接配置已保存；原运行连接已释放，请重新连接。'
      : '连接配置已保存。'
    actionError.value = ''
    lastTest.value = null
    saving.value = false
    closeForm()
  } catch (err) {
    formError.value = connectionErrorMessage(err)
  } finally {
    saving.value = false
  }
}

async function handleTestForm(): Promise<void> {
  if (testingForm.value || !validateForm()) return
  testingForm.value = true
  formError.value = ''
  formTestResult.value = null
  try {
    const result = await testConnectionDraft(editingId.value, buildInput())
    formTestResult.value = { ok: true, result }
  } catch (err) {
    formTestResult.value = { ok: false, error: connectionErrorMessage(err) }
  } finally {
    testingForm.value = false
  }
}

async function handleConnect(config: ConnectionConfigView): Promise<void> {
  if (busy.value) return
  busy.value = true
  actionError.value = ''
  notice.value = ''
  selectActiveConnection(config.connection_id)
  try {
    await connectConnection(config.connection_id)
    notice.value = `已连接到「${config.name}」`
    await refreshMetadata(config.connection_id)
  } catch (err) {
    actionError.value = `连接失败：${connectionErrorMessage(err)}`
    await loadConnections({ silent: true })
  } finally {
    busy.value = false
  }
}

async function handleDisconnect(config: ConnectionConfigView): Promise<void> {
  if (busy.value) return
  busy.value = true
  actionError.value = ''
  notice.value = ''
  try {
    await disconnectConnection(config.connection_id)
    if (metadataConnectionId.value === config.connection_id) {
      metadata.value = null
      metadataConnectionId.value = ''
    }
    notice.value = `已断开「${config.name}」，客户端资源已释放`
  } catch (err) {
    actionError.value = `断开失败：${connectionErrorMessage(err)}`
  } finally {
    busy.value = false
  }
}

async function handleDuplicate(config: ConnectionConfigView): Promise<void> {
  if (busy.value) return
  busy.value = true
  actionError.value = ''
  notice.value = ''
  try {
    const copy = await duplicateConnectionConfig(config.connection_id)
    notice.value = `已复制为「${copy.name}」`
    lastTest.value = null
  } catch (err) {
    actionError.value = `复制失败：${connectionErrorMessage(err)}`
  } finally {
    busy.value = false
  }
}

async function handleSetDefault(config: ConnectionConfigView): Promise<void> {
  if (busy.value) return
  busy.value = true
  actionError.value = ''
  notice.value = ''
  try {
    await setDefaultConnection(config.connection_id)
    notice.value = `已将「${config.name}」设为默认连接`
  } catch (err) {
    actionError.value = `设置默认失败：${connectionErrorMessage(err)}`
  } finally {
    busy.value = false
  }
}

async function handleTest(config: ConnectionConfigView): Promise<void> {
  if (busy.value) return
  busy.value = true
  actionError.value = ''
  notice.value = ''
  lastTest.value = null
  selectActiveConnection(config.connection_id)
  try {
    const result = await testConnectionById(config.connection_id)
    lastTest.value = { name: config.name, ok: true, result }
  } catch (err) {
    lastTest.value = { name: config.name, ok: false, error: connectionErrorMessage(err) }
  } finally {
    busy.value = false
  }
}

function requestDelete(config: ConnectionConfigView): void {
  const activeConsumers = config.runtime?.active_consumers ?? 0
  const connected =
    config.runtime?.state === 'connected' || activeConsumers > 0
  let force = activeConsumers > 0
  askConfirm({
    title: `删除连接「${config.name}」`,
    message: force
      ? `存在 ${activeConsumers} 个运行中的 Consumer 任务，删除会先停止这些任务并释放连接。`
      : connected
        ? '该连接正在运行，删除会先断开连接并释放客户端资源。'
        : '删除后该连接的加密凭据与配置会一并移除，无法恢复。',
    detail: '删除连接配置不会删除 Kafka 集群中的 Topic、消息或 Consumer Group Offset。',
    confirmLabel: force ? '强制删除并停止 Consumer' : '确认删除',
    danger: true,
    action: async () => {
      try {
        const result = await deleteConnectionConfig(config.connection_id, force)
        if (metadataConnectionId.value === config.connection_id) {
          metadata.value = null
          metadataConnectionId.value = ''
        }
        notice.value = `已删除「${config.name}」${
          result.cancelled_tasks > 0 ? `，并取消 ${result.cancelled_tasks} 个消费任务` : ''
        }`
        actionError.value = ''
        lastTest.value = null
        await loadConnections({ silent: true })
      } catch (err) {
        if (connectionErrorCode(err) === 'CONNECTION_IN_USE') {
          const details = connectionErrorDetails(err) as
            | { active_consumers?: number }
            | undefined
          force = true
          await loadConnections({ silent: true })
          throw new Error(
            `仍有运行中的 Consumer：${connectionErrorMessage(err)}。请再次点击确认以强制删除并停止 Consumer。${
              details?.active_consumers ? `（active_consumers=${details.active_consumers}）` : ''
            }`,
          )
        }
        throw new Error(connectionErrorMessage(err))
      }
    },
  })
}

async function refreshMetadata(connectionId?: string): Promise<void> {
  const id = connectionId ?? activeConnectionId.value
  const config = connectionConfigs.value.find((c) => c.connection_id === id)
  if (!config || config.runtime?.state !== 'connected') {
    if (metadataConnectionId.value === id) {
      metadata.value = null
      metadataConnectionId.value = ''
    }
    metadataError.value = ''
    return
  }
  metadataBusy.value = true
  metadataError.value = ''
  try {
    const data = await fetchClusterMetadata(id)
    if (activeConnectionId.value === id) {
      metadata.value = data
      metadataConnectionId.value = id
    }
  } catch (err) {
    if (activeConnectionId.value === id) metadataError.value = connectionErrorMessage(err)
  } finally {
    metadataBusy.value = false
  }
}

watch(activeConnectionId, (id) => {
  if (metadataConnectionId.value !== id) {
    metadata.value = null
    metadataConnectionId.value = ''
  }
  metadataError.value = ''
  const config = connectionConfigs.value.find((c) => c.connection_id === id)
  if (config?.runtime?.state === 'connected') void refreshMetadata(id)
})

watch(
  () => activeConnection.value?.runtime?.state,
  (state) => {
    if (state !== 'connected' && metadataConnectionId.value === activeConnectionId.value) {
      metadata.value = null
      metadataConnectionId.value = ''
      metadataError.value = ''
    }
  },
)

let timer: number | undefined

onMounted(async () => {
  await loadConnections()
  timer = window.setInterval(() => {
    if (settings.autoRefresh && !busy.value && !formOpen.value) {
      void loadConnections({ silent: true })
    }
  }, 5000)
})

onUnmounted(() => {
  if (timer !== undefined) window.clearInterval(timer)
})
</script>

<template>
  <section class="clusters">
    <SectionHeader
      title="Kafka 集群"
      description="管理多个 Kafka 集群连接：配置加密保存，运行连接独立生命周期，可测试连通性、查看状态与 Broker 信息，并在多个集群之间切换。"
    >
      <template #actions>
        <button
          class="btn"
          type="button"
          :disabled="connectionListLoading"
          @click="loadConnections()"
        >
          {{ connectionListLoading ? '加载中…' : '刷新状态' }}
        </button>
        <button class="btn primary" type="button" @click="openCreate">新建连接</button>
      </template>
    </SectionHeader>

    <p v-if="connectionListError" class="banner error" role="alert">
      加载连接配置失败：{{ connectionListError }}
    </p>
    <p v-if="notice" class="banner ok" role="status">{{ notice }}</p>
    <p v-if="actionError" class="banner error" role="alert">{{ actionError }}</p>

    <div
      v-if="!connectionConfigs.length && !connectionListLoading && !connectionListError"
      class="empty-state"
    >
      <div class="empty-icon">K</div>
      <h3>尚未配置 Kafka 集群</h3>
      <p>
        新建连接后填写 Bootstrap Servers、安全协议与认证信息。保存前可用「测试连接」验证网络、认证与 TLS 配置。
      </p>
      <button class="btn primary" type="button" @click="openCreate">新建连接</button>
    </div>

    <div v-else class="clusters-grid">
      <aside class="connection-list card" aria-label="已保存连接">
        <div class="list-head">
          <div>
            <h3>已保存连接</h3>
            <p>{{ connectionConfigs.length }} 个集群 · {{ connectedCount }} 个已连接</p>
          </div>
          <button
            class="btn small"
            type="button"
            :disabled="connectionListLoading"
            @click="loadConnections()"
          >
            刷新
          </button>
        </div>
        <div class="connection-items">
          <button
            v-for="config in connectionConfigs"
            :key="config.connection_id"
            class="connection-item"
            :class="{ active: config.connection_id === activeConnectionId }"
            type="button"
            :aria-pressed="config.connection_id === activeConnectionId"
            @click="selectActiveConnection(config.connection_id)"
          >
            <span class="item-top">
              <span class="item-name">{{ config.name }}</span>
              <span v-if="config.is_default" class="tag">默认</span>
              <span class="status-pill" :class="`tone-${statusTone(runtimeState(config))}`">
                <span class="status-dot" aria-hidden="true"></span>
                {{ statusText(runtimeState(config)) }}
              </span>
            </span>
            <span class="item-addr">{{ config.bootstrap_servers }}</span>
            <span class="item-meta">{{ protocolSummary(config) }}</span>
            <span v-if="config.runtime?.last_error" class="item-error">
              {{ config.runtime.last_error }}
            </span>
          </button>
        </div>
      </aside>

      <section v-if="activeConnection" class="detail">
        <header class="detail-head">
          <div class="detail-title">
            <h3>
              {{ activeConnection.name }}
              <span v-if="activeConnection.is_default" class="tag">默认</span>
            </h3>
            <p>{{ activeConnection.bootstrap_servers }} · {{ protocolSummary(activeConnection) }}</p>
          </div>
          <div class="detail-actions">
            <button
              class="btn small"
              type="button"
              :disabled="busy || activeConnection.is_default"
              @click="handleSetDefault(activeConnection)"
            >
              设为默认
            </button>
            <button class="btn small" type="button" :disabled="busy" @click="openEdit(activeConnection)">
              编辑
            </button>
            <button class="btn small" type="button" :disabled="busy" @click="handleDuplicate(activeConnection)">
              复制
            </button>
            <button class="btn small" type="button" :disabled="busy" @click="handleTest(activeConnection)">
              测试连接
            </button>
            <button
              v-if="isConnected"
              class="btn small"
              type="button"
              :disabled="busy"
              @click="handleDisconnect(activeConnection)"
            >
              断开
            </button>
            <button
              v-else
              class="btn small primary"
              type="button"
              :disabled="busy"
              @click="handleConnect(activeConnection)"
            >
              连接
            </button>
            <button
              class="btn small danger"
              type="button"
              :disabled="busy"
              @click="requestDelete(activeConnection)"
            >
              删除
            </button>
          </div>
        </header>

        <article class="card status-card">
          <div class="card-head">
            <div>
              <h4>连接状态</h4>
              <p>配置与运行实例分离：编辑配置会释放旧连接，需要重新连接。</p>
            </div>
            <span
              class="status-pill large"
              :class="`tone-${statusTone(activeConnection.runtime?.state ?? 'disconnected')}`"
            >
              <span class="status-dot" aria-hidden="true"></span>
              {{ statusText(activeConnection.runtime?.state ?? 'disconnected') }}
            </span>
          </div>
          <dl class="info-grid">
            <dt>运行状态</dt>
            <dd>{{ statusText(activeConnection.runtime?.state ?? 'disconnected') }}</dd>
            <dt>运行模式</dt>
            <dd>{{ activeConnection.runtime?.simulated ? '模拟（仅测试）' : '真实 Kafka' }}</dd>
            <dt>连接延迟</dt>
            <dd>
              {{
                activeConnection.runtime?.latency_ms != null
                  ? `${activeConnection.runtime.latency_ms} ms`
                  : '—'
              }}
            </dd>
            <dt>Broker 数量</dt>
            <dd>{{ activeBrokers.length }}</dd>
            <dt>活跃 Consumer</dt>
            <dd>{{ activeConnection.runtime?.active_consumers ?? 0 }}</dd>
            <dt>最近连接时间</dt>
            <dd>{{ formatTimestamp(activeConnection.runtime?.connected_at_ms) }}</dd>
            <dt>认证方式</dt>
            <dd>{{ authSummary(activeConnection) }}</dd>
            <dt>凭据存储</dt>
            <dd>
              密码 {{ activeConnection.has_password ? '已加密保存' : '未设置' }} · 客户端私钥
              {{ activeConnection.has_client_key ? '已加密保存' : '未设置' }}
            </dd>
            <dt>配置更新时间</dt>
            <dd>{{ formatTimestamp(activeConnection.updated_at_ms) }}</dd>
            <dt>默认连接</dt>
            <dd>
              {{ activeConnection.is_default ? '是' : '否' }}
              <span v-if="defaultConnectionId" class="muted-inline">
                · 当前默认 {{ defaultConnectionId }}
              </span>
            </dd>
          </dl>
          <p v-if="activeConnection.runtime?.last_error" class="error-inline" role="alert">
            最近错误：{{ activeConnection.runtime.last_error }}
          </p>
        </article>

        <article class="card broker-card">
          <div class="card-head">
            <div>
              <h4>Broker 信息</h4>
              <p v-if="metadataForActive">
                已拉取元数据：{{ metadataForActive.topics.length }} 个 Topic
              </p>
              <p v-else>连接成功后显示 Broker 列表，可手动刷新 Broker 与 Topic 元数据。</p>
            </div>
            <button
              class="btn small"
              type="button"
              :disabled="!isConnected || metadataBusy"
              @click="refreshMetadata()"
            >
              {{ metadataBusy ? '刷新中…' : '刷新 Broker / Topic' }}
            </button>
          </div>
          <p v-if="metadataError" class="error-inline" role="alert">
            获取元数据失败：{{ metadataError }}
          </p>
          <div v-if="activeBrokers.length" class="table-wrap">
            <table class="data-table">
              <thead>
                <tr>
                  <th>Broker ID</th>
                  <th>Host</th>
                  <th>Port</th>
                  <th>Rack</th>
                  <th>来源</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="broker in activeBrokers" :key="`${broker.id}-${broker.host}-${broker.port}`">
                  <td>{{ broker.id }}</td>
                  <td><code>{{ broker.host }}</code></td>
                  <td>{{ broker.port }}</td>
                  <td>{{ broker.rack || '—' }}</td>
                  <td>{{ broker.simulated ? '模拟' : 'Kafka' }}</td>
                </tr>
              </tbody>
            </table>
          </div>
          <p v-else class="muted">当前未获取到 Broker 信息（连接未建立或处于错误状态）。</p>
          <div v-if="metadataForActive && metadataForActive.topics.length" class="topic-preview">
            <h5>Topic 预览（最多展示前 12 个）</h5>
            <div class="topic-chips">
              <span
                v-for="topic in metadataForActive.topics.slice(0, 12)"
                :key="topic.name"
                class="topic-chip"
              >
                {{ topic.name }}
                <em>{{ topic.partitions }} 分区 / RF {{ topic.replication_factor }}</em>
              </span>
            </div>
          </div>
        </article>

        <article
          v-if="lastTest"
          class="card test-card"
          :class="lastTest.ok ? 'test-ok' : 'test-error'"
          role="status"
        >
          <div class="card-head">
            <h4>测试结果 · {{ lastTest.name }}</h4>
            <button class="btn small" type="button" @click="lastTest = null">关闭</button>
          </div>
          <template v-if="lastTest.ok && lastTest.result">
            <p class="test-summary">
              连接成功：{{ lastTest.result.brokers.length }} 个 Broker，{{
                lastTest.result.topic_count
              }}
              个 Topic，耗时 {{ lastTest.result.latency_ms }} ms
              <span v-if="lastTest.result.simulated">（模拟后端）</span>
            </p>
            <p class="muted">Broker：{{ brokerSummary(lastTest.result.brokers) }}</p>
          </template>
          <p v-else class="error-inline" role="alert">{{ lastTest.error }}</p>
        </article>
      </section>
    </div>

    <div v-if="formOpen" class="modal-backdrop" @click.self="closeForm">
      <div class="modal card" role="dialog" aria-modal="true" aria-labelledby="connection-form-title">
        <header class="modal-head">
          <div>
            <h3 id="connection-form-title">{{ editingId ? '编辑连接' : '新建连接' }}</h3>
            <p>密码与客户端私钥只在保存时加密落盘，界面不会回显明文。</p>
          </div>
          <button class="btn small" type="button" :disabled="saving" @click="closeForm">关闭</button>
        </header>

        <div class="form-grid">
          <label class="field span-2">
            <span>连接名称</span>
            <input
              v-model="form.name"
              class="input"
              type="text"
              maxlength="120"
              placeholder="例如：生产集群"
              autocomplete="off"
            />
          </label>
          <label class="field span-2">
            <span>Bootstrap Servers</span>
            <input
              v-model="form.bootstrap_servers"
              class="input"
              type="text"
              placeholder="broker1:9092,broker2:9092"
              autocomplete="off"
            />
            <small>多个地址用英文逗号分隔，主机与端口需可被 Sidecar 访问。</small>
          </label>
          <label class="field">
            <span>安全协议</span>
            <select v-model="form.security_protocol" class="input">
              <option value="PLAINTEXT">PLAINTEXT</option>
              <option value="SSL">SSL</option>
              <option value="SASL_PLAINTEXT">SASL_PLAINTEXT</option>
              <option value="SASL_SSL">SASL_SSL</option>
            </select>
          </label>
          <label class="field">
            <span>连接超时（ms）</span>
            <input
              v-model.number="form.timeout_ms"
              class="input"
              type="number"
              min="1000"
              max="20000"
              step="1000"
            />
            <small>1000–20000 ms，约束建连与元数据请求。</small>
          </label>

          <template v-if="usesSasl">
            <label class="field">
              <span>SASL 认证方式</span>
              <select v-model="form.sasl_mechanism" class="input">
                <option value="PLAIN">SASL/PLAIN</option>
                <option value="SCRAM-SHA-256">SASL/SCRAM-SHA-256</option>
                <option value="SCRAM-SHA-512">SASL/SCRAM-SHA-512</option>
              </select>
              <small>SASL/GSSAPI 首版未启用（需要 Kerberos 运行时依赖）。</small>
            </label>
            <label class="field">
              <span>Username</span>
              <input
                v-model="form.username"
                class="input"
                type="text"
                autocomplete="off"
                placeholder="SASL 用户名"
              />
            </label>
            <label class="field span-2">
              <span>Password</span>
              <input
                v-model="form.password"
                class="input"
                type="password"
                autocomplete="new-password"
                :placeholder="passwordPlaceholder"
              />
              <label v-if="editingHasPassword" class="check-inline">
                <input v-model="form.clearPassword" type="checkbox" />
                <span>清除已保存密码</span>
              </label>
              <small>留空保存时保留现有密码；保存后磁盘仅存 AES-256-GCM 密文。</small>
            </label>
          </template>

          <template v-if="usesSsl">
            <label class="field span-2">
              <span>CA 证书（可选）</span>
              <textarea
                v-model="form.ca_cert"
                class="input textarea"
                rows="3"
                placeholder="-----BEGIN CERTIFICATE-----"
                spellcheck="false"
              ></textarea>
              <small>PEM 文本；留空使用系统信任库或集群免 CA 校验配置。</small>
            </label>
            <label class="field span-2">
              <span>客户端证书（可选）</span>
              <textarea
                v-model="form.client_cert"
                class="input textarea"
                rows="3"
                placeholder="-----BEGIN CERTIFICATE-----"
                spellcheck="false"
              ></textarea>
            </label>
            <label class="field span-2">
              <span>客户端私钥（可选）</span>
              <textarea
                v-model="form.client_key"
                class="input textarea"
                rows="3"
                :placeholder="clientKeyPlaceholder"
                spellcheck="false"
              ></textarea>
              <label v-if="editingHasClientKey" class="check-inline">
                <input v-model="form.clearClientKey" type="checkbox" />
                <span>清除已保存私钥</span>
              </label>
              <small>客户端证书与私钥必须成对配置；私钥保存前加密。</small>
            </label>
          </template>
        </div>

        <p v-if="formError" class="error-inline" role="alert">{{ formError }}</p>
        <div
          v-if="formTestResult"
          class="form-test-result"
          :class="formTestResult.ok ? 'ok' : 'error'"
          role="status"
        >
          <template v-if="formTestResult.ok && formTestResult.result">
            测试通过：{{ formTestResult.result.brokers.length }} 个 Broker，{{
              formTestResult.result.topic_count
            }}
            个 Topic，耗时 {{ formTestResult.result.latency_ms }} ms
            <span v-if="formTestResult.result.simulated">（模拟后端）</span>
          </template>
          <template v-else>{{ formTestResult.error }}</template>
        </div>

        <footer class="modal-foot">
          <button
            class="btn"
            type="button"
            :disabled="saving || testingForm"
            @click="handleTestForm"
          >
            {{ testingForm ? '测试中…' : '测试连接' }}
          </button>
          <span class="spacer"></span>
          <button class="btn" type="button" :disabled="saving" @click="closeForm">取消</button>
          <button class="btn primary" type="button" :disabled="saving" @click="submitForm">
            {{ saving ? '保存中…' : '保存' }}
          </button>
        </footer>
      </div>
    </div>

  </section>
</template>

<style scoped>
.clusters {
  min-width: 0;
}

.card {
  padding: 16px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--bg-panel);
}

.banner {
  display: flex;
  gap: 8px;
  margin: 0 0 12px;
  padding: 9px 11px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  font-size: 12.5px;
  line-height: 1.55;
}

.banner.ok {
  color: var(--text-1);
  border-color: color-mix(in srgb, var(--success) 35%, transparent);
  background: color-mix(in srgb, var(--success) 10%, transparent);
}

.banner.error {
  color: var(--danger-fg);
  border-color: var(--danger-border);
  background: var(--danger-tint);
}

.empty-state {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  min-height: 340px;
  padding: 32px 24px;
  border: 1px dashed var(--border);
  border-radius: var(--radius-lg);
  background: color-mix(in srgb, var(--bg-panel) 72%, transparent);
  text-align: center;
}

.empty-icon {
  display: grid;
  place-items: center;
  width: 48px;
  height: 48px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  color: var(--accent);
  background: var(--accent-tint);
  font-size: 20px;
  font-weight: 700;
}

.empty-state h3 {
  margin: 4px 0 0;
  font-size: 15px;
}

.empty-state p {
  max-width: 520px;
  margin: 0 0 6px;
  color: var(--text-2);
  font-size: 13px;
  line-height: 1.65;
}

.clusters-grid {
  display: grid;
  grid-template-columns: minmax(260px, 320px) minmax(0, 1fr);
  gap: 14px;
  align-items: start;
}

.connection-list {
  padding: 12px;
  position: sticky;
  top: 0;
}

.list-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 8px;
  margin-bottom: 10px;
}

.list-head h3,
.detail h3,
.card h4,
.modal h3 {
  margin: 0;
  color: var(--text-1);
  font-weight: 650;
}

.list-head h3 {
  font-size: 13px;
}

.list-head p,
.card-head p,
.modal-head p {
  margin: 3px 0 0;
  color: var(--text-3);
  font-size: 12px;
  line-height: 1.5;
}

.connection-items {
  display: flex;
  flex-direction: column;
  gap: 6px;
  max-height: calc(100vh - 250px);
  overflow: auto;
  padding-right: 2px;
}

.connection-item {
  display: block;
  width: 100%;
  padding: 9px 10px;
  border: 1px solid transparent;
  border-radius: var(--radius-md);
  color: var(--text-1);
  background: transparent;
  text-align: left;
  cursor: pointer;
}

.connection-item:hover {
  background: var(--bg-hover);
}

.connection-item.active {
  border-color: color-mix(in srgb, var(--accent) 35%, transparent);
  background: var(--accent-tint);
}

.connection-item:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 1px;
}

.item-top {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
  min-width: 0;
}

.item-name {
  display: inline-block;
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 13px;
  font-weight: 600;
}

.item-addr,
.item-meta {
  display: block;
  margin-top: 3px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text-2);
  font-size: 11.5px;
}

.item-meta {
  color: var(--text-3);
}

.item-error {
  display: -webkit-box;
  margin-top: 4px;
  overflow: hidden;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  color: var(--danger-fg);
  font-size: 11.5px;
  line-height: 1.45;
  word-break: break-word;
}

.tag {
  padding: 1px 6px;
  border: 1px solid color-mix(in srgb, var(--accent) 35%, transparent);
  border-radius: var(--radius-pill);
  color: var(--accent);
  background: var(--accent-tint);
  font-size: 10.5px;
  line-height: 1.5;
  white-space: nowrap;
}

.status-pill {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 1px 7px;
  border-radius: var(--radius-pill);
  border: 1px solid var(--border);
  color: var(--text-2);
  background: var(--bg-hover);
  font-size: 10.5px;
  line-height: 1.5;
  white-space: nowrap;
}

.status-pill.large {
  padding: 3px 9px;
  font-size: 11.5px;
}

.status-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--text-3);
}

.status-pill.tone-ok {
  border-color: color-mix(in srgb, var(--success) 35%, transparent);
  color: var(--success-fg);
  background: color-mix(in srgb, var(--success) 12%, transparent);
}

.status-pill.tone-ok .status-dot {
  background: var(--success);
}

.status-pill.tone-error {
  border-color: var(--danger-border);
  color: var(--danger-fg);
  background: var(--danger-tint);
}

.status-pill.tone-error .status-dot {
  background: var(--danger);
}

.detail {
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-width: 0;
}

.detail-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 10px;
}

.detail-title {
  min-width: 0;
}

.detail-title h3 {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
  font-size: 16px;
}

.detail-title p {
  margin: 3px 0 0;
  color: var(--text-2);
  font-size: 12px;
  word-break: break-all;
}

.detail-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  padding: 7px 13px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  color: var(--text-1);
  background: var(--bg-panel);
  font-size: 12.5px;
  cursor: pointer;
}

.btn:hover:not(:disabled) {
  border-color: var(--accent);
  background: var(--bg-hover);
}

.btn.primary {
  border-color: color-mix(in srgb, var(--accent) 55%, transparent);
  color: #ffffff;
  background: var(--accent);
}

.btn.primary:hover:not(:disabled) {
  filter: brightness(1.06);
}

.btn.danger {
  border-color: var(--danger-border);
  color: var(--danger-fg);
  background: var(--danger-tint);
}

.btn.danger:hover:not(:disabled) {
  border-color: var(--danger);
  background: color-mix(in srgb, var(--danger) 18%, transparent);
}

.btn.small {
  padding: 4px 9px;
  font-size: 11.5px;
}

.btn:disabled {
  opacity: 0.48;
  cursor: not-allowed;
}

.card-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 10px;
  margin-bottom: 10px;
}

.card h4 {
  font-size: 13px;
}

.card-head p {
  margin-top: 2px;
}

.info-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 8px 18px;
  margin: 0;
  font-size: 12.5px;
}

.info-grid dt {
  color: var(--text-3);
  margin: 0;
}

.info-grid dd {
  color: var(--text-1);
  margin: 0 0 5px;
  word-break: break-word;
}

.muted,
.muted-inline {
  color: var(--text-2);
  font-size: 12px;
  line-height: 1.6;
}

.muted {
  margin: 4px 0 0;
}

.error-inline {
  margin: 8px 0 0;
  padding: 7px 9px;
  border: 1px solid var(--danger-border);
  border-radius: var(--radius-md);
  color: var(--danger-fg);
  background: var(--danger-tint);
  font-size: 12px;
  line-height: 1.55;
  word-break: break-word;
}

.table-wrap {
  overflow: auto;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
}

.data-table {
  width: 100%;
  border-collapse: collapse;
  font-size: 12px;
}

.data-table th,
.data-table td {
  padding: 7px 9px;
  border-bottom: 1px solid var(--border);
  text-align: left;
  white-space: nowrap;
}

.data-table th {
  color: var(--text-3);
  font-weight: 600;
  background: var(--bg-hover);
}

.data-table tr:last-child td {
  border-bottom: 0;
}

code {
  padding: 1px 5px;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  font-size: 11.5px;
}

.topic-preview {
  margin-top: 12px;
}

.topic-preview h5 {
  margin: 0 0 6px;
  color: var(--text-2);
  font-size: 12px;
  font-weight: 600;
}

.topic-chips {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
}

.topic-chip {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 3px 7px;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  color: var(--text-1);
  background: var(--bg-hover);
  font-size: 11.5px;
}

.topic-chip em {
  color: var(--text-3);
  font-style: normal;
  font-size: 10.5px;
}

.test-card.test-ok {
  border-color: color-mix(in srgb, var(--success) 35%, transparent);
}

.test-card.test-error {
  border-color: var(--danger-border);
}

.test-summary {
  margin: 0;
  color: var(--text-1);
  font-size: 12.5px;
  line-height: 1.6;
}

.modal-backdrop {
  position: fixed;
  inset: 0;
  z-index: 20;
  display: flex;
  align-items: flex-start;
  justify-content: center;
  padding: 32px 18px;
  overflow: auto;
  background: rgba(6, 7, 12, 0.62);
}

.modal {
  width: min(720px, 100%);
  padding: 18px;
  box-shadow: 0 18px 50px rgba(0, 0, 0, 0.35);
}

.modal.small {
  width: min(440px, 100%);
}

.modal-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 14px;
}

.modal h3 {
  font-size: 15px;
}

.form-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 11px 12px;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
  color: var(--text-2);
  font-size: 12px;
}

.field.span-2 {
  grid-column: 1 / -1;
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

.textarea {
  min-height: 68px;
  resize: vertical;
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: 11.5px;
  line-height: 1.45;
}

.check-inline {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  align-self: flex-start;
  color: var(--text-2);
  font-size: 11.5px;
  cursor: pointer;
}

.form-test-result {
  margin-top: 10px;
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  font-size: 12px;
  line-height: 1.55;
}

.form-test-result.ok {
  border-color: color-mix(in srgb, var(--success) 35%, transparent);
  color: var(--text-1);
  background: color-mix(in srgb, var(--success) 10%, transparent);
}

.form-test-result.error {
  border-color: var(--danger-border);
  color: var(--danger-fg);
  background: var(--danger-tint);
}

.modal-foot {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-top: 16px;
}

.modal-foot .spacer {
  flex: 1 1 auto;
}

@media (max-width: 900px) {
  .clusters-grid {
    grid-template-columns: 1fr;
  }

  .connection-list {
    position: static;
  }

  .connection-items {
    max-height: 240px;
  }

  .info-grid {
    grid-template-columns: 1fr;
  }
}

@media (max-width: 620px) {
  .form-grid {
    grid-template-columns: 1fr;
  }

  .field.span-2 {
    grid-column: auto;
  }
}
</style>
