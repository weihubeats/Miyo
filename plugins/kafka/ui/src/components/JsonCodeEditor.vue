<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'

const props = defineProps<{
  modelValue: string
  placeholder?: string
  ariaLabel?: string
  disabled?: boolean
}>()

const emit = defineEmits<{
  (event: 'update:modelValue', value: string): void
}>()

// 大文本关闭实时高亮，避免每次输入重新扫描造成卡顿；输入本身仍由原生 textarea 处理。
const HIGHLIGHT_LIMIT = 256 * 1024

const textareaEl = ref<HTMLTextAreaElement | null>(null)
const preEl = ref<HTMLPreElement | null>(null)

function escapeHtml(value: string): string {
  return value
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;')
}

/**
 * 轻量 JSON 词法高亮：所有 token 内容先 HTML 转义，再包裹 span。
 * 不要求输入是合法 JSON，便于用户在报错状态下继续编辑。
 */
function highlightJson(source: string): string {
  let out = ''
  let index = 0
  while (index < source.length) {
    const char = source[index]
    if (char === '"') {
      let end = index + 1
      let escaped = false
      while (end < source.length) {
        const current = source[end]
        if (escaped) {
          escaped = false
        } else if (current === '\\') {
          escaped = true
        } else if (current === '"') {
          end += 1
          break
        }
        end += 1
      }
      const token = source.slice(index, end)
      let after = end
      while (after < source.length && /\s/.test(source[after])) after += 1
      const kind = source[after] === ':' ? 'json-key' : 'json-string'
      out += `<span class="${kind}">${escapeHtml(token)}</span>`
      index = end
      continue
    }
    if (/[0-9-]/.test(char)) {
      let end = index + 1
      while (end < source.length && /[0-9.eE+\-]/.test(source[end])) end += 1
      out += `<span class="json-number">${escapeHtml(source.slice(index, end))}</span>`
      index = end
      continue
    }
    const keyword = source.slice(index).match(/^(true|false|null)\b/)
    if (keyword) {
      out += `<span class="json-literal">${keyword[1]}</span>`
      index += keyword[1].length
      continue
    }
    out += escapeHtml(char)
    index += 1
  }
  return out
}

const highlightEnabled = computed(
  () => props.modelValue.length <= HIGHLIGHT_LIMIT,
)
const highlighted = computed(() =>
  highlightEnabled.value ? highlightJson(props.modelValue) : '',
)

function syncScroll(): void {
  const textarea = textareaEl.value
  const pre = preEl.value
  if (!textarea || !pre) return
  pre.scrollTop = textarea.scrollTop
  pre.scrollLeft = textarea.scrollLeft
}

function onInput(event: Event): void {
  const target = event.target as HTMLTextAreaElement
  emit('update:modelValue', target.value)
}

watch(
  () => props.modelValue,
  () => {
    void nextTick(syncScroll)
  },
)
</script>

<template>
  <div class="json-editor" :class="{ plain: !highlightEnabled }">
    <pre
      v-if="highlightEnabled"
      ref="preEl"
      class="json-highlight"
      aria-hidden="true"
      v-html="highlighted"
    ></pre>
    <textarea
      ref="textareaEl"
      class="json-input"
      :value="modelValue"
      :placeholder="placeholder"
      :aria-label="ariaLabel"
      :disabled="disabled"
      spellcheck="false"
      autocapitalize="off"
      autocomplete="off"
      @input="onInput"
      @scroll="syncScroll"
    ></textarea>
    <p v-if="!highlightEnabled" class="highlight-note">
      文本超过 256 KiB，已关闭实时语法高亮以保证输入流畅；内容仍会完整发送。
    </p>
  </div>
</template>

<style scoped>
.json-editor {
  position: relative;
  width: 100%;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  background: var(--bg-app);
  overflow: hidden;
}

.json-editor:focus-within {
  border-color: var(--accent);
  box-shadow: 0 0 0 2px var(--accent-tint);
}

.json-highlight,
.json-input {
  width: 100%;
  min-height: 260px;
  margin: 0;
  padding: 10px 12px;
  border: 0;
  font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
  font-size: 12px;
  line-height: 1.55;
  tab-size: 2;
  white-space: pre-wrap;
  overflow-wrap: break-word;
  word-break: break-word;
}

.json-highlight {
  position: absolute;
  inset: 0;
  height: 100%;
  overflow: hidden;
  pointer-events: none;
  color: var(--text-1);
  background: transparent;
}

.json-input {
  position: relative;
  z-index: 1;
  display: block;
  resize: vertical;
  color: transparent;
  caret-color: var(--text-1);
  background: transparent;
  outline: none;
}

.json-input::placeholder {
  color: var(--text-3);
  -webkit-text-fill-color: var(--text-3);
}

.json-input::selection {
  background: color-mix(in srgb, var(--accent) 30%, transparent);
}

.json-editor.plain .json-input {
  color: var(--text-1);
}

.json-editor.plain {
  overflow: visible;
}

.json-editor.plain .json-input {
  min-height: 260px;
}

.highlight-note {
  margin: 0;
  padding: 6px 10px;
  border-top: 1px solid var(--border);
  color: var(--text-3);
  background: var(--bg-panel);
  font-size: 11px;
  line-height: 1.45;
}

.json-highlight :deep(.json-key) {
  color: var(--accent);
}

.json-highlight :deep(.json-string) {
  color: var(--success);
}

.json-highlight :deep(.json-number) {
  color: var(--warning);
}

.json-highlight :deep(.json-literal) {
  color: var(--danger-fg);
}
</style>
