<script setup lang="ts">
/**
 * ChatMarkdown：聊天正文渲染（Markdown Lite + 围栏代码块独立展示 / 复制）。
 * 流式输出每次变化都会重新分段；未闭合的代码块按代码块展示到结尾，避免闪烁。
 */
import { computed, ref } from 'vue'
import { useLocaleStore } from '@/stores/locale'
import { renderMarkdownLite } from '@/utils/markdownLite'
import { copyText } from '@/utils/clipboard'
import Icon from '@/components/ui/Icon.vue'

const props = defineProps<{ source: string }>()
const t = useLocaleStore().t

interface Segment {
  type: 'text' | 'code'
  text?: string
  lang?: string
  code?: string
}

const segments = computed<Segment[]>(() => {
  const src = (props.source ?? '').replace(/\r\n?/g, '\n')
  if (!src) return []
  const out: Segment[] = []
  const lines = src.split('\n')
  let textLines: string[] = []
  let codeLines: string[] | null = null
  let lang = ''
  const flushText = (): void => {
    if (textLines.length) {
      out.push({ type: 'text', text: textLines.join('\n') })
      textLines = []
    }
  }
  for (const line of lines) {
    const fence = /^\s*```(.*)$/.exec(line)
    if (codeLines) {
      if (fence) {
        out.push({ type: 'code', lang, code: codeLines.join('\n') })
        codeLines = null
        lang = ''
      } else {
        codeLines.push(line)
      }
      continue
    }
    if (fence) {
      flushText()
      codeLines = []
      lang = fence[1]?.trim() ?? ''
      continue
    }
    textLines.push(line)
  }
  if (codeLines) out.push({ type: 'code', lang, code: codeLines.join('\n') })
  flushText()
  return out
})

const copiedIndex = ref<number | null>(null)
let resetTimer: ReturnType<typeof setTimeout> | undefined
async function copyCode(code: string, index: number): Promise<void> {
  await copyText(code)
  copiedIndex.value = index
  if (resetTimer) clearTimeout(resetTimer)
  resetTimer = setTimeout(() => {
    copiedIndex.value = null
  }, 1500)
}
</script>

<template>
  <div class="md-body">
    <template v-for="(seg, i) in segments" :key="i">
      <!-- eslint-disable-next-line vue/no-v-html -->
      <div v-if="seg.type === 'text'" class="md-text" v-html="renderMarkdownLite(seg.text ?? '')" />
      <div v-else class="md-code">
        <div class="md-code-head">
          <span class="md-code-lang">{{ seg.lang || 'code' }}</span>
          <button
            type="button"
            class="md-code-copy"
            :title="t('common.copy')"
            @click="copyCode(seg.code ?? '', i)"
          >
            <Icon :name="copiedIndex === i ? 'check' : 'copy'" :size="11" />
            {{ copiedIndex === i ? t('ai.codeCopied') : t('common.copy') }}
          </button>
        </div>
        <pre><code>{{ seg.code }}</code></pre>
      </div>
    </template>
  </div>
</template>

<style scoped>
.md-body {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  min-width: 0;
}
.md-text {
  line-height: 1.7;
  word-break: break-word;
}
.md-text :deep(p) {
  margin: 0 0 var(--sp-2);
}
.md-text :deep(p:last-child) {
  margin-bottom: 0;
}
.md-text :deep(ul),
.md-text :deep(ol) {
  margin: 0 0 var(--sp-2);
  padding-left: var(--sp-4);
}
.md-text :deep(code) {
  font-family: var(--font-mono, monospace);
  font-size: 0.92em;
  background: var(--bg-code);
  padding: 1px 4px;
  border-radius: var(--radius-sm);
}
.md-text :deep(pre) {
  background: var(--bg-code);
  padding: var(--sp-2);
  border-radius: var(--radius-md);
  overflow-x: auto;
}
.md-code {
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-code);
  overflow: hidden;
}
.md-code-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-2);
  padding: 3px var(--sp-2);
  border-bottom: 1px solid var(--border);
  color: var(--text-3);
  font-size: var(--fs-2xxs);
}
.md-code-lang {
  font-family: var(--font-mono, monospace);
  text-transform: lowercase;
}
.md-code-copy {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  border: none;
  background: transparent;
  color: var(--text-3);
  font-size: var(--fs-2xxs);
  cursor: pointer;
  padding: 1px 4px;
  border-radius: var(--radius-sm);
}
.md-code-copy:hover {
  background: var(--bg-hover);
  color: var(--text-1);
}
.md-code pre {
  margin: 0;
  padding: var(--sp-2);
  max-height: 320px;
  overflow: auto;
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-xxs);
  line-height: 1.6;
  color: var(--text-1);
}
</style>
