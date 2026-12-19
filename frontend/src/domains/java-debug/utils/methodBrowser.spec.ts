import { describe, expect, it } from 'vitest'
import type { JavaAgentMethodInfo, JavaClassInfo, SavedJavaMethod } from '@/types/miyoApi.d'
import {
  BUSINESS_GROUP_ORDER,
  businessGroupOf,
  dedupeMethodRefs,
  groupClassesForTree,
  highlightParts,
  isMethodRef,
  matchClass,
  matchMethodRef,
  mergeMethodRefs,
  methodExecutable,
  methodExecutableKey,
  refFromAgent,
  refFromJava,
  refFromSaved,
  sanitizeStoredMethodRefs,
  termsOf,
  type MethodRef,
} from './methodBrowser'

function cls(
  name: string,
  category: JavaClassInfo['category'],
  role?: JavaClassInfo['role'],
  beanName: string | null = null,
): JavaClassInfo {
  const idx = name.lastIndexOf('.')
  return {
    class_name: name,
    package_name: idx >= 0 ? name.slice(0, idx) : '',
    simple_name: idx >= 0 ? name.slice(idx + 1) : name,
    method_count: -1,
    bean_name: beanName,
    category,
    role,
  }
}

const agentMethod = {
  method_id: 'com.shop.OrderService#createOrder(CreateOrderRequest,long)',
  class_name: 'com.shop.OrderService',
  declaring_class: 'com.shop.OrderService',
  method_name: 'createOrder',
  signature: 'Order createOrder(CreateOrderRequest, long)',
  params: [
    { name: 'req', type: 'com.shop.dto.CreateOrderRequest', generic: '', primitive: false },
    { name: 'userId', type: 'long', generic: '', primitive: true },
  ],
  param_types: ['com.shop.dto.CreateOrderRequest', 'long'],
  return_type: 'com.shop.Order',
  return_generic: '',
  static: false,
  visibility: 'public',
  synthetic: false,
  bridge: false,
  varargs: false,
  overloaded: true,
  risk: 'instance',
  risk_reason: null,
  annotations: [
    'org.springframework.web.bind.annotation.PostMapping',
    'org.springframework.transaction.annotation.Transactional',
  ],
} as JavaAgentMethodInfo

