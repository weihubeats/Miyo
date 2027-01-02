<script setup lang="ts">
/**
 * ProjectCard：项目卡片（网格浏览模式）。
 *
 * 名称 / 可截断描述 / 最近接口 / API 与场景计数。整卡可点击进入项目，
 * 当前项目与失败状态以轻量文字标识；⋯ 菜单悬停或聚焦时出现。
 */
import { computed } from 'vue'
import Icon from '@/components/ui/Icon.vue'
import type { IconName } from '@/components/ui/Icon.vue'
import IconButton from '@/components/ui/IconButton.vue'
import { useLocaleStore } from '@/stores/locale'
import type { Project, ProjectQualityStat } from '@/types/miyoApi.d'
import type { LatestEndpoint } from '@/utils/projectStats'
import { timeAgo } from '@/domains/workspace/components/projectlist/projectlist/projectMeta'

const locale = useLocaleStore()
const t = locale.t

const props = defineProps<{
  project: Project
  count: number
  /** 场景数（list_project_stats 后发字段，缺省按 0） */
  scenarioCount: number
  active: boolean
  /** 当前展开更多菜单的卡片 id（父级持有，保证同时只开一个） */
  menuOpen: boolean
  /** 手动排序模式下显示拖拽手柄 */
  draggable: boolean
  /** 运行质量聚合（list_project_quality；未加载为 null） */
  quality?: ProjectQualityStat | null
  /** 最近更新的接口（list_project_stats.latest_method/latest_path） */
  latest?: LatestEndpoint | null
}>()

const CARD_ICONS: IconName[] = ['folder', 'terminal', 'globe', 'code', 'server', 'beaker', 'zap', 'plug']
const seed = computed(() => {
  let h = 0
  for (const ch of props.project.id || props.project.name) h = (h * 31 + ch.charCodeAt(0)) >>> 0
  return h
})
const toneClass = computed(() => `tone-${seed.value % 5}`)
const iconName = computed<IconName>(() => CARD_ICONS[seed.value % CARD_ICONS.length]!)

