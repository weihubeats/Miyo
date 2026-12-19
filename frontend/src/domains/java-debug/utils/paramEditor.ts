/**
 * 参数编辑纯函数（任务四）：类型解析 / 控件分类 / 模板生成 / 校验 / JSON 错误定位。
 *
 * 与 Vue / store 解耦，便于单测覆盖；组件与 store 共用同一套判定，避免
 * 「表单说合法、后端转换失败」的双份逻辑漂移。
 *
 * 原则：不猜业务字段——模板只基于类型结构与后端返回的 schema（字段/枚举常量）；
 * 无法自动构造的类型明确标记 kind 并交给适配器 / Mock 配置。
 */
import type { JavaMethodInfo, JavaParamInfo, JavaTypeSchema } from '@/types/miyoApi.d'
import { defaultArgFor, simpleTypeName } from './argsSkeleton'

export type ParamKind =
  | 'string'
  | 'char'
  | 'integer'
  | 'decimal'
  | 'boolean'
  | 'enum'
  | 'date'
  | 'array'
  | 'list'
  | 'set'
  | 'map'
  | 'pojo'
  | 'interface'
  | 'abstract'
  | 'framework'
  | 'no_ctor'
  | 'object'

export type ParamGroup = 'scalar' | 'enum' | 'collection' | 'map' | 'object' | 'special'

export interface ParsedType {
  /** 原始类型名（剥掉泛型实参；数组剥掉 `[]`）。 */
  raw: string
  simple: string
  /** 泛型实参（顶层）。 */
  args: ParsedType[]
  /** 数组维度（`Foo[]` = 1，`Foo[][]` = 2）。 */
  arrayDepth: number
}

export interface ParamTypeInfo {
  kind: ParamKind
  parsed: ParsedType
  /** 数组组件 / 集合元素 / Map 值类型。 */
  element?: ParsedType
  schema?: JavaTypeSchema
}

export interface ParamValidationIssue {
  key: string
  params?: Record<string, string | number>
  /** 容器内元素/字段错误（递归渲染）。 */
  child?: { index: string | number; issue: ParamValidationIssue }
}

export interface JsonParseIssue {
  message: string
  line?: number
  column?: number
  position?: number
}

const INTEGRAL_SIMPLE = new Set([
  'byte', 'short', 'int', 'long', 'Byte', 'Short', 'Integer', 'Long', 'BigInteger',
])
const DECIMAL_SIMPLE = new Set(['float', 'double', 'Float', 'Double', 'BigDecimal'])
const LIST_SIMPLE = new Set(['List', 'ArrayList', 'LinkedList', 'Collection', 'Iterable'])
const SET_SIMPLE = new Set(['Set', 'HashSet', 'LinkedHashSet', 'TreeSet', 'SortedSet', 'NavigableSet'])
const MAP_SIMPLE = new Set(['Map', 'HashMap', 'LinkedHashMap', 'TreeMap', 'ConcurrentHashMap', 'JSONObject'])
const DATE_SIMPLE = new Set([
  'Date', 'Timestamp', 'LocalDate', 'LocalDateTime', 'LocalTime', 'Instant',
  'ZonedDateTime', 'OffsetDateTime', 'OffsetTime', 'Duration', 'Period', 'Year', 'YearMonth', 'MonthDay',
])
const DATE_PREFIXES = [
  'java.util.Date',
  'java.sql.Date',
  'java.sql.Time',
  'java.sql.Timestamp',
  'java.time.LocalDate',
  'java.time.LocalDateTime',
  'java.time.LocalTime',
  'java.time.Instant',
  'java.time.ZonedDateTime',
  'java.time.OffsetDateTime',
  'java.time.OffsetTime',
  'java.time.Duration',
  'java.time.Period',
  'java.time.Year',
  'java.time.YearMonth',
  'java.time.MonthDay',
]
const REQUIRED_ANNOTATIONS = new Set([
  'NotNull', 'NotBlank', 'NotEmpty', 'NonNull', 'Nonnull', 'Required',
])

// ---------- 类型解析 ----------

/** 解析类型名（兼容擦除类型 + 泛型签名 + 数组 + 通配符）。 */
export function parseType(
  typeName: string | null | undefined,
  genericType?: string | null,
): ParsedType {
  const source = ((genericType ?? '').trim() || (typeName ?? '').trim())
  return parseRawType(source)
}

