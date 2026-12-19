/**
 * Java 方法浏览器：搜索匹配 / 高亮 / 动态业务分组 / 去重 / 持久化快照工具。
 *
 * 为什么放在 utils：这些规则是方法浏览器的产品语义（业务优先分组、多字段搜索、
 * 结果高亮、收藏与最近使用快照），需要单测覆盖；组件只负责渲染与交互。
 *
 * 设计要点：
 * - **业务分组动态生成**：Controller / Service / Consumer / Repository / Mapper /
 *   其他业务类，只输出实际有类的分组，不强制用户按包名组织代码；
 * - **底层方法不永久排除**：第三方依赖 / JDK / 生成类 / 未识别归入低优先分组，
 *   由高级筛选开关决定是否展示（过滤依据是 agent 的 codeSource 分类证据，不是
 *   前端写死的包名前缀黑名单）；
 * - **方法快照（MethodRef）**：收藏与最近使用存完整元信息（类名 / 签名 / 参数数
 *   / 返回类型 / 注解），未连接 JVM 时也能展示、检索与回填；
 * - **搜索支持**：类名、方法名、包名、完整签名、参数类型、注解（多关键词 AND，
 *   每个关键词命中任一字段即可），返回命中字段与打分用于排序。
 */
import type {
  JavaAgentMethodInfo,
  JavaClassCategory,
  JavaClassInfo,
  JavaClassRole,
  JavaMethodInfo,
  SavedJavaMethod,
} from '@/types/miyoApi.d'

/** 方法快照（可序列化；收藏 / 最近使用 / 搜索结果统一形状）。 */
export interface MethodRef {
  /** 唯一键（= method_id）。 */
  key: string
  className: string
  packageName: string
  simpleClassName: string
  methodId: string
  methodName: string
  signature: string
  returnType: string
  returnGeneric: string
  paramCount: number
  paramTypes: string[]
  paramGenerics: string[]
  staticMethod: boolean
  visibility: string
  overloaded: boolean
  /** blocked / destructive / instance / safe。 */
  risk: string
  /** 方法注解（全限定名；旧 agent 可能不提供）。 */
  annotations: string[]
  category?: JavaClassCategory
  role?: JavaClassRole
  beanName?: string | null
}

export interface MethodMatchFields {
  methodName: boolean
  className: boolean
  packageName: boolean
  signature: boolean
  paramType: boolean
  annotation: boolean
}

export interface MethodMatch {
  ref: MethodRef
  score: number
  fields: MethodMatchFields
}

export const FAVORITE_METHODS_KEY = 'miyo.javaAttach.favoriteMethods'
export const RECENT_METHODS_KEY = 'miyo.javaAttach.recentMethods'
export const FAVORITE_METHODS_LIMIT = 200
export const RECENT_METHODS_LIMIT = 30

/** 方法浏览器左侧一级分类。 */
export type BrowserSection = 'recent' | 'favorites' | 'saved' | 'project'

function splitClassName(className: string): { packageName: string; simpleName: string } {
  const idx = className.lastIndexOf('.')
  if (idx < 0) return { packageName: '', simpleName: className }
  return { packageName: className.slice(0, idx), simpleName: className.slice(idx + 1) }
}

function stringArray(value: unknown): string[] {
  if (!Array.isArray(value)) return []
  return value.filter((v): v is string => typeof v === 'string' && v.length > 0)
}

