<script setup lang="ts">
/**
 * ChatPanel：AI 对话（消息流 / 工具调用卡 / 副作用审批卡 / 会话管理 / 快捷提示）。
 * - 滚动：仅在用户贴近底部时跟随流式输出，向上阅读后暂停并出现「回到底部」提示；
 *   切换会话时记住 / 恢复各会话滚动位置。
 * - 会话：搜索 + 完整列表 + 切换 / 删除（二次确认）/ 当前高亮 / 新建。
 * - 工具与审批：信息密度更高的折叠卡，大 JSON 限高滚动 + 复制；审批展示风险与目标，
 *   提交期间禁用按钮，失败时由 store 自动恢复待审批状态。
 */
import { computed, nextTick, onMounted, ref, watch } from 'vue'
import { useLocaleStore } from '@/stores/locale'
import { useAiTestStore } from '@/domains/agent/stores/aiTest'
import { copyText } from '@/utils/clipboard'
import { recordPerf } from '@/utils/perfMetrics'
import ChatMarkdown from './ChatMarkdown.vue'
import ToolCallCard from './ToolCallCard.vue'
import JsonBlock from './JsonBlock.vue'
import Icon from '@/components/ui/Icon.vue'
import EmptyState from '@/components/ui/EmptyState.vue'
import type { AiMessageView } from '@/types/miyoApi.d'

const props = withDefaults(
  defineProps<{
    leftVisible?: boolean
    rightVisible?: boolean
  }>(),
  { leftVisible: true, rightVisible: true },
)
const emit = defineEmits<{
  'toggle-left': []
  'toggle-right': []
}>()

const t = useLocaleStore().t
const ai = useAiTestStore()
const perfDisplayStart = performance.now()
let firstDisplayRecorded = false

onMounted(() => {
  void nextTick(() => {
    if (firstDisplayRecorded) return
    firstDisplayRecorded = true
    requestAnimationFrame(() => {
      recordPerf('ai_chat.first_display', performance.now() - perfDisplayStart, {
        count: ai.messages.length,
      })
    })
  })
})

const input = ref('')
const scrollEl = ref<HTMLElement | null>(null)
const copiedMsgId = ref<string | null>(null)

const QUICK_PROMPTS = [
  'ai.quick.scenario',
  'ai.quick.cases',
  'ai.quick.coverage',
  'ai.quick.analyze',
] as const

function send(): void {
  const text = input.value.trim()
  if (!text || ai.streaming) return
  input.value = ''
  void ai.send(text)
}

async function copyMessage(msg: AiMessageView): Promise<void> {
  if (!msg.content) return
  await copyText(msg.content)
  copiedMsgId.value = msg.id
  setTimeout(() => {
    if (copiedMsgId.value === msg.id) copiedMsgId.value = null
  }, 1500)
}

// ---------- 会话管理 ----------
const sessionsOpen = ref(false)
const sessionQuery = ref('')
const deleteTargetId = ref<string | null>(null)
const deletingId = ref<string | null>(null)

const filteredSessions = computed(() => {
  const q = sessionQuery.value.trim().toLowerCase()
  const list = ai.sessions
  if (!q) return list
  return list.filter((s) => (s.title || t('ai.newChat')).toLowerCase().includes(q))
})

function sessionTitleOf(title: string | null | undefined): string {
  return title || t('ai.newChat')
}

async function chooseSession(id: string): Promise<void> {
  deleteTargetId.value = null
  sessionsOpen.value = false
  await ai.selectSession(id)
}

async function confirmDelete(id: string): Promise<void> {
  if (deletingId.value) return
  deletingId.value = id
  try {
    await ai.deleteSession(id)
  } finally {
    deletingId.value = null
    deleteTargetId.value = null
  }
}

function startNewSession(): void {
  deleteTargetId.value = null
  void ai.newSession()
}

