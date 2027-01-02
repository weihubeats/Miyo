import { describe, expect, it } from 'vitest'
import type { ScenarioFolder, ScenarioLibraryItem, ScenarioRunSummary } from '@/types/miyoApi.d'
import { buildScenarioFilterIndex, filterScenarioLibrary } from '@/domains/integration/utils/scenarioLibraryFilter'

function scenario(i: number, overrides: Partial<ScenarioLibraryItem> = {}): ScenarioLibraryItem {
  const now = new Date(2026, 0, 1, 0, 0, i).toISOString()
  return {
    last_run: null,
    run_count: 0,
    ok_run_count: 0,
    fail_run_count: 0,
    id: 's-' + i,
    project_id: 'p-1',
    name: '场景 ' + i,
    description: i % 5 === 0 ? '支付链路' : '普通场景',
    category: i % 3 === 0 ? '支付' : '',
    folder_id: i % 4 === 0 ? 'f-b' : i % 2 === 0 ? 'f-a' : null,
    tags: i % 7 === 0 ? ['smoke'] : [],
    favorite: i % 11 === 0,
    sort_order: i,
    steps: [],
    script: null,
    setup: [],
    teardown: [],
    teardown_enabled: true,
    data_sets: [],
    variables: [],
    created_at: now,
    updated_at: now,
    ...overrides,
  }
}

function run(ok: number, fail: number, at: string): ScenarioRunSummary {
  return {
    id: 'run-' + at,
    scenario_id: 's-1',
    environment_id: null,
    finished_at: at,
    duration_ms: 10,
    total_steps: ok + fail,
    ok_count: ok,
    fail_count: fail,
    skipped_count: 0,
    cancelled: false,
    stopped_on_failure: false,
  }
}

const folders: ScenarioFolder[] = [
  { id: 'f-root', project_id: 'p-1', parent_id: null, name: '业务线', sort_order: 0, created_at: '', updated_at: '' },
  { id: 'f-a', project_id: 'p-1', parent_id: 'f-root', name: '支付', sort_order: 0, created_at: '', updated_at: '' },
  { id: 'f-b', project_id: 'p-1', parent_id: 'f-a', name: '退款', sort_order: 0, created_at: '', updated_at: '' },
]

describe('场景库筛选索引', () => {
  it('预计算目录路径并按文件夹子树 / 分类 / 状态 / 收藏 / 搜索过滤', () => {
    const items = [
      scenario(0, { favorite: true, last_run: run(1, 0, '2026-01-02T00:00:00Z') }),
      scenario(1, { category: '支付', folder_id: 'f-a', last_run: run(0, 1, '2026-01-03T00:00:00Z') }),
      scenario(2, { name: '退款 特殊', folder_id: 'f-b', category: '', tags: ['smoke'] }),
      scenario(3, { folder_id: null, category: '支付' }),
    ]
    const index = buildScenarioFilterIndex(folders, items)
    expect(index.folderPathById.get('f-b')).toBe('业务线 / 支付 / 退款')

    const base = {
      query: '',
      folderFilter: null,
      folderScope: null,
      categoryFilter: null,
      statusFilter: 'all' as const,
      favoritesOnly: false,
      sortBy: 'default' as const,
    }
    expect(filterScenarioLibrary(items, index, { ...base, folderFilter: 'f-root', folderScope: new Set(['f-root', 'f-a', 'f-b']) }).map((s) => s.id)).toEqual(['s-0', 's-1', 's-2'])
    expect(filterScenarioLibrary(items, index, { ...base, categoryFilter: '支付' }).map((s) => s.id)).toEqual(['s-0', 's-1', 's-3'])
    expect(filterScenarioLibrary(items, index, { ...base, statusFilter: 'fail' }).map((s) => s.id)).toEqual(['s-1'])
    expect(filterScenarioLibrary(items, index, { ...base, favoritesOnly: true }).map((s) => s.id)).toEqual(['s-0'])
    expect(filterScenarioLibrary(items, index, { ...base, query: '退款' }).map((s) => s.id)).toEqual(['s-0', 's-2'])
    expect(filterScenarioLibrary(items, index, { ...base, query: 'smoke' }).map((s) => s.id)).toEqual(['s-0', 's-2'])
  })

  it('排序稳定：默认收藏置顶，其余保持原序', () => {
    const items = [scenario(0), scenario(1), scenario(2, { favorite: true }), scenario(3)]
    const index = buildScenarioFilterIndex(folders, items)
    const result = filterScenarioLibrary(items, index, {
      query: '', folderFilter: null, folderScope: null, categoryFilter: null,
      statusFilter: 'all', favoritesOnly: false, sortBy: 'default',
    })
    expect(result.map((s) => s.id)).toEqual(['s-0', 's-2', 's-1', 's-3'])
  })

  it('1000 / 5000 / 10000 场景过滤结果正确', () => {
    for (const n of [1000, 5000, 10000]) {
      const items = Array.from({ length: n }, (_, i) => scenario(i, {
        category: i % 3 === 0 ? '支付' : '订单',
        favorite: i % 10 === 0,
        last_run: i % 9 === 0 ? run(0, 1, '2026-01-03T00:00:00Z') : null,
      }))
      const index = buildScenarioFilterIndex(folders, items)
      const result = filterScenarioLibrary(items, index, {
        query: '支付链路', folderFilter: null, folderScope: null, categoryFilter: '支付',
        statusFilter: 'fail', favoritesOnly: false, sortBy: 'recent',
      })
      const expected = items.filter((s) => s.category === '支付' && s.description.includes('支付链路') && s.last_run?.fail_count).length
      expect(result.length).toBe(expected)
    }
  })
})
