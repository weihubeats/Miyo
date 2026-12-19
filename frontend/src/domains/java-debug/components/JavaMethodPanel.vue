<script setup lang="ts">
/**
 * JavaMethodPanel：中间列——方法选择 + 方法信息 + 参数编辑 + 实例来源 + 执行。
 *
 * 结构：上方紧凑方法列表（可搜索），下方方法调用编辑器（结构化签名 / 参数 /
 * 实例来源 / 执行配置），无选中方法时给出清晰引导。参数双模式编辑：
 * 可视化表单（按形参类型生成输入框）/ JSON 原始编辑器（JsonCodeMirror），
 * 可互切；复杂类型参数支持内联直接编辑 + 多行 JSON 弹层。执行前做基本校验
 * （JSON 合法 + 参数个数匹配），方法名命中危险关键词时二次确认。
 */
import { computed, nextTick, onMounted, onUnmounted, reactive, ref, watch } from 'vue'
import CustomSelect, { type SelectOption } from '@/components/ui/CustomSelect.vue'
import EmptyState from '@/components/ui/EmptyState.vue'
import Icon from '@/components/ui/Icon.vue'
import JsonCodeMirror from '@/components/ui/JsonCodeMirror.vue'
import Modal from '@/components/ui/Modal.vue'
import SearchInput from '@/components/ui/SearchInput.vue'
import SegmentedControl, { type SegmentOption } from '@/components/ui/SegmentedControl.vue'
import Skeleton from '@/components/ui/Skeleton.vue'
import Spinner from '@/components/ui/Spinner.vue'
import JavaMethodInfoCard from '@/domains/java-debug/components/JavaMethodInfoCard.vue'
import JavaObjectEditor from '@/domains/java-debug/components/JavaObjectEditor.vue'
import { useLocaleStore } from '@/stores/locale'
import {
  adapterExample,
  annotationHint,
  buildParamTemplate,
  coerceScalarInput,
  dateInputToValue,
  dateInputValue,
  formatArrayText,
  formatJsonText,
  formatValidationIssue,
  formControlFor,
  formValueText,
  inputTypeFor,
  isComplexParam as paramEditorIsComplexParam,
  isInferredName,
  isRequiredParam,
  paramGroup,
  paramTypeInfo,
  parseArrayText,
  parseJsonWithLocation,
  parsedTypeText,
  validateParamValue,
  type ParamGroup,
  type ParamKind,
  type ParamTypeInfo,
  type ParamValidationIssue,
} from '@/domains/java-debug/utils/paramEditor'
import type {
  JavaAgentConstructorInfo,
  JavaAgentParamAdapterInfo,
  JavaInvocationRecord,
  JavaMethodInfo,
  JavaParamInfo,
  JavaTypeSchema,
} from '@/types/miyoApi.d'

/** 参数模板条目（由 store 持久化；面板只负责展示与触发应用/删除）。 */
interface ParamTemplateView {
  id: string
  name: string
  method_id: string
  method_name: string
  signature: string
  param_types: string[]
  args: unknown[]
  created_at: string
}

/** 兼容方法条目（复制其他方法的兼容参数）。 */
interface CompatibleMethodView {
  method_id: string
  method_name: string
  signature: string
  args: unknown[]
}

const props = defineProps<{
  className: string | null
  methods: JavaMethodInfo[]
  loading: boolean
  activeMethodId: string | null
  argsJson: string
  editMode: 'form' | 'json' | 'object'
  invoking: boolean
  hasConnection: boolean
  hasTemplate: boolean
  /** attach 模式扩展：实例解析策略 / 风险分级（v1 runtime 模式不传）。 */
  attachMode?: boolean
  agentRisk?: string | null
  agentRiskReason?: string | null
  /** 危险操作分类（payment / refund / mq_ack / db_write / file / http / destructive）。 */
  agentRiskCategories?: string[]
  canInstantiate?: boolean
  isProxy?: boolean
  canSaveToProject?: boolean
  /** 当前类可用构造器（新建实例时选择 + 构造参数编辑）。 */
  constructors?: JavaAgentConstructorInfo[]
  /** 参数适配器目录（框架类型 / Mock 提示）。 */
  paramAdapters?: JavaAgentParamAdapterInfo[]
  /** 最近一次调用失败原因（实例创建失败 / 参数适配失败等）。 */
  invokeError?: string | null
  /** 类型结构 schema 缓存（对象构造模式 / 复杂参数分类）。 */
  schemas?: Record<string, JavaTypeSchema>
  /** 类型结构加载中标记。 */
  schemaLoading?: Record<string, boolean>
  /** 历史调用记录（从历史恢复参数）。 */
  historyRecords?: JavaInvocationRecord[]
  /** 当前方法已保存的参数模板。 */
  paramTemplates?: ParamTemplateView[]
  /** 其他方法的兼容参数模板。 */
  compatibleTemplates?: ParamTemplateView[]
  /** 其他参数类型一致的方法（复制兼容参数）。 */
  compatibleMethods?: CompatibleMethodView[]
}>()

const emit = defineEmits<{
  selectMethod: [method: JavaMethodInfo]
  'update:argsJson': [value: string]
  'update:editMode': [value: 'form' | 'json' | 'object']
  'update:timeout': [value: number | null]
  'update:instanceKind': [value: 'auto' | 'static' | 'bean' | 'new']
  'update:newConsent': [value: boolean]
  'update:constructorIndex': [value: number | null]
  'update:constructorArgsJson': [value: string]
  connect: []
  run: []
  cancel: []
  saveTemplate: []
  useTemplate: []
  saveToProject: []
  requestSchema: [typeName: string]
  saveParamTemplate: [name: string]
  deleteParamTemplate: [id: string]
  importArgs: []
  exportArgs: []
}>()
const timeoutValue = ref<number | null>(null)
/** 参数编辑区锚点：选中方法后滚进视线（方法多时用户看不到调用入口）。 */
const editorRef = ref<HTMLElement | null>(null)
const methodSearch = ref('')

/** attach 实例解析选项（实例方法才有意义；static 方法固定 static）。 */
const instanceOptions = computed<SegmentOption[]>(() => [
  { value: 'auto', label: t('java2.instanceAuto') },
  { value: 'static', label: t('java2.instanceStatic') },
  { value: 'bean', label: t('java2.instanceBean') },
  { value: 'new', label: t('java2.instanceNew') },
])

const instanceDescKeys: Record<'auto' | 'static' | 'bean' | 'new', string> = {
  auto: 'java2.instanceDescAuto',
  static: 'java2.instanceDescStatic',
  bean: 'java2.instanceDescBean',
  new: 'java2.instanceDescNew',
}

// attach 实例策略：外部受控值（store） + new 前置确认
const instanceKindValue = defineModel<'auto' | 'static' | 'bean' | 'new'>('instanceKind', {
  default: 'auto',
})
const newConsent = defineModel<boolean>('newConsent', { default: false })
/** 新建实例：选中的构造器下标 + 构造参数 JSON 文本（受控于 store）。 */
const constructorIndexValue = defineModel<number | null>('constructorIndex', { default: null })
const constructorArgsJson = defineModel<string>('constructorArgsJson', { default: '[]' })

function onInstanceKindChange(value: string | number | null): void {
  const kind = String(value) as 'auto' | 'static' | 'bean' | 'new'
  instanceKindValue.value = kind
  if (kind !== 'new') {
    newConsent.value = false
  }
}

function onTimeoutChange(event: Event): void {
  const raw = (event.target as HTMLInputElement).value.trim()
  const parsed = raw === '' ? null : Number.parseInt(raw, 10)
  timeoutValue.value = parsed !== null && Number.isFinite(parsed) && parsed > 0 ? parsed : null
  emit('update:timeout', timeoutValue.value)
}

const locale = useLocaleStore()
const t = locale.t

const activeMethod = computed(
  () => props.methods.find((m) => m.method_id === props.activeMethodId) ?? null,
)

const instanceHint = computed(() => t(instanceDescKeys[instanceKindValue.value] ?? instanceDescKeys.auto))

// ---------- 构造器选择 / 构造参数（任务五：普通实例方法通过构造器创建） ----------
function simpleTypeName(typeName: string): string {
  const clean = (typeName || '').replace(/\?$/, '')
  const dot = clean.lastIndexOf('.')
  return dot >= 0 ? clean.slice(dot + 1) : clean
}

const selectedCtor = computed<JavaAgentConstructorInfo | null>(() => {
  const list = props.constructors ?? []
  if (list.length === 0) return null
  const idx = constructorIndexValue.value
  if (idx != null && idx >= 0 && idx < list.length) return list[idx] ?? null
  const noArg = list.findIndex((c) => c.param_types.length === 0)
  return list[noArg >= 0 ? noArg : 0] ?? null
})

const constructorOptions = computed<SelectOption[]>(() =>
  (props.constructors ?? []).map((c, i) => ({
    value: i,
    label: ctorLabel(c, i),
  })),
)

function ctorLabel(ctor: JavaAgentConstructorInfo, index: number): string {
  const params = ctor.params
    .map((p) => `${simpleTypeName(p.type)} ${p.name}`)
    .join(', ')
  return `#${index + 1} (${params})`
}

function ctorDefaultValue(typeName: string): unknown {
  if (typeName === 'boolean' || typeName === 'java.lang.Boolean') return false
  if (
    [
      'byte', 'short', 'int', 'long', 'float', 'double',
      'java.lang.Byte', 'java.lang.Short', 'java.lang.Integer', 'java.lang.Long',
      'java.lang.Float', 'java.lang.Double',
    ].includes(typeName)
  ) {
    return 0
  }
  if (typeName === 'java.lang.String' || typeName === 'java.lang.CharSequence') return ''
  if (typeName.endsWith('[]')) return []
  if (typeName.startsWith('java.util.List') || typeName.startsWith('java.util.Set')) return []
  if (typeName.startsWith('java.util.Map')) return {}
  return {}
}

function ctorSkeleton(ctor: JavaAgentConstructorInfo | null): string {
  if (!ctor) return '[]'
  return JSON.stringify(ctor.param_types.map((tn) => ctorDefaultValue(tn)), null, 2)
}

function onConstructorChange(value: string | number): void {
  const idx = Number(value)
  constructorIndexValue.value = Number.isFinite(idx) ? idx : null
  constructorArgsJson.value = ctorSkeleton(selectedCtor.value)
}

function fillCtorTemplate(): void {
  constructorArgsJson.value = ctorSkeleton(selectedCtor.value)
}

