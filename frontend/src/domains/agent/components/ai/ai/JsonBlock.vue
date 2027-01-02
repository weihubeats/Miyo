<script setup lang="ts">
/**
 * JsonBlock：折叠式 JSON 展示（默认收起，展开后限高滚动，支持一键复制）。
 * 供工具调用卡 / 审批卡展示完整参数与结果，大 JSON 不撑满消息区域。
 */
import { computed, ref } from 'vue'
import { useLocaleStore } from '@/stores/locale'
import { copyText } from '@/utils/clipboard'
import { measurePerf } from '@/utils/perfMetrics'
import Icon from '@/components/ui/Icon.vue'

const props = defineProps<{
  value: unknown
  label: string
  defaultOpen?: boolean
}>()
const t = useLocaleStore().t
const open = ref(props.defaultOpen ?? false)
const copied = ref(false)
let resetTimer: ReturnType<typeof setTimeout> | undefined

const pretty = computed(() => {
  if (typeof props.value === 'string') return props.value
  return measurePerf(
    'json_block.render',
    () => {
      try {
        return JSON.stringify(props.value ?? null, null, 2)
      } catch {
        return String(props.value)
      }
    },
    { count: 1 },
  )
})

const preview = computed(() => {
  const flat = pretty.value.replace(/\s+/g, ' ').trim()
  return flat.length > 64 ? `${flat.slice(0, 64)}…` : flat
})

async function copy(): Promise<void> {
  await copyText(pretty.value)
  copied.value = true
  if (resetTimer) clearTimeout(resetTimer)
  resetTimer = setTimeout(() => {
    copied.value = false
  }, 1500)
}
</script>

<template>
  <div class="json-block">
    <div class="json-head">
      <button type="button" class="json-toggle" :aria-expanded="open" @click="open = !open">
        <Icon :name="open ? 'chevron-down' : 'chevron-right'" :size="11" />
        <span class="json-label">{{ label }}</span>
        <span v-if="!open" class="json-preview">{{ preview }}</span>
      </button>
      <button type="button" class="json-copy" :title="t('common.copy')" @click="copy">
        <Icon :name="copied ? 'check' : 'copy'" :size="11" />
        {{ copied ? t('ai.codeCopied') : t('common.copy') }}
      </button>
    </div>
    <pre v-if="open" class="json-body"><code>{{ pretty }}</code></pre>
  </div>
</template>

<style scoped>
.json-block {
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-code);
  overflow: hidden;
  min-width: 0;
}
.json-head {
  display: flex;
  align-items: center;
  gap: var(--sp-1);
  padding: 2px var(--sp-2);
  font-size: var(--fs-2xxs);
  color: var(--text-3);
}
.json-toggle {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 4px;
  border: none;
  background: transparent;
  color: inherit;
  cursor: pointer;
  text-align: left;
  padding: 0;
  font-size: inherit;
}
.json-label {
  flex: none;
  color: var(--text-2);
  font-weight: 600;
}
.json-preview {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-family: var(--font-mono, monospace);
}
.json-copy {
  flex: none;
  display: inline-flex;
  align-items: center;
  gap: 3px;
  border: none;
  background: transparent;
  color: var(--text-3);
  cursor: pointer;
  font-size: inherit;
  padding: 1px 3px;
  border-radius: var(--radius-sm);
}
.json-copy:hover {
  background: var(--bg-hover);
  color: var(--text-1);
}
.json-body {
  margin: 0;
  padding: var(--sp-2);
  max-height: 240px;
  overflow: auto;
  border-top: 1px solid var(--border);
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-2xxs);
  line-height: 1.55;
  color: var(--text-1);
  white-space: pre-wrap;
  word-break: break-word;
}
</style>
