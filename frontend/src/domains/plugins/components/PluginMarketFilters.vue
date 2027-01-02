<script setup lang="ts">
/** 市场筛选区：搜索 / 索引信任 / 分类 / 结果统计。分类由市场索引动态生成。 */
import { computed } from 'vue'
import Icon from '@/components/ui/Icon.vue'
import SearchInput from '@/components/ui/SearchInput.vue'
import { useLocaleStore } from '@/stores/locale'

const props = defineProps<{
  query: string
  category: string
  categories: string[]
  totalCount: number
  resultCount: number
  trust: 'official' | 'unsigned'
}>()

const emit = defineEmits<{
  'update:query': [value: string]
  'update:category': [value: string]
  clear: []
}>()

const t = useLocaleStore().t

const filtersActive = computed(
  () => props.query.trim() !== '' || props.category !== 'all',
)

function categoryLabel(id: string): string {
  if (id === 'all') return t('plugins.marketAllCategories')
  const key = `plugins.category${id.charAt(0).toUpperCase()}${id.slice(1)}`
  const label = t(key)
  return label === key ? id : label
}

const trustLabel = computed(() =>
  props.trust === 'official'
    ? t('plugins.marketTrustOfficial')
    : t('plugins.marketTrustUnsigned'),
)
const trustHint = computed(() =>
  props.trust === 'official'
    ? t('plugins.marketTrustOfficialHint')
    : t('plugins.marketTrustUnsignedHint'),
)
</script>

<template>
  <div class="pmf">
    <div class="pmf-top">
      <SearchInput
        :model-value="query"
        size="md"
        class="pmf-search"
        :placeholder="t('plugins.marketSearch')"
        @update:model-value="emit('update:query', $event)"
      />
      <span class="pmf-trust" :class="{ official: trust === 'official' }" :title="trustHint">
        <Icon name="shield" :size="13" aria-hidden="true" />
        {{ trustLabel }}
      </span>
      <span class="pmf-count">{{ t('plugins.marketTotalCount', { count: totalCount }) }}</span>
    </div>

    <div class="pmf-bottom">
      <div class="pmf-cats" role="group" :aria-label="t('plugins.marketAllCategories')">
        <button
          v-for="c in categories"
          :key="c"
          class="pmf-chip"
          :class="{ active: category === c }"
          type="button"
          :aria-pressed="category === c"
          @click="emit('update:category', c)"
        >
          {{ categoryLabel(c) }}
        </button>
      </div>
      <div class="pmf-result">
        <span>{{ t('plugins.marketResults', { count: resultCount }) }}</span>
        <button v-if="filtersActive" class="pmf-clear" type="button" @click="emit('clear')">
          {{ t('plugins.marketClearFilters') }}
        </button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.pmf {
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding: 14px 16px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--bg-elevated);
}
.pmf-top {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
}
.pmf-search {
  flex: 1;
  min-width: 180px;
}
.pmf-trust {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  flex: none;
  height: 26px;
  padding: 0 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  background: var(--bg-hover);
  color: var(--text-3);
  font-size: var(--fs-2xxs);
  white-space: nowrap;
  cursor: help;
}
.pmf-trust.official {
  border-color: color-mix(in srgb, var(--success) 45%, transparent);
  background: var(--success-tint);
  color: var(--success);
}
.pmf-count {
  flex: none;
  color: var(--text-3);
  font-size: var(--fs-xs);
  white-space: nowrap;
}
.pmf-bottom {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
}
.pmf-cats {
  display: flex;
  align-items: center;
  gap: 4px;
  flex-wrap: wrap;
}
.pmf-chip {
  padding: 4px 10px;
  border: 1px solid transparent;
  border-radius: var(--radius-pill);
  background: transparent;
  color: var(--text-2);
  font-family: inherit;
  font-size: var(--fs-xs);
  line-height: 1.4;
  cursor: pointer;
  transition:
    background var(--dur) var(--ease),
    color var(--dur) var(--ease),
    border-color var(--dur) var(--ease);
}
.pmf-chip:hover {
  background: var(--bg-hover);
  color: var(--text-1);
}
.pmf-chip.active {
  border-color: color-mix(in srgb, var(--accent) 45%, transparent);
  background: var(--accent-tint);
  color: var(--accent);
  font-weight: 600;
}
.pmf-result {
  display: inline-flex;
  align-items: center;
  gap: 10px;
  color: var(--text-3);
  font-size: var(--fs-xs);
  white-space: nowrap;
}
.pmf-clear {
  padding: 0;
  border: none;
  background: none;
  color: var(--accent);
  font-family: inherit;
  font-size: var(--fs-xs);
  cursor: pointer;
}
.pmf-clear:hover {
  color: var(--accent-hover);
  text-decoration: underline;
}
@media (max-width: 900px) {
  .pmf-top {
    flex-wrap: wrap;
  }
  .pmf-search {
    flex-basis: 100%;
  }
  .pmf-trust {
    margin-right: auto;
  }
}
@media (max-width: 640px) {
  .pmf {
    padding: 12px;
  }
  .pmf-result {
    width: 100%;
    justify-content: space-between;
  }
}
</style>