/** Agent 方法 → 方法快照（attach 模式）。 */
export function refFromAgent(
  method: JavaAgentMethodInfo,
  cls?: JavaClassInfo | null,
): MethodRef {
  const split = splitClassName(method.class_name)
  return {
    key: method.method_id,
    className: method.class_name,
    packageName: cls?.package_name ?? split.packageName,
    simpleClassName: cls?.simple_name ?? split.simpleName,
    methodId: method.method_id,
    methodName: method.method_name,
    signature: method.signature,
    returnType: method.return_type,
    returnGeneric: method.return_generic ?? '',
    paramCount: method.params?.length ?? method.param_types?.length ?? 0,
    paramTypes: [...(method.param_types ?? method.params?.map((p) => p.type) ?? [])],
    paramGenerics: [...(method.params?.map((p) => p.generic ?? '') ?? [])],
    staticMethod: method.static,
    visibility: method.visibility,
    overloaded: method.overloaded,
    risk: method.risk ?? 'safe',
    annotations: stringArray(method.annotations),
    category: cls?.category,
    role: cls?.role,
    beanName: cls?.bean_name ?? null,
  }
}

/** v1 归一方法 → 方法快照（runtime / 通用场景）。 */
export function refFromJava(method: JavaMethodInfo, cls?: JavaClassInfo | null): MethodRef {
  const split = splitClassName(method.class_name)
  return {
    key: method.method_id,
    className: method.class_name,
    packageName: cls?.package_name ?? split.packageName,
    simpleClassName: cls?.simple_name ?? split.simpleName,
    methodId: method.method_id,
    methodName: method.method_name,
    signature: method.signature,
    returnType: method.return_type,
    returnGeneric: method.return_generic ?? '',
    paramCount: method.params.length,
    paramTypes: method.params.map((p) => p.type_name),
    paramGenerics: method.params.map((p) => p.generic_type ?? ''),
    staticMethod: method.static_method,
    visibility: method.visibility,
    overloaded: method.overloaded,
    risk: 'safe',
    annotations: stringArray((method as JavaMethodInfo & { annotations?: unknown }).annotations),
    category: cls?.category,
    role: cls?.role,
    beanName: cls?.bean_name ?? null,
  }
}

/** 已保存方法配置 → 方法快照。 */
export function refFromSaved(method: SavedJavaMethod): MethodRef {
  const split = splitClassName(method.class_name)
  const params = Array.isArray(method.params) ? method.params : []
  const paramTypes =
    Array.isArray(method.param_types) && method.param_types.length > 0
      ? [...method.param_types]
      : params.map((p) => p.type_name)
  return {
    key: method.method_id,
    className: method.class_name,
    packageName: split.packageName,
    simpleClassName: split.simpleName,
    methodId: method.method_id,
    methodName: method.method_name,
    signature: method.method_signature,
    returnType: method.return_type,
    returnGeneric: method.return_generic ?? '',
    paramCount: params.length || paramTypes.length,
    paramTypes,
    paramGenerics: params.map((p) => p.generic_type ?? ''),
    staticMethod: method.static_method,
    visibility: 'public',
    overloaded: false,
    risk: 'safe',
    annotations: [],
    beanName: method.bean_name ?? null,
  }
}

export function isMethodRef(value: unknown): value is MethodRef {
  if (!value || typeof value !== 'object') return false
  const v = value as Record<string, unknown>
  return (
    typeof v.key === 'string' &&
    v.key.length > 0 &&
    typeof v.className === 'string' &&
    typeof v.methodId === 'string' &&
    typeof v.methodName === 'string'
  )
}

/** 补齐持久化快照的字段（兼容旧数据 / 手改 localStorage）。 */
function normalizeRef(raw: MethodRef): MethodRef {
  const split = splitClassName(raw.className)
  const paramTypes = stringArray(raw.paramTypes)
  return {
    key: raw.key,
    className: raw.className,
    packageName: typeof raw.packageName === 'string' ? raw.packageName : split.packageName,
    simpleClassName:
      typeof raw.simpleClassName === 'string' && raw.simpleClassName
        ? raw.simpleClassName
        : split.simpleName,
    methodId: raw.methodId,
    methodName: raw.methodName,
    signature: typeof raw.signature === 'string' ? raw.signature : raw.methodName,
    returnType: typeof raw.returnType === 'string' ? raw.returnType : 'void',
    returnGeneric: typeof raw.returnGeneric === 'string' ? raw.returnGeneric : '',
    paramCount: typeof raw.paramCount === 'number' ? raw.paramCount : paramTypes.length,
    paramTypes,
    paramGenerics: stringArray(raw.paramGenerics),
    staticMethod: raw.staticMethod === true,
    visibility: typeof raw.visibility === 'string' ? raw.visibility : 'public',
    overloaded: raw.overloaded === true,
    risk: typeof raw.risk === 'string' ? raw.risk : 'safe',
    annotations: stringArray(raw.annotations),
    category: raw.category,
    role: raw.role,
    beanName: raw.beanName ?? null,
  }
}