const ctorPlaceholder = computed(() => {
  const ctor = selectedCtor.value
  if (!ctor) return '[]'
  return `[${ctor.param_types.map(simpleTypeName).join(', ')}]`
})

/** 构造参数校验（仅 new 模式；与 Agent 侧按所选构造器转换对齐）。 */
const ctorError = computed(() => {
  if (instanceKindValue.value !== 'new') return ''
  let parsed: unknown
  try {
    parsed = JSON.parse(constructorArgsJson.value || '[]')
  } catch (e) {
    return t('java5.ctorArgsInvalid', {
      message: String(e instanceof Error ? e.message : e),
    })
  }
  if (!Array.isArray(parsed)) return t('java5.ctorArgsArray')
  const ctor = selectedCtor.value
  if (ctor && parsed.length !== ctor.param_types.length) {
    return t('java5.ctorArgsCount', {
      expected: ctor.param_types.length,
      actual: parsed.length,
    })
  }
  return ''
})

function onConstructorArgsInput(event: Event): void {
  constructorArgsJson.value = (event.target as HTMLTextAreaElement).value
}

// ---------- 危险操作分类（支付 / 退款 / MQ 确认 / 数据库写入 / 文件 / HTTP） ----------
const RISK_CATEGORY_KEYS: Record<string, string> = {
  payment: 'java5.riskPayment',
  refund: 'java5.riskRefund',
  mq_ack: 'java5.riskMqAck',
  mq_publish: 'java5.riskMqPublish',
  db_write: 'java5.riskDbWrite',
  file: 'java5.riskFile',
  http: 'java5.riskHttp',
  destructive: 'java5.riskDestructive',
}
/** 需要二次确认的高危分类（其余分类仅提示）。 */
const CONFIRM_CATEGORIES = new Set(['payment', 'refund', 'mq_ack', 'destructive'])

const riskCategories = computed(() => props.agentRiskCategories ?? [])
const confirmCategories = computed(() =>
  riskCategories.value.filter((c) => CONFIRM_CATEGORIES.has(c)),
)

function riskCategoryLabel(id: string): string {
  const key = RISK_CATEGORY_KEYS[id]
  return key ? t(key) : id
}

// ---------- 参数适配器提示（框架类型 / 接口 Mock） ----------
interface ParamAdapterHint {
  id: string
  title: string
  hint: string
}

const ADAPTER_HINT_RULES: Array<{ id: string; match: (type: string) => boolean }> = [
  { id: 'kafka_consumer_record', match: (type) => type === 'org.apache.kafka.clients.consumer.ConsumerRecord' },
  { id: 'kafka_producer_record', match: (type) => type === 'org.apache.kafka.clients.producer.ProducerRecord' },
  {
    id: 'kafka_acknowledgment',
    match: (type) =>
      type === 'org.springframework.kafka.support.Acknowledgment' ||
      (type.endsWith('.Acknowledgment') && type.toLowerCase().includes('kafka')),
  },
  {
    id: 'servlet_request',
    match: (type) =>
      [
        'javax.servlet.http.HttpServletRequest',
        'jakarta.servlet.http.HttpServletRequest',
        'javax.servlet.ServletRequest',
        'jakarta.servlet.ServletRequest',
      ].includes(type),
  },
  {
    id: 'servlet_response',
    match: (type) =>
      [
        'javax.servlet.http.HttpServletResponse',
        'jakarta.servlet.http.HttpServletResponse',
        'javax.servlet.ServletResponse',
        'jakarta.servlet.ServletResponse',
      ].includes(type),
  },
  {
    id: 'servlet_session',
    match: (type) =>
      ['javax.servlet.http.HttpSession', 'jakarta.servlet.http.HttpSession'].includes(type),
  },
  {
    id: 'spring_application_context',
    match: (type) =>
      [
        'org.springframework.context.ApplicationContext',
        'org.springframework.context.ConfigurableApplicationContext',
        'org.springframework.web.context.WebApplicationContext',
        'org.springframework.beans.factory.BeanFactory',
        'org.springframework.beans.factory.ListableBeanFactory',
      ].includes(type),
  },
  {
    id: 'spring_message',
    match: (type) =>
      [
        'org.springframework.messaging.Message',
        'org.springframework.messaging.support.GenericMessage',
      ].includes(type),
  },
]

function adapterHintFor(p: JavaParamInfo): ParamAdapterHint | null {
  const rule = ADAPTER_HINT_RULES.find((r) => r.match(p.type_name || ''))
  if (!rule) return null
  const meta = (props.paramAdapters ?? []).find((a) => a.id === rule.id)
  return {
    id: rule.id,
    title: meta?.title ?? rule.id,
    hint: meta?.config_hint ?? '',
  }
}

const paramAdapterHints = computed<Record<number, ParamAdapterHint | null>>(() => {
  const out: Record<number, ParamAdapterHint | null> = {}
  activeMethod.value?.params.forEach((p, i) => {
    out[i] = adapterHintFor(p)
  })
  return out
})

function fillAdapterExample(index: number, hint: ParamAdapterHint): void {
  const next = [...parsedArgs.value]
  const count = activeMethod.value?.params.length ?? next.length
  while (next.length < count) next.push(null)
  next[index] = adapterExample(hint.id)
  const text = JSON.stringify(next, null, 2)
  formValues.value = next
  complexDrafts.value[index] = JSON.stringify(next[index])
  delete complexErrors.value[index]
  emit('update:argsJson', text)
}

const filteredMethods = computed(() => {
  const term = methodSearch.value.trim().toLowerCase()
  if (!term) return props.methods
  return props.methods.filter((m) => {
    if (m.method_name.toLowerCase().includes(term)) return true
    if (m.signature.toLowerCase().includes(term)) return true
    if ((m.return_generic || m.return_type).toLowerCase().includes(term)) return true
    return m.params.some(
      (p) =>
        p.name.toLowerCase().includes(term) ||
        p.type_name.toLowerCase().includes(term) ||
        p.generic_type.toLowerCase().includes(term),
    )
  })
})

const modeOptions = computed<SegmentOption[]>(() => [
  { value: 'form', label: t('java.modeForm') },
  { value: 'json', label: t('java.modeJson') },
  { value: 'object', label: t('java4.modeObject') },
])

/** 收进高级设置后，标题区仍用只读 chip 提示当前编辑模式。 */
const editModeLabel = computed(
  () => modeOptions.value.find((o) => o.value === props.editMode)?.label ?? t('java.modeForm'),
)

/** JSON 解析状态（模式切换 / 校验共用）。 */
const formValues = ref<unknown[]>([])
/**
 * 复杂参数的内联草稿 / 错误（必须定义在 `watch(immediate: true)` **之前**：
 * 该 watch 在 setup 期就会跑，晚定义会命中 TDZ
 * 「Cannot access 'complexDrafts' before initialization」）。
 */
const complexDrafts = ref<Record<number, string>>({})
const complexErrors = ref<Record<number, string>>({})
/** 基本数组（int[] / String[]）的文本草稿 / 错误（按逗号分隔编辑）。 */
const arrayDrafts = ref<Record<number, string>>({})
const arrayErrors = ref<Record<number, string>>({})
/** 复杂参数折叠状态（默认展开，可逐个折叠）。 */
const collapsedParams = ref<Record<number, boolean>>({})
/** argsJson → 表单值（JSON 模式切回表单 / 对象构造时同步）。 */
watch(
  [() => props.argsJson, () => props.editMode],
  ([json, mode]) => {
    if (mode !== 'form' && mode !== 'object') return
    try {
      const parsed = JSON.parse(json || '[]') as unknown
      if (Array.isArray(parsed)) {
        formValues.value = parsed
        // 外部换了参数（切方法 / 重跑回填）：丢弃内联草稿，下次从新值重新渲染
        complexDrafts.value = {}
        complexErrors.value = {}
      }
    } catch {
      // JSON 语法错误由 jsonIssue 统一带行列展示；此处保留上一次表单值
    }
  },
  { immediate: true },
)

/** 方法切换：清空参数草稿 / 错误 / 折叠状态（否则沿用上一个方法的输入）。 */
watch(
  () => props.activeMethodId,
  () => {
    complexDrafts.value = {}
    complexErrors.value = {}
    arrayDrafts.value = {}
    arrayErrors.value = {}
    collapsedParams.value = {}
    jsonNotice.value = ''
    templateModalOpen.value = false
    dangerousConfirm.value = false
    methodSearch.value = ''
  },
)

/**
 * 选中方法后把参数编辑区滚进视线。
 *
 * 方法数量多的类（实测 22 个），方法列表占满中间列，参数框与「执行」按钮在
 * 视口之外，用户会以为「没有调用入口」（真实截图）。列表已限高，这里再做一次
 * 平滑滚动兜底；`prefers-reduced-motion` 交给全局样式处理。
 */
watch(
  () => props.activeMethodId,
  async (id) => {
    if (!id) return
    await nextTick()
    editorRef.value?.scrollIntoView({ block: 'nearest', behavior: 'smooth' })
  },
)

/** 表单值 → argsJson（输入即回写）。 */
function onFormInput(): void {
  try {
    emit('update:argsJson', JSON.stringify(formValues.value, null, 2))
  } catch {
    // formValues 恒为数组，不触发。
  }
}

function setMode(mode: string): void {
  const next = mode as 'form' | 'json' | 'object'
  if (next === 'json' && props.editMode !== 'json') {
    emit('update:argsJson', JSON.stringify(formValues.value, null, 2))
  }
  emit('update:editMode', next)
}

const parsedArgs = computed<unknown[]>(() => {
  try {
    const value = JSON.parse(props.argsJson || '[]') as unknown
    return Array.isArray(value) ? value : []
  } catch {
    return []
  }
})

/** JSON 语法校验（带行列定位）。 */
const jsonIssue = computed(() => {
  const result = parseJsonWithLocation(props.argsJson || '[]')
  return result.ok ? null : result.issue
})

const parsedArgsIsArray = computed(() => {
  const result = parseJsonWithLocation(props.argsJson || '[]')
  return result.ok && Array.isArray(result.value)
})

/** 每个参数的即时校验错误（类型 / 枚举 / 数组与 Map 形状）。 */
const paramIssues = computed<Record<number, ParamValidationIssue>>(() => {
  const out: Record<number, ParamValidationIssue> = {}
  const method = activeMethod.value
  if (!method || !parsedArgsIsArray.value) return out
  const values = parsedArgs.value
  method.params.forEach((p, i) => {
    if (i >= values.length) return
    const issue = validateParamValue(p, values[i], props.schemas)
    if (issue) out[i] = issue
  })
  return out
})