function parseRawType(source: string): ParsedType {
  let text = source.trim()
  // 通配符：`? extends Foo` / `? super Foo` → 取上界/内层
  text = text.replace(/^\?\s*(?:extends|super)\s+/, '')
  if (!text || text === '?') {
    return { raw: 'java.lang.Object', simple: 'Object', args: [], arrayDepth: 0 }
  }
  let arrayDepth = 0
  while (text.endsWith('[]')) {
    arrayDepth += 1
    text = text.slice(0, -2).trim()
  }
  const open = text.indexOf('<')
  let raw = text
  let args: ParsedType[] = []
  if (open >= 0) {
    raw = text.slice(0, open).trim()
    const close = matchAngle(text, open)
    if (close > open) {
      args = splitTypeArgs(text.slice(open + 1, close)).map((part) => parseRawType(part))
    }
  }
  return {
    raw,
    simple: raw.split('.').pop() ?? raw,
    args,
    arrayDepth,
  }
}

function matchAngle(text: string, open: number): number {
  let depth = 0
  for (let i = open; i < text.length; i++) {
    if (text[i] === '<') depth += 1
    else if (text[i] === '>') {
      depth -= 1
      if (depth === 0) return i
    }
  }
  return -1
}

function splitTypeArgs(inner: string): string[] {
  const out: string[] = []
  let depth = 0
  let start = 0
  for (let i = 0; i < inner.length; i++) {
    const ch = inner[i]
    if (ch === '<') depth += 1
    else if (ch === '>') depth -= 1
    else if (ch === ',' && depth === 0) {
      out.push(inner.slice(start, i).trim())
      start = i + 1
    }
  }
  const tail = inner.slice(start).trim()
  if (tail) out.push(tail)
  return out
}

function isDateType(raw: string, simple: string): boolean {
  if (DATE_PREFIXES.some((p) => raw.startsWith(p))) return true
  return DATE_SIMPLE.has(simple)
}

/** 按类型名 + schema 推断参数类别（控件 / 校验 / 分组依据）。 */
export function paramTypeInfo(
  typeName: string | null | undefined,
  genericType?: string | null,
  schemas?: Record<string, JavaTypeSchema>,
): ParamTypeInfo {
  const parsed = parseType(typeName, genericType)
  const schema = schemas?.[parsed.raw]
  const simple = parsed.simple
  if (parsed.arrayDepth > 0) {
    return { kind: 'array', parsed, element: { ...parsed, arrayDepth: parsed.arrayDepth - 1 }, schema }
  }
  let kind: ParamKind
  if (simple === 'String' || simple === 'CharSequence' || parsed.raw === 'java.lang.String') {
    kind = 'string'
  } else if (simple === 'char' || simple === 'Character') {
    kind = 'char'
  } else if (simple === 'boolean' || simple === 'Boolean') {
    kind = 'boolean'
  } else if (INTEGRAL_SIMPLE.has(simple)) {
    kind = 'integer'
  } else if (DECIMAL_SIMPLE.has(simple)) {
    kind = 'decimal'
  } else if (isDateType(parsed.raw, simple)) {
    kind = 'date'
  } else if (LIST_SIMPLE.has(simple)) {
    kind = 'list'
  } else if (SET_SIMPLE.has(simple)) {
    kind = 'set'
  } else if (MAP_SIMPLE.has(simple)) {
    kind = 'map'
  } else if (schema) {
    kind = kindFromSchema(schema, simple)
  } else {
    kind = 'object'
  }
  let element: ParsedType | undefined
  if (kind === 'list' || kind === 'set') element = parsed.args[0]
  else if (kind === 'map') element = parsed.args[1]
  return { kind, parsed, element, schema }
}

function kindFromSchema(schema: JavaTypeSchema, simple: string): ParamKind {
  switch (schema.kind) {
    case 'scalar':
      if (simple === 'String' || simple === 'CharSequence') return 'string'
      if (simple === 'char' || simple === 'Character') return 'char'
      if (simple === 'boolean' || simple === 'Boolean') return 'boolean'
      if (INTEGRAL_SIMPLE.has(simple)) return 'integer'
      if (DECIMAL_SIMPLE.has(simple)) return 'decimal'
      return 'string'
    case 'date':
      return 'date'
    case 'enum':
      return 'enum'
    case 'array':
      return 'array'
    case 'collection':
      return schema.name.includes('Set') ? 'set' : 'list'
    case 'map':
      return 'map'
    case 'interface':
      return 'interface'
    case 'abstract':
      return 'abstract'
    case 'framework':
      return 'framework'
    case 'pojo':
      return schema.constructible === false || schema.has_no_arg_ctor === false ? 'no_ctor' : 'pojo'
    default:
      return 'object'
  }
}

