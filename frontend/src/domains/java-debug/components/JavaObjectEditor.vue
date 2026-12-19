<script setup lang="ts">
/**
 * JavaObjectEditor：参数「对象构造模式」的递归可视化构造器。
 *
 * 按类型结构 schema 渲染：
 * - 标量 / 枚举 / 日期 → 对应输入控件；
 * - List / Set / 数组 → 可增删元素的列表（元素递归编辑）；
 * - Map → 键值行（值按泛型类型递归编辑）；
 * - POJO → 字段表单（嵌套复杂字段折叠，支持循环引用保护）；
 * - 接口 / 抽象类 / 无默认构造 / 框架对象 → 明确说明 + 适配器 / Mock 配置编辑。
 *
 * 不伪造可构造性：schema 缺失时退回 JSON 文本编辑并提示原因。
 */
import { computed, ref, watch } from 'vue'
import { useLocaleStore } from '@/stores/locale'
import type { JavaTypeFieldInfo, JavaTypeSchema } from '@/types/miyoApi.d'
import {
  adapterExample,
  coerceScalarInput,
  dateInputToValue,
  dateInputValue,
  formControlFor,
  formValueText,
  inputTypeFor,
  isSimpleKind,
  paramTypeInfo,
  parsedTypeText,
  shortTypeName,
  templateValueFor,
  type ParamKind,
} from '@/domains/java-debug/utils/paramEditor'

defineOptions({ name: 'JavaObjectEditor' })

const props = defineProps<{
  value: unknown
  typeName: string
  genericType?: string
  schemas?: Record<string, JavaTypeSchema>
  depth?: number
  disabled?: boolean
}>()

const emit = defineEmits<{
  'update:value': [value: unknown]
  'request-schema': [typeName: string]
}>()

const t = useLocaleStore().t
const depth = computed(() => props.depth ?? 0)
const schemas = computed<Record<string, JavaTypeSchema>>(() => props.schemas ?? {})
const info = computed(() => paramTypeInfo(props.typeName, props.genericType, schemas.value))
const schema = computed<JavaTypeSchema | null>(() => info.value.schema ?? null)
const kind = computed<ParamKind>(() => info.value.kind)
const control = computed(() => formControlFor(kind.value))
const enumConstants = computed<string[]>(() => schema.value?.enum_constants ?? [])

const SPECIAL_KINDS = new Set<ParamKind>(['interface', 'abstract', 'framework', 'no_ctor'])
const isSpecialKind = computed(() => SPECIAL_KINDS.has(kind.value))

function isPlainObject(value: unknown): value is Record<string, unknown> {
  return value != null && typeof value === 'object' && !Array.isArray(value)
}

// 缺少 schema 且不是内建简单类型时，向父级请求加载类型结构（每类型一次）
watch(
  [() => info.value.parsed.raw, () => schema.value],
  ([raw, sc]) => {
    if (sc || !raw) return
    if (isSimpleKind(kind.value)) return
    if (kind.value === 'array' || kind.value === 'list' || kind.value === 'set' || kind.value === 'map') {
      const element = info.value.element
      if (element && element.raw) emit('request-schema', element.raw)
      return
    }
    emit('request-schema', raw)
  },
  { immediate: true },
)

function emitValue(next: unknown): void {
  emit('update:value', next)
}

// ---------- 标量 / 枚举 / 日期 ----------
function onScalarInput(event: Event): void {
  const target = event.target as HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement
  if (kind.value === 'boolean') {
    emitValue((target as HTMLInputElement).checked)
    return
  }
  if (kind.value === 'enum') {
    emitValue(target.value === '' ? null : target.value)
    return
  }
  if (kind.value === 'date') {
    emitValue(dateInputToValue(target.value))
    return
  }
  emitValue(coerceScalarInput(kind.value, target.value))
}

// ---------- 列表 / 数组 / Set ----------
const listItems = computed<unknown[]>(() => (Array.isArray(props.value) ? props.value : []))
const elementTypeName = computed(() => info.value.element?.raw ?? 'java.lang.Object')
const elementGeneric = computed(() =>
  info.value.element ? parsedTypeText(info.value.element) : '',
)
const elementDefault = computed(() =>
  templateValueFor(elementTypeName.value, elementGeneric.value, schemas.value, depth.value + 1),
)