const paramIssueTexts = computed<Record<number, string>>(() => {
  const out: Record<number, string> = {}
  for (const [key, issue] of Object.entries(paramIssues.value)) {
    out[Number(key)] = formatValidationIssue(issue, (k, p) => t(k, p))
  }
  return out
})

/** 参数形状校验：JSON 合法 + 个数 + 类型（后端仍会做终检并回传错误）。 */
const validationError = computed(() => {
  const issue = jsonIssue.value
  if (issue) {
    if (issue.line != null && issue.column != null) {
      return t('java4.jsonErrorAt', {
        message: issue.message,
        line: issue.line,
        column: issue.column,
      })
    }
    return t('java.argsJsonInvalid', { message: issue.message })
  }
  if (!parsedArgsIsArray.value) return t('java4.argsNotArray')
  if (activeMethod.value && parsedArgs.value.length !== activeMethod.value.params.length) {
    return t('java.argsCountMismatch', {
      expected: activeMethod.value.params.length,
      actual: parsedArgs.value.length,
    })
  }
  const complexIndex = Object.keys(complexErrors.value)[0]
  if (complexIndex != null) return complexErrors.value[Number(complexIndex)] ?? ''
  const arrayIndex = Object.keys(arrayErrors.value)[0]
  if (arrayIndex != null) return arrayErrors.value[Number(arrayIndex)] ?? ''
  const firstIssue = Object.keys(paramIssueTexts.value)[0]
  if (firstIssue != null) {
    const idx = Number(firstIssue)
    const p = activeMethod.value?.params[idx]
    return t('java4.paramError', {
      index: idx + 1,
      name: p?.name ?? '',
      message: paramIssueTexts.value[idx] ?? '',
    })
  }
  return ''
})

const runnable = computed(
  () =>
    !!activeMethod.value &&
    !props.invoking &&
    !validationError.value &&
    !ctorError.value &&
    props.hasConnection,
)

// ---------- 参数信息 / 类型识别 / 分组（任务四） ----------
function paramInfo(p: JavaParamInfo): ParamTypeInfo {
  return paramTypeInfo(p.type_name, p.generic_type, props.schemas)
}

function paramKind(p: JavaParamInfo): ParamKind {
  return paramInfo(p).kind
}

function paramControl(p: JavaParamInfo) {
  return formControlFor(paramKind(p))
}

function enumConstantsFor(p: JavaParamInfo): string[] {
  return paramInfo(p).schema?.enum_constants ?? []
}

function paramDescription(p: JavaParamInfo): string {
  const hint = annotationHint(p.annotations)
  return hint ? t('java4.descAnnotations', { list: hint }) : t('java4.descUnavailable')
}

interface ParamEntry {
  param: JavaParamInfo
  index: number
  info: ParamTypeInfo
}

const GROUP_ORDER: ParamGroup[] = ['scalar', 'enum', 'collection', 'map', 'object', 'special']
const GROUP_LABEL_KEYS: Record<ParamGroup, string> = {
  scalar: 'java4.groupScalar',
  enum: 'java4.groupEnum',
  collection: 'java4.groupCollection',
  map: 'java4.groupMap',
  object: 'java4.groupObject',
  special: 'java4.groupSpecial',
}

/** 参数按类型分组（保持声明顺序内的相对次序）。 */
const paramGroups = computed<Array<{ group: ParamGroup; labelKey: string; items: ParamEntry[] }>>(() => {
  const buckets = new Map<ParamGroup, ParamEntry[]>()
  activeMethod.value?.params.forEach((param, index) => {
    const info = paramInfo(param)
    const group = paramGroup(info.kind)
    const list = buckets.get(group) ?? []
    list.push({ param, index, info })
    buckets.set(group, list)
  })
  return GROUP_ORDER.filter((g) => buckets.has(g)).map((g) => ({
    group: g,
    labelKey: GROUP_LABEL_KEYS[g],
    items: buckets.get(g) ?? [],
  }))
})

/** 标量 / 枚举 / 日期控件输入归一。 */
function onScalarControl(index: number, event: Event, p: JavaParamInfo): void {
  const kind = paramKind(p)
  const target = event.target as HTMLInputElement | HTMLSelectElement
  if (kind === 'boolean') {
    formValues.value[index] = (target as HTMLInputElement).checked
  } else if (kind === 'enum') {
    formValues.value[index] = target.value === '' ? null : target.value
  } else if (kind === 'date') {
    formValues.value[index] = dateInputToValue(target.value)
  } else if (kind === 'integer' || kind === 'decimal') {
    formValues.value[index] = coerceScalarInput(kind, target.value)
  } else {
    formValues.value[index] = target.value
  }
  onFormInput()
}

/** 基本数组元素类型（用于逗号分隔文本 ↔ 数组转换）。 */
function arrayElementKind(p: JavaParamInfo): ParamKind {
  const info = paramInfo(p)
  if (!info.element) return 'string'
  return paramTypeInfo(info.element.raw, parsedTypeText(info.element), props.schemas).kind
}

function arrayDraft(index: number, p: JavaParamInfo): string {
  if (index in arrayDrafts.value) return arrayDrafts.value[index]!
  return formatArrayText(formValues.value[index], arrayElementKind(p))
}

function onArrayInput(index: number, event: Event, p: JavaParamInfo): void {
  const raw = (event.target as HTMLInputElement).value
  arrayDrafts.value[index] = raw
  const parsed = parseArrayText(raw, arrayElementKind(p))
  if (parsed == null) {
    arrayErrors.value[index] = t('java4.arrayParseError')
    return
  }
  delete arrayErrors.value[index]
  formValues.value[index] = parsed
  onFormInput()
}

function toggleCollapse(index: number): void {
  collapsedParams.value = {
    ...collapsedParams.value,
    [index]: !collapsedParams.value[index],
  }
}

/** 对象构造模式：递归编辑器更新单参数值。 */
function onObjectValue(index: number, value: unknown): void {
  formValues.value[index] = value
  onFormInput()
}

/** 用一组参数值覆盖当前编辑内容（模板 / 历史 / 兼容方法共用）。 */
function applyArgs(args: unknown[]): void {
  formValues.value = Array.isArray(args) ? args : []
  complexDrafts.value = {}
  complexErrors.value = {}
  arrayDrafts.value = {}
  arrayErrors.value = {}
  jsonNotice.value = ''
  emit('update:argsJson', JSON.stringify(formValues.value, null, 2))
}

function fillTemplateArgs(): void {
  applyArgs(buildParamTemplate(activeMethod.value, props.schemas))
}

function resetArgsToTemplate(): void {
  fillTemplateArgs()
}

// ---------- 全屏编辑 ----------
const fullscreen = ref(false)

function toggleFullscreen(): void {
  fullscreen.value = !fullscreen.value
}

function onWindowKeydown(event: KeyboardEvent): void {
  if (event.key === 'Escape' && fullscreen.value) fullscreen.value = false
}

onMounted(() => window.addEventListener('keydown', onWindowKeydown))
onUnmounted(() => window.removeEventListener('keydown', onWindowKeydown))

// ---------- JSON 模式工具栏（格式化 / 校验 / 复制 / 粘贴 / 模板） ----------
const jsonNotice = ref('')

function formatArgsJson(): void {
  const result = formatJsonText(props.argsJson || '[]')
  if (result.ok) {
    jsonNotice.value = ''
    emit('update:argsJson', result.text)
  } else {
    jsonNotice.value = ''
  }
}

async function copyArgsJson(): Promise<void> {
  try {
    await navigator.clipboard.writeText(props.argsJson)
    jsonNotice.value = t('java4.copied')
  } catch {
    jsonNotice.value = t('java4.copyFailed')
  }
}

async function pasteArgsJson(): Promise<void> {
  try {
    const text = await navigator.clipboard.readText()
    const result = parseJsonWithLocation(text)
    if (!result.ok) {
      jsonNotice.value = t('java4.jsonErrorAt', {
        message: result.issue.message,
        line: result.issue.line ?? 1,
        column: result.issue.column ?? 1,
      })
      return
    }
    jsonNotice.value = ''
    emit('update:argsJson', JSON.stringify(result.value, null, 2))
  } catch {
    jsonNotice.value = t('java4.pasteFailed')
  }
}

// ---------- 参数模板弹窗（保存 / 应用 / 删除 / 历史恢复 / 兼容复制 / 导入导出） ----------
const templateModalOpen = ref(false)
const templateName = ref('')
const templateNameError = ref('')

function openTemplateModal(): void {
  templateName.value = ''
  templateNameError.value = ''
  templateModalOpen.value = true
}

function submitSaveTemplate(): void {
  if (!props.attachMode) {
    emit('saveTemplate')
    return
  }
  const name = templateName.value.trim()
  if (!name) {
    templateNameError.value = t('java4.templateNameRequired')
    return
  }
  emit('saveParamTemplate', name)
  templateName.value = ''
  templateNameError.value = ''
}

function applyTemplate(template: { args: unknown[] }): void {
  applyArgs(template.args)
  templateModalOpen.value = false
}

function removeTemplate(id: string): void {
  emit('deleteParamTemplate', id)
}

function applyCompatibleMethod(entry: CompatibleMethodView): void {
  applyArgs(entry.args)
  templateModalOpen.value = false
}

/** 当前方法的历史调用记录（从历史恢复参数）。 */
const methodHistory = computed<JavaInvocationRecord[]>(() => {
  const id = props.activeMethodId
  if (!id) return []
  return (props.historyRecords ?? []).filter((r) => r.method_id === id).slice(0, 10)
})

function restoreHistory(record: JavaInvocationRecord): void {
  const args = Array.isArray(record.arguments) ? (record.arguments as unknown[]) : []
  applyArgs(args)
  templateModalOpen.value = false
}

function historyTime(record: JavaInvocationRecord): string {
  return record.started_at || record.created_at || ''
}

// ---------- 复杂类型参数：参数级 JSON 编辑弹层 ----------
/** 复杂参数（与 paramEditor 共用判定：基本类型数组走逗号分隔控件）。 */
function isComplexParam(p: JavaParamInfo): boolean {
  return paramEditorIsComplexParam(p, props.schemas)
}

/** 弹层状态：目标参数下标 + 草稿文本。 */
const jsonEdit = reactive<{ open: boolean; index: number; draft: string; error: string }>({
  open: false,
  index: -1,
  draft: '',
  error: '',
})

function openJsonEditor(index: number): void {
  const current = formValues.value[index]
  jsonEdit.index = index
  jsonEdit.draft = JSON.stringify(current ?? null, null, 2)
  jsonEdit.error = ''
  jsonEdit.open = true
}

