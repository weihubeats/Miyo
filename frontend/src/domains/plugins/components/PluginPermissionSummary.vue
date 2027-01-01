<script setup lang="ts">
/**
 * 市场卡片权限摘要：默认只展示总数与高/中风险计数，按需展开完整清单。
 * 风险与名称全部来自 permissions.ts 的 lookupPermission（单一事实源）。
 */
import { computed, ref } from 'vue'
import Icon from '@/components/ui/Icon.vue'
import { useLocaleStore } from '@/stores/locale'
import { lookupPermission, type PermissionRisk } from '@/plugins/permissions'

const props = withDefaults(
  defineProps<{
    permissions: string[]
    /** 详情抽屉中默认展开完整列表。 */
    startExpanded?: boolean
  }>(),
  { startExpanded: false },
)

const t = useLocaleStore().t
const expanded = ref(props.startExpanded)

const items = computed(() =>
  props.permissions.map((id) => {
    const def = lookupPermission(id)
    const risk: PermissionRisk = def?.risk ?? 'low'
    return {
      id,
      risk,
      label: def ? t(def.labelKey) : t('plugins.permUnknown'),
      riskLabel: t(`plugins.marketRisk${risk.charAt(0).toUpperCase()}${risk.slice(1)}`),
    }
  }),
)

const highCount = computed(() => items.value.filter((p) => p.risk === 'high').length)
const mediumCount = computed(() => items.value.filter((p) => p.risk === 'medium').length)

const summary = computed(() => {
  const base = t('plugins.marketPermSummary', {
    total: props.permissions.length,
    high: highCount.value,
  })
  return mediumCount.value > 0
    ? `${base} · ${t('plugins.marketPermMedium', { count: mediumCount.value })}`
    : base
})
</script>

<template>
  <div class="pps">
    <div class="pps-head">
      <span class="pps-summary" :class="{ 'has-high': highCount > 0 }">{{ summary }}</span>
      <button
        class="pps-toggle"
        type="button"
        :aria-expanded="expanded"
        @click="expanded = !expanded"
      >
        {{ expanded ? t('plugins.marketHidePermissions') : t('plugins.marketViewPermissions') }}
        <Icon name="chevron-down" :size="12" class="pps-chevron" :class="{ open: expanded }" />
      </button>
    </div>

    <ul v-if="expanded" class="pps-list">
      <li v-for="p in items" :key="p.id" class="pps-item">
        <span class="pps-risk" :class="`risk-${p.risk}`">{{ p.riskLabel }}</span>
        <span class="pps-label">{{ p.label }}</span>
        <code class="pps-id">{{ p.id }}</code>
      </li>
    </ul>
  </div>
</template>

<style scoped>
.pps {
  margin-top: 10px;
}
.pps-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
}
.pps-summary {
  font-size: var(--fs-xs);
  color: var(--text-2);
}
.pps-summary.has-high {
  color: var(--text-1);
}
.pps-toggle {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 2px 0;
  border: none;
  background: none;
  color: var(--accent);
  font-family: inherit;
  font-size: var(--fs-xs);
  cursor: pointer;
}
.pps-toggle:hover {
  color: var(--accent-hover);
  text-decoration: underline;
}
.pps-chevron {
  transition: transform var(--dur) var(--ease);
}
.pps-chevron.open {
  transform: rotate(180deg);
}
.pps-list {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 6px 14px;
  margin: 10px 0 0;
  padding: 10px 12px;
  list-style: none;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-code);
}
.pps-item {
  display: flex;
  align-items: center;
  gap: 7px;
  min-width: 0;
  font-size: var(--fs-xs);
}
.pps-risk {
  flex: none;
  padding: 1px 6px;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  color: var(--text-3);
  font-size: var(--fs-2xxs);
  line-height: 1.5;
}
.pps-risk.risk-high {
  border-color: color-mix(in srgb, var(--danger) 50%, transparent);
  background: var(--danger-tint);
  color: var(--danger);
}
.pps-risk.risk-medium {
  border-color: color-mix(in srgb, var(--warning) 45%, transparent);
  background: var(--warning-tint);
  color: var(--warning);
}
.pps-label {
  min-width: 0;
  color: var(--text-2);
  overflow-wrap: anywhere;
}
.pps-id {
  margin-left: auto;
  min-width: 0;
  color: var(--text-3);
  font-family: var(--font-mono);
  font-size: var(--fs-2xxs);
  overflow-wrap: anywhere;
  text-align: right;
}
@media (max-width: 900px) {
  .pps-list {
    grid-template-columns: 1fr;
  }
}
</style>
