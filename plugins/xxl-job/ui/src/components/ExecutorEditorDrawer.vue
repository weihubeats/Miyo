<script setup lang="ts">
import AppSelect from './AppSelect.vue'
import { computed, nextTick, onBeforeUnmount, reactive, ref, watch } from 'vue'
import ConfirmDialog from './ConfirmDialog.vue'
import { t } from '../i18n'
import { executorApi } from '../services/api'
import { activeInstance } from '../stores/instances'
import { recordAudit } from '../stores/audit'
import type { ExecutorMeta, ExecutorRecord } from '../types'

type ExecutorEditorMode = 'create' | 'edit' | 'copy'

const bodyRef = ref<HTMLElement | null>(null)
const drawerRef = ref<HTMLElement | null>(null)

let scrollGuardUntil = 0
let scrollGuardTimer: number | null = null

function resetBodyScroll(): void {
  if (bodyRef.value) bodyRef.value.scrollTop = 0
  if (drawerRef.value) drawerRef.value.scrollTop = 0
}

function onBodyScroll(): void {
  if (Date.now() < scrollGuardUntil) resetBodyScroll()
}

function guardBodyScroll(): void {
  scrollGuardUntil = Date.now() + 500
  resetBodyScroll()
  if (scrollGuardTimer !== null) window.clearTimeout(scrollGuardTimer)
  scrollGuardTimer = window.setTimeout(() => {
    scrollGuardUntil = 0
    scrollGuardTimer = null
    resetBodyScroll()
  }, 320)
}

const props = defineProps<{
  open: boolean
  instanceId: string
  mode: ExecutorEditorMode
  executor: ExecutorRecord | null
  meta: ExecutorMeta | null
}>()

const emit = defineEmits<{
  (event: 'close'): void
  (event: 'saved', payload: { mode: ExecutorEditorMode }): void
}>()

interface ExecutorForm {
  id: number | null
  title: string
  appname: string
  addressType: number
  addressList: string
}

const form = reactive<ExecutorForm>({
  id: null,
  title: '',
  appname: '',
  addressType: 0,
  addressList: '',
})

const snapshot = ref('')
const error = ref('')
const saving = ref(false)
const showDiscard = ref(false)
let saveController: AbortController | null = null
let saveSeq = 0

const isEdit = computed(() => props.mode === 'edit')
const isManual = computed(() => form.addressType === 1)
const addressTypeOptions = computed(() => [
  { value: 0, label: t('executors.addressTypeAuto') },
  { value: 1, label: t('executors.addressTypeManual') },
])
const isProduction = computed(() => activeInstance.value?.is_production === true)
const appnameLocked = computed(
  () => isEdit.value && props.meta !== null && !props.meta.executor_appname_editable,
)
const isDirty = computed(() => snapshot.value !== '' && JSON.stringify(form) !== snapshot.value)
const dialogTitle = computed(() => {
  if (props.mode === 'edit') return t('executors.form.editTitle')
  if (props.mode === 'copy') return t('executors.form.copyTitle')
  return t('executors.form.createTitle')
})

function cancelPendingSave(): void {
  saveSeq += 1
  saveController?.abort()
  saveController = null
  saving.value = false
}

function resetForm(): void {
  const source = props.executor
  if (props.mode === 'edit' && source) {
    form.id = source.id
    form.title = source.title || source.name || ''
    form.appname = source.appname || ''
    form.addressType = Number(source.addressType ?? 0) === 1 ? 1 : 0
    form.addressList = source.addressList || ''
  } else if (props.mode === 'copy' && source) {
    form.id = null
    const suffix = t('executors.copyTitleSuffix')
    const baseTitle = source.title || source.name || ''
    form.title = `${baseTitle.slice(0, Math.max(0, 12 - suffix.length))}${suffix}`
    form.appname = `${source.appname.slice(0, 59)}-copy`
    form.addressType = Number(source.addressType ?? 0) === 1 ? 1 : 0
    form.addressList = source.addressList || ''
  } else {
    form.id = null
    form.title = ''
    form.appname = ''
    form.addressType = 0
    form.addressList = ''
  }
  error.value = ''
  showDiscard.value = false
  snapshot.value = JSON.stringify(form)
}

function validate(): string | null {
  if (!form.title.trim()) return t('executors.form.requiredName')
  if (form.title.trim().length > 12) return t('executors.form.nameLength')
  const appname = form.appname.trim()
  if (!appname) return t('executors.form.requiredAppname')
  if (appname.length < 4 || appname.length > 64) return t('executors.form.appnameLength')
  if (appname.includes('<') || appname.includes('>')) return t('executors.form.appnameInvalid')
  if (isManual.value) {
    const raw = form.addressList.trim()
    if (!raw) return t('executors.form.requiredAddressList')
    const addresses = raw.split(',').map((item) => item.trim())
    if (addresses.some((item) => item.length === 0)) return t('executors.form.invalidAddress')
    for (const address of addresses) {
      if (!/^https?:\/\//i.test(address)) {
        return t('executors.form.invalidAddressProtocol', { address })
      }
    }
  }
  return null
}

function requestClose(): void {
  if (saving.value) return
  if (isDirty.value) {
    showDiscard.value = true
    return
  }
  emit('close')
}

function discardAndClose(): void {
  showDiscard.value = false
  emit('close')
}