const jsonEditParamTitle = computed(() => {
  const p = activeMethod.value?.params[jsonEdit.index]
  if (!p) return t('java.paramEditJson')
  return t('java.paramJsonTitle', { name: p.name, type: p.generic_type || p.type_name })
})

function applyJsonEdit(): void {
  try {
    const parsed = JSON.parse(jsonEdit.draft) as unknown
    formValues.value[jsonEdit.index] = parsed
    onFormInput()
    jsonEdit.open = false
  } catch (e) {
    jsonEdit.error = t('java.paramJsonInvalid', {
      message: String(e instanceof Error ? e.message : e),
    })
  }
}

// ---------- 复杂参数：内联直接编辑 ----------
function complexDraft(index: number): string {
  if (index in complexDrafts.value) return complexDrafts.value[index]
  const value = formValues.value[index]
  if (typeof value === 'string') return value
  try {
    return JSON.stringify(value ?? null)
  } catch {
    return ''
  }
}

function onComplexInput(index: number, event: Event): void {
  const raw = (event.target as HTMLInputElement).value
  complexDrafts.value[index] = raw
  if (raw.trim() === '') {
    // 空 = 显式 null（与后端「可选参数」语义一致）
    formValues.value[index] = null
    delete complexErrors.value[index]
    onFormInput()
    return
  }
  try {
    formValues.value[index] = JSON.parse(raw)
    delete complexErrors.value[index]
    onFormInput()
  } catch {
    complexErrors.value[index] = t('java.paramJsonInvalidShort')
  }
}

/** 复杂参数占位提示：直接给出可粘贴的骨架。 */
function complexPlaceholder(p: JavaParamInfo): string {
  const type = (p.generic_type || p.type_name || '').toLowerCase()
  if (type.includes('map')) return '{"key": "value"}'
  if (type.includes('list') || type.includes('set') || type.includes('[]')) return '["a", "b"]'
  return '{"field": "value"}'
}

// ---------- 危险方法名二次确认 ----------
const DANGEROUS_NAME = /\b(delete|remove|clear|drop|truncate|shutdown|stop|kill|reset|purge|expire|evict|cancel)\w*/i

function dangerousKeyword(method: JavaMethodInfo): string | null {
  const m = DANGEROUS_NAME.exec(method.method_name)
  return m ? m[0] : null
}

const dangerousConfirm = ref(false)
const dangerKeyword = computed(() =>
  activeMethod.value ? dangerousKeyword(activeMethod.value) : null,
)
const needsDangerConfirm = computed(
  () => !!dangerKeyword.value || confirmCategories.value.length > 0,
)
const dangerSummary = computed(() => {
  if (dangerKeyword.value) {
    return t('java.dangerConfirmBody', {
      keyword: dangerKeyword.value,
      method: activeMethod.value?.method_id ?? '',
    })
  }
  return t('java5.dangerConfirmCategories', {
    categories: confirmCategories.value.map(riskCategoryLabel).join(', '),
  })
})

function onRunClick(): void {
  if (needsDangerConfirm.value && !dangerousConfirm.value) {
    dangerousConfirm.value = true
    return
  }
  dangerousConfirm.value = false
  emit('run')
}
</script>