function addListItem(): void {
  emitValue([...listItems.value, elementDefault.value])
}

function removeListItem(index: number): void {
  const next = [...listItems.value]
  next.splice(index, 1)
  emitValue(next)
}

function updateListItem(index: number, next: unknown): void {
  const items = [...listItems.value]
  items[index] = next
  emitValue(items)
}

// ---------- Map ----------
const mapValueTypeName = computed(() => info.value.element?.raw ?? 'java.lang.Object')
const mapValueGeneric = computed(() =>
  info.value.element ? parsedTypeText(info.value.element) : '',
)
const mapEntries = computed<Array<{ key: string; value: unknown }>>(() => {
  if (!isPlainObject(props.value)) return []
  return Object.keys(props.value).map((key) => ({
    key,
    value: (props.value as Record<string, unknown>)[key],
  }))
})

function setMapEntries(entries: Array<{ key: string; value: unknown }>): void {
  const out: Record<string, unknown> = {}
  for (const entry of entries) out[entry.key] = entry.value
  emitValue(out)
}

function addMapEntry(): void {
  const entries = mapEntries.value.map((e) => ({ ...e }))
  const used = new Set(entries.map((e) => e.key))
  let n = entries.length + 1
  let key = `key${n}`
  while (used.has(key)) {
    n += 1
    key = `key${n}`
  }
  entries.push({
    key,
    value: templateValueFor(mapValueTypeName.value, mapValueGeneric.value, schemas.value, depth.value + 1),
  })
  setMapEntries(entries)
}

function onMapKeyChange(index: number, event: Event): void {
  const target = event.target as HTMLInputElement
  const entries = mapEntries.value.map((e) => ({ ...e }))
  const current = entries[index]
  if (!current) return
  const key = target.value.trim()
  if (!key || entries.some((e, i) => i !== index && e.key === key)) {
    target.value = current.key
    return
  }
  current.key = key
  setMapEntries(entries)
}

function updateMapValue(index: number, next: unknown): void {
  const entries = mapEntries.value.map((e) => ({ ...e }))
  const current = entries[index]
  if (!current) return
  current.value = next
  setMapEntries(entries)
}

function removeMapEntry(index: number): void {
  const entries = mapEntries.value.map((e) => ({ ...e }))
  entries.splice(index, 1)
  setMapEntries(entries)
}

// ---------- POJO ----------
const fields = computed<JavaTypeFieldInfo[]>(() => schema.value?.fields ?? [])
const objValue = computed<Record<string, unknown>>(() =>
  isPlainObject(props.value) ? props.value : {},
)

function updateField(name: string, next: unknown): void {
  emitValue({ ...objValue.value, [name]: next })
}

function fieldKind(field: JavaTypeFieldInfo): ParamKind {
  return paramTypeInfo(field.type, field.generic || field.type, schemas.value).kind
}

function isNestedField(field: JavaTypeFieldInfo): boolean {
  return !isSimpleKind(fieldKind(field))
}

// ---------- 特殊类型 / 适配器 ----------
const adapterId = computed<string | null>(() => {
  const ids = schema.value?.adapter_ids ?? []
  const specific = ids.find((id) => id !== 'interface_mock')
  if (specific) return specific
  return kind.value === 'interface' ? 'interface_mock' : null
})

const specialHint = computed(() => {
  if (schema.value?.reason) return schema.value.reason
  if (kind.value === 'interface') return t('java4.interfaceHint')
  if (kind.value === 'abstract') return t('java4.abstractHint')
  if (kind.value === 'framework') return t('java4.frameworkHint')
  if (kind.value === 'no_ctor') return t('java4.noCtorHint')
  return ''
})

function fillAdapterExample(): void {
  if (!adapterId.value) return
  emitValue(adapterExample(adapterId.value))
}

// ---------- JSON 回退编辑 ----------
const jsonDraft = ref<string | null>(null)
const jsonError = ref('')

