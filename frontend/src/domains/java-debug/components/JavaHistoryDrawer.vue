<script setup lang="ts">
/**
 * JavaHistoryDrawer：调用历史抽屉（时间倒序）。
 *
 * 过滤：类 / 方法名文本搜索 + 状态筛选（全部 / 任务六七类状态）。
 * 每条：状态徽标 + 方法签名 + 耗时 + 时间；操作：重新执行（回填参数）/
 * 复制参数 / 删除。展开详情的参数做敏感键脱敏展示（原始值不动）。
 * 支持清空项目历史（Popconfirm 确认）。
 */
import { computed, ref, watch } from 'vue'
import Drawer from '@/components/ui/Drawer.vue'
import EmptyState from '@/components/ui/EmptyState.vue'
import Icon from '@/components/ui/Icon.vue'
import IconButton from '@/components/ui/IconButton.vue'
import Popconfirm from '@/components/ui/Popconfirm.vue'
import StatusBadge, { type StatusTone } from '@/components/ui/StatusBadge.vue'
import { useLocaleStore } from '@/stores/locale'
import { useToast } from '@/composables/useToast'
import { useMiyoApi } from '@/composables/useMiyoApi'
import { maskArgs, maskText } from '@/domains/java-debug/utils/mask'
import {
  classifyRecord,
  formatDuration,
  previewText,
  statusView,
  type InvocationCategory,
} from '@/domains/java-debug/utils/invocation'
import type { JavaInvocationRecord } from '@/types/miyoApi.d'
import { errorText } from '@/utils/errorText'

const props = defineProps<{
  open: boolean
  records: JavaInvocationRecord[]
  loading: boolean
}>()

const emit = defineEmits<{
  close: []
  rerun: [record: JavaInvocationRecord]
  changed: []
}>()

const locale = useLocaleStore()
const t = locale.t
const toast = useToast()
const api = useMiyoApi()

/** 展开中记录 id（点击行展开完整参数 / 异常）。 */
const expandedId = ref<string | null>(null)

// ---------- 搜索与状态过滤（任务六：七状态 + 分页展示） ----------
const search = ref('')
const statusFilter = ref<'all' | InvocationCategory>('all')
/** 大历史不一次性渲染全部条目；按需显示更多。 */
const PAGE_SIZE = 50
/** 与后端 miyo-storage::JAVA_INVOCATION_KEEP 保持一致（滚动清理上限）。 */
const HISTORY_KEEP = 200
const displayLimit = ref(PAGE_SIZE)

watch([() => props.open, () => props.records.length], () => {
  displayLimit.value = PAGE_SIZE
})

const filteredRecords = computed(() => {
  const term = search.value.trim().toLowerCase()
  return props.records.filter((r) => {
    if (statusFilter.value !== 'all' && classifyRecord(r) !== statusFilter.value) return false
    if (!term) return true
    return (
      r.class_name.toLowerCase().includes(term) ||
      r.method_id.toLowerCase().includes(term) ||
      r.method_signature.toLowerCase().includes(term)
    )
  })
})

const visibleRecords = computed(() => filteredRecords.value.slice(0, displayLimit.value))

function statusTone(record: JavaInvocationRecord): StatusTone {
  return statusView(classifyRecord(record)).tone
}

function statusLabel(record: JavaInvocationRecord): string {
  return t(statusView(classifyRecord(record)).labelKey)
}

/** 展开详情的参数文本（对象键脱敏 + 长度上限；落库原始值不动）。 */
function argsText(record: JavaInvocationRecord): string {
  try {
    const masked = maskArgs(record.arguments ?? [])
    return previewText(masked).text
  } catch {
    return maskText(String(record.arguments))
  }
}

/** 异常消息 / 堆栈中的明文凭据脱敏。 */
function exceptionText(record: JavaInvocationRecord): string {
  const exc = record.exception
  if (!exc) return ''
  const head = `${exc.exception_type}: ${exc.message ?? ''}`
  const stack = (exc.stack_trace ?? []).join('\n')
  return maskText(`${head}\n${stack}`)
}

async function copyArgs(record: JavaInvocationRecord): Promise<void> {
  try {
    await navigator.clipboard.writeText(argsText(record))
    toast.success(t('java.copied'))
  } catch {
    toast.error(t('java.copyFailed'))
  }
}

async function remove(record: JavaInvocationRecord): Promise<void> {
  try {
    await api.deleteJavaInvocation(record.id)
    toast.success(t('java.historyDeleted'))
    emit('changed')
  } catch (e) {
    toast.error(errorText(e))
  }
}

async function clearAll(): Promise<void> {
  const projectId = props.records[0]?.project_id
  if (!projectId) return
  try {
    await api.clearJavaHistory(projectId)
    toast.success(t('java.historyCleared'))
    emit('changed')
  } catch (e) {
    toast.error(errorText(e))
  }
}

function fmtTime(record: JavaInvocationRecord): string {
  try {
    return new Date(record.created_at).toLocaleString()
  } catch {
    return record.created_at
  }
}
</script>

