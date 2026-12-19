<script setup lang="ts">
/**
 * JavaMethodBrowser：左侧统一方法浏览器（最近使用 / 收藏方法 / 保存的方法 /
 * 项目类与方法）。
 *
 * 结构：
 * - 顶部：防抖搜索（类名 / 方法名 / 包名 / 完整签名 / 参数类型 / 注解）+ 四个分类页签；
 * - 最近使用 / 收藏方法：localStorage 持久化的方法快照，离线可看、可检索、可回填；
 * - 保存的方法：项目级已保存方法配置（支持打开编辑 / 删除配置 / 收藏）；
 *   保存模式（saved）下由父级通过 `#saved` 插槽注入完整目录树（保留拖拽与增删改）；
 * - 项目类与方法：项目 → 动态业务分组（Controller / Service / Consumer /
 *   Repository / Mapper / 其他业务类，按实际发现的数据生成，不强制包名结构）→
 *   类（懒加载方法）→ 方法行（名称 / 所属类 / 参数数量 / 返回类型 / 方法类型 /
 *   是否可执行 / 是否已收藏 / 注解）；
 * - 高级筛选开关：默认只看业务代码；打开后才请求并展示第三方依赖 / JDK /
 *   生成类 / 未识别分组（不靠前端包名前缀黑名单永久排除）。
 *
 * 性能：搜索 250ms 防抖；类列表沿用后端分页 + 滚动加载；类内方法首次展开才拉取
 * （store 缓存 + 在途去重）；类与方法列表均分块渲染；搜索态按需增量索引当前
 * 类列表的方法（上限受控）并缓存，结果按 method_id 去重。
 */
import { computed, onBeforeUnmount, reactive, ref, useSlots, watch } from 'vue'
import EmptyState from '@/components/ui/EmptyState.vue'
import Icon from '@/components/ui/Icon.vue'
import IconButton from '@/components/ui/IconButton.vue'
import SearchInput from '@/components/ui/SearchInput.vue'
import Spinner from '@/components/ui/Spinner.vue'
import { useToast } from '@/composables/useToast'
import JavaClassNode from '@/domains/java-debug/components/JavaClassNode.vue'
import JavaMethodRow from '@/domains/java-debug/components/JavaMethodRow.vue'
import { useJavaAssetsStore } from '@/domains/java-debug/stores/javaAssets'
import { useJavaAttachStore } from '@/domains/java-debug/stores/javaAttach'
import {
  BUSINESS_GROUP_LABEL_KEYS,
  dedupeMethodRefs,
  groupClassesForTree,
  LOW_LEVEL_CATEGORY_LABEL_KEYS,
  matchClass,
  matchMethodRef,
  refFromAgent,
  refFromSaved,
  type BrowserSection,
  type MethodMatch,
  type MethodRef,
} from '@/domains/java-debug/utils/methodBrowser'
import { useLocaleStore } from '@/stores/locale'
import type { JavaClassInfo, SavedJavaMethod } from '@/types/miyoApi.d'

const props = withDefaults(
  defineProps<{
    projectName?: string
    initialSection?: BrowserSection
  }>(),
  { projectName: '', initialSection: 'project' },
)

const emit = defineEmits<{
  openSaved: [id: string]
  deleteSaved: [method: SavedJavaMethod]
  saveMethod: [ref: MethodRef]
  goAttach: []
}>()

const store = useJavaAttachStore()
const assets = useJavaAssetsStore()
const toast = useToast()
const t = useLocaleStore().t
const slots = useSlots()

const section = ref<BrowserSection>(props.initialSection)
watch(
  () => props.initialSection,
  (next) => {
    if (next) section.value = next
  },
)

const showSavedSlot = computed(() => section.value === 'saved' && !!slots.saved)

// ---------- 搜索（防抖 250ms） ----------
const SEARCH_DEBOUNCE_MS = 250
const searchInput = ref('')
const query = ref('')
const searchActive = computed(() => query.value.trim().length > 0)
let debounceTimer: ReturnType<typeof setTimeout> | null = null
let queryToken = 0
let prefetchToken = 0
const indexingMethods = ref(false)

watch(searchInput, (value) => {
  if (debounceTimer) clearTimeout(debounceTimer)
  debounceTimer = setTimeout(() => {
    debounceTimer = null
    void applyQuery(value)
  }, SEARCH_DEBOUNCE_MS)
})

