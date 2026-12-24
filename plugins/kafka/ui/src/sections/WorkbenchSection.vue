<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from 'vue'
import PluginIcon from '../components/PluginIcon.vue'
import ProduceSection from './ProduceSection.vue'
import ConsumeSection from './ConsumeSection.vue'
import {
  clampSplitRatio,
  saveResourcePrefs,
  resourcePrefs,
} from '../resourcePrefs'

defineOptions({ name: 'WorkbenchSection' })

const props = defineProps<{
  mode: 'produce' | 'consume' | 'split'
  initialTopic?: string
}>()

const emit = defineEmits<{
  (event: 'topic-change', topic: string): void
  (event: 'toggle-split'): void
}>()

const bodyEl = ref<HTMLElement | null>(null)
const dragging = ref(false)
const linkedTopic = ref(props.initialTopic ?? '')

const producerStyle = computed(() =>
  props.mode === 'split' ? { width: `${resourcePrefs.splitRatio * 100}%` } : undefined,
)

watch(
  () => props.initialTopic,
  (topic) => {
    if (topic && topic !== linkedTopic.value) linkedTopic.value = topic
  },
)

function onTopicChange(topic: string): void {
  if (!topic) return
  if (linkedTopic.value !== topic) linkedTopic.value = topic
  emit('topic-change', topic)
}

function updateRatio(clientX: number): void {
  const rect = bodyEl.value?.getBoundingClientRect()
  if (!rect || rect.width <= 0) return
  resourcePrefs.splitRatio = clampSplitRatio((clientX - rect.left) / rect.width)
}

function startResize(event: PointerEvent): void {
  if (event.button !== 0) return
  event.preventDefault()
  dragging.value = true
  document.body.style.cursor = 'col-resize'
  document.body.style.userSelect = 'none'
  const onMove = (moveEvent: PointerEvent) => updateRatio(moveEvent.clientX)
  const finish = () => {
    dragging.value = false
    document.body.style.cursor = ''
    document.body.style.userSelect = ''
    window.removeEventListener('pointermove', onMove)
    window.removeEventListener('pointerup', finish)
    window.removeEventListener('pointercancel', finish)
    void saveResourcePrefs()
  }
  window.addEventListener('pointermove', onMove)
  window.addEventListener('pointerup', finish)
  window.addEventListener('pointercancel', finish)
}

function onResizerKeydown(event: KeyboardEvent): void {
  if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return
  event.preventDefault()
  const step = event.shiftKey ? 0.1 : 0.03
  resourcePrefs.splitRatio = clampSplitRatio(
    resourcePrefs.splitRatio + (event.key === 'ArrowRight' ? step : -step),
  )
  void saveResourcePrefs()
}

function resetRatio(): void {
  resourcePrefs.splitRatio = 0.5
  void saveResourcePrefs()
}

onUnmounted(() => {
  document.body.style.cursor = ''
  document.body.style.userSelect = ''
})
</script>

<template>
  <section class="workbench">
    <header v-if="mode === 'split'" class="split-header">
      <div class="split-title">
        <h2>分屏联调</h2>
        <p>
          左侧 Producer 与右侧 Consumer 绑定同一 Topic；发送成功后自动高亮右侧最新到达的匹配消息。
        </p>
      </div>
      <div class="split-header-actions">
        <span class="split-topic" :title="linkedTopic || '未选择 Topic'">
          <PluginIcon name="list" :size="12" />
          <span>{{ linkedTopic || '未选择 Topic' }}</span>
        </span>
        <button class="btn small" type="button" @click="emit('toggle-split')">退出分屏</button>
      </div>
    </header>

    <div ref="bodyEl" class="workbench-body" :class="{ split: mode === 'split' }">
      <div
        v-show="mode !== 'consume'"
        class="workbench-pane producer-pane"
        :style="producerStyle"
      >
        <ProduceSection
          workbench
          :initial-topic="linkedTopic"
          :split-pane="mode === 'split'"
          @topic-change="onTopicChange"
          @toggle-split="emit('toggle-split')"
        />
      </div>

      <div
        v-show="mode === 'split'"
        class="split-resizer"
        :class="{ active: dragging }"
        role="separator"
        aria-orientation="vertical"
        aria-label="调整分屏比例"
        :aria-valuemin="25"
        :aria-valuemax="75"
        :aria-valuenow="Math.round(resourcePrefs.splitRatio * 100)"
        tabindex="0"
        title="拖拽调整左右比例（双击恢复 50/50）"
        @pointerdown="startResize"
        @keydown="onResizerKeydown"
        @dblclick="resetRatio"
      ></div>

      <div v-show="mode !== 'produce'" class="workbench-pane consume-pane">
        <ConsumeSection
          workbench
          :initial-topic="linkedTopic"
          :split-pane="mode === 'split'"
          :pane-visible="mode !== 'produce'"
          @topic-change="onTopicChange"
          @toggle-split="emit('toggle-split')"
        />
      </div>
    </div>
  </section>
</template>

<style scoped>
.workbench {
  min-width: 0;
}

.split-header {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 14px;
  margin-bottom: 12px;
}

.split-title {
  min-width: 0;
}

.split-title h2 {
  margin: 0 0 4px;
  color: var(--text-1);
  font-size: 16px;
  line-height: 1.3;
  font-weight: 650;
}

.split-title p {
  max-width: 720px;
  margin: 0;
  color: var(--text-2);
  font-size: 12px;
  line-height: 1.55;
}

.split-header-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  flex: 0 0 auto;
}

.split-topic {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  max-width: 300px;
  padding: 4px 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  color: var(--text-2);
  background: var(--bg-app);
  font-size: 11px;
}

.split-topic span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.workbench-body {
  min-width: 0;
}

.workbench-body.split {
  display: flex;
  align-items: flex-start;
}

.workbench-pane {
  min-width: 0;
}

.workbench-body.split .producer-pane {
  flex: 0 0 auto;
  min-width: 0;
}

.workbench-body.split .consume-pane {
  flex: 1 1 0;
  min-width: 0;
}

.split-resizer {
  position: relative;
  flex: 0 0 6px;
  align-self: stretch;
  min-height: 240px;
  cursor: col-resize;
  touch-action: none;
}

.split-resizer::after {
  content: '';
  position: absolute;
  top: 0;
  bottom: 0;
  left: 2px;
  width: 2px;
  border-radius: 2px;
  background: var(--border);
  transition: background 0.12s ease;
}

.split-resizer:hover::after,
.split-resizer.active::after,
.split-resizer:focus-visible::after {
  background: var(--accent);
}

.split-resizer:focus-visible {
  outline: none;
}

@media (max-width: 900px) {
  .split-header {
    flex-wrap: wrap;
  }

  .workbench-body.split {
    flex-direction: column;
  }

  .workbench-body.split .producer-pane {
    width: 100% !important;
  }

  .workbench-body.split .consume-pane {
    width: 100%;
  }

  .split-resizer {
    display: none !important;
  }
}
</style>
