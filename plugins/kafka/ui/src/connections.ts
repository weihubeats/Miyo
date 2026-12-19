/**
 * Kafka 连接配置与运行状态共享 Store。
 *
 * 配置（connections.json，凭据加密）与运行连接（Sidecar 内存）由后端分离管理；
 * 这里把两者合并成 UI 视图，并维护当前选中的集群（多集群切换）。
 */
import { computed, ref } from 'vue'
import { HostRpcError } from './rpc'
import { sidecarRequest } from './sidecar'

export interface BrokerInfo {
  id: number
  host: string
  port: number
  rack?: string | null
  simulated: boolean
}

export interface ConnectionStatus {
  connection_id: string
  name: string
  bootstrap_servers: string
  security_protocol: string
  state: 'connected' | 'error' | 'disconnected' | string
  brokers: BrokerInfo[]
  simulated: boolean
  last_error?: string | null
  latency_ms?: number | null
  active_consumers?: number
  connected_at_ms?: number | null
}

export interface SslView {
  ca_cert?: string | null
  client_cert?: string | null
  has_client_key: boolean
}

export interface ConnectionConfigView {
  connection_id: string
  name: string
  bootstrap_servers: string
  security_protocol: string
  sasl_mechanism?: string | null
  username?: string | null
  ssl: SslView
  timeout_ms: number
  is_default: boolean
  has_password: boolean
  has_client_key: boolean
  created_at_ms: number
  updated_at_ms: number
  runtime?: ConnectionStatus | null
}

export interface ConnectionConfigListData {
  connections: ConnectionConfigView[]
  default_connection_id: string | null
}

export interface ConnectionSslInput {
  ca_cert?: string | null
  client_cert?: string | null
  client_key?: string | null
}

export interface ConnectionConfigInput {
  name: string
  bootstrap_servers: string
  security_protocol: string
  sasl_mechanism?: string | null
  username?: string | null
  password?: string | null
  ssl?: ConnectionSslInput | null
  timeout_ms?: number | null
}

export interface ConnectionSaveResult {
  config: ConnectionConfigView
  disconnected: boolean
}

export interface ConnectionDeleteResult {
  connection_id: string
  deleted: boolean
  disconnected: boolean
  cancelled_tasks: number
}

export interface ConnectionTestResult {
  ok: boolean
  connection_id?: string | null
  latency_ms: number
  brokers: BrokerInfo[]
  topic_count: number
  simulated: boolean
}

export interface ClusterMetadata {
  cluster_id?: string | null
  brokers: BrokerInfo[]
  topics: { name: string; partitions: number; replication_factor: number }[]
  simulated: boolean
}

export const connectionConfigs = ref<ConnectionConfigView[]>([])
export const connectionListLoading = ref(false)
export const connectionListError = ref('')
export const defaultConnectionId = ref<string | null>(null)
export const activeConnectionId = ref('')

export const activeConnection = computed<ConnectionConfigView | null>(
  () => connectionConfigs.value.find((c) => c.connection_id === activeConnectionId.value) ?? null,
)

export const connectedCount = computed(
  () => connectionConfigs.value.filter((c) => c.runtime?.state === 'connected').length,
)

export function connectionErrorCode(err: unknown): string {
  return err instanceof HostRpcError ? err.code : ''
}

export function connectionErrorDetails(err: unknown): unknown {
  return err instanceof HostRpcError ? err.details : undefined
}

export function connectionErrorMessage(err: unknown): string {
  if (err instanceof HostRpcError) {
    return err.code ? `${err.message}（${err.code}）` : err.message
  }
  return err instanceof Error ? err.message : String(err)
}

let loadSeq = 0

export async function loadConnections(
  options: { silent?: boolean } = {},
): Promise<void> {
  const seq = ++loadSeq
  if (!options.silent) connectionListLoading.value = true
  try {
    const data = await sidecarRequest<ConnectionConfigListData>('connection_config_list')
    if (seq !== loadSeq) return
    connectionConfigs.value = Array.isArray(data.connections) ? data.connections : []
    defaultConnectionId.value = data.default_connection_id ?? null
    connectionListError.value = ''
    const exists = connectionConfigs.value.some(
      (c) => c.connection_id === activeConnectionId.value,
    )
    if (!exists) {
      const fallback =
        connectionConfigs.value.find(
          (c) => c.connection_id === defaultConnectionId.value,
        ) ?? connectionConfigs.value[0]
      activeConnectionId.value = fallback?.connection_id ?? ''
    }
  } catch (err) {
    if (seq === loadSeq) {
      connectionListError.value = connectionErrorMessage(err)
    }
  } finally {
    if (seq === loadSeq) connectionListLoading.value = false
  }
}

export function selectActiveConnection(connectionId: string): void {
  activeConnectionId.value = connectionId
}

export async function saveConnectionConfig(
  connectionId: string | null,
  config: ConnectionConfigInput,
): Promise<ConnectionSaveResult> {
  const params: Record<string, unknown> = { config }
  if (connectionId) params.connection_id = connectionId
  const result = await sidecarRequest<ConnectionSaveResult>('connection_config_save', params)
  activeConnectionId.value = result.config.connection_id
  await loadConnections({ silent: true })
  return result
}

export async function deleteConnectionConfig(
  connectionId: string,
  force = false,
): Promise<ConnectionDeleteResult> {
  const result = await sidecarRequest<ConnectionDeleteResult>('connection_config_delete', {
    connection_id: connectionId,
    force,
  })
  if (activeConnectionId.value === connectionId) activeConnectionId.value = ''
  await loadConnections({ silent: true })
  return result
}

export async function duplicateConnectionConfig(
  connectionId: string,
  name?: string,
): Promise<ConnectionConfigView> {
  const params: Record<string, unknown> = { connection_id: connectionId }
  if (name) params.name = name
  const copy = await sidecarRequest<ConnectionConfigView>(
    'connection_config_duplicate',
    params,
  )
  activeConnectionId.value = copy.connection_id
  await loadConnections({ silent: true })
  return copy
}

export async function setDefaultConnection(connectionId: string): Promise<void> {
  await sidecarRequest('connection_config_set_default', { connection_id: connectionId })
  await loadConnections({ silent: true })
}

export async function testConnectionById(connectionId: string): Promise<ConnectionTestResult> {
  return sidecarRequest<ConnectionTestResult>('connection_test', {
    connection_id: connectionId,
  })
}

export async function testConnectionDraft(
  connectionId: string | null,
  config: ConnectionConfigInput,
): Promise<ConnectionTestResult> {
  const params: Record<string, unknown> = { config }
  if (connectionId) params.connection_id = connectionId
  return sidecarRequest<ConnectionTestResult>('connection_test', params)
}

export async function connectConnection(connectionId: string): Promise<ConnectionStatus> {
  const info = await sidecarRequest<ConnectionStatus>('connect', {
    connection_id: connectionId,
  })
  await loadConnections({ silent: true })
  return info
}

export async function disconnectConnection(connectionId: string): Promise<void> {
  await sidecarRequest('disconnect', { connection_id: connectionId })
  await loadConnections({ silent: true })
}

export async function fetchClusterMetadata(
  connectionId: string,
  topics: string[] = [],
): Promise<ClusterMetadata> {
  return sidecarRequest<ClusterMetadata>('cluster_metadata', {
    connection_id: connectionId,
    topics,
  })
}

export function formatTimestamp(value?: number | null): string {
  if (!value) return '—'
  try {
    return new Date(value).toLocaleString()
  } catch {
    return String(value)
  }
}
