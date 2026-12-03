<script setup lang="ts">
/**
 * JavaSavedMethodEditor：已保存 Java 方法的独立工作台编辑器（中栏）。
 * - 离线可看方法签名、改名称/目录/备注、编辑默认参数（表单 ↔ JSON）；
 * - 顶部状态条展示当前 Attach PID / Runtime 目标，未连接时提供快捷连接入口；
 * - 支持「保存」「执行」。
 */
import { computed, reactive, ref, watch } from 'vue'
import EmptyState from '@/components/ui/EmptyState.vue'
import Icon from '@/components/ui/Icon.vue'
import IconButton from '@/components/ui/IconButton.vue'
import JsonCodeMirror from '@/components/ui/JsonCodeMirror.vue'
import { useToast } from '@/composables/useToast'
import { copyText } from '@/utils/clipboard'
import Modal from '@/components/ui/Modal.vue'
import SegmentedControl, { type SegmentOption } from '@/components/ui/SegmentedControl.vue'
import Spinner from '@/components/ui/Spinner.vue'
import { defaultArgFor } from '@/domains/java-debug/utils/argsSkeleton'
import { useLocaleStore } from '@/stores/locale'
import type { JavaFolder, JavaParamInfo, SavedJavaMethod } from '@/types/miyoApi.d'

const props = defineProps<{
  method: SavedJavaMethod | null
  folders: JavaFolder[]
  name: string
  description: string
  folderId: string | null
  argsJson: string
  editMode: 'form' | 'json'
  instanceKind: 'auto' | 'static' | 'bean' | 'new'
  newConsent: boolean
  timeoutOverride: number | null
  dirty: boolean
  saving: boolean
  invoking: boolean
  targetReady: boolean
  targetLabel: string
}>()

const emit = defineEmits<{
  'update:name': [v: string]
  'update:description': [v: string]
  'update:folderId': [v: string | null]
  'update:argsJson': [v: string]
  'update:editMode': [v: 'form' | 'json']
  'update:instanceKind': [v: 'auto' | 'static' | 'bean' | 'new']
  'update:newConsent': [v: boolean]
  'update:timeoutOverride': [v: number | null]
  save: []
  run: []
  delete: []
  goAttach: []
}>()

const t = useLocaleStore().t
const toast = useToast()

/** 复制 Java 方法名，供去 IDEA 按符号定位源码。 */
async function copyMethodName(): Promise<void> {
  const name = props.method?.method_name.trim()
  if (!name) return
  const ok = await copyText(name)
  if (ok) toast.success(t('java3.methodNameCopied', { name }))
  else toast.error(t('java.copyFailed'))
}

const modeOptions = computed<SegmentOption[]>(() => [
  { value: 'form', label: t('java.modeForm') },
  { value: 'json', label: t('java.modeJson') },
])

const instanceOptions = computed<SegmentOption[]>(() => [
  { value: 'auto', label: t('java2.instanceAuto') },
  { value: 'static', label: t('java2.instanceStatic') },
  { value: 'bean', label: t('java2.instanceBean') },
  { value: 'new', label: t('java2.instanceNew') },
])

const parseError = ref('')
const formValues = ref<unknown[]>([])
const complexDrafts = reactive<Record<number, string>>({})
const complexErrors = reactive<Record<number, string>>({})
const jsonModal = ref<{ open: boolean; index: number; text: string; error: string }>({
  open: false,
  index: -1,
  text: '',
  error: '',
})

function isComplexParam(p: JavaParamInfo): boolean {
  const tn = p.type_name.toLowerCase()
  return !(
    tn === 'string' ||
    tn === 'java.lang.string' ||
    tn === 'boolean' ||
    tn === 'java.lang.boolean' ||
    tn === 'int' ||
    tn === 'integer' ||
    tn === 'java.lang.integer' ||
    tn === 'long' ||
    tn === 'java.lang.long' ||
    tn === 'double' ||
    tn === 'java.lang.double' ||
    tn === 'float' ||
    tn === 'java.lang.float' ||
    tn === 'short' ||
    tn === 'java.lang.short' ||
    tn === 'byte' ||
    tn === 'java.lang.byte' ||
    tn === 'bigdecimal' ||
    tn === 'java.math.bigdecimal'
  )
}

function inputType(typeName: string): string {
  const tn = typeName.toLowerCase()
  if (tn === 'boolean' || tn === 'java.lang.boolean') return 'checkbox'
  if (
    tn === 'int' ||
    tn === 'integer' ||
    tn === 'java.lang.integer' ||
    tn === 'long' ||
    tn === 'java.lang.long' ||
    tn === 'double' ||
    tn === 'java.lang.double' ||
    tn === 'float' ||
    tn === 'java.lang.float' ||
    tn === 'short' ||
    tn === 'java.lang.short' ||
    tn === 'byte' ||
    tn === 'java.lang.byte'
  ) {
    return 'number'
  }
  return 'text'
}

