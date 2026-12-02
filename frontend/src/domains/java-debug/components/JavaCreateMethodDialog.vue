<script setup lang="ts">
/**
 * JavaCreateMethodDialog：在项目维度新建已保存 Java 方法。
 * 支持粘贴 Java 方法声明或 `Class#method(Types)` 一键解析填充，也支持手动编辑参数。
 */
import { computed, reactive, watch } from 'vue'
import Modal from '@/components/ui/Modal.vue'
import IconButton from '@/components/ui/IconButton.vue'
import { useLocaleStore } from '@/stores/locale'
import { useToast } from '@/composables/useToast'
import { parseJavaSignature } from '@/domains/java-debug/utils/methodSignature'
import type { JavaFolder, JavaParamInfo } from '@/types/miyoApi.d'

const props = defineProps<{
  open: boolean
  folders: JavaFolder[]
  defaultFolderId?: string | null
}>()

const emit = defineEmits<{
  close: []
  create: [
    payload: {
      folderId: string | null
      name: string
      description: string
      className: string
      methodId: string
      methodName: string
      methodSignature: string
      returnType: string
      returnGeneric: string
      staticMethod: boolean
      params: JavaParamInfo[]
      instanceKind: 'auto' | 'static' | 'bean' | 'new'
      beanName: string | null
    },
  ]
}>()

const t = useLocaleStore().t
const toast = useToast()

const form = reactive({
  signatureInput: '',
  folderId: '' as string,
  name: '',
  description: '',
  className: '',
  methodName: '',
  returnType: 'Object',
  returnGeneric: '',
  staticMethod: false,
  instanceKind: 'auto' as 'auto' | 'static' | 'bean' | 'new',
  beanName: '',
  params: [] as JavaParamInfo[],
})

watch(
  () => props.open,
  (open) => {
    if (!open) return
    form.signatureInput = ''
    form.folderId = props.defaultFolderId ?? ''
    form.name = ''
    form.description = ''
    form.className = ''
    form.methodName = ''
    form.returnType = 'Object'
    form.returnGeneric = ''
    form.staticMethod = false
    form.instanceKind = 'auto'
    form.beanName = ''
    form.params = []
  },
)

function parseInput(): void {
  const parsed = parseJavaSignature(form.signatureInput, form.className)
  if (!parsed) {
    toast.warning(t('java3.parseFailed'))
    return
  }
  if (parsed.className) form.className = parsed.className
  form.methodName = parsed.methodName
  form.returnType = parsed.returnType
  form.returnGeneric = parsed.returnGeneric
  form.staticMethod = parsed.staticMethod
  form.params = parsed.params.map((p) => ({ ...p }))
  if (parsed.staticMethod) form.instanceKind = 'static'
  if (!form.name.trim()) {
    const simpleCls = form.className.split('.').pop() || ''
    form.name = simpleCls ? `${simpleCls}#${parsed.methodName}` : parsed.methodName
  }
}

function addParam(): void {
  form.params.push({
    name: `arg${form.params.length}`,
    type_name: 'String',
    generic_type: '',
    required: false,
  })
}

function removeParam(index: number): void {
  form.params.splice(index, 1)
}

const computedMethodId = computed(() => {
  const cls = form.className.trim()
  const m = form.methodName.trim()
  const types = form.params.map((p) => p.type_name.trim()).filter(Boolean)
  if (!cls || !m) return ''
  return `${cls}#${m}(${types.join(',')})`
})

const canSubmit = computed(
  () =>
    form.name.trim() !== '' &&
    form.className.trim() !== '' &&
    form.methodName.trim() !== '' &&
    form.params.every((p) => p.type_name.trim() !== ''),
)

function submit(): void {
  if (!canSubmit.value) return
  const params = form.params.map((p, i) => ({
    name: p.name.trim() || `arg${i}`,
    type_name: p.type_name.trim(),
    generic_type: p.generic_type.trim(),
    required: p.required,
  }))
  const sigParams = params.map((p) => `${p.generic_type || p.type_name} ${p.name}`).join(', ')
  const ret = form.returnGeneric.trim() || form.returnType.trim() || 'void'
  const methodSignature = `${form.staticMethod ? 'static ' : ''}${ret} ${form.methodName.trim()}(${sigParams})`
  emit('create', {
    folderId: form.folderId || null,
    name: form.name.trim(),
    description: form.description.trim(),
    className: form.className.trim(),
    methodId: computedMethodId.value,
    methodName: form.methodName.trim(),
    methodSignature,
    returnType: form.returnType.trim() || 'void',
    returnGeneric: form.returnGeneric.trim(),
    staticMethod: form.staticMethod,
    params,
    instanceKind: form.staticMethod ? 'static' : form.instanceKind,
    beanName: form.beanName.trim() || null,
  })
}
</script>

