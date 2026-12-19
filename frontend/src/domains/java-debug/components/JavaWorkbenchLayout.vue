<script setup lang="ts">
/**
 * JavaWorkbenchLayout：Java 调试工作台三栏布局（左：方法浏览器 / 中：调用编辑器 /
 * 右：执行结果）。
 *
 * - 默认比例 22% / 40% / 38%（左侧与右侧按容器宽度百分比记忆，中间吃掉剩余）；
 * - 两条分割线支持拖拽、键盘（←/→ 1%，Shift 4%，Enter 重置）与双击重置；
 * - 左右面板可折叠（窄容器下自动改为抽屉式浮层 + 边缘拉手）；
 * - 布局（比例 + 折叠状态）写入 localStorage，由父级「恢复默认布局」统一重置；
 * - 仅消费 Miyo 主题 token，不硬编码任何颜色。
 */
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import Icon from '@/components/ui/Icon.vue'

interface StoredLayout {
  leftPct?: unknown
  rightPct?: unknown
  leftCollapsed?: unknown
  rightCollapsed?: unknown
}

const props = withDefaults(
  defineProps<{
    storageKey?: string
    /** 默认左右宽度百分比（中间 = 100 - left - right）。 */
    defaultLeft?: number
    defaultRight?: number
    minLeft?: number
    minCenter?: number
    minRight?: number
    leftLabel?: string
    rightLabel?: string
  }>(),
  {
    storageKey: 'miyo.java.workbench.layout',
    defaultLeft: 22,
    defaultRight: 38,
    minLeft: 190,
    minCenter: 320,
    minRight: 250,
    leftLabel: '',
    rightLabel: '',
  },
)

const leftCollapsed = defineModel<boolean>('leftCollapsed', { default: false })
const rightCollapsed = defineModel<boolean>('rightCollapsed', { default: false })

const emit = defineEmits<{
  narrowChange: [narrow: boolean]
}>()

const NARROW_BELOW = 960
const MIN_PCT = 12
const MAX_PCT = 56

function readStored(): StoredLayout {
  try {
    const raw = localStorage.getItem(props.storageKey)
    if (!raw) return {}
    const parsed = JSON.parse(raw) as StoredLayout
    return parsed && typeof parsed === 'object' ? parsed : {}
  } catch {
    return {}
  }
}

const stored = readStored()
const leftPct = ref(clampPct(stored.leftPct, props.defaultLeft))
const rightPct = ref(clampPct(stored.rightPct, props.defaultRight))
if (typeof stored.leftCollapsed === 'boolean') leftCollapsed.value = stored.leftCollapsed
if (typeof stored.rightCollapsed === 'boolean') rightCollapsed.value = stored.rightCollapsed

function clampPct(value: unknown, fallback: number): number {
  const n = typeof value === 'number' && Number.isFinite(value) ? value : fallback
  return Math.min(Math.max(n, MIN_PCT), MAX_PCT)
}

function persist(): void {
  try {
    localStorage.setItem(
      props.storageKey,
      JSON.stringify({
        leftPct: Math.round(leftPct.value * 10) / 10,
        rightPct: Math.round(rightPct.value * 10) / 10,
        leftCollapsed: leftCollapsed.value,
        rightCollapsed: rightCollapsed.value,
      }),
    )
  } catch {
    // localStorage 不可用：布局退化为会话内存
  }
}

watch([leftPct, rightPct, leftCollapsed, rightCollapsed], persist)

// ---------- 容器宽度 / 窄屏 ----------
const rootEl = ref<HTMLElement | null>(null)
const containerWidth = ref(0)
const narrow = ref(false)
const narrowLeftOpen = ref(false)
const narrowRightOpen = ref(false)

let ro: ResizeObserver | null = null
function measure(): void {
  if (!rootEl.value) return
  const w = rootEl.value.clientWidth
  if (w > 0) containerWidth.value = w
  const nextNarrow = containerWidth.value > 0 && containerWidth.value < NARROW_BELOW
  if (nextNarrow !== narrow.value) {
    narrow.value = nextNarrow
    narrowLeftOpen.value = false
    narrowRightOpen.value = false
    emit('narrowChange', nextNarrow)
  }
}

