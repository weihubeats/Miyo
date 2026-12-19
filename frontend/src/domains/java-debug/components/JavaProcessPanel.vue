<script setup lang="ts">
/**
 * JavaProcessPanel：本机 Java 进程发现与选择（Attach 工作台左栏）。
 *
 * 每个进程展示：进程名 / PID / Java 版本 / JVM 参数摘要 / 主类 / 工作目录 /
 * 启动时间 / Attach 支持。自动刷新（5s）与手动刷新共用 store 的扫描；
 * 「已连接」判定以会话表（attachedPids）为唯一真相来源，不读扫描快照的滞后
 * `attached` 字段。
 *
 * 不可 Attach 的进程给出分类后的明确原因（权限 / 非 HotSpot / 非 Java / 版本），
 * 无法归类时保留后端原始原因，不隐藏信息。
 */
import { computed, ref } from 'vue'
import Icon from '@/components/ui/Icon.vue'
import IconButton from '@/components/ui/IconButton.vue'
import StatusBadge, { type StatusTone } from '@/components/ui/StatusBadge.vue'
import { useLocaleStore } from '@/stores/locale'
import {
  attachErrorHintKey,
  attachErrorTitleKey,
  classifyBlockReason,
} from '@/domains/java-debug/utils/attachError'
import {
  displayNameOf,
  jvmArgsSummary,
  mainClassOf,
  workingDirOf,
} from '@/domains/java-debug/utils/processInfo'
import type { JavaProcessInfo, JavaProcessListSummary } from '@/types/miyoApi'

const props = defineProps<{
  summary: JavaProcessListSummary | null
  processes: JavaProcessInfo[]
  loading: boolean
  search: string
  activePid: number | null
  attachedPids: number[]
  autoRefresh: boolean
  componentsDownloading: boolean
  /** 可能属于当前项目的进程 pid（项目名 / 已保存方法类名启发式匹配）。 */
  likelyProjectPids?: number[]
  /** 最近成功连接的 pid（连接成功后记住）。 */
  recentPid?: number | null
  /** 最近一次扫描失败原因。 */
  scanError?: string | null
  /** pid → Agent 监听端口（已连接进程才有；旧后端可能为空）。 */
  sessionPorts?: Record<number, number | null>
}>()

const emit = defineEmits<{
  (e: 'update:search', value: string): void
  (e: 'update:autoRefresh', value: boolean): void
  (e: 'refresh'): void
  (e: 'select', pid: number): void
  (e: 'attach', pid: number): void
  (e: 'manualPid', pid: number): void
  (e: 'downloadComponents'): void
}>()

const t = useLocaleStore().t
const manualPid = ref('')
const manualError = ref('')

const manualPidNumber = computed(() => {
  const raw = manualPid.value.trim()
  if (!raw) return null
  const n = Number(raw)
  return Number.isInteger(n) && n > 0 ? n : null
})

function submitManualPid(): void {
  if (manualPidNumber.value == null) {
    manualError.value = t('java2.invalidPid')
    return
  }
  manualError.value = ''
  emit('manualPid', manualPidNumber.value)
}

/**
 * 进程的「已连接」判定：**会话表是唯一真相来源**。
 *
 * 实测缺陷（2026-11）：断开 agent 后左侧仍显示「已连接」。原因有两层：
 * 1. 这里只读 `p.attached`——它来自后端进程扫描快照，断开后要等下一轮 5s
 *    轮询才变（自动刷新关闭时永远不变）；
 * 2. 简单加 `|| p.attached` 兜底同样错：断开瞬间会话表已空、快照仍是旧值，
 *    OR 会把旧的 true 带回来。
 *
 * `attachedPids` 由 store 的会话表派生，`detach()` 返回即更新，因此它是唯一
 * 判据；扫描快照的 `attached` 不参与（它只是同一事实的滞后副本）。
 */
function isAttached(p: JavaProcessInfo): boolean {
  return props.attachedPids.includes(p.pid)
}

function statusTone(p: JavaProcessInfo): StatusTone {
  if (isAttached(p)) return 'ok'
  if (p.attachable) return 'wait'
  return 'fail'
}

function statusLabel(p: JavaProcessInfo): string {
  if (isAttached(p)) return t('java2.procAttached')
  if (p.attachable) return t('java2.procAttachable')
  return t('java2.procBlocked')
}

