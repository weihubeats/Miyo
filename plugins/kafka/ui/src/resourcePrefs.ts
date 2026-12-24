/**
 * 工作台资源偏好、收藏与最近访问 Store。
 *
 * 无永久资源侧边栏：这里只保存用户显式产生的偏好（收藏、最近访问、Topic 列表筛选、
 * Group 列表筛选、分屏比例），不持有任何资源列表，也不触发资源列表请求。
 *
 * 插件 iframe 运行在 opaque origin，沿用 settings.ts 的宿主 storage 通道持久化，
 * 并在宿主不可用（本地 Vite 调试）时回退到 localStorage；沿用历史存储键
 * `kafka.sidebar.v1` 以保留已有用户的收藏与最近访问数据。
 */
import { reactive } from 'vue'
import { callHost } from './rpc'

export type FavoriteKind = keyof ResourceFavorites
export type TopicSortMode =
  | 'name'
  | 'name-desc'
  | 'partitions-desc'
  | 'partitions-asc'
  | 'recent'
export type GroupSortMode = 'lag-desc' | 'lag-asc' | 'name' | 'members-desc'

export const GROUP_STATES = [
  'stable',
  'empty',
  'preparingrebalance',
  'completingrebalance',
  'dead',
] as const
export type GroupStateFilter = (typeof GROUP_STATES)[number]

export interface ResourceFavorites {
  topics: string[]
  groups: string[]
}

export interface ResourceRecent {
  topics: Record<string, string[]>
  groups: Record<string, string[]>
}

export interface ResourcePrefs {
  hideInternal: boolean
  favorites: Record<string, ResourceFavorites>
  /** 按 clusterId 隔离的最近访问 Topic / Group（最新在前）。 */
  recent: ResourceRecent
  topicSort: TopicSortMode
  topicOnlyFavorite: boolean
  groupSort: GroupSortMode
  groupStates: GroupStateFilter[]
  groupOnlyLag: boolean
  /** 分屏联调左右比例（0.25–0.75）。 */
  splitRatio: number
}

export const RECENT_TOPIC_LIMIT = 12
export const RECENT_GROUP_LIMIT = 12

const STORAGE_KEY = 'kafka.sidebar.v1'
const EMPTY_FAVORITES: ResourceFavorites = { topics: [], groups: [] }
const ALL_GROUP_STATES: GroupStateFilter[] = [...GROUP_STATES]

export const resourcePrefs = reactive<ResourcePrefs>({
  hideInternal: true,
  favorites: {},
  recent: { topics: {}, groups: {} },
  topicSort: 'name',
  topicOnlyFavorite: false,
  groupSort: 'lag-desc',
  groupStates: [...ALL_GROUP_STATES],
  groupOnlyLag: false,
  splitRatio: 0.5,
})

export function clampSplitRatio(value: number): number {
  if (!Number.isFinite(value)) return 0.5
  return Math.min(0.75, Math.max(0.25, value))
}

function sanitizeNameList(value: unknown, limit: number): string[] {
  if (!Array.isArray(value)) return []
  const seen = new Set<string>()
  const result: string[] = []
  for (const item of value) {
    if (typeof item !== 'string' || !item || seen.has(item)) continue
    seen.add(item)
    result.push(item)
    if (result.length >= limit) break
  }
  return result
}

function normalizeFavorites(raw: unknown): Record<string, ResourceFavorites> {
  const result: Record<string, ResourceFavorites> = {}
  if (!raw || typeof raw !== 'object') return result
  for (const [clusterId, entry] of Object.entries(raw as Record<string, unknown>)) {
    if (!clusterId || !entry || typeof entry !== 'object') continue
    const value = entry as Partial<ResourceFavorites>
    const topics = sanitizeNameList(value.topics, Number.MAX_SAFE_INTEGER)
    const groups = sanitizeNameList(value.groups, Number.MAX_SAFE_INTEGER)
    if (topics.length || groups.length) result[clusterId] = { topics, groups }
  }
  return result
}

function normalizeRecentMap(raw: unknown, limit: number): Record<string, string[]> {
  const result: Record<string, string[]> = {}
  if (!raw || typeof raw !== 'object') return result
  for (const [clusterId, entry] of Object.entries(raw as Record<string, unknown>)) {
    if (!clusterId) continue
    const list = sanitizeNameList(entry, limit)
    if (list.length) result[clusterId] = list
  }
  return result
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return !!value && typeof value === 'object' && !Array.isArray(value)
}

/** 兼容旧版 `recent: Record<clusterId, string[]>` 结构。 */
function normalizeRecent(raw: unknown): ResourceRecent {
  if (!isRecord(raw)) return { topics: {}, groups: {} }
  const looksNew = isRecord(raw.topics) || isRecord(raw.groups)
  if (looksNew) {
    return {
      topics: normalizeRecentMap(raw.topics, RECENT_TOPIC_LIMIT),
      groups: normalizeRecentMap(raw.groups, RECENT_GROUP_LIMIT),
    }
  }
  return {
    topics: normalizeRecentMap(raw, RECENT_TOPIC_LIMIT),
    groups: {},
  }
}

function normalizeTopicSort(value: unknown): TopicSortMode {
  if (
    value === 'name-desc' ||
    value === 'partitions-desc' ||
    value === 'partitions-asc' ||
    value === 'recent'
  ) {
    return value
  }
  return 'name'
}

function normalizeGroupSort(value: unknown): GroupSortMode {
  return value === 'lag-asc' || value === 'name' || value === 'members-desc' ? value : 'lag-desc'
}

