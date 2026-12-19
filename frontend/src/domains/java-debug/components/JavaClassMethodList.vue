<script setup lang="ts">
/**
 * JavaClassMethodList：展开某个类时的方法列表（懒加载 + 缓存 + 分块渲染）。
 *
 * - 首次展开才向 Agent 拉取该类方法（store.loadClassMethods 缓存 + 在途去重）；
 * - 方法过多时分块渲染（默认 30 条 + 显示更多），不一次性渲染全部；
 * - 搜索态下只保留命中查询的方法并高亮（方法名 / 类名 / 签名 / 参数 / 注解）；
 * - 单类支持「刷新」强制重取（增量刷新，不影响其他类的缓存）。
 */
import { computed, onMounted, ref, watch } from 'vue'
import Icon from '@/components/ui/Icon.vue'
import Spinner from '@/components/ui/Spinner.vue'
import JavaMethodRow from '@/domains/java-debug/components/JavaMethodRow.vue'
import { useJavaAttachStore } from '@/domains/java-debug/stores/javaAttach'
import { useLocaleStore } from '@/stores/locale'
import {
  matchMethodRef,
  refFromAgent,
  type MethodMatch,
  type MethodRef,
} from '@/domains/java-debug/utils/methodBrowser'

const props = withDefaults(
  defineProps<{
    className: string
    query?: string
    connected: boolean
    initialVisible?: number
  }>(),
  { query: '', initialVisible: 30 },
)

const emit = defineEmits<{
  save: [ref: MethodRef]
}>()

const store = useJavaAttachStore()
const t = useLocaleStore().t

const visibleCount = ref(props.initialVisible)

watch(
  [() => props.className, () => props.query],
  () => {
    visibleCount.value = props.initialVisible
  },
)

function ensureLoaded(): void {
  if (!props.className || !props.connected) return
  if (store.methodCache[props.className]) return
  void store.loadClassMethods(props.className)
}

onMounted(ensureLoaded)
watch(() => props.className, ensureLoaded)

const loading = computed(() => !!store.methodLoadingKeys[props.className])
const rawMethods = computed(() => store.methodCache[props.className] ?? [])
const cls = computed(
  () => store.classes.find((c) => c.class_name === props.className) ?? null,
)

const matches = computed<MethodMatch[]>(() => {
  const term = props.query.trim()
  const out: MethodMatch[] = []
  for (const method of rawMethods.value) {
    const ref = refFromAgent(method, cls.value)
    const match = matchMethodRef(ref, term)
    if (match) out.push(match)
  }
  if (term) {
    out.sort(
      (a, b) => b.score - a.score || a.ref.methodName.localeCompare(b.ref.methodName),
    )
  }
  return out
})

const visible = computed(() => matches.value.slice(0, visibleCount.value))
const remaining = computed(() => Math.max(0, matches.value.length - visible.value.length))

function showMore(): void {
  visibleCount.value += props.initialVisible
}

function isActive(ref: MethodRef): boolean {
  return store.activeClassName === props.className && store.activeMethodId === ref.methodId
}

async function open(ref: MethodRef): Promise<void> {
  await store.openMethod(ref)
}

function toggleFavorite(ref: MethodRef): void {
  store.toggleFavoriteMethod(ref)
}

function refresh(): void {
  if (!props.connected) return
  void store.loadClassMethods(props.className, true)
}
</script>

<template>
  <div class="jcml" data-testid="jmb-class-methods">
    <div class="jcml-head">
      <span class="jcml-count">
        {{ t('java4.methodsCount', { count: matches.length }) }}
      </span>
      <button
        type="button"
        class="jcml-refresh"
        :title="t('java4.refreshClassMethods')"
        :aria-label="t('java4.refreshClassMethods')"
        :disabled="!connected || loading"
        data-testid="jmb-refresh-class-methods"
        @click.stop="refresh"
      >
        <Icon name="refresh" :size="11" />
      </button>
    </div>

    <div v-if="loading && rawMethods.length === 0" class="jcml-state" data-testid="jmb-methods-loading">
      <Spinner :size="13" />
      <span>{{ t('java4.loadingMethods') }}</span>
    </div>
    <p v-else-if="matches.length === 0" class="jcml-state" data-testid="jmb-methods-empty">
      {{ query.trim() ? t('java4.noMethodMatch') : t('java4.noMethods') }}
    </p>
    <template v-else>
      <div class="jcml-list">
        <JavaMethodRow
          v-for="m in visible"
          :key="m.ref.key"
          :method="m.ref"
          :query="query"
          :active="isActive(m.ref)"
          :favorite="store.isFavoriteMethod(m.ref.key)"
          :connected="connected"
          @open="open(m.ref)"
          @toggle-favorite="toggleFavorite(m.ref)"
          @save="emit('save', m.ref)"
        />
      </div>
      <button
        v-if="remaining > 0"
        type="button"
        class="jcml-more"
        data-testid="jmb-show-more-methods"
        @click="showMore"
      >
        {{ t('java4.showMoreMethods', { count: remaining }) }}
      </button>
    </template>
  </div>
</template>

<style scoped>
.jcml {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 2px 0 4px 14px;
  border-left: 1px solid var(--border);
  margin-left: 10px;
}
.jcml-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  padding: 2px 4px 2px 2px;
}
.jcml-count {
  font-size: var(--fs-2xxs);
  color: var(--text-3);
}
.jcml-refresh {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 18px;
  height: 18px;
  border: none;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-3);
  cursor: pointer;
}
.jcml-refresh:hover:not(:disabled) {
  background: var(--bg-hover);
  color: var(--text-1);
}
.jcml-refresh:disabled {
  opacity: 0.4;
  cursor: not-allowed;
}
.jcml-state {
  display: flex;
  align-items: center;
  gap: 6px;
  margin: 0;
  padding: 4px 6px;
  font-size: var(--fs-2xxs);
  color: var(--text-3);
}
.jcml-list {
  display: flex;
  flex-direction: column;
  gap: 1px;
}
.jcml-more {
  align-self: flex-start;
  margin: 2px 4px 0;
  padding: 2px 6px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-2);
  font-size: var(--fs-2xxs);
  cursor: pointer;
}
.jcml-more:hover {
  background: var(--bg-hover);
  color: var(--text-1);
}
</style>