/** 去重（按 method_id，保留首次出现的条目）。 */
export function dedupeMethodRefs(list: MethodRef[]): MethodRef[] {
  const seen = new Set<string>()
  const out: MethodRef[] = []
  for (const item of list) {
    if (!isMethodRef(item) || seen.has(item.key)) continue
    seen.add(item.key)
    out.push(item)
  }
  return out
}

/** 合并最近使用：新条目在前、去重、截断到上限。 */
export function mergeMethodRefs(
  incoming: MethodRef[],
  existing: MethodRef[],
  limit: number,
): MethodRef[] {
  return dedupeMethodRefs([...incoming, ...existing]).slice(0, Math.max(0, limit))
}

/** 校验并截断 localStorage 读出的快照数组。 */
export function sanitizeStoredMethodRefs(raw: unknown, limit: number): MethodRef[] {
  if (!Array.isArray(raw)) return []
  const out: MethodRef[] = []
  const seen = new Set<string>()
  for (const item of raw) {
    if (!isMethodRef(item) || seen.has(item.key)) continue
    seen.add(item.key)
    out.push(normalizeRef(item))
    if (out.length >= limit) break
  }
  return out
}

/** 查询词拆分（空白分隔、小写、去重）。 */
export function termsOf(query: string): string[] {
  const terms: string[] = []
  const seen = new Set<string>()
  for (const part of query.trim().toLowerCase().split(/\s+/)) {
    if (!part || seen.has(part)) continue
    seen.add(part)
    terms.push(part)
  }
  return terms
}

function emptyFields(): MethodMatchFields {
  return {
    methodName: false,
    className: false,
    packageName: false,
    signature: false,
    paramType: false,
    annotation: false,
  }
}

/** 方法多字段搜索匹配（空查询返回 0 分命中；否则每个关键词都必须命中至少一个字段）。 */
export function matchMethodRef(ref: MethodRef, query: string): MethodMatch | null {
  const terms = termsOf(query)
  if (terms.length === 0) return { ref, score: 0, fields: emptyFields() }
  const hay = {
    methodName: ref.methodName.toLowerCase(),
    className: ref.className.toLowerCase(),
    packageName: ref.packageName.toLowerCase(),
    signature: ref.signature.toLowerCase(),
    paramType: [...ref.paramTypes, ...ref.paramGenerics].join(' ').toLowerCase(),
    annotation: ref.annotations.join(' ').toLowerCase(),
  }
  const fields = emptyFields()
  let score = 0
  const lowerQuery = query.trim().toLowerCase()
  for (const term of terms) {
    let termScore = 0
    if (hay.methodName === term) termScore += 80
    else if (hay.methodName.startsWith(term)) termScore += 55
    else if (hay.methodName.includes(term)) termScore += 35
    if (hay.signature.includes(term)) termScore += 26
    if (hay.annotation.includes(term)) termScore += 22
    if (hay.paramType.includes(term)) termScore += 18
    if (hay.className.includes(term)) termScore += 14
    if (hay.packageName.includes(term)) termScore += 8
    if (termScore === 0) return null
    if (hay.methodName.includes(term)) fields.methodName = true
    if (hay.className.includes(term)) fields.className = true
    if (hay.packageName.includes(term)) fields.packageName = true
    if (hay.signature.includes(term)) fields.signature = true
    if (hay.paramType.includes(term)) fields.paramType = true
    if (hay.annotation.includes(term)) fields.annotation = true
    score += termScore
  }
  if (ref.methodName.toLowerCase() === lowerQuery) score += 100
  return { ref, score, fields }
}