async function applyQuery(raw: string): Promise<void> {
  const next = raw.trim()
  const token = ++queryToken
  query.value = next
  if (!store.attached) {
    indexingMethods.value = false
    return
  }
  store.classSearch = next
  await store.loadClasses()
  if (token !== queryToken) return
  if (next) void prefetchForSearch()
  else {
    prefetchToken++
    indexingMethods.value = false
  }
}

/** 搜索态增量索引：对当前类列表中尚未缓存方法的类，受控并发预取（每轮上限 24 个类）。 */
const SEARCH_PREFETCH_LIMIT = 24
const PREFETCH_CONCURRENCY = 4

async function prefetchForSearch(): Promise<void> {
  const term = query.value.trim()
  if (!term || !store.attached) return
  const token = ++prefetchToken
  const candidates = store.classes
    .filter((cls) => !store.methodCache[cls.class_name])
    .slice(0, SEARCH_PREFETCH_LIMIT)
  if (candidates.length === 0) {
    indexingMethods.value = false
    return
  }
  indexingMethods.value = true
  let cursor = 0
  const worker = async (): Promise<void> => {
    while (cursor < candidates.length && token === prefetchToken) {
      const cls = candidates[cursor++]
      await store.loadClassMethods(cls.class_name)
    }
  }
  await Promise.all(Array.from({ length: PREFETCH_CONCURRENCY }, () => worker()))
  if (token === prefetchToken) indexingMethods.value = false
}

// ---------- 高级筛选 / 业务包配置 ----------
const advancedOpen = ref(false)

function toggleAdvanced(): void {
  advancedOpen.value = !advancedOpen.value
  store.includeDependencies = advancedOpen.value
  store.includeJdk = advancedOpen.value
  if (store.attached) void store.loadClasses()
}

const configOpen = ref(false)
const configDraft = ref('')

function openConfig(): void {
  configDraft.value = (store.businessPackages ?? []).join('\n')
  configOpen.value = true
}

async function saveConfig(): Promise<void> {
  const list = configDraft.value
    .split(/[\n,;]/)
    .map((v) => v.trim())
    .filter(Boolean)
  await store.saveBusinessPackages(list)
  configOpen.value = false
}

async function restoreDefaults(): Promise<void> {
  await store.restoreClassFilterDefaults()
  configOpen.value = false
}

// ---------- 项目树（动态业务分组 + 低优先分组） ----------
const tree = computed(() => groupClassesForTree(store.classes))

interface TreeGroupView {
  key: string
  labelKey: string
  items: JavaClassInfo[]
  low: boolean
}

const treeGroups = computed<TreeGroupView[]>(() => {
  const out: TreeGroupView[] = []
  for (const bucket of tree.value.business) {
    out.push({
      key: `biz:${bucket.group}`,
      labelKey: BUSINESS_GROUP_LABEL_KEYS[bucket.group],
      items: bucket.items,
      low: false,
    })
  }
  if (advancedOpen.value) {
    for (const bucket of tree.value.lowLevel) {
      out.push({
        key: `low:${bucket.category}`,
        labelKey: LOW_LEVEL_CATEGORY_LABEL_KEYS[bucket.category] ?? bucket.category,
        items: bucket.items,
        low: true,
      })
    }
  }
  return out
})

const groupCollapsed = ref<Record<string, boolean>>({})

function isGroupCollapsed(group: TreeGroupView): boolean {
  const explicit = groupCollapsed.value[group.key]
  if (explicit !== undefined) return explicit
  return group.low
}

function toggleGroup(group: TreeGroupView): void {
  groupCollapsed.value = { ...groupCollapsed.value, [group.key]: !isGroupCollapsed(group) }
}

// 类列表分块渲染（默认 40 个类 + 显示更多）
const CLASS_CHUNK = 40
const classChunks = reactive<Record<string, number>>({})

function visibleClassCount(key: string): number {
  return classChunks[key] ?? CLASS_CHUNK
}

function visibleClasses(key: string, items: JavaClassInfo[]): JavaClassInfo[] {
  return items.slice(0, visibleClassCount(key))
}

function showMoreClasses(key: string): void {
  classChunks[key] = visibleClassCount(key) + CLASS_CHUNK
}