// ---------- 消息阅读 / 智能滚动 ----------
const NEAR_BOTTOM_PX = 72
const LOAD_OLDER_THRESHOLD_PX = 80
const atBottom = ref(true)
const hasNewBelow = ref(false)
const loadingOlderFromPanel = ref(false)
/** 加载历史期间记录高度/位置，插入完成后恢复滚动锚点，避免视图跳动。 */
let historyAnchor: { height: number; top: number } | null = null
/** 切换会话时延后到消息加载完成后恢复的滚动位置。 */
let pendingRestoreTop: number | null = null
const savedScroll = new Map<string, number>()

const showJump = computed(() => !atBottom.value && hasNewBelow.value)

function isNearBottom(): boolean {
  const el = scrollEl.value
  if (!el) return true
  return el.scrollHeight - el.scrollTop - el.clientHeight <= NEAR_BOTTOM_PX
}

function onScroll(): void {
  const el = scrollEl.value
  if (!el) return
  atBottom.value = isNearBottom()
  if (atBottom.value) hasNewBelow.value = false
  if (ai.activeSessionId) savedScroll.set(ai.activeSessionId, el.scrollTop)
  if (
    el.scrollTop <= LOAD_OLDER_THRESHOLD_PX &&
    ai.hasOlderMessages &&
    !loadingOlderFromPanel.value
  ) {
    void loadOlderMessages()
  }
}

async function loadOlderMessages(): Promise<void> {
  if (loadingOlderFromPanel.value || ai.messagesLoadingOlder || !ai.hasOlderMessages) return
  const el = scrollEl.value
  if (!el) return
  historyAnchor = { height: el.scrollHeight, top: el.scrollTop }
  loadingOlderFromPanel.value = true
  try {
    await ai.loadOlderMessages()
  } finally {
    loadingOlderFromPanel.value = false
  }
  await nextTick()
  const anchor = historyAnchor
  if (el && anchor) {
    el.scrollTop = anchor.top + (el.scrollHeight - anchor.height)
    atBottom.value = isNearBottom()
    historyAnchor = null
  }
}

function scrollToBottom(): void {
  const el = scrollEl.value
  if (!el) return
  el.scrollTop = el.scrollHeight
  atBottom.value = true
  hasNewBelow.value = false
}

function jumpToBottom(): void {
  scrollToBottom()
}

watch(
  () => ai.activeSessionId,
  (newId, oldId) => {
    if (oldId && scrollEl.value) savedScroll.set(oldId, scrollEl.value.scrollTop)
    const saved = newId ? savedScroll.get(newId) : undefined
    pendingRestoreTop = saved ?? null
    historyAnchor = null
    loadingOlderFromPanel.value = false
    atBottom.value = pendingRestoreTop == null
    hasNewBelow.value = false
    void nextTick(() => {
      if (pendingRestoreTop == null) scrollToBottom()
    })
  },
)

/** 新消息 / 流式内容 / 工具卡 / 审批卡变化时：贴底则跟随，否则只提示有新内容。 */
watch(
  [
    () => ai.messages.length,
    () => ai.streamContent,
    () => ai.toolCards.length,
    () => ai.pendingApproval?.callId,
  ],
  async () => {
    await nextTick()
    if (historyAnchor != null) return
    if (pendingRestoreTop != null && scrollEl.value) {
      scrollEl.value.scrollTop = pendingRestoreTop
      pendingRestoreTop = null
      atBottom.value = isNearBottom()
      return
    }
    if (atBottom.value) scrollToBottom()
    else hasNewBelow.value = true
  },
)

