<script setup lang="ts">
/**
 * AiTestView：AI 自动化测试工作台（/ai-test）。
 *
 * 响应式三栏：左=项目上下文，中=AI 对话 + 可折叠运行坞，右=产物。
 * - >=1440：三栏可拖宽 / 可收起；
 * - 1024~1439：默认聊天 + 产物，上下文按需展开；
 * - <=1023：辅助面板改为抽屉，聊天独占宽度。
 */
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useLocaleStore } from '@/stores/locale'
import { useAiTestStore } from '@/domains/agent/stores/aiTest'
import { useWorkspaceStore } from '@/stores/workspace'
import PageHeader from '@/components/navigation/PageHeader.vue'
import { useGoBack } from '@/composables/useGoBack'
import CustomSelect from '@/components/ui/CustomSelect.vue'
import EmptyState from '@/components/ui/EmptyState.vue'
import SplitPanes from '@/components/ui/SplitPanes.vue'
import ContextPanel from '@/domains/agent/components/ai/ai/ContextPanel.vue'
import ChatPanel from '@/domains/agent/components/ai/ai/ChatPanel.vue'
import ArtifactPanel from '@/domains/agent/components/ai/ai/ArtifactPanel.vue'
import RunDock from '@/domains/agent/components/ai/ai/RunDock.vue'
import Tooltip from '@/components/ui/Tooltip.vue'

const t = useLocaleStore().t
const ai = useAiTestStore()
const workspace = useWorkspaceStore()

onMounted(async () => {
  await ai.bindEvents()
  // initContext 会确保激活项目并加载会话 / 场景；项目切换由 store 内 watch 接管。
  await ai.initContext()
})

const projectOptions = computed(() =>
  ai.projects.map((p) => ({ value: p.id, label: p.name })),
)

/** 统一返回策略（第四阶段）：有会话历史原路返回，深链直开回仪表板兜底。 */
const goBack = useGoBack()

// ---------- 响应式布局 ----------
const leftWidth = ref(readStoredNumber('miyo.ai.left-width', 260, 200, 380))
const rightWidth = ref(readStoredNumber('miyo.ai.right-width', 380, 300, 560))
const dockHeight = ref(readStoredNumber('miyo.ai.dock-height', 300, 140, 640))
const viewportWidth = ref(typeof window === 'undefined' ? 1440 : window.innerWidth)
const layoutMode = computed<'wide' | 'medium' | 'compact'>(() =>
  viewportWidth.value >= 1440 ? 'wide' : viewportWidth.value >= 1024 ? 'medium' : 'compact',
)
const isCompact = computed(() => layoutMode.value === 'compact')
const leftVisible = ref(layoutMode.value === 'wide')
const rightVisible = ref(layoutMode.value !== 'compact')
const dockOpen = ref(true)

function readStoredNumber(key: string, fallback: number, min: number, max: number): number {
  try {
    const n = Number(localStorage.getItem(key))
    if (!Number.isFinite(n)) return fallback
    return Math.min(max, Math.max(min, Math.round(n)))
  } catch {
    return fallback
  }
}
function writeStoredNumber(key: string, value: number): void {
  try {
    localStorage.setItem(key, String(Math.round(value)))
  } catch {
    // 隐私模式等场景：仅当前会话生效
  }
}
watch(leftWidth, (v) => {
  if (!isCompact.value) writeStoredNumber('miyo.ai.left-width', v)
})
watch(rightWidth, (v) => {
  if (!isCompact.value) writeStoredNumber('miyo.ai.right-width', v)
})
watch(dockHeight, (v) => writeStoredNumber('miyo.ai.dock-height', v))
watch(
  layoutMode,
  (mode) => {
    leftVisible.value = mode === 'wide'
    rightVisible.value = mode !== 'compact'
  },
  { immediate: true },
)

function onWindowResize(): void {
  viewportWidth.value = window.innerWidth
}
onMounted(() => window.addEventListener('resize', onWindowResize))
onBeforeUnmount(() => {
  window.removeEventListener('resize', onWindowResize)
  stopDockDrag()
})

