<script setup lang="ts">
/**
 * ProjectListRow：项目列表行（列表模式）。
 *
 * 适合项目较多时的紧凑视图：中性缩写 + 名称 + 一行描述 + API 数 / 场景数 /
 * 更新时间 + 行尾更多操作。整行可点击进入项目，团队归属由外层分组头呈现。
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
  /** 请求历史成功 / 失败数（list_project_stats；无记录 0） */
  okCount?: number
  failCount?: number
  /** 运行质量聚合（list_project_quality；未加载为 null） */
  quality?: ProjectQualityStat | null
}>()

/** 最近运行失败红点（场景或用例）。 */
const hasRecentFail = computed(() => {
  const q = props.quality
  return !!q && (q.scenario_last_fail > 0 || q.cases_failed > 0)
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
    :data-project-id="project.id"
    role="button"
    tabindex="0"
    :aria-label="project.name"
    @click="emit('open')"
    @keydown.enter.prevent="emit('open')"
    @keydown.space.prevent="emit('open')"
  >
    <div class="row-name-wrap">
      <span class="row-name" v-tooltip-overflow="project.name">{{ project.name }}</span>
      <span v-if="project.description" class="row-desc">{{ project.description }}</span>
      <span v-if="active" class="row-status">
        <span class="status-dot" aria-hidden="true"></span>
        {{ t('pcard.statusActive') }}
      </span>
      <span
        v-else-if="hasRecentFail"
        class="row-faildot"
        :title="t('pcard.sceneFailDetail', { n: quality?.scenario_last_fail ?? 0, time: '' })"
        aria-hidden="true"
      ></span>
    </div>
    <span class="row-col row-metric" :title="t('pcard.apiCount', { n: count })">
      {{ t('pcard.apiCount', { n: count }) }}
    </span>
    <span class="row-col row-metric row-scenario" :title="t('pcard.scenarioCount', { n: scenarioCount })">
      {{ t('pcard.scenarioCount', { n: scenarioCount }) }}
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
  display: grid;
  grid-template-columns: minmax(0, 1fr) 70px 70px 76px 28px;
  align-items: center;
  gap: 10px;
  min-height: 36px;
  padding: 5px 10px;
  border-bottom: 1px solid var(--border);
  background: transparent;
  cursor: pointer;
  transition: background var(--dur) var(--ease);
}
.proj-row:last-child {
  border-bottom: none;
}
.proj-row:hover {
  background: var(--bg-hover);
}
.proj-row:focus-visible {
  outline: 2px solid var(--focus-ring);
  outline-offset: -2px;
}

.row-name-wrap {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}
.row-name {
  flex: 0 0 auto;
  max-width: 34%;
  min-width: 0;
  font-size: var(--fs-sm);
  font-weight: 600;
  color: var(--text-1);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.row-desc {
  flex: 1 1 auto;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: var(--fs-xxs);
  color: var(--text-3);
}
.row-status {
  flex-shrink: 0;
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: var(--fs-xxs);
  font-weight: 500;
  color: var(--accent);
  white-space: nowrap;
}
.row-status .status-dot {
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: currentColor;
}
.row-faildot {
  flex-shrink: 0;
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--danger);
}

.row-col {
  font-family: var(--font-mono);
  font-size: var(--fs-xxs);
  color: var(--text-3);
  text-align: right;
  white-space: nowrap;
}
.row-metric {
  font-variant-numeric: tabular-nums;
  overflow: hidden;
  text-overflow: ellipsis;
}
.row-time {
  overflow: hidden;
  text-overflow: ellipsis;
}

.row-more {
  position: relative;
  display: flex;
  justify-content: flex-end;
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

@media (max-width: 1120px) {
  .proj-row {
    grid-template-columns: minmax(0, 1fr) 64px 64px 28px;
  }
  .row-time {
    display: none;
  }
}
@media (max-width: 900px) {
  .row-desc {
    display: none;
  }
  .proj-row {
    grid-template-columns: minmax(0, 1fr) 64px 28px;
  }
  .row-scenario {
    display: none;
  }
}
</style>
