<script setup lang="ts">
/**
 * ToolCallCard：AI 工具调用卡（统一流式临时态与持久化 tool 消息）。
 * 折叠时只显示工具名 / 状态 / 耗时 / 参数与结果摘要；展开后查看完整 JSON
 * （各自可折叠、限高滚动、可复制），大结果不会撑满消息区域。
 */
import { computed, ref } from 'vue'
import { useLocaleStore } from '@/stores/locale'
import JsonBlock from './JsonBlock.vue'
import Icon from '@/components/ui/Icon.vue'

const props = defineProps<{
  name: string
  args?: unknown
  result?: unknown
  /** null = 正在执行 */
  ok?: boolean | null
  durationMs?: number | null
  /** 显式错误原因（优先于从 result 推断） */
  error?: string | null
  /** 显式状态（等待 / 运行 / 成功 / 失败 / 待审批 / 取消）；缺省从 ok 推断 */
  status?: 'pending' | 'running' | 'success' | 'failed' | 'approval' | 'cancelled'
}>()
const t = useLocaleStore().t
const expanded = ref(false)

const running = computed(() => props.ok == null)
const resolvedStatus = computed(() => {
  if (props.status) return props.status
  if (running.value) return 'running'
  if (props.ok) return 'success'
  const text = `${props.error ?? ''} ${typeof props.result === 'string' ? props.result : ''}`.toLowerCase()
  if (text.includes('cancel') || text.includes(t('ai.toolCancelled').toLowerCase())) return 'cancelled'
  return 'failed'
})
const stateLabel = computed(() => {
  switch (resolvedStatus.value) {
    case 'pending':
      return t('ai.toolPending')
    case 'approval':
      return t('ai.toolApproval')
    case 'success':
      return t('ai.toolDone')
    case 'failed':
      return t('ai.toolFailed')
    case 'cancelled':
      return t('ai.toolCancelled')
    default:
      return t('ai.toolRunning')
  }
})
const statusIcon = computed(() => {
  switch (resolvedStatus.value) {
    case 'pending':
    case 'approval':
      return 'clock'
    case 'success':
      return 'check'
    case 'cancelled':
      return 'x'
    default:
      return 'x'
  }
})

function isRecord(v: unknown): v is Record<string, unknown> {
  return !!v && typeof v === 'object' && !Array.isArray(v)
}

function shortValue(v: unknown): string {
  if (v == null) return '—'
  if (typeof v === 'string') return v.length > 48 ? `${v.slice(0, 48)}…` : v
  if (typeof v === 'number' || typeof v === 'boolean') return String(v)
  const raw = (() => {
    try {
      return JSON.stringify(v)
    } catch {
      return String(v)
    }
  })()
  return raw.length > 48 ? `${raw.slice(0, 48)}…` : raw
}

/** 参数摘要：a=1 · b=2（最多 3 组），无参数显示 —。 */
const argsSummary = computed(() => {
  const a = props.args
  if (!isRecord(a)) return a == null ? '—' : shortValue(a)
  const entries = Object.entries(a).filter(([, v]) => v !== undefined)
  if (!entries.length) return '—'
  return entries
    .slice(0, 3)
    .map(([k, v]) => `${k}=${shortValue(v)}`)
    .join(' · ')
})

/** 结果摘要：优先常见提示字段（error/message/summary），否则前几组键值。 */
const resultSummary = computed(() => {
  const r = props.result
  if (r == null) return running.value ? t('ai.toolRunning') : '—'
  if (!isRecord(r)) return shortValue(r)
  for (const key of ['error', 'message', 'summary']) {
    const v = r[key]
    if (typeof v === 'string' && v.trim()) return v
  }
  const entries = Object.entries(r).filter(([, v]) => v !== undefined)
  if (!entries.length) return '—'
  return entries
    .slice(0, 3)
    .map(([k, v]) => `${k}=${shortValue(v)}`)
    .join(' · ')
})

/** 错误原因：显式 error → result.error/message → 失败兜底文案。 */
const errorReason = computed(() => {
  if (props.ok !== false) return null
  if (props.error) return props.error
  const r = props.result
  if (typeof r === 'string' && r.trim()) return r
  if (isRecord(r)) {
    for (const key of ['error', 'message', 'reason', 'detail']) {
      const v = r[key]
      if (typeof v === 'string' && v.trim()) return v
      if (v && typeof v === 'object') return shortValue(v)
    }
  }
  return t('ai.toolFailed')
})

const durationLabel = computed(() => {
  const ms = props.durationMs
  if (typeof ms !== 'number' || !Number.isFinite(ms) || ms < 0) return null
  if (ms < 1000) return `${Math.max(0, Math.round(ms))}ms`
  return `${(ms / 1000).toFixed(1)}s`
})

const hasDetails = computed(() => props.args !== undefined || props.result !== undefined)
</script>