onMounted(() => {
  measure()
  if (typeof ResizeObserver === 'undefined') return
  ro = new ResizeObserver(measure)
  if (rootEl.value) ro.observe(rootEl.value)
})

onBeforeUnmount(() => {
  ro?.disconnect()
  ro = null
  stopDrag()
})

// ---------- 宽度计算与夹紧 ----------
function clampLeftPct(next: number): number {
  const maxByCenter = 100 - rightPct.value - 24
  return Math.min(Math.max(next, MIN_PCT), Math.max(MIN_PCT, Math.min(MAX_PCT, maxByCenter)))
}

function clampRightPct(next: number): number {
  const maxByCenter = 100 - leftPct.value - 24
  return Math.min(Math.max(next, MIN_PCT), Math.max(MIN_PCT, Math.min(MAX_PCT, maxByCenter)))
}

const leftStyle = computed(() =>
  containerWidth.value > 0
    ? { width: `${Math.round((containerWidth.value * leftPct.value) / 100)}px` }
    : { width: `${leftPct.value}%` },
)

const rightStyle = computed(() =>
  containerWidth.value > 0
    ? { width: `${Math.round((containerWidth.value * rightPct.value) / 100)}px` }
    : { width: `${rightPct.value}%` },
)

/** 像素下限：窄窗口下按比例缩小，避免中间栏被压没。 */
function minPx(base: number): number {
  const total = containerWidth.value
  if (total <= 0) return base
  return Math.min(base, Math.max(140, total * 0.18))
}

function pxFromPct(pct: number): number {
  return containerWidth.value > 0 ? (containerWidth.value * pct) / 100 : 0
}

// ---------- 拖拽 ----------
type Side = 'left' | 'right'
let dragSide: Side | null = null
let dragStartX = 0
let dragStartPx = 0

function onDragMove(e: PointerEvent): void {
  if (!dragSide || containerWidth.value <= 0) return
  const total = containerWidth.value
  const delta = e.clientX - dragStartX
  if (dragSide === 'left') {
    const rawPx = dragStartPx + delta
    const rightPx = rightCollapsed.value ? 0 : pxFromPct(rightPct.value)
    const maxPx = Math.max(minPx(props.minLeft), total - rightPx - props.minCenter)
    const clampedPx = Math.min(Math.max(rawPx, minPx(props.minLeft)), maxPx)
    leftPct.value = clampLeftPct((clampedPx / total) * 100)
  } else {
    const rawPx = dragStartPx - delta
    const leftPx = leftCollapsed.value ? 0 : pxFromPct(leftPct.value)
    const maxPx = Math.max(minPx(props.minRight), total - leftPx - props.minCenter)
    const clampedPx = Math.min(Math.max(rawPx, minPx(props.minRight)), maxPx)
    rightPct.value = clampRightPct((clampedPx / total) * 100)
  }
}

function stopDrag(): void {
  if (!dragSide) return
  dragSide = null
  document.body.style.userSelect = ''
  document.body.style.cursor = ''
  window.removeEventListener('pointermove', onDragMove)
  window.removeEventListener('pointerup', stopDrag)
}

function startDrag(side: Side, e: PointerEvent): void {
  if (e.button !== 0 || narrow.value) return
  e.preventDefault()
  dragSide = side
  dragStartX = e.clientX
  dragStartPx = side === 'left' ? pxFromPct(leftPct.value) : pxFromPct(rightPct.value)
  document.body.style.userSelect = 'none'
  document.body.style.cursor = 'col-resize'
  window.addEventListener('pointermove', onDragMove)
  window.addEventListener('pointerup', stopDrag)
}

function onResizerKey(side: Side, e: KeyboardEvent): void {
  if (narrow.value) return
  const step = e.shiftKey ? 4 : 1
  if (e.key === 'ArrowLeft') {
    e.preventDefault()
    if (side === 'left') leftPct.value = clampLeftPct(leftPct.value - step)
    else rightPct.value = clampRightPct(rightPct.value + step)
  } else if (e.key === 'ArrowRight') {
    e.preventDefault()
    if (side === 'left') leftPct.value = clampLeftPct(leftPct.value + step)
    else rightPct.value = clampRightPct(rightPct.value - step)
  } else if (e.key === 'Enter') {
    e.preventDefault()
    resetLayout()
  }
}

