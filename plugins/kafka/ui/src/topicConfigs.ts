/**
 * Topic 配置展示 / 过滤 / 修改预览与结果判定的纯函数层。
 *
 * 说明文案与真实配置值严格分离：KafkaConfigDoc 只用于 Tooltip 与风险提示，
 * 任何展示值都直接来自 Broker 返回的 TopicConfigItem。
 */
import type {
  TopicConfigChange,
  TopicConfigChangeResult,
  TopicConfigItem,
  TopicConfigUpdateResult,
} from './topics.ts'

export const CONFIG_SOURCE_LABELS: Readonly<Record<string, string>> = Object.freeze({
  DYNAMIC_TOPIC: 'Topic 动态覆盖',
  DYNAMIC_BROKER: 'Broker 动态',
  DYNAMIC_DEFAULT_BROKER: 'Broker 默认动态',
  STATIC_BROKER: 'Broker 静态',
  DEFAULT: 'Broker 默认',
  UNKNOWN: '未知来源',
})

export const CONFIG_SOURCE_ORDER: Readonly<Record<string, number>> = Object.freeze({
  DYNAMIC_TOPIC: 0,
  DYNAMIC_BROKER: 1,
  DYNAMIC_DEFAULT_BROKER: 2,
  STATIC_BROKER: 3,
  DEFAULT: 4,
  UNKNOWN: 5,
})

export function configSourceLabel(source: string): string {
  return CONFIG_SOURCE_LABELS[source] ?? source
}

export function configSourceTone(source: string): 'dynamic' | '' {
  return source === 'DYNAMIC_TOPIC' ? 'dynamic' : ''
}

export type ConfigFilterId =
  | 'all'
  | 'dynamic_topic'
  | 'broker_default'
  | 'broker_dynamic'
  | 'read_only'
  | 'editable'
  | 'sensitive'

export interface ConfigFilterOption {
  id: ConfigFilterId
  label: string
}

export const CONFIG_FILTERS: readonly ConfigFilterOption[] = Object.freeze([
  Object.freeze({ id: 'all', label: '全部配置' }),
  Object.freeze({ id: 'dynamic_topic', label: 'Topic 动态覆盖' }),
  Object.freeze({ id: 'broker_default', label: 'Broker 默认' }),
  Object.freeze({ id: 'broker_dynamic', label: 'Broker 动态配置' }),
  Object.freeze({ id: 'read_only', label: '只读' }),
  Object.freeze({ id: 'editable', label: '可修改' }),
  Object.freeze({ id: 'sensitive', label: '敏感配置' }),
] as const)

export interface KafkaConfigDoc {
  name: string
  /** 面向配置表格 Tooltip 的中文说明。 */
  summary: string
  detail?: string
  /** 修改该配置时可能带来的风险提示。 */
  risk?: string
}

