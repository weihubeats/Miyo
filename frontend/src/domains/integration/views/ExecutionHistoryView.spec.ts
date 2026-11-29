/**
 * ExecutionHistoryView：统一执行历史页。
 * - 初次加载按项目分页请求；
 * - 行点击打开单场景执行记录；
 * - 失败行展示失败分类与「已修复」；
 * - 翻页请求下一页；
 * - CSV 导出走目录选择 + 写文件。
 */
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'

const listRunHistory = vi.fn()
const listRunHistoryTrend = vi.fn(async () => [] as unknown[])
const listScenarioSummaries = vi.fn(async () => [])
const listScenarioFolders = vi.fn(async () => [])
const listTestBatches = vi.fn(async () => [])
const listTestSuites = vi.fn(async () => [])
const listScenarioRuns = vi.fn(async () => [])
const getScenarioRun = vi.fn(async () => null)
const joinPath = vi.fn(async (dir: string, name: string) => `${dir}/${name}`)
const writeTextFile = vi.fn(async () => {})

vi.mock('@/composables/useMiyoApi.ts', () => ({
  useMiyoApi: () => ({
    listRunHistory,
    listRunHistoryTrend,
    listScenarioSummaries,
    listScenarioFolders,
    listTestBatches,
    listTestSuites,
    listScenarioRuns,
    getScenarioRun,
    joinPath,
    writeTextFile,
  }),
}))

const openDialog = vi.hoisted(() => vi.fn(async () => '/tmp/export'))
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: openDialog }))

import ExecutionHistoryView from '@/domains/integration/views/ExecutionHistoryView.vue'
import CustomSelect from '@/components/ui/CustomSelect.vue'
import { useIntegrationStore } from '@/domains/integration/stores/integration'
import { useLocaleStore } from '@/stores/locale'
import type { RunHistoryRow } from '@/types/miyoApi.d'

function row(overrides: Partial<RunHistoryRow> = {}): RunHistoryRow {
  return {
    id: 'r1',
    scenario_id: 's1',
    scenario_name: '订单链路',
    folder_id: null,
    environment_id: null,
    trigger: 'manual',
    batch_id: null,
    status: 'ok',
    finished_at: '2026-11-27T10:00:00Z',
    duration_ms: 120,
    total_steps: 3,
    ok_count: 3,
    fail_count: 0,
    skipped_count: 0,
    failure_kind: null,
    failed_step_index: null,
    failed_step_name: null,
    recovered: false,
    ...overrides,
  }
}

function page(overrides: Record<string, unknown> = {}) {
  return {
    rows: [row()],
    total: 21,
    ok_count: 1,
    fail_count: 0,
    cancelled_count: 0,
    page: 1,
    page_size: 20,
    ...overrides,
  }
}

async function mountView() {
  setActivePinia(createPinia())
  useLocaleStore().setMode('zh')
  const integration = useIntegrationStore()
  integration.projectId = 'p1'
  const wrapper = mount(ExecutionHistoryView)
  await flushPromises()
  await flushPromises()
  return { wrapper, integration }
}

beforeEach(() => {
  vi.clearAllMocks()
  openDialog.mockResolvedValue('/tmp/export')
  listRunHistory.mockResolvedValue(page())
  listRunHistoryTrend.mockResolvedValue([])
})