function portText(p: JavaProcessInfo): string {
  if (!isAttached(p)) return `${t('java2.procPort')} ${t('java2.procPortPending')}`
  const port = props.sessionPorts?.[p.pid]
  if (port == null || port === 0) return `${t('java2.procPort')} ${t('java2.procPortReady')}`
  return `${t('java2.procPort')} ${port}`
}

function isLikelyProject(p: JavaProcessInfo): boolean {
  return props.likelyProjectPids?.includes(p.pid) ?? false
}

function isRecent(p: JavaProcessInfo): boolean {
  return props.recentPid != null && props.recentPid === p.pid
}

function kindLabel(p: JavaProcessInfo): string {
  if (p.kind === 'jdk') return 'JDK'
  if (p.kind === 'jre') return 'JRE'
  return p.java_version || 'Java'
}

/** 不可 Attach 的本地化原因标题（无法归类时回退后端原始原因）。 */
function blockTitle(p: JavaProcessInfo): string {
  const kind = classifyBlockReason(p.attach_block_reason)
  if (!kind) return p.attach_block_reason ?? ''
  return t(attachErrorTitleKey(kind))
}

function blockHint(p: JavaProcessInfo): string {
  const kind = classifyBlockReason(p.attach_block_reason)
  if (!kind) return ''
  return t(attachErrorHintKey(kind))
}

function mainClassText(p: JavaProcessInfo): string {
  return mainClassOf(p) || t('java2.procUnknown')
}

function jvmArgsText(p: JavaProcessInfo): string {
  return jvmArgsSummary(p) || t('java2.procNoArgs')
}

function workDirText(p: JavaProcessInfo): string {
  return workingDirOf(p) || t('java2.procUnknown')
}

function startedText(p: JavaProcessInfo): string {
  return p.started_at?.trim() || p.elapsed?.trim() || t('java2.procUnknown')
}

function onItemKeydown(e: KeyboardEvent, pid: number): void {
  if (e.key === 'Enter' || e.key === ' ') {
    e.preventDefault()
    emit('select', pid)
  }
}
</script>

