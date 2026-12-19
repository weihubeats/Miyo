<script setup lang="ts">
/**
 * JavaResultPanel：右侧执行结果面板（任务六重构）。
 *
 * 五视图：返回结果 / 异常堆栈 / 耗时分析 / 输入参数 / 原始数据；调用历史
 * 单独折叠区（最近 10 条快速重跑）。七状态统一由 invocation 纯函数分类：
 * 成功、业务异常、超时、失败、已取消、连接断开、参数错误。
 *
 * 大 JSON 不渲染完整树：超阈值只显示预览 + 手动展开；复制 / 导出仍用完整内容。
 * 异常堆栈业务代码优先，框架 / 运行时帧可展开查看；输入参数与原始数据脱敏展示。
 */
import { computed, ref, watch } from 'vue'
import EmptyState from '@/components/ui/EmptyState.vue'
import Icon from '@/components/ui/Icon.vue'
import IconButton from '@/components/ui/IconButton.vue'
import JsonTree from '@/components/ui/JsonTree.vue'
import Skeleton from '@/components/ui/Skeleton.vue'
import Spinner from '@/components/ui/Spinner.vue'
import StatusBadge, { type StatusTone } from '@/components/ui/StatusBadge.vue'
import Tabs, { type TabItem } from '@/components/ui/Tabs.vue'
import { useLocaleStore } from '@/stores/locale'
import { useToast } from '@/composables/useToast'
import { maskArgs } from '@/domains/java-debug/utils/mask'
import {
  classifyRecord,
  classifyResponse,
  formatDuration,
  fullStack,
  previewText,
  prioritizeStack,
  resultKind,
  resultText,
  statusView,
  timingBreakdown,
  type InvocationCategory,
} from '@/domains/java-debug/utils/invocation'
import type {
  JavaAgentAdapterReport,
  JavaAgentInvokeResponse,
  JavaInvokeResponse,
  JavaInvocationRecord,
  JavaParamInfo,
} from '@/types/miyoApi.d'

const props = defineProps<{
  response: JavaInvokeResponse | null
  startedAt: number | null
  argsJson: string
  /** 形参元数据（脱敏按名匹配用）。 */
  params: JavaParamInfo[]
  invoking: boolean
  /** 最近调用记录（历史折叠区快速重跑）。 */
  history: JavaInvocationRecord[]
  /** 链路层调用错误（参数错误 / 连接断开等；没有结构化 response 时展示）。 */
  invokeError?: string | null
}>()

const emit = defineEmits<{
  /** 快速重跑（回填参数 + 选类选方法）。 */
  rerun: [record: JavaInvocationRecord]
}>()

const locale = useLocaleStore()
const t = locale.t
const toast = useToast()

const activeTab = ref('result')
const rawMode = ref(false)
const resultExpanded = ref(false)
const rawExpanded = ref(false)
const showFullStack = ref(false)
const historyOpen = ref(false)

const category = computed<InvocationCategory>(() =>
  classifyResponse(props.response, props.invokeError, props.invoking),
)
const view = computed(() => statusView(category.value))
const statusTone = computed<StatusTone>(() => view.value.tone)
const statusLabel = computed(() => t(view.value.labelKey))
const statusDetail = computed(() => t(view.value.detailKey))

/** 新响应 / 错误到达：异常自动切堆栈；参数错误切回结果视图看原因。 */
watch([() => props.response, () => props.invokeError], ([next, error]) => {
  resultExpanded.value = false
  rawExpanded.value = false
  showFullStack.value = false
  if (error) {
    activeTab.value = 'result'
  } else if (next) {
    activeTab.value = next.exception ? 'exception' : 'result'
  }
}, { immediate: true })

const tabs = computed<TabItem[]>(() => {
  const hasException = !!props.response?.exception
  return [
    { key: 'result', label: t('java.tabResult') },
    { key: 'exception', label: t('java.tabException'), count: hasException ? 1 : 0 },
    { key: 'timing', label: t('java6.tabTiming') },
    { key: 'args', label: t('java.tabArgs') },
    { key: 'raw', label: t('java6.tabRaw') },
  ]
})

