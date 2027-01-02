/**
 * 场景库筛选 / 排序索引：把目录路径、搜索文本、最近运行状态预计算一次，
 * 每次筛选循环只做 O(1) 查表，避免逐条重建 folderPath Map 与重复 lowercase。
 */
import type { ScenarioFolder, ScenarioLibraryItem, ScenarioRunSummary } from '@/types/miyoApi'
import { buildFolderPathIndex, lastRunResult } from '@/domains/integration/utils/folderTree'

export type ScenarioSortBy = 'default' | 'name' | 'recent' | 'updated'
export type ScenarioStatusFilter = 'all' | 'ok' | 'fail' | 'none'

export interface ScenarioFilterIndex {
  folderPathById: Map<string, string>
  folderIds: Set<string>
  searchTextByScenario: Map<string, string>
  lastRunResultByScenario: Map<string, 'ok' | 'fail' | 'cancel' | null>
  lastRunAtByScenario: Map<string, number>
  updatedAtByScenario: Map<string, number>
}

export interface ScenarioFilterCriteria {
  query: string
  folderFilter: string | null
  folderScope: Set<string> | null
  categoryFilter: string | null
  statusFilter: ScenarioStatusFilter
  favoritesOnly: boolean
  sortBy: ScenarioSortBy
}

function runTimestamp(run: ScenarioRunSummary | null | undefined): number {
  return run ? Date.parse(run.finished_at) || 0 : 0
}

export function buildScenarioFilterIndex(
  folders: ScenarioFolder[],
  items: ScenarioLibraryItem[],
): ScenarioFilterIndex {
  const { pathById, ids } = buildFolderPathIndex(folders)
  const searchTextByScenario = new Map<string, string>()
  const lastRunResultByScenario = new Map<string, 'ok' | 'fail' | 'cancel' | null>()
  const lastRunAtByScenario = new Map<string, number>()
  const updatedAtByScenario = new Map<string, number>()
  for (const s of items) {
    const folderName = pathById.get(s.folder_id ?? '') ?? ''
    const tags = s.tags?.length ? s.tags.join(' ') : ''
    searchTextByScenario.set(
      s.id,
      `${s.name}\n${s.description}\n${folderName}\n${tags}`.toLowerCase(),
    )
    lastRunResultByScenario.set(s.id, lastRunResult(s))
    lastRunAtByScenario.set(s.id, runTimestamp(s.last_run))
    updatedAtByScenario.set(s.id, Date.parse(s.updated_at) || 0)
  }
  return {
    folderPathById: pathById,
    folderIds: ids,
    searchTextByScenario,
    lastRunResultByScenario,
    lastRunAtByScenario,
    updatedAtByScenario,
  }
}

export function filterScenarioLibrary(
  items: ScenarioLibraryItem[],
  index: ScenarioFilterIndex,
  criteria: ScenarioFilterCriteria,
): ScenarioLibraryItem[] {
  const q = criteria.query.trim().toLowerCase()
  const out: ScenarioLibraryItem[] = []
  for (const s of items) {
    const fid = s.folder_id ?? null
    if (criteria.folderFilter !== null) {
      if (criteria.folderFilter === '') {
        if (fid && index.folderIds.has(fid)) continue
      } else {
        if (!fid || !index.folderIds.has(fid)) continue
        if (!criteria.folderScope?.has(fid)) continue
      }
    }
    if (criteria.favoritesOnly && !s.favorite) continue
    const category = s.category.trim()
    if (criteria.categoryFilter === '' && category) continue
    if (criteria.categoryFilter && category !== criteria.categoryFilter) continue
    if (criteria.statusFilter !== 'all') {
      const res = index.lastRunResultByScenario.get(s.id) ?? null
      if (criteria.statusFilter === 'ok' && res !== 'ok') continue
      if (criteria.statusFilter === 'fail' && res !== 'fail') continue
      if (criteria.statusFilter === 'none' && res !== null) continue
    }
    if (q && !(index.searchTextByScenario.get(s.id)?.includes(q) ?? false)) continue
    out.push(s)
  }
  if (criteria.sortBy === 'name') {
    out.sort((a, b) => a.name.localeCompare(b.name))
  } else if (criteria.sortBy === 'recent') {
    out.sort(
      (a, b) =>
        (index.lastRunAtByScenario.get(b.id) ?? 0) - (index.lastRunAtByScenario.get(a.id) ?? 0),
    )
  } else if (criteria.sortBy === 'updated') {
    out.sort(
      (a, b) =>
        (index.updatedAtByScenario.get(b.id) ?? 0) - (index.updatedAtByScenario.get(a.id) ?? 0),
    )
  } else {
    // 默认：收藏置顶，其余保持后端 sort_order 稳定序。
    out.sort((a, b) => Number(!!b.favorite) - Number(!!a.favorite))
  }
  return out
}