const CONFIG_DOC_DATA: Record<string, KafkaConfigDoc> = {
  'retention.ms': {
    name: 'retention.ms',
    summary: '消息保留时间（毫秒）：超过该时间的日志分段会被删除或压缩，-1 表示不限时间。',
    detail: '仅对 cleanup.policy 包含 delete 的日志生效；实际保留还受 retention.bytes 与日志分段大小影响。',
    risk: '影响消息保留：调小会加速历史消息清理，未消费消息可能被删除；调大可能增加磁盘占用。',
  },
  'retention.bytes': {
    name: 'retention.bytes',
    summary: '每个分区保留的日志总字节数上限，-1 表示不限制大小。',
    detail: '达到上限后按日志分段删除旧数据；与 retention.ms 同时存在时任一条件满足即触发清理。',
    risk: '影响消息保留：调小会更快删除旧消息，调大可能占满 Broker 磁盘。',
  },
  'cleanup.policy': {
    name: 'cleanup.policy',
    summary: '日志清理策略：delete（按时间/大小删除）或 compact（按 Key 压缩保留最新值），可组合为 delete,compact。',
    detail: '修改清理策略会改变日志生命周期与消息保留语义。',
    risk: '影响消息保留与消费者语义：改为 compact 会按 Key 压缩旧消息，改为 delete 会删除过期消息。',
  },
  'compression.type': {
    name: 'compression.type',
    summary: '消息压缩类型：producer（沿用生产者压缩）、uncompressed、gzip、snappy、lz4、zstd。',
    detail: 'Broker 端重新压缩会增加 CPU 开销；不同压缩算法需生产者/消费者客户端支持。',
    risk: '影响生产者、消费者与 Broker 负载：变更压缩类型可能带来兼容性问题或额外 CPU/磁盘开销。',
  },
  'min.insync.replicas': {
    name: 'min.insync.replicas',
    summary: '写入成功所需的最小同步副本数（ISR），通常与生产者 acks=all 配合保证数据安全。',
    detail: '值不能大于 Topic 的副本数；ISR 数量低于该值时写入会被 Broker 拒绝。',
    risk: '影响生产者写入与数据安全：调大可能导致 acks=all 生产者写入失败；调小会降低写入持久性。',
  },
  'segment.bytes': {
    name: 'segment.bytes',
    summary: '每个日志分段的字节大小，决定日志切分与清理/压缩的粒度。',
    detail: '分段过小会增加文件数量与索引开销，过大可能延迟日志清理和压缩。',
    risk: '影响消息保留与性能：变更分段大小会改变清理/压缩粒度及 Broker 文件数量。',
  },
  'max.message.bytes': {
    name: 'max.message.bytes',
    summary: 'Broker 允许写入的单条消息批次最大字节数（包含 Key、Headers 等开销）。',
    detail: '生产者与消费者还需配置匹配的 max.request.size / fetch.max.bytes。',
    risk: '影响生产者与消费者：调小会导致较大的消息生产失败；调大可能增加内存与网络压力。',
  },
  'delete.retention.ms': {
    name: 'delete.retention.ms',
    summary: '压缩日志中删除标记（tombstone）的保留时间（毫秒），超时后才会真正清理。',
    detail: '仅对 cleanup.policy 包含 compact 的 Topic 有意义。',
    risk: '影响消息保留与数据安全：过短可能让消费者读到已删除数据，过长会占用磁盘空间。',
  },
  'unclean.leader.election.enable': {
    name: 'unclean.leader.election.enable',
    summary: '是否允许非同步副本（out-of-sync replica）成为 Leader，以可用性换取可能的数据丢失。',
    risk: '影响数据安全：开启后可能在 ISR 不足时丢失已确认消息。',
  },
  'message.timestamp.type': {
    name: 'message.timestamp.type',
    summary: '消息时间戳类型：CreateTime（生产者创建时间）或 LogAppendTime（Broker 写入时间）。',
    risk: '影响生产者与消费者：变更时间戳类型会影响基于时间的查询、保留与消费逻辑。',
  },
  'min.cleanable.dirty.ratio': {
    name: 'min.cleanable.dirty.ratio',
    summary: '日志压缩器触发清理的脏数据比例阈值，越小越频繁压缩但占用更多 CPU/IO。',
    risk: '影响消息保留与性能：变更该值会影响压缩频率、磁盘占用与 Broker IO。',
  },
  'max.compaction.lag.ms': {
    name: 'max.compaction.lag.ms',
    summary: '消息在压缩日志中等待压缩的最长时间（毫秒），用于限制脏数据滞留。',
    risk: '影响消息保留与性能：调小会增加压缩频率，调大可能让旧 Key 数据滞留更久。',
  },
  'flush.messages': {
    name: 'flush.messages',
    summary: 'Broker 在多少条消息后强制将日志刷盘；过小会显著增加磁盘 IO。',
    risk: '影响数据安全与性能：调整刷盘频率会影响持久性与磁盘写入压力。',
  },
}

export const KAFKA_CONFIG_DOCS: Readonly<Record<string, KafkaConfigDoc>> = Object.freeze(
  CONFIG_DOC_DATA,
)

/** 查找配置说明；未收录的配置返回 null，绝不用说明文案替代真实值。 */
export function configDocFor(name: string): KafkaConfigDoc | null {
  return KAFKA_CONFIG_DOCS[name] ?? null
}

export function isEditableConfig(item: Pick<TopicConfigItem, 'is_read_only' | 'is_sensitive'>): boolean {
  return !item.is_read_only && !item.is_sensitive
}