describe('methodBrowser 方法快照与去重', () => {
  it('agent 方法 → MethodRef（类信息 / 参数 / 注解透传）', () => {
    const ref = refFromAgent(agentMethod, cls('com.shop.OrderService', 'application', 'service', 'orderService'))
    expect(ref.key).toBe(agentMethod.method_id)
    expect(ref.packageName).toBe('com.shop')
    expect(ref.simpleClassName).toBe('OrderService')
    expect(ref.paramCount).toBe(2)
    expect(ref.paramTypes).toEqual(['com.shop.dto.CreateOrderRequest', 'long'])
    expect(ref.staticMethod).toBe(false)
    expect(ref.overloaded).toBe(true)
    expect(ref.risk).toBe('instance')
    expect(ref.annotations).toHaveLength(2)
    expect(ref.role).toBe('service')
    expect(ref.beanName).toBe('orderService')
  })

  it('缺少 cls 时从类名拆分包名与简名', () => {
    const ref = refFromAgent(agentMethod)
    expect(ref.packageName).toBe('com.shop')
    expect(ref.simpleClassName).toBe('OrderService')
  })

  it('v1 方法 → MethodRef', () => {
    const ref = refFromJava({
      method_id: 'com.a.C#add(long,long)',
      class_name: 'com.a.C',
      method_name: 'add',
      signature: 'static long add(long, long)',
      return_type: 'long',
      return_generic: '',
      params: [
        { name: 'a', type_name: 'long', generic_type: '', required: true },
        { name: 'b', type_name: 'long', generic_type: '', required: true },
      ],
      static_method: true,
      visibility: 'public',
      overloaded: false,
      declaring_class: 'com.a.C',
    })
    expect(ref.staticMethod).toBe(true)
    expect(ref.paramCount).toBe(2)
    expect(ref.annotations).toEqual([])
  })

  it('已保存方法 → MethodRef', () => {
    const saved = {
      id: 'm1',
      project_id: 'p1',
      name: '试算',
      description: '',
      sort_order: 0,
      class_name: 'com.a.PriceService',
      method_id: 'com.a.PriceService#quote(String,int)',
      method_name: 'quote',
      method_signature: 'PriceResult quote(String, int)',
      return_type: 'PriceResult',
      return_generic: '',
      static_method: false,
      params: [
        { name: 'sku', type_name: 'String', generic_type: '', required: false },
        { name: 'count', type_name: 'int', generic_type: '', required: true },
      ],
      param_types: ['String', 'int'],
      instance_kind: 'bean',
      bean_name: 'priceService',
      default_args: [],
      timeout_ms: null,
      target_mode: 'attach',
      target_hint: '',
      created_at: '',
      updated_at: '',
    } as SavedJavaMethod
    const ref = refFromSaved(saved)
    expect(ref.key).toBe(saved.method_id)
    expect(ref.simpleClassName).toBe('PriceService')
    expect(ref.paramCount).toBe(2)
    expect(ref.signature).toBe('PriceResult quote(String, int)')
  })

  it('按 method_id 去重，保留首次出现；合并最近使用截断上限', () => {
    const a = refFromAgent(agentMethod)
    const b = refFromAgent(agentMethod)
    expect(dedupeMethodRefs([a, b])).toHaveLength(1)
    const merged = mergeMethodRefs([b], [a, a], 1)
    expect(merged).toHaveLength(1)
  })

  it('持久化快照校验：过滤非法条目 / 补齐缺省字段 / 截断', () => {
    const valid = refFromAgent(agentMethod)
    const raw = [
      valid,
      { key: 'x' },
      { ...valid, key: 'k2', annotations: 'bad' },
      valid,
    ]
    const out = sanitizeStoredMethodRefs(raw, 10)
    expect(out).toHaveLength(2)
    expect(out[0].key).toBe(valid.key)
    expect(out[1].annotations).toEqual([])
    expect(isMethodRef({ key: '', className: 'a', methodId: 'm', methodName: 'n' })).toBe(false)
    expect(sanitizeStoredMethodRefs('bad', 10)).toEqual([])
    expect(sanitizeStoredMethodRefs(raw, 1)).toHaveLength(1)
  })
})

describe('methodBrowser 多字段搜索与高亮', () => {
  const ref = refFromAgent(
    agentMethod,
    cls('com.shop.OrderService', 'application', 'service'),
  )

  it('支持类名 / 方法名 / 包名 / 完整签名 / 参数类型 / 注解', () => {
    expect(matchMethodRef(ref, 'createOrder')).not.toBeNull()
    expect(matchMethodRef(ref, 'OrderService')).not.toBeNull()
    expect(matchMethodRef(ref, 'com.shop')).not.toBeNull()
    expect(matchMethodRef(ref, 'Order createOrder(CreateOrderRequest, long)')).not.toBeNull()
    expect(matchMethodRef(ref, 'CreateOrderRequest')).not.toBeNull()
    expect(matchMethodRef(ref, 'PostMapping')).not.toBeNull()
    expect(matchMethodRef(ref, 'Transactional')).not.toBeNull()
    expect(matchMethodRef(ref, 'notExistingTerm')).toBeNull()
  })

  it('多关键词 AND：全部命中才返回，并给出命中字段', () => {
    const hit = matchMethodRef(ref, 'order PostMapping')
    expect(hit).not.toBeNull()
    expect(hit?.fields.methodName).toBe(true)
    expect(hit?.fields.annotation).toBe(true)
    expect(matchMethodRef(ref, 'order missing')).toBeNull()
  })

  it('空查询命中全部且 0 分', () => {
    const hit = matchMethodRef(ref, '   ')
    expect(hit?.score).toBe(0)
  })

  it('方法名精确命中得分高于包名命中', () => {
    const exact = matchMethodRef(ref, 'createOrder')?.score ?? 0
    const pkg = matchMethodRef(ref, 'com.shop')?.score ?? 0
    expect(exact).toBeGreaterThan(pkg)
  })

  it('类级搜索匹配类名 / 包名 / 简名 / Bean 名', () => {
    const c = cls('com.shop.OrderService', 'application', 'service', 'orderService')
    expect(matchClass(c, 'OrderService')).toBe(true)
    expect(matchClass(c, 'com.shop')).toBe(true)
    expect(matchClass(c, 'orderService')).toBe(true)
    expect(matchClass(c, 'nope')).toBe(false)
    expect(matchClass(c, '')).toBe(true)
  })

  it('termsOf 拆分空白、小写、去重', () => {
    expect(termsOf('  Order   ORDER  post ')).toEqual(['order', 'post'])
  })

  it('高亮切分：大小写不敏感、多关键词、合并重叠', () => {
    const parts = highlightParts('createOrderMethod', 'order create')
    expect(parts.map((p) => p.text).join('')).toBe('createOrderMethod')
    expect(parts.filter((p) => p.hit).map((p) => p.text.toLowerCase())).toEqual([
      'createorder',
    ])
    expect(highlightParts('abc', 'zzz')).toEqual([{ text: 'abc', hit: false }])
    expect(highlightParts('', 'abc')).toEqual([])
    const overlap = highlightParts('foobar', 'foo oob')
    expect(overlap.filter((p) => p.hit).map((p) => p.text)).toEqual(['foob'])
  })
})