<template>
  <Modal :open="open" :title="t('java3.createTitle')" width="600px" @close="emit('close')">
    <div class="jcm">
      <div class="jcm-parse">
        <label class="jcm-label">{{ t('java3.quickParseLabel') }}</label>
        <div class="jcm-parse-row">
          <input
            v-model="form.signatureInput"
            class="miyo-input"
            :placeholder="t('java3.quickParsePlaceholder')"
            data-testid="java-create-sig-input"
            @keydown.enter.prevent="parseInput"
          />
          <button
            type="button"
            class="miyo-btn"
            data-testid="java-create-parse-btn"
            @click="parseInput"
          >
            {{ t('java3.parseBtn') }}
          </button>
        </div>
      </div>

      <div class="jcm-grid">
        <label class="jcm-field">
          <span class="jcm-label">{{ t('java3.displayName') }}</span>
          <input
            v-model="form.name"
            class="miyo-input"
            :placeholder="t('java3.displayNamePlaceholder')"
            data-testid="java-create-name"
          />
        </label>
        <label class="jcm-field">
          <span class="jcm-label">{{ t('java3.folderLabel') }}</span>
          <select v-model="form.folderId" class="miyo-input">
            <option value="">{{ t('java3.rootFolder') }}</option>
            <option v-for="f in folders" :key="f.id" :value="f.id">{{ f.name }}</option>
          </select>
        </label>
      </div>

      <label class="jcm-field">
        <span class="jcm-label">{{ t('java3.classNameLabel') }}</span>
        <input
          v-model="form.className"
          class="miyo-input jcm-mono"
          :placeholder="t('java3.classNamePlaceholder')"
          data-testid="java-create-class"
        />
      </label>

      <div class="jcm-grid">
        <label class="jcm-field">
          <span class="jcm-label">{{ t('java3.methodNameLabel') }}</span>
          <input
            v-model="form.methodName"
            class="miyo-input jcm-mono"
            :placeholder="t('java3.methodNamePlaceholder')"
            data-testid="java-create-method"
          />
        </label>
        <label class="jcm-field">
          <span class="jcm-label">{{ t('java3.returnTypeLabel') }}</span>
          <input v-model="form.returnType" class="miyo-input jcm-mono" />
        </label>
      </div>

      <div class="jcm-flags">
        <label class="jcm-check">
          <input v-model="form.staticMethod" type="checkbox" />
          <span>{{ t('java3.staticMethodLabel') }}</span>
        </label>
        <label v-if="!form.staticMethod" class="jcm-inline-select">
          <span class="jcm-label">{{ t('java2.instanceKindLabel') }}</span>
          <select v-model="form.instanceKind" class="miyo-input">
            <option value="auto">{{ t('java2.instanceAuto') }}</option>
            <option value="bean">{{ t('java2.instanceBean') }}</option>
            <option value="new">{{ t('java2.instanceNew') }}</option>
          </select>
        </label>
      </div>

      <div class="jcm-params">
        <div class="jcm-params-head">
          <span class="jcm-label">{{ t('java3.paramsListLabel') }}</span>
          <button type="button" class="miyo-btn miyo-btn-sm" @click="addParam">
            {{ t('java3.addParam') }}
          </button>
        </div>
        <div v-for="(p, idx) in form.params" :key="idx" class="jcm-param-row">
          <input
            v-model="p.name"
            class="miyo-input"
            :placeholder="t('java3.paramNamePh')"
          />
          <input
            v-model="p.type_name"
            class="miyo-input jcm-mono"
            :placeholder="t('java3.paramTypePh')"
          />
          <input
            v-model="p.generic_type"
            class="miyo-input jcm-mono"
            :placeholder="t('java3.paramGenericPh')"
          />
          <label class="jcm-check">
            <input v-model="p.required" type="checkbox" />
            <span>{{ t('java3.paramRequired') }}</span>
          </label>
          <IconButton name="trash" :size="13" :title="t('common.delete')" @click="removeParam(idx)" />
        </div>
      </div>

      <div v-if="computedMethodId" class="jcm-preview jcm-mono">
        {{ computedMethodId }}
      </div>

      <div class="jcm-actions">
        <button type="button" class="miyo-btn" @click="emit('close')">
          {{ t('common.cancel') }}
        </button>
        <button
          type="button"
          class="miyo-btn miyo-btn-primary"
          :disabled="!canSubmit"
          data-testid="java-create-submit"
          @click="submit"
        >
          {{ t('common.save') }}
        </button>
      </div>
    </div>
  </Modal>
</template>

<style scoped>
.jcm {
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.jcm-parse {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 10px;
  border-radius: var(--radius-md);
  background: var(--bg-hover);
}
.jcm-parse-row {
  display: flex;
  gap: 8px;
}
.jcm-parse-row > input {
  flex: 1;
}
.jcm-grid {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 10px;
}
.jcm-field {
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.jcm-label {
  font-size: var(--fs-xs);
  color: var(--text-2);
}
.jcm-mono {
  font-family: var(--font-mono);
}
.jcm-flags {
  display: flex;
  align-items: center;
  gap: 16px;
}
.jcm-check {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: var(--fs-xs);
  color: var(--text-1);
  white-space: nowrap;
}
.jcm-inline-select {
  display: flex;
  align-items: center;
  gap: 8px;
}
.jcm-params {
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.jcm-params-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
}
.jcm-param-row {
  display: grid;
  grid-template-columns: 1fr 1.1fr 1.2fr auto auto;
  gap: 6px;
  align-items: center;
}
.jcm-preview {
  font-size: var(--fs-xxs);
  color: var(--text-2);
  padding: 6px 8px;
  border-radius: var(--radius-sm);
  background: var(--bg-app);
  border: 1px solid var(--border);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.jcm-actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  margin-top: 4px;
}
</style>