/** 输入参数展示：按形参名 + 对象键脱敏。 */
const maskedArgs = computed<unknown>(() => {
  try {
    const parsed = JSON.parse(props.argsJson || '[]') as unknown
    return maskArgs(parsed, props.params.map((p) => p.name))
  } catch {
    return props.argsJson
  }
})

const maskedArgsText = computed(() => {
  let parsed: unknown = []
  try {
    parsed = JSON.parse(props.argsJson || '[]')
  } catch {
    return props.argsJson
  }
  const masked = maskedArgs.value
  const hasMasked = JSON.stringify(masked) !== JSON.stringify(parsed)
  const text = JSON.stringify(masked, null, 2)
  return hasMasked ? `${text}\n\n${t('java.argsMasked')}` : text
})

/** 返回值 JSON 文本（Raw 模式 / 复制 / 导出用）。 */
const resultTextValue = computed(() => resultText(props.response?.result))
const resultType = computed(() =>
  t(
    {
      void: 'java6.resultVoid',
      null: 'java6.resultNull',
      string: 'java6.resultString',
      number: 'java6.resultNumber',
      boolean: 'java6.resultBoolean',
      array: 'java6.resultArray',
      object: 'java6.resultObject',
    }[resultKind(props.response?.result, props.response?.void === true)],
  ),
)
const isStructuredResult = computed(() =>
  ['array', 'object'].includes(resultKind(props.response?.result, props.response?.void === true)),
)
const resultPreview = computed(() => previewText(props.response?.result))
const showFullResult = computed(() => !resultPreview.value.truncated || resultExpanded.value)

/** 原始数据：完整响应 + 脱敏后的入参（不把密码明文放进展示层）。 */
const rawResponse = computed(() => {
  if (!props.response) return null
  return { ...props.response, arguments_masked: maskedArgs.value }
})
const rawPreview = computed(() => previewText(rawResponse.value))
const showFullRaw = computed(() => !rawPreview.value.truncated || rawExpanded.value)
const rawText = computed(() => JSON.stringify(rawResponse.value, null, 2))

/** 导出结果文件。 */
async function exportResult(): Promise<void> {
  if (!resultTextValue.value) return
  try {
    const { save } = await import('@tauri-apps/plugin-dialog')
    const path = await save({
      defaultPath: `java-result-${Date.now()}.json`,
      filters: [{ name: 'JSON', extensions: ['json'] }],
    })
    if (!path) return
    await import('@/composables/useMiyoApi').then(({ useMiyoApi }) =>
      useMiyoApi().writeTextFile(path, resultTextValue.value),
    )
    toast.success(t('java.exported'))
  } catch {
    toast.error(t('java.exportFailed'))
  }
}

async function copy(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text)
    toast.success(t('java.copied'))
  } catch {
    toast.error(t('java.copyFailed'))
  }
}

const infoRows = computed(() => {
  const r = props.response
  if (!r) return []
  const rows: Array<{ label: string; value: string }> = []
  rows.push({ label: t('java.infoStatus'), value: statusLabel.value })
  rows.push({ label: t('java6.methodSignature'), value: r.method_signature || r.method_id })
  if (r.class_name) rows.push({ label: t('java6.className'), value: r.class_name })
  if (r.method_name) rows.push({ label: t('java6.methodName'), value: r.method_name })
  if (r.param_count != null) rows.push({ label: t('java6.paramCount'), value: String(r.param_count) })
  if (r.return_type) rows.push({ label: t('java6.returnType'), value: r.return_type })
  if (r.return_generic && r.return_generic !== r.return_type) {
    rows.push({ label: t('java6.returnGeneric'), value: r.return_generic })
  }
  if (r.thread_name) {
    rows.push({
      label: t('java6.thread'),
      value: r.thread_id != null ? `${r.thread_name} (#${r.thread_id})` : r.thread_name,
    })
  }
  if (r.pid != null && r.pid > 0) rows.push({ label: t('java6.jvmPid'), value: String(r.pid) })
  if (r.duration_ms != null) {
    rows.push({ label: t('java6.timingTotal'), value: formatDuration(r.duration_ms) })
  }
  if (r.prepare_ms != null) {
    rows.push({ label: t('java6.timingPrepare'), value: formatDuration(r.prepare_ms) })
  }
  if (r.invoke_ms != null) {
    rows.push({ label: t('java6.timingInvoke'), value: formatDuration(r.invoke_ms) })
  }
  if (props.startedAt != null) {
    rows.push({ label: t('java.infoStarted'), value: new Date(props.startedAt).toLocaleString() })
  }
  if (r.started_at) rows.push({ label: t('java.infoRuntimeStarted'), value: r.started_at })
  if (r.finished_at) rows.push({ label: t('java.infoFinished'), value: r.finished_at })
  if (r.invocation_id) rows.push({ label: t('java.infoInvocationId'), value: r.invocation_id })
  return rows
})