export function matchesConfigFilter(item: TopicConfigItem, filter: ConfigFilterId): boolean {
  switch (filter) {
    case 'all':
      return true
    case 'dynamic_topic':
      return item.source === 'DYNAMIC_TOPIC'
    case 'broker_default':
      return item.source === 'DEFAULT' || item.source === 'STATIC_BROKER'
    case 'broker_dynamic':
      return item.source === 'DYNAMIC_BROKER' || item.source === 'DYNAMIC_DEFAULT_BROKER'
    case 'read_only':
      return item.is_read_only
    case 'editable':
      return isEditableConfig(item)
    case 'sensitive':
      return item.is_sensitive
    default:
      return true
  }
}

/**
 * 搜索配置名称与真实值（支持空格分隔的多关键词组合，需全部命中）。
 * 敏感配置的 value 由后端置空，因此无法通过搜索命中隐藏值。
 */
export function matchesConfigQuery(item: TopicConfigItem, query: string): boolean {
  const terms = query
    .trim()
    .toLowerCase()
    .split(/\s+/)
    .filter(Boolean)
  if (!terms.length) return true
  const haystack = `${item.name}\n${item.value ?? ''}\n${configSourceLabel(item.source)}`.toLowerCase()
  return terms.every((term) => haystack.includes(term))
}

export interface TopicConfigRowView {
  name: string
  value: string | null
  valueDisplay: string
  hasValue: boolean
  isSensitive: boolean
  isUnset: boolean
  source: string
  sourceLabel: string
  sourceTone: 'dynamic' | ''
  isReadOnly: boolean
  isEditable: boolean
  isDynamicTopic: boolean
  permissionLabel: string
  doc: KafkaConfigDoc | null
  canView: boolean
  canCopy: boolean
  canReset: boolean
}

export function formatConfigValue(value: string | null | undefined): string {
  if (value === null || value === undefined) return '—（未设置）'
  if (value === '') return '（空字符串）'
  return value
}

export function configPermissionLabel(
  item: Pick<TopicConfigItem, 'is_read_only' | 'is_sensitive'>,
): string {
  if (item.is_read_only && item.is_sensitive) return '只读 · 敏感'
  if (item.is_read_only) return '只读'
  if (item.is_sensitive) return '不可修改（敏感）'
  return '可修改'
}

function buildConfigRow(item: TopicConfigItem): TopicConfigRowView {
  const editable = isEditableConfig(item)
  const sensitive = item.is_sensitive
  const value = sensitive ? null : (item.value ?? null)
  const hasValue = !sensitive && item.value !== null && item.value !== undefined
  const isUnset = !sensitive && (item.value === null || item.value === undefined)
  const valueDisplay = sensitive
    ? '已隐藏（敏感）'
    : isUnset
      ? '—（未设置）'
      : formatConfigValue(item.value)
  return {
    name: item.name,
    value,
    valueDisplay,
    hasValue,
    isSensitive: sensitive,
    isUnset,
    source: item.source,
    sourceLabel: configSourceLabel(item.source),
    sourceTone: configSourceTone(item.source),
    isReadOnly: item.is_read_only,
    isEditable: editable,
    isDynamicTopic: item.source === 'DYNAMIC_TOPIC',
    permissionLabel: configPermissionLabel(item),
    doc: configDocFor(item.name),
    canView: hasValue,
    canCopy: hasValue,
    canReset: editable && item.source === 'DYNAMIC_TOPIC',
  }
}

/** 生成配置表格的纯数据行；返回普通对象，不在每行创建响应式代理。 */
export function buildTopicConfigRows(
  configs: readonly TopicConfigItem[],
  filter: ConfigFilterId = 'all',
  query = '',
): TopicConfigRowView[] {
  const rows: TopicConfigRowView[] = []
  for (const item of configs) {
    if (!matchesConfigFilter(item, filter) || !matchesConfigQuery(item, query)) continue
    rows.push(buildConfigRow(item))
  }
  rows.sort(
    (a, b) =>
      (CONFIG_SOURCE_ORDER[a.source] ?? 9) - (CONFIG_SOURCE_ORDER[b.source] ?? 9) ||
      a.name.localeCompare(b.name),
  )
  return rows
}