// ---------- 运行坞拖拽高度 ----------
let dockDrag: { startY: number; startHeight: number } | null = null
function startDockDrag(e: MouseEvent): void {
  dockDrag = { startY: e.clientY, startHeight: dockHeight.value }
  document.body.style.userSelect = 'none'
  document.body.style.cursor = 'row-resize'
  window.addEventListener('mousemove', onDockDragMove)
  window.addEventListener('mouseup', stopDockDrag)
}
function onDockDragMove(e: MouseEvent): void {
  if (!dockDrag) return
  const next = dockDrag.startHeight - (e.clientY - dockDrag.startY)
  dockHeight.value = Math.min(640, Math.max(140, Math.round(next)))
}
function stopDockDrag(): void {
  if (!dockDrag) return
  dockDrag = null
  document.body.style.userSelect = ''
  document.body.style.cursor = ''
  window.removeEventListener('mousemove', onDockDragMove)
  window.removeEventListener('mouseup', stopDockDrag)
}
function toggleRunDock(): void {
  dockOpen.value = !dockOpen.value
}
function closeDrawers(): void {
  if (isCompact.value) {
    leftVisible.value = false
    rightVisible.value = false
  }
}
</script>

<template>
  <div class="ai-root" :class="`layout-${layoutMode}`">
    <PageHeader :title="t('ai.title')" @back="goBack">
      <!-- 测试中标记：常驻且不可关闭——页面仍在测试，结果可能不可靠，需持续可见 -->
      <Tooltip :content="t('ai.betaTip')" placement="bottom">
        <span class="ai-beta-badge no-drag" role="status">
          <span class="ai-beta-dot"></span>
          {{ t('ai.beta') }}
        </span>
      </Tooltip>
      <template #actions>
        <CustomSelect
          :model-value="ai.projectId ?? ''"
          :options="projectOptions"
          size="sm"
          :pop-min-width="220"
          :placeholder="t('ai.noProject')"
          @update:model-value="(v: string | number) => workspace.switchProject(String(v))"
        />
      </template>
    </PageHeader>

    <main v-if="!ai.projectId" class="ai-body-empty">
      <EmptyState icon="zap" :title="t('ai.noProject')" />
    </main>

    <!-- 桌面 / 中屏：可拖宽分栏 -->
    <main v-else-if="!isCompact" class="ai-body">
      <SplitPanes
        v-model:width="leftWidth"
        class="ai-split"
        width-on="first"
        :min="200"
        :max="380"
        :first-hidden="!leftVisible"
        @reset="leftWidth = 260"
      >
        <template #first>
          <ContextPanel class="pane-left" @close="leftVisible = false" />
        </template>
        <template #second>
          <SplitPanes
            v-model:width="rightWidth"
            class="ai-split ai-split-inner"
            width-on="second"
            :min="300"
            :max="560"
            :second-hidden="!rightVisible"
            @reset="rightWidth = 380"
          >
            <template #first>
              <div class="pane-mid">
                <div class="mid-chat">
                  <ChatPanel
                    :left-visible="leftVisible"
                    :right-visible="rightVisible"
                    @toggle-left="leftVisible = !leftVisible"
                    @toggle-right="rightVisible = !rightVisible"
                  />
                </div>
                <div
                  v-if="ai.runScenario"
                  class="mid-dock"
                  :class="{ collapsed: !dockOpen }"
                  :style="dockOpen ? { height: `${dockHeight}px` } : undefined"
                >
                  <div
                    v-if="dockOpen"
                    class="dock-resizer"
                    role="separator"
                    aria-orientation="horizontal"
                    :aria-valuenow="dockHeight"
                    :title="t('ai.runDock.resize')"
                    @mousedown="startDockDrag"
                  ></div>
                  <RunDock
                    :key="ai.runScenario.id"
                    :scenario="ai.runScenario"
                    :run-token="ai.runToken"
                    :collapsed="!dockOpen"
                    @toggle-collapse="toggleRunDock"
                  />
                </div>
              </div>
            </template>
            <template #second>
              <ArtifactPanel class="pane-right" @close="rightVisible = false" />
            </template>
          </SplitPanes>
        </template>
      </SplitPanes>
    </main>

    <!-- 小屏：聊天主区 + 两侧抽屉 -->
    <main v-else class="ai-body compact-body">
      <div class="compact-main">
        <div class="mid-chat">
          <ChatPanel
            :left-visible="leftVisible"
            :right-visible="rightVisible"
            @toggle-left="leftVisible = !leftVisible"
            @toggle-right="rightVisible = !rightVisible"
          />
        </div>
        <div
          v-if="ai.runScenario"
          class="mid-dock"
          :class="{ collapsed: !dockOpen }"
          :style="dockOpen ? { height: `${Math.min(dockHeight, 420)}px` } : undefined"
        >
          <div
            v-if="dockOpen"
            class="dock-resizer"
            role="separator"
            aria-orientation="horizontal"
            :aria-valuenow="dockHeight"
            :title="t('ai.runDock.resize')"
            @mousedown="startDockDrag"
          ></div>
          <RunDock
            :key="ai.runScenario.id"
            :scenario="ai.runScenario"
            :run-token="ai.runToken"
            :collapsed="!dockOpen"
            @toggle-collapse="toggleRunDock"
          />
        </div>
      </div>
      <div v-if="leftVisible || rightVisible" class="drawer-backdrop" @click="closeDrawers"></div>
      <Transition name="drawer-left">
        <ContextPanel
          v-if="leftVisible"
          class="drawer-panel drawer-left"
          @close="leftVisible = false"
        />
      </Transition>
      <Transition name="drawer-right">
        <ArtifactPanel
          v-if="rightVisible"
          class="drawer-panel drawer-right"
          @close="rightVisible = false"
        />
      </Transition>
    </main>
  </div>
