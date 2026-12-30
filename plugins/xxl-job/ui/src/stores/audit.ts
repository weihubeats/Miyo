import { ref } from 'vue'
import { environmentKeyForInstance, type EnvironmentKey } from '../services/environment'
import { sidecarRequest } from '../services/sidecar'
import type { MessageKey } from '../i18n'
import type { StorageGetData } from '../types'

export const AUDIT_STORAGE_KEY = 'xxl.audit.records.v1'
export const AUDIT_MAX_RECORDS = 500

export type AuditAction =
  | 'instance.create'
  | 'instance.update'
  | 'instance.delete'
  | 'task.create'
  | 'task.update'
  | 'task.delete'
  | 'task.start'
  | 'task.stop'
  | 'task.trigger'
  | 'executor.create'
  | 'executor.update'
  | 'executor.delete'
  | 'glue.save'
  | 'glue.rollback'
  | 'log.kill'
  | 'log.retry'

export type AuditResult = 'success' | 'failed'

export interface AuditInstanceSnapshot {
  instance_id?: string | null
  name?: string | null
  base_url?: string | null
  is_production?: boolean
}

export interface AuditRecord {
  id: string
  timestamp: number
  instanceId: string
  instanceName: string
  environment: EnvironmentKey
  action: AuditAction
  targetId: string
  targetName: string
  result: AuditResult
  errorMessage?: string
}

export interface AuditInput {
  instance: AuditInstanceSnapshot | null | undefined
  action: AuditAction
  targetId: string | number | null | undefined
  targetName: string
  result: AuditResult
  errorMessage?: string
}

export const AUDIT_ACTIONS: AuditAction[] = [
  'instance.create',
  'instance.update',
  'instance.delete',
  'task.create',
  'task.update',
  'task.delete',
  'task.start',
  'task.stop',
  'task.trigger',
  'executor.create',
  'executor.update',
  'executor.delete',
  'glue.save',
  'glue.rollback',
  'log.kill',
  'log.retry',
]

export const AUDIT_ACTION_LABEL_KEYS: Record<AuditAction, MessageKey> = {
  'instance.create': 'audit.action.instanceCreate',
  'instance.update': 'audit.action.instanceUpdate',
  'instance.delete': 'audit.action.instanceDelete',
  'task.create': 'audit.action.taskCreate',
  'task.update': 'audit.action.taskUpdate',
  'task.delete': 'audit.action.taskDelete',
  'task.start': 'audit.action.taskStart',
  'task.stop': 'audit.action.taskStop',
  'task.trigger': 'audit.action.taskTrigger',
  'executor.create': 'audit.action.executorCreate',
  'executor.update': 'audit.action.executorUpdate',
  'executor.delete': 'audit.action.executorDelete',
  'glue.save': 'audit.action.glueSave',
  'glue.rollback': 'audit.action.glueRollback',
  'log.kill': 'audit.action.logKill',
  'log.retry': 'audit.action.logRetry',
}

export const auditRecords = ref<AuditRecord[]>([])
export const auditLoading = ref(false)
export const auditStorageError = ref('')

let loaded = false
let loadPromise: Promise<void> | null = null
let writeChain: Promise<void> = Promise.resolve()
let idCounter = 0
let lastTimestamp = 0

function errorText(err: unknown): string {
  if (err && typeof err === 'object') {
    const e = err as { code?: string; message?: string }
    if (e.code || e.message) return `${e.code ? `[${e.code}] ` : ''}${e.message ?? '操作失败'}`
  }
  return err instanceof Error ? err.message : String(err)
}