export function countConfigsByFilter(
  configs: readonly TopicConfigItem[],
): Record<ConfigFilterId, number> {
  const counts: Record<ConfigFilterId, number> = {
    all: configs.length,
    dynamic_topic: 0,
    broker_default: 0,
    broker_dynamic: 0,
    read_only: 0,
    editable: 0,
    sensitive: 0,
  }
  for (const item of configs) {
    if (matchesConfigFilter(item, 'dynamic_topic')) counts.dynamic_topic += 1
    if (matchesConfigFilter(item, 'broker_default')) counts.broker_default += 1
    if (matchesConfigFilter(item, 'broker_dynamic')) counts.broker_dynamic += 1
    if (matchesConfigFilter(item, 'read_only')) counts.read_only += 1
    if (matchesConfigFilter(item, 'editable')) counts.editable += 1
    if (matchesConfigFilter(item, 'sensitive')) counts.sensitive += 1
  }
  return counts
}

export interface TopicConfigEditRow {
  name: string
  value: string
  original?: string
  isNew: boolean
  reset: boolean
  /** 非 Topic 动态覆盖项不展示「恢复默认」。 */
  canReset?: boolean
}

export interface ConfigRiskWarning {
  category: 'producer' | 'consumer' | 'retention' | 'data_safety' | 'performance'
  label: string
  level: 'warning' | 'danger'
  text: string
}

const RISK_LABELS: Record<ConfigRiskWarning['category'], string> = {
  producer: '生产者',
  consumer: '消费者',
  retention: '消息保留',
  data_safety: '数据安全',
  performance: '性能',
}

const CONFIG_RISKS: Record<
  string,
  { category: ConfigRiskWarning['category']; level: ConfigRiskWarning['level']; text: string }[]
> = {
  'retention.ms': [
    {
      category: 'retention',
      level: 'danger',
      text: '调小会加速历史消息清理，未消费消息可能被删除；调大可能增加磁盘占用。',
    },
  ],
  'retention.bytes': [
    {
      category: 'retention',
      level: 'danger',
      text: '调小会更快删除旧消息，调大可能占满 Broker 磁盘。',
    },
  ],
  'cleanup.policy': [
    {
      category: 'retention',
      level: 'danger',
      text: '变更清理策略会改变消息保留语义：compact 会按 Key 压缩旧消息，delete 会删除过期消息。',
    },
    {
      category: 'consumer',
      level: 'warning',
      text: '消费端可能看到历史消息被压缩或删除，需确认业务可接受。',
    },
  ],
  'compression.type': [
    {
      category: 'producer',
      level: 'warning',
      text: '生产者与消费者的压缩算法兼容性可能受影响。',
    },
    {
      category: 'performance',
      level: 'warning',
      text: 'Broker 端重新压缩会增加 CPU 与磁盘/网络负载。',
    },
  ],
  'min.insync.replicas': [
    {
      category: 'producer',
      level: 'danger',
      text: '调大后当 ISR 不足时，acks=all 生产者写入会失败（NotEnoughReplicas）。',
    },
    {
      category: 'data_safety',
      level: 'danger',
      text: '调小会降低写入持久性，Broker 故障时可能丢失已确认消息。',
    },
  ],
  'segment.bytes': [
    {
      category: 'retention',
      level: 'warning',
      text: '分段大小会改变日志清理与压缩粒度，过大可能延迟清理。',
    },
    {
      category: 'performance',
      level: 'warning',
      text: '分段过小会增加文件数量与索引开销。',
    },
  ],
  'max.message.bytes': [
    {
      category: 'producer',
      level: 'warning',
      text: '调小会导致较大的消息生产失败。',
    },
    {
      category: 'consumer',
      level: 'warning',
      text: '调大可能增加 Broker 与消费者的内存、网络压力，需同步检查客户端限制。',
    },
  ],
  'delete.retention.ms': [
    {
      category: 'retention',
      level: 'warning',
      text: '过短会提前清理压缩日志中的删除标记（tombstone），过长会占用磁盘。',
    },
    {
      category: 'consumer',
      level: 'warning',
      text: '消费者可能因删除标记被清理而读到本应删除的旧数据。',
    },
    {
      category: 'data_safety',
      level: 'warning',
      text: '变更删除标记保留时间会影响压缩日志的数据一致性。',
    },
  ],
  'unclean.leader.election.enable': [
    {
      category: 'data_safety',
      level: 'danger',
      text: '允许非同步副本成为 Leader，可能在故障时丢失已确认消息。',
    },
  ],
  'message.timestamp.type': [
    {
      category: 'producer',
      level: 'warning',
      text: '时间戳来源变化会影响生产者时间语义。',
    },
    {
      category: 'consumer',
      level: 'warning',
      text: '按时间查询与保留逻辑可能受影响。',
    },
  ],
  'min.cleanable.dirty.ratio': [
    {
      category: 'retention',
      level: 'warning',
      text: '影响日志压缩频率与旧数据清理速度。',
    },
    {
      category: 'performance',
      level: 'warning',
      text: '压缩更频繁会增加 Broker CPU/IO 压力。',
    },
  ],
  'max.compaction.lag.ms': [
    {
      category: 'retention',
      level: 'warning',
      text: '影响压缩日志中脏数据的最长滞留时间。',
    },
  ],
  'flush.messages': [
    {
      category: 'data_safety',
      level: 'warning',
      text: '调整刷盘频率会影响消息持久性与故障恢复。',
    },
    {
      category: 'performance',
      level: 'warning',
      text: '刷盘过频繁会显著增加磁盘 IO。',
    },
  ],
}