function syncFormFromJson(): void {
  const params = props.method?.params ?? []
  let parsed: unknown
  try {
    parsed = JSON.parse(props.argsJson || '[]')
    parseError.value = ''
  } catch (e) {
    parseError.value = e instanceof Error ? e.message : String(e)
    return
  }
  const arr = Array.isArray(parsed) ? parsed : []
  formValues.value = params.map((p, i) =>
    i < arr.length ? arr[i] : defaultArgFor(p.type_name, p.generic_type),
  )
  for (let i = 0; i < params.length; i += 1) {
    if (isComplexParam(params[i]!)) {
      const v = formValues.value[i]
      complexDrafts[i] = v === undefined ? 'null' : JSON.stringify(v)
      complexErrors[i] = ''
    }
  }
}

watch(
  [() => props.method?.id, () => props.argsJson],
  () => {
    syncFormFromJson()
  },
  { immediate: true },
)

function emitFormAsJson(): void {
  emit('update:argsJson', JSON.stringify(formValues.value, null, 2))
}

function coerce(index: number, event: Event, typeName: string): void {
  const target = event.target as HTMLInputElement
  const tn = typeName.toLowerCase()
  if (tn === 'boolean' || tn === 'java.lang.boolean') {
    formValues.value[index] = target.checked
  } else if (inputType(typeName) === 'number') {
    const raw = target.value.trim()
    formValues.value[index] = raw === '' ? null : Number(raw)
  } else {
    formValues.value[index] = target.value
  }
  emitFormAsJson()
}

function onComplexInput(index: number, event: Event): void {
  const text = (event.target as HTMLInputElement).value
  complexDrafts[index] = text
  try {
    const parsed = text.trim() === '' ? null : JSON.parse(text)
    complexErrors[index] = ''
    formValues.value[index] = parsed
    emitFormAsJson()
  } catch (e) {
    complexErrors[index] = e instanceof Error ? e.message : String(e)
  }
}

function openJsonEditor(index: number): void {
  jsonModal.value = {
    open: true,
    index,
    text: JSON.stringify(formValues.value[index] ?? null, null, 2),
    error: '',
  }
}

function saveJsonModal(): void {
  try {
    const parsed = JSON.parse(jsonModal.value.text || 'null')
    formValues.value[jsonModal.value.index] = parsed
    complexDrafts[jsonModal.value.index] = JSON.stringify(parsed)
    complexErrors[jsonModal.value.index] = ''
    emitFormAsJson()
    jsonModal.value.open = false
  } catch (e) {
    jsonModal.value.error = e instanceof Error ? e.message : String(e)
  }
}

function onTimeoutChange(event: Event): void {
  const raw = (event.target as HTMLInputElement).value.trim()
  const parsed = raw === '' ? null : Number.parseInt(raw, 10)
  emit('update:timeoutOverride', parsed && Number.isFinite(parsed) && parsed > 0 ? parsed : null)
}

const canRun = computed(() => {
  if (!props.method || !props.targetReady || props.invoking) return false
  if (parseError.value) return false
  if (!props.method.static_method && props.instanceKind === 'new' && !props.newConsent) return false
  return true
})
</script>

