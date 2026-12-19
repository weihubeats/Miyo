<script setup lang="ts">
/**
 * JavaClassNode：方法浏览器项目树中的类节点（类名 + 包名高亮 + 懒加载方法）。
 *
 * 展开时才渲染 JavaClassMethodList（按需加载该类方法），未展开零 IPC。
 */
import { computed } from 'vue'
import Icon from '@/components/ui/Icon.vue'
import JavaClassMethodList from '@/domains/java-debug/components/JavaClassMethodList.vue'
import { useLocaleStore } from '@/stores/locale'
import { highlightParts, type MethodRef } from '@/domains/java-debug/utils/methodBrowser'
import type { JavaClassInfo } from '@/types/miyoApi.d'

const props = withDefaults(
  defineProps<{
    cls: JavaClassInfo
    query?: string
    expanded?: boolean
    active?: boolean
    connected: boolean
  }>(),
  { query: '', expanded: false, active: false },
)

const emit = defineEmits<{
  toggle: []
  select: []
  save: [ref: MethodRef]
}>()

const t = useLocaleStore().t

const nameParts = computed(() => highlightParts(props.cls.simple_name, props.query))
const pkgParts = computed(() => highlightParts(props.cls.package_name, props.query))
</script>

<template>
  <div class="jcn" :class="{ active }" data-testid="jmb-class-node">
    <div class="jcn-row">
      <button
        type="button"
        class="jcn-expand"
        :title="expanded ? t('java4.collapseClass') : t('java4.expandClass')"
        :aria-label="expanded ? t('java4.collapseClass') : t('java4.expandClass')"
        data-testid="jmb-class-toggle"
        @click="emit('toggle')"
      >
        <Icon :name="expanded ? 'chevron-down' : 'chevron-right'" :size="12" />
      </button>
      <button
        type="button"
        class="jcn-main"
        :title="cls.class_name"
        data-testid="jmb-class-open"
        @click="emit('select')"
      >
        <span class="jcn-name" data-testid="jmb-class-name">
          <template v-for="(part, i) in nameParts" :key="i">
            <span v-if="part.hit" class="jcn-hl" data-testid="jmb-highlight">{{ part.text }}</span>
            <template v-else>{{ part.text }}</template>
          </template>
        </span>
        <span class="jcn-pkg" data-testid="jmb-class-pkg">
          <template v-for="(part, i) in pkgParts" :key="i">
            <span v-if="part.hit" class="jcn-hl" data-testid="jmb-highlight">{{ part.text }}</span>
            <template v-else>{{ part.text }}</template>
          </template>
          <template v-if="cls.bean_name"> · {{ cls.bean_name }}</template>
        </span>
      </button>
    </div>
    <JavaClassMethodList
      v-if="expanded"
      :class-name="cls.class_name"
      :query="query"
      :connected="connected"
      @save="emit('save', $event)"
    />
  </div>
</template>

<style scoped>
.jcn {
  display: flex;
  flex-direction: column;
}
.jcn-row {
  display: flex;
  align-items: stretch;
  gap: 1px;
  border-radius: var(--radius-sm);
}
.jcn-row:hover {
  background: var(--bg-hover);
}
.jcn.active > .jcn-row {
  background: var(--bg-active, var(--bg-hover));
}
.jcn-expand {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 20px;
  flex-shrink: 0;
  border: none;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-3);
  cursor: pointer;
}
.jcn-expand:hover {
  color: var(--text-1);
  background: var(--bg-hover);
}
.jcn-main {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 1px;
  padding: 4px 6px 4px 2px;
  border: none;
  background: transparent;
  color: var(--text-1);
  text-align: left;
  cursor: pointer;
}
.jcn-name {
  max-width: 100%;
  font-size: var(--fs-xs);
  font-weight: 500;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.jcn-pkg {
  max-width: 100%;
  font-size: var(--fs-2xxs);
  color: var(--text-3);
  font-family: var(--font-mono, monospace);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.jcn-hl {
  border-radius: 2px;
  background: var(--accent-tint);
  color: var(--accent);
  font-weight: 700;
}
</style>