// ---------- 持久化工具消息 → ToolCallCard ----------
interface ToolView {
  name: string
  args: unknown
  result: unknown
  ok: boolean
}
function parseJsonLike(raw: string | null | undefined): unknown {
  if (raw == null || raw === '') return null
  try {
    return JSON.parse(raw)
  } catch {
    return raw
  }
}
const toolViews = computed<Map<string, ToolView>>(() => {
  const calls = new Map<string, { name: string; args: unknown }>()
  const out = new Map<string, ToolView>()
  for (const m of ai.messages) {
    if (m.role === 'assistant' && Array.isArray(m.tool_calls)) {
      for (const call of m.tool_calls as { id?: string; function?: { name?: string; arguments?: string } }[]) {
        if (!call?.id) continue
        calls.set(call.id, {
          name: call.function?.name ?? 'tool',
          args: parseJsonLike(call.function?.arguments),
        })
      }
      continue
    }
    if (m.role !== 'tool') continue
    const call = calls.get(m.tool_call_id ?? '')
    const result = parseJsonLike(m.content)
    const errLike =
      typeof result === 'string'
        ? /"error"\s*:\s*"[^"]+/.test(result)
        : !!(result && typeof result === 'object' && 'error' in result && (result as { error?: unknown }).error)
    out.set(m.id, {
      name: call?.name ?? 'tool',
      args: call?.args ?? {},
      result,
      ok: !errLike,
    })
  }
  return out
})

// ---------- 待审批卡片 ----------
const approving = ref(false)

const pendingRisk = computed(() => ai.pendingApproval?.risk ?? 'write')
const pendingName = computed(() => ai.pendingApproval?.name ?? '')

const approvalProject = computed(() => ai.workspace.project?.name ?? ai.projectId ?? '—')
const approvalTarget = computed(() => {
  const args = ai.pendingApproval?.args
  if (!args || typeof args !== 'object' || Array.isArray(args)) return ''
  const obj = args as Record<string, unknown>
  const keys = [
    'scenarioId',
    'scenario_id',
    'runId',
    'run_id',
    'endpointId',
    'endpoint_id',
    'url',
    'path',
    'name',
  ]
  const parts: string[] = []
  for (const k of keys) {
    const v = obj[k]
    if (v != null && v !== '') parts.push(`${k}: ${String(v)}`)
  }
  if (parts.length) return parts.join(' · ')
  const first = Object.entries(obj).find(([, v]) => v != null && v !== '')
  return first ? `${first[0]}: ${String(first[1])}` : ''
})

async function submitApproval(approved: boolean): Promise<void> {
  if (approving.value) return
  approving.value = true
  try {
    await ai.approve(approved)
  } finally {
    approving.value = false
  }
}

const sessionTitle = computed(
  () => sessionTitleOf(ai.sessions.find((s) => s.id === ai.activeSessionId)?.title),
)

type ToolStatus = 'pending' | 'running' | 'success' | 'failed' | 'approval' | 'cancelled'
function statusFromOk(ok: boolean | null | undefined): ToolStatus {
  if (ok == null) return 'running'
  return ok ? 'success' : 'failed'
}
function streamToolStatus(card: { callId: string; ok: boolean | null }): ToolStatus {
  if (ai.pendingApproval?.callId === card.callId) return 'approval'
  return statusFromOk(card.ok)
}
const chatStatus = computed<'running' | 'approval' | 'ready'>(() => {
  if (ai.streaming) return 'running'
  if (ai.pendingApproval) return 'approval'
  return 'ready'
})
</script>