// ---------- 折叠 / 重置 ----------
function toggleLeft(): void {
  if (narrow.value) {
    narrowLeftOpen.value = !narrowLeftOpen.value
    narrowRightOpen.value = false
    return
  }
  leftCollapsed.value = !leftCollapsed.value
}

function toggleRight(): void {
  if (narrow.value) {
    narrowRightOpen.value = !narrowRightOpen.value
    narrowLeftOpen.value = false
    return
  }
  rightCollapsed.value = !rightCollapsed.value
}

function closeNarrow(): void {
  narrowLeftOpen.value = false
  narrowRightOpen.value = false
}

function resetLayout(): void {
  leftPct.value = clampPct(props.defaultLeft, 22)
  rightPct.value = clampPct(props.defaultRight, 38)
  leftCollapsed.value = false
  rightCollapsed.value = false
  closeNarrow()
  persist()
}

defineExpose({ resetLayout, toggleLeft, toggleRight })
</script>

<template>
  <div
    ref="rootEl"
    class="jwl"
    :class="{
      narrow,
      'left-collapsed': leftCollapsed,
      'right-collapsed': rightCollapsed,
      'narrow-left-open': narrowLeftOpen,
      'narrow-right-open': narrowRightOpen,
    }"
    data-testid="java-workbench-layout"
  >
    <!-- 桌面：左侧面板 / 折叠拉手 -->
    <button
      v-if="!narrow && leftCollapsed"
      type="button"
      class="jwl-rail"
      :title="leftLabel"
      :aria-label="leftLabel"
      data-testid="java-layout-expand-left"
      @click="leftCollapsed = false"
    >
      <Icon name="panel-left-open" :size="14" />
    </button>
    <aside v-if="!narrow && !leftCollapsed" class="jwl-pane jwl-left" :style="leftStyle">
      <slot name="left" />
    </aside>
    <div
      v-if="!narrow && !leftCollapsed"
      class="jwl-resizer"
      role="separator"
      aria-orientation="vertical"
      :aria-label="leftLabel"
      :aria-valuenow="Math.round(leftPct)"
      :aria-valuemin="MIN_PCT"
      :aria-valuemax="MAX_PCT"
      tabindex="0"
      data-testid="java-layout-resizer-left"
      @pointerdown="startDrag('left', $event)"
      @keydown="onResizerKey('left', $event)"
      @dblclick="resetLayout"
    ></div>

    <!-- 中间栏 -->
    <section class="jwl-pane jwl-center">
      <slot name="center" />
    </section>

    <!-- 桌面：右侧面板 / 折叠拉手 -->
    <div
      v-if="!narrow && !rightCollapsed"
      class="jwl-resizer"
      role="separator"
      aria-orientation="vertical"
      :aria-label="rightLabel"
      :aria-valuenow="Math.round(rightPct)"
      :aria-valuemin="MIN_PCT"
      :aria-valuemax="MAX_PCT"
      tabindex="0"
      data-testid="java-layout-resizer-right"
      @pointerdown="startDrag('right', $event)"
      @keydown="onResizerKey('right', $event)"
      @dblclick="resetLayout"
    ></div>
    <aside v-if="!narrow && !rightCollapsed" class="jwl-pane jwl-right" :style="rightStyle">
      <slot name="right" />
    </aside>
    <button
      v-if="!narrow && rightCollapsed"
      type="button"
      class="jwl-rail"
      :title="rightLabel"
      :aria-label="rightLabel"
      data-testid="java-layout-expand-right"
      @click="rightCollapsed = false"
    >
      <Icon name="panel-right-open" :size="14" />
    </button>

    <!-- 窄屏：左右面板改为浮层 + 边缘拉手 -->
    <template v-if="narrow">
      <button
        type="button"
        class="jwl-rail jwl-rail-floating jwl-rail-floating-left"
        :class="{ active: narrowLeftOpen }"
        :title="leftLabel"
        :aria-label="leftLabel"
        data-testid="java-layout-rail-left"
        @click="toggleLeft"
      >
        <Icon :name="narrowLeftOpen ? 'panel-left-close' : 'panel-left-open'" :size="14" />
      </button>
      <button
        type="button"
        class="jwl-rail jwl-rail-floating jwl-rail-floating-right"
        :class="{ active: narrowRightOpen }"
        :title="rightLabel"
        :aria-label="rightLabel"
        data-testid="java-layout-rail-right"
        @click="toggleRight"
      >
        <Icon :name="narrowRightOpen ? 'panel-right-close' : 'panel-right-open'" :size="14" />
      </button>
      <div
        v-if="narrowLeftOpen || narrowRightOpen"
        class="jwl-scrim"
        @click="closeNarrow"
      ></div>
      <aside v-if="narrowLeftOpen" class="jwl-overlay jwl-overlay-left">
        <slot name="left" />
      </aside>
      <aside v-if="narrowRightOpen" class="jwl-overlay jwl-overlay-right">
        <slot name="right" />
      </aside>
    </template>
  </div>
