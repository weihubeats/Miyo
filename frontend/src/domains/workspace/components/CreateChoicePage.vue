<script setup lang="ts">
/**
 * CreateChoicePage：「+」新建选择页——独立页面而非下拉弹层。
 * 内容区居中一张紧凑启动面板，列出可创建的入口；Esc 退出，
 * 选择动作由父级关闭页面并执行。
 */
import { computed, onBeforeUnmount, onMounted } from 'vue'
import { useLocaleStore } from '@/stores/locale'
import Icon from '@/components/ui/Icon.vue'
import type { CreateActionKey } from '@/domains/workspace/components/CreatePanel.vue'

const emit = defineEmits<{
  pick: [key: CreateActionKey]
  close: []
}>()

const locale = useLocaleStore()
const t = locale.t

/** 随语言刷新：常量数组必须包 computed（i18n 规范）。 */
const actions = computed(() => [
  {
    key: 'new-request' as const,
    label: t('workspace.newRequest'),
    desc: t('workspace.newRequestDesc'),
    icon: 'zap' as const,
    tone: 'blue',
  },
  {
    key: 'import-curl' as const,
    label: t('workspace.importCurl'),
    desc: t('workspace.importCurlDesc'),
    icon: 'terminal' as const,
    tone: 'green',
  },
])

function onDocKeydown(event: KeyboardEvent): void {
  if (event.key === 'Escape') emit('close')
}

onMounted(() => window.addEventListener('keydown', onDocKeydown))
onBeforeUnmount(() => window.removeEventListener('keydown', onDocKeydown))
</script>

<template>
  <div class="cc-page" role="menu" :aria-label="t('tabbar.newRequestHint')">
    <div class="cc-panel">
      <div class="cc-head">
        <h2 class="cc-title">{{ t('workspace.createChoiceTitle') }}</h2>
        <p class="cc-hint">{{ t('workspace.createChoiceHint') }}</p>
      </div>
      <div class="cc-list">
        <button
          v-for="a in actions"
          :key="a.key"
          type="button"
          class="cc-card"
          role="menuitem"
          @click="emit('pick', a.key)"
        >
          <span class="cc-icon" :class="`tone-${a.tone}`">
            <Icon :name="a.icon" :size="18" :stroke-width="1.75" />
          </span>
          <span class="cc-body">
            <span class="cc-label">{{ a.label }}</span>
            <span class="cc-desc">{{ a.desc }}</span>
          </span>
          <Icon name="chevron-right" :size="16" class="cc-arrow" />
        </button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.cc-page {
  flex: 1;
  min-height: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: var(--sp-4);
  overflow-y: auto;
  background: var(--bg-app);
}

.cc-panel {
  width: min(100%, 520px);
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
}

.cc-head {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.cc-title {
  margin: 0;
  font-size: var(--fs-lg);
  font-weight: 600;
  color: var(--text-1);
}

.cc-hint {
  margin: 0;
  font-size: var(--fs-xs);
  color: var(--text-3);
}

.cc-list {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}

.cc-card {
  display: flex;
  align-items: center;
  gap: var(--sp-3);
  width: 100%;
  padding: 12px 14px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-panel);
  color: var(--text-1);
  text-align: left;
  cursor: pointer;
  transition:
    border-color var(--dur) var(--ease),
    background var(--dur) var(--ease);
}
.cc-card:hover {
  border-color: var(--accent);
  background: var(--bg-elevated);
}
.cc-card:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

.cc-icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: none;
  width: 36px;
  height: 36px;
  border-radius: var(--radius-md);
}
.tone-blue {
  color: var(--info);
  background: color-mix(in srgb, var(--info) 14%, transparent);
}
.tone-green {
  color: var(--success);
  background: color-mix(in srgb, var(--success) 14%, transparent);
}

.cc-body {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.cc-label {
  font-size: var(--fs-md);
  font-weight: 600;
}

.cc-desc {
  font-size: var(--fs-xs);
  color: var(--text-3);
}

.cc-arrow {
  flex: none;
  color: var(--text-3);
}
</style>
