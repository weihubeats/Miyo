/**
 * 消息回放草稿与回放记录 Store。
 * 持久化走宿主 storage（kafka.message.replay.v1），宿主不可用时回退 localStorage。
 */
import { reactive, ref } from 'vue'
import { callHost } from './rpc'
import {
  REPLAY_RECORD_LIMIT,
  REPLAY_STORAGE_KEY,
  appendReplayRecord,
  buildReplayDraft,
  createReplayRecord,
  emptyReplaySource,
  normalizeReplayRecords,
  type ReplayDraft,
  type ReplayOutcome,
  type ReplayRecord,
  type ReplaySource,
} from './messageReplayCore.ts'

export * from './messageReplayCore.ts'

export const replayDraft = reactive<ReplayDraft>({
  seq: 0,
  source: emptyReplaySource(),
  targetTopic: '',
  useOriginalPartition: false,
  format: 'json',
  key: '',
  value: '',
  headers: [],
})

export const replayRecords = ref<ReplayRecord[]>([])

let replaySeq = 0
let loadPromise: Promise<void> | null = null
let saveTimer: number | undefined

export function activateReplayDraft(
  source: ReplaySource,
  options: { targetTopic?: string; useOriginalPartition?: boolean } = {},
): ReplayDraft {
  replaySeq += 1
  const next = buildReplayDraft(source, replaySeq)
  if (options.targetTopic !== undefined) next.targetTopic = options.targetTopic
  if (options.useOriginalPartition !== undefined) {
    next.useOriginalPartition = options.useOriginalPartition
  }
  replayDraft.seq = next.seq
  replayDraft.source = next.source
  replayDraft.targetTopic = next.targetTopic
  replayDraft.useOriginalPartition = next.useOriginalPartition
  replayDraft.format = next.format
  replayDraft.key = next.key
  replayDraft.value = next.value
  replayDraft.headers = next.headers
  return next
}

export function clearReplayDraft(): void {
  replayDraft.seq = 0
  replayDraft.source = emptyReplaySource()
  replayDraft.targetTopic = ''
  replayDraft.useOriginalPartition = false
  replayDraft.format = 'json'
  replayDraft.key = ''
  replayDraft.value = ''
  replayDraft.headers = []
}

function readLocalStorage(): unknown {
  try {
    const raw = window.localStorage.getItem(REPLAY_STORAGE_KEY)
    return raw ? JSON.parse(raw) : null
  } catch {
    return null
  }
}

function scheduleSave(): void {
  if (saveTimer) window.clearTimeout(saveTimer)
  saveTimer = window.setTimeout(() => {
    saveTimer = undefined
    const payload = replayRecords.value
    try {
      window.localStorage.setItem(REPLAY_STORAGE_KEY, JSON.stringify(payload))
    } catch {
      // localStorage 不可用时仍尝试宿主 storage
    }
    void callHost('storage.set', { key: REPLAY_STORAGE_KEY, value: payload }).catch(() => {
      // 宿主不可用时静默降级
    })
  }, 250)
}

export async function loadReplayRecords(): Promise<void> {
  if (loadPromise) return loadPromise
  loadPromise = (async () => {
    let raw: unknown = null
    try {
      raw = await callHost<unknown>('storage.get', { key: REPLAY_STORAGE_KEY })
    } catch {
      raw = null
    }
    if (raw === null || raw === undefined) raw = readLocalStorage()
    const normalized = normalizeReplayRecords(raw)
    // 合并加载期间新产生的记录
    const seen = new Set<string>()
    replayRecords.value = [...replayRecords.value, ...normalized]
      .filter((item) => {
        if (seen.has(item.id)) return false
        seen.add(item.id)
        return true
      })
      .sort((a, b) => b.at - a.at)
      .slice(0, REPLAY_RECORD_LIMIT)
  })()
  return loadPromise
}

export function recordReplayOutcome(
  draft: ReplayDraft,
  outcome: ReplayOutcome,
  connectionName = '',
): ReplayRecord {
  const record = createReplayRecord(draft, outcome, connectionName)
  replayRecords.value = appendReplayRecord(replayRecords.value, record)
  scheduleSave()
  return record
}

export function replayRecordsForConnection(connectionId: string): ReplayRecord[] {
  if (!connectionId) return []
  return replayRecords.value.filter((record) => record.source_connection_id === connectionId)
}