<template>
  <div class="tc-card" :class="`status-${resolvedStatus}`">
    <div class="tc-head">
      <span class="tc-glyph"><Icon name="terminal" :size="12" /></span>
      <span class="tc-name mono">{{ name }}</span>
      <span class="tc-state" :class="`is-${resolvedStatus}`">
        <span v-if="resolvedStatus === 'running'" class="tc-spin" />
        <Icon v-else :name="statusIcon" :size="11" />
        {{ stateLabel }}
      </span>
      <span v-if="durationLabel" class="tc-duration">{{ durationLabel }}</span>
      <button
        v-if="hasDetails"
        type="button"
        class="tc-expand"
        :title="expanded ? t('ai.toolCollapse') : t('ai.toolExpand')"
        :aria-expanded="expanded"
        @click="expanded = !expanded"
      >
        <Icon :name="expanded ? 'chevron-up' : 'chevron-down'" :size="12" />
      </button>
    </div>

    <div class="tc-summary">
      <div class="tc-summary-line">
        <span class="tc-summary-key">{{ t('ai.toolArgs') }}</span>
        <span class="tc-summary-val mono">{{ argsSummary }}</span>
      </div>
      <div class="tc-summary-line">
        <span class="tc-summary-key">{{ t('ai.toolResult') }}</span>
        <span class="tc-summary-val mono" :class="{ 'text-danger': ok === false }">
          {{ resultSummary }}
        </span>
      </div>
      <div v-if="errorReason" class="tc-error">
        <Icon name="alert-triangle" :size="11" />
        <span>{{ errorReason }}</span>
      </div>
    </div>

    <div v-if="expanded" class="tc-details">
      <JsonBlock :value="args ?? {}" :label="t('ai.toolArgs')" />
      <JsonBlock :value="result ?? null" :label="t('ai.toolResult')" />
    </div>
  </div>
</template>

<style scoped>
.tc-card {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 6px 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-panel);
  font-size: var(--fs-xxs);
  color: var(--text-2);
  min-width: 220px;
  max-width: 100%;
}
.tc-card.status-failed {
  border-color: color-mix(in srgb, var(--danger) 45%, var(--border));
}
.tc-card.status-approval {
  border-color: color-mix(in srgb, var(--warning) 55%, var(--border));
  background: color-mix(in srgb, var(--warning-tint) 45%, var(--bg-panel));
}
.tc-card.status-cancelled {
  opacity: 0.78;
}
.tc-head {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}
.tc-glyph {
  flex: none;
  display: inline-flex;
  color: var(--text-3);
}
.tc-name {
  flex: none;
  max-width: 46%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text-1);
  font-size: var(--fs-xxs);
  font-weight: 600;
}
.mono {
  font-family: var(--font-mono, monospace);
}
.tc-state {
  flex: none;
  display: inline-flex;
  align-items: center;
  gap: 3px;
  font-size: var(--fs-2xxs);
}
.tc-state.is-running {
  color: var(--accent);
}
.tc-state.is-pending {
  color: var(--text-3);
}
.tc-state.is-success {
  color: var(--success);
}
.tc-state.is-failed {
  color: var(--danger);
}
.tc-state.is-approval {
  color: var(--warning);
}
.tc-state.is-cancelled {
  color: var(--text-3);
}
.tc-duration {
  flex: none;
  color: var(--text-3);
  font-size: var(--fs-2xxs);
  font-variant-numeric: tabular-nums;
}
.tc-expand {
  margin-left: auto;
  flex: none;
  display: inline-flex;
  border: none;
  background: transparent;
  color: var(--text-3);
  cursor: pointer;
  padding: 1px;
  border-radius: var(--radius-sm);
}
.tc-expand:hover {
  background: var(--bg-hover);
  color: var(--text-1);
}
.tc-spin {
  width: 9px;
  height: 9px;
  border: 1.5px solid var(--border-strong);
  border-top-color: var(--accent);
  border-radius: 50%;
  animation: tc-spin 0.8s linear infinite;
}
@keyframes tc-spin {
  to {
    transform: rotate(360deg);
  }
}
.tc-summary {
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.tc-summary-line {
  display: flex;
  gap: 6px;
  min-width: 0;
}
.tc-summary-key {
  flex: none;
  color: var(--text-3);
  font-size: var(--fs-2xxs);
  min-width: 30px;
}
.tc-summary-val {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text-2);
  font-size: var(--fs-2xxs);
}
.tc-error {
  display: flex;
  align-items: flex-start;
  gap: 4px;
  color: var(--danger);
  font-size: var(--fs-2xxs);
  word-break: break-word;
}
.tc-details {
  display: flex;
  flex-direction: column;
  gap: 4px;
  margin-top: 2px;
}
.text-danger {
  color: var(--danger);
}
</style>
