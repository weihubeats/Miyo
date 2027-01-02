<script setup lang="ts">
/**
 * QuickSearch：全局命令面板（⌘K / Ctrl+K）。
 *
 * 检索范围：接口（名称 + method + 路径）、场景、环境、已加载的请求历史、
 * 已加载的测试用例、全局操作与已安装插件命令。空查询展示「最近打开」
 * 与全部操作；模糊匹配走 utils/fuzzyMatch（子序列 + 词首/连续加分，多词过滤）。
 * 键盘：↑↓ 循环选择、Enter 打开、Esc 关闭；设置 / Mock 两类动作涉及宿主
 * 局部状态（弹窗 ref、Mock 忙标志），经 action 事件交 WorkspaceView 处理。
 *
 * 场景搜索异步：200ms 防抖 + 请求序号 + 项目校验 + 项目级缓存，
 * 空查询立即清空，迟到响应不会覆盖新查询 / 新项目。
 */
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useLocaleStore } from '@/stores/locale'
import { useWorkspaceStore } from '@/stores/workspace'
import { useIntegrationStore } from '@/domains/integration/stores/integration'
import { useMiyoApi } from '@/composables/useMiyoApi'
import { useRouter } from 'vue-router'
import { useThemeStore } from '@/stores/theme'
import { usePluginManager } from '@/plugins/manager'
import { fuzzyScore } from '@/utils/fuzzyMatch'
import { recordPerf } from '@/utils/perfMetrics'
import { methodTextTone } from '@/utils/methodTone'
import Icon from '@/components/ui/Icon.vue'
import type { IconName } from '@/components/ui/Icon.vue'
import type { EndpointSummary, RequestHistory, Scenario, TestCase } from '@/types/miyoApi.d'

const props = defineProps<{ open: boolean }>()
const emit = defineEmits<{
  'update:open': [v: boolean]
  /** 需要宿主处理的动作（设置弹窗 / Mock 启停依赖 WorkspaceView 局部状态）。 */
  action: [key: 'open-settings' | 'toggle-mock']
}>()

const store = useWorkspaceStore()
const theme = useThemeStore()
const pluginManager = usePluginManager()
const t = useLocaleStore().t

const query = ref('')
const inputEl = ref<HTMLInputElement | null>(null)
const listEl = ref<HTMLElement | null>(null)
const activeIdx = ref(0)

const DEBOUNCE_MS = 200
const HISTORY_SCAN_LIMIT = 200
const MAX_RESULTS = 60
const SCENARIO_CACHE_TTL_MS = 30_000

interface Item {
  key: string
  group:
    | 'recent'
    | 'endpoints'
    | 'scenarios'
    | 'environments'
    | 'history'
    | 'cases'
    | 'actions'
    | 'commands'
  title: string
  subtitle: string
  icon: IconName
  method?: string
  badge?: string
  score: number
  run: () => void
}

const close = (): void => emit('update:open', false)

/** 防止连续 Enter 重复触发同一（可能危险）动作，直到面板再次打开。 */
let executing = false
function runItem(item: Item): void {
  if (executing) return
  executing = true
  close()
  try {
    item.run()
  } catch (e) {
    executing = false
    throw e
  }
}

// ---------- 数据源 ----------

function endpointItem(ep: EndpointSummary, score: number, group: Item['group']): Item {
  return {
    key: `ep:${ep.id}`,
    group,
    title: ep.name || `${ep.method} ${ep.path}`,
    subtitle: `${ep.method} ${ep.path}`,
    icon: 'file',
    method: ep.method,
    badge: store.activeTabId === ep.id ? t('quicksearch.currentEndpoint') : undefined,
    score,
    run: () => store.openEndpoint(ep),
  }
}

const recents = computed<Item[]>(() => {
  if (query.value.trim()) return []
  const byId = new Map(store.endpoints.map((e) => [e.id, e] as const))
  return store.recentEndpointIds
    .map((id, i) => {
      const ep = byId.get(id)
      return ep ? endpointItem(ep, 1000 - i, 'recent') : null
    })
    .filter((v): v is Item => v !== null)
    .slice(0, 6)
})

