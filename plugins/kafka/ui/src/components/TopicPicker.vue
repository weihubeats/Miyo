<script setup lang="ts">
/**
 * 可搜索 Topic 选择器：面向数百 / 数千 Topic 的生产与消费工作区。
 *
 * 原生 <select> 无法按名称筛选、展开后动辄上千行；这里用模糊匹配 + 排序 +
 * 渲染上限（100 条）提供即时筛选，支持键盘上下选择 / 回车确认 / Esc 关闭。
 * 仅做本地过滤，不发起额外 IPC。
 */
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { fuzzyMatchScore } from '../fuzzy'
import type { TopicSummary } from '../topics'

const MAX_VISIBLE_TOPICS = 100

const props = withDefaults(
  defineProps<{
    modelValue: string
    topics: TopicSummary[]
    disabled?: boolean
    loading?: boolean
    placeholder?: string
    emptyText?: string
  }>(),
  {
    disabled: false,
    loading: false,
    placeholder: '选择 Topic',
    emptyText: '暂无匹配 Topic',
  },
)

const emit = defineEmits<{ 'update:modelValue': [value: string] }>()

const open = ref(false)
const query = ref('')
const activeIndex = ref(0)
const rootRef = ref<HTMLElement | null>(null)
const inputRef = ref<HTMLInputElement | null>(null)

const selectedTopic = computed(() => props.topics.find((t) => t.name === props.modelValue) ?? null)
const inputValue = computed(() => (open.value ? query.value : (selectedTopic.value?.name ?? '')))

interface RankedTopic {
  topic: TopicSummary
  score: number
}

const matched = computed<RankedTopic[]>(() => {
  const q = query.value.trim()
  if (!q) return props.topics.map((topic) => ({ topic, score: 0 }))
  const rows: RankedTopic[] = []
  for (const topic of props.topics) {
    const score = fuzzyMatchScore(topic.name, q)
    if (score >= 0) rows.push({ topic, score })
  }
  rows.sort((a, b) => b.score - a.score || a.topic.name.localeCompare(b.topic.name))
  return rows
})
const visibleTopics = computed(() => matched.value.slice(0, MAX_VISIBLE_TOPICS))
const truncated = computed(() => matched.value.length > MAX_VISIBLE_TOPICS)

watch(visibleTopics, () => {
  activeIndex.value = 0
})

function labelOf(topic: TopicSummary): string {
  return `${topic.name}（${topic.partitions} 分区 · RF ${topic.replication_factor}）`
}

function openPicker(): void {
  if (props.disabled) return
  query.value = ''
  activeIndex.value = 0
  open.value = true
  void nextTick(() => inputRef.value?.focus())
}

function closePicker(): void {
  open.value = false
  query.value = ''
}

function selectTopic(topic: TopicSummary): void {
  emit('update:modelValue', topic.name)
  closePicker()
}

function onInput(event: Event): void {
  query.value = (event.target as HTMLInputElement).value
  activeIndex.value = 0
  if (!open.value) {
    open.value = true
    document.addEventListener('mousedown', onDocumentMouseDown, true)
  }
}

function onFocus(): void {
  if (open.value) return
  openPicker()
  document.addEventListener('mousedown', onDocumentMouseDown, true)
}

function onKeydown(event: KeyboardEvent): void {
  if (props.disabled) return
  if (event.key === 'Escape') {
    event.preventDefault()
    closePicker()
    inputRef.value?.blur()
    return
  }
  if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
    event.preventDefault()
    if (!open.value) {
      openPicker()
      document.addEventListener('mousedown', onDocumentMouseDown, true)
      return
    }
    const count = visibleTopics.value.length
    if (!count) return
    const delta = event.key === 'ArrowDown' ? 1 : -1
    activeIndex.value = (activeIndex.value + delta + count) % count
    return
  }
  if (event.key === 'Enter' && open.value) {
    const row = visibleTopics.value[activeIndex.value]
    if (row) {
      event.preventDefault()
      selectTopic(row.topic)
    }
  }
}

function onDocumentMouseDown(event: MouseEvent): void {
  const root = rootRef.value
  if (root && event.target instanceof Node && root.contains(event.target)) return
  closePicker()
  document.removeEventListener('mousedown', onDocumentMouseDown, true)
}

onBeforeUnmount(() => {
  document.removeEventListener('mousedown', onDocumentMouseDown, true)
})
</script>