<template>
  <section class="jmp">
    <EmptyState
      v-if="!hasConnection"
      icon="plug"
      :title="t('java.connectFirstTitle')"
      :description="t('java.connectFirstDesc')"
    >
      <button
        type="button"
        class="miyo-btn miyo-btn-sm miyo-btn-primary"
        data-testid="java-connect-first-btn"
        @click="emit('connect')"
      >
        {{ t('java.connect') }}
      </button>
    </EmptyState>
    <EmptyState
      v-else-if="!className"
      icon="package"
      :title="t('java.pickClassTitle')"
      :description="t('java.pickClassDesc')"
    />
    <div v-else-if="loading" class="jmp-loading" data-testid="java-methods-loading">
      <div class="jmp-loading-head">
        <Spinner :size="14" />
        <span>{{ t('java.loadingMethods') }}</span>
      </div>
      <Skeleton :lines="4" height="12px" />
      <Skeleton :lines="3" height="12px" width="88%" />
    </div>

    <div v-else class="jmp-layout">
      <!-- 方法列表 -->
      <section class="jmp-methods">
        <div class="jmp-list-head">
          <h3 class="jmp-section-title">{{ t('java.methodsTitle', { count: methods.length }) }}</h3>
          <SearchInput
            v-model="methodSearch"
            class="jmp-method-search"
            :placeholder="t('java.searchMethods')"
          />
        </div>
        <ul v-if="filteredMethods.length > 0" class="jmp-method-list">
          <li v-for="m in filteredMethods" :key="m.method_id">
            <button
              type="button"
              class="jmp-method"
              :class="{ active: m.method_id === activeMethodId }"
              :title="m.signature"
              :data-testid="`java-method-${m.method_name}`"
              @click="emit('selectMethod', m)"
            >
              <span class="jmp-method-head">
                <span class="jmp-method-name">{{ m.method_name }}</span>
                <span v-if="m.overloaded" class="jmp-badge">{{ t('java.overloadedBadge') }}</span>
                <span v-if="m.static_method" class="jmp-badge jmp-badge-static">{{
                  t('java.staticBadge')
                }}</span>
                <span
                  v-if="attachMode && m.visibility === 'private'"
                  class="jmp-badge"
                >private</span>
                <span class="jmp-method-ret">{{ m.return_generic || m.return_type }}</span>
              </span>
              <span class="jmp-method-params">
                <span v-for="p in m.params" :key="p.name" class="jmp-method-param">{{
                  p.generic_type || p.type_name
                }}</span>
                <span v-if="m.params.length === 0" class="jmp-method-param-empty">()</span>
              </span>
            </button>
          </li>
        </ul>
        <p v-else class="jmp-methods-empty">{{ t('java.methodsEmptySearch') }}</p>
      </section>

      <!-- 方法调用编辑器 -->
      <section
        v-if="activeMethod"
        ref="editorRef"
        class="jmp-editor"
        :class="{ 'jmp-fullscreen': fullscreen }"
      >
        <!-- 只读方法信息卡片：名称 / 完整签名 / 返回类型 / 访问修饰符 -->
        <JavaMethodInfoCard
          :method-name="activeMethod.method_name"
          :signature="activeMethod.signature"
          :return-type="activeMethod.return_type"
          :return-generic="activeMethod.return_generic"
          :static-method="activeMethod.static_method"
          :overloaded="activeMethod.overloaded"
          :visibility="activeMethod.visibility"
          :class-name="activeMethod.class_name"
          :params="activeMethod.params"
        />

        <div class="jmp-editor-actions">
          <span class="jmp-mode-chip" data-testid="java-edit-mode-chip">{{ editModeLabel }}</span>
          <button
            v-if="canSaveToProject"
            type="button"
            class="miyo-btn miyo-btn-primary jmp-mini-btn"
            data-testid="java-save-to-project-btn"
            @click="emit('saveToProject')"
          >
            {{ t('java3.saveToProjectBtn') }}
          </button>
          <button
            v-if="!attachMode"
            type="button"
            class="miyo-btn jmp-mini-btn"
            :title="t('java.argsTemplateSave')"
            data-testid="java-template-save"
            @click="emit('saveTemplate')"
          >
            {{ t('java.argsTemplateSave') }}
          </button>
          <button
            v-if="!attachMode"
            type="button"
            class="miyo-btn jmp-mini-btn"
            :title="t('java.argsTemplateUse')"
            :disabled="!hasTemplate"
            data-testid="java-template-use"
            @click="emit('useTemplate')"
          >
            {{ t('java.argsTemplateUse') }}
          </button>
          <button
            type="button"
            class="miyo-btn jmp-mini-btn"
            :title="t('java4.toolsHint')"
            data-testid="java-param-tools"
            @click="openTemplateModal"
          >
            {{ t('java4.tools') }}
          </button>
          <button
            type="button"
            class="miyo-btn jmp-mini-btn"
            :title="fullscreen ? t('java4.exitFullscreen') : t('java4.fullscreen')"
            :aria-pressed="fullscreen"
            data-testid="java-editor-fullscreen"
            @click="toggleFullscreen"
          >
            {{ fullscreen ? t('java4.exitFullscreen') : t('java4.fullscreen') }}
          </button>
        </div>

        <div class="jmp-editor-body">
          <!-- 实例来源与参数配置：同一个逻辑区域，静态 / Bean / 自动 / 新建共用一处 -->
          <section class="jmp-config" data-testid="java-config-section">
          <div class="jmp-config-title">
            <span class="jmp-section-title">{{ t('java8.instanceParams') }}</span>
          </div>

          <!-- attach 模式：静态方法固定直调，实例方法可选 auto / bean / new -->
          <div
            v-if="attachMode && activeMethod && !activeMethod.static_method"
            class="jmp-section jmp-instance"
          >
            <div class="jmp-section-head">
              <span class="jmp-section-title">{{ t('java2.instanceKindLabel') }}</span>
            </div>
            <div class="jmp-instance-row">
              <SegmentedControl
                :model-value="instanceKindValue"
                :options="instanceOptions"
                size="sm"
                data-testid="java-instance-kind"
                @update:model-value="onInstanceKindChange"
              />
            </div>
            <p class="jmp-instance-desc">{{ instanceHint }}</p>
            <p v-if="instanceKindValue === 'new'" class="jmp-instance-warn">
              <Icon name="alert-triangle" :size="12" />
              <span>{{ t('java2.instanceNewWarn') }}</span>
            </p>
            <label v-if="instanceKindValue === 'new'" class="jmp-instance-consent">
              <input
                type="checkbox"
                :checked="newConsent"
                data-testid="java-new-consent"
                @change="emit('update:newConsent', ($event.target as HTMLInputElement).checked)"
              />
              <span>{{ t('java2.instanceNewConsent') }}</span>
            </label>

            <!-- 构造器选择 + 构造参数（普通实例方法通过构造函数创建实例） -->
            <template v-if="instanceKindValue === 'new'">
              <div v-if="(constructors?.length ?? 0) > 0" class="jmp-ctor-row">
                <span class="jmp-ctor-label">{{ t('java5.constructorLabel') }}</span>
                <CustomSelect
                  :model-value="selectedCtor ? (constructors ?? []).indexOf(selectedCtor) : null"
                  :options="constructorOptions"
                  size="sm"
                  data-testid="java-constructor-select"
                  @update:model-value="onConstructorChange"
                />
              </div>
              <p v-if="selectedCtor" class="jmp-ctor-params" data-testid="java-constructor-params">
                <span v-if="selectedCtor.params.length === 0" class="jmp-ctor-noarg">
                  {{ t('java5.noArgConstructor') }}
                </span>
                <span v-for="(cp, ci) in selectedCtor.params" :key="ci" class="jmp-ctor-param">
                  <span class="jmp-ctor-param-type">{{ simpleTypeName(cp.type) }}</span>
                  <span class="jmp-ctor-param-name">{{ cp.name }}</span>
                  <span
                    v-if="cp.inferred_name"
                    class="jmp-ctor-inferred"
                    :title="t('java5.inferredNameHint')"
                  >{{ t('java5.inferredNameTag') }}</span>
                </span>
              </p>
              <div class="jmp-ctor-args">
                <div class="jmp-ctor-args-head">
                  <span class="jmp-ctor-label">{{ t('java5.ctorArgsLabel') }}</span>
                  <button
                    type="button"
                    class="miyo-btn jmp-mini-btn"
                    data-testid="java-ctor-args-template"
                    @click="fillCtorTemplate"
                  >
                    {{ t('java5.fillCtorTemplate') }}
                  </button>
                </div>
                <textarea
                  class="miyo-input jmp-ctor-textarea"
                  :class="{ invalid: !!ctorError }"
                  rows="2"
                  spellcheck="false"
                  :value="constructorArgsJson"
                  :placeholder="ctorPlaceholder"
                  :aria-label="t('java5.ctorArgsLabel')"
                  data-testid="java-ctor-args"
                  @input="onConstructorArgsInput"
                />
                <p v-if="ctorError" class="jmp-error" data-testid="java-ctor-error">
                  <Icon name="alert-triangle" :size="12" />
                  <span>{{ ctorError }}</span>
                </p>
              </div>
            </template>
          </div>
          <p v-else-if="attachMode" class="jmp-static-hint" data-testid="java-static-instance-hint">
            {{ t('java8.staticNoInstance') }}
          </p>

          <!-- 参数配置 -->
          <div class="jmp-section">
            <div class="jmp-section-head">
              <span class="jmp-section-title">{{ t('java.argsTitle') }}</span>
              <span class="jmp-section-count">{{ activeMethod.params.length }}</span>
              <div class="jmp-args-actions">
                <button
                  type="button"
                  class="miyo-btn jmp-mini-btn"
                  data-testid="java-args-template-fill"
                  @click="fillTemplateArgs"
                >
                  {{ t('java4.fillTemplate') }}
                </button>
                <button
                  type="button"
                  class="miyo-btn jmp-mini-btn"
                  data-testid="java-args-reset"
                  @click="resetArgsToTemplate"
                >
                  {{ t('java4.reset') }}
                </button>
              </div>
            </div>

            <!-- 可视化参数表单（任务四：按类型生成控件 + 分组 + 折叠） -->
            <div v-if="editMode === 'form'" class="jmp-form" data-testid="java-form-editor">
              <div
                v-if="activeMethod.params.length === 0"
                class="jmp-noargs jmp-noargs-compact"
                data-testid="java-no-params-compact"
              >
                <span class="jmp-noargs-tag">{{ t('java8.noParamsCompact') }}</span>
                <span>{{ t('java.noParams') }}</span>
              </div>
              <template v-for="grp in paramGroups" :key="grp.group">
                <div class="jmp-param-group" :data-testid="`java-param-group-${grp.group}`">
                  {{ t(grp.labelKey) }}
                </div>
                <div
                  v-for="entry in grp.items"
                  :key="entry.param.name + entry.index"
                  class="jmp-param"
                  :data-testid="`java-param-${entry.index}`"
                >
                  <div class="jmp-param-label">
                    <span class="jmp-param-index">{{ entry.index + 1 }}</span>
                    <span class="jmp-param-name">{{ entry.param.name }}</span>
                    <span
                      v-if="isInferredName(entry.param)"
                      class="jmp-param-inferred"
                      :title="t('java4.inferredNameHint')"
                      :data-testid="`java-param-inferred-${entry.index}`"
                    >{{ t('java4.inferredNameTag') }}</span>
                    <span class="jmp-param-type">{{ entry.param.generic_type || entry.param.type_name }}</span>
                    <span v-if="isRequiredParam(entry.param)" class="jmp-param-req">
                      {{ t('java.requiredBadge') }}
                    </span>
                    <span
                      class="jmp-param-source"
                      :data-testid="`java-param-source-${entry.index}`"
                    >{{
                      isInferredName(entry.param)
                        ? t('java4.sourceInferred')
                        : t('java4.sourceReal')
                    }}</span>
                    <button
                      v-if="isComplexParam(entry.param)"
                      type="button"
                      class="miyo-btn jmp-mini-btn jmp-collapse-btn"
                      :data-testid="`java-param-collapse-${entry.index}`"
                      @click="toggleCollapse(entry.index)"
                    >
                      {{ collapsedParams[entry.index] ? t('java4.expand') : t('java4.collapse') }}
                    </button>
                  </div>
                  <div class="jmp-param-meta">
                    <span
                      class="jmp-param-desc"
                      :data-testid="`java-param-desc-${entry.index}`"
                    >{{ paramDescription(entry.param) }}</span>
                  </div>

                  <!-- 复杂类型：可折叠的内联 JSON + 多行展开 / 对象构造入口 -->
                  <div
                    v-if="isComplexParam(entry.param)"
                    class="jmp-param-complex"
                    :class="{ collapsed: collapsedParams[entry.index] }"
                  >
                    <input
                      v-show="!collapsedParams[entry.index]"
                      class="miyo-input jmp-complex-input"
                      :class="{ invalid: !!complexErrors[entry.index] }"
                      type="text"
                      :value="complexDraft(entry.index)"
                      :placeholder="complexPlaceholder(entry.param)"
                      :aria-label="entry.param.name"
                      :data-testid="`java-param-inline-${entry.index}`"
                      spellcheck="false"
                      @input="onComplexInput(entry.index, $event)"
                      @keydown.enter.prevent="onRunClick"
                    />
                    <button
                      type="button"
                      class="miyo-btn jmp-mini-btn"
                      :data-testid="`java-param-json-${entry.index}`"
                      :title="t('java.paramEditJsonHint')"
                      @click="openJsonEditor(entry.index)"
                    >
                      {{ t('java.paramExpand') }}
                    </button>
                    <button
                      type="button"
                      class="miyo-btn jmp-mini-btn"
                      :data-testid="`java-param-to-object-${entry.index}`"
                      @click="emit('update:editMode', 'object')"
                    >
                      {{ t('java4.modeObject') }}
                    </button>
                  </div>

                  <!-- 标量 / 枚举 / 日期 / 基本数组：按类型生成控件 -->
                  <template v-else>
                    <label v-if="paramControl(entry.param) === 'checkbox'" class="jmp-param-bool">
                      <input
                        type="checkbox"
                        :checked="formValues[entry.index] === true"
                        :aria-label="entry.param.name"
                        :data-testid="`java-param-bool-${entry.index}`"
                        @change="onScalarControl(entry.index, $event, entry.param)"
                      />
                      <span>{{
                        formValues[entry.index] === true ? t('java4.boolTrue') : t('java4.boolFalse')
                      }}</span>
                    </label>
                    <label
                      v-else-if="
                        paramControl(entry.param) === 'enum'
                          && enumConstantsFor(entry.param).length > 0
                      "
                      class="jmp-param-control"
                    >
                      <select
                        class="miyo-input jmp-select"
                        :value="typeof formValues[entry.index] === 'string' ? formValues[entry.index] : ''"
                        :aria-label="entry.param.name"
                        :data-testid="`java-param-enum-${entry.index}`"
                        @change="onScalarControl(entry.index, $event, entry.param)"
                      >
                        <option value="">{{ t('java4.selectEnum') }}</option>
                        <option v-for="c in enumConstantsFor(entry.param)" :key="c" :value="c">
                          {{ c }}
                        </option>
                      </select>
                    </label>
                    <label v-else-if="paramControl(entry.param) === 'date'" class="jmp-param-control">
                      <input
                        class="miyo-input"
                        type="datetime-local"
                        :value="dateInputValue(formValues[entry.index])"
                        :aria-label="entry.param.name"
                        :data-testid="`java-param-date-${entry.index}`"
                        @input="onScalarControl(entry.index, $event, entry.param)"
                      />
                    </label>
                    <label
                      v-else-if="paramControl(entry.param) === 'array'"
                      class="jmp-param-control"
                    >
                      <input
                        class="miyo-input jmp-mono-input"
                        :class="{ invalid: !!arrayErrors[entry.index] }"
                        type="text"
                        :value="arrayDraft(entry.index, entry.param)"
                        :placeholder="t('java4.arrayPlaceholder')"
                        :aria-label="entry.param.name"
                        :data-testid="`java-param-array-${entry.index}`"
                        spellcheck="false"
                        @input="onArrayInput(entry.index, $event, entry.param)"
                      />
                      <span
                        v-if="arrayErrors[entry.index]"
                        class="jmp-param-error"
                        :data-testid="`java-param-array-error-${entry.index}`"
                      >
                        {{ arrayErrors[entry.index] }}
                      </span>
                    </label>
                    <label v-else class="jmp-param-control">
                      <input
                        class="miyo-input"
                        :class="{ 'jmp-mono-input': paramControl(entry.param) === 'number' }"
                        :type="inputTypeFor(entry.info.kind)"
                        :step="
                          entry.info.kind === 'integer'
                            ? 1
                            : entry.info.kind === 'decimal'
                              ? 'any'
                              : undefined
                        "
                        :maxlength="entry.info.kind === 'char' ? 1 : undefined"
                        :value="formValueText(formValues[entry.index])"
                        :aria-label="entry.param.name"
                        :data-testid="`java-param-input-${entry.index}`"
                        @input="onScalarControl(entry.index, $event, entry.param)"
                      />
                    </label>
                  </template>

                  <p
                    v-if="paramIssueTexts[entry.index]"
                    class="jmp-param-error"
                    :data-testid="`java-param-error-${entry.index}`"
                  >
                    <Icon name="alert-triangle" :size="12" />
                    <span>{{ paramIssueTexts[entry.index] }}</span>
                  </p>

                  <!-- 参数适配器提示：框架类型（Kafka / Servlet / Spring 上下文）可一键填入示例配置 -->
                  <div
                    v-if="attachMode && paramAdapterHints[entry.index]"
                    class="jmp-adapter-hint"
                    :data-testid="`java-param-adapter-${entry.index}`"
                  >
                    <span class="jmp-adapter-title">{{ paramAdapterHints[entry.index]?.title }}</span>
                    <span class="jmp-adapter-config">{{ paramAdapterHints[entry.index]?.hint }}</span>
                    <button
                      type="button"
                      class="miyo-btn jmp-mini-btn"
                      :data-testid="`java-param-adapter-fill-${entry.index}`"
                      @click="fillAdapterExample(entry.index, paramAdapterHints[entry.index]!)"
                    >
                      {{ t('java5.fillAdapterExample') }}
                    </button>
                  </div>
                </div>
              </template>
            </div>

            <!-- 对象构造模式（任务四：可视化构造 POJO / 嵌套对象 / List / Map / 枚举 / 数组） -->
            <div
              v-else-if="editMode === 'object'"
              class="jmp-object-form"
              data-testid="java-object-editor"
            >
              <div
                v-if="activeMethod.params.length === 0"
                class="jmp-noargs jmp-noargs-compact"
                data-testid="java-no-params-compact"
              >
                <span class="jmp-noargs-tag">{{ t('java8.noParamsCompact') }}</span>
                <span>{{ t('java.noParams') }}</span>
              </div>
              <template v-for="grp in paramGroups" :key="grp.group">
                <div class="jmp-param-group" :data-testid="`java-object-group-${grp.group}`">
                  {{ t(grp.labelKey) }}
                </div>
                <div
                  v-for="entry in grp.items"
                  :key="entry.param.name + entry.index"
                  class="jmp-param jmp-param-object"
                  :data-testid="`java-param-object-wrap-${entry.index}`"
                >
                  <div class="jmp-param-label">
                    <span class="jmp-param-index">{{ entry.index + 1 }}</span>
                    <span class="jmp-param-name">{{ entry.param.name }}</span>
                    <span
                      v-if="isInferredName(entry.param)"
                      class="jmp-param-inferred"
                      :title="t('java4.inferredNameHint')"
                    >{{ t('java4.inferredNameTag') }}</span>
                    <span class="jmp-param-type">
                      {{ entry.param.generic_type || entry.param.type_name }}
                    </span>
                    <span v-if="isRequiredParam(entry.param)" class="jmp-param-req">
                      {{ t('java.requiredBadge') }}
                    </span>
                  </div>
                  <JavaObjectEditor
                    :value="formValues[entry.index]"
                    :type-name="entry.param.type_name"
                    :generic-type="entry.param.generic_type || entry.param.type_name"
                    :schemas="schemas"
                    :disabled="invoking"
                    :data-testid="`java-param-object-editor-${entry.index}`"
                    @update:value="onObjectValue(entry.index, $event)"
                    @request-schema="emit('requestSchema', $event)"
                  />
                  <p
                    v-if="paramIssueTexts[entry.index]"
                    class="jmp-param-error"
                    :data-testid="`java-param-error-${entry.index}`"
                  >
                    <Icon name="alert-triangle" :size="12" />
                    <span>{{ paramIssueTexts[entry.index] }}</span>
                  </p>
                  <div
                    v-if="attachMode && paramAdapterHints[entry.index]"
                    class="jmp-adapter-hint"
                    :data-testid="`java-param-adapter-${entry.index}`"
                  >
                    <span class="jmp-adapter-title">{{ paramAdapterHints[entry.index]?.title }}</span>
                    <span class="jmp-adapter-config">{{ paramAdapterHints[entry.index]?.hint }}</span>
                    <button
                      type="button"
                      class="miyo-btn jmp-mini-btn"
                      :data-testid="`java-param-adapter-fill-${entry.index}`"
                      @click="fillAdapterExample(entry.index, paramAdapterHints[entry.index]!)"
                    >
                      {{ t('java5.fillAdapterExample') }}
                    </button>
                  </div>
                </div>
              </template>
            </div>

            <!-- JSON 原始编辑器（语法高亮 / 格式化 / 校验定位 / 模板 / 复制粘贴） -->
            <div v-else class="jmp-json" data-testid="java-json-editor">
              <div class="jmp-json-toolbar">
                <button
                  type="button"
                  class="miyo-btn jmp-mini-btn"
                  data-testid="java-json-format"
                  @click="formatArgsJson"
                >
                  {{ t('java4.format') }}
                </button>
                <button
                  type="button"
                  class="miyo-btn jmp-mini-btn"
                  data-testid="java-json-template"
                  @click="fillTemplateArgs"
                >
                  {{ t('java4.fillTemplate') }}
                </button>
                <button
                  type="button"
                  class="miyo-btn jmp-mini-btn"
                  data-testid="java-json-copy"
                  @click="copyArgsJson"
                >
                  {{ t('java4.copy') }}
                </button>
                <button
                  type="button"
                  class="miyo-btn jmp-mini-btn"
                  data-testid="java-json-paste"
                  @click="pasteArgsJson"
                >
                  {{ t('java4.paste') }}
                </button>
              </div>
              <JsonCodeMirror
                :model-value="argsJson"
                language="json"
                :placeholder-text="t('java.argsJsonPlaceholder')"
                @update:model-value="emit('update:argsJson', $event)"
              />
              <p v-if="jsonNotice" class="jmp-json-notice" data-testid="java-json-notice">
                {{ jsonNotice }}
              </p>
            </div>

            <p v-if="validationError" class="jmp-error" data-testid="java-args-error">
              <Icon name="alert-triangle" :size="12" />
              <span>{{ validationError }}</span>
            </p>

            <!-- 参数适配器目录（框架类型 / 接口 Mock 的可用配置方式） -->
            <details
              v-if="attachMode && (paramAdapters?.length ?? 0) > 0"
              class="jmp-adapter-catalog"
              data-testid="java-adapter-catalog"
            >
              <summary>{{ t('java5.adapterCatalogTitle', { count: paramAdapters?.length ?? 0 }) }}</summary>
              <ul class="jmp-adapter-catalog-list">
                <li v-for="a in paramAdapters" :key="a.id" class="jmp-adapter-catalog-item">
                  <span class="jmp-adapter-catalog-title">{{ a.title }}</span>
                  <code class="jmp-adapter-catalog-id">{{ a.id }}</code>
                  <span class="jmp-adapter-catalog-hint">{{ a.config_hint }}</span>
                </li>
              </ul>
            </details>
          </div>

          <!-- 危险操作提醒（按方法名 / 注解 / 类名分类；提醒不拦截，高危分类需二次确认） -->
          <div
            v-if="attachMode && riskCategories.length > 0"
            class="jmp-risk"
            data-testid="java-risk-categories"
          >
            <div class="jmp-risk-head">
              <Icon name="alert-triangle" :size="12" />
              <span>{{ t('java5.riskTitle') }}</span>
            </div>
            <ul class="jmp-risk-list">
              <li v-for="c in riskCategories" :key="c" :data-testid="`java-risk-${c}`">
                {{ riskCategoryLabel(c) }}
              </li>
            </ul>
            <p class="jmp-risk-note">{{ t('java5.riskNote') }}</p>
          </div>

          <!-- 调用失败原因（实例创建失败 / 构造参数转换失败 / 参数适配失败） -->
          <div
            v-if="attachMode && invokeError"
            class="jmp-invoke-error"
            data-testid="java-invoke-error"
          >
            <Icon name="alert-triangle" :size="12" />
            <span>{{ t('java5.invokeErrorLabel', { message: invokeError }) }}</span>
          </div>

          <!-- 危险方法二次确认 -->
          <div v-if="dangerousConfirm && needsDangerConfirm" class="jmp-danger" data-testid="java-danger-confirm">
            <p class="jmp-danger-text">{{ dangerSummary }}</p>
            <div class="jmp-danger-actions">
              <button type="button" class="miyo-btn" @click="dangerousConfirm = false">
                {{ t('common.cancel') }}
              </button>
              <button
                type="button"
                class="miyo-btn miyo-btn-danger"
                data-testid="java-danger-run"
                @click="onRunClick"
              >
                {{ t('java.dangerConfirmRun') }}
              </button>
            </div>
          </div>
          </section>

          <!-- 低频配置折叠区：超时 + 参数编辑模式 -->
          <details class="jmp-advanced" data-testid="java-advanced-settings">
            <summary>
              <span>{{ t('java8.advancedSettings') }}</span>
              <small>{{ t('java8.advancedHint') }}</small>
            </summary>
            <div class="jmp-advanced-body">
              <label class="jmp-timeout">
                <span>{{ t('java.timeoutOverride') }}</span>
                <input
                  class="miyo-input jmp-timeout-input"
                  type="number"
                  min="1000"
                  step="1000"
                  :placeholder="t('java.timeoutDefault')"
                  :value="timeoutValue ?? ''"
                  data-testid="java-advanced-timeout"
                  @change="onTimeoutChange($event)"
                />
              </label>
              <div class="jmp-advanced-mode">
                <span class="jmp-ctor-label">{{ t('java8.advancedHint') }}</span>
                <SegmentedControl
                  :model-value="editMode"
                  :options="modeOptions"
                  size="sm"
                  data-testid="java-edit-mode"
                  @update:model-value="setMode"
                />
              </div>
            </div>
          </details>
        </div>

        <!-- 执行操作固定在配置区底部；滚动只发生在上方配置区 -->
        <footer class="jmp-run-row" data-testid="java-run-dock">
          <button
            v-if="invoking"
            type="button"
            class="miyo-btn jmp-cancel-btn"
            data-testid="java-cancel-btn"
            @click="emit('cancel')"
          >
            {{ t('java.cancelRun') }}
          </button>
          <button
            type="button"
            class="miyo-btn miyo-btn-primary jmp-run-btn"
            :disabled="!runnable || dangerousConfirm"
            data-testid="java-invoke-btn"
            @click="onRunClick"
          >
            <Spinner v-if="invoking" :size="13" />
            <Icon v-else name="play" :size="13" />
            {{ invoking ? t('java.running') : t('java.run') }}
          </button>
        </footer>
      </section>

      <div v-else class="jmp-editor-empty">
        <EmptyState
          icon="code"
          :title="t('java.pickMethodTitle')"
          :description="t('java.pickMethodDesc')"
        />
      </div>
    </div>

    <!-- 参数级 JSON 编辑弹层 -->
    <Modal
      :open="jsonEdit.open"
      :title="jsonEditParamTitle"
      width="560px"
      @close="jsonEdit.open = false"
    >
      <div class="jmp-json-modal">
        <JsonCodeMirror
          :model-value="jsonEdit.draft"
          language="json"
          @update:model-value="jsonEdit.draft = $event"
        />
        <p v-if="jsonEdit.error" class="jmp-error">{{ jsonEdit.error }}</p>
        <div class="jmp-json-actions">
          <button type="button" class="miyo-btn" @click="jsonEdit.open = false">
            {{ t('common.cancel') }}
          </button>
          <button
            type="button"
            class="miyo-btn miyo-btn-primary"
            data-testid="java-param-json-apply"
            @click="applyJsonEdit"
          >
            {{ t('java.paramApply') }}
          </button>
        </div>
      </div>
    </Modal>

    <!-- 参数模板 / 历史恢复 / 兼容复制 / 导入导出 -->
    <Modal
      :open="templateModalOpen"
      :title="t('java4.templateModalTitle')"
      width="640px"
      @close="templateModalOpen = false"
    >
      <div class="jmp-template-modal" data-testid="java-template-modal">
        <div class="jmp-template-actions">
          <button
            type="button"
            class="miyo-btn jmp-mini-btn"
            data-testid="java-json-import"
            @click="emit('importArgs')"
          >
            {{ t('java4.importFile') }}
          </button>
          <button
            type="button"
            class="miyo-btn jmp-mini-btn"
            data-testid="java-json-export"
            @click="emit('exportArgs')"
          >
            {{ t('java4.exportFile') }}
          </button>
          <button
            type="button"
            class="miyo-btn jmp-mini-btn"
            data-testid="java-args-template-fill-modal"
            @click="fillTemplateArgs"
          >
            {{ t('java4.fillTemplate') }}
          </button>
          <button
            type="button"
            class="miyo-btn jmp-mini-btn"
            data-testid="java-args-reset-modal"
            @click="resetArgsToTemplate"
          >
            {{ t('java4.reset') }}
          </button>
        </div>

        <section class="jmp-template-section">
          <h4 class="jmp-template-head">{{ t('java4.saveTemplateTitle') }}</h4>
          <div class="jmp-template-save-row">
            <input
              v-model="templateName"
              class="miyo-input jmp-template-name"
              :placeholder="t('java4.templateNamePlaceholder')"
              :aria-label="t('java4.templateNamePlaceholder')"
              data-testid="java-template-name"
              @keydown.enter.prevent="submitSaveTemplate"
            />
            <button
              type="button"
              class="miyo-btn miyo-btn-primary jmp-mini-btn"
              data-testid="java-template-save-btn"
              @click="submitSaveTemplate"
            >
              {{ t('java4.saveTemplate') }}
            </button>
          </div>
          <p v-if="templateNameError" class="jmp-error">{{ templateNameError }}</p>
        </section>

        <section class="jmp-template-section">
          <h4 class="jmp-template-head">{{ t('java4.savedTemplatesTitle') }}</h4>
          <p v-if="(paramTemplates?.length ?? 0) === 0" class="jmp-template-empty">
            {{ t('java4.noTemplates') }}
          </p>
          <ul v-else class="jmp-template-list" data-testid="java-template-list">
            <li
              v-for="tpl in paramTemplates"
              :key="tpl.id"
              class="jmp-template-item"
              :data-testid="`java-template-item-${tpl.id}`"
            >
              <div class="jmp-template-item-main">
                <span class="jmp-template-item-name">{{ tpl.name }}</span>
                <span class="jmp-template-item-meta">{{ tpl.created_at }}</span>
              </div>
              <div class="jmp-template-item-actions">
                <button
                  type="button"
                  class="miyo-btn jmp-mini-btn"
                  :data-testid="`java-template-apply-${tpl.id}`"
                  @click="applyTemplate(tpl)"
                >
                  {{ t('java4.apply') }}
                </button>
                <button
                  type="button"
                  class="miyo-btn miyo-btn-danger jmp-mini-btn"
                  :data-testid="`java-template-delete-${tpl.id}`"
                  @click="removeTemplate(tpl.id)"
                >
                  {{ t('java4.delete') }}
                </button>
              </div>
            </li>
          </ul>
        </section>

        <section v-if="(compatibleTemplates?.length ?? 0) > 0" class="jmp-template-section">
          <h4 class="jmp-template-head">{{ t('java4.compatibleTemplatesTitle') }}</h4>
          <ul class="jmp-template-list" data-testid="java-compatible-templates">
            <li
              v-for="tpl in compatibleTemplates"
              :key="`compat-${tpl.id}`"
              class="jmp-template-item"
            >
              <div class="jmp-template-item-main">
                <span class="jmp-template-item-name">{{ tpl.name }}</span>
                <span class="jmp-template-item-meta">{{ tpl.method_name }} · {{ tpl.signature }}</span>
              </div>
              <button
                type="button"
                class="miyo-btn jmp-mini-btn"
                :data-testid="`java-compatible-template-apply-${tpl.id}`"
                @click="applyTemplate(tpl)"
              >
                {{ t('java4.apply') }}
              </button>
            </li>
          </ul>
        </section>

        <section v-if="(compatibleMethods?.length ?? 0) > 0" class="jmp-template-section">
          <h4 class="jmp-template-head">{{ t('java4.compatibleMethodsTitle') }}</h4>
          <ul class="jmp-template-list" data-testid="java-compatible-list">
            <li v-for="m in compatibleMethods" :key="m.method_id" class="jmp-template-item">
              <div class="jmp-template-item-main">
                <span class="jmp-template-item-name">{{ m.method_name }}</span>
                <span class="jmp-template-item-meta">{{ m.signature }}</span>
              </div>
              <button
                type="button"
                class="miyo-btn jmp-mini-btn"
                :data-testid="`java-compatible-method-apply-${m.method_id}`"
                @click="applyCompatibleMethod(m)"
              >
                {{ t('java4.copyArgs') }}
              </button>
            </li>
          </ul>
        </section>

        <section v-if="methodHistory.length > 0" class="jmp-template-section">
          <h4 class="jmp-template-head">{{ t('java4.historyTitle') }}</h4>
          <ul class="jmp-template-list" data-testid="java-history-restore-list">
            <li v-for="(rec, hi) in methodHistory" :key="rec.id" class="jmp-template-item">
              <div class="jmp-template-item-main">
                <span class="jmp-template-item-name">{{ historyTime(rec) }}</span>
                <span class="jmp-template-item-meta">{{ rec.status }}</span>
              </div>
              <button
                type="button"
                class="miyo-btn jmp-mini-btn"
                :data-testid="`java-history-restore-${hi}`"
                @click="restoreHistory(rec)"
              >
                {{ t('java4.restore') }}
              </button>
            </li>
          </ul>
        </section>
      </div>
    </Modal>
  </section>