/** 简单标量 / 枚举 / 日期（表单模式直接控件编辑，不需要 JSON 弹层）。 */
export function isSimpleKind(kind: ParamKind): boolean {
  return (
    kind === 'string' || kind === 'char' || kind === 'integer' || kind === 'decimal'
    || kind === 'boolean' || kind === 'enum' || kind === 'date'
  )
}

/** 复杂参数（表单模式退化为 JSON 编辑 + 对象构造模式入口）。 */
export function isComplexParam(param: JavaParamInfo, schemas?: Record<string, JavaTypeSchema>): boolean {
  const info = paramTypeInfo(param.type_name, param.generic_type, schemas)
  // 基本类型数组（int[] / String[]）用逗号分隔控件；对象数组仍是复杂参数走 JSON
  if (info.kind === 'array') {
    const element = info.element
    if (!element) return false
    return !isSimpleKind(paramTypeInfo(element.raw, parsedTypeText(element), schemas).kind)
  }
  return !isSimpleKind(info.kind)
}

export function paramGroup(kind: ParamKind): ParamGroup {
  if (isSimpleKind(kind)) return kind === 'enum' ? 'enum' : 'scalar'
  if (kind === 'array' || kind === 'list' || kind === 'set') return 'collection'
  if (kind === 'map') return 'map'
  if (kind === 'interface' || kind === 'abstract' || kind === 'framework') return 'special'
  return 'object'
}

// ---------- 参数名来源 / 必填 / 说明 ----------

export function isInferredName(param: JavaParamInfo): boolean {
  if (typeof param.inferred_name === 'boolean') return param.inferred_name
  return /^arg\d+$/.test(param.name)
}

export function annotationSimpleNames(annotations?: string[]): string[] {
  return (annotations ?? [])
    .map((a) => a.split('.').pop() ?? a)
    .filter((a) => a.length > 0 && a !== 'Retention' && a !== 'Target' && a !== 'Documented')
}

/** 是否必填：基本类型（不可为 null）或常见非空注解。 */
export function isRequiredParam(param: JavaParamInfo): boolean {
  if (param.required) return true
  return annotationSimpleNames(param.annotations).some((a) => REQUIRED_ANNOTATIONS.has(a))
}

/** 参数说明：仅能从注解推断约束；字节码不保留注释（不伪造业务说明）。 */
export function annotationHint(annotations?: string[]): string {
  const names = annotationSimpleNames(annotations).filter((a) => a !== 'Deprecated')
  return names.map((n) => `@${n}`).join(' ')
}

// ---------- 模板生成 ----------

const TEMPLATE_MAX_DEPTH = 4

/** 按类型 + schema 生成参数模板值（POJO 递归字段，循环引用回退 null）。 */
export function templateValueFor(
  typeName: string | null | undefined,
  genericType?: string | null,
  schemas?: Record<string, JavaTypeSchema>,
  depth = 0,
  seen: Set<string> = new Set(),
): unknown {
  const info = paramTypeInfo(typeName, genericType, schemas)
  if (depth > TEMPLATE_MAX_DEPTH) return null
  switch (info.kind) {
    case 'string':
    case 'char':
      return ''
    case 'integer':
    case 'decimal':
      return 0
    case 'boolean':
      return false
    case 'date':
      return null
    case 'enum': {
      const constants = info.schema?.enum_constants ?? []
      return constants.length > 0 ? constants[0] : null
    }
    case 'array':
    case 'list':
    case 'set':
    case 'map':
      return info.kind === 'map' ? {} : []
    case 'pojo': {
      const schema = info.schema
      if (!schema || !schema.fields || schema.fields.length === 0) {
        return defaultArgFor(typeName, genericType)
      }
      if (seen.has(schema.name)) return null
      const nextSeen = new Set(seen)
      nextSeen.add(schema.name)
      const out: Record<string, unknown> = {}
      for (const field of schema.fields) {
        out[field.name] = templateValueFor(
          field.type,
          field.generic || field.type,
          schemas,
          depth + 1,
          nextSeen,
        )
      }
      return out
    }
    case 'no_ctor':
    case 'interface':
    case 'abstract':
    case 'framework':
      return null
    case 'object':
    default:
      return defaultArgFor(typeName, genericType)
  }
}