const timingRows = computed(() => {
  if (!props.response) return []
  const total = props.response.duration_ms
  return timingBreakdown(props.response).map((row) => ({
    label: t(
      { prepare: 'java6.timingPrepare', invoke: 'java6.timingInvoke', other: 'java6.timingOther' }[
        row.key
      ],
    ),
    value: formatDuration(row.ms),
    ratio: total && total > 0 ? Math.min(100, Math.round((row.ms / total) * 100)) : 0,
  }))
})

const exceptionGroups = computed(() => {
  const exc = props.response?.exception
  if (!exc) return null
  return prioritizeStack(exc.stack_trace ?? [])
})

const exceptionCopyText = computed(() => {
  const exc = props.response?.exception
  if (!exc) return ''
  const groups = exceptionGroups.value
  const stack = groups ? fullStack(groups).join('\n') : exc.stack_trace.join('\n')
  return `${exc.exception_type}: ${exc.message ?? ''}\n${stack}`
})

function recordCategory(record: JavaInvocationRecord): InvocationCategory {
  return classifyRecord(record)
}

function recordLabel(record: JavaInvocationRecord): string {
  return t(statusView(recordCategory(record)).labelKey)
}

function recordTone(record: JavaInvocationRecord): StatusTone {
  return statusView(recordCategory(record)).tone
}

/** 参数适配器执行报告（attach 调用返回：Mock 状态 / acknowledge 调用 / 响应捕获）。 */
const adapterReports = computed<JavaAgentAdapterReport[]>(() => {
  const response = props.response as JavaAgentInvokeResponse | null
  return response?.adapter_reports ?? []
})

function adapterRaw(report: JavaAgentAdapterReport): string {
  try {
    return JSON.stringify(report, null, 2)
  } catch {
    return String(report)
  }
}

function adapterKeyRows(report: JavaAgentAdapterReport): Array<{ label: string; value: string }> {
  const rows: Array<{ label: string; value: string }> = []
  const push = (label: string, value: unknown): void => {
    if (value === undefined || value === null) return
    rows.push({
      label,
      value: typeof value === 'string' ? value : JSON.stringify(value),
    })
  }
  const yesNo = (value: unknown): string => (value === true ? t('java5.yes') : t('java5.no'))
  switch (report.adapter) {
    case 'kafka_acknowledgment':
      push(t('java5.adapterAckCount'), report.acknowledge_count)
      push(t('java5.adapterAcknowledged'), yesNo(report.acknowledged))
      push(t('java5.adapterFailed'), yesNo(report.failed))
      push(t('java5.adapterCalls'), report.calls)
      break
    case 'kafka_consumer_record':
    case 'kafka_producer_record':
      push(t('java5.adapterTopic'), report.topic)
      push(t('java5.adapterPartition'), report.partition)
      push(t('java5.adapterOffset'), report.offset)
      break
    case 'servlet_request':
      push(t('java5.adapterMethod'), report.method)
      push(t('java5.adapterUri'), report.uri)
      push(t('java5.adapterBodyLength'), report.body_length)
      break
    case 'servlet_response':
      push(t('java5.adapterStatus'), report.status)
      push(t('java5.adapterContentType'), report.content_type)
      push(t('java5.adapterBody'), report.body)
      push(t('java5.adapterHeaders'), report.headers)
      break
    case 'servlet_session':
      push(t('java5.adapterSessionId'), report.session_id)
      push(t('java5.adapterInvalidated'), yesNo(report.invalidated))
      push(t('java5.adapterAttributes'), report.attributes)
      break
    case 'interface_mock':
      push(t('java5.adapterInterface'), report.interface)
      push(t('java5.adapterCalls'), report.calls)
      break
    case 'spring_application_context':
      push(t('java5.adapterContextClass'), report.context_class)
      break
    case 'spring_message':
      push(t('java5.adapterPayloadType'), report.payload_type)
      break
    default:
      break
  }
  return rows
}
</script>