</template>

<style scoped>
.jmp {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  overflow: hidden;
  background: var(--bg-app);
}
.jmp-loading {
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding: 18px 16px;
}
.jmp-loading-head {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: var(--fs-xs);
  color: var(--text-2);
}
.jmp-layout {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
}
.jmp-section-title {
  margin: 0;
  font-size: var(--fs-xxs);
  font-weight: 600;
  color: var(--text-3);
  text-transform: uppercase;
  letter-spacing: 0.04em;
}
.jmp-section-count {
  font-size: var(--fs-2xxs);
  color: var(--text-3);
  padding: 0 6px;
  border-radius: var(--radius-pill);
  background: var(--bg-hover);
}

/* ---------- 方法列表 ---------- */
.jmp-methods {
  flex: 0 0 auto;
  max-height: 36%;
  min-height: 0;
  display: flex;
  flex-direction: column;
  border-bottom: 1px solid var(--border);
  background: var(--bg-panel);
}
.jmp-list-head {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 8px 12px 6px;
  flex-shrink: 0;
}
.jmp-list-head .jmp-section-title {
  white-space: nowrap;
}
.jmp-method-search {
  flex: 1;
  min-width: 0;
  max-width: 320px;
  margin-left: auto;
}
.jmp-method-list {
  list-style: none;
  margin: 0;
  padding: 0 8px 8px;
  display: flex;
  flex-direction: column;
  gap: 2px;
  flex: 1;
  min-height: 0;
  overflow-y: auto;
}
.jmp-method {
  display: flex;
  flex-direction: column;
  gap: 3px;
  width: 100%;
  padding: 6px 8px;
  border: 1px solid transparent;
  border-radius: var(--radius-md);
  background: transparent;
  color: var(--text-1);
  text-align: left;
  cursor: pointer;
}
.jmp-method:hover {
  background: var(--bg-hover);
}
.jmp-method.active {
  border-color: color-mix(in srgb, var(--accent) 55%, var(--border));
  background: var(--accent-tint);
}
.jmp-method-head {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}
.jmp-method-name {
  font-size: var(--fs-xs);
  font-weight: 600;
  font-family: var(--font-mono, monospace);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.jmp-method-ret {
  margin-left: auto;
  font-size: var(--fs-xxs);
  color: var(--text-3);
  font-family: var(--font-mono, monospace);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  max-width: 42%;
}
.jmp-method-params {
  display: flex;
  flex-wrap: wrap;
  gap: 3px;
  min-width: 0;
}
.jmp-method-param {
  font-size: var(--fs-2xxs);
  font-family: var(--font-mono, monospace);
  color: var(--text-2);
  padding: 0 5px;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.jmp-method-param-empty {
  font-size: var(--fs-2xxs);
  color: var(--text-3);
  font-family: var(--font-mono, monospace);
}
.jmp-methods-empty {
  margin: 0;
  padding: 18px 12px;
  text-align: center;
  font-size: var(--fs-xs);
  color: var(--text-3);
}
.jmp-badge {
  padding: 1px 6px;
  border-radius: var(--radius-pill);
  font-size: var(--fs-2xxs);
  background: var(--bg-hover);
  color: var(--text-2);
  flex-shrink: 0;
}
.jmp-badge-static {
  font-family: var(--font-mono, monospace);
}

/* ---------- 编辑器 ---------- */
.jmp-editor {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  background: var(--bg-app);
}
.jmp-editor-empty {
  flex: 1;
  display: flex;
  align-items: center;
  justify-content: center;
  min-height: 0;
}
.jmp-editor-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 10px;
  flex-wrap: wrap;
  padding: 10px 14px;
  border-bottom: 1px solid var(--border);
  background: var(--bg-panel);
  flex-shrink: 0;
}
.jmp-editor-title {
  display: flex;
  flex-direction: column;
  gap: 5px;
  min-width: 0;
  flex: 1 1 240px;
}
.jmp-head-actions {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
  flex-shrink: 0;
}
.jmp-mini-btn {
  font-size: var(--fs-xxs);
  padding: 3px 8px;
}
.jmp-editor-body {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 12px 14px;
  display: flex;
  flex-direction: column;
  gap: 14px;
}
.jmp-section {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.jmp-section-head {
  display: flex;
  align-items: center;
  gap: 6px;
}
.jmp-form {
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.jmp-noargs {
  font-size: var(--fs-xs);
  color: var(--text-3);
  padding: 10px;
  border: 1px dashed var(--border);
  border-radius: var(--radius-md);
  text-align: center;
}
.jmp-param {
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.jmp-param-label {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}
.jmp-param-index {
  display: inline-grid;
  place-items: center;
  width: 16px;
  height: 16px;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  color: var(--text-3);
  font-size: var(--fs-2xxs);
  flex-shrink: 0;
}
.jmp-param-name {
  font-size: var(--fs-xs);
  font-weight: 600;
  color: var(--text-1);
  font-family: var(--font-mono, monospace);
  white-space: nowrap;
}
.jmp-param-type {
  color: var(--text-3);
  font-size: var(--fs-xxs);
  font-family: var(--font-mono, monospace);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.jmp-param-req {
  font-size: var(--fs-2xxs);
  color: var(--accent);
  padding: 0 5px;
  border-radius: var(--radius-pill);
  background: var(--accent-tint);
  flex-shrink: 0;
}
.jmp-param-control {
  display: flex;
  flex-direction: column;
}
.jmp-param-control .miyo-input {
  width: 100%;
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-xs);
}
.jmp-param-bool {
  display: flex;
  align-items: center;
  padding: 4px 0;
}
.jmp-param-complex {
  display: flex;
  align-items: center;
  gap: 6px;
}
.jmp-complex-input {
  flex: 1;
  min-width: 0;
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-xxs);
}
.jmp-complex-input.invalid {
  border-color: var(--danger);
}
.jmp-json {
  min-height: 180px;
}
.jmp-error {
  margin: 0;
  display: flex;
  align-items: flex-start;
  gap: 5px;
  font-size: var(--fs-xs);
  color: var(--danger);
  line-height: 1.5;
}
.jmp-instance-desc {
  margin: 0;
  font-size: var(--fs-xxs);
  color: var(--text-3);
  line-height: 1.5;
}
.jmp-instance-row {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}
.jmp-instance-warn {
  margin: 0;
  display: flex;
  align-items: flex-start;
  gap: 5px;
  font-size: var(--fs-xxs);
  color: var(--warning);
  line-height: 1.55;
  padding: 6px 8px;
  border-radius: var(--radius-md);
  background: var(--warning-tint);
}
.jmp-instance-consent {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: var(--fs-xs);
  color: var(--text-2);
  cursor: pointer;
}
.jmp-danger {
  border: 1px solid var(--danger-border, var(--danger));
  border-radius: var(--radius-md);
  padding: 8px 10px;
  background: var(--danger-tint);
}
.jmp-danger-text {
  margin: 0 0 8px;
  font-size: var(--fs-xs);
  color: var(--danger);
  line-height: 1.55;
  word-break: break-all;
}
.jmp-danger-actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}
.jmp-run-row {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
  padding: 10px 14px;
  border-top: 1px solid var(--border);
  background: var(--bg-panel);
  flex-shrink: 0;
}
.jmp-run-label {
  font-size: var(--fs-xxs);
  font-weight: 600;
  color: var(--text-3);
  text-transform: uppercase;
  letter-spacing: 0.04em;
}
.jmp-timeout {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: var(--fs-xs);
  color: var(--text-2);
}
.jmp-timeout-input {
  width: 104px;
  font-family: var(--font-mono, monospace);
}
.jmp-run-btn {
  margin-left: auto;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  min-width: 88px;
  justify-content: center;
}
.jmp-cancel-btn {
  font-size: var(--fs-xs);
}
.jmp-json-modal {
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.jmp-json-actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}

/* ---------- 构造器 / 构造参数（任务五） ---------- */
.jmp-ctor-row {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}
.jmp-ctor-label {
  font-size: var(--fs-xxs);
  color: var(--text-3);
  white-space: nowrap;
}
.jmp-ctor-params {
  margin: 0;
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
}
.jmp-ctor-param {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 1px 6px;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-2xxs);
  color: var(--text-2);
}
.jmp-ctor-param-type {
  color: var(--accent);
}
.jmp-ctor-inferred {
  padding: 0 4px;
  border-radius: var(--radius-pill);
  background: var(--warning-tint);
  color: var(--warning);
  font-family: inherit;
}
.jmp-ctor-noarg {
  font-size: var(--fs-xxs);
  color: var(--text-3);
}
.jmp-ctor-args {
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.jmp-ctor-args-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}
.jmp-ctor-textarea {
  width: 100%;
  resize: vertical;
  min-height: 44px;
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-xxs);
  line-height: 1.5;
}
.jmp-ctor-textarea.invalid {
  border-color: var(--danger);
}