const matchedEndpoints = computed<Item[]>(() => {
  const q = query.value.trim()
  if (!q) return []
  const start = performance.now()
  const result = store.endpoints
    .map((ep): Item | null => {
      const s = fuzzyScore(`${ep.name} ${ep.method} ${ep.path}`, q)
      if (s == null) return null
      // 当前打开接口轻量加权，便于快速回到正在编辑的接口。
      return endpointItem(ep, store.activeTabId === ep.id ? s + 20 : s, 'endpoints')
    })
    .filter((v): v is Item => v !== null)
    .sort((a, b) => b.score - a.score)
    .slice(0, 10)
  recordPerf('quicksearch.response', performance.now() - start, {
    count: result.length,
    rows: store.endpoints.length,
  })
  return result
})

const integration = useIntegrationStore()
const quickApi = useMiyoApi()
const router = useRouter()

// ---------- 场景搜索（防抖 + 序号 + 项目隔离 + 版本失效缓存） ----------
const scenarioHits = ref<Item[]>([])
const searchError = ref<string | null>(null)
const scenarioLoading = ref(false)
const scenarioCache = new Map<string, { items: Scenario[]; at: number }>()
let scenarioTimer: ReturnType<typeof setTimeout> | undefined
let scenarioReqSeq = 0

function buildScenarioItems(list: Scenario[], kw: string, pid: string): Item[] {
  return list
    .map((s): Item | null => {
      const score = fuzzyScore(s.name, kw)
      return score == null
        ? null
        : {
            key: `sc:${s.id}`,
            group: 'scenarios' as const,
            title: s.name,
            subtitle: t('scenario.stepCount', { n: s.steps.length }),
            icon: 'beaker' as const,
            score,
            run: () => {
              integration.setProject(pid)
              integration.openScenario(s.id)
              // 测试环境无 router 实例：可跳转时进入集成测试视图
              void router?.push('/integration')
            },
          }
    })
    .filter((v): v is Item => v !== null)
    .sort((a, b) => b.score - a.score)
    .slice(0, 6)
}

async function searchScenarios(kw: string, pid: string, seq: number): Promise<void> {
  const cached = scenarioCache.get(pid)
  if (cached && Date.now() - cached.at < SCENARIO_CACHE_TTL_MS) {
    if (seq === scenarioReqSeq && store.project?.id === pid) {
      scenarioHits.value = buildScenarioItems(cached.items, kw, pid)
      scenarioLoading.value = false
    }
    return
  }
  if (cached) scenarioCache.delete(pid)
  scenarioLoading.value = true
  try {
    const list = (await quickApi.listScenarios(pid)) ?? []
    // 旧请求（查询已变 / 项目已切）既不能覆盖结果，也不能污染项目缓存。
    if (seq !== scenarioReqSeq || store.project?.id !== pid) return
    scenarioCache.set(pid, { items: list, at: Date.now() })
    scenarioHits.value = buildScenarioItems(list, kw, pid)
  } catch {
    if (seq !== scenarioReqSeq || store.project?.id !== pid) return
    scenarioHits.value = []
    searchError.value = t('quicksearch.loadFailed')
  } finally {
    if (seq === scenarioReqSeq) scenarioLoading.value = false
  }
}

watch(
  [query, () => store.project?.id],
  ([q, pid]) => {
    const kw = String(q ?? '').trim()
    if (scenarioTimer) {
      clearTimeout(scenarioTimer)
      scenarioTimer = undefined
    }
    scenarioReqSeq += 1
    const seq = scenarioReqSeq
    // 空查询 / 切换项目：立即清空旧结果，并让在途请求失效。
    scenarioHits.value = []
    searchError.value = null
    if (!kw || !pid) return
    scenarioTimer = setTimeout(() => {
      scenarioTimer = undefined
      void searchScenarios(kw, pid, seq)
    }, DEBOUNCE_MS)
  },
  { immediate: true },
)

const matchedScenarios = computed<Item[]>(() => scenarioHits.value)

// 新建 / 删除 / 改名 / 移动 / 导入 / 批量操作都会推进 integration.libraryRevision：
// 立刻清空项目缓存，若面板仍在搜索同一关键词则重新拉取，避免长期展示旧场景。
watch(
  () => integration.libraryRevision,
  () => {
    scenarioCache.clear()
    const kw = query.value.trim()
    const pid = store.project?.id
    if (!kw || !pid) return
    scenarioReqSeq += 1
    void searchScenarios(kw, pid, scenarioReqSeq)
  },
)