<template>
  <div class="jpp" data-testid="java-process-panel">
    <div class="jpp-toolbar">
      <input
        class="miyo-input jpp-search"
        type="text"
        :value="search"
        :placeholder="t('java2.procSearchPlaceholder')"
        data-testid="java-process-search"
        @input="emit('update:search', ($event.target as HTMLInputElement).value)"
      />
      <IconButton
        name="refresh"
        :title="t('java2.refresh')"
        :disabled="loading"
        data-testid="java-process-refresh"
        @click="emit('refresh')"
      />
    </div>

    <div class="jpp-subbar">
      <label class="jpp-autorefresh">
        <input
          type="checkbox"
          :checked="autoRefresh"
          data-testid="java-process-autorefresh"
          @change="emit('update:autoRefresh', ($event.target as HTMLInputElement).checked)"
        />
        <span>{{ t('java2.autoRefresh') }}</span>
      </label>
      <span v-if="loading" class="jpp-scanning" data-testid="java-process-scanning">
        {{ t('java2.connStateScanning') }}…
      </span>
    </div>

    <!-- 工具链诊断（无 JDK / jar 缺失时给出可操作提示） -->
    <div v-if="summary && !summary.launcher_ready" class="jpp-hint danger">
      {{ t('java2.jarMissing') }}
      <button
        class="miyo-btn miyo-btn-sm jpp-download-btn"
        type="button"
        :disabled="componentsDownloading"
        @click="emit('downloadComponents')"
      >
        {{
          componentsDownloading
            ? t('java2.componentsDownloading')
            : t('java2.componentsDownload')
        }}
      </button>
    </div>
    <div v-else-if="summary && summary.toolchain_count === 0" class="jpp-hint danger">
      {{ t('java2.noToolchain') }}
    </div>
    <div v-if="scanError" class="jpp-hint danger" data-testid="java-process-scan-error">
      {{ t('java2.scanError', { message: scanError }) }}
    </div>
    <div v-for="(hint, i) in summary?.hints ?? []" :key="i" class="jpp-hint">{{ hint }}</div>

    <div class="jpp-list" data-testid="java-process-list">
      <div v-if="loading && processes.length === 0" class="jpp-empty" data-testid="java-process-scanning-empty">
        {{ t('java2.scanning') }}
      </div>
      <div v-else-if="processes.length === 0" class="jpp-empty">
        {{ t('java2.noProcesses') }}
      </div>
      <div
        v-for="p in processes"
        :key="p.pid"
        role="button"
        tabindex="0"
        class="jpp-item"
        :class="{ active: p.pid === activePid, attached: isAttached(p) }"
        :data-testid="`java-process-${p.pid}`"
        :title="p.attach_block_reason ?? p.command_line"
        @click="emit('select', p.pid)"
        @keydown="onItemKeydown($event, p.pid)"
      >
        <div class="jpp-item-top">
          <span class="jpp-name" data-testid="java-process-name">{{ displayNameOf(p) }}</span>
          <StatusBadge :tone="statusTone(p)" :label="statusLabel(p)" size="sm" />
        </div>

        <div class="jpp-item-meta">
          <span class="jpp-chip mono" data-testid="java-process-pid">PID {{ p.pid }}</span>
          <span
            class="jpp-chip mono"
            data-testid="java-process-port"
            :title="portText(p)"
          >{{ portText(p) }}</span>
          <span class="jpp-chip" data-testid="java-process-java">
            {{ t('java.chipJava') }} {{ p.java_version || kindLabel(p) }}
          </span>
          <span v-if="p.jvm_vendor" class="jpp-chip">{{ p.jvm_vendor }}</span>
          <span v-if="p.elapsed" class="jpp-chip">{{ p.elapsed }}</span>
          <span v-if="isLikelyProject(p)" class="jpp-chip tag-project" data-testid="java-process-likely">
            {{ t('java2.likelyProject') }}
          </span>
          <span v-if="isRecent(p)" class="jpp-chip tag-recent" data-testid="java-process-recent">
            {{ t('java2.recentTitle') }}
          </span>
        </div>

        <dl class="jpp-detail">
          <div class="jpp-field">
            <dt>{{ t('java2.procMainClass') }}</dt>
            <dd class="mono" :title="mainClassOf(p)" data-testid="java-process-main-class">
              {{ mainClassText(p) }}
            </dd>
          </div>
          <div class="jpp-field">
            <dt>{{ t('java2.procJvmArgs') }}</dt>
            <dd class="mono" :title="jvmArgsText(p)" data-testid="java-process-jvm-args">
              {{ jvmArgsText(p) }}
            </dd>
          </div>
          <div class="jpp-field">
            <dt>{{ t('java2.procWorkDir') }}</dt>
            <dd class="mono" :title="workDirText(p)" data-testid="java-process-workdir">
              {{ workDirText(p) }}
            </dd>
          </div>
          <div class="jpp-field">
            <dt>{{ t('java2.procStarted') }}</dt>
            <dd class="mono" :title="startedText(p)" data-testid="java-process-started">
              {{ startedText(p) }}
            </dd>
          </div>
        </dl>

        <div
          v-if="!isAttached(p) && !p.attachable && p.attach_block_reason"
          class="jpp-block"
          data-testid="java-process-block-reason"
        >
          <div class="jpp-block-title">{{ blockTitle(p) }}</div>
          <div v-if="blockHint(p)" class="jpp-block-hint">{{ blockHint(p) }}</div>
        </div>

        <!-- 断开后要立刻恢复「连接」按钮：判定同样走 isAttached，
             否则要点一次才消失、再点一次才又出现（实测反馈） -->
        <div v-if="!isAttached(p) && p.attachable" class="jpp-item-actions">
          <button
            type="button"
            class="miyo-btn miyo-btn-sm miyo-btn-primary"
            data-testid="java-attach-btn"
            @click.stop="emit('attach', p.pid)"
          >
            <Icon name="plug" :size="12" />
            {{ t('java2.attach') }}
          </button>
        </div>
      </div>
    </div>

    <div class="jpp-manual">
      <input
        v-model="manualPid"
        class="miyo-input jpp-manual-input"
        type="text"
        inputmode="numeric"
        :placeholder="t('java2.manualPidPlaceholder')"
        data-testid="java-manual-pid"
        @keydown.enter="submitManualPid"
      />
      <button type="button" class="miyo-btn miyo-btn-sm" :disabled="manualPidNumber == null" @click="submitManualPid">
        {{ t('java2.manualProbe') }}
      </button>
      <span v-if="manualError" class="jpp-manual-error">{{ manualError }}</span>
    </div>
  </div>