// ---------- 类展开（懒加载方法） ----------
const expandedClasses = ref<Set<string>>(new Set())
const searchExpanded = ref<Set<string>>(new Set())

function toggleExpand(className: string): void {
  const next = new Set(expandedClasses.value)
  if (next.has(className)) {
    next.delete(className)
  } else {
    next.add(className)
    if (store.attached) void store.loadClassMethods(className)
  }
  expandedClasses.value = next
}

async function selectClassInTree(className: string): Promise<void> {
  const next = new Set(expandedClasses.value)
  next.add(className)
  expandedClasses.value = next
  if (store.attached) await store.selectClass(className)
}

function toggleSearchClass(className: string): void {
  const next = new Set(searchExpanded.value)
  if (next.has(className)) {
    next.delete(className)
  } else {
    next.add(className)
    if (store.attached) void store.loadClassMethods(className)
  }
  searchExpanded.value = next
}

async function selectClassInSearch(className: string): Promise<void> {
  const next = new Set(searchExpanded.value)
  next.add(className)
  searchExpanded.value = next
  if (store.attached) await store.selectClass(className)
}

// ---------- 搜索索引 / 结果 ----------
const classMap = computed(() => {
  const map = new Map<string, JavaClassInfo>()
  for (const cls of store.classes) map.set(cls.class_name, cls)
  return map
})

const indexedClassCount = computed(() => Object.keys(store.methodCache).length)
const indexedMethodCount = computed(() =>
  Object.values(store.methodCache).reduce((sum, list) => sum + list.length, 0),
)

const searchMethodMatches = computed<MethodMatch[]>(() => {
  const term = query.value.trim()
  if (!term) return []
  const pool: MethodRef[] = []
  for (const [className, methods] of Object.entries(store.methodCache)) {
    const cls = classMap.value.get(className) ?? null
    for (const method of methods) pool.push(refFromAgent(method, cls))
  }
  pool.push(...store.favoriteMethods, ...store.recentMethods)
  const matches: MethodMatch[] = []
  for (const ref of dedupeMethodRefs(pool)) {
    const match = matchMethodRef(ref, term)
    if (match) matches.push(match)
  }
  matches.sort(
    (a, b) => b.score - a.score || a.ref.methodName.localeCompare(b.ref.methodName),
  )
  return matches
})

const SEARCH_METHOD_CHUNK = 60
const searchMethodVisible = ref(SEARCH_METHOD_CHUNK)
const visibleSearchMethods = computed(() =>
  searchMethodMatches.value.slice(0, searchMethodVisible.value),
)
const searchMethodRemaining = computed(() =>
  Math.max(0, searchMethodMatches.value.length - visibleSearchMethods.value.length),
)

const searchSavedMatches = computed<Array<{ saved: SavedJavaMethod; ref: MethodRef }>>(() => {
  const term = query.value.trim()
  if (!term) return []
  const out: Array<{ saved: SavedJavaMethod; ref: MethodRef }> = []
  for (const saved of assets.methods) {
    const ref = refFromSaved(saved)
    if (matchMethodRef(ref, term)) out.push({ saved, ref })
  }
  return out
})

const searchClasses = computed<JavaClassInfo[]>(() => {
  const term = query.value.trim()
  if (!term) return []
  return store.classes.filter((cls) => matchClass(cls, term))
})

watch(query, () => {
  searchMethodVisible.value = SEARCH_METHOD_CHUNK
  searchExpanded.value = new Set()
})

// ---------- 最近 / 收藏 / 保存（非搜索态列表与搜索过滤共用） ----------
const recentMatches = computed<MethodMatch[]>(() => {
  const term = query.value.trim()
  const out: MethodMatch[] = []
  for (const ref of store.recentMethods) {
    const match = matchMethodRef(ref, term)
    if (match) out.push(match)
  }
  return out
})

const favoriteMatches = computed<MethodMatch[]>(() => {
  const term = query.value.trim()
  const out: MethodMatch[] = []
  for (const ref of store.favoriteMethods) {
    const match = matchMethodRef(ref, term)
    if (match) out.push(match)
  }
  return out
})

const savedList = computed<Array<{ saved: SavedJavaMethod; ref: MethodRef }>>(() => {
  const term = query.value.trim()
  const out: Array<{ saved: SavedJavaMethod; ref: MethodRef }> = []
  for (const saved of assets.methods) {
    const ref = refFromSaved(saved)
    if (matchMethodRef(ref, term)) out.push({ saved, ref })
  }
  return out
})

