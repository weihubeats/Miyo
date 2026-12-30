import { beforeEach, describe, expect, it, vi } from 'vitest'

const mocks = vi.hoisted(() => ({ sidecarRequest: vi.fn() }))

vi.mock('../services/sidecar', () => ({
  sidecarRequest: mocks.sidecarRequest,
}))

const instance = {
  instance_id: 'inst-1',
  name: 'Prod Admin',
  base_url: 'https://prod.example.com/xxl-job-admin',
  is_production: true,
}

async function loadStore() {
  return import('./audit')
}

beforeEach(() => {
  vi.resetModules()
  mocks.sidecarRequest.mockReset()
})

describe('audit store', () => {
  it('records a successful operation into plugin private storage', async () => {
    mocks.sidecarRequest.mockImplementation(async (method: string) => {
      if (method === 'storage.get') return { value: null }
      return { ok: true }
    })
    const store = await loadStore()
    await store.recordAudit({
      instance,
      action: 'task.start',
      targetId: 12,
      targetName: 'Daily sync',
      result: 'success',
    })

    expect(store.auditRecords.value).toHaveLength(1)
    const record = store.auditRecords.value[0]
    expect(record).toMatchObject({
      instanceId: 'inst-1',
      instanceName: 'Prod Admin',
      environment: 'production',
      action: 'task.start',
      targetId: '12',
      targetName: 'Daily sync',
      result: 'success',
    })
    expect(record.id).toBeTruthy()
    expect(record.timestamp).toBeGreaterThan(0)
    expect(record.errorMessage).toBeUndefined()

    const setCall = mocks.sidecarRequest.mock.calls.find(([method]) => method === 'storage.set')
    expect(setCall?.[1]).toMatchObject({
      key: store.AUDIT_STORAGE_KEY,
      value: { version: 1, records: [expect.objectContaining({ action: 'task.start' })] },
    })
  })

  it('records a failed operation with sanitized error message', async () => {
    mocks.sidecarRequest.mockImplementation(async (method: string) => {
      if (method === 'storage.get') return { value: null }
      return { ok: true }
    })
    const store = await loadStore()
    await store.recordAudit({
      instance,
      action: 'log.retry',
      targetId: 33,
      targetName: 'Daily sync',
      result: 'failed',
      errorMessage:
        'request failed Authorization: Bearer abc.def.ghi password=hunter2 cookie: SESSION=xyz123 executor_param=--secret=9',
    })

    expect(store.auditRecords.value).toHaveLength(1)
    const record = store.auditRecords.value[0]
    expect(record.result).toBe('failed')
    expect(record.errorMessage).toContain('request failed')
    expect(record.errorMessage).not.toContain('abc.def.ghi')
    expect(record.errorMessage).not.toContain('hunter2')
    expect(record.errorMessage).not.toContain('xyz123')
    expect(record.errorMessage).not.toContain('--secret=9')
    expect(record.errorMessage).toContain('[REDACTED]')
  })

  it('sanitizes sensitive executor params, GLUE source and log content', async () => {
    const store = await loadStore()
    const raw =
      '{"executor_param":"--token=abc123","glue_source":"System.out.println(\\"secret\\")","log_content":"sensitive log body","password":"p@ss"}'
    const sanitized = store.sanitizeAuditText(raw)
    expect(sanitized).not.toContain('abc123')
    expect(sanitized).not.toContain('System.out.println')
    expect(sanitized).not.toContain('sensitive log body')
    expect(sanitized).not.toContain('p@ss')
    expect(sanitized).toContain('[REDACTED]')
  })

  it('keeps the record in memory and surfaces a storage error when persistence fails', async () => {
    mocks.sidecarRequest.mockImplementation(async (method: string) => {
      if (method === 'storage.get') return { value: null }
      if (method === 'storage.set') throw Object.assign(new Error('disk full'), { code: 'STORAGE_WRITE' })
      return { ok: true }
    })
    const store = await loadStore()
    await expect(
      store.recordAudit({
        instance,
        action: 'instance.create',
        targetId: 'new-inst',
        targetName: 'Staging',
        result: 'success',
      }),
    ).resolves.toBeUndefined()

    expect(store.auditRecords.value).toHaveLength(1)
    expect(store.auditStorageError.value).toContain('STORAGE_WRITE')
    expect(store.auditStorageError.value).toContain('disk full')
  })

  it('surfaces a storage error when reading records fails', async () => {
    mocks.sidecarRequest.mockRejectedValue(new Error('storage unavailable'))
    const store = await loadStore()
    await store.loadAuditRecords()
    expect(store.auditRecords.value).toEqual([])
    expect(store.auditStorageError.value).toContain('storage unavailable')
  })

  it('keeps existing records when clearing fails', async () => {
    let persisted: unknown = null
    mocks.sidecarRequest.mockImplementation(async (method: string, params: unknown) => {
      if (method === 'storage.get') return { value: persisted }
      if (method === 'storage.set') {
        throw Object.assign(new Error('write blocked'), { code: 'STORAGE_WRITE' })
      }
      void params
      return { ok: true }
    })
    const store = await loadStore()
    await store.loadAuditRecords()
    store.auditRecords.value = [
      {
        id: 'r1',
        timestamp: Date.now(),
        instanceId: 'inst-1',
        instanceName: 'Prod Admin',
        environment: 'production',
        action: 'task.stop',
        targetId: '1',
        targetName: 'Daily sync',
        result: 'success',
      },
    ]

    const ok = await store.clearAuditRecords()
    expect(ok).toBe(false)
    expect(store.auditRecords.value).toHaveLength(1)
    expect(store.auditStorageError.value).toContain('write blocked')
    void persisted
  })
})