</template>

<style scoped>
.jpp {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  gap: 8px;
  padding: 10px;
}
.jpp-toolbar {
  display: flex;
  gap: 6px;
  align-items: center;
}
.jpp-search {
  flex: 1;
  min-width: 0;
  height: 26px;
  font-size: var(--fs-xs);
}
.jpp-subbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}
.jpp-autorefresh {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: var(--fs-xxs);
  color: var(--text-2);
  cursor: pointer;
}
.jpp-scanning {
  font-size: var(--fs-2xxs);
  color: var(--accent);
  white-space: nowrap;
}
.jpp-hint {
  font-size: var(--fs-xxs);
  padding: 6px 8px;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  color: var(--text-2);
  line-height: 1.5;
}
.jpp-hint.danger {
  color: var(--danger);
  background: var(--danger-tint);
}
.jpp-download-btn {
  margin-top: 4px;
  display: inline-flex;
  width: auto;
}
.jpp-list {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.jpp-empty {
  font-size: var(--fs-xs);
  color: var(--text-2);
  padding: 16px 8px;
  text-align: center;
}
.jpp-item {
  display: flex;
  flex-direction: column;
  gap: 5px;
  padding: 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-elevated, transparent);
  cursor: pointer;
  text-align: left;
  color: var(--text-1);
  outline: none;
}
.jpp-item:hover {
  background: var(--bg-hover);
}
.jpp-item:focus-visible {
  border-color: var(--accent);
  box-shadow: 0 0 0 1px var(--accent-tint);
}
.jpp-item.active {
  border-color: var(--accent);
  background: var(--accent-tint);
}
.jpp-item.attached {
  border-left: 2px solid var(--success);
}
.jpp-item-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
}
.jpp-name {
  font-size: var(--fs-xs);
  font-weight: 600;
  font-family: var(--font-mono, monospace);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.jpp-item-meta {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
}
.jpp-chip {
  font-size: var(--fs-2xxs);
  padding: 1px 6px;
  border-radius: var(--radius-pill);
  background: var(--bg-hover);
  color: var(--text-2);
  white-space: nowrap;
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
}
.jpp-chip.mono {
  font-family: var(--font-mono, monospace);
}
.jpp-chip.tag-project {
  background: var(--accent-tint);
  color: var(--accent);
}
.jpp-chip.tag-recent {
  background: var(--success-tint, var(--bg-hover));
  color: var(--success);
}
.jpp-detail {
  margin: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 5px 6px;
  border-radius: var(--radius-sm);
  background: var(--bg-code);
}
.jpp-field {
  display: flex;
  align-items: baseline;
  gap: 6px;
  min-width: 0;
  font-size: var(--fs-2xxs);
  line-height: 1.45;
}
.jpp-field dt {
  color: var(--text-3);
  flex-shrink: 0;
  min-width: 52px;
}
.jpp-field dd {
  margin: 0;
  color: var(--text-2);
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.jpp-field dd.mono {
  font-family: var(--font-mono, monospace);
}
.jpp-block {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 5px 6px;
  border-radius: var(--radius-sm);
  background: var(--danger-tint);
  line-height: 1.45;
}
.jpp-block-title {
  font-size: var(--fs-2xxs);
  font-weight: 600;
  color: var(--danger);
}
.jpp-block-hint {
  font-size: var(--fs-2xxs);
  color: var(--text-2);
}
.jpp-item-actions {
  display: flex;
  justify-content: flex-end;
}
.jpp-item-actions .miyo-btn {
  display: flex;
  align-items: center;
  gap: 4px;
  width: auto;
}
.jpp-manual {
  display: flex;
  gap: 6px;
  align-items: center;
  flex-shrink: 0;
}
.jpp-manual-input {
  flex: 1;
  min-width: 0;
  height: 26px;
  font-size: var(--fs-xs);
}
.jpp-manual-error {
  font-size: var(--fs-2xxs);
  color: var(--danger);
  white-space: nowrap;
}
</style>
