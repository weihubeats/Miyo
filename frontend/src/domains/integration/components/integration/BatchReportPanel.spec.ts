/**
 * BatchReportPanel：批量执行面板（终态报告区）。
 * - 汇总展示总场景数 / 成功 / 失败 / 跳过 / 取消 / 成功率 / 总耗时；
 * - 失败明细行带失败步骤定位、失败分类与错误信息；
 * - 明细 execution_record_id → emit open-run（跳单场景执行记录）；
 * - CSV 导出走目录选择 + 写文件。
 */
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'

const joinPath = vi.fn(async (dir: string, name: string) => `${dir}/${name}`)
const writeTextFile = vi.fn(async () => {})

vi.mock('@/composables/useMiyoApi.ts', () => ({
  useMiyoApi: () => ({ joinPath, writeTextFile }),
}))

const openDialog = vi.hoisted(() => vi.fn(async () => '/tmp/export'))
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: openDialog }))

import BatchReportPanel from '@/domains/integration/components/integration/BatchReportPanel.vue'
import { useTestSuitesStore } from '@/domains/integration/stores/testSuites'
import { useLocaleStore } from '@/stores/locale'
import type { TestBatchDetail } from '@/types/miyoApi.d'

function batchDetail(): TestBatchDetail {
  return {
    id: 'b12345678-9abc-def0-1234-567890abcdef',
    project_id: 'p1',
    suite_id: null,
    status: 'completed',
    mode: 'serial',
    concurrency: 1,
    failure_policy: 'continue',
    retry_count: 0,
    skip_disabled: true,
    total_count: 4,
    passed_count: 3,
    failed_count: 1,
    skipped_count: 0,
    cancelled_count: 0,
    running_count: 0,
    pending_count: 0,
    started_at: '2026-11-27T10:00:00Z',
    finished_at: '2026-11-27T10:01:05Z',
    duration_ms: 65000,
    created_at: '2026-11-27T10:00:00Z',
    items: [
      {
        id: 'i1',
        batch_id: 'b1',
        scenario_id: 's1',
        scenario_name: '登录链路',
        status: 'passed',
        sort_order: 0,
        attempt: 1,
        duration_ms: 1200,
        execution_record_id: 'run-1',
      },
      {
        id: 'i2',
        batch_id: 'b1',
        scenario_id: 's2',
        scenario_name: '支付链路',
        status: 'failed',
        sort_order: 1,
        attempt: 2,
        duration_ms: 3000,
        error_message: '状态码 200 != 500',
        execution_record_id: 'run-2',
        failed_step_index: 1,
        failed_step_name: '扣款',
        failure_kind: 'http_status',
      },
    ],
  }
}

function mountPanel() {
  setActivePinia(createPinia())
  useLocaleStore().setMode('zh')
  const store = useTestSuitesStore()
  store.panelOpen = true
  store.activeBatch = batchDetail()
  const wrapper = mount(BatchReportPanel, {
    global: {
      stubs: {
        Drawer: { template: '<div><slot name="header" /><slot /></div>' },
        IntegrationNavBar: { template: '<div class="nav-stub" />' },
        Popconfirm: { template: '<span><slot /></span>' },
      },
    },
  })
  return { wrapper, store }
}

beforeEach(() => {
  vi.clearAllMocks()
  openDialog.mockResolvedValue('/tmp/export')
})

describe('BatchReportPanel 终态报告', () => {
  it('汇总展示计数、成功率与总耗时', async () => {
    const { wrapper } = mountPanel()
    await flushPromises()
    const text = wrapper.text()
    expect(text).toContain('共 4 项')
    expect(text).toContain('通过 3')
    expect(text).toContain('失败 1')
    // 成功率 = 通过 / 已执行 = 3/4 = 75%。
    expect(text).toContain('成功率 75%')
    expect(text).toContain('总耗时 65.0 s')
    wrapper.unmount()
  })

  it('失败明细带失败步骤定位与分类', async () => {
    const { wrapper } = mountPanel()
    await flushPromises()
    const text = wrapper.text()
    expect(text).toContain('支付链路')
    expect(text).toContain('失败步骤: #2 扣款')
    expect(text).toContain('状态码异常')
    expect(text).toContain('状态码 200 != 500')
    wrapper.unmount()
  })

  it('明细 execution_record_id 触发 open-run', async () => {
    const { wrapper } = mountPanel()
    await flushPromises()
    const openRunBtns = wrapper
      .findAll('button')
      .filter((b) => b.attributes('title') === '查看执行记录')
    expect(openRunBtns.length).toBe(2)
    // 失败行（支付链路，sort_order 1）的按钮 → 对应执行记录 run-2。
    await openRunBtns[1]!.trigger('click')
    expect(wrapper.emitted('open-run')?.[0]).toEqual([
      { scenarioId: 's2', runId: 'run-2' },
    ])
    wrapper.unmount()
  })

  it('CSV 导出选择目录并写文件', async () => {
    const { wrapper } = mountPanel()
    await flushPromises()
    const exportBtn = wrapper.findAll('button').find((b) => b.text().includes('CSV'))
    expect(exportBtn).toBeTruthy()
    await exportBtn!.trigger('click')
    await flushPromises()
    expect(openDialog).toHaveBeenCalled()
    expect(writeTextFile).toHaveBeenCalledWith(
      '/tmp/export/batch-b1234567.csv',
      expect.stringContaining('batch_id'),
    )
    wrapper.unmount()
  })
})