describe('ExecutionHistoryView', () => {
  it('按项目加载第一页并展示摘要统计', async () => {
    const { wrapper } = await mountView()
    expect(listRunHistory).toHaveBeenCalledWith(
      expect.objectContaining({ project_id: 'p1', page: 1, page_size: 20 }),
    )
    expect(wrapper.text()).toContain('订单链路')
    expect(wrapper.text()).toContain('21')
    wrapper.unmount()
  })

  it('行点击打开单场景执行记录', async () => {
    listRunHistory.mockResolvedValue(
      page({
        rows: [
          row({
            status: 'fail',
            fail_count: 1,
            failure_kind: 'assertion',
            failed_step_index: 0,
            failed_step_name: '登录',
            recovered: true,
          }),
        ],
      }),
    )
    const { wrapper, integration } = await mountView()
    expect(wrapper.text()).toContain('断言失败')
    expect(wrapper.text()).toContain('已修复')
    // 失败步骤行内定位（位次 1-based）。
    expect(wrapper.text()).toContain('失败于第 1 步 · 登录')

    await wrapper.findAll('.hist-row')[1]!.trigger('click')
    expect(integration.activeScenarioId).toBe('s1')
    expect(integration.takePendingRun()).toBe('r1')
    wrapper.unmount()
  })

  it('失败分类 / 修复状态筛选随请求下发', async () => {
    const { wrapper } = await mountView()
    // 筛选顺序：场景/目录/套件/批次/环境/状态/失败分类/修复状态/时间范围。
    const selects = wrapper.findAllComponents(CustomSelect)
    await selects[6]!.vm.$emit('update:modelValue', 'assertion')
    await flushPromises()
    await selects[7]!.vm.$emit('update:modelValue', 'unrecovered')
    await flushPromises()
    expect(listRunHistory).toHaveBeenLastCalledWith(
      expect.objectContaining({ failure_kind: 'assertion', recovery: 'unrecovered' }),
    )
    wrapper.unmount()
  })

  it('趋势分桶随筛选请求并渲染（24h 走小时桶）', async () => {
    listRunHistoryTrend.mockResolvedValue([
      { bucket: '2026-11-26', total: 2, ok_count: 1, fail_count: 1, cancelled_count: 0 },
      { bucket: '2026-11-27', total: 1, ok_count: 1, fail_count: 0, cancelled_count: 0 },
    ])
    const { wrapper } = await mountView()
    await flushPromises()
    expect(listRunHistoryTrend).toHaveBeenCalledWith(
      expect.objectContaining({ project_id: 'p1' }),
      'day',
    )
    const trendEl = wrapper.find('.hist-trend')
    expect(trendEl.exists()).toBe(true)
    expect(trendEl.text()).toContain('11-26')
    expect(trendEl.text()).toContain('11-27')
    expect(trendEl.findAll('.hist-trend-col').length).toBe(2)
    expect(trendEl.find('.hist-trend-seg.ok').attributes('style')).toContain('height')
    // 24h 时间范围 → 小时桶。
    const selects = wrapper.findAllComponents(CustomSelect)
    await selects[8]!.vm.$emit('update:modelValue', '24h')
    await flushPromises()
    expect(listRunHistoryTrend).toHaveBeenLastCalledWith(
      expect.objectContaining({ project_id: 'p1' }),
      'hour',
    )
    wrapper.unmount()
  })

  it('自定义时间范围暴露起止时刻', async () => {
    const { wrapper } = await mountView()
    const selects = wrapper.findAllComponents(CustomSelect)
    // 预设范围：无上界。
    expect(listRunHistory.mock.lastCall![0].to).toBeNull()
    await selects[8]!.vm.$emit('update:modelValue', 'custom')
    await flushPromises()
    const inputs = wrapper.findAll('input[type="datetime-local"]')
    expect(inputs.length).toBe(2)
    await inputs[0]!.setValue('2026-11-01T08:30')
    await inputs[1]!.setValue('2026-11-02T09:00')
    await flushPromises()
    const call = listRunHistory.mock.lastCall![0]
    // 本地时区输入转 RFC3339；两端均非空即为生效。
    expect(typeof call.from).toBe('string')
    expect(typeof call.to).toBe('string')
    expect(call.from).toContain('T')
    wrapper.unmount()
  })

  it('翻页请求下一页', async () => {
    const { wrapper } = await mountView()
    const next = wrapper.findAll('button').find((b) => b.text() === '下一页')!
    await next.trigger('click')
    await flushPromises()
    expect(listRunHistory).toHaveBeenLastCalledWith(
      expect.objectContaining({ page: 2, project_id: 'p1' }),
    )
    wrapper.unmount()
  })

  it('CSV 导出选择目录并写文件', async () => {
    const { wrapper } = await mountView()
    const csv = wrapper.findAll('button').find((b) => b.text().includes('导出 CSV'))!
    await csv.trigger('click')
    await flushPromises()
    expect(openDialog).toHaveBeenCalled()
    expect(writeTextFile).toHaveBeenCalledWith(
      '/tmp/export/run-history.csv',
      expect.stringContaining('run_id,scenario'),
    )
    wrapper.unmount()
  })
})