export function sanitizeAuditText(value: string): string {
  let text = String(value ?? '')
  text = text
    .replace(/Bearer\s+[A-Za-z0-9\-._~+/]+=*/gi, 'Bearer [REDACTED]')
    .replace(/Basic\s+[A-Za-z0-9+/=]+/gi, 'Basic [REDACTED]')
    .replace(/((?:set-cookie|cookie)["']?\s*[:=]\s*)[^\n]+/gi, '$1[REDACTED]')
    .replace(
      /((?:password|passwd|pwd|authorization|access[_-]?token|token|executor[_-]?param|glue[_-]?source|log[_-]?content|content)["']?\s*[:=]\s*)(?:"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|[^\s,;&]+)/gi,
      '$1[REDACTED]',
    )
  return text.length > 1200 ? `${text.slice(0, 1200)}…` : text
}

function isRecordCandidate(value: unknown): value is Record<string, unknown> {
  return !!value && typeof value === 'object' && !Array.isArray(value)
}

function normalizeRecord(raw: unknown): AuditRecord | null {
  if (!isRecordCandidate(raw)) return null
  const id = typeof raw.id === 'string' ? raw.id : ''
  const timestamp = typeof raw.timestamp === 'number' && Number.isFinite(raw.timestamp) ? raw.timestamp : 0
  const action = typeof raw.action === 'string' && (AUDIT_ACTIONS as string[]).includes(raw.action)
    ? (raw.action as AuditAction)
    : null
  if (!id || timestamp <= 0 || !action) return null
  const result: AuditResult = raw.result === 'success' ? 'success' : 'failed'
  const environment = ['development', 'testing', 'staging', 'production'].includes(
    typeof raw.environment === 'string' ? raw.environment : '',
  )
    ? (raw.environment as EnvironmentKey)
    : 'development'
  const errorMessage =
    typeof raw.errorMessage === 'string' && raw.errorMessage.trim()
      ? sanitizeAuditText(raw.errorMessage)
      : undefined
  return {
    id,
    timestamp,
    instanceId: typeof raw.instanceId === 'string' ? raw.instanceId : '',
    instanceName: sanitizeAuditText(typeof raw.instanceName === 'string' ? raw.instanceName : ''),
    environment,
    action,
    targetId: typeof raw.targetId === 'string' ? raw.targetId : String(raw.targetId ?? ''),
    targetName: sanitizeAuditText(typeof raw.targetName === 'string' ? raw.targetName : ''),
    result,
    ...(errorMessage ? { errorMessage } : {}),
  }
}

function newAuditId(timestamp: number): string {
  if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
    return crypto.randomUUID()
  }
  idCounter += 1
  return `audit-${timestamp}-${idCounter}`
}

function queuePersist(records: AuditRecord[]): Promise<void> {
  const snapshot = records.map((record) => ({ ...record }))
  const task = writeChain
    .then(async () => {
      await sidecarRequest('storage.set', {
        key: AUDIT_STORAGE_KEY,
        value: { version: 1, records: snapshot },
      })
      auditStorageError.value = ''
    })
    .catch((err) => {
      auditStorageError.value = errorText(err)
    })
  writeChain = task
  return task
}

export async function loadAuditRecords(force = false): Promise<void> {
  if (!force && loaded) return
  if (loadPromise) return loadPromise
  loadPromise = (async () => {
    auditLoading.value = true
    try {
      const data = await sidecarRequest<StorageGetData>('storage.get', {
        key: AUDIT_STORAGE_KEY,
      })
      const raw = data.value
      const list = Array.isArray(raw)
        ? raw
        : isRecordCandidate(raw) && Array.isArray(raw.records)
          ? raw.records
          : []
      const normalized = list
        .map(normalizeRecord)
        .filter((record): record is AuditRecord => record !== null)
        .sort((a, b) => b.timestamp - a.timestamp)
        .slice(0, AUDIT_MAX_RECORDS)
      auditRecords.value = normalized
      auditStorageError.value = ''
    } catch (err) {
      auditStorageError.value = errorText(err)
    } finally {
      loaded = true
      auditLoading.value = false
      loadPromise = null
    }
  })()
  return loadPromise
}

async function ensureLoaded(): Promise<void> {
  if (!loaded) await loadAuditRecords()
}

export async function recordAudit(input: AuditInput): Promise<void> {
  await ensureLoaded()
  const timestamp = Math.max(Date.now(), lastTimestamp + 1)
  lastTimestamp = timestamp
  const instance = input.instance
  const errorMessage = input.errorMessage?.trim()
    ? sanitizeAuditText(input.errorMessage)
    : undefined
  const record: AuditRecord = {
    id: newAuditId(timestamp),
    timestamp,
    instanceId: instance?.instance_id ?? '',
    instanceName: sanitizeAuditText(instance?.name ?? ''),
    environment: instance ? environmentKeyForInstance(instance) : 'development',
    action: input.action,
    targetId: input.targetId === null || input.targetId === undefined ? '' : String(input.targetId),
    targetName: sanitizeAuditText(input.targetName || ''),
    result: input.result,
    ...(errorMessage ? { errorMessage } : {}),
  }
  auditRecords.value = [record, ...auditRecords.value].slice(0, AUDIT_MAX_RECORDS)
  await queuePersist(auditRecords.value)
}

export async function clearAuditRecords(): Promise<boolean> {
  await ensureLoaded()
  const previous = auditRecords.value
  let ok = false
  const task = writeChain
    .then(async () => {
      await sidecarRequest('storage.set', {
        key: AUDIT_STORAGE_KEY,
        value: { version: 1, records: [] },
      })
      auditRecords.value = []
      auditStorageError.value = ''
      ok = true
    })
    .catch((err) => {
      auditStorageError.value = errorText(err)
    })
  writeChain = task
  await task
  if (!ok) auditRecords.value = previous
  return ok
}

export function auditRecordText(record: AuditRecord): string {
  return JSON.stringify(record, null, 2)
}