/* ---------- 危险操作提醒 / 调用错误 ---------- */
.jmp-risk {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 8px 10px;
  border-radius: var(--radius-md);
  background: var(--warning-tint);
  color: var(--warning);
  font-size: var(--fs-xxs);
  line-height: 1.55;
}
.jmp-risk-head {
  display: flex;
  align-items: center;
  gap: 5px;
  font-weight: 600;
}
.jmp-risk-list {
  margin: 0;
  padding-left: 18px;
  display: flex;
  flex-direction: column;
  gap: 1px;
}
.jmp-risk-note {
  margin: 0;
  color: var(--text-2);
}
.jmp-invoke-error {
  display: flex;
  align-items: flex-start;
  gap: 5px;
  padding: 8px 10px;
  border-radius: var(--radius-md);
  background: var(--danger-tint);
  color: var(--danger);
  font-size: var(--fs-xxs);
  line-height: 1.55;
  word-break: break-word;
}

/* ---------- 参数适配器提示 ---------- */
.jmp-adapter-hint {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
  font-size: var(--fs-2xxs);
  color: var(--text-3);
  padding: 4px 6px;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
}
.jmp-adapter-title {
  font-weight: 600;
  color: var(--text-2);
}
.jmp-adapter-config {
  font-family: var(--font-mono, monospace);
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  flex: 1 1 120px;
}
.jmp-adapter-catalog {
  font-size: var(--fs-xxs);
  color: var(--text-2);
}
.jmp-adapter-catalog summary {
  cursor: pointer;
  color: var(--text-3);
}
.jmp-adapter-catalog-list {
  list-style: none;
  margin: 6px 0 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.jmp-adapter-catalog-item {
  display: flex;
  align-items: baseline;
  gap: 6px;
  flex-wrap: wrap;
  padding: 4px 6px;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
}
.jmp-adapter-catalog-title {
  font-weight: 600;
  color: var(--text-1);
}
.jmp-adapter-catalog-id {
  font-family: var(--font-mono, monospace);
  color: var(--accent);
}
.jmp-adapter-catalog-hint {
  color: var(--text-3);
  font-family: var(--font-mono, monospace);
  word-break: break-word;
}
/* ---------- 参数编辑器（任务四）：分组 / 信息 / 全屏 / 模板 ---------- */
.jmp-fullscreen {
  position: fixed;
  inset: 0;
  z-index: 900;
  background: var(--bg-app);
  box-shadow: 0 12px 40px rgba(0, 0, 0, 0.35);
}
.jmp-args-actions {
  margin-left: auto;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
}
.jmp-param-group {
  display: flex;
  align-items: center;
  gap: 6px;
  margin-top: 2px;
  font-size: var(--fs-2xxs);
  font-weight: 600;
  color: var(--text-3);
  letter-spacing: 0.03em;
  text-transform: uppercase;
}
.jmp-param-group::after {
  content: '';
  flex: 1;
  height: 1px;
  background: var(--border);
}
.jmp-param-inferred {
  padding: 0 5px;
  border-radius: var(--radius-pill);
  font-size: var(--fs-2xxs);
  background: var(--warning-tint);
  color: var(--warning);
  flex-shrink: 0;
}
.jmp-param-source {
  padding: 0 5px;
  border-radius: var(--radius-pill);
  font-size: var(--fs-2xxs);
  background: var(--bg-hover);
  color: var(--text-3);
  flex-shrink: 0;
}
.jmp-param-meta {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}
.jmp-param-desc {
  font-size: var(--fs-2xxs);
  color: var(--text-3);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.jmp-collapse-btn {
  margin-left: auto;
  flex-shrink: 0;
}
.jmp-param-complex.collapsed {
  opacity: 0.85;
}
.jmp-param-error {
  margin: 0;
  display: flex;
  align-items: flex-start;
  gap: 5px;
  font-size: var(--fs-xxs);
  color: var(--danger);
  line-height: 1.5;
  word-break: break-word;
}
.jmp-select {
  width: 100%;
  font-size: var(--fs-xs);
  font-family: var(--font-mono, monospace);
}
.jmp-object-form {
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.jmp-param-object {
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-panel);
}
.jmp-json-toolbar {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
  margin-bottom: 6px;
}
.jmp-json-notice {
  margin: 6px 0 0;
  font-size: var(--fs-xxs);
  color: var(--text-2);
}
.jmp-template-modal {
  display: flex;
  flex-direction: column;
  gap: 12px;
  max-height: 70vh;
  overflow-y: auto;
}
.jmp-template-actions {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
}
.jmp-template-section {
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.jmp-template-head {
  margin: 0;
  font-size: var(--fs-xxs);
  font-weight: 600;
  color: var(--text-2);
}
.jmp-template-save-row {
  display: flex;
  align-items: center;
  gap: 6px;
}
.jmp-template-name {
  flex: 1;
  min-width: 0;
  font-size: var(--fs-xs);
}
.jmp-template-empty {
  margin: 0;
  font-size: var(--fs-xxs);
  color: var(--text-3);
}
.jmp-template-list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.jmp-template-item {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 6px 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-panel);
}
.jmp-template-item-main {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}
.jmp-template-item-name {
  font-size: var(--fs-xs);
  font-weight: 600;
  color: var(--text-1);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.jmp-template-item-meta {
  font-size: var(--fs-2xxs);
  color: var(--text-3);
  font-family: var(--font-mono, monospace);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.jmp-template-item-actions {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  flex-shrink: 0;
}
@media (max-width: 720px) {
  .jmp-methods {
    max-height: 30%;
  }
  .jmp-list-head {
    flex-wrap: wrap;
  }
  .jmp-method-search {
    max-width: none;
    margin-left: 0;
    flex-basis: 100%;
  }
}
</style>
