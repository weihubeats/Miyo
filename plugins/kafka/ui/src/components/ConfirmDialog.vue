<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import { confirmRequest, type ConfirmRequest } from '../confirm'

const inputText = ref('')
const busy = ref(false)
const error = ref('')
const inputEl = ref<HTMLInputElement | null>(null)

const canRun = computed(() => {
  const request = confirmRequest.value
  if (!request || busy.value) return false
  if (request.requireText && inputText.value.trim() !== request.requireText) return false
  return true
})

watch(
  confirmRequest,
  (request) => {
    inputText.value = ''
    busy.value = false
    error.value = ''
    if (request?.requireText) {
      void nextTick(() => inputEl.value?.focus())
    }
  },
  { immediate: true },
)

function close(): void {
  if (busy.value) return
  confirmRequest.value = null
}

async function run(): Promise<void> {
  const request: ConfirmRequest | null = confirmRequest.value
  if (!request || !canRun.value) return
  busy.value = true
  error.value = ''
  try {
    await request.action()
    if (confirmRequest.value === request) confirmRequest.value = null
  } catch (err) {
    const code =
      err && typeof err === 'object' && 'code' in err
        ? String((err as { code?: unknown }).code ?? '')
        : ''
    const message = err instanceof Error ? err.message : String(err)
    error.value = code && !message.includes(code) ? `${message}（${code}）` : message
  } finally {
    busy.value = false
  }
}

function onKeydown(event: KeyboardEvent): void {
  if (!confirmRequest.value) return
  if (event.key === 'Escape') {
    event.preventDefault()
    close()
  }
}

onMounted(() => window.addEventListener('keydown', onKeydown))
onUnmounted(() => window.removeEventListener('keydown', onKeydown))
</script>

<template>
  <Teleport to="body">
    <div v-if="confirmRequest" class="confirm-backdrop" @click.self="close">
      <div
        class="confirm-card"
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="global-confirm-title"
        aria-describedby="global-confirm-message"
      >
        <header class="confirm-head">
          <div class="confirm-icon" :class="{ danger: confirmRequest.danger }">
            <span aria-hidden="true">{{ confirmRequest.danger ? '!' : '?' }}</span>
          </div>
          <div>
            <h3 id="global-confirm-title">{{ confirmRequest.title }}</h3>
            <p id="global-confirm-message">{{ confirmRequest.message }}</p>
          </div>
        </header>
        <p v-if="confirmRequest.detail" class="confirm-detail">{{ confirmRequest.detail }}</p>
        <label v-if="confirmRequest.requireText" class="confirm-input">
          <span>输入完整名称以确认：<code>{{ confirmRequest.requireText }}</code></span>
          <input
            ref="inputEl"
            v-model="inputText"
            type="text"
            :placeholder="confirmRequest.inputPlaceholder ?? confirmRequest.requireText"
            :disabled="busy"
            autocomplete="off"
            @keyup.enter="run"
          />
        </label>
        <p v-if="error" class="confirm-error" role="alert">{{ error }}</p>
        <footer class="confirm-foot">
          <button class="btn" type="button" :disabled="busy" @click="close">
            {{ confirmRequest.cancelLabel ?? '取消' }}
          </button>
          <button
            class="btn"
            :class="confirmRequest.danger ? 'danger' : 'primary'"
            type="button"
            :disabled="!canRun"
            @click="run"
          >
            {{ busy ? '执行中…' : (confirmRequest.confirmLabel ?? '确认') }}
          </button>
        </footer>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.confirm-backdrop {
  position: fixed;
  inset: 0;
  z-index: 1000;
  display: grid;
  place-items: center;
  padding: 20px;
  background: rgba(4, 5, 12, 0.62);
  backdrop-filter: blur(2px);
}

.confirm-card {
  width: min(520px, 100%);
  max-height: min(84vh, 680px);
  overflow: auto;
  padding: 18px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-lg);
  color: var(--text-1);
  background: var(--bg-panel);
  box-shadow: 0 20px 60px rgba(0, 0, 0, 0.35);
}

.confirm-head {
  display: flex;
  align-items: flex-start;
  gap: 10px;
}

.confirm-icon {
  display: grid;
  place-items: center;
  width: 28px;
  height: 28px;
  flex: 0 0 auto;
  border: 1px solid color-mix(in srgb, var(--accent) 35%, transparent);
  border-radius: 50%;
  color: var(--accent);
  background: var(--accent-tint);
  font-weight: 700;
  font-size: 13px;
}

.confirm-icon.danger {
  border-color: var(--danger-border);
  color: var(--danger-fg);
  background: var(--danger-tint);
}

.confirm-card h3 {
  margin: 0 0 4px;
  font-size: 15px;
  font-weight: 650;
  line-height: 1.4;
}

.confirm-card p {
  margin: 0;
  color: var(--text-2);
  font-size: 12.5px;
  line-height: 1.65;
}

.confirm-detail {
  margin-top: 10px !important;
  padding: 9px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  font-size: 12px !important;
}

.confirm-input {
  display: flex;
  flex-direction: column;
  gap: 6px;
  margin-top: 12px;
  color: var(--text-2);
  font-size: 12px;
}

.confirm-input code {
  padding: 1px 5px;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  color: var(--text-1);
  word-break: break-all;
}

.confirm-input input {
  width: 100%;
  min-height: 34px;
  padding: 6px 8px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  color: var(--text-1);
  background: var(--bg-app);
  font: inherit;
  font-size: 12.5px;
}

.confirm-error {
  margin-top: 10px !important;
  padding: 8px 10px;
  border: 1px solid var(--danger-border);
  border-radius: var(--radius-md);
  color: var(--danger-fg) !important;
  background: var(--danger-tint);
  overflow-wrap: anywhere;
}

.confirm-foot {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  margin-top: 16px;
  padding-top: 12px;
  border-top: 1px solid var(--border);
}

.confirm-foot .btn {
  min-width: 74px;
}
</style>