<template>
  <section class="chat-panel">
    <!-- 会话头 + 会话列表 -->
    <header class="chat-head">
      <div class="chat-title-row">
        <div class="chat-title-block">
          <button
            type="button"
            class="chat-pane-toggle"
            :title="t('ai.toggleContext')"
            :aria-pressed="props.leftVisible"
            @click="emit('toggle-left')"
          >
            <Icon :name="props.leftVisible ? 'panel-left-close' : 'panel-left-open'" :size="14" />
          </button>
          <h3 class="chat-title" :title="sessionTitle">{{ sessionTitle }}</h3>
          <button
            type="button"
            class="chat-pane-toggle"
            :title="t('ai.toggleArtifacts')"
            :aria-pressed="props.rightVisible"
            @click="emit('toggle-right')"
          >
            <Icon :name="props.rightVisible ? 'panel-right-close' : 'panel-right-open'" :size="14" />
          </button>
        </div>
        <div class="chat-head-actions">
          <button class="miyo-btn miyo-btn-sm" @click="startNewSession">
            <Icon name="plus" :size="12" />
            {{ t('ai.newChat') }}
          </button>
          <button
            class="miyo-btn miyo-btn-sm"
            :class="{ 'is-active': sessionsOpen }"
            :title="t('ai.sessions')"
            @click="sessionsOpen = !sessionsOpen"
          >
            <Icon name="history" :size="12" />
            {{ t('ai.sessions') }}
            <span class="session-count">{{ ai.sessions.length }}</span>
          </button>
        </div>
      </div>
      <div class="chat-status-row">
        <span class="chat-model" :title="t('ai.modelLabel')">
          <Icon name="terminal" :size="11" />
          {{ ai.modelName || t('ai.modelUnknown') }}
        </span>
        <span class="chat-run-state" :class="`state-${chatStatus}`">
          <span class="run-dot" />
          {{
            chatStatus === 'running'
              ? t('ai.statusRunning')
              : chatStatus === 'approval'
                ? t('ai.statusApproval')
                : t('ai.statusReady')
          }}
        </span>
      </div>

      <div v-if="sessionsOpen" class="sessions-box">
        <div class="sessions-search">
          <Icon name="search" :size="12" class="sessions-search-icon" />
          <input
            v-model="sessionQuery"
            class="sessions-search-input"
            type="text"
            :placeholder="t('ai.searchSessions')"
            spellcheck="false"
          />
        </div>
        <div class="sessions-list">
          <div v-if="filteredSessions.length === 0" class="sessions-empty">
            {{ sessionQuery.trim() ? t('ai.noSessionMatch') : t('ai.noSessions') }}
          </div>
          <div
            v-for="s in filteredSessions"
            :key="s.id"
            class="session-row"
            :class="{ active: s.id === ai.activeSessionId }"
          >
            <button
              type="button"
              class="session-open"
              :title="sessionTitleOf(s.title)"
              @click="chooseSession(s.id)"
            >
              <span class="session-open-title" :title="sessionTitleOf(s.title)">{{ sessionTitleOf(s.title) }}</span>
              <span v-if="ai.runningSessionIds.includes(s.id)" class="session-running">
                <span class="session-running-dot" />
                {{ t('ai.sessionRunning') }}
              </span>
            </button>
            <template v-if="deleteTargetId === s.id">
              <span class="session-confirm-text">{{ t('ai.deleteSessionConfirm') }}</span>
              <button
                type="button"
                class="miyo-btn miyo-btn-danger-solid miyo-btn-sm"
                :disabled="deletingId === s.id"
                @click="confirmDelete(s.id)"
              >
                {{ t('common.delete') }}
              </button>
              <button
                type="button"
                class="miyo-btn miyo-btn-sm"
                :disabled="deletingId === s.id"
                @click="deleteTargetId = null"
              >
                {{ t('common.cancel') }}
              </button>
            </template>
            <button
              v-else
              type="button"
              class="session-del"
              :title="t('common.delete')"
              @click="deleteTargetId = s.id"
            >
              <Icon name="trash" :size="12" />
            </button>
          </div>
        </div>
      </div>
    </header>

    <!-- 消息流 -->
    <div class="chat-body">
      <div ref="scrollEl" class="chat-scroll" @scroll="onScroll">
        <EmptyState
          v-if="ai.messages.length === 0 && !ai.streaming && !ai.pendingApproval"
          class="chat-empty"
          icon="zap"
          :title="t('ai.empty')"
        >
          <div class="empty-quick">
            <button
              v-for="key in QUICK_PROMPTS"
              :key="key"
              class="quick-chip"
              :disabled="!ai.projectId"
              @click="ai.send(t(key))"
            >
              {{ t(key) }}
            </button>
          </div>
        </EmptyState>

        <div v-if="ai.hasOlderMessages || ai.messagesLoadingOlder" class="history-loader">
          <button
            v-if="!ai.messagesLoadingOlder"
            type="button"
            class="history-loader-btn"
            @click="loadOlderMessages"
          >
            {{ t('ai.loadOlder') }}
          </button>
          <span v-else class="history-loader-text">{{ t('ai.loadingOlder') }}</span>
        </div>

        <template v-for="msg in ai.messages" :key="msg.id">
          <!-- 用户 -->
          <div v-if="msg.role === 'user'" class="msg msg-user">
            <div class="bubble-user">{{ msg.content }}</div>
          </div>
          <!-- 助手文本 -->
          <div v-else-if="msg.role === 'assistant' && msg.content" class="msg msg-assistant">
            <div class="bubble-assistant">
              <ChatMarkdown :source="msg.content" />
            </div>
            <button
              type="button"
              class="msg-copy"
              :title="t('ai.copyMessage')"
              @click="copyMessage(msg)"
            >
              <Icon :name="copiedMsgId === msg.id ? 'check' : 'copy'" :size="11" />
              {{ copiedMsgId === msg.id ? t('ai.codeCopied') : t('ai.copyMessage') }}
            </button>
          </div>
          <!-- 工具调用卡（持久化 tool 消息） -->
          <div v-else-if="msg.role === 'tool'" class="msg msg-tool">
            <ToolCallCard
              v-if="toolViews.get(msg.id)"
              :name="toolViews.get(msg.id)!.name"
              :args="toolViews.get(msg.id)!.args"
              :result="toolViews.get(msg.id)!.result"
              :ok="toolViews.get(msg.id)!.ok"
              :status="statusFromOk(toolViews.get(msg.id)!.ok)"
            />
          </div>
          <!-- 产物提示条（详情在右栏） -->
          <div v-else-if="msg.role === 'artifact' && msg.artifact" class="msg msg-artifact">
            <button
              class="artifact-link"
              @click="ai.activeArtifactType = msg.artifact!.type; ai.artifactPanelOpen = true"
            >
              <Icon name="layout-grid" :size="12" />
              {{ t(`ai.artifact.${msg.artifact.type}`) }}
              <Icon name="arrow-up-right" :size="11" />
            </button>
          </div>
        </template>

        <!-- 流式临时态 -->
        <template v-if="ai.streaming">
          <div v-for="card in ai.toolCards" :key="card.callId" class="msg msg-tool">
            <ToolCallCard
              :name="card.name"
              :args="card.args"
              :result="card.result"
              :ok="card.ok"
              :duration-ms="card.durationMs ?? null"
              :status="streamToolStatus(card)"
            />
          </div>
          <div v-if="ai.streamContent" class="msg msg-assistant">
            <div class="bubble-assistant streaming">
              <ChatMarkdown :source="ai.streamContent" />
            </div>
          </div>
          <div v-else-if="ai.toolCards.length === 0" class="msg msg-assistant">
            <div class="bubble-assistant streaming"><span class="dot-spin" />…</div>
          </div>
        </template>

        <!-- 副作用确认卡 -->
        <div v-if="ai.pendingApproval" class="msg msg-pending">
          <div class="pending-card" :class="`risk-${pendingRisk}`">
            <div class="pending-head">
              <Icon name="alert-triangle" :size="14" />
              <span class="pending-title">{{ t('ai.pendingTitle') }}</span>
              <span class="risk-chip">{{ t(`ai.risk.${pendingRisk}`) }}</span>
            </div>
            <div class="pending-meta">
              <div class="pending-meta-row">
                <span class="pending-meta-key">{{ t('ai.pendingProject') }}</span>
                <span class="pending-meta-val">{{ approvalProject }}</span>
              </div>
              <div v-if="approvalTarget" class="pending-meta-row">
                <span class="pending-meta-key">{{ t('ai.pendingTarget') }}</span>
                <span class="pending-meta-val mono">{{ approvalTarget }}</span>
              </div>
              <div class="pending-meta-row">
                <span class="pending-meta-key">{{ t('ai.pendingTool') }}</span>
                <span class="pending-meta-val mono">{{ pendingName }}</span>
              </div>
            </div>
            <JsonBlock :value="ai.pendingApproval.args ?? {}" :label="t('ai.pendingArgs')" />
            <div class="pending-actions">
              <div class="pending-consequences">
                <div class="pending-hint approve">{{ t('ai.approveHint') }}</div>
                <div class="pending-hint deny">{{ t('ai.denyHint') }}</div>
              </div>
              <div class="pending-buttons">
                <button
                  class="miyo-btn miyo-btn-danger-solid miyo-btn-sm"
                  :disabled="approving"
                  @click="submitApproval(true)"
                >
                  {{ t('ai.approve') }}
                </button>
                <button
                  class="miyo-btn miyo-btn-sm"
                  :disabled="approving"
                  @click="submitApproval(false)"
                >
                  {{ t('ai.deny') }}
                </button>
              </div>
            </div>
          </div>
        </div>
      </div>

      <button v-if="showJump" type="button" class="chat-jump" @click="jumpToBottom">
        <Icon name="chevron-down" :size="12" />
        {{ t('ai.jumpToLatest') }}
      </button>
    </div>

    <!-- 输入区 -->
    <footer class="chat-input-row">
      <textarea
        v-model="input"
        class="miyo-textarea chat-input"
        rows="2"
        :placeholder="t('ai.chatPlaceholder')"
        :disabled="!ai.projectId"
        @keydown.enter.exact.prevent="send"
      />
      <div class="chat-input-actions">
        <button
          v-if="ai.streaming"
          class="miyo-btn miyo-btn-sm miyo-btn-danger-solid"
          @click="ai.cancelChat()"
        >
          {{ t('ai.stop') }}
        </button>
        <button
          v-else
          class="miyo-btn miyo-btn-primary miyo-btn-sm"
          :disabled="!input.trim() || !ai.projectId"
          @click="send"
        >
          <Icon name="send" :size="12" />
          {{ t('ai.send') }}
        </button>
      </div>
    </footer>
  </section>