<template>
  <section class="jrp">
    <div class="jrp-head">
      <div class="jrp-head-status">
        <StatusBadge :tone="statusTone" :label="statusLabel" dot />
        <span v-if="response?.duration_ms != null" class="jrp-chip">
          {{ formatDuration(response.duration_ms) }}
        </span>
        <span v-if="response?.exception" class="jrp-exc-chip" :title="response.exception.exception_type">
          <Icon name="alert-triangle" :size="11" />
          {{ t('java.resultExceptionBadge') }}
        </span>
        <span v-if="response?.result_truncated" class="jrp-truncated">
          <Icon name="alert-triangle" :size="12" />
          {{ t('java.resultTruncated') }}
        </span>
      </div>
      <span class="jrp-head-actions">
        <IconButton
          v-if="response"
          :name="rawMode ? 'list' : 'code'"
          :title="rawMode ? t('java.treeMode') : t('java.rawMode')"
          @click="rawMode = !rawMode"
        />
        <IconButton
          v-if="resultTextValue"
          name="copy"
          :title="t('common.copy')"
          @click="copy(resultTextValue)"
        />
        <IconButton
          v-if="resultTextValue"
          name="download"
          :title="t('java.export')"
          @click="exportResult"
        />
      </span>
    </div>

    <div class="jrp-summary">
      <span class="jrp-summary-label">{{ t('java.resultSummaryMethod') }}</span>
      <span class="jrp-summary-method" :title="response?.method_signature || response?.method_id">
        {{ response?.method_signature || response?.method_id || '—' }}
      </span>
    </div>
    <p class="jrp-status-detail" data-testid="java6-status-detail">{{ statusDetail }}</p>
    <div v-if="invokeError" class="jrp-error" data-testid="java6-invoke-error">
      <Icon name="alert-triangle" :size="12" />
      <span>{{ t('java6.invokeError') }}：{{ invokeError }}</span>
    </div>

    <!-- 参数适配器执行报告（Mock 必须显式标注，避免被误认为真实上下文） -->
    <div v-if="adapterReports.length > 0" class="jrp-adapters" data-testid="java-adapter-reports">
      <div class="jrp-adapters-head">
        <Icon name="beaker" :size="12" />
        <span>{{ t('java5.adapterReportsTitle') }}</span>
      </div>
      <ul class="jrp-adapter-list">
        <li
          v-for="(report, ri) in adapterReports"
          :key="ri"
          class="jrp-adapter-item"
          :data-testid="`java-adapter-report-${report.adapter}`"
        >
          <div class="jrp-adapter-item-head">
            <span class="jrp-adapter-name">{{ report.adapter }}</span>
            <span v-if="report.mock === true" class="jrp-adapter-mock">
              {{ t('java5.adapterMockBadge') }}
            </span>
            <span v-else-if="report.mock === false" class="jrp-adapter-real">
              {{ t('java5.adapterRealBadge') }}
            </span>
          </div>
          <p v-if="report.note" class="jrp-adapter-note">{{ report.note }}</p>
          <dl v-if="adapterKeyRows(report).length > 0" class="jrp-adapter-rows">
            <template v-for="row in adapterKeyRows(report)" :key="row.label">
              <dt>{{ row.label }}</dt>
              <dd>{{ row.value }}</dd>
            </template>
          </dl>
          <details class="jrp-adapter-raw">
            <summary>{{ t('java5.adapterRawJson') }}</summary>
            <pre>{{ adapterRaw(report) }}</pre>
          </details>
        </li>
      </ul>
    </div>

    <Tabs v-model="activeTab" :tabs="tabs" size="sm" />

    <div class="jrp-body" data-testid="java-result-body">
      <!-- 1. 返回结果 -->
      <template v-if="activeTab === 'result'">
        <div v-if="invoking && !response" class="jrp-state" data-testid="java-result-loading">
          <div class="jrp-state-head">
            <Spinner :size="16" />
            <div class="jrp-state-text">
              <p class="jrp-state-title">{{ t('java.resultRunningTitle') }}</p>
              <p class="jrp-state-desc">{{ t('java.resultRunningDesc') }}</p>
            </div>
          </div>
          <Skeleton :lines="4" height="12px" />
        </div>
        <div v-else-if="!response" class="jrp-state" data-testid="java-result-empty">
          <EmptyState
            icon="play"
            :title="t('java.resultEmptyTitle')"
            :description="invokeError || t('java.resultEmptyDesc')"
            compact
          />
        </div>
        <div v-else class="jrp-result">
          <span class="jrp-type-chip" data-testid="java6-result-type">{{ resultType }}</span>
          <p v-if="category === 'business_exception' || category === 'failed'" class="jrp-state-desc">
            {{ statusDetail }}
          </p>
          <template v-if="resultKind(response.result, response.void === true) === 'void' || resultKind(response.result, response.void === true) === 'null'">
            <p class="jrp-hint">{{ resultType }}</p>
          </template>
          <template v-else-if="!isStructuredResult || (rawMode && showFullResult)">
            <pre class="jrp-raw" data-testid="java-result-scalar">{{ resultTextValue }}</pre>
          </template>
          <template v-else-if="!showFullResult">
            <p class="jrp-hint">{{ t('java6.resultLarge', { chars: resultPreview.totalChars, lines: resultPreview.totalLines }) }}</p>
            <pre class="jrp-raw" data-testid="java6-result-preview">{{ resultPreview.text }}</pre>
            <button
              type="button"
              class="miyo-btn jrp-mini"
              data-testid="java6-load-result"
              @click="resultExpanded = true"
            >{{ t('java6.loadFull') }}</button>
          </template>
          <template v-else>
            <p v-if="resultPreview.truncated" class="jrp-hint">{{ t('java6.previewOnly') }}</p>
            <JsonTree :data="response.result" />
          </template>
        </div>
      </template>

      <!-- 2. 异常堆栈：业务代码优先 -->
      <template v-else-if="activeTab === 'exception'">
        <div v-if="!exceptionGroups" class="jrp-state" data-testid="java6-no-exception">
          <EmptyState icon="check" :title="t('java.noException')" compact />
        </div>
        <div v-else class="jrp-exception">
          <div class="jrp-exc-head" data-testid="java-exception-head">
            <Icon name="alert-triangle" :size="14" />
            <span class="jrp-exc-type">{{ response?.exception?.exception_type }}</span>
            <IconButton
              name="copy"
              :title="t('common.copy')"
              @click="copy(exceptionCopyText)"
            />
          </div>
          <p v-if="response?.exception?.message" class="jrp-exc-message">
            {{ response.exception.message }}
          </p>
          <div class="jrp-stack-section">
            <h4 class="jrp-stack-title">{{ t('java6.stackBusiness') }}</h4>
            <pre class="jrp-exc-stack" data-testid="java6-stack-business">{{
              exceptionGroups.business.join('\n') || '—'
            }}</pre>
          </div>
          <button
            type="button"
            class="miyo-btn jrp-mini"
            data-testid="java6-stack-toggle"
            @click="showFullStack = !showFullStack"
          >{{ showFullStack ? t('java6.hideFullStack') : t('java6.showFullStack') }}</button>
          <template v-if="showFullStack">
            <div v-if="exceptionGroups.framework.length > 0" class="jrp-stack-section">
              <h4 class="jrp-stack-title">{{ t('java6.stackFramework') }}</h4>
              <pre class="jrp-exc-stack">{{ exceptionGroups.framework.join('\n') }}</pre>
            </div>
            <div v-if="exceptionGroups.runtime.length > 0" class="jrp-stack-section">
              <h4 class="jrp-stack-title">{{ t('java6.stackRuntime') }}</h4>
              <pre class="jrp-exc-stack">{{ exceptionGroups.runtime.join('\n') }}</pre>
            </div>
          </template>
          <p v-if="response?.exception?.stack_trace_truncated" class="jrp-hint">{{ t('java.resultTruncated') }}</p>
          <div v-if="response?.exception?.cause_chain.length" class="jrp-exc-causes">
            <pre class="jrp-exc-stack">{{ response.exception.cause_chain.join('\n') }}</pre>
          </div>
        </div>
      </template>

      <!-- 3. 耗时分析 + 执行信息 -->
      <template v-else-if="activeTab === 'timing'">
        <div v-if="!response" class="jrp-state">
          <EmptyState icon="clock" :title="t('java.resultEmptyTitle')" compact />
        </div>
        <template v-else>
          <p v-if="response.prepare_ms == null && response.invoke_ms == null" class="jrp-hint">
            {{ t('java6.noTiming') }}
          </p>
          <div v-else class="jrp-timing" data-testid="java6-timing">
            <div v-for="row in timingRows" :key="row.label" class="jrp-timing-row">
              <span class="jrp-timing-label">{{ row.label }}</span>
              <span class="jrp-timing-bar"><span :style="{ width: `${row.ratio}%` }" /></span>
              <span class="jrp-timing-value">{{ row.value }}</span>
            </div>
          </div>
          <dl class="jrp-info" data-testid="java6-info">
            <template v-for="row in infoRows" :key="row.label">
              <dt>{{ row.label }}</dt>
              <dd><span :title="row.value">{{ row.value }}</span></dd>
            </template>
          </dl>
        </template>
      </template>

      <!-- 4. 输入参数（脱敏） -->
      <template v-else-if="activeTab === 'args'">
        <pre class="jrp-raw" data-testid="java-result-args">{{ maskedArgsText }}</pre>
      </template>

      <!-- 5. 原始数据（完整响应，入参脱敏；大对象预览） -->
      <template v-else>
        <div v-if="!response" class="jrp-state">
          <EmptyState icon="code" :title="t('java6.noResponse')" compact />
        </div>
        <div v-else class="jrp-result">
          <p class="jrp-hint">{{ t('java6.rawResponse') }}</p>
          <pre class="jrp-raw" data-testid="java6-raw-response">{{
            showFullRaw ? rawText : rawPreview.text
          }}</pre>
          <button
            v-if="rawPreview.truncated && !rawExpanded"
            type="button"
            class="miyo-btn jrp-mini"
            data-testid="java6-load-raw"
            @click="rawExpanded = true"
          >{{ t('java6.loadFull') }}</button>
          <span class="jrp-head-actions">
            <IconButton name="copy" :title="t('common.copy')" @click="copy(rawText)" />
          </span>
        </div>
      </template>
    </div>

    <!-- 调用历史折叠区（最近 10 条） -->
    <div class="jrp-history-block">
      <button
        type="button"
        class="miyo-btn jrp-mini jrp-history-toggle"
        data-testid="java-result-history-toggle"
        @click="historyOpen = !historyOpen"
      >
        {{ t('java.tabHistory') }} ({{ history.length }})
      </button>
      <template v-if="historyOpen">
        <div v-if="history.length === 0" class="jrp-state">
          <EmptyState
            icon="history"
            :title="t('java.historyEmptyTitle')"
            :description="t('java.historyEmptyDesc')"
            compact
          />
        </div>
        <ul v-else class="jrp-history">
          <li v-for="h in history" :key="h.id" class="jrp-history-item">
            <StatusBadge :tone="recordTone(h)" :label="recordLabel(h)" />
            <span class="jrp-history-sig" :title="h.method_id">
              {{ h.method_signature || h.method_id }}
            </span>
            <span v-if="h.duration_ms != null" class="jrp-history-duration">{{ formatDuration(h.duration_ms) }}</span>
            <span class="jrp-history-time">{{ new Date(h.created_at).toLocaleTimeString() }}</span>
            <button
              type="button"
              class="miyo-btn jrp-history-rerun"
              :title="t('java.historyRerun')"
              @click="emit('rerun', h)"
            >
              {{ t('java.historyRerunShort') }}
            </button>
          </li>
        </ul>
      </template>
    </div>
  </section>