const matchedEnvs = computed<Item[]>(() => {
  const q = query.value.trim()
  if (!q) return []
  return store.environments
    .map((e): Item | null => {
      const score = fuzzyScore(e.name, q)
      return score == null
        ? null
        : {
            key: `env:${e.id}`,
            group: 'environments' as const,
            title: e.name,
            subtitle: e.base_url,
            icon: 'globe' as const,
            badge: store.activeEnvId === e.id ? t('quicksearch.currentEnv') : undefined,
            score: store.activeEnvId === e.id ? score + 50 : score,
            run: () => void store.setEnvironment(e.id),
          }
    })
    .filter((v): v is Item => v !== null)
    .sort((a, b) => b.score - a.score)
    .slice(0, 5)
})

const matchedHistory = computed<Item[]>(() => {
  const q = query.value.trim()
  if (!q) return []
  // 只扫最近 N 条，避免大型历史库每次键入都全表模糊匹配。
  return store.histories
    .slice(0, HISTORY_SCAN_LIMIT)
    .map((h: RequestHistory): Item | null => {
      const score = fuzzyScore(`${h.method} ${h.url}`, q)
      return score == null
        ? null
        : {
            key: `hi:${h.id}`,
            group: 'history' as const,
            title: h.url,
            subtitle: `${h.method} · ${h.status ?? '—'}`,
            icon: 'history' as const,
            score,
            run: () => store.restoreFromHistory(h),
          }
    })
    .filter((v): v is Item => v !== null)
    .sort((a, b) => b.score - a.score)
    .slice(0, 6)
})

const matchedCases = computed<Item[]>(() => {
  const q = query.value.trim()
  if (!q) return []
  const byId = new Map(store.endpoints.map((e) => [e.id, e] as const))
  const out: Item[] = []
  for (const [epId, cases] of store.testCases) {
    const ep = byId.get(epId)
    if (!ep) continue
    for (const c of cases as TestCase[]) {
      const score = fuzzyScore(`${c.name} ${c.url_path}`, q)
      if (score == null) continue
      out.push({
        key: `tc:${c.id}`,
        group: 'cases',
        title: c.name,
        subtitle: `${ep.name} · ${c.method} ${c.url_path}`,
        icon: 'beaker',
        method: c.method,
        score,
        run: () => {
          store.openEndpoint(ep)
          store.openTestCaseInDebug(ep.id, c)
        },
      })
    }
  }
  return out.sort((a, b) => b.score - a.score).slice(0, 5)
})

const ACTIONS = computed<Item[]>(() => [
  {
    key: 'act:new',
    group: 'actions',
    title: t('quicksearch.actionNewRequest'),
    subtitle: '⌘T',
    icon: 'plus',
    score: 0,
    run: () => store.openCreateTab(),
  },
  {
    key: 'act:settings',
    group: 'actions',
    title: t('quicksearch.actionSettings'),
    subtitle: '',
    icon: 'settings',
    score: 0,
    run: () => emit('action', 'open-settings'),
  },
  {
    key: 'act:mock',
    group: 'actions',
    title: t('quicksearch.actionMock'),
    subtitle: '',
    icon: 'server',
    score: 0,
    run: () => emit('action', 'toggle-mock'),
  },
  {
    key: 'act:theme',
    group: 'actions',
    title: t('quicksearch.actionTheme'),
    subtitle: theme.resolved === 'dark' ? t('quicksearch.toLight') : t('quicksearch.toDark'),
    icon: theme.resolved === 'dark' ? 'sun' : 'moon',
    score: 0,
    // 深浅互切：切到记忆对中的另一个基调主题（store 会记入手动模式）
    run: () => theme.setThemeId(theme.resolved === 'dark' ? theme.config.lastLight : theme.config.lastDark),
  },
])