// ---------- 交互 ----------
function isActive(ref: MethodRef): boolean {
  return store.activeClassName === ref.className && store.activeMethodId === ref.methodId
}

async function openRef(ref: MethodRef): Promise<void> {
  if (!store.attached) {
    toast.warning(t('java4.notConnectedTitle'))
    return
  }
  const ok = await store.openMethod(ref)
  if (!ok) toast.warning(t('java4.openFailed'))
}

function toggleFav(ref: MethodRef): void {
  store.toggleFavoriteMethod(ref)
}

function removeRecent(ref: MethodRef): void {
  store.removeRecentMethod(ref.key)
}

function openSavedMethod(saved: SavedJavaMethod): void {
  emit('openSaved', saved.id)
}

function onBodyScroll(event: Event): void {
  if (section.value !== 'project' || !store.attached) return
  if (!store.classHasMore || store.classesLoadingMore) return
  const el = event.target as HTMLElement
  if (el.scrollHeight - el.scrollTop - el.clientHeight < 160) {
    void store.loadMoreClasses()
  }
}

function refreshClasses(): void {
  if (store.attached) void store.loadClasses()
}

onBeforeUnmount(() => {
  if (debounceTimer) clearTimeout(debounceTimer)
  debounceTimer = null
  prefetchToken++
  queryToken++
  if (store.classSearch) {
    store.classSearch = ''
    if (store.attached) void store.loadClasses()
  }
})
</script>