export function configRiskWarnings(
  name: string,
  options: { reset?: boolean } = {},
): ConfigRiskWarning[] {
  const entries = CONFIG_RISKS[name]
  if (!entries) return []
  const warnings: ConfigRiskWarning[] = entries.map((entry) => ({
    category: entry.category,
    label: RISK_LABELS[entry.category],
    level: entry.level,
    text: entry.text,
  }))
  if (options.reset) {
    warnings.push({
      category: 'retention',
      label: '恢复默认',
      level: 'warning',
      text: '恢复默认会移除 Topic 动态覆盖，最终生效值由 Broker 默认配置决定。',
    })
  }
  return warnings
}

export interface TopicConfigDiffRow {
  name: string
  originalDisplay: string
  newDisplay: string
  isReset: boolean
  isNew: boolean
  warnings: ConfigRiskWarning[]
}

function currentValueDisplay(item: TopicConfigItem | undefined): string {
  if (!item) return '—（未设置）'
  if (item.is_sensitive) return '已隐藏（敏感）'
  return formatConfigValue(item.value)
}

/** 根据编辑行生成 Diff 预览（仅包含实际变更项）。 */
export function buildConfigDiffRows(
  rows: readonly TopicConfigEditRow[],
  currentConfigs: readonly TopicConfigItem[],
): TopicConfigDiffRow[] {
  const currentByName = new Map<string, TopicConfigItem>()
  for (const item of currentConfigs) currentByName.set(item.name, item)
  const result: TopicConfigDiffRow[] = []
  for (const row of rows) {
    const name = row.isNew ? row.name.trim() : row.name
    if (!name) continue
    const current = currentByName.get(name)
    if (!row.isNew && row.reset) {
      result.push({
        name,
        originalDisplay: current ? currentValueDisplay(current) : formatConfigValue(row.original),
        newDisplay: '恢复默认（Broker 默认值）',
        isReset: true,
        isNew: false,
        warnings: configRiskWarnings(name, { reset: true }),
      })
      continue
    }
    if (row.isNew) {
      if (!row.value.trim()) continue
      result.push({
        name,
        originalDisplay: currentValueDisplay(current),
        newDisplay: row.value,
        isReset: false,
        isNew: true,
        warnings: configRiskWarnings(name),
      })
      continue
    }
    const trimmed = row.value.trim()
    const newValue = trimmed === '' ? null : row.value
    const original = row.original ?? ''
    if (newValue === original) continue
    const isReset = newValue === null
    result.push({
      name,
      originalDisplay: current ? currentValueDisplay(current) : formatConfigValue(original),
      newDisplay: isReset ? '恢复默认（Broker 默认值）' : row.value,
      isReset,
      isNew: false,
      warnings: configRiskWarnings(name, { reset: isReset }),
    })
  }
  return result
}