<template>
  <div class="jme" data-testid="java-saved-editor">
    <EmptyState
      v-if="!method"
      icon="code"
      :title="t('java3.selectMethodTitle')"
      :description="t('java3.selectMethodDesc')"
    />

    <template v-else>
      <!-- 目标连接状态条 -->
      <div class="jme-target-bar" :class="{ ready: targetReady }">
        <span class="jme-target-text">
          <Icon :name="targetReady ? 'check' : 'alert-triangle'" :size="13" />
          {{ targetLabel }}
        </span>
        <button
          v-if="!targetReady"
          type="button"
          class="miyo-btn miyo-btn-sm"
          data-testid="java-saved-go-attach"
          @click="emit('goAttach')"
        >
          {{ t('java3.connectTargetBtn') }}
        </button>
      </div>

      <!-- 头部：方法名 + 操作栏 -->
      <div class="jme-head">
        <input
          :value="name"
          class="miyo-input jme-name-input"
          :placeholder="t('java3.displayNamePlaceholder')"
          data-testid="java-saved-name-input"
          @input="emit('update:name', ($event.target as HTMLInputElement).value)"
        />
        <select
          :value="folderId ?? ''"
          class="miyo-input jme-folder-select"
          @change="emit('update:folderId', ($event.target as HTMLSelectElement).value || null)"
        >
          <option value="">{{ t('java3.rootFolder') }}</option>
          <option v-for="f in folders" :key="f.id" :value="f.id">{{ f.name }}</option>
        </select>
        <button
          type="button"
          class="miyo-btn"
          :disabled="saving || !dirty"
          data-testid="java-saved-save-btn"
          @click="emit('save')"
        >
          <span v-if="dirty" class="jme-dirty-dot" :title="t('java3.unsavedDot')" />
          <Icon name="save" :size="13" />
          {{ t('java3.saveMethod') }}
        </button>
        <button
          type="button"
          class="miyo-btn miyo-btn-primary"
          :disabled="!canRun"
          data-testid="java-saved-run-btn"
          @click="emit('run')"
        >
          <Spinner v-if="invoking" :size="12" />
          <Icon v-else name="play" :size="12" />
          {{ invoking ? t('java.invoking') : t('java.run') }}
        </button>
      </div>

      <!-- 签名与备注 -->
      <div class="jme-meta">
        <div class="jme-sig-row">
          <div class="jme-sig">{{ method.method_id }}</div>
          <IconButton
            name="copy"
            :size="12"
            :title="t('java3.copyMethodName')"
            data-testid="java-saved-copy-method"
            @click="copyMethodName"
          />
        </div>
        <input
          :value="description"
          class="miyo-input jme-desc-input"
          :placeholder="t('java3.descriptionPlaceholder')"
          @input="emit('update:description', ($event.target as HTMLInputElement).value)"
        />
      </div>

      <!-- 参数编辑 -->
      <div class="jme-args-wrap">
        <div class="jme-args-head">
          <span class="jme-section-title">{{ t('java.argsTitle') }}</span>
          <SegmentedControl
            :model-value="editMode"
            :options="modeOptions"
            size="sm"
            @update:model-value="(v) => emit('update:editMode', v as 'form' | 'json')"
          />
        </div>
        <p class="jme-env-hint">{{ t('java3.envVarHint') }}</p>

        <div v-if="editMode === 'form'" class="jme-form">
          <div v-if="method.params.length === 0" class="jme-noargs">
            {{ t('java.noParams') }}
          </div>
          <div v-for="(p, i) in method.params" :key="p.name + i" class="jme-param">
            <span class="jme-param-name">
              {{ p.name }}
              <span class="jme-param-type">{{ p.generic_type || p.type_name }}</span>
              <span v-if="p.required" class="jme-param-req">{{ t('java.requiredBadge') }}</span>
            </span>
            <div v-if="isComplexParam(p)" class="jme-param-complex">
              <input
                class="miyo-input jme-complex-input"
                :class="{ invalid: !!complexErrors[i] }"
                type="text"
                :value="complexDrafts[i] ?? 'null'"
                :aria-label="p.name"
                spellcheck="false"
                @input="onComplexInput(i, $event)"
              />
              <button type="button" class="miyo-btn miyo-btn-sm" @click="openJsonEditor(i)">
                {{ t('java.paramExpand') }}
              </button>
            </div>
            <label v-else class="jme-param-control">
              <input
                v-if="inputType(p.type_name) !== 'checkbox'"
                class="miyo-input"
                :type="inputType(p.type_name)"
                :value="
                  typeof formValues[i] === 'string' || typeof formValues[i] === 'number'
                    ? String(formValues[i])
                    : formValues[i] === true
                      ? 'true'
                      : formValues[i] === false
                        ? 'false'
                        : formValues[i] == null
                          ? ''
                          : JSON.stringify(formValues[i])
                "
                :aria-label="p.name"
                @input="coerce(i, $event, p.type_name)"
              />
              <span v-else class="jme-param-bool">
                <input
                  type="checkbox"
                  :checked="formValues[i] === true"
                  :aria-label="p.name"
                  @change="coerce(i, $event, p.type_name)"
                />
              </span>
            </label>
          </div>
        </div>

        <div v-else class="jme-json">
          <JsonCodeMirror
            :model-value="argsJson"
            language="json"
            :placeholder-text="t('java.argsJsonPlaceholder')"
            @update:model-value="emit('update:argsJson', $event)"
          />
        </div>

        <p v-if="parseError" class="jme-error">{{ parseError }}</p>
      </div>

      <!-- 实例策略与超时 -->
      <div class="jme-footer">
        <div v-if="!method.static_method" class="jme-instance">
          <span class="jme-label">{{ t('java2.instanceKindLabel') }}</span>
          <SegmentedControl
            :model-value="instanceKind"
            :options="instanceOptions"
            size="sm"
            @update:model-value="(v) => emit('update:instanceKind', v as 'auto' | 'static' | 'bean' | 'new')"
          />
        </div>
        <label v-if="!method.static_method && instanceKind === 'new'" class="jme-consent">
          <input
            type="checkbox"
            :checked="newConsent"
            @change="emit('update:newConsent', ($event.target as HTMLInputElement).checked)"
          />
          <span>{{ t('java2.instanceNewConsent') }}</span>
        </label>
        <div class="jme-bottom-row">
          <label class="jme-timeout">
            <span>{{ t('java.timeoutOverride') }}</span>
            <input
              class="miyo-input"
              type="number"
              min="1000"
              step="1000"
              :placeholder="t('java.timeoutDefault')"
              :value="timeoutOverride ?? ''"
              @change="onTimeoutChange"
            />
          </label>
          <button
            type="button"
            class="miyo-btn miyo-btn-sm"
            @click="emit('delete')"
          >
            {{ t('java3.deleteMethod') }}
          </button>
        </div>
      </div>
    </template>

    <Modal
      :open="jsonModal.open"
      :title="t('java.paramJsonTitle')"
      width="520px"
      @close="jsonModal.open = false"
    >
      <div class="jme-modal-body">
        <JsonCodeMirror v-model="jsonModal.text" language="json" />
        <p v-if="jsonModal.error" class="jme-error">{{ jsonModal.error }}</p>
        <div class="jme-modal-actions">
          <button type="button" class="miyo-btn" @click="jsonModal.open = false">
            {{ t('common.cancel') }}
          </button>
          <button type="button" class="miyo-btn miyo-btn-primary" @click="saveJsonModal">
            {{ t('common.save') }}
          </button>
        </div>
      </div>
    </Modal>
  </div>