const jsonText = computed(() => {
  if (jsonDraft.value != null) return jsonDraft.value
  try {
    return JSON.stringify(props.value ?? null, null, 2)
  } catch {
    return ''
  }
})

function onJsonInput(event: Event): void {
  const raw = (event.target as HTMLTextAreaElement).value
  jsonDraft.value = raw
  try {
    const parsed = JSON.parse(raw) as unknown
    jsonError.value = ''
    emitValue(parsed)
  } catch (e) {
    jsonError.value = String(e instanceof Error ? e.message : e)
  }
}

watch([() => props.typeName, () => props.genericType], () => {
  jsonDraft.value = null
  jsonError.value = ''
})

watch(
  () => props.value,
  (next) => {
    if (jsonDraft.value == null) return
    try {
      if (JSON.stringify(JSON.parse(jsonDraft.value)) === JSON.stringify(next)) return
    } catch {
      return // 草稿仍是非法 JSON：保留用户输入
    }
    jsonDraft.value = null
    jsonError.value = ''
  },
)

const showList = computed(
  () => kind.value === 'array' || kind.value === 'list' || kind.value === 'set',
)
const showPojo = computed(() => kind.value === 'pojo' && !!schema.value && fields.value.length > 0)
</script>

<template>
  <div class="joe" :class="{ 'joe-root': depth === 0 }" :data-kind="kind">
    <!-- 标量 / 枚举 / 日期 -->
    <template v-if="isSimpleKind(kind)">
      <label v-if="control === 'checkbox'" class="joe-bool">
        <input
          type="checkbox"
          :checked="value === true"
          :disabled="disabled"
          data-testid="joe-checkbox"
          @change="onScalarInput"
        />
        <span>{{ value === true ? t('java4.boolTrue') : t('java4.boolFalse') }}</span>
      </label>
      <select
        v-else-if="control === 'enum' && enumConstants.length > 0"
        class="miyo-input joe-input"
        :value="typeof value === 'string' ? value : ''"
        :disabled="disabled"
        data-testid="joe-enum"
        @change="onScalarInput"
      >
        <option value="">{{ t('java4.selectEnum') }}</option>
        <option v-for="c in enumConstants" :key="c" :value="c">{{ c }}</option>
      </select>
      <input
        v-else-if="control === 'date'"
        class="miyo-input joe-input"
        type="datetime-local"
        :value="dateInputValue(value)"
        :disabled="disabled"
        data-testid="joe-date"
        @input="onScalarInput"
      />
      <input
        v-else
        class="miyo-input joe-input"
        :class="{ 'joe-mono': control === 'number' }"
        :type="inputTypeFor(kind)"
        :step="kind === 'integer' ? 1 : kind === 'decimal' ? 'any' : undefined"
        :maxlength="kind === 'char' ? 1 : undefined"
        :value="formValueText(value)"
        :disabled="disabled"
        :data-testid="`joe-input-${kind}`"
        @input="onScalarInput"
      />
    </template>

    <!-- List / Set / 数组 -->
    <div v-else-if="showList" class="joe-list" data-testid="joe-list">
      <div v-if="depth >= 5" class="joe-fallback">
        <textarea
          class="miyo-input joe-textarea"
          rows="3"
          spellcheck="false"
          :value="jsonText"
          :disabled="disabled"
          data-testid="joe-json-input"
          @input="onJsonInput"
        />
        <p v-if="jsonError" class="joe-error">{{ jsonError }}</p>
      </div>
      <template v-else>
        <div v-for="(item, i) in listItems" :key="i" class="joe-item" data-testid="joe-item">
          <div class="joe-item-editor">
            <JavaObjectEditor
              :value="item"
              :type-name="elementTypeName"
              :generic-type="elementGeneric"
              :schemas="schemas"
              :depth="depth + 1"
              :disabled="disabled"
              @update:value="updateListItem(i, $event)"
              @request-schema="emit('request-schema', $event)"
            />
          </div>
          <button
            type="button"
            class="miyo-btn joe-mini"
            :disabled="disabled"
            :data-testid="`joe-remove-${i}`"
            @click="removeListItem(i)"
          >
            {{ t('java4.remove') }}
          </button>
        </div>
        <button
          type="button"
          class="miyo-btn joe-mini joe-add"
          :disabled="disabled"
          data-testid="joe-add"
          @click="addListItem"
        >
          {{ t('java4.addItem') }}
        </button>
      </template>
    </div>

    <!-- Map -->
    <div v-else-if="kind === 'map'" class="joe-map" data-testid="joe-map">
      <div v-if="depth >= 5" class="joe-fallback">
        <textarea
          class="miyo-input joe-textarea"
          rows="3"
          spellcheck="false"
          :value="jsonText"
          :disabled="disabled"
          data-testid="joe-json-input"
          @input="onJsonInput"
        />
        <p v-if="jsonError" class="joe-error">{{ jsonError }}</p>
      </div>
      <template v-else>
        <div
          v-for="(entry, i) in mapEntries"
          :key="entry.key"
          class="joe-map-row"
          data-testid="joe-map-row"
        >
          <input
            class="miyo-input joe-map-key"
            type="text"
            :value="entry.key"
            :disabled="disabled"
            :data-testid="`joe-map-key-${i}`"
            @change="onMapKeyChange(i, $event)"
          />
          <div class="joe-map-value">
            <JavaObjectEditor
              :value="entry.value"
              :type-name="mapValueTypeName"
              :generic-type="mapValueGeneric"
              :schemas="schemas"
              :depth="depth + 1"
              :disabled="disabled"
              @update:value="updateMapValue(i, $event)"
              @request-schema="emit('request-schema', $event)"
            />
          </div>
          <button
            type="button"
            class="miyo-btn joe-mini"
            :disabled="disabled"
            :data-testid="`joe-map-remove-${i}`"
            @click="removeMapEntry(i)"
          >
            {{ t('java4.remove') }}
          </button>
        </div>
        <button
          type="button"
          class="miyo-btn joe-mini joe-add"
          :disabled="disabled"
          data-testid="joe-map-add"
          @click="addMapEntry"
        >
          {{ t('java4.addEntry') }}
        </button>
      </template>
    </div>

    <!-- POJO 字段表单 -->
    <div v-else-if="showPojo" class="joe-object" data-testid="joe-object">
      <div
        v-for="f in fields"
        :key="f.name"
        class="joe-field"
        :data-testid="`joe-field-${f.name}`"
      >
        <details v-if="isNestedField(f)" class="joe-nested" :open="depth < 1">
          <summary class="joe-field-label">
            <span class="joe-field-name">{{ f.name }}</span>
            <span class="joe-field-type">{{ shortTypeName(f.generic || f.type) }}</span>
          </summary>
          <div class="joe-field-body">
            <JavaObjectEditor
              :value="objValue[f.name]"
              :type-name="f.type"
              :generic-type="f.generic || f.type"
              :schemas="schemas"
              :depth="depth + 1"
              :disabled="disabled"
              @update:value="updateField(f.name, $event)"
              @request-schema="emit('request-schema', $event)"
            />
          </div>
        </details>
        <div v-else class="joe-field-inline">
          <span class="joe-field-label">
            <span class="joe-field-name">{{ f.name }}</span>
            <span class="joe-field-type">{{ shortTypeName(f.generic || f.type) }}</span>
          </span>
          <JavaObjectEditor
            :value="objValue[f.name]"
            :type-name="f.type"
            :generic-type="f.generic || f.type"
            :schemas="schemas"
            :depth="depth + 1"
            :disabled="disabled"
            @update:value="updateField(f.name, $event)"
            @request-schema="emit('request-schema', $event)"
          />
        </div>
      </div>
    </div>

    <!-- 接口 / 抽象类 / 无默认构造 / 框架对象 -->
    <div v-else-if="isSpecialKind" class="joe-special" data-testid="joe-special-hint">
      <p class="joe-special-reason">{{ specialHint }}</p>
      <div v-if="adapterId" class="joe-adapter-row">
        <span class="joe-adapter-id">{{ t('java4.adapterConfigHint', { id: adapterId }) }}</span>
        <button
          type="button"
          class="miyo-btn joe-mini"
          :disabled="disabled"
          data-testid="joe-adapter-fill"
          @click="fillAdapterExample"
        >
          {{ t('java4.fillAdapterExample') }}
        </button>
      </div>
      <textarea
        class="miyo-input joe-textarea"
        rows="4"
        spellcheck="false"
        :value="jsonText"
        :disabled="disabled"
        data-testid="joe-json-input"
        @input="onJsonInput"
      />
      <p v-if="jsonError" class="joe-error">{{ jsonError }}</p>
    </div>

    <!-- schema 缺失 / 字段为空：JSON 回退 -->
    <div v-else class="joe-fallback" data-testid="joe-json-fallback">
      <p class="joe-hint">
        {{ schema ? t('java4.noFields') : t('java4.schemaUnavailable') }}
      </p>
      <textarea
        class="miyo-input joe-textarea"
        rows="4"
        spellcheck="false"
        :value="jsonText"
        :disabled="disabled"
        data-testid="joe-json-input"
        @input="onJsonInput"
      />
      <p v-if="jsonError" class="joe-error">{{ jsonError }}</p>
    </div>
  </div>
