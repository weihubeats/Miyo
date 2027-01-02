<script setup lang="ts">
/**
 * ProjectListRow：项目列表行（开发者项目浏览器）。
 *
 * 列结构：项目名称｜描述｜API 数｜场景数｜更新时间｜更多操作。
 * 整行可点击进入项目；当前项目通过弱选中底色与前置圆点标识；
 * 更多操作在 hover / focus 时出现，键盘 Tab 仍可聚焦。
 */
import { computed } from 'vue'
import Icon from '@/components/ui/Icon.vue'
import IconButton from '@/components/ui/IconButton.vue'
import { useLocaleStore } from '@/stores/locale'
import type { Project, ProjectQualityStat } from '@/types/miyoApi.d'
import { timeAgo } from '@/domains/workspace/components/projectlist/projectlist/projectMeta'

const locale = useLocaleStore()
const t = locale.t

const props = defineProps<{
  project: Project
  count: number
  scenarioCount: number
  active: boolean
  /** 当前展开更多菜单的项目 id（父级持有，同时只开一个） */
  menuOpen: boolean
  /** 运行质量聚合（list_project_quality；未加载为 null） */
  quality?: ProjectQualityStat | null
}>()

/** 最近运行失败红点（场景或用例）。 */
const hasRecentFail = computed(() => {
  const q = props.quality
  return !!q && (q.scenario_last_fail > 0 || q.cases_failed > 0)
})

const failTitle = computed(() => {
  const q = props.quality
  if (!q) return ''
  return t('pcard.sceneFailDetail', { n: q.scenario_last_fail ?? 0, time: '' })
})

const emit = defineEmits<{
  open: []
  'toggle-menu': []
  rename: []
  duplicate: []
  delete: []
}>()
</script>

<template>
  <div
    class="proj-row"
    :class="{ active, 'menu-open': menuOpen }"
    :data-project-id="project.id"
    role="button"
    tabindex="0"
    :aria-label="project.name"
    :aria-current="active ? 'true' : undefined"
    @click="emit('open')"
    @keydown.enter.self.prevent="emit('open')"
    @keydown.space.self.prevent="emit('open')"
  >
    <span class="row-name-cell">
      <span
        v-if="active"
        class="row-active-dot"
        :title="t('pcard.statusActive')"
        aria-hidden="true"
      ></span>
      <span class="row-name" v-tooltip-overflow="project.name">{{ project.name }}</span>
      <span v-if="active" class="row-active-label">{{ t('pcard.statusActive') }}</span>
      <span v-if="hasRecentFail" class="row-fail-tag" :title="failTitle">
        {{ t('pcard.statusFailed') }}
      </span>
    </span>
    <span v-if="project.description" class="row-desc" v-tooltip-overflow="project.description">
      {{ project.description }}
    </span>
    <span v-else class="row-desc empty"></span>
    <span class="row-col row-api num" :title="t('pcard.apiCount', { n: count })">{{ count }}</span>
    <span class="row-col row-scenario num" :title="t('pcard.scenarioCount', { n: scenarioCount })">
      {{ scenarioCount }}
    </span>
    <span class="row-col row-time">{{ timeAgo(project.updated_at) }}</span>
    <div class="row-more" data-no-drag @click.stop>
      <IconButton
        name="more-horizontal"
        :size="15"
        :title="t('common.moreActions')"
        @click="emit('toggle-menu')"
      />
      <div v-if="menuOpen" class="more-menu" role="menu">
        <button class="menu-item" type="button" @click="emit('rename')">
          <Icon name="pencil" :size="13" /> {{ t('common.rename') }}
        </button>
        <button class="menu-item" type="button" @click="emit('duplicate')">
          <Icon name="copy" :size="13" /> {{ t('common.copyAction') }}
        </button>
        <button class="menu-item danger" type="button" @click="emit('delete')">
          <Icon name="trash" :size="13" /> {{ t('common.delete') }}
        </button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.proj-row {
  position: relative;
  display: grid;
  grid-template-columns: minmax(140px, 1.1fr) minmax(160px, 2fr) 64px 64px 84px 28px;
  align-items: center;
  gap: 14px;
  min-height: 44px;
  padding: 0 10px;
  border-bottom: 1px solid var(--border);
  background: transparent;
  cursor: pointer;
  transition:
    background var(--dur) var(--ease),
    box-shadow var(--dur) var(--ease);
}
.proj-row:last-child {
  border-bottom: none;
}
.proj-row:hover {
  background: var(--bg-hover);
}
.proj-row.active {
  background: var(--bg-selected);
  box-shadow: inset 2px 0 0 var(--accent);
}
.proj-row:focus-visible {
  outline: 2px solid var(--focus-ring);
  outline-offset: -2px;
}

