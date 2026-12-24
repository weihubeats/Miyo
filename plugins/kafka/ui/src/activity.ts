/**
 * 首页「最近活动」Store：记录本次及历史会话中真实发生的生产 / 消费操作结果。
 *
 * 只保存操作元数据（Topic / Partition / Offset / 状态 / 错误摘要），不保存消息
 * Key / Value / 凭据；按 clusterId 隔离，沿用宿主 storage 通道持久化，宿主不可用
 * （本地 Vite 调试）时回退到 localStorage。
 */
import { reactive } from 'vue'
import { callHost } from './rpc'

export interface ProduceActivity {
  id: string
  at: number
  success: boolean
  topic: string
  format: string
  partition?: number | null
  offset?: number | null
  message_bytes: number
  duration_ms: number
  error?: string
  error_code?: string
}

export interface ConsumeActivity {
  taskId: string
  at: number
  updatedAt: number
  state: string
  topic: string
  offsetMode: string
  groupId: string
  consumed: number
  elapsedMs: number
  error: string
}

interface ActivityState {
  produce: Record<string, ProduceActivity[]>
  consume: Record<string, ConsumeActivity[]>
}

const STORAGE_KEY = 'kafka.activity.v1'
export const PRODUCE_ACTIVITY_LIMIT = 30
export const CONSUME_ACTIVITY_LIMIT = 20

export const activityState = reactive<ActivityState>({
  produce: {},
  consume: {},
})

let loaded = false
let saveTimer: number | undefined
let savePending = false

function sanitizeString(value: unknown): string {
  return typeof value === 'string' ? value : ''
}

function normalizeProduceList(raw: unknown): ProduceActivity[] {
  if (!Array.isArray(raw)) return []
  const result: ProduceActivity[] = []
  for (const item of raw) {
    if (!item || typeof item !== 'object') continue
    const value = item as Partial<ProduceActivity>
    const topic = sanitizeString(value.topic)
    const at = typeof value.at === 'number' && Number.isFinite(value.at) ? value.at : 0
    if (!topic || !at) continue
    result.push({
      id: sanitizeString(value.id) || `${at}`,
      at,
      success: value.success === true,
      topic,
      format: sanitizeString(value.format) || 'text',
      partition: typeof value.partition === 'number' ? value.partition : null,
      offset: typeof value.offset === 'number' ? value.offset : null,
      message_bytes:
        typeof value.message_bytes === 'number' && Number.isFinite(value.message_bytes)
          ? value.message_bytes
          : 0,
      duration_ms:
        typeof value.duration_ms === 'number' && Number.isFinite(value.duration_ms)
          ? value.duration_ms
          : 0,
      error: sanitizeString(value.error) || undefined,
      error_code: sanitizeString(value.error_code) || undefined,
    })
    if (result.length >= PRODUCE_ACTIVITY_LIMIT) break
  }
  return result
}

function normalizeConsumeList(raw: unknown): ConsumeActivity[] {
  if (!Array.isArray(raw)) return []
  const result: ConsumeActivity[] = []
  for (const item of raw) {
    if (!item || typeof item !== 'object') continue
    const value = item as Partial<ConsumeActivity>
    const taskId = sanitizeString(value.taskId)
    const topic = sanitizeString(value.topic)
    if (!taskId || !topic) continue
    const at = typeof value.at === 'number' && Number.isFinite(value.at) ? value.at : 0
    result.push({
      taskId,
      at: at || Date.now(),
      updatedAt:
        typeof value.updatedAt === 'number' && Number.isFinite(value.updatedAt)
          ? value.updatedAt
          : at,
      state: sanitizeString(value.state) || 'idle',
      topic,
      offsetMode: sanitizeString(value.offsetMode),
      groupId: sanitizeString(value.groupId),
      consumed:
        typeof value.consumed === 'number' && Number.isFinite(value.consumed)
          ? value.consumed
          : 0,
      elapsedMs:
        typeof value.elapsedMs === 'number' && Number.isFinite(value.elapsedMs)
          ? value.elapsedMs
          : 0,
      error: sanitizeString(value.error),
    })
    if (result.length >= CONSUME_ACTIVITY_LIMIT) break
  }
  return result
}