/** 整个方法的参数模板数组。 */
export function buildParamTemplate(
  method: Pick<JavaMethodInfo, 'params'> | null | undefined,
  schemas?: Record<string, JavaTypeSchema>,
): unknown[] {
  if (!method) return []
  return method.params.map((p) => templateValueFor(p.type_name, p.generic_type, schemas))
}

// ---------- 表单控件辅助 ----------

export type FormControl =
  | 'text'
  | 'number'
  | 'checkbox'
  | 'enum'
  | 'date'
  | 'array'
  | 'json'

export function formControlFor(kind: ParamKind): FormControl {
  if (kind === 'boolean') return 'checkbox'
  if (kind === 'integer' || kind === 'decimal') return 'number'
  if (kind === 'enum') return 'enum'
  if (kind === 'date') return 'date'
  if (kind === 'array') return 'array'
  if (isSimpleKind(kind)) return 'text'
  return 'json'
}

export function isIntegerKind(kind: ParamKind): boolean {
  return kind === 'integer'
}

/** 表单输入框类型（HTML input type）。 */
export function inputTypeFor(kind: ParamKind): string {
  if (kind === 'boolean') return 'checkbox'
  if (kind === 'integer' || kind === 'decimal') return 'number'
  if (kind === 'date') return 'datetime-local'
  return 'text'
}

/** 表单字符串值（用于 text/number/date 输入框的 :value 绑定）。 */
export function formValueText(value: unknown): string {
  if (value == null) return ''
  if (typeof value === 'string') return value
  if (typeof value === 'number' || typeof value === 'boolean') return String(value)
  return ''
}

/** 把输入框文本按类型归一为 JSON 值（数字非法时保留原文本，由校验拦截）。 */
export function coerceScalarInput(kind: ParamKind, raw: string): unknown {
  if (kind === 'boolean') return raw === 'true'
  if (kind === 'integer' || kind === 'decimal') {
    const trimmed = raw.trim()
    if (trimmed === '') return null
    const parsed = Number(trimmed)
    return Number.isFinite(parsed) ? parsed : trimmed
  }
  return raw
}

/** 基本数组（`int[]` / `String[]` 等）文本 ↔ 数组值。 */
export function formatArrayText(value: unknown, elementKind: ParamKind): string {
  if (!Array.isArray(value)) return ''
  if (isSimpleKind(elementKind)) {
    return value.map((item) => (item == null ? '' : String(item))).join(', ')
  }
  try {
    return JSON.stringify(value)
  } catch {
    return ''
  }
}

export function parseArrayText(raw: string, elementKind: ParamKind): unknown[] | null {
  const text = raw.trim()
  if (text === '') return []
  if (isSimpleKind(elementKind)) {
    const parts = text.split(',').map((p) => p.trim())
    if (elementKind === 'string' || elementKind === 'char' || elementKind === 'enum' || elementKind === 'date') {
      return parts.filter((p) => p.length > 0)
    }
    if (elementKind === 'boolean') {
      const out: boolean[] = []
      for (const part of parts) {
        const lower = part.toLowerCase()
        if (lower === 'true' || lower === '1') out.push(true)
        else if (lower === 'false' || lower === '0') out.push(false)
        else return null
      }
      return out
    }
    const out: number[] = []
    for (const part of parts) {
      if (part === '') continue
      const parsed = Number(part)
      if (!Number.isFinite(parsed)) return null
      out.push(parsed)
    }
    return out
  }
  try {
    const parsed = JSON.parse(text) as unknown
    return Array.isArray(parsed) ? parsed : null
  } catch {
    return null
  }
}

/** datetime-local 输入 ↔ 值（后端接受 ISO-8601 字符串 / 毫秒时间戳）。 */
export function dateInputValue(value: unknown): string {
  if (typeof value === 'number' && Number.isFinite(value)) {
    const d = new Date(value)
    return Number.isNaN(d.getTime()) ? '' : toLocalInput(d)
  }
  if (typeof value !== 'string' || value.trim() === '') return ''
  const text = value.trim()
  // 已是 datetime-local 格式（YYYY-MM-DDTHH:mm[:ss]）
  const local = /^(\d{4}-\d{2}-\d{2})[T ](\d{2}:\d{2})(:\d{2})?/.exec(text)
  if (local) return `${local[1]}T${local[2]}${local[3] ?? ':00'}`.slice(0, 19)
  if (/^\d{4}-\d{2}-\d{2}$/.test(text)) return `${text}T00:00:00`
  const parsed = Date.parse(text)
  if (Number.isNaN(parsed)) return ''
  return toLocalInput(new Date(parsed))
}