/** 类级搜索匹配（类名 / 包名 / 简名 / Bean 名）。 */
export function matchClass(cls: JavaClassInfo, query: string): boolean {
  const terms = termsOf(query)
  if (terms.length === 0) return true
  const hay = `${cls.class_name} ${cls.package_name} ${cls.simple_name} ${cls.bean_name ?? ''}`.toLowerCase()
  return terms.every((term) => hay.includes(term))
}

export interface HighlightPart {
  text: string
  hit: boolean
}

/** 查询高亮切分：大小写不敏感、支持多关键词、合并重叠区间。 */
export function highlightParts(text: string, query: string): HighlightPart[] {
  if (!text) return []
  const terms = termsOf(query)
  if (terms.length === 0) return [{ text, hit: false }]
  const lower = text.toLowerCase()
  const ranges: Array<[number, number]> = []
  for (const term of terms) {
    let from = 0
    while (from <= lower.length - term.length) {
      const idx = lower.indexOf(term, from)
      if (idx < 0) break
      ranges.push([idx, idx + term.length])
      from = idx + term.length
    }
  }
  if (ranges.length === 0) return [{ text, hit: false }]
  ranges.sort((a, b) => a[0] - b[0])
  const merged: Array<[number, number]> = []
  for (const [start, end] of ranges) {
    const last = merged[merged.length - 1]
    if (last && start <= last[1]) last[1] = Math.max(last[1], end)
    else merged.push([start, end])
  }
  const parts: HighlightPart[] = []
  let cursor = 0
  for (const [start, end] of merged) {
    if (start > cursor) parts.push({ text: text.slice(cursor, start), hit: false })
    parts.push({ text: text.slice(start, end), hit: true })
    cursor = end
  }
  if (cursor < text.length) parts.push({ text: text.slice(cursor), hit: false })
  return parts
}

/** 注解简名（`@GetMapping` 展示用；保留全限定名用于搜索）。 */
export function annotationSimpleName(annotation: string): string {
  const idx = annotation.lastIndexOf('.')
  return idx >= 0 ? annotation.slice(idx + 1) : annotation
}

/** 业务分组（项目树的一级分类；按实际发现的数据动态生成）。 */
export type BusinessGroup =
  | 'controller'
  | 'service'
  | 'consumer'
  | 'repository'
  | 'mapper'
  | 'other'

export const BUSINESS_GROUP_ORDER: BusinessGroup[] = [
  'controller',
  'service',
  'consumer',
  'repository',
  'mapper',
  'other',
]

export const BUSINESS_GROUP_LABEL_KEYS: Record<BusinessGroup, string> = {
  controller: 'java4.groupController',
  service: 'java4.groupService',
  consumer: 'java4.groupConsumer',
  repository: 'java4.groupRepository',
  mapper: 'java4.groupMapper',
  other: 'java4.groupOther',
}

/** 低优先类别（默认折叠 / 隐藏，由高级筛选开关显式开启）。 */
export const LOW_LEVEL_CATEGORY_ORDER: JavaClassCategory[] = [
  'dependency',
  'jdk_internal',
  'generated',
  'unknown',
]

export const LOW_LEVEL_CATEGORY_LABEL_KEYS: Record<string, string> = {
  dependency: 'java2.catDependency',
  jdk_internal: 'java2.catJdk',
  generated: 'java2.catGenerated',
  unknown: 'java2.catUnknown',
}

