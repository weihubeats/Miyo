/**
 * testSuites store：
 * - 启动批次把运行配置（含环境 / 模式 / 失败策略）转成后端 snake_case 入参；
 * - 进度事件按 batch_id 隔离，跨批次事件丢弃；
 * - 失败重试新建批次（parent_batch_id 指向原批次，不覆盖历史）；
 * - 套件保存 / 重排 / 启停同步本地缓存。
 */
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'

const listTestSuites = vi.fn()
const saveTestSuite = vi.fn()
const deleteTestSuite = vi.fn()
const duplicateTestSuite = vi.fn()
const reorderTestSuiteItems = vi.fn()
const setTestSuiteItemEnabled = vi.fn()
const runTestBatch = vi.fn()
const resumeTestBatch = vi.fn()
const pauseTestBatch = vi.fn()
const cancelTestBatch = vi.fn()
const listTestBatches = vi.fn()
const getTestBatch = vi.fn()
const deleteTestBatch = vi.fn()

vi.mock('@/composables/useMiyoApi.ts', () => ({
  useMiyoApi: () => ({
    listTestSuites,
    saveTestSuite,
    deleteTestSuite,
    duplicateTestSuite,
    reorderTestSuiteItems,
    setTestSuiteItemEnabled,
    runTestBatch,
    resumeTestBatch,
    pauseTestBatch,
    cancelTestBatch,
    listTestBatches,
    getTestBatch,
    deleteTestBatch,
  }),
}))

import { useIntegrationStore } from '@/domains/integration/stores/integration'
import { useWorkspaceStore } from '@/stores/workspace'
import {
  DEFAULT_BATCH_OPTIONS,
  useTestSuitesStore,
} from '@/domains/integration/stores/testSuites'
import type {
  TestBatchDetail,
  TestBatchProgressEvent,
  TestRunBatchItem,
  TestSuiteItem,
  TestSuiteWithItems,
} from '@/types/miyoApi.d'

function batchItem(
  id: string,
  status: TestRunBatchItem['status'],
  sortOrder: number,
  scenarioId = `s-${id}`,
): TestRunBatchItem {
  return {
    id,
    batch_id: 'b1',
    scenario_id: scenarioId,
    scenario_name: `场景 ${id}`,
    status,
    sort_order: sortOrder,
    attempt: 1,
    duration_ms: 12,
    error_message: status === 'failed' ? '断言失败' : null,
    execution_record_id: null,
    started_at: null,
    finished_at: null,
  }
}

function detail(
  id: string,
  items: TestRunBatchItem[],
  overrides: Partial<TestBatchDetail> = {},
): TestBatchDetail {
  const passed = items.filter((i) => i.status === 'passed').length
  const failed = items.filter((i) => i.status === 'failed').length
  return {
    id,
    project_id: 'p1',
    suite_id: null,
    parent_batch_id: null,
    environment_id: null,
    status: 'completed',
    mode: 'serial',
    concurrency: 1,
    failure_policy: 'continue',
    retry_count: 0,
    skip_disabled: true,
    total_count: items.length,
    passed_count: passed,
    failed_count: failed,
    skipped_count: 0,
    cancelled_count: 0,
    running_count: 0,
    pending_count: 0,
    started_at: null,
    finished_at: null,
    duration_ms: 100,
    created_at: new Date().toISOString(),
    items,
    ...overrides,
  }
}

function suite(id: string, items: TestSuiteItem[] = []): TestSuiteWithItems {
  return {
    id,
    project_id: 'p1',
    name: `套件 ${id}`,
    description: '',
    folder_id: null,
    created_at: new Date().toISOString(),
    updated_at: new Date().toISOString(),
    items,
  }
}

function suiteItem(id: string, scenarioId: string, order: number, enabled = true): TestSuiteItem {
  return { id, suite_id: 'su1', scenario_id: scenarioId, sort_order: order, enabled }
}

function deferred<T>() {
  let resolve!: (value: T | PromiseLike<T>) => void
  const promise = new Promise<T>((res) => {
    resolve = res
  })
  return { promise, resolve }
}

function progressEvent(
  batchId: string,
  overrides: Partial<TestBatchProgressEvent> = {},
): TestBatchProgressEvent {
  return {
    project_id: 'p1',
    batch_id: batchId,
    status: 'running',
    total: 1,
    done: 0,
    passed: 0,
    failed: 0,
    skipped: 0,
    cancelled: 0,
    running: 1,
    current: null,
    item: null,
    ...overrides,
  }
}