<template>
  <aside class="jmb" data-testid="java-method-browser">
    <div class="jmb-head">
      <SearchInput
        v-if="!showSavedSlot"
        :model-value="searchInput"
        class="jmb-search"
        :placeholder="t('java4.searchPlaceholder')"
        data-testid="jmb-search-input"
        @update:model-value="searchInput = $event"
      />
      <nav class="jmb-tabs" role="tablist">
        <button
          type="button"
          class="jmb-tab"
          :class="{ active: section === 'recent' }"
          role="tab"
          :aria-selected="section === 'recent'"
          data-testid="jmb-tab-recent"
          @click="section = 'recent'"
        >
          {{ t('java4.tabRecent') }}
          <span v-if="store.recentMethods.length > 0" class="jmb-tab-count">
            {{ store.recentMethods.length }}
          </span>
        </button>
        <button
          type="button"
          class="jmb-tab"
          :class="{ active: section === 'favorites' }"
          role="tab"
          :aria-selected="section === 'favorites'"
          data-testid="jmb-tab-favorites"
          @click="section = 'favorites'"
        >
          {{ t('java4.tabFavorites') }}
          <span v-if="store.favoriteMethods.length > 0" class="jmb-tab-count">
            {{ store.favoriteMethods.length }}
          </span>
        </button>
        <button
          type="button"
          class="jmb-tab"
          :class="{ active: section === 'saved' }"
          role="tab"
          :aria-selected="section === 'saved'"
          data-testid="jmb-tab-saved"
          @click="section = 'saved'"
        >
          {{ t('java4.tabSaved') }}
          <span v-if="assets.methods.length > 0" class="jmb-tab-count">
            {{ assets.methods.length }}
          </span>
        </button>
        <button
          type="button"
          class="jmb-tab"
          :class="{ active: section === 'project' }"
          role="tab"
          :aria-selected="section === 'project'"
          data-testid="jmb-tab-project"
          @click="section = 'project'"
        >
          {{ t('java4.tabProject') }}
        </button>
      </nav>
    </div>

    <div class="jmb-body" :class="{ 'has-slot': showSavedSlot }" @scroll="onBodyScroll">
      <!-- 保存模式：由父级注入完整目录树（保留拖拽 / 增删改） -->
      <slot v-if="showSavedSlot" name="saved" />

      <!-- 项目类与方法 -->
      <template v-else-if="section === 'project'">
        <EmptyState
          v-if="!store.attached"
          icon="plug"
          :title="t('java4.notConnectedTitle')"
          :description="t('java4.notConnectedDesc')"
          compact
        >
          <button
            type="button"
            class="miyo-btn miyo-btn-sm miyo-btn-primary"
            data-testid="jmb-go-connect"
            @click="emit('goAttach')"
          >
            {{ t('java4.goConnect') }}
          </button>
        </EmptyState>

        <template v-else>
          <div class="jmb-project-bar">
            <span class="jmb-project-label">{{ t('java4.currentProject') }}</span>
            <span class="jmb-project-name" :title="projectName">
              {{ projectName || t('java2.noProject') }}
            </span>
            <span class="jmb-project-count" data-testid="jmb-class-total">{{ store.classTotal }}</span>
            <IconButton
              name="refresh"
              :size="13"
              :title="t('java4.refreshClasses')"
              data-testid="jmb-refresh-classes"
              @click="refreshClasses"
            />
          </div>

          <div class="jmb-tools">
            <button
              type="button"
              class="jmb-adv-toggle"
              :class="{ on: advancedOpen }"
              :aria-pressed="advancedOpen"
              data-testid="jmb-advanced-toggle"
              @click="toggleAdvanced"
            >
              <Icon :name="advancedOpen ? 'chevron-down' : 'chevron-right'" :size="11" />
              <span>{{ t('java4.advancedToggle') }}</span>
            </button>
            <button
              type="button"
              class="jmb-config-btn"
              :title="t('java2.businessPackages')"
              :aria-label="t('java2.businessPackages')"
              data-testid="jmb-business-packages"
              @click="openConfig"
            >
              <Icon name="settings" :size="13" />
            </button>
          </div>
          <p v-if="advancedOpen" class="jmb-hint" data-testid="jmb-advanced-hint">
            {{ t('java4.advancedHint') }}
          </p>

          <!-- 搜索态：统一结果（方法 / 类 / 保存配置） -->
          <template v-if="searchActive">
            <p class="jmb-hint" data-testid="jmb-search-scope">
              {{
                indexingMethods
                  ? t('java4.indexingMethods')
                  : t('java4.searchScopeHint', {
                      classes: indexedClassCount,
                      methods: indexedMethodCount,
                    })
              }}
            </p>

            <section class="jmb-result-group" data-testid="jmb-search-methods">
              <h4 class="jmb-result-title">
                <span>{{ t('java4.searchResultsMethods') }}</span>
                <span class="jmb-result-count">{{ searchMethodMatches.length }}</span>
              </h4>
              <p v-if="searchMethodMatches.length === 0" class="jmb-empty-line">
                {{ t('java4.noMethodMatch') }}
              </p>
              <div v-else class="jmb-method-list">
                <JavaMethodRow
                  v-for="m in visibleSearchMethods"
                  :key="m.ref.key"
                  :method="m.ref"
                  :query="query"
                  :active="isActive(m.ref)"
                  :favorite="store.isFavoriteMethod(m.ref.key)"
                  :connected="store.attached"
                  @open="openRef(m.ref)"
                  @toggle-favorite="toggleFav(m.ref)"
                  @save="emit('saveMethod', $event)"
                />
              </div>
              <button
                v-if="searchMethodRemaining > 0"
                type="button"
                class="jmb-more"
                data-testid="jmb-show-more-search-methods"
                @click="searchMethodVisible += SEARCH_METHOD_CHUNK"
              >
                {{ t('java4.showMoreMethods', { count: searchMethodRemaining }) }}
              </button>
            </section>

            <section class="jmb-result-group" data-testid="jmb-search-classes">
              <h4 class="jmb-result-title">
                <span>{{ t('java4.searchResultsClasses') }}</span>
                <span class="jmb-result-count">{{ searchClasses.length }}</span>
              </h4>
              <p v-if="searchClasses.length === 0" class="jmb-empty-line">
                {{ t('java4.noClassMatch') }}
              </p>
              <div v-else class="jmb-class-list">
                <JavaClassNode
                  v-for="cls in searchClasses"
                  :key="cls.class_name"
                  :cls="cls"
                  :query="query"
                  :expanded="searchExpanded.has(cls.class_name)"
                  :active="store.activeClassName === cls.class_name"
                  :connected="store.attached"
                  @toggle="toggleSearchClass(cls.class_name)"
                  @select="selectClassInSearch(cls.class_name)"
                  @save="emit('saveMethod', $event)"
                />
              </div>
            </section>

            <section
              v-if="searchSavedMatches.length > 0"
              class="jmb-result-group"
              data-testid="jmb-search-saved"
            >
              <h4 class="jmb-result-title">
                <span>{{ t('java4.searchResultsSaved') }}</span>
                <span class="jmb-result-count">{{ searchSavedMatches.length }}</span>
              </h4>
              <div class="jmb-method-list">
                <JavaMethodRow
                  v-for="item in searchSavedMatches"
                  :key="'saved-' + item.saved.id"
                  :method="item.ref"
                  :query="query"
                  :favorite="store.isFavoriteMethod(item.ref.key)"
                  :connected="store.attached"
                  :show-save="false"
                  :show-remove="true"
                  :remove-title="t('java4.deleteConfig')"
                  @open="openSavedMethod(item.saved)"
                  @toggle-favorite="toggleFav(item.ref)"
                  @remove="emit('deleteSaved', item.saved)"
                />
              </div>
            </section>
          </template>

          <!-- 非搜索态：项目 → 动态业务分组 → 类 → 方法 -->
          <template v-else>
            <div v-if="store.classesLoading && store.classes.length === 0" class="jmb-loading">
              <Spinner :size="16" />
            </div>
            <EmptyState
              v-else-if="store.classes.length === 0"
              icon="package"
              :title="t('java4.classesEmptyTitle')"
              :description="t('java4.classesEmptyDesc')"
              compact
            />
            <template v-else>
              <section
                v-for="group in treeGroups"
                :key="group.key"
                class="jmb-group"
                :class="{ low: group.low }"
                :data-testid="`jmb-group-${group.key}`"
              >
                <button
                  type="button"
                  class="jmb-group-head"
                  :aria-expanded="!isGroupCollapsed(group)"
                  @click="toggleGroup(group)"
                >
                  <Icon
                    :name="isGroupCollapsed(group) ? 'chevron-right' : 'chevron-down'"
                    :size="12"
                  />
                  <span class="jmb-group-title">{{ t(group.labelKey) }}</span>
                  <span class="jmb-group-count">{{ group.items.length }}</span>
                </button>
                <div v-if="!isGroupCollapsed(group)" class="jmb-group-body">
                  <JavaClassNode
                    v-for="cls in visibleClasses(group.key, group.items)"
                    :key="cls.class_name"
                    :cls="cls"
                    :expanded="expandedClasses.has(cls.class_name)"
                    :active="store.activeClassName === cls.class_name"
                    :connected="store.attached"
                    @toggle="toggleExpand(cls.class_name)"
                    @select="selectClassInTree(cls.class_name)"
                    @save="emit('saveMethod', $event)"
                  />
                  <button
                    v-if="group.items.length > visibleClassCount(group.key)"
                    type="button"
                    class="jmb-more"
                    :data-testid="`jmb-show-more-${group.key}`"
                    @click="showMoreClasses(group.key)"
                  >
                    {{
                      t('java4.showMoreClasses', {
                        count: group.items.length - visibleClassCount(group.key),
                      })
                    }}
                  </button>
                </div>
              </section>
              <div v-if="store.classesLoadingMore" class="jmb-loading" data-testid="jmb-classes-loading-more">
                <Spinner :size="14" />
              </div>
            </template>
          </template>
        </template>
      </template>

      <!-- 最近使用 -->
      <template v-else-if="section === 'recent'">
        <EmptyState
          v-if="recentMatches.length === 0"
          icon="history"
          :title="t('java4.recentEmptyTitle')"
          :description="t('java4.recentEmptyDesc')"
          compact
        />
        <div v-else class="jmb-method-list" data-testid="jmb-recent-list">
          <JavaMethodRow
            v-for="m in recentMatches"
            :key="m.ref.key"
            :method="m.ref"
            :query="query"
            :active="isActive(m.ref)"
            :favorite="store.isFavoriteMethod(m.ref.key)"
            :connected="store.attached"
            :show-remove="true"
            :remove-title="t('java4.removeRecent')"
            @open="openRef(m.ref)"
            @toggle-favorite="toggleFav(m.ref)"
            @save="emit('saveMethod', $event)"
            @remove="removeRecent(m.ref)"
          />
        </div>
      </template>

      <!-- 收藏方法 -->
      <template v-else-if="section === 'favorites'">
        <EmptyState
          v-if="favoriteMatches.length === 0"
          icon="star"
          :title="t('java4.favoritesEmptyTitle')"
          :description="t('java4.favoritesEmptyDesc')"
          compact
        />
        <div v-else class="jmb-method-list" data-testid="jmb-favorites-list">
          <JavaMethodRow
            v-for="m in favoriteMatches"
            :key="m.ref.key"
            :method="m.ref"
            :query="query"
            :active="isActive(m.ref)"
            :favorite="true"
            :connected="store.attached"
            @open="openRef(m.ref)"
            @toggle-favorite="toggleFav(m.ref)"
            @save="emit('saveMethod', $event)"
          />
        </div>
      </template>

      <!-- 保存的方法（attach 模式内置列表；saved 模式走 #saved 插槽） -->
      <template v-else>
        <EmptyState
          v-if="savedList.length === 0"
          icon="save"
          :title="t('java4.savedEmptyTitle')"
          :description="t('java4.savedEmptyDesc')"
          compact
        />
        <div v-else class="jmb-method-list" data-testid="jmb-saved-list">
          <JavaMethodRow
            v-for="item in savedList"
            :key="'saved-' + item.saved.id"
            :method="item.ref"
            :query="query"
            :favorite="store.isFavoriteMethod(item.ref.key)"
            :connected="store.attached"
            :show-save="false"
            :show-remove="true"
            :remove-title="t('java4.deleteConfig')"
            @open="openSavedMethod(item.saved)"
            @toggle-favorite="toggleFav(item.ref)"
            @remove="emit('deleteSaved', item.saved)"
          />
        </div>
      </template>
    </div>

    <!-- 业务包前缀配置（分类弱证据；持久化） -->
    <div v-if="configOpen" class="jmb-config" data-testid="jmb-business-packages-panel">
      <h3 class="jmb-config-title">{{ t('java2.businessPackages') }}</h3>
      <p class="jmb-config-desc">{{ t('java2.businessPackagesDesc') }}</p>
      <textarea
        v-model="configDraft"
        class="jmb-config-input"
        rows="4"
        :placeholder="t('java2.businessPackagesPlaceholder')"
      />
      <div class="jmb-config-actions">
        <button type="button" class="jmb-config-action" @click="restoreDefaults">
          {{ t('java2.restoreDefaults') }}
        </button>
        <button type="button" class="jmb-config-action" @click="configOpen = false">
          {{ t('java2.cancel') }}
        </button>
        <button
          type="button"
          class="jmb-config-action primary"
          data-testid="jmb-business-packages-save"
          @click="saveConfig"
        >
          {{ t('java2.save') }}
        </button>
      </div>
    </div>
  </aside>