</template>

<style scoped>
.ai-root {
  display: flex;
  flex-direction: column;
  height: 100vh;
  min-width: 0;
  background: var(--bg-app);
}
.no-drag {
  -webkit-app-region: no-drag;
}

/* 「测试中」标记：amber 描边 + 静态圆点，常驻不可关闭（主题差异走变量）；
   功能状态文字 11px 地板 + 静态指示（impeccable undersized-ui-text / pulsing-dot） */
.ai-beta-badge {
  flex: none;
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-size: var(--fs-xxs);
  line-height: 1.6;
  padding: 0 7px;
  border-radius: var(--radius-pill);
  border: 1px solid color-mix(in srgb, var(--warning) 55%, transparent);
  background: var(--warning-tint);
  color: var(--warning);
  cursor: help;
  user-select: none;
  white-space: nowrap;
}
.ai-beta-dot {
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: currentColor;
}

.ai-body-empty {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
}

.ai-body {
  flex: 1;
  min-width: 0;
  min-height: 0;
  display: flex;
  overflow: hidden;
}
.ai-split {
  flex: 1;
  min-width: 0;
  min-height: 0;
}
.pane-left {
  height: 100%;
  min-height: 0;
  border-right: 1px solid var(--border);
  background: var(--bg-panel);
}
.pane-mid {
  flex: 1;
  min-width: 0;
  min-height: 0;
  height: 100%;
  display: flex;
  flex-direction: column;
  background: var(--bg-app);
}
.mid-chat {
  flex: 1;
  min-height: 0;
  min-width: 0;
}
.mid-dock {
  position: relative;
  flex: none;
  display: flex;
  flex-direction: column;
  min-height: 0;
  border-top: 1px solid var(--border);
  padding: 0 var(--sp-3) var(--sp-2);
  background: var(--bg-app);
  overflow: hidden;
}
.mid-dock.collapsed {
  height: 46px !important;
  min-height: 46px;
  padding-bottom: 0;
}
.dock-resizer {
  position: absolute;
  left: 0;
  right: 0;
  top: -3px;
  height: 7px;
  cursor: row-resize;
  z-index: 2;
  touch-action: none;
}
.dock-resizer::after {
  content: '';
  position: absolute;
  left: 50%;
  top: 3px;
  width: 36px;
  height: 2px;
  transform: translateX(-50%);
  border-radius: var(--radius-pill);
  background: var(--border-strong);
  opacity: 0.65;
}
.dock-resizer:hover::after {
  background: var(--accent);
  opacity: 1;
}
.pane-right {
  height: 100%;
  min-height: 0;
}

/* 小屏抽屉 */
.compact-body {
  position: relative;
  display: block;
}
.compact-main {
  height: 100%;
  min-width: 0;
  display: flex;
  flex-direction: column;
}
.drawer-backdrop {
  position: absolute;
  inset: 0;
  z-index: 20;
  background: var(--mask);
}
.drawer-panel {
  position: absolute;
  top: 0;
  bottom: 0;
  z-index: 21;
  width: min(88vw, 360px);
  max-width: none;
  height: auto;
  background: var(--bg-panel);
  box-shadow: var(--shadow-lg);
  overflow-y: auto;
}
.drawer-left {
  left: 0;
  border-right: 1px solid var(--border);
}
.drawer-right {
  right: 0;
  border-left: 1px solid var(--border);
}
.drawer-left-enter-active,
.drawer-left-leave-active,
.drawer-right-enter-active,
.drawer-right-leave-active {
  transition: transform 0.18s ease;
}
.drawer-left-enter-from,
.drawer-left-leave-to {
  transform: translateX(-100%);
}
.drawer-right-enter-from,
.drawer-right-leave-to {
  transform: translateX(100%);
}
@media (prefers-reduced-motion: reduce) {
  .drawer-left-enter-active,
  .drawer-left-leave-active,
  .drawer-right-enter-active,
  .drawer-right-leave-active {
    transition: none;
  }
}
</style>