function setup(): ReturnType<typeof useTestSuitesStore> {
  setActivePinia(createPinia())
  const integration = useIntegrationStore()
  integration.setProject('p1')
  const workspace = useWorkspaceStore()
  workspace.activeEnvId = 'env1'
  return useTestSuitesStore()
}

beforeEach(() => {
  vi.clearAllMocks()
  listTestBatches.mockResolvedValue([])
})

describe('testSuites store', () => {
  it('启动批次：转成 snake_case 入参并回填报告', async () => {
    const store = setup()
    const d = detail('b1', [batchItem('i1', 'passed', 0)], { environment_id: 'env1' })
    runTestBatch.mockResolvedValue(d)

    await store.startBatch(
      { suite_id: 'su1' },
      { mode: 'parallel', concurrency: 4, failure_policy: 'retry', retry_count: 2 },
    )

    expect(runTestBatch).toHaveBeenCalledWith(
      expect.objectContaining({
        project_id: 'p1',
        suite_id: 'su1',
        scenario_ids: [],
        folder_id: null,
        environment_id: 'env1',
        mode: 'parallel',
        concurrency: 4,
        failure_policy: 'retry',
        retry_count: 2,
        skip_disabled: true,
        parent_batch_id: null,
      }),
    )
    expect(store.activeBatchId).toBe('b1')
    expect(store.activeBatch?.id).toBe('b1')
    expect(store.panelOpen).toBe(true)
    expect(store.starting).toBe(false)
    expect(store.progress.done).toBe(1)
  })

  it('进度事件：跨批次丢弃，终态回读详情与历史', async () => {
    const store = setup()
    const d = detail('b1', [batchItem('i1', 'passed', 0)])
    getTestBatch.mockResolvedValue(d)
    store.activeBatchId = 'b1'
    store.activeBatch = detail('b1', [])

    store.applyProgress({
      project_id: 'p1',
      batch_id: 'b1',
      status: 'running',
      total: 2,
      done: 1,
      passed: 1,
      failed: 0,
      skipped: 0,
      cancelled: 0,
      running: 1,
      current: null,
      item: null,
    })
    await flushPromises()
    expect(store.activeBatchId).toBe('b1')

    // 另一个批次的迟到事件不得污染当前批次。
    store.applyProgress({
      project_id: 'p1',
      batch_id: 'b2',
      status: 'running',
      total: 9,
      done: 9,
      passed: 9,
      failed: 0,
      skipped: 0,
      cancelled: 0,
      running: 0,
      current: null,
      item: null,
    })
    expect(store.progress.total).toBe(2)

    store.applyProgress({
      project_id: 'p1',
      batch_id: 'b1',
      status: 'completed',
      total: 2,
      done: 2,
      passed: 2,
      failed: 0,
      skipped: 0,
      cancelled: 0,
      running: 0,
      current: null,
      item: batchItem('i2', 'passed', 1),
    })
    await flushPromises()

    expect(store.progress.done).toBe(2)
    expect(store.activeItems.map((i) => i.id)).toEqual(['i1', 'i2'])
    expect(getTestBatch).toHaveBeenCalledWith('b1')
    expect(listTestBatches).toHaveBeenCalled()
  })

  it('失败重试：新建批次，parent_batch_id 指向原批次', async () => {
    const store = setup()
    store.activeBatch = detail('b1', [
      batchItem('i1', 'passed', 0),
      batchItem('i2', 'failed', 1, 'sc-fail'),
    ])
    runTestBatch.mockResolvedValue(detail('b2', [batchItem('i3', 'passed', 0)]))

    await store.retryFailed()

    expect(runTestBatch).toHaveBeenCalledWith(
      expect.objectContaining({
        scenario_ids: ['sc-fail'],
        parent_batch_id: 'b1',
        environment_id: 'env1',
      }),
    )
    expect(store.activeBatchId).toBe('b2')
  })

  it('整批重跑：套件批次复用 suite_id 并新建批次', async () => {
    const store = setup()
    store.activeBatch = detail('b1', [batchItem('i1', 'passed', 0)], {
      suite_id: 'su1',
      mode: 'parallel',
      concurrency: 5,
    })
    runTestBatch.mockResolvedValue(detail('b2', [batchItem('i2', 'passed', 0)]))

    await store.rerunBatch()

    expect(runTestBatch).toHaveBeenCalledWith(
      expect.objectContaining({
        suite_id: 'su1',
        scenario_ids: [],
        parent_batch_id: 'b1',
        mode: 'parallel',
        concurrency: 5,
      }),
    )
    expect(store.activeBatchId).toBe('b2')
  })

  it('批次详情返回执行历史：清空当前批次但保留面板', async () => {
    const store = setup()
    store.activeBatch = detail('b1', [batchItem('i1', 'passed', 0)])
    store.activeBatchId = 'b1'
    store.panelOpen = true

    store.showHistory()

    expect(store.activeBatchId).toBeNull()
    expect(store.activeBatch).toBeNull()
    expect(store.panelOpen).toBe(true)
  })

  it('套件选择状态可外部同步（路由 ?suite=）', () => {
    const store = setup()
    store.setActiveSuite('su9')
    expect(store.activeSuiteId).toBe('su9')
    store.setActiveSuite(null)
    expect(store.activeSuiteId).toBeNull()
  })

  it('套件保存 / 重排 / 启停同步本地缓存', async () => {
    const store = setup()
    const items = [
      suiteItem('i1', 'sc1', 0),
      suiteItem('i2', 'sc2', 1),
    ]
    saveTestSuite.mockResolvedValue(suite('su1', items))
    store.suites = [suite('su1', items)]

    await store.saveSuite(suite('su1'), items)
    expect(store.suites).toHaveLength(1)

    reorderTestSuiteItems.mockResolvedValue(undefined)
    await store.reorderItems('su1', ['i2', 'i1'])
    expect(store.suites[0].items.map((i) => i.id)).toEqual(['i2', 'i1'])

    setTestSuiteItemEnabled.mockResolvedValue(undefined)
    await store.toggleItem('su1', 'i1', false)
    expect(store.suites[0].items.find((i) => i.id === 'i1')?.enabled).toBe(false)
  })

  it('A 项目套件请求延迟返回时，切换 B 项目后不得覆盖 B 套件', async () => {
    const store = setup()
    const integration = useIntegrationStore()
    const delayedA = deferred<TestSuiteWithItems[]>()
    const delayedB = deferred<TestSuiteWithItems[]>()
    listTestSuites.mockReturnValueOnce(delayedA.promise).mockReturnValueOnce(delayedB.promise)

    const loadA = store.loadSuites()
    integration.setProject('p2')
    const loadB = store.loadSuites()
    delayedB.resolve([suite('suite-b')])
    await loadB
    expect(store.suites.map((s) => s.id)).toEqual(['suite-b'])

    delayedA.resolve([suite('suite-a')])
    await loadA
    await flushPromises()
    expect(store.suites.map((s) => s.id)).toEqual(['suite-b'])
    expect(store.suitesLoading).toBe(false)
  })

  it('两次 loadSuites 并发时旧请求不得覆盖新请求', async () => {
    const store = setup()
    const first = deferred<TestSuiteWithItems[]>()
    const second = deferred<TestSuiteWithItems[]>()
    listTestSuites.mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise)

    const loadFirst = store.loadSuites()
    const loadSecond = store.loadSuites()
    second.resolve([suite('new-suite')])
    await loadSecond
    first.resolve([suite('old-suite')])
    await loadFirst

    expect(store.suites.map((s) => s.id)).toEqual(['new-suite'])
  })

  it('refreshBatches 迟到响应不能更新当前项目批次列表', async () => {
    const store = setup()
    const integration = useIntegrationStore()
    const delayedA = deferred<TestBatchDetail[]>()
    const delayedB = deferred<TestBatchDetail[]>()
    listTestBatches.mockReturnValueOnce(delayedA.promise).mockReturnValueOnce(delayedB.promise)

    const refreshA = store.refreshBatches()
    integration.setProject('p2')
    const refreshB = store.refreshBatches()
    delayedB.resolve([detail('batch-b', [], { project_id: 'p2' })])
    await refreshB
    expect(store.batches.map((b) => b.id)).toEqual(['batch-b'])

    delayedA.resolve([detail('batch-a', [], { project_id: 'p1' })])
    await refreshA
    await flushPromises()
    expect(store.batches.map((b) => b.id)).toEqual(['batch-b'])
  })

  it('连续打开两个批次时，旧详情不能覆盖新详情', async () => {
    const store = setup()
    const pendingOld = deferred<TestBatchDetail | null>()
    const pendingNew = deferred<TestBatchDetail | null>()
    getTestBatch
      .mockReturnValueOnce(pendingOld.promise)
      .mockReturnValueOnce(pendingNew.promise)

    const openOld = store.openBatch('batch-old')
    const openNew = store.openBatch('batch-new')
    expect(store.activeBatchId).toBe('batch-new')

    pendingNew.resolve(detail('batch-new', [batchItem('new-item', 'passed', 0)]))
    await openNew
    expect(store.activeBatchId).toBe('batch-new')
    expect(store.activeBatch?.id).toBe('batch-new')
    expect(store.activeItems.map((item) => item.id)).toEqual(['new-item'])

    // 旧批次的迟到终态事件不得为当前新批次触发详情回读。
    store.applyProgress(
      progressEvent('batch-old', { status: 'completed', done: 1, passed: 1, running: 0 }),
    )
    await flushPromises()
    expect(getTestBatch).toHaveBeenCalledTimes(2)

    pendingOld.resolve(detail('batch-old', [batchItem('old-item', 'passed', 0)]))
    await openOld
    expect(store.activeBatchId).toBe('batch-new')
    expect(store.activeBatch?.id).toBe('batch-new')
    expect(store.activeItems.map((item) => item.id)).toEqual(['new-item'])
    expect(store.batchDetailLoading).toBe(false)
  })

  it('删除批次后，迟到的详情响应不能把批次恢复出来', async () => {
    const store = setup()
    const pending = deferred<TestBatchDetail | null>()
    getTestBatch.mockReturnValueOnce(pending.promise)
    deleteTestBatch.mockResolvedValue(undefined)
    store.batches = [detail('batch-to-delete', [])]

    const open = store.openBatch('batch-to-delete')
    expect(store.activeBatchId).toBe('batch-to-delete')
    await store.removeBatch('batch-to-delete')
    expect(store.activeBatchId).toBeNull()
    expect(store.batches).toHaveLength(0)

    pending.resolve(detail('batch-to-delete', [batchItem('i1', 'passed', 0)]))
    await open
    await flushPromises()
    expect(store.activeBatchId).toBeNull()
    expect(store.activeBatch).toBeNull()
    expect(store.panelOpen).toBe(false)
  })

  it('旧请求 finally 不能清除新请求 loading', async () => {
    const store = setup()
    const first = deferred<TestSuiteWithItems[]>()
    const second = deferred<TestSuiteWithItems[]>()
    listTestSuites.mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise)

    const loadFirst = store.loadSuites()
    const loadSecond = store.loadSuites()
    expect(store.suitesLoading).toBe(true)

    first.resolve([suite('old')])
    await loadFirst
    expect(store.suitesLoading).toBe(true)

    second.resolve([suite('new')])
    await loadSecond
    expect(store.suitesLoading).toBe(false)
    expect(store.suites.map((s) => s.id)).toEqual(['new'])
  })

  it('切换项目后清空套件、当前选择、批次和依赖项目上下文的运行配置', async () => {
    const store = setup()
    const integration = useIntegrationStore()
    store.suites = [suite('su1')]
    store.setActiveSuite('su1')
    store.batches = [detail('b1', [])]
    store.activeBatchId = 'b1'
    store.activeBatch = detail('b1', [batchItem('i1', 'passed', 0)])
    store.liveProgress = progressEvent('b1')
    store.panelOpen = true
    store.runPreset = { suite_id: 'su1' }
    store.runOptions = { ...DEFAULT_BATCH_OPTIONS, mode: 'parallel', concurrency: 4 }
    store.runDialogOpen = true

    integration.setProject('p2')
    await flushPromises()

    expect(store.suites).toEqual([])
    expect(store.activeSuiteId).toBeNull()
    expect(store.batches).toEqual([])
    expect(store.activeBatchId).toBeNull()
    expect(store.activeBatch).toBeNull()
    expect(store.liveProgress).toBeNull()
    expect(store.activeItems).toEqual([])
    expect(store.panelOpen).toBe(false)
    expect(store.runPreset).toBeNull()
    expect(store.runOptions).toEqual(DEFAULT_BATCH_OPTIONS)
    expect(store.runDialogOpen).toBe(false)
  })

  it('批次进度事件不能跨项目更新', async () => {
    const store = setup()
    const integration = useIntegrationStore()
    store.activeBatchId = 'b1'
    store.activeBatch = detail('b1', [batchItem('i1', 'passed', 0)])
    store.panelOpen = true
    store.liveProgress = progressEvent('b1', { total: 1, done: 1, passed: 1, running: 0 })

    integration.setProject('p2')
    await flushPromises()
    store.applyProgress(progressEvent('b1', { total: 9, done: 9, passed: 9, running: 0 }))
    await flushPromises()

    expect(store.activeBatchId).toBeNull()
    expect(store.activeBatch).toBeNull()
    expect(store.liveProgress).toBeNull()
    expect(getTestBatch).not.toHaveBeenCalled()
  })

  it('批次启动期间切换项目，迟到结果不得写入新项目', async () => {
    const store = setup()
    const integration = useIntegrationStore()
    const pending = deferred<TestBatchDetail>()
    runTestBatch.mockReturnValueOnce(pending.promise)

    const start = store.startBatch({ suite_id: 'su1' })
    expect(store.starting).toBe(true)
    integration.setProject('p2')
    await flushPromises()
    expect(store.starting).toBe(false)

    pending.resolve(detail('old-batch', [batchItem('i1', 'passed', 0)]))
    await start
    await flushPromises()
    expect(store.activeBatchId).toBeNull()
    expect(store.activeBatch).toBeNull()
  })

  it('当前项目启动批次后，首个进度事件仍可正常接管批次', async () => {
    const store = setup()
    const pending = deferred<TestBatchDetail>()
    runTestBatch.mockReturnValueOnce(pending.promise)
    getTestBatch.mockResolvedValue(detail('b1', [batchItem('i1', 'passed', 0)]))

    const start = store.startBatch({ suite_id: 'su1' })
    store.applyProgress(
      progressEvent('b1', {
        status: 'completed',
        total: 1,
        done: 1,
        passed: 1,
        running: 0,
      }),
    )
    await flushPromises()
    expect(store.activeBatchId).toBe('b1')
    expect(store.progress.done).toBe(1)

    pending.resolve(detail('b1', [batchItem('i1', 'passed', 0)]))
    await start
  })

  it('快速开始新批次后，旧批次进度事件不得接管新批次', async () => {
    const store = setup()
    const pending = deferred<TestBatchDetail>()
    runTestBatch.mockReturnValueOnce(pending.promise)
    store.activeBatchId = 'old-batch'
    store.activeBatch = detail('old-batch', [batchItem('old-item', 'passed', 0)])

    const start = store.startBatch({ suite_id: 'su1' })
    store.applyProgress(progressEvent('old-batch', { total: 9, done: 9, passed: 9, running: 0 }))
    await flushPromises()
    expect(store.activeBatchId).toBeNull()
    expect(store.liveProgress).toBeNull()

    pending.resolve(detail('new-batch', [batchItem('new-item', 'passed', 0)]))
    await start
    expect(store.activeBatchId).toBe('new-batch')
  })

  it('新项目启动批次期间，旧项目进度事件仍按 project_id 丢弃', async () => {
    const store = setup()
    const integration = useIntegrationStore()
    const pending = deferred<TestBatchDetail>()
    runTestBatch.mockReturnValueOnce(pending.promise)

    store.activeBatchId = 'old-batch'
    store.activeBatch = detail('old-batch', [], { project_id: 'p1' })
    integration.setProject('p2')
    const start = store.startBatch({ suite_id: 'su1' })

    store.applyProgress(
      progressEvent('old-batch', {
        project_id: 'p1',
        total: 9,
        done: 9,
        passed: 9,
        running: 0,
      }),
    )
    await flushPromises()
    expect(store.activeBatchId).toBeNull()
    expect(store.liveProgress).toBeNull()

    pending.resolve(detail('new-batch', [batchItem('new-item', 'passed', 0)], { project_id: 'p2' }))
    await start
    expect(store.activeBatchId).toBe('new-batch')
    expect(store.activeBatch?.project_id).toBe('p2')
  })
})