</template>

<style scoped>
.jmb {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  border-right: 1px solid var(--border);
}
.jmb-head {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 8px 8px 0;
  border-bottom: 1px solid var(--border);
  flex-shrink: 0;
}
.jmb-search {
  width: 100%;
}
.jmb-tabs {
  display: flex;
  align-items: stretch;
  gap: 1px;
  overflow-x: auto;
  scrollbar-width: none;
}
.jmb-tab {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  padding: 5px 6px;
  border: none;
  border-bottom: 2px solid transparent;
  background: transparent;
  color: var(--text-2);
  font-size: var(--fs-xxs);
  white-space: nowrap;
  cursor: pointer;
}
.jmb-tab:hover {
  color: var(--text-1);
  background: var(--bg-hover);
}
.jmb-tab.active {
  color: var(--text-1);
  font-weight: 600;
  border-bottom-color: var(--accent);
}
.jmb-tab-count {
  padding: 0 4px;
  border-radius: var(--radius-pill);
  background: var(--bg-hover);
  color: var(--text-3);
  font-size: var(--fs-2xxs);
  font-weight: 400;
}
.jmb-body {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 6px;
}
.jmb-body.has-slot {
  overflow: hidden;
  padding: 0;
}
.jmb-body.has-slot > :deep(*) {
  flex: 1;
  min-height: 0;
}
.jmb-project-bar {
  display: flex;
  align-items: center;
  gap: 5px;
  padding: 2px 2px 4px;
  min-width: 0;
}
.jmb-project-label {
  font-size: var(--fs-2xxs);
  color: var(--text-3);
  text-transform: uppercase;
  letter-spacing: 0.04em;
  flex-shrink: 0;
}
.jmb-project-name {
  flex: 1;
  min-width: 0;
  font-size: var(--fs-xs);
  font-weight: 600;
  color: var(--text-1);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.jmb-project-count {
  flex-shrink: 0;
  padding: 0 5px;
  border-radius: var(--radius-pill);
  background: var(--bg-hover);
  color: var(--text-3);
  font-size: var(--fs-2xxs);
}
.jmb-tools {
  display: flex;
  align-items: center;
  gap: 4px;
}
.jmb-adv-toggle {
  flex: 1;
  min-width: 0;
  display: inline-flex;
  align-items: center;
  gap: 3px;
  padding: 3px 6px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-3);
  font-size: var(--fs-2xxs);
  text-align: left;
  cursor: pointer;
}
.jmb-adv-toggle:hover {
  color: var(--text-1);
  background: var(--bg-hover);
}
.jmb-adv-toggle.on {
  border-color: var(--accent);
  color: var(--accent);
  background: var(--accent-tint);
}
.jmb-config-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 24px;
  height: 22px;
  flex-shrink: 0;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-3);
  cursor: pointer;
}
.jmb-config-btn:hover {
  color: var(--primary);
  background: var(--bg-hover);
}
.jmb-hint {
  margin: 0;
  padding: 0 2px;
  font-size: var(--fs-2xxs);
  color: var(--text-3);
  line-height: 1.5;
}
.jmb-loading {
  display: flex;
  justify-content: center;
  padding: 18px;
}
.jmb-group {
  display: flex;
  flex-direction: column;
  margin-bottom: 2px;
}
.jmb-group-head {
  display: flex;
  align-items: center;
  gap: 4px;
  width: 100%;
  padding: 4px 5px;
  border: none;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-2);
  font-size: var(--fs-xxs);
  font-weight: 600;
  text-align: left;
  cursor: pointer;
}
.jmb-group-head:hover {
  background: var(--bg-hover);
}
.jmb-group.low > .jmb-group-head {
  color: var(--text-3);
}
.jmb-group-title {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.jmb-group-count {
  color: var(--text-3);
  font-weight: 400;
  font-size: var(--fs-2xxs);
}
.jmb-group-body {
  display: flex;
  flex-direction: column;
  gap: 1px;
  padding-left: 8px;
}
.jmb-class-list {
  display: flex;
  flex-direction: column;
  gap: 1px;
}
.jmb-method-list {
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.jmb-result-group {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 4px 0 6px;
  border-bottom: 1px solid var(--border);
}
.jmb-result-title {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  margin: 0;
  padding: 0 2px;
  font-size: var(--fs-xxs);
  font-weight: 600;
  color: var(--text-2);
}
.jmb-result-count {
  font-size: var(--fs-2xxs);
  font-weight: 400;
  color: var(--text-3);
}
.jmb-empty-line {
  margin: 0;
  padding: 4px 2px;
  font-size: var(--fs-2xxs);
  color: var(--text-3);
}
.jmb-more {
  align-self: flex-start;
  margin: 3px 2px 0;
  padding: 2px 6px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-2);
  font-size: var(--fs-2xxs);
  cursor: pointer;
}
.jmb-more:hover {
  background: var(--bg-hover);
  color: var(--text-1);
}
.jmb-config {
  border-top: 1px solid var(--border);
  padding: 8px 10px 10px;
  display: flex;
  flex-direction: column;
  gap: 6px;
  flex-shrink: 0;
}
.jmb-config-title {
  margin: 0;
  font-size: var(--fs-xs);
  font-weight: 600;
  color: var(--text-1);
}
.jmb-config-desc {
  margin: 0;
  font-size: var(--fs-2xxs);
  color: var(--text-3);
  line-height: 1.5;
}
.jmb-config-input {
  width: 100%;
  padding: 4px 6px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  color: var(--text-1);
  font-size: var(--fs-xxs);
  font-family: var(--font-mono, monospace);
  resize: vertical;
}
.jmb-config-actions {
  display: flex;
  justify-content: flex-end;
  gap: 6px;
}
.jmb-config-action {
  padding: 3px 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-2);
  font-size: var(--fs-2xxs);
  cursor: pointer;
}
.jmb-config-action.primary {
  border-color: var(--primary);
  color: var(--primary);
}
.jmb-config-action:hover {
  background: var(--bg-hover);
}
</style>