function toLocalInput(d: Date): string {
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`
}

export function dateInputToValue(input: string): unknown {
  return input === '' ? null : input
}

// ---------- 校验 ----------

function isPlainObject(value: unknown): value is Record<string, unknown> {
  return value != null && typeof value === 'object' && !Array.isArray(value)
}

function validateScalar(kind: ParamKind, value: unknown): ParamValidationIssue | null {
  if (kind === 'string') {
    return typeof value === 'string' ? null : { key: 'java4.errString' }
  }
  if (kind === 'char') {
    if (typeof value !== 'string') return { key: 'java4.errString' }
    if (value.length !== 1) return { key: 'java4.errChar' }
    return null
  }
  if (kind === 'boolean') {
    return typeof value === 'boolean' ? null : { key: 'java4.errBoolean' }
  }
  if (kind === 'integer') {
    if (typeof value === 'number') {
      if (!Number.isInteger(value)) return { key: 'java4.errInteger' }
      return null
    }
    if (typeof value === 'string' && /^-?\d+$/.test(value.trim())) return null
    return { key: 'java4.errInteger' }
  }
  if (kind === 'decimal') {
    if (typeof value === 'number' && Number.isFinite(value)) return null
    if (typeof value === 'string' && value.trim() !== '' && Number.isFinite(Number(value))) return null
    return { key: 'java4.errNumber' }
  }
  return null
}

function validateValue(
  typeName: string | null | undefined,
  genericType: string | null | undefined,
  value: unknown,
  schemas: Record<string, JavaTypeSchema> | undefined,
  depth: number,
): ParamValidationIssue | null {
  if (depth > 6) return null
  const info = paramTypeInfo(typeName, genericType, schemas)
  if (value == null) return null
  if (/^[A-Z]$/.test(info.parsed.simple)) return null // 泛型类型变量（T/K/V）：擦除后不校验
  switch (info.kind) {
    case 'string':
    case 'char':
    case 'boolean':
    case 'integer':
    case 'decimal':
      return validateScalar(info.kind, value)
    case 'enum': {
      if (typeof value !== 'string') return { key: 'java4.errEnumType' }
      const constants = info.schema?.enum_constants ?? []
      if (constants.length > 0 && !constants.includes(value)) {
        return { key: 'java4.errEnum', params: { value, allowed: constants.join(', ') } }
      }
      return null
    }
    case 'date': {
      if (typeof value === 'number') return null
      if (typeof value !== 'string') return { key: 'java4.errDate' }
      const text = value.trim()
      if (text === '') return null
      if (/^-?\d+$/.test(text)) return null
      const iso = /^\d{4}-\d{2}-\d{2}([T ]\d{2}:\d{2}(:\d{2}(\.\d+)?)?(Z|[+-]\d{2}:?\d{2})?)?$/
      return iso.test(text) ? null : { key: 'java4.errDate' }
    }
    case 'array':
    case 'list':
    case 'set': {
      if (!Array.isArray(value)) return { key: 'java4.errArray' }
      const element = info.element
      if (!element) return null
      const elementInfo = paramTypeInfo(element.raw, typeText(element), schemas)
      for (let i = 0; i < value.length; i++) {
        const issue = validateValue(element.raw, typeText(element), value[i], schemas, depth + 1)
        if (issue) return { key: 'java4.errContainerItem', child: { index: i + 1, issue } }
        if (elementInfo.kind === 'char' && value[i] === '') {
          return { key: 'java4.errContainerItem', child: { index: i + 1, issue: { key: 'java4.errChar' } } }
        }
      }
      return null
    }
    case 'map': {
      if (!isPlainObject(value)) return { key: 'java4.errMap' }
      const valueType = info.element
      if (!valueType) return null
      for (const key of Object.keys(value)) {
        const issue = validateValue(valueType.raw, typeText(valueType), value[key], schemas, depth + 1)
        if (issue) return { key: 'java4.errContainerKey', child: { index: key, issue } }
      }
      return null
    }
    case 'pojo':
    case 'no_ctor':
    case 'interface':
    case 'abstract':
    case 'framework':
    case 'object':
      return isPlainObject(value) ? null : { key: 'java4.errObject' }
    default:
      return null
  }
}

/** 解析结果还原为类型字符串（泛型 + 数组后缀）。 */
export function parsedTypeText(parsed: ParsedType): string {
  return typeText(parsed)
}

function typeText(parsed: ParsedType): string {
  const suffix = '[]'.repeat(parsed.arrayDepth)
  if (parsed.args.length === 0) return `${parsed.raw}${suffix}`
  return `${parsed.raw}<${parsed.args.map(typeText).join(', ')}>${suffix}`
}

/** 参数值校验（类型 / 枚举常量 / 数组与 Map 形状 / 容器元素递归）。 */
export function validateParamValue(
  param: JavaParamInfo,
  value: unknown,
  schemas?: Record<string, JavaTypeSchema>,
): ParamValidationIssue | null {
  const info = paramTypeInfo(param.type_name, param.generic_type, schemas)
  if (value == null) {
    if (param.type_name && /^(byte|short|int|long|float|double|boolean|char)$/.test(param.type_name)) {
      return { key: 'java4.errNullPrimitive' }
    }
    return null
  }
  if (info.kind === 'char' && value === '') {
    return { key: 'java4.errChar' }
  }
  return validateValue(param.type_name, param.generic_type, value, schemas, 0)
}

/** 把校验 issue 展开为可翻译文本（递归容器子项）。 */
export function formatValidationIssue(
  issue: ParamValidationIssue,
  translate: (key: string, params?: Record<string, string | number>) => string,
): string {
  if (issue.child) {
    const detail = formatValidationIssue(issue.child.issue, translate)
    return translate(issue.key, { index: String(issue.child.index), detail })
  }
  return translate(issue.key, issue.params)
}

// ---------- JSON 校验 / 错误定位 ----------

/**
 * 轻量 JSON 语法扫描：仅在运行时错误消息不含位置信息时，定位首个非法字符下标。
 *
 * 新版 V8 的 `JSON.parse` 报错改为「Unexpected token 'x', \"…\" is not valid JSON」，
 * 不再带 `at position N` / `line X column Y`；前端仍需要行列定位，故用扫描兜底。
 */
function locateJsonError(text: string): number | null {
  const len = text.length
  let i = 0
  const isWs = (ch: string) => ch === ' ' || ch === '\t' || ch === '\n' || ch === '\r'
  const skipWs = () => {
    while (i < len && isWs(text[i]!)) i += 1
  }
  const fail = (): never => {
    throw i
  }
  const parseString = (): void => {
    if (text[i] !== '"') fail()
    i += 1
    while (i < len) {
      const ch = text[i]!
      if (ch === '"') {
        i += 1
        return
      }
      if (ch === '\\') {
        i += 1
        if (i >= len) fail()
        const esc = text[i]!
        if (esc === 'u') {
          for (let k = 0; k < 4; k++) {
            i += 1
            if (i >= len || !/[0-9a-fA-F]/.test(text[i]!)) fail()
          }
        } else if (!'"\\/bfnrt'.includes(esc)) {
          fail()
        }
        i += 1
        continue
      }
      if (ch.charCodeAt(0) < 0x20) fail()
      i += 1
    }
    fail()
  }
  const parseNumber = (): void => {
    const match = /^-?(?:0|[1-9]\d*)(?:\.\d+)?(?:[eE][+-]?\d+)?/.exec(text.slice(i))
    if (!match) fail()
    i += match![0].length
  }
  const parseLiteral = (word: string): void => {
    if (!text.startsWith(word, i)) fail()
    i += word.length
  }
  const parseValue = (depth: number): void => {
    if (depth > 200) fail()
    skipWs()
    if (i >= len) fail()
    const ch = text[i]!
    if (ch === '{') {
      i += 1
      skipWs()
      if (text[i] === '}') {
        i += 1
        return
      }
      for (;;) {
        skipWs()
        if (text[i] !== '"') fail()
        parseString()
        skipWs()
        if (text[i] !== ':') fail()
        i += 1
        parseValue(depth + 1)
        skipWs()
        if (text[i] === ',') {
          i += 1
          continue
        }
        if (text[i] === '}') {
          i += 1
          return
        }
        fail()
      }
    }
    if (ch === '[') {
      i += 1
      skipWs()
      if (text[i] === ']') {
        i += 1
        return
      }
      for (;;) {
        parseValue(depth + 1)
        skipWs()
        if (text[i] === ',') {
          i += 1
          continue
        }
        if (text[i] === ']') {
          i += 1
          return
        }
        fail()
      }
    }
    if (ch === '"') {
      parseString()
      return
    }
    if (ch === '-' || (ch >= '0' && ch <= '9')) {
      parseNumber()
      return
    }
    if (ch === 't') {
      parseLiteral('true')
      return
    }
    if (ch === 'f') {
      parseLiteral('false')
      return
    }
    if (ch === 'n') {
      parseLiteral('null')
      return
    }
    fail()
  }
  try {
    parseValue(0)
    skipWs()
    if (i < len) return i
    return null
  } catch (pos) {
    return typeof pos === 'number' ? pos : null
  }
}

export function parseJsonWithLocation(
  text: string,
): { ok: true; value: unknown } | { ok: false; issue: JsonParseIssue } {
  try {
    return { ok: true, value: JSON.parse(text) as unknown }
  } catch (e) {
    const raw = String(e instanceof Error ? e.message : e)
    const lineCol = /line (\d+) column (\d+)/.exec(raw)
    const posMatch = /position (\d+)/.exec(raw)
    const position = posMatch ? Number(posMatch[1]) : undefined
    let line: number | undefined
    let column: number | undefined
    if (lineCol) {
      line = Number(lineCol[1])
      column = Number(lineCol[2])
    } else if (position != null) {
      const before = text.slice(0, position)
      const lines = before.split('\n')
      line = lines.length
      column = lines[lines.length - 1]!.length + 1
    }
    const message =
      raw
        .replace(/\s*in JSON at position \d+.*$/, '')
        .replace(/\s*\(line \d+ column \d+\)$/, '')
        .replace(/,\s*"[\s\S]*"\s+is not valid JSON$/, '')
        .trim() || raw
    if (line == null) {
      const offset = locateJsonError(text)
      if (offset != null) {
        const before = text.slice(0, offset)
        const lines = before.split('\n')
        line = lines.length
        column = lines[lines.length - 1]!.length + 1
      }
    }
    return { ok: false, issue: { message, line, column, position } }
  }
}

export function formatJsonText(
  text: string,
): { ok: true; text: string } | { ok: false; issue: JsonParseIssue } {
  const parsed = parseJsonWithLocation(text)
  if (!parsed.ok) return parsed
  return { ok: true, text: JSON.stringify(parsed.value, null, 2) }
}

// ---------- 兼容方法 / 适配器示例 ----------

/** 与当前方法参数类型完全一致的其他方法（用于「复制兼容参数」）。 */
export function compatibleMethods(
  current: Pick<JavaMethodInfo, 'method_id' | 'params'> | null | undefined,
  methods: JavaMethodInfo[],
): JavaMethodInfo[] {
  if (!current) return []
  const signature = current.params.map((p) => p.type_name)
  return methods
    .filter((m) => {
      if (m.method_id === current.method_id) return false
      if (m.params.length !== signature.length) return false
      return m.params.every((p, i) => p.type_name === signature[i])
    })
    .slice(0, 20)
}

/** 参数适配器示例配置（与 agent 适配器读取的字段一致）。 */
export function adapterExample(id: string): unknown {
  switch (id) {
    case 'kafka_consumer_record':
      return { topic: 'my-topic', partition: 0, offset: 0, key: 'key', value: {}, headers: {} }
    case 'kafka_producer_record':
      return { topic: 'my-topic', partition: 0, key: 'key', value: {} }
    case 'kafka_acknowledgment':
      return {}
    case 'servlet_request':
      return { method: 'POST', uri: '/api/demo', headers: {}, parameters: {}, body: '' }
    case 'servlet_response':
      return { status: 200, contentType: 'application/json' }
    case 'servlet_session':
      return { id: 'miyo-mock-session', attributes: {} }
    case 'spring_application_context':
      return {}
    case 'spring_message':
      return { payload: {}, headers: {} }
    case 'interface_mock':
      return { __mock: true, returns: {}, throws: {} }
    default:
      return {}
  }
}

/** 类型名简单展示（保留泛型，剥包名）——复用 argsSkeleton 的实现。 */
export function shortTypeName(typeName: string | null | undefined): string {
  return simpleTypeName(typeName)
}