/** 插件注册命令（active 中插件的 ui.registerCommand；⌘K 直达插件能力）。 */
const pluginCommands = computed<Item[]>(() => {
  const q = query.value.trim()
  const items = pluginManager.activeCommandItems.map((c): Item => ({
    key: `pcmd:${c.pluginId}:${c.id}`,
    group: 'commands',
    title: c.label,
    subtitle: c.pluginId,
    icon: (c.icon as IconName | undefined) ?? 'zap',
    score: 0,
    run: () => {
      pluginManager.executePluginCommand(c.pluginId, c.id)
    },
  }))
  if (!q) return items.slice(0, 8)
  return items
    .map((a): Item | null => {
      const score = fuzzyScore(a.title, q)
      return score == null ? null : { ...a, score }
    })
    .filter((v): v is Item => v !== null)
    .sort((a, b) => b.score - a.score)
    .slice(0, 8)
})

const matchedActions = computed<Item[]>(() => {
  const q = query.value.trim()
  if (!q) return ACTIONS.value
  return ACTIONS.value.map((a): Item | null => {
    const score = fuzzyScore(a.title, q)
    return score == null ? null : { ...a, score }
  })
    .filter((v): v is Item => v !== null)
    .sort((a, b) => b.score - a.score)
    .slice(0, 8)
})

const results = computed<Item[]>(() =>
  [
    ...recents.value,
    ...matchedEndpoints.value,
    ...matchedScenarios.value,
    ...matchedEnvs.value,
    ...matchedHistory.value,
    ...matchedCases.value,
    ...matchedActions.value,
    ...pluginCommands.value,
  ].slice(0, MAX_RESULTS),
)

const GROUP_LABELS = computed<Record<Item['group'], string>>(() => ({
  recent: t('quicksearch.groupRecent'),
  endpoints: t('quicksearch.groupEndpoints'),
  scenarios: t('quicksearch.groupScenarios'),
  environments: t('quicksearch.groupEnvironments'),
  history: t('quicksearch.groupHistory'),
  cases: t('quicksearch.groupCases'),
  actions: t('quicksearch.groupActions'),
  commands: t('quicksearch.groupCommands'),
}))

/** 分组标题仅在该组首行前渲染（扁平列表 + 组变更检测）。 */
function isGroupStart(idx: number): boolean {
  const items = results.value
  return idx === 0 || items[idx - 1]!.group !== items[idx]!.group
}

function resetActive(): void {
  activeIdx.value = 0
  void nextTick(() => inputEl.value?.focus())
}

watch(
  () => props.open,
  (open) => {
    if (open) {
      executing = false
      query.value = ''
      resetActive()
    }
  },
)
watch(results, resetActive)
watch(activeIdx, async () => {
  await nextTick()
  listEl.value
    ?.querySelector('.qs-item.active')
    ?.scrollIntoView({ block: 'nearest' })
})

function onKeydown(event: KeyboardEvent): void {
  if (event.key === 'Escape') {
    event.preventDefault()
    close()
    return
  }
  const total = results.value.length
  if (event.key === 'ArrowDown') {
    event.preventDefault()
    if (total) activeIdx.value = (activeIdx.value + 1) % total
  } else if (event.key === 'ArrowUp') {
    event.preventDefault()
    if (total) activeIdx.value = (activeIdx.value - 1 + total) % total
  } else if (event.key === 'Enter') {
    event.preventDefault()
    const item = results.value[activeIdx.value]
    if (item) runItem(item)
  }
}

/** 全局 Ctrl+K / Cmd+K 唤起（与 WorkspaceView 的快捷键注册表互为兜底）。 */
function onGlobalKeydown(event: KeyboardEvent): void {
  if (
    (event.ctrlKey || event.metaKey) &&
    !event.shiftKey &&
    !event.altKey &&
    event.key.toLowerCase() === 'k'
  ) {
    event.preventDefault()
    emit('update:open', true)
  }
}

onMounted(() => {
  window.addEventListener('keydown', onGlobalKeydown)
})
onBeforeUnmount(() => {
  window.removeEventListener('keydown', onGlobalKeydown)
  if (scenarioTimer) clearTimeout(scenarioTimer)
})
</script>