</template>

<style scoped>
.chat-panel {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
}
.chat-head {
  flex: none;
  padding: var(--sp-2) var(--sp-3);
  border-bottom: 1px solid var(--border);
}
.chat-title-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-2);
}
.chat-title-block {
  display: flex;
  align-items: center;
  gap: var(--sp-1);
  min-width: 0;
}
.chat-pane-toggle {
  flex: none;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 26px;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-3);
  cursor: pointer;
}
.chat-pane-toggle:hover {
  background: var(--bg-hover);
  color: var(--text-1);
}
.chat-status-row {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  margin-top: 4px;
  min-width: 0;
}
.chat-model,
.chat-run-state {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  min-width: 0;
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: var(--fs-2xxs);
  color: var(--text-3);
}
.chat-model {
  font-family: var(--font-mono, monospace);
}
.chat-run-state .run-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--text-3);
}
.chat-run-state.state-running {
  color: var(--accent);
}
.chat-run-state.state-running .run-dot {
  background: var(--accent);
  box-shadow: 0 0 0 3px var(--accent-tint);
}
.chat-run-state.state-approval {
  color: var(--warning);
}
.chat-run-state.state-approval .run-dot {
  background: var(--warning);
}
.chat-run-state.state-ready .run-dot {
  background: var(--success);
}
.chat-title {
  margin: 0;
  min-width: 0;
  font-size: var(--fs-sm);
  font-weight: 600;
  color: var(--text-1);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.chat-head-actions {
  flex: none;
  display: flex;
  align-items: center;
  gap: var(--sp-1);
}
.chat-head-actions .miyo-btn.is-active {
  background: var(--bg-hover);
  border-color: var(--border-strong);
}
.session-count {
  padding: 0 5px;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  color: var(--text-2);
  font-size: var(--fs-2xxs);
  font-variant-numeric: tabular-nums;
}

/* 会话列表（紧凑内联面板） */
.sessions-box {
  margin-top: var(--sp-2);
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-panel);
  overflow: hidden;
}
.sessions-search {
  display: flex;
  align-items: center;
  gap: var(--sp-1);
  padding: 5px var(--sp-2);
  border-bottom: 1px solid var(--border);
}
.sessions-search-icon {
  color: var(--text-3);
  flex: none;
}
.sessions-search-input {
  flex: 1;
  min-width: 0;
  border: none;
  outline: none;
  background: transparent;
  color: var(--text-1);
  font-size: var(--fs-xs);
}
.sessions-list {
  max-height: 240px;
  overflow-y: auto;
  padding: 4px;
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.sessions-empty {
  padding: var(--sp-3);
  text-align: center;
  font-size: var(--fs-xxs);
  color: var(--text-3);
}
.session-row {
  display: flex;
  align-items: center;
  gap: var(--sp-1);
  padding: 2px 4px;
  border-radius: var(--radius-sm);
}
.session-row:hover {
  background: var(--bg-hover);
}
.session-row.active {
  background: var(--accent-tint);
}
.session-open {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 1px;
  border: none;
  background: transparent;
  color: var(--text-2);
  cursor: pointer;
  text-align: left;
  padding: 3px 4px;
  font-size: var(--fs-xs);
}
.session-row.active .session-open {
  color: var(--text-1);
  font-weight: 600;
}
.session-open-title {
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.session-running {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  font-size: var(--fs-2xxs);
  color: var(--accent);
  font-weight: 400;
}
.session-running-dot {
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: var(--accent);
}
.session-del {
  flex: none;
  display: inline-flex;
  border: none;
  background: transparent;
  color: var(--text-3);
  cursor: pointer;
  padding: 3px;
  border-radius: var(--radius-sm);
}
.session-del:hover {
  background: var(--bg-hover);
  color: var(--danger);
}
.session-confirm-text {
  flex: none;
  font-size: var(--fs-2xxs);
  color: var(--text-3);
}

.chat-body {
  position: relative;
  flex: 1;
  min-height: 0;
  display: flex;
}
.chat-scroll {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: var(--sp-3) clamp(var(--sp-3), 3vw, var(--sp-5));
  display: flex;
  flex-direction: column;
  gap: var(--sp-4);
}
/* 阅读列限制宽度，宽屏时保持舒适行长。 */
.chat-scroll > .msg,
.chat-scroll > .history-loader,
.chat-scroll > .chat-empty {
  width: 100%;
  max-width: 860px;
  margin-inline: auto;
}
/* EmptyState 根类：消息流空态居中（其余排版由组件自带） */
.chat-empty {
  margin: auto;
  max-width: 420px;
}
.history-loader {
  display: flex;
  justify-content: center;
  padding: 2px 0;
  font-size: var(--fs-xxs);
  color: var(--text-3);
}
.history-loader-btn {
  border: 1px solid var(--border);
  background: var(--bg-panel);
  color: var(--text-2);
  border-radius: var(--radius-pill);
  padding: 3px 10px;
  font-size: var(--fs-xxs);
  cursor: pointer;
}
.history-loader-btn:hover {
  background: var(--bg-hover);
  color: var(--text-1);
}
.empty-quick {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  justify-content: center;
}
.quick-chip {
  padding: 4px 10px;
  border-radius: var(--radius-md);
  border: 1px solid var(--border);
  background: var(--bg-panel);
  color: var(--text-2);
  font-size: var(--fs-xs);
  cursor: pointer;
}
.quick-chip:hover:not(:disabled) {
  background: var(--bg-hover);
  color: var(--text-1);
}
.chat-jump {
  position: absolute;
  left: 50%;
  bottom: var(--sp-3);
  transform: translateX(-50%);
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 4px 10px;
  border-radius: var(--radius-pill);
  border: 1px solid var(--border-strong);
  background: var(--bg-elevated);
  color: var(--text-1);
  font-size: var(--fs-xxs);
  cursor: pointer;
  box-shadow: var(--shadow-md);
}
.chat-jump:hover {
  background: var(--bg-hover);
}

.msg {
  display: flex;
  flex-direction: column;
  min-width: 0;
}
.msg-user {
  align-items: flex-end;
}
.bubble-user {
  max-width: 78%;
  padding: var(--sp-2) var(--sp-3);
  border-radius: var(--radius-lg);
  background: var(--accent-tint);
  color: var(--text-1);
  font-size: var(--fs-sm);
  white-space: pre-wrap;
  word-break: break-word;
}
.msg-assistant {
  align-items: flex-start;
  position: relative;
}
.bubble-assistant {
  max-width: 100%;
  min-width: 0;
  padding: var(--sp-2) var(--sp-3);
  border-radius: var(--radius-lg);
  background: var(--bg-card);
  border: 1px solid var(--border);
  color: var(--text-1);
  font-size: var(--fs-sm);
  line-height: 1.65;
  word-break: break-word;
}
.msg-copy {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  margin-top: 2px;
  border: none;
  background: transparent;
  color: var(--text-3);
  font-size: var(--fs-2xxs);
  cursor: pointer;
  padding: 1px 4px;
  border-radius: var(--radius-sm);
}
.msg-copy:hover {
  background: var(--bg-hover);
  color: var(--text-1);
}

.msg-tool {
  align-items: flex-start;
}
.dot-spin {
  display: inline-block;
  width: 8px;
  height: 8px;
  border: 2px solid var(--border-strong);
  border-top-color: var(--accent);
  border-radius: 50%;
  animation: spin 0.8s linear infinite;
}
@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}

.msg-artifact {
  align-items: flex-start;
}
.artifact-link {
  display: inline-flex;
  align-items: center;
  gap: var(--sp-1);
  padding: 3px 10px;
  border-radius: var(--radius-md);
  border: 1px solid var(--border-strong);
  background: var(--bg-panel);
  color: var(--accent);
  font-size: var(--fs-xs);
  cursor: pointer;
}
.artifact-link:hover {
  background: var(--bg-hover);
}

.msg-pending {
  align-items: stretch;
}
.pending-card {
  border-radius: var(--radius-lg);
  border: 1px solid var(--warning);
  background: var(--bg-card);
  padding: var(--sp-3);
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}
.pending-card.risk-high {
  border-color: var(--danger);
}
.pending-head {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  color: var(--text-1);
  font-size: var(--fs-sm);
}
.pending-title {
  font-weight: 600;
}
.risk-chip {
  margin-left: auto;
  padding: 1px 8px;
  border-radius: var(--radius-sm);
  font-size: var(--fs-xxs);
  background: var(--warning-tint);
  color: var(--warning);
}
.risk-high .risk-chip {
  background: var(--danger-tint);
  color: var(--danger);
}
.pending-meta {
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.pending-meta-row {
  display: flex;
  gap: var(--sp-2);
  font-size: var(--fs-xxs);
  min-width: 0;
}
.pending-meta-key {
  flex: none;
  min-width: 54px;
  color: var(--text-3);
}
.pending-meta-val {
  flex: 1;
  min-width: 0;
  color: var(--text-2);
  overflow-wrap: anywhere;
}
.mono {
  font-family: var(--font-mono, monospace);
}
.pending-actions {
  display: flex;
  align-items: flex-end;
  justify-content: space-between;
  gap: var(--sp-2);
  flex-wrap: wrap;
}
.pending-consequences {
  flex: 1;
  min-width: 140px;
  display: flex;
  flex-direction: column;
  gap: 1px;
  font-size: var(--fs-2xxs);
  color: var(--text-3);
}
.pending-hint.approve {
  color: var(--warning);
}
.pending-buttons {
  flex: none;
  display: flex;
  gap: var(--sp-2);
}

.chat-input-row {
  flex: none;
  padding: var(--sp-2) var(--sp-3);
  border-top: 1px solid var(--border);
  display: flex;
  gap: var(--sp-2);
  align-items: flex-end;
}
.chat-input {
  flex: 1;
  resize: none;
  min-height: 44px;
  max-height: 140px;
}
.chat-input-actions {
  flex: none;
}
</style>