export function collectDiffRiskWarnings(rows: readonly TopicConfigDiffRow[]): ConfigRiskWarning[] {
  const seen = new Set<string>()
  const warnings: ConfigRiskWarning[] = []
  for (const row of rows) {
    for (const warning of row.warnings) {
      const key = `${warning.label}:${warning.text}`
      if (seen.has(key)) continue
      seen.add(key)
      warnings.push(warning)
    }
  }
  return warnings
}

export type ConfigUpdateStatus =
  | 'success'
  | 'partial_failed'
  | 'validation_failed'
  | 'permission_denied'
  | 'failed'

export type ConfigUpdateTone = 'ok' | 'warn' | 'error'

export interface ConfigUpdateItemView {
  name: string
  status: string
  statusLabel: string
  tone: ConfigUpdateTone | 'idle'
  message: string
  beforeDisplay: string
  afterDisplay: string
  sourceLabel: string
  verified: boolean
  isSensitive: boolean
}

export interface ConfigUpdateResultView {
  status: ConfigUpdateStatus
  title: string
  description: string
  tone: ConfigUpdateTone
  verified: boolean
  items: ConfigUpdateItemView[]
}

const UPDATE_STATUS_TITLES: Record<ConfigUpdateStatus, string> = {
  success: '修改成功',
  partial_failed: '部分修改失败',
  validation_failed: '配置验证失败',
  permission_denied: '无权限修改',
  failed: '修改未生效',
}

const UPDATE_STATUS_TONES: Record<ConfigUpdateStatus, ConfigUpdateTone> = {
  success: 'ok',
  partial_failed: 'warn',
  validation_failed: 'error',
  permission_denied: 'error',
  failed: 'error',
}

const CHANGE_STATUS_LABELS: Record<string, string> = {
  applied: '已生效',
  failed: '未生效',
  validation_failed: '验证失败',
  permission_denied: '无权限',
  pending: '未验证',
}

function changeStatusTone(status: string): ConfigUpdateTone | 'idle' {
  if (status === 'applied') return 'ok'
  if (status === 'failed' || status === 'pending') return 'warn'
  if (status === 'validation_failed' || status === 'permission_denied') return 'error'
  return 'idle'
}

function isUpdateStatus(value: unknown): value is ConfigUpdateStatus {
  return (
    value === 'success' ||
    value === 'partial_failed' ||
    value === 'validation_failed' ||
    value === 'permission_denied' ||
    value === 'failed'
  )
}

function resultItemView(
  result: TopicConfigChangeResult,
  current: TopicConfigItem | undefined,
): ConfigUpdateItemView {
  const sensitive = result.is_sensitive ?? current?.is_sensitive ?? false
  const before = sensitive
    ? '已隐藏（敏感）'
    : result.before !== undefined && result.before !== null
      ? formatConfigValue(result.before)
      : currentValueDisplay(current)
  const after = sensitive
    ? '已隐藏（敏感）'
    : result.after !== undefined
      ? formatConfigValue(result.after)
      : '—（未读取）'
  const status = result.status || (result.verified ? 'applied' : 'failed')
  return {
    name: result.name,
    status,
    statusLabel: CHANGE_STATUS_LABELS[status] ?? status,
    tone: changeStatusTone(status),
    message: result.message ?? '',
    beforeDisplay: before,
    afterDisplay: after,
    sourceLabel: result.after_source ? configSourceLabel(result.after_source) : '',
    verified: result.verified,
    isSensitive: sensitive,
  }
}

function resultDescription(
  status: ConfigUpdateStatus,
  items: readonly ConfigUpdateItemView[],
): string {
  const total = items.length
  const applied = items.filter((item) => item.status === 'applied').length
  const failed = Math.max(0, total - applied)
  switch (status) {
    case 'success':
      return `已重新读取 Broker 实际配置，全部 ${total || applied} 项变更已生效。`
    case 'partial_failed':
      return `已重新读取 Broker 实际配置：${applied} 项生效，${failed} 项未生效，请检查未生效项。`
    case 'validation_failed':
      return 'Broker 拒绝了配置变更，未通过配置校验；请检查配置项名称与取值。'
    case 'permission_denied':
      return '当前账号无权限修改该 Topic 配置，请检查 Kafka ACL / 授权配置。'
    default:
      return `已重新读取 Broker 实际配置，但 ${failed || total} 项变更未生效。`
  }
}