function normalize(raw: unknown): ActivityState {
  const value = (raw && typeof raw === 'object' ? raw : {}) as Partial<ActivityState>
  const produce: Record<string, ProduceActivity[]> = {}
  const consume: Record<string, ConsumeActivity[]> = {}
  if (value.produce && typeof value.produce === 'object') {
    for (const [clusterId, list] of Object.entries(value.produce)) {
      const normalized = normalizeProduceList(list)
      if (clusterId && normalized.length) produce[clusterId] = normalized
    }
  }
  if (value.consume && typeof value.consume === 'object') {
    for (const [clusterId, list] of Object.entries(value.consume)) {
      const normalized = normalizeConsumeList(list)
      if (clusterId && normalized.length) consume[clusterId] = normalized
    }
  }
  return { produce, consume }
}

function readLocalStorage(): unknown {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY)
    return raw ? JSON.parse(raw) : null
  } catch {
    return null
  }
}

function writeLocalStorage(value: ActivityState): void {
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(value))
  } catch {
    // opaque origin 或隐私模式下 localStorage 不可用，宿主 storage 仍可用。
  }
}

export async function loadActivity(): Promise<void> {
  if (loaded) return
  loaded = true
  let raw: unknown = null
  try {
    raw = await callHost<unknown | null>('storage.get', { key: STORAGE_KEY })
  } catch {
    raw = null
  }
  if (raw === null || raw === undefined) raw = readLocalStorage()
  const normalized = normalize(raw)
  // 加载期间若已记录新活动（用户先在生产页操作），合并时保留新记录。
  const produce = { ...normalized.produce }
  for (const [clusterId, list] of Object.entries(activityState.produce)) {
    const merged = [...list, ...(produce[clusterId] ?? [])]
    const seen = new Set<string>()
    produce[clusterId] = merged
      .filter((item) => {
        if (seen.has(item.id)) return false
        seen.add(item.id)
        return true
      })
      .sort((a, b) => b.at - a.at)
      .slice(0, PRODUCE_ACTIVITY_LIMIT)
  }
  const consume = { ...normalized.consume }
  for (const [clusterId, list] of Object.entries(activityState.consume)) {
    const existing = new Map((consume[clusterId] ?? []).map((item) => [item.taskId, item]))
    for (const item of list) existing.set(item.taskId, item)
    consume[clusterId] = Array.from(existing.values())
      .sort((a, b) => b.updatedAt - a.updatedAt)
      .slice(0, CONSUME_ACTIVITY_LIMIT)
  }
  activityState.produce = produce
  activityState.consume = consume
}

function scheduleSave(): void {
  savePending = true
  if (saveTimer) window.clearTimeout(saveTimer)
  saveTimer = window.setTimeout(() => {
    saveTimer = undefined
    if (!savePending) return
    savePending = false
    const payload: ActivityState = {
      produce: activityState.produce,
      consume: activityState.consume,
    }
    writeLocalStorage(payload)
    void callHost('storage.set', { key: STORAGE_KEY, value: payload }).catch(() => {
      // 本地存储已落盘；宿主不可用时静默降级，不打断生产 / 消费操作。
    })
  }, 250)
}

export function recordProduceActivity(clusterId: string, record: ProduceActivity): void {
  if (!clusterId || !record.topic) return
  const list = activityState.produce[clusterId] ?? []
  activityState.produce = {
    ...activityState.produce,
    [clusterId]: [record, ...list.filter((item) => item.id !== record.id)].slice(
      0,
      PRODUCE_ACTIVITY_LIMIT,
    ),
  }
  scheduleSave()
}

/** 按 taskId 更新消费任务记录；仅在首次出现或状态变化时落盘，避免进度事件高频写存储。 */
export function upsertConsumeActivity(clusterId: string, task: Omit<ConsumeActivity, 'at' | 'updatedAt'>): void {
  if (!clusterId || !task.taskId) return
  const list = activityState.consume[clusterId] ?? []
  const existing = list.find((item) => item.taskId === task.taskId)
  const now = Date.now()
  const next: ConsumeActivity = {
    ...task,
    at: existing?.at ?? now,
    updatedAt: now,
  }
  const stateChanged = !existing || existing.state !== next.state
  activityState.consume = {
    ...activityState.consume,
    [clusterId]: [next, ...list.filter((item) => item.taskId !== task.taskId)].slice(
      0,
      CONSUME_ACTIVITY_LIMIT,
    ),
  }
  if (stateChanged) scheduleSave()
}

export function produceActivityFor(clusterId: string): ProduceActivity[] {
  if (!clusterId) return []
  return activityState.produce[clusterId] ?? []
}

export function consumeActivityFor(clusterId: string): ConsumeActivity[] {
  if (!clusterId) return []
  return activityState.consume[clusterId] ?? []
}