function normalizeGroupStates(value: unknown): GroupStateFilter[] {
  if (!Array.isArray(value)) return [...ALL_GROUP_STATES]
  const allowed = new Set<string>(GROUP_STATES)
  const selected = new Set<GroupStateFilter>()
  for (const item of value) {
    if (typeof item === 'string' && allowed.has(item)) {
      selected.add(item as GroupStateFilter)
    }
  }
  return GROUP_STATES.filter((state) => selected.has(state))
}

function normalize(raw: unknown): ResourcePrefs {
  const value = (raw && typeof raw === 'object' ? raw : {}) as Partial<ResourcePrefs>
  return {
    hideInternal: value.hideInternal !== false,
    favorites: normalizeFavorites(value.favorites),
    recent: normalizeRecent(value.recent),
    topicSort: normalizeTopicSort(value.topicSort),
    topicOnlyFavorite: value.topicOnlyFavorite === true,
    groupSort: normalizeGroupSort(value.groupSort),
    groupStates: normalizeGroupStates(value.groupStates),
    groupOnlyLag: value.groupOnlyLag === true,
    splitRatio: clampSplitRatio(typeof value.splitRatio === 'number' ? value.splitRatio : 0.5),
  }
}

function readLocalStorage(): unknown {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY)
    return raw ? JSON.parse(raw) : null
  } catch {
    return null
  }
}

function writeLocalStorage(value: ResourcePrefs): void {
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(value))
  } catch {
    // opaque origin 或隐私模式下 localStorage 不可用，宿主 storage 仍可用。
  }
}

export async function loadResourcePrefs(): Promise<void> {
  let raw: unknown = null
  try {
    raw = await callHost<unknown | null>('storage.get', { key: STORAGE_KEY })
  } catch {
    raw = null
  }
  if (raw === null || raw === undefined) raw = readLocalStorage()
  Object.assign(resourcePrefs, normalize(raw))
}

export async function saveResourcePrefs(): Promise<void> {
  const payload = normalize({ ...resourcePrefs })
  writeLocalStorage(payload)
  try {
    await callHost('storage.set', { key: STORAGE_KEY, value: payload })
  } catch {
    // 本地存储已落盘；宿主不可用时静默降级。
  }
}

export function setHideInternal(value: boolean): void {
  if (resourcePrefs.hideInternal === value) return
  resourcePrefs.hideInternal = value
  void saveResourcePrefs()
}

export function setTopicSort(value: TopicSortMode): void {
  if (resourcePrefs.topicSort === value) return
  resourcePrefs.topicSort = value
  void saveResourcePrefs()
}

export function setTopicOnlyFavorite(value: boolean): void {
  if (resourcePrefs.topicOnlyFavorite === value) return
  resourcePrefs.topicOnlyFavorite = value
  void saveResourcePrefs()
}

export function setGroupSort(value: GroupSortMode): void {
  if (resourcePrefs.groupSort === value) return
  resourcePrefs.groupSort = value
  void saveResourcePrefs()
}

export function setGroupStates(value: GroupStateFilter[]): void {
  const next = normalizeGroupStates(value)
  if (next.length === resourcePrefs.groupStates.length) {
    if (next.every((state, index) => state === resourcePrefs.groupStates[index])) return
  }
  resourcePrefs.groupStates = next
  void saveResourcePrefs()
}

export function setGroupOnlyLag(value: boolean): void {
  if (resourcePrefs.groupOnlyLag === value) return
  resourcePrefs.groupOnlyLag = value
  void saveResourcePrefs()
}

export function favoritesFor(clusterId: string): ResourceFavorites {
  if (!clusterId) return EMPTY_FAVORITES
  return resourcePrefs.favorites[clusterId] ?? EMPTY_FAVORITES
}

export function isFavorite(clusterId: string, kind: FavoriteKind, name: string): boolean {
  return favoritesFor(clusterId)[kind].includes(name)
}

/** 切换收藏状态并立即持久化，返回切换后的收藏状态。 */
export function toggleFavorite(clusterId: string, kind: FavoriteKind, name: string): boolean {
  if (!clusterId || !name) return false
  const current = favoritesFor(clusterId)
  const list = current[kind]
  const exists = list.includes(name)
  const nextList = exists ? list.filter((item) => item !== name) : [...list, name]
  const next: ResourceFavorites = {
    topics: kind === 'topics' ? nextList : current.topics,
    groups: kind === 'groups' ? nextList : current.groups,
  }
  resourcePrefs.favorites = { ...resourcePrefs.favorites, [clusterId]: next }
  void saveResourcePrefs()
  return !exists
}

function recordRecent(
  kind: keyof ResourceRecent,
  limit: number,
  clusterId: string,
  name: string,
): void {
  if (!clusterId || !name) return
  const current = resourcePrefs.recent[kind][clusterId] ?? []
  if (current[0] === name) return
  const nextList = [name, ...current.filter((item) => item !== name)].slice(0, limit)
  resourcePrefs.recent = {
    ...resourcePrefs.recent,
    [kind]: { ...resourcePrefs.recent[kind], [clusterId]: nextList },
  }
  void saveResourcePrefs()
}

export function recentTopicsFor(clusterId: string): string[] {
  if (!clusterId) return []
  return resourcePrefs.recent.topics[clusterId] ?? []
}

/** 记录最近访问的 Topic（最新在前，去重并截断），按 clusterId 隔离。 */
export function recordRecentTopic(clusterId: string, name: string): void {
  recordRecent('topics', RECENT_TOPIC_LIMIT, clusterId, name)
}

export function recentGroupsFor(clusterId: string): string[] {
  if (!clusterId) return []
  return resourcePrefs.recent.groups[clusterId] ?? []
}

/** 记录最近访问的 Consumer Group（最新在前，去重并截断），按 clusterId 隔离。 */
export function recordRecentGroup(clusterId: string, groupId: string): void {
  recordRecent('groups', RECENT_GROUP_LIMIT, clusterId, groupId)
}