/**
 * 类 → 业务分组（综合 agent 的 role 与类名 / 包名语义）。
 *
 * 说明：agent 侧 role 目前只有 controller / service / manager / repository /
 * dto / config / other，没有 consumer / mapper；这里在 role 基础上补充细化
 * （Mapper / Dao → mapper，Consumer / Listener / Subscriber → consumer），
 * 未命中任何业务特征的一律归入「其他业务类」。
 */
export function businessGroupOf(
  cls: Pick<JavaClassInfo, 'class_name' | 'simple_name' | 'package_name' | 'role'>,
): BusinessGroup {
  const simple = (cls.simple_name || cls.class_name.split('.').pop() || '').toLowerCase()
  const pkg = (cls.package_name || '').toLowerCase()
  const mapperHint =
    /(mapper|dao)$/.test(simple) ||
    simple.includes('mapper') ||
    /(^|\.)(mapper|dao)(\.|$)/.test(pkg)
  const consumerHint =
    /(consumer|listener|receiver|subscriber)$/.test(simple) ||
    /(^|\.)(consumer|listener|mq|message|messaging|kafka|rabbit)(\.|$)/.test(pkg)
  if (cls.role === 'controller') return 'controller'
  if (cls.role === 'service') return 'service'
  if (mapperHint) return 'mapper'
  if (consumerHint) return 'consumer'
  if (cls.role === 'repository') return 'repository'
  return 'other'
}

export interface BusinessBucket {
  group: BusinessGroup
  items: JavaClassInfo[]
}

export interface LowLevelBucket {
  category: JavaClassCategory
  items: JavaClassInfo[]
}

/**
 * 类列表 → 动态树分组：业务分组（按 BUSINESS_GROUP_ORDER，仅非空）+ 低优先分组。
 *
 * 未带 category 的行（旧数据 / runtime）按业务类处理，不会被误折叠。
 */
export function groupClassesForTree(classes: JavaClassInfo[]): {
  business: BusinessBucket[]
  lowLevel: LowLevelBucket[]
} {
  const businessMap = new Map<BusinessGroup, JavaClassInfo[]>()
  const lowMap = new Map<JavaClassCategory, JavaClassInfo[]>()
  for (const cls of classes) {
    const category = cls.category
    if (category && LOW_LEVEL_CATEGORY_ORDER.includes(category)) {
      const bucket = lowMap.get(category)
      if (bucket) bucket.push(cls)
      else lowMap.set(category, [cls])
      continue
    }
    const group = businessGroupOf(cls)
    const bucket = businessMap.get(group)
    if (bucket) bucket.push(cls)
    else businessMap.set(group, [cls])
  }
  const byName = (a: JavaClassInfo, b: JavaClassInfo): number =>
    a.simple_name.localeCompare(b.simple_name) || a.class_name.localeCompare(b.class_name)
  const business: BusinessBucket[] = []
  for (const group of BUSINESS_GROUP_ORDER) {
    const items = businessMap.get(group)
    if (!items || items.length === 0) continue
    business.push({ group, items: items.slice().sort(byName) })
  }
  const lowLevel: LowLevelBucket[] = []
  for (const category of LOW_LEVEL_CATEGORY_ORDER) {
    const items = lowMap.get(category)
    if (!items || items.length === 0) continue
    lowLevel.push({ category, items: items.slice().sort(byName) })
  }
  return { business, lowLevel }
}

/** 是否可执行：已连接且未被风险策略拦截。 */
export function methodExecutable(ref: Pick<MethodRef, 'risk'>, connected: boolean): boolean {
  return connected && ref.risk !== 'blocked'
}

/** 可执行性说明键（可执行 / 受限 / 未连接）。 */
export function methodExecutableKey(
  ref: Pick<MethodRef, 'risk'>,
  connected: boolean,
): string {
  if (!connected) return 'java4.notConnectedShort'
  if (ref.risk === 'blocked') return 'java4.blockedMethod'
  return 'java4.executable'
}