<template>
  <Drawer :open="open" :title="t('java.historyTitle')" width="480px" @close="emit('close')">
    <div class="jhd-toolbar">
      <span class="jhd-count">{{ t('java.historyCount', { count: records.length }) }}</span>
      <Popconfirm v-if="records.length > 0" :confirm-text="t('java.historyClearConfirm')" @confirm="clearAll">
        <button type="button" class="miyo-btn">
          <Icon name="trash" :size="12" />
          {{ t('java.historyClear') }}
        </button>
      </Popconfirm>
    </div>
    <p class="jhd-limit" data-testid="java6-history-limit">
      {{ t('java6.historyLimit', { keep: HISTORY_KEEP, shown: visibleRecords.length, total: records.length }) }}
    </p>

    <!-- 搜索 + 状态过滤 -->
    <div v-if="records.length > 0" class="jhd-filters">
      <input
        v-model="search"
        class="miyo-input jhd-search"
        type="search"
        :placeholder="t('java.historySearch')"
        data-testid="java-history-search"
      />
      <select v-model="statusFilter" class="miyo-input jhd-status" data-testid="java-history-status">
        <option value="all">{{ t('java.historyFilterAll') }}</option>
        <option value="success">{{ t('java.historyFilterSuccess') }}</option>
        <option value="business_exception">{{ t('java6.historyFilterBusiness') }}</option>
        <option value="timeout">{{ t('java6.historyFilterTimeout') }}</option>
        <option value="failed">{{ t('java6.historyFilterFailed') }}</option>
        <option value="cancelled">{{ t('java6.historyFilterCancelled') }}</option>
        <option value="disconnected">{{ t('java6.historyFilterDisconnected') }}</option>
        <option value="param_error">{{ t('java6.historyFilterParamError') }}</option>
      </select>
    </div>

    <EmptyState
      v-if="!loading && records.length === 0"
      icon="history"
      :title="t('java.historyEmptyTitle')"
      :description="t('java.historyEmptyDesc')"
    />
    <EmptyState
      v-else-if="records.length > 0 && filteredRecords.length === 0"
      icon="search"
      :title="t('java.historyEmptyTitle')"
      :description="t('java.historySearch')"
    />

    <ul class="jhd-list" data-testid="java-history-list">
      <li v-for="r in visibleRecords" :key="r.id">
        <article
          class="jhd-item"
          :class="{ expanded: expandedId === r.id }"
          @click="expandedId = expandedId === r.id ? null : r.id"
        >
          <div class="jhd-row">
            <StatusBadge :tone="statusTone(r)" :label="statusLabel(r)" />
            <span class="jhd-method" :title="r.method_id">{{ r.method_signature || r.method_id }}</span>
            <span v-if="r.duration_ms != null" class="jhd-duration">{{ formatDuration(r.duration_ms) }}</span>
          </div>
          <div class="jhd-row jhd-meta">
            <span class="jhd-time">{{ fmtTime(r) }}</span>
            <span class="jhd-actions" @click.stop>
              <IconButton name="play" :title="t('java6.historyRestore')" @click="emit('rerun', r)" />
              <IconButton name="copy" :title="t('java.historyCopyArgs')" @click="copyArgs(r)" />
              <IconButton name="trash" tone="danger" :title="t('common.delete')" @click="remove(r)" />
            </span>
          </div>
          <div v-if="expandedId === r.id" class="jhd-detail">
            <pre class="jhd-json">{{ argsText(r) }}</pre>
            <template v-if="r.exception">
              <p class="jhd-exc-type">{{ r.exception.exception_type }}</p>
              <pre class="jhd-json jhd-json-exc">{{ exceptionText(r) }}</pre>
            </template>
          </div>
        </article>
      </li>
    </ul>
    <button
      v-if="filteredRecords.length > displayLimit"
      type="button"
      class="miyo-btn jhd-more"
      data-testid="java6-history-more"
      @click="displayLimit += PAGE_SIZE"
    >{{ t('java6.historyShowMore') }}</button>
  </Drawer>
</template>

<style scoped>
.jhd-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 0 0 10px;
}
.jhd-count {
  font-size: var(--fs-xs);
  color: var(--text-3);
}
.jhd-limit {
  margin: -4px 0 8px;
  font-size: var(--fs-2xxs);
  color: var(--text-3);
}
.jhd-more {
  align-self: center;
  font-size: var(--fs-xs);
  margin-top: 8px;
}
.jhd-filters {
  display: flex;
  gap: 8px;
  padding: 0 0 10px;
}
.jhd-search {
  flex: 1;
  min-width: 0;
}
.jhd-status {
  width: 96px;
  flex-shrink: 0;
}
.jhd-list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.jhd-item {
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  padding: 8px 10px;
  cursor: pointer;
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.jhd-item:hover {
  background: var(--bg-hover);
}
.jhd-row {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}
.jhd-method {
  flex: 1;
  min-width: 0;
  font-size: var(--fs-xs);
  font-family: var(--font-mono, monospace);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text-1);
}
.jhd-duration {
  font-size: var(--fs-xxs);
  color: var(--text-3);
  font-family: var(--font-mono, monospace);
}
.jhd-meta {
  justify-content: space-between;
}
.jhd-time {
  font-size: var(--fs-xxs);
  color: var(--text-3);
}
.jhd-actions {
  display: inline-flex;
  gap: 2px;
}
.jhd-detail {
  border-top: 1px solid var(--border);
  padding-top: 6px;
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.jhd-json {
  margin: 0;
  padding: 8px;
  border-radius: var(--radius-sm);
  background: var(--bg-elevated);
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-xxs);
  line-height: 1.5;
  white-space: pre-wrap;
  word-break: break-word;
  max-height: 220px;
  overflow: auto;
  color: var(--text-2);
}
.jhd-json-exc {
  color: var(--danger, #ef4444);
}
.jhd-exc-type {
  margin: 0;
  font-size: var(--fs-xs);
  color: var(--danger, #ef4444);
  font-family: var(--font-mono, monospace);
}
</style>
