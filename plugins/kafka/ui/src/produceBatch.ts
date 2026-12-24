/**
 * 批量发送控制辅助：速率限制、可中断等待、失败重试选择与结果统计。
 * 纯函数模块，不依赖 Vue / Sidecar；实际发送仍逐条调用现有 produceMessage()
 * 走真实 FutureProducer + delivery report，不改 Producer 生命周期。
 */

export const MAX_BATCH_SEND_COUNT = 500
export const MAX_RATE_PER_SEC = 100
export const MAX_BATCH_INTERVAL_MS = 5000
export const TIMEOUT_ERROR_CODE = 'REQUEST_TIMEOUT'

export type BatchDeliveryState = 'success' | 'failed' | 'timeout_uncertain'

export interface BatchDeliveryRecord {
  itemId: string
  seq: number
  at: number
  state: BatchDeliveryState
  topic: string
  partition: number | null
  offset: number | null
  timestamp_ms: number | null
  key: string
  message_bytes: number
  duration_ms: number
  error?: string
  error_code?: string
}

export interface BatchSendStats {
  total: number
  success: number
  failed: number
  uncertain: number
  pending: number
}

/**
 * 计算相邻两条之间的等待时间：
 * - 发送间隔与速率限制同时生效，取更严格（更大）的等待值；
 * - ratePerSec <= 0 表示不限速；
 * - 上限 MAX_BATCH_INTERVAL_MS，防止误填超大值卡死界面。
 */
export function effectiveDelayMs(intervalMs: number, ratePerSec: number): number {
  const interval = Number.isFinite(intervalMs)
    ? Math.max(0, Math.min(MAX_BATCH_INTERVAL_MS, Math.round(intervalMs)))
    : 0
  const rate = Number.isFinite(ratePerSec)
    ? Math.max(0, Math.min(MAX_RATE_PER_SEC, Math.round(ratePerSec)))
    : 0
  const rateDelay = rate > 0 ? Math.ceil(1000 / rate) : 0
  return Math.max(interval, rateDelay)
}

/** 根据错误码判定是否为「超时不确定」：此时消息可能已到达 Broker，也可能未到达。 */
export function deliveryStateForResult(
  success: boolean,
  errorCode?: string,
): BatchDeliveryState {
  if (success) return 'success'
  return errorCode === TIMEOUT_ERROR_CODE ? 'timeout_uncertain' : 'failed'
}

/** 找出可重新发送的结果项：明确失败 + 超时不确定（需用户确认重复风险）。 */
export function selectRetryableItemIds(records: BatchDeliveryRecord[]): string[] {
  const seen = new Set<string>()
  const ids: string[] = []
  for (const record of records) {
    if (record.state === 'success' || seen.has(record.itemId)) continue
    seen.add(record.itemId)
    ids.push(record.itemId)
  }
  return ids
}

/** 以最新一次发送结果为准合并批量结果，避免重试后同一预览项出现多条状态。 */
export function mergeBatchRecords(
  previous: BatchDeliveryRecord[],
  incoming: BatchDeliveryRecord[],
): BatchDeliveryRecord[] {
  const latest = new Map<string, BatchDeliveryRecord>()
  for (const record of previous) latest.set(record.itemId, record)
  for (const record of incoming) latest.set(record.itemId, record)
  return [...latest.values()].sort((a, b) => a.seq - b.seq || a.at - b.at)
}

export function summarizeBatchDelivery(
  itemIds: string[],
  records: BatchDeliveryRecord[],
): BatchSendStats {
  const byItem = new Map<string, BatchDeliveryRecord>()
  for (const record of records) byItem.set(record.itemId, record)
  const stats: BatchSendStats = {
    total: itemIds.length,
    success: 0,
    failed: 0,
    uncertain: 0,
    pending: 0,
  }
  for (const itemId of itemIds) {
    const record = byItem.get(itemId)
    if (!record) {
      stats.pending += 1
    } else if (record.state === 'success') {
      stats.success += 1
    } else if (record.state === 'timeout_uncertain') {
      stats.uncertain += 1
    } else {
      stats.failed += 1
    }
  }
  return stats
}