</template>

<style scoped>
.jrp {
  display: flex;
  flex-direction: column;
  gap: 8px;
  height: 100%;
  min-height: 0;
  padding: 10px 12px;
  background: var(--bg-panel);
}
.jrp-head {
  display: flex;
  align-items: center;
  gap: 8px;
  min-height: 24px;
  flex-shrink: 0;
}
.jrp-head-status {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
  min-width: 0;
  flex: 1;
}
.jrp-chip {
  font-size: var(--fs-xxs);
  font-family: var(--font-mono, monospace);
  padding: 1px 6px;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  color: var(--text-2);
  white-space: nowrap;
}
.jrp-exc-chip {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  font-size: var(--fs-2xxs);
  padding: 1px 6px;
  border-radius: var(--radius-pill);
  background: var(--danger-tint);
  color: var(--danger);
  white-space: nowrap;
}
.jrp-truncated,
.jrp-hint {
  font-size: var(--fs-xxs);
  color: var(--warning);
  margin: 0;
}
.jrp-status-detail {
  margin: 0;
  font-size: var(--fs-2xxs);
  color: var(--text-3);
  line-height: 1.5;
}
.jrp-error {
  display: flex;
  align-items: flex-start;
  gap: 6px;
  padding: 6px 8px;
  border: 1px solid var(--danger);
  border-radius: var(--radius-md);
  color: var(--danger);
  font-size: var(--fs-xxs);
  word-break: break-word;
}
.jrp-head-actions {
  margin-left: auto;
  display: inline-flex;
  gap: 4px;
  flex-shrink: 0;
}
.jrp-summary {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
  padding: 5px 8px;
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  flex-shrink: 0;
}
.jrp-summary-label {
  font-size: var(--fs-2xxs);
  color: var(--text-3);
  white-space: nowrap;
}
.jrp-summary-method {
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-xxs);
  color: var(--text-2);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  min-width: 0;
}
.jrp-body {
  flex: 1;
  min-height: 0;
  overflow: auto;
}
.jrp-state {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 6px 0;
}
.jrp-state-head {
  display: flex;
  align-items: flex-start;
  gap: 10px;
}
.jrp-state-text {
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.jrp-state-title {
  margin: 0;
  font-size: var(--fs-xs);
  font-weight: 600;
  color: var(--text-1);
}
.jrp-state-desc {
  margin: 0;
  font-size: var(--fs-xxs);
  color: var(--text-3);
  line-height: 1.5;
}
.jrp-result {
  min-height: 0;
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.jrp-type-chip {
  align-self: flex-start;
  font-size: var(--fs-2xxs);
  padding: 1px 6px;
  border-radius: var(--radius-pill);
  background: var(--bg-hover);
  color: var(--text-2);
}
.jrp-mini {
  align-self: flex-start;
  font-size: var(--fs-xxs);
  padding: 3px 8px;
}
.jrp-raw {
  margin: 0;
  padding: 10px;
  border-radius: var(--radius-md);
  background: var(--bg-code);
  border: 1px solid var(--border);
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-xxs);
  line-height: 1.55;
  white-space: pre-wrap;
  word-break: break-word;
  color: var(--text-1);
  max-height: 420px;
  overflow: auto;
}
.jrp-exception {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.jrp-exc-head {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 7px 9px;
  border-radius: var(--radius-md);
  background: var(--danger-tint);
  color: var(--danger);
  font-size: var(--fs-xs);
  font-weight: 600;
}
.jrp-exc-type {
  font-family: var(--font-mono, monospace);
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
}
.jrp-exc-message {
  margin: 0;
  font-size: var(--fs-xs);
  color: var(--text-1);
  padding: 0 2px;
  line-height: 1.55;
  word-break: break-word;
}
.jrp-stack-section {
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.jrp-stack-title {
  margin: 0;
  font-size: var(--fs-2xxs);
  color: var(--text-3);
  font-weight: 600;
}
.jrp-exc-stack {
  margin: 0;
  padding: 10px;
  border-radius: var(--radius-md);
  background: var(--bg-code);
  border: 1px solid var(--border);
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-xxs);
  line-height: 1.6;
  white-space: pre-wrap;
  word-break: break-word;
  color: var(--text-2);
}
.jrp-timing {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 4px 2px 10px;
}
.jrp-timing-row {
  display: grid;
  grid-template-columns: minmax(90px, 140px) minmax(0, 1fr) 72px;
  align-items: center;
  gap: 8px;
  font-size: var(--fs-xxs);
}
.jrp-timing-label,
.jrp-timing-value {
  color: var(--text-2);
}
.jrp-timing-value {
  font-family: var(--font-mono, monospace);
  text-align: right;
}
.jrp-timing-bar {
  height: 6px;
  border-radius: var(--radius-pill);
  background: var(--bg-hover);
  overflow: hidden;
}
.jrp-timing-bar > span {
  display: block;
  height: 100%;
  background: var(--accent);
}
.jrp-info {
  display: grid;
  grid-template-columns: max-content minmax(0, 1fr);
  gap: 7px 14px;
  margin: 0;
  padding: 4px 2px;
  font-size: var(--fs-xs);
}
.jrp-info dt {
  color: var(--text-3);
}
.jrp-info dd {
  margin: 0;
  color: var(--text-1);
  font-family: var(--font-mono, monospace);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.jrp-history-block {
  flex-shrink: 0;
  display: flex;
  flex-direction: column;
  gap: 6px;
  border-top: 1px solid var(--border);
  padding-top: 6px;
}
.jrp-history {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 4px;
  max-height: 200px;
  overflow-y: auto;
}
.jrp-history-item {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 6px 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  font-size: var(--fs-xxs);
}
.jrp-history-item:hover {
  background: var(--bg-hover);
}
.jrp-history-sig {
  flex: 1;
  min-width: 0;
  font-family: var(--font-mono, monospace);
  color: var(--text-1);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.jrp-history-duration,
.jrp-history-time {
  color: var(--text-3);
  font-size: var(--fs-2xxs);
  flex-shrink: 0;
}
.jrp-history-rerun {
  flex-shrink: 0;
  font-size: var(--fs-xxs);
  padding: 2px 8px;
}
.jrp-adapters {
  flex-shrink: 0;
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}
.jrp-adapters-head {
  display: flex;
  align-items: center;
  gap: 5px;
  font-size: var(--fs-xxs);
  font-weight: 600;
  color: var(--text-2);
}
.jrp-adapter-list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 6px;
  max-height: 220px;
  overflow-y: auto;
}
.jrp-adapter-item {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 6px 8px;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  font-size: var(--fs-xxs);
}
.jrp-adapter-item-head {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
}
.jrp-adapter-name {
  font-family: var(--font-mono, monospace);
  font-weight: 600;
  color: var(--text-1);
}
.jrp-adapter-mock,
.jrp-adapter-real {
  padding: 0 6px;
  border-radius: var(--radius-pill);
  font-size: var(--fs-2xxs);
}
.jrp-adapter-mock {
  background: var(--warning-tint);
  color: var(--warning);
}
.jrp-adapter-real {
  background: var(--success-tint);
  color: var(--success);
}
.jrp-adapter-note {
  margin: 0;
  color: var(--text-2);
  line-height: 1.5;
  word-break: break-word;
}
.jrp-adapter-rows {
  display: grid;
  grid-template-columns: max-content minmax(0, 1fr);
  gap: 3px 10px;
  margin: 0;
  font-size: var(--fs-2xxs);
}
.jrp-adapter-rows dt {
  color: var(--text-3);
}
.jrp-adapter-rows dd {
  margin: 0;
  color: var(--text-1);
  font-family: var(--font-mono, monospace);
  word-break: break-word;
}
.jrp-adapter-raw summary {
  cursor: pointer;
  color: var(--text-3);
  font-size: var(--fs-2xxs);
}
.jrp-adapter-raw pre {
  margin: 4px 0 0;
  padding: 6px;
  border-radius: var(--radius-sm);
  background: var(--bg-panel);
  color: var(--text-2);
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-2xxs);
  overflow-x: auto;
  white-space: pre-wrap;
  word-break: break-word;
}
</style>