<template>
  <Teleport to="body">
    <div v-if="open" class="qs-backdrop" @mousedown.self="close">
      <div class="qs-panel" role="dialog" :aria-label="t('quicksearch.title')">
        <div class="qs-inputrow">
          <Icon name="search" :size="15" class="qs-glyph" />
          <input
            ref="inputEl"
            v-model="query"
            class="qs-input"
            type="text"
            :placeholder="t('quicksearch.placeholder')"
            spellcheck="false"
            role="combobox"
            :aria-expanded="results.length > 0"
            @keydown="onKeydown"
          />
        </div>
        <div v-if="searchError" class="qs-error">{{ searchError }}</div>
        <div v-else-if="scenarioLoading" class="qs-loading">{{ t('quicksearch.loading') }}</div>
        <div ref="listEl" class="qs-list" role="listbox">
          <template v-for="(item, idx) in results" :key="item.key">
            <div v-if="isGroupStart(idx)" class="qs-group">{{ GROUP_LABELS[item.group] }}</div>
            <button
              type="button"
              class="qs-item"
              :class="{ active: idx === activeIdx }"
              role="option"
              :aria-selected="idx === activeIdx"
              @mousemove="activeIdx = idx"
              @click="runItem(item)"
            >
              <span class="qs-item-glyph"><Icon :name="item.icon" :size="14" /></span>
              <span
                v-if="item.method"
                class="qs-method"
                :class="methodTextTone(item.method)"
              >{{ item.method }}</span>
              <span class="qs-title">{{ item.title }}</span>
              <span v-if="item.badge" class="qs-badge">{{ item.badge }}</span>
              <span v-if="item.subtitle" class="qs-sub">{{ item.subtitle }}</span>
            </button>
          </template>
          <div v-if="!results.length && !searchError" class="qs-empty">{{ t('quicksearch.empty') }}</div>
        </div>
        <div class="qs-foot">{{ t('quicksearch.hint') }}</div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.qs-backdrop {
  position: fixed;
  inset: 0;
  z-index: var(--z-overlay);
  background: var(--mask);
  display: flex;
  justify-content: center;
  align-items: flex-start;
  padding-top: 14vh;
}

.qs-panel {
  width: min(620px, calc(100vw - 48px));
  max-height: 68vh;
  display: flex;
  flex-direction: column;
  background: var(--bg-elevated);
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-xl);
  box-shadow: 0 25px 50px -12px rgb(0 0 0 / 0.5), var(--shadow-lg);
  overflow: hidden;
}

.qs-inputrow {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 12px 14px;
  border-bottom: 1px solid var(--border);
}

.qs-glyph {
  color: var(--text-3);
  flex: none;
}

.qs-input {
  flex: 1;
  min-width: 0;
  border: none;
  outline: none;
  background: transparent;
  color: var(--text-1);
  font-size: var(--fs-md);
}

.qs-input::placeholder {
  color: var(--text-3);
}

.qs-list {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 6px;
}

.qs-group {
  padding: 8px 10px 3px;
  font-size: var(--fs-xxs);
  font-weight: 600;
  color: var(--text-3);
}

.qs-item {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
  border: none;
  background: transparent;
  padding: 7px 10px;
  border-radius: var(--radius-md);
  cursor: pointer;
  text-align: left;
  color: var(--text-1);
}

.qs-item.active {
  background: var(--bg-hover);
}

.qs-item-glyph {
  flex: none;
  display: inline-flex;
  color: var(--text-3);
}

.qs-item.active .qs-item-glyph {
  color: var(--text-2);
}

.qs-method {
  flex: none;
  font-family: var(--font-mono);
  font-size: var(--fs-2xxs);
  font-weight: 700;
}

.qs-title {
  flex: none;
  max-width: 55%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: var(--fs-sm);
}

.qs-badge {
  flex: none;
  padding: 0 6px;
  border-radius: var(--radius-pill);
  background: var(--accent-tint);
  color: var(--accent);
  font-size: var(--fs-2xxs);
  line-height: 1.7;
  white-space: nowrap;
}

.qs-sub {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: var(--fs-xxs);
  color: var(--text-3);
  font-family: var(--font-mono);
}

.qs-empty {
  padding: 26px 0;
  text-align: center;
  font-size: var(--fs-xs);
  color: var(--text-3);
}

.qs-error {
  padding: 8px 14px;
  border-bottom: 1px solid var(--border);
  font-size: var(--fs-xs);
  color: var(--danger);
}

.qs-loading {
  padding: 8px 14px;
  border-bottom: 1px solid var(--border);
  font-size: var(--fs-xs);
  color: var(--text-3);
}

.qs-foot {
  padding: 7px 14px;
  border-top: 1px solid var(--border);
  font-size: var(--fs-xxs);
  color: var(--text-3);
}
</style>