describe('methodBrowser 动态业务分组', () => {
  it('按 role 与类名 / 包名细化 Consumer / Mapper 等分组', () => {
    expect(businessGroupOf(cls('com.a.OrderController', 'application', 'controller'))).toBe('controller')
    expect(businessGroupOf(cls('com.a.OrderService', 'application', 'service'))).toBe('service')
    expect(businessGroupOf(cls('com.a.OrderConsumer', 'application', 'other'))).toBe('consumer')
    expect(businessGroupOf(cls('com.a.mq.PayListener', 'application', 'other'))).toBe('consumer')
    expect(businessGroupOf(cls('com.a.OrderMapper', 'application', 'repository'))).toBe('mapper')
    expect(businessGroupOf(cls('com.a.OrderDao', 'application', 'other'))).toBe('mapper')
    expect(businessGroupOf(cls('com.a.OrderRepository', 'application', 'repository'))).toBe('repository')
    expect(businessGroupOf(cls('com.a.OrderHelper', 'application', 'other'))).toBe('other')
  })

  it('只输出实际有类的分组（动态生成），顺序固定', () => {
    const tree = groupClassesForTree([
      cls('com.a.OrderService', 'application', 'service'),
      cls('com.a.OrderController', 'application', 'controller'),
      cls('io.netty.EventLoop', 'dependency'),
      cls('java.util.List', 'jdk_internal'),
      cls('com.a.Plain', undefined),
    ])
    expect(tree.business.map((b) => b.group)).toEqual(['controller', 'service', 'other'])
    expect(tree.lowLevel.map((b) => b.category)).toEqual(['dependency', 'jdk_internal'])
    expect(BUSINESS_GROUP_ORDER).toEqual([
      'controller',
      'service',
      'consumer',
      'repository',
      'mapper',
      'other',
    ])
  })

  it('分组内按简名排序', () => {
    const tree = groupClassesForTree([
      cls('com.a.ZuluService', 'application', 'service'),
      cls('com.a.AlphaService', 'application', 'service'),
    ])
    expect(tree.business[0].items.map((i) => i.simple_name)).toEqual(['AlphaService', 'ZuluService'])
  })

  it('可执行性：未连接或 blocked 不可执行', () => {
    const ref: Pick<MethodRef, 'risk'> = { risk: 'safe' }
    expect(methodExecutable(ref, true)).toBe(true)
    expect(methodExecutable(ref, false)).toBe(false)
    expect(methodExecutable({ risk: 'blocked' }, true)).toBe(false)
    expect(methodExecutableKey(ref, true)).toBe('java4.executable')
    expect(methodExecutableKey(ref, false)).toBe('java4.notConnectedShort')
    expect(methodExecutableKey({ risk: 'blocked' }, true)).toBe('java4.blockedMethod')
  })
})