</template>

<style scoped>
.jme {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  padding: 12px 14px;
  gap: 10px;
  overflow-y: auto;
}
.jme-target-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 6px 10px;
  border-radius: var(--radius-md);
  border: 1px solid var(--border);
  background: var(--bg-hover);
  font-size: var(--fs-xs);
  color: var(--text-2);
}
.jme-target-bar.ready {
  border-color: color-mix(in srgb, var(--success) 40%, var(--border));
  color: var(--text-1);
}
.jme-target-text {
  display: flex;
  align-items: center;
  gap: 6px;
}
.jme-head {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}
.jme-name-input {
  flex: 1;
  min-width: 140px;
  font-weight: 600;
}
.jme-folder-select {
  width: 150px;
}
.jme-dirty-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--warning, #f59e0b);
}
.jme-meta {
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.jme-sig-row {
  display: flex;
  align-items: flex-start;
  gap: 4px;
}
.jme-sig {
  flex: 1;
  min-width: 0;
  font-family: var(--font-mono);
  font-size: var(--fs-xxs);
  color: var(--text-2);
  padding: 6px 8px;
  border-radius: var(--radius-sm);
  background: var(--bg-panel);
  border: 1px solid var(--border);
  word-break: break-all;
}
.jme-desc-input {
  font-size: var(--fs-xs);
}
.jme-args-wrap {
  display: flex;
  flex-direction: column;
  gap: 8px;
  flex: 1;
  min-height: 0;
}
.jme-args-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
}
.jme-section-title {
  font-size: var(--fs-xs);
  font-weight: 600;
  color: var(--text-1);
}
.jme-env-hint {
  font-size: var(--fs-xxs);
  color: var(--text-3);
  margin: 0;
}
.jme-form {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.jme-noargs {
  font-size: var(--fs-xs);
  color: var(--text-3);
  padding: 8px 0;
}
.jme-param {
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.jme-param-name {
  font-size: var(--fs-xs);
  font-weight: 500;
  color: var(--text-1);
  display: flex;
  align-items: center;
  gap: 6px;
}
.jme-param-type {
  font-family: var(--font-mono);
  font-size: var(--fs-xxs);
  color: var(--text-3);
}
.jme-param-req {
  font-size: var(--fs-xxs);
  color: var(--warning, #f59e0b);
}
.jme-param-complex {
  display: flex;
  gap: 6px;
}
.jme-complex-input {
  flex: 1;
  font-family: var(--font-mono);
}
.jme-complex-input.invalid {
  border-color: var(--danger, #ef4444);
}
.jme-param-control {
  display: flex;
}
.jme-param-control > input {
  width: 100%;
}
.jme-param-bool {
  display: flex;
  align-items: center;
}
.jme-json {
  min-height: 160px;
}
.jme-error {
  font-size: var(--fs-xxs);
  color: var(--danger, #ef4444);
  margin: 0;
}
.jme-footer {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding-top: 8px;
  border-top: 1px solid var(--border);
}
.jme-instance {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}
.jme-label {
  font-size: var(--fs-xs);
  color: var(--text-2);
}
.jme-consent {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: var(--fs-xs);
  color: var(--warning, #f59e0b);
}
.jme-bottom-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}
.jme-timeout {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: var(--fs-xs);
  color: var(--text-2);
}
.jme-timeout > input {
  width: 110px;
}
.jme-modal-body {
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.jme-modal-actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}
</style>