/** 最近运行存在失败（场景或用例）：卡片头红点提示。 */
const hasRecentFail = computed(() => {
  const q = props.quality
  return !!q && (q.scenario_last_fail > 0 || q.cases_failed > 0)
})
const recentFailTitle = computed(() => {
  const q = props.quality
  if (!q) return ''
  const parts: string[] = []
  if (q.scenario_last_fail > 0) {
    parts.push(
      t('pcard.sceneFailDetail', {
        n: q.scenario_last_fail,
        time: q.scenario_last_failed_at ? timeAgo(q.scenario_last_failed_at) : '',
      }),
    )
  }
  if (q.cases_failed > 0) {
    parts.push(
      t('pcard.caseFailDetail', {
        n: q.cases_failed,
        time: q.case_last_failed_at ? timeAgo(q.case_last_failed_at) : '',
      }),
    )
  }
  return parts.join('\n')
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
    class="proj-card"
    :class="{ active }"
    :data-project-id="project.id"
    role="button"
    tabindex="0"
    :aria-label="project.name"
    :aria-current="active ? 'true' : undefined"
    :title="t('pcard.updatedAt', { time: timeAgo(project.updated_at) })"
    @click="emit('open')"
    @keydown.enter.self.prevent="emit('open')"
    @keydown.space.self.prevent="emit('open')"
  >
    <span v-if="draggable" class="dnd-handle" :title="t('pcard.dragHint')" @click.stop>
      <svg width="10" height="14" viewBox="0 0 10 14" fill="currentColor" aria-hidden="true">
        <circle cx="2" cy="2" r="1.3" />
        <circle cx="8" cy="2" r="1.3" />
        <circle cx="2" cy="7" r="1.3" />
        <circle cx="8" cy="7" r="1.3" />
        <circle cx="2" cy="12" r="1.3" />
        <circle cx="8" cy="12" r="1.3" />
      </svg>
    </span>

    <div class="proj-head">
      <span class="proj-icon" :class="toneClass" aria-hidden="true">
        <Icon :name="iconName" :size="18" />
      </span>
      <div class="proj-head-main">
        <div class="proj-title-row">
          <span class="proj-title" v-tooltip-overflow="project.name">{{ project.name }}</span>
          <span v-if="latest" class="proj-tag">{{ latest.method }}</span>
        </div>
        <div v-if="active || hasRecentFail" class="proj-status">
          <span v-if="active" class="proj-active-label">{{ t('pcard.statusActive') }}</span>
          <span v-if="hasRecentFail" class="proj-fail-tag" :title="recentFailTitle">
            {{ t('pcard.statusFailed') }}
          </span>
        </div>
      </div>
    </div>

    <p v-if="project.description" class="proj-desc" v-tooltip-overflow="project.description">
      {{ project.description }}
    </p>
    <p v-else class="proj-desc empty"></p>

    <div
      class="proj-endpoint"
      :class="{ 'is-empty': !latest }"
      :title="latest ? `${latest.method} ${latest.path}` : t('pcard.noEndpoint')"
    >
      <Icon name="globe" :size="12" />
      <span v-if="latest" class="proj-endpoint-path">{{ latest.path }}</span>
      <span v-else class="proj-endpoint-empty">{{ t('pcard.noEndpoint') }}</span>
    </div>

    <div v-if="count > 0 || scenarioCount > 0" class="proj-foot">
      <div class="proj-meta">
        <span v-if="count > 0" class="proj-metric" :title="t('pcard.apiCount', { n: count })">
          <b class="num">{{ count }}</b> {{ t('projectlist.statApisShort') }}
        </span>
        <span
          v-if="scenarioCount > 0"
          class="proj-metric"
          :title="t('pcard.scenarioCount', { n: scenarioCount })"
        >
          <b class="num">{{ scenarioCount }}</b> {{ t('projectlist.statScenariosShort') }}
        </span>
      </div>
    </div>

    <div class="proj-side" data-no-drag>
      <div class="proj-more" @click.stop>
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
  </div>
</template>

<style scoped>
.proj-card {
  position: relative;
  display: flex;
  flex-direction: column;
  gap: 10px;
  min-width: 0;
  height: 100%;
  padding: 14px;
  border-radius: var(--radius-lg);
  border: 1px solid var(--border);
  background: var(--bg-card);
  box-shadow: none;
  cursor: pointer;
  transition:
    border-color var(--dur) var(--ease),
    background var(--dur) var(--ease);
}
.proj-card:hover {
  border-color: var(--border-strong);
  background: var(--bg-panel);
}
.proj-card.active {
  border-color: color-mix(in srgb, var(--accent) 46%, var(--border));
  background: color-mix(in srgb, var(--accent) 4%, var(--bg-card));
}
.proj-card:focus-visible {
  border-color: var(--accent);
  outline: 2px solid var(--focus-ring);
  outline-offset: 1px;
}
.proj-card.sortable-chosen,
.proj-card.sortable-ghost {
  transform: none;
}

/* ---- 头部：图标 + 名称 / 方法标签 ---- */
.proj-head {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  min-width: 0;
  padding-right: 24px;
}
.proj-icon {
  width: 34px;
  height: 34px;
  flex-shrink: 0;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border-radius: var(--radius-md);
  background: var(--bg-hover);
  color: var(--text-2);
}
.proj-icon.tone-0 {
  color: var(--accent);
  background: var(--accent-tint);
}
.proj-icon.tone-1 {
  color: var(--info);
  background: var(--info-tint);
}
.proj-icon.tone-2 {
  color: var(--success);
  background: var(--success-tint);
}
.proj-icon.tone-3 {
  color: var(--warning);
  background: var(--warning-tint);
}
.proj-icon.tone-4 {
  color: var(--danger);
  background: var(--danger-tint);
}
.proj-head-main {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 3px;
  padding-top: 1px;
}
.proj-title-row {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}
.proj-title {
  flex: 1;
  min-width: 0;
  font-size: var(--fs-md);
  font-weight: 600;
  color: var(--text-1);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.proj-tag {
  flex-shrink: 0;
  padding: 2px 6px;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  color: var(--text-3);
  font-family: var(--font-mono);
  font-size: 10px;
  line-height: 1.2;
}
.proj-status {
  display: flex;
  align-items: center;
  gap: 8px;
  min-height: 14px;
}
.proj-active-label {
  font-size: var(--fs-2xxs);
  font-weight: 600;
  color: var(--accent);
  white-space: nowrap;
}
.proj-fail-tag {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: var(--fs-2xxs);
  color: var(--danger);
  white-space: nowrap;
}
.proj-fail-tag::before {
  content: '';
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: currentColor;
}

/* ---- 描述：最多两行，空描述保留占位对齐 ---- */
.proj-desc {
  margin: 0;
  font-size: var(--fs-xs);
  line-height: 1.5;
  color: var(--text-3);
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  line-clamp: 2;
  overflow: hidden;
  word-break: break-word;
  min-height: 3em;
}
.proj-desc.empty {
  visibility: hidden;
}

/* ---- 最近接口地址条 ---- */
.proj-endpoint {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
  height: 30px;
  padding: 0 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: color-mix(in srgb, var(--bg-app) 55%, var(--bg-panel));
  color: var(--text-2);
  font-family: var(--font-mono);
  font-size: var(--fs-xxs);
  overflow: hidden;
}
.proj-endpoint.is-empty {
  color: var(--text-3);
}
.proj-endpoint > svg {
  flex-shrink: 0;
  color: var(--text-3);
}
.proj-endpoint-path {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.proj-endpoint-empty {
  white-space: nowrap;
}

/* ---- 底部元信息：接口 / 场景计数 ---- */
.proj-foot {
  margin-top: auto;
  padding-top: 9px;
  border-top: 1px solid var(--border);
}
.proj-meta {
  display: flex;
  align-items: center;
  gap: 14px;
  min-width: 0;
  overflow: hidden;
  white-space: nowrap;
  font-size: var(--fs-xs);
  color: var(--text-3);
}
.proj-metric {
  flex-shrink: 0;
  font-variant-numeric: tabular-nums;
}
.proj-metric b {
  font-family: var(--font-mono);
  font-weight: 600;
  color: var(--text-1);
}

/* 拖拽手柄：仅手动排序模式显示，hover 浮现 */
.dnd-handle {
  position: absolute;
  top: 16px;
  left: 5px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 14px;
  height: 18px;
  border-radius: var(--radius-sm);
  color: var(--text-3);
  cursor: grab;
  opacity: 0;
  transition:
    opacity var(--dur) var(--ease),
    color var(--dur) var(--ease),
    background var(--dur) var(--ease);
  user-select: none;
  z-index: 1;
}
.proj-card:hover .dnd-handle {
  opacity: 1;
}
.dnd-handle:hover {
  color: var(--text-1);
  background: var(--bg-hover);
}
.dnd-handle:active {
  cursor: grabbing;
}

/* ---- 右上角更多菜单 ---- */
.proj-side {
  position: absolute;
  top: 8px;
  right: 8px;
  opacity: 0;
  transition: opacity var(--dur) var(--ease);
}
.proj-card:hover .proj-side,
.proj-card:focus-within .proj-side {
  opacity: 1;
}
@media (hover: none) {
  .proj-side {
    opacity: 1;
  }
}
.proj-more {
  position: relative;
  flex-shrink: 0;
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
</style>