async function save(): Promise<void> {
  if (saving.value) return
  error.value = validate() ?? ''
  if (error.value) return
  cancelPendingSave()
  const seq = saveSeq
  const controller = new AbortController()
  saveController = controller
  saving.value = true
  const action = form.id !== null ? 'executor.update' : 'executor.create'
  const instance = activeInstance.value
  try {
    const addresses = form.addressList
      .split(',')
      .map((item) => item.trim())
      .filter((item) => item.length > 0)
    const payload: Record<string, unknown> = {
      title: form.title.trim(),
      appname: form.appname.trim(),
      addressType: isManual.value ? 1 : 0,
      addressList: isManual.value ? addresses.join(',') : '',
    }
    if (form.id !== null) {
      payload.id = form.id
      await executorApi.update(props.instanceId, payload, controller.signal)
    } else {
      await executorApi.create(props.instanceId, payload, controller.signal)
    }
    if (seq !== saveSeq || controller.signal.aborted) return
    void recordAudit({
      instance,
      action,
      targetId: form.id ?? '',
      targetName: form.title.trim() || form.appname.trim(),
      result: 'success',
    })
    emit('saved', { mode: props.mode })
  } catch (err) {
    if (controller.signal.aborted || seq !== saveSeq) return
    const message = err instanceof Error ? err.message : String(err)
    const code = err && typeof err === 'object' ? (err as { code?: string }).code : ''
    void recordAudit({
      instance,
      action,
      targetId: form.id ?? '',
      targetName: form.title.trim() || form.appname.trim(),
      result: 'failed',
      errorMessage: code ? `[${code}] ${message}` : message,
    })
    error.value = t('executors.form.saveFailed', {
      message: code ? `[${code}] ${message}` : message,
    })
  } finally {
    if (seq === saveSeq) {
      saving.value = false
      saveController = null
    }
  }
}

watch(
  () => [props.open, props.instanceId, props.mode, props.executor?.id ?? null] as const,
  ([open]) => {
    if (open) {
      cancelPendingSave()
      resetForm()
      guardBodyScroll()
      void nextTick(() => {
        resetBodyScroll()
        requestAnimationFrame(() => {
          resetBodyScroll()
          window.setTimeout(resetBodyScroll, 220)
        })
      })
    }
  },
  { immediate: true },
)

onBeforeUnmount(() => {
  cancelPendingSave()
  if (scrollGuardTimer !== null) window.clearTimeout(scrollGuardTimer)
})
</script>

<template>
  <div v-if="open" class="drawer-overlay" @click.self="requestClose">
    <aside ref="drawerRef" class="detail-drawer detail-drawer--wide executor-editor-drawer" role="dialog" @animationend="resetBodyScroll" @scroll="onBodyScroll" aria-modal="true" :aria-label="dialogTitle">
      <header class="detail-drawer__head">
        <div>
          <h2>{{ dialogTitle }}</h2>
          <p class="muted">{{ t('executors.form.subtitle') }}</p>
        </div>
        <div class="job-editor__head-actions">
          <span v-if="isDirty" class="badge badge--starting">{{ t('executors.form.dirty') }}</span>
          <button class="btn btn--small" :disabled="saving" @click="requestClose">
            {{ t('common.close') }}
          </button>
        </div>
      </header>

      <div ref="bodyRef" class="detail-drawer__body" @scroll="onBodyScroll">
        <p v-if="isProduction" class="notice notice--danger" role="alert">{{ t('prod.banner') }}</p>
        <p v-if="error" class="notice notice--warn">{{ error }}</p>

        <section class="form-section">
          <h3>{{ t('executors.form.sectionBasic') }}</h3>
          <div class="form-grid">
            <label class="field">
              <span>{{ t('executors.form.name') }}</span>
              <input
                v-model="form.title"
                class="input"
                maxlength="12"
                :placeholder="t('executors.form.namePlaceholder')"
                autocomplete="off"
              />
            </label>
            <label class="field">
              <span>{{ t('executors.form.appname') }}</span>
              <input
                v-model="form.appname"
                class="input mono"
                maxlength="64"
                :disabled="appnameLocked || saving"
                :placeholder="t('executors.form.appnamePlaceholder')"
                autocomplete="off"
              />
            </label>
          </div>
          <p v-if="appnameLocked" class="muted">{{ t('executors.form.appnameImmutable') }}</p>
        </section>

        <section class="form-section">
          <h3>{{ t('executors.form.sectionRegistration') }}</h3>
          <div class="form-grid">
            <label class="field">
              <span>{{ t('executors.form.addressType') }}</span>
              <AppSelect
                v-model="form.addressType"
                :options="addressTypeOptions"
                :disabled="saving"
                :aria-label="t('executors.form.addressType')"
              />
            </label>
            <label v-if="isManual" class="field field--wide">
              <span>{{ t('executors.form.addressList') }}</span>
              <textarea
                v-model="form.addressList"
                class="textarea mono"
                rows="4"
                :placeholder="t('executors.form.addressListPlaceholder')"
                spellcheck="false"
              />
              <span class="muted">{{ t('executors.form.addressListHint') }}</span>
            </label>
          </div>
          <p v-if="!isManual" class="muted">{{ t('executors.form.autoHint') }}</p>
          <p v-if="mode === 'copy'" class="muted">{{ t('executors.form.copyHint') }}</p>
        </section>
      </div>

      <footer class="job-editor__footer">
        <button class="btn" :disabled="saving" @click="requestClose">{{ t('common.close') }}</button>
        <button class="btn btn--primary" :disabled="saving" @click="save">
          {{ saving ? t('executors.form.saving') : t('executors.form.save') }}
        </button>
      </footer>
    </aside>

    <ConfirmDialog
      :open="showDiscard"
      :title="t('executors.form.discardTitle')"
      :message="t('executors.form.discardMessage')"
      :confirm-text="t('executors.form.discardConfirm')"
      :cancel-text="t('common.close')"
      danger
      @confirm="discardAndClose"
      @cancel="showDiscard = false"
    />
  </div>
</template>