</template>

<style scoped>
.jwl {
  position: relative;
  display: flex;
  align-items: stretch;
  flex: 1;
  min-width: 0;
  min-height: 0;
  width: 100%;
  overflow: hidden;
  background: var(--bg-app);
}
.jwl-pane {
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
  overflow: hidden;
}
.jwl-left,
.jwl-right {
  flex: none;
  background: var(--bg-panel);
}
.jwl-left {
  border-right: 1px solid var(--border);
}
.jwl-right {
  border-left: 1px solid var(--border);
}
.jwl-center {
  flex: 1;
  background: var(--bg-app);
}
.jwl-resizer {
  flex: none;
  width: 7px;
  margin: 0 -3px;
  cursor: col-resize;
  position: relative;
  z-index: 3;
  touch-action: none;
}
.jwl-resizer::after {
  content: '';
  position: absolute;
  top: 0;
  bottom: 0;
  left: 3px;
  width: 1px;
  background: var(--border);
  transition: background var(--dur, 0.15s) var(--ease, ease);
}
.jwl-resizer:hover::after,
.jwl-resizer:focus-visible::after {
  background: var(--accent);
  width: 2px;
}
.jwl-resizer:focus-visible {
  outline: none;
}
.jwl-rail {
  flex: none;
  width: 24px;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 0;
  border: none;
  background: var(--bg-panel);
  color: var(--text-3);
  cursor: pointer;
}
.jwl-left + .jwl-center + .jwl-resizer + .jwl-right,
.jwl-rail:first-child {
  border-right: 1px solid var(--border);
}
.jwl-rail:last-child {
  border-left: 1px solid var(--border);
}
.jwl-rail:hover {
  background: var(--bg-hover);
  color: var(--text-1);
}
/* 窄屏浮层 */
.jwl-scrim {
  position: absolute;
  inset: 0;
  z-index: 14;
  background: var(--mask);
}
.jwl-overlay {
  position: absolute;
  top: 0;
  bottom: 0;
  z-index: 16;
  width: min(340px, 88%);
  display: flex;
  flex-direction: column;
  min-height: 0;
  background: var(--bg-panel);
  box-shadow: var(--shadow-panel, var(--shadow-drawer));
}
.jwl-overlay-left {
  left: 0;
  border-right: 1px solid var(--border-strong);
}
.jwl-overlay-right {
  right: 0;
  border-left: 1px solid var(--border-strong);
}
.jwl-rail-floating {
  position: absolute;
  top: 50%;
  transform: translateY(-50%);
  z-index: 12;
  width: 22px;
  height: 48px;
  border: 1px solid var(--border);
  background: var(--bg-panel);
  color: var(--text-2);
}
.jwl-rail-floating-left {
  left: 0;
  border-left: none;
  border-radius: 0 var(--radius-md) var(--radius-md) 0;
}
.jwl-rail-floating-right {
  right: 0;
  border-right: none;
  border-radius: var(--radius-md) 0 0 var(--radius-md);
}
.jwl-rail-floating.active {
  color: var(--accent);
  border-color: var(--accent);
}
</style>