.row-name-cell {
  display: flex;
  align-items: center;
  gap: 7px;
  min-width: 0;
}
.row-active-dot {
  width: 6px;
  height: 6px;
  flex-shrink: 0;
  border-radius: 50%;
  background: var(--accent);
}
.row-name {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: var(--fs-md);
  font-weight: 600;
  color: var(--text-1);
}
.row-desc {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: var(--fs-xs);
  color: var(--text-3);
}
.row-active-label {
  flex-shrink: 0;
  font-size: var(--fs-2xxs);
  font-weight: 600;
  color: var(--accent);
  white-space: nowrap;
}
.row-fail-tag {
  flex-shrink: 0;
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: var(--fs-2xxs);
  color: var(--danger);
  white-space: nowrap;
}
.row-fail-tag::before {
  content: '';
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: currentColor;
}

.row-col {
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
  color: var(--text-3);
  text-align: right;
  white-space: nowrap;
  font-variant-numeric: tabular-nums;
}
.row-time {
  overflow: hidden;
  text-overflow: ellipsis;
}

.row-more {
  position: relative;
  display: flex;
  justify-content: flex-end;
  opacity: 0;
  transition: opacity var(--dur) var(--ease);
}
.proj-row:hover .row-more,
.proj-row:focus-within .row-more,
.proj-row.menu-open .row-more {
  opacity: 1;
}
@media (hover: none) {
  .row-more {
    opacity: 1;
  }
}
.more-menu {
  position: absolute;
  top: 28px;
  right: 0;
  z-index: 10;
  min-width: 132px;
  padding: 4px;
  border-radius: var(--radius);
  border: 1px solid var(--border-strong);
  background: var(--bg-elevated);
  box-shadow: var(--shadow-lg);
  animation: menu-in 120ms var(--ease);
}
.menu-item {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
  height: 30px;
  padding: 0 10px;
  border: none;
  border-radius: var(--radius-sm);
  background: none;
  color: var(--text-1);
  font-size: var(--fs-xs);
  font-family: inherit;
  text-align: left;
  cursor: pointer;
  transition: background var(--dur) var(--ease);
}
.menu-item:hover {
  background: var(--bg-hover);
}
.menu-item.danger {
  color: var(--danger);
}
.menu-item.danger:hover {
  background: var(--danger-tint);
}
@keyframes menu-in {
  from {
    opacity: 0;
    transform: translateY(-3px) scale(0.98);
  }
  to {
    opacity: 1;
    transform: translateY(0) scale(1);
  }
}

@media (max-width: 1180px) {
  .proj-row {
    grid-template-columns: minmax(130px, 1.1fr) minmax(100px, 1.5fr) 56px 56px 76px 26px;
    gap: 10px;
  }
}
@media (max-width: 900px) {
  .proj-row {
    grid-template-columns: minmax(120px, 1fr) minmax(0, 1fr) 52px 26px;
    gap: 8px;
  }
  .row-scenario,
  .row-time {
    display: none;
  }
}
</style>