<template>
  <div ref="rootRef" class="topic-picker" :class="{ open }">
    <input
      ref="inputRef"
      class="input topic-picker-input"
      type="text"
      role="combobox"
      aria-autocomplete="list"
      :aria-expanded="open"
      :value="inputValue"
      :disabled="disabled || loading"
      :placeholder="loading ? '正在读取 Topic…' : placeholder"
      autocomplete="off"
      spellcheck="false"
      @focus="onFocus"
      @input="onInput"
      @keydown="onKeydown"
    />
    <button
      class="topic-picker-toggle"
      type="button"
      tabindex="-1"
      :disabled="disabled || loading"
      :aria-label="open ? '收起 Topic 列表' : '展开 Topic 列表'"
      @mousedown.prevent="open ? closePicker() : onFocus()"
    >
      <span class="caret" aria-hidden="true"></span>
    </button>
    <div v-if="open" class="topic-picker-menu" role="listbox">
      <div class="topic-picker-count">
        {{ matched.length }} / {{ topics.length }} 个 Topic
      </div>
      <div v-if="visibleTopics.length" class="topic-picker-list">
        <button
          v-for="(row, index) in visibleTopics"
          :key="row.topic.name"
          class="topic-picker-item"
          :class="{ active: index === activeIndex, selected: row.topic.name === modelValue }"
          type="button"
          role="option"
          :aria-selected="row.topic.name === modelValue"
          :title="labelOf(row.topic)"
          @mousedown.prevent="selectTopic(row.topic)"
          @mouseenter="activeIndex = index"
        >
          <span class="mono name">{{ row.topic.name }}</span>
          <span class="meta">{{ row.topic.partitions }} 分区 · RF {{ row.topic.replication_factor }}</span>
        </button>
      </div>
      <p v-else class="topic-picker-empty">{{ emptyText }}</p>
      <p v-if="truncated" class="topic-picker-hint">
        仅显示前 {{ MAX_VISIBLE_TOPICS }} 条匹配，输入更多关键字缩小范围。
      </p>
    </div>
  </div>
</template>

<style scoped>
.topic-picker {
  position: relative;
  min-width: 0;
  width: 100%;
}

.topic-picker-input {
  width: 100%;
  padding-right: 30px;
  text-overflow: ellipsis;
}

.topic-picker-toggle {
  position: absolute;
  top: 50%;
  right: 4px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 24px;
  height: 24px;
  transform: translateY(-50%);
  border: 0;
  border-radius: var(--radius-sm);
  color: var(--text-3);
  background: transparent;
  cursor: pointer;
}

.topic-picker-toggle:hover {
  color: var(--text-1);
  background: var(--bg-hover);
}

.caret {
  width: 0;
  height: 0;
  border-left: 4px solid transparent;
  border-right: 4px solid transparent;
  border-top: 4px solid currentColor;
}

.topic-picker.open .caret {
  transform: rotate(180deg);
}

.topic-picker-menu {
  position: absolute;
  top: calc(100% + 4px);
  left: 0;
  z-index: 40;
  width: 100%;
  min-width: 260px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  background: var(--bg-panel);
  box-shadow: var(--shadow-menu);
  overflow: hidden;
}

.topic-picker-count {
  padding: 6px 10px;
  border-bottom: 1px solid var(--border);
  color: var(--text-3);
  background: var(--bg-app);
  font-size: 10.5px;
}

.topic-picker-list {
  max-height: 260px;
  overflow-y: auto;
}

.topic-picker-item {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
  padding: 6px 10px;
  border: 0;
  color: var(--text-2);
  background: transparent;
  font: inherit;
  font-size: 11.5px;
  text-align: left;
  cursor: pointer;
}

.topic-picker-item.active,
.topic-picker-item:hover {
  color: var(--text-1);
  background: var(--bg-hover);
}

.topic-picker-item.selected .name {
  color: var(--accent);
}

.topic-picker-item .name {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  flex: 1 1 auto;
}

.mono {
  font-family: var(--font-mono);
}

.topic-picker-item .meta {
  color: var(--text-3);
  font-size: 10px;
  white-space: nowrap;
  flex: 0 0 auto;
}

.topic-picker-empty,
.topic-picker-hint {
  margin: 0;
  padding: 8px 10px;
  color: var(--text-3);
  font-size: 10.5px;
  line-height: 1.4;
}

.topic-picker-hint {
  border-top: 1px solid var(--border);
}
</style>
