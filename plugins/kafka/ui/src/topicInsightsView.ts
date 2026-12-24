/**
 * Topic 消费者 / 消息查询交互的纯函数层：排序、过滤、进度与消息格式化。
 * 不依赖 Vue / Sidecar，便于单元测试并避免在模板中重复计算。
 */
import type {
  MessageConsumerGroup,
  TopicConsumerGroup,
  TopicConsumerOffset,
  TopicMessageSearchResult,
  TopicMessageView,
} from './topicInsights.ts'
import { progressPercent } from './groupAggregates.ts'

export type TopicGroupSort = 'lag-desc' | 'lag-asc' | 'members-desc' | 'group-id'

export type TopicGroupFilter =
  | 'all'
  | 'has-lag'
  | 'no-lag'
  | 'active'
  | 'inactive'

export interface TopicGroupQueryOptions {
  query?: string
  sort?: TopicGroupSort
  filter?: TopicGroupFilter
  /** 从消息 / Partition 跳转时，仅显示引用了该 Partition 的 Group。 */
  focusPartition?: number | null
  onlyFocusPartition?: boolean
}

export function groupReferencesPartition(group: TopicConsumerGroup, partition: number): boolean {
  return (
    group.offsets.some((offset) => offset.partition === partition) ||
    group.members.some((member) => member.assigned_partitions.includes(partition))
  )
}

export function filterSortTopicGroups(
  groups: readonly TopicConsumerGroup[],
  options: TopicGroupQueryOptions = {},
): TopicConsumerGroup[] {
  const query = (options.query ?? '').trim().toLowerCase()
  const sort = options.sort ?? 'lag-desc'
  const filter = options.filter ?? 'all'
  const focusPartition = options.focusPartition
  const result = groups.filter((group) => {
    if (
      options.onlyFocusPartition &&
      focusPartition !== null &&
      focusPartition !== undefined &&
      !groupReferencesPartition(group, focusPartition)
    ) {
      return false
    }
    if (filter === 'has-lag' && group.total_lag <= 0) return false
    if (filter === 'no-lag' && group.total_lag > 0) return false
    if (filter === 'active' && group.topic_member_count <= 0) return false
    if (filter === 'inactive' && group.topic_member_count > 0) return false
    if (!query) return true
    return (
      group.group_id.toLowerCase().includes(query) ||
      group.state.toLowerCase().includes(query) ||
      group.members.some(
        (member) =>
          member.client_id.toLowerCase().includes(query) ||
          member.member_id.toLowerCase().includes(query),
      )
    )
  })
  result.sort((a, b) => {
    switch (sort) {
      case 'lag-asc':
        return a.total_lag - b.total_lag || a.group_id.localeCompare(b.group_id)
      case 'members-desc':
        return b.topic_member_count - a.topic_member_count || b.total_lag - a.total_lag || a.group_id.localeCompare(b.group_id)
      case 'group-id':
        return a.group_id.localeCompare(b.group_id)
      case 'lag-desc':
      default:
        return b.total_lag - a.total_lag || a.group_id.localeCompare(b.group_id)
    }
  })
  return result
}

export function offsetProgressPercent(offset: TopicConsumerOffset): number | null {
  return progressPercent(offset.committed_offset, offset.log_end_offset)
}

export function topicGroupProgressPercent(group: TopicConsumerGroup): number | null {
  let committed = 0
  let logEnd = 0
  let known = false
  for (const offset of group.offsets) {
    if (offset.committed_offset === null || offset.committed_offset === undefined) continue
    if (offset.log_end_offset === null || offset.log_end_offset === undefined) continue
    committed += offset.committed_offset
    logEnd += offset.log_end_offset
    known = true
  }
  if (!known) return null
  return progressPercent(committed, logEnd)
}

export function offsetMembers(group: TopicConsumerGroup, partition: number) {
  return group.members.filter((member) => member.assigned_partitions.includes(partition))
}

export interface PagedSlice<T> {
  items: T[]
  page: number
  pageCount: number
  total: number
}

export function paginate<T>(
  items: readonly T[],
  page: number,
  pageSize: number,
): PagedSlice<T> {
  const size = Math.max(1, Math.floor(pageSize))
  const pageCount = Math.max(1, Math.ceil(items.length / size))
  const clamped = Math.min(pageCount, Math.max(1, Math.floor(page) || 1))
  const start = (clamped - 1) * size
  return {
    items: items.slice(start, start + size),
    page: clamped,
    pageCount,
    total: items.length,
  }
}

export function isJsonText(value?: string | null): boolean {
  if (value === null || value === undefined || value.trim() === '') return false
  try {
    JSON.parse(value)
    return true
  } catch {
    return false
  }
}

/** 格式化 Key / Value：仅当勾选格式化且内容为合法 JSON 时缩进，不伪造内容。 */
export function formatMessageField(value?: string | null, pretty = true): string {
  if (value === null || value === undefined || value === '') return '（空）'
  if (!pretty) return value
  try {
    return JSON.stringify(JSON.parse(value), null, 2)
  } catch {
    return value
  }
}

export function buildMessageCopyPayload(message: TopicMessageView): string {
  return JSON.stringify(
    {
      topic: message.topic,
      partition: message.partition,
      offset: message.offset,
      timestamp_ms: message.timestamp_ms ?? null,
      key: message.key ?? null,
      value: message.value ?? null,
      headers: message.headers ?? [],
    },
    null,
    2,
  )
}

export interface MessageResultStats {
  scanned: number
  matched: number
  returned: number
  partitionCount: number
  truncated: boolean
  queriedAtMs: number
}

export function messageResultStats(result: TopicMessageSearchResult): MessageResultStats {
  return {
    scanned: result.scanned,
    matched: result.matched,
    returned: result.messages.length,
    partitionCount: result.partitions.length,
    truncated: result.truncated,
    queriedAtMs: result.queried_at_ms,
  }
}

function offsetText(value?: number | null): string {
  if (value === null || value === undefined || !Number.isFinite(value)) return '—'
  return value.toLocaleString()
}

export function messageConsumerStatusLabel(status: string): string {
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

export function messageConsumerStatusTone(status: string): string {
  switch (status) {
    case 'consumed':
      return 'ok'
    case 'pending':
    case 'behind':
      return 'warn'
    default:
      return 'idle'
  }
}

export function messageConsumerStatusExplanation(
  group: Pick<MessageConsumerGroup, 'status' | 'committed_offset'>,
  messageOffset?: number | null,
): string {
  switch (group.status) {
    case 'consumed':
      return `Committed ${offsetText(group.committed_offset)} > Message Offset ${offsetText(messageOffset)}；只证明已提交位点越过该消息，不证明业务处理成功。`
    case 'pending':
      return 'Committed Offset 等于该消息 Offset：该消息是下一个待消费位点，尚未提交消费。'
    case 'behind':
      return `Committed ${offsetText(group.committed_offset)} ≤ Message Offset ${offsetText(messageOffset)}：该 Group 尚未消费到这条消息。`
    default:
      return '该 Group 在此 Partition 上没有 committed Offset 记录，或无法读取；不能推断是否消费。'
  }
}