</template>

<style scoped>
.joe {
  display: flex;
  flex-direction: column;
  gap: 6px;
  min-width: 0;
}
.joe-root {
  width: 100%;
}
.joe-input {
  width: 100%;
  font-size: var(--fs-xs);
  font-family: var(--font-mono, monospace);
}
.joe-mono {
  font-family: var(--font-mono, monospace);
}
.joe-bool {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: var(--fs-xs);
  color: var(--text-2);
  cursor: pointer;
}
.joe-list,
.joe-map,
.joe-object {
  display: flex;
  flex-direction: column;
  gap: 6px;
  min-width: 0;
}
.joe-item,
.joe-map-row {
  display: flex;
  align-items: flex-start;
  gap: 6px;
  padding: 6px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-panel);
  min-width: 0;
}
.joe-item-editor,
.joe-map-value {
  flex: 1;
  min-width: 0;
}
.joe-map-key {
  width: 120px;
  flex-shrink: 0;
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-xxs);
}
.joe-mini {
  font-size: var(--fs-xxs);
  padding: 3px 8px;
  flex-shrink: 0;
}
.joe-add {
  align-self: flex-start;
}
.joe-field {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
}
.joe-field-inline {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 0;
}
.joe-field-label {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: var(--fs-xxs);
  color: var(--text-2);
  cursor: default;
}
.joe-field-name {
  font-weight: 600;
  font-family: var(--font-mono, monospace);
  color: var(--text-1);
}
.joe-field-type {
  color: var(--text-3);
  font-family: var(--font-mono, monospace);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.joe-nested {
  border: 1px dashed var(--border);
  border-radius: var(--radius-md);
  padding: 4px 8px;
  min-width: 0;
}
.joe-nested summary {
  cursor: pointer;
  list-style: none;
}
.joe-nested summary::-webkit-details-marker {
  display: none;
}
.joe-field-body {
  margin-top: 6px;
  padding-left: 8px;
  border-left: 2px solid var(--border);
  min-width: 0;
}
.joe-special {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 8px 10px;
  border-radius: var(--radius-md);
  background: var(--warning-tint);
  font-size: var(--fs-xxs);
  line-height: 1.55;
  min-width: 0;
}
.joe-special-reason {
  margin: 0;
  color: var(--warning);
  word-break: break-word;
}
.joe-adapter-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  flex-wrap: wrap;
}
.joe-adapter-id {
  color: var(--text-2);
  font-family: var(--font-mono, monospace);
  word-break: break-all;
}
.joe-fallback {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
}
.joe-hint {
  margin: 0;
  font-size: var(--fs-xxs);
  color: var(--text-3);
  line-height: 1.5;
}
.joe-textarea {
  width: 100%;
  resize: vertical;
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-xxs);
  line-height: 1.5;
}
.joe-error {
  margin: 0;
  font-size: var(--fs-xxs);
  color: var(--danger);
  word-break: break-word;
}
</style>