/** 把后端返回的更新结果（含读回校验）归一化为 UI 可展示结构。 */
export function classifyTopicConfigUpdateResult(
  result: TopicConfigUpdateResult,
  changes: readonly TopicConfigChange[],
  currentConfigs: readonly TopicConfigItem[] = [],
): ConfigUpdateResultView {
  const currentByName = new Map<string, TopicConfigItem>()
  for (const item of currentConfigs) currentByName.set(item.name, item)
  const appliedSet = new Set(result.applied ?? [])
  let rawResults: TopicConfigChangeResult[] = Array.isArray(result.results) ? result.results : []
  if (!rawResults.length) {
    rawResults = changes.map((change) => ({
      name: change.name,
      status: appliedSet.has(change.name) ? 'applied' : 'failed',
      message: appliedSet.has(change.name)
        ? undefined
        : '后端未返回逐项读回结果，无法确认该配置已生效。',
      verified: appliedSet.has(change.name),
      is_sensitive: currentByName.get(change.name)?.is_sensitive ?? false,
    }))
  }
  const items = rawResults.map((item) => resultItemView(item, currentByName.get(item.name)))
  const appliedCount = items.filter((item) => item.status === 'applied').length
  let status: ConfigUpdateStatus
  if (isUpdateStatus(result.status)) {
    status = result.status
  } else if (items.length > 0 && appliedCount === items.length) {
    status = result.verified === false ? 'failed' : 'success'
  } else if (appliedCount > 0) {
    status = 'partial_failed'
  } else {
    status = 'failed'
  }
  return {
    status,
    title: UPDATE_STATUS_TITLES[status],
    description: resultDescription(status, items),
    tone: UPDATE_STATUS_TONES[status],
    verified: status === 'success' && result.verified !== false && appliedCount === items.length,
    items,
  }
}

export function isPermissionErrorCode(code: string): boolean {
  const upper = code.toUpperCase()
  return upper.includes('PERMISSION') || upper.includes('AUTHORIZATION')
}

export function isValidationErrorCode(code: string): boolean {
  const upper = code.toUpperCase()
  return upper.includes('CONFIG_VALIDATION') || upper.includes('INVALID_CONFIG')
}

function errorCodeOf(err: unknown): string {
  if (err && typeof err === 'object' && 'code' in err) {
    return String((err as { code?: unknown }).code ?? '')
  }
  return ''
}

function errorMessageOf(err: unknown): string {
  if (err instanceof Error) return err.message
  return String(err)
}

/** 请求级异常（如权限/校验/网络）也归一化为四类结果，避免只提示原始错误。 */
export function classifyTopicConfigUpdateError(
  err: unknown,
  changes: readonly TopicConfigChange[],
  currentConfigs: readonly TopicConfigItem[] = [],
): ConfigUpdateResultView {
  const code = errorCodeOf(err)
  const message = errorMessageOf(err)
  const currentByName = new Map<string, TopicConfigItem>()
  for (const item of currentConfigs) currentByName.set(item.name, item)
  let status: ConfigUpdateStatus = 'failed'
  if (isPermissionErrorCode(code)) status = 'permission_denied'
  else if (isValidationErrorCode(code)) status = 'validation_failed'
  const itemStatus = status === 'failed' ? 'failed' : status
  const items: ConfigUpdateItemView[] = changes.map((change) => {
    const current = currentByName.get(change.name)
    const sensitive = current?.is_sensitive ?? false
    return {
      name: change.name,
      status: itemStatus,
      statusLabel: CHANGE_STATUS_LABELS[itemStatus] ?? itemStatus,
      tone: changeStatusTone(itemStatus),
      message,
      beforeDisplay: sensitive ? '已隐藏（敏感）' : currentValueDisplay(current),
      afterDisplay: sensitive ? '已隐藏（敏感）' : '—（未读取）',
      sourceLabel: '',
      verified: false,
      isSensitive: sensitive,
    }
  })
  const base = resultDescription(status, items)
  return {
    status,
    title: UPDATE_STATUS_TITLES[status],
    description: message ? `${base}（${message}）` : base,
    tone: UPDATE_STATUS_TONES[status],
    verified: false,
    items,
  }
}
