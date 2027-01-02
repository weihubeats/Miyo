<script setup lang="ts">
/**
 * ProjectCard：项目卡片（网格模式）。
 *
 * 专业开发者工具风格：中性头像、项目名、可截断描述、单行紧凑元信息；
 * 无彩色大图标 / 无进入按钮重复 / 无多层卡片边框。整卡可点击进入项目，
 * 右上角 ⋯ 保留重命名 / 复制 / 删除。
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
  /** 场景数（list_project_stats 后发字段，缺省按 0） */
  scenarioCount: number
  active: boolean
  /** 当前展开更多菜单的卡片 id（父级持有，保证同时只开一个） */
  menuOpen: boolean
  /** 手动排序模式下显示拖拽手柄 */
  draggable: boolean
  /** 请求历史成功 / 失败数（list_project_stats；无记录 0） */
  okCount?: number
  failCount?: number
  /** 运行质量聚合（list_project_quality；未加载为 null） */
  quality?: ProjectQualityStat | null
}>()

/** 请求成功率：仅在有请求记录时展示，避免满屏「—」占位。 */
const reqRateText = computed(() => {
  const ok = props.okCount ?? 0
  const fail = props.failCount ?? 0
  if (ok + fail === 0) return ''
  return `${Math.round((ok / (ok + fail)) * 100)}%`
})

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
    :data-project-id="project.id"
    role="button"
    tabindex="0"
    :aria-label="project.name"
    @click="emit('open')"
    @keydown.enter.prevent="emit('open')"
    @keydown.space.prevent="emit('open')"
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
      <span class="proj-title" v-tooltip-overflow="project.name">{{ project.name }}</span>
      <span v-if="active" class="proj-status">
        <span class="status-dot" aria-hidden="true"></span>
        {{ t('pcard.statusActive') }}
      </span>
      <span
        v-else-if="hasRecentFail"
        class="proj-faildot"
        :title="recentFailTitle"
        aria-hidden="true"
      ></span>
    </div>

    <p
      v-if="project.description"
      class="proj-desc"
      v-tooltip-overflow="project.description"
    >
      {{ project.description }}
    </p>

    <div class="proj-meta">
      <span class="proj-metric">{{ t('pcard.apiCount', { n: count }) }}</span>
      <span class="proj-meta-sep" aria-hidden="true">·</span>
      <span class="proj-metric">{{ t('pcard.scenarioCount', { n: scenarioCount }) }}</span>
      <template v-if="reqRateText">
        <span class="proj-meta-sep" aria-hidden="true">·</span>
        <span class="proj-metric">{{ reqRateText }}</span>
      </template>
      <span class="proj-updated">{{ timeAgo(project.updated_at) }}</span>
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
  gap: 5px;
  min-width: 0;
  height: 100%;
  padding: 10px 12px;
  border-radius: var(--radius-md);
  border: 1px solid var(--projcard-border);
  background: var(--projcard-bg);
  box-shadow: var(--projcard-shadow);
  cursor: pointer;
  transition:
    border-color var(--dur) var(--ease),
    background var(--dur) var(--ease);
}
.proj-card:hover {
  border-color: var(--projcard-hover-border);
  background: var(--projcard-hover-bg);
  box-shadow: var(--projcard-hover-shadow);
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

/* ---- 第 1 行：名称 + 状态 ---- */
.proj-head {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  padding-right: 26px;
}
.proj-title {
  flex: 1;
  min-width: 0;
  font-size: var(--fs-sm);
  font-weight: 600;
  color: var(--text-1);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
/* 当前状态：小圆点 + 弱文字，不使用大号彩色胶囊 */
.proj-status {
  flex-shrink: 0;
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: var(--fs-xxs);
  font-weight: 500;
  color: var(--accent);
  white-space: nowrap;
}
.proj-status .status-dot {
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: currentColor;
}
.proj-faildot {
  flex-shrink: 0;
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--danger);
}

/* ---- 描述：最多两行，空描述不占位 ---- */
.proj-desc {
  margin: 0;
  font-size: var(--fs-xs);
  line-height: 1.45;
  color: var(--text-2);
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  line-clamp: 2;
  overflow: hidden;
  word-break: break-word;
}

/* ---- 单行元信息：API · 场景 · 成功率 · 更新时间 ---- */
.proj-meta {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
  margin-top: auto;
  padding-top: 4px;
  overflow: hidden;
  white-space: nowrap;
  font-family: var(--font-mono);
  font-size: var(--fs-xxs);
  color: var(--text-3);
}
.proj-metric {
  flex-shrink: 0;
  font-variant-numeric: tabular-nums;
}
.proj-meta-sep {
  flex-shrink: 0;
  color: var(--border-strong);
}
.proj-updated {
  margin-left: auto;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* 拖拽手柄：仅手动排序模式显示，hover 浮现 */
.dnd-handle {
  position: absolute;
  top: 9px;
  left: 4px;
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
  top: 6px;
  right: 6px;
  opacity: 0;
  transition: opacity var(--dur) var(--ease);
}
.proj-card:hover .proj-side,
.proj-card:focus-within .proj-side {
  opacity: 1;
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
