/**
 * 参数编辑纯函数单测（任务四）：类型解析 / 控件分类 / 模板生成 / 校验 /
 * JSON 错误定位 / 兼容方法 / 适配器示例。
 */
import { describe, expect, it } from 'vitest'
import {
  adapterExample,
  annotationHint,
  buildParamTemplate,
  coerceScalarInput,
  compatibleMethods,
  dateInputToValue,
  dateInputValue,
  formControlFor,
  formatArrayText,
  formatJsonText,
  formatValidationIssue,
  formValueText,
  inputTypeFor,
  isComplexParam,
  isInferredName,
  isRequiredParam,
  isSimpleKind,
  paramGroup,
  paramTypeInfo,
  parseArrayText,
  parseJsonWithLocation,
  parseType,
  parsedTypeText,
  shortTypeName,
  templateValueFor,
  validateParamValue,
  type ParamValidationIssue,
} from './paramEditor'
import type { JavaMethodInfo, JavaParamInfo, JavaTypeSchema } from '@/types/miyoApi.d'

function schema(overrides: Partial<JavaTypeSchema> = {}): JavaTypeSchema {
  return {
    name: 'com.example.Order',
    simple_name: 'Order',
    package_name: 'com.example',
    kind: 'pojo',
    third_party: false,
    runtime_context: false,
    constructible: true,
    has_no_arg_ctor: true,
    fields: [],
    enum_constants: [],
    constructors: [],
    adapter_ids: [],
    reason: '',
    ...overrides,
  }
}

function param(overrides: Partial<JavaParamInfo> = {}): JavaParamInfo {
  return {
    name: 'p',
    type_name: 'java.lang.String',
    generic_type: '',
    required: false,
    ...overrides,
  }
}

function method(id: string, paramTypes: string[]): JavaMethodInfo {
  return {
    method_id: id,
    class_name: 'com.example.C',
    method_name: id.split('#')[1]?.split('(')[0] ?? 'm',
    signature: `${id}`,
    return_type: 'void',
    return_generic: 'void',
    params: paramTypes.map((t, i) => ({
      name: `p${i}`,
      type_name: t,
      generic_type: '',
      required: false,
    })),
    static_method: true,
    visibility: 'public',
    overloaded: false,
    declaring_class: 'com.example.C',
  }
}

describe('parseType：类型解析', () => {
  it('泛型签名优先于擦除类型；嵌套泛型按顶层拆分', () => {
    const parsed = parseType('java.util.Map', 'java.util.Map<java.lang.String, java.util.List<com.example.Order>>')
    expect(parsed.raw).toBe('java.util.Map')
    expect(parsed.simple).toBe('Map')
    expect(parsed.args).toHaveLength(2)
    expect(parsed.args[0].raw).toBe('java.lang.String')
    expect(parsed.args[1].raw).toBe('java.util.List')
    expect(parsed.args[1].args[0].raw).toBe('com.example.Order')
    expect(parsedTypeText(parsed)).toBe(
      'java.util.Map<java.lang.String, java.util.List<com.example.Order>>',
    )
  })

  it('数组维度与通配符', () => {
    const arr = parseType('java.lang.String[][]')
    expect(arr.arrayDepth).toBe(2)
    expect(arr.raw).toBe('java.lang.String')
    expect(parseType('? extends com.example.Order').raw).toBe('com.example.Order')
    expect(parseType('? super java.lang.String').raw).toBe('java.lang.String')
    expect(parseType('?').raw).toBe('java.lang.Object')
    expect(parseType('').raw).toBe('java.lang.Object')
  })

  it('短类型名与带数组的泛型实参', () => {
    const parsed = parseType('java.util.List<java.lang.String[]>')
    expect(parsed.args[0].raw).toBe('java.lang.String')
    expect(parsed.args[0].arrayDepth).toBe(1)
    expect(parsedTypeText(parsed)).toBe('java.util.List<java.lang.String[]>')
  })
})

describe('paramTypeInfo：类别与分组', () => {
  it('标量 / 日期 / 集合 / Map / 数组', () => {
    expect(paramTypeInfo('java.lang.String').kind).toBe('string')
    expect(paramTypeInfo('char').kind).toBe('char')
    expect(paramTypeInfo('boolean').kind).toBe('boolean')
    expect(paramTypeInfo('long').kind).toBe('integer')
    expect(paramTypeInfo('java.math.BigDecimal').kind).toBe('decimal')
    expect(paramTypeInfo('java.util.Date').kind).toBe('date')
    expect(paramTypeInfo('java.time.LocalDateTime').kind).toBe('date')
    expect(paramTypeInfo('java.sql.Timestamp').kind).toBe('date')
    expect(paramTypeInfo('java.time.ZoneId').kind).toBe('object')
    expect(paramTypeInfo('java.util.List', 'java.util.List<java.lang.String>')).toMatchObject({
      kind: 'list',
      element: { raw: 'java.lang.String' },
    })
    expect(paramTypeInfo('java.util.Set', 'java.util.Set<java.lang.Integer>').kind).toBe('set')
    expect(paramTypeInfo('java.util.Map', 'java.util.Map<java.lang.String, java.lang.Integer>')).toMatchObject({
      kind: 'map',
      element: { raw: 'java.lang.Integer' },
    })
    expect(paramTypeInfo('java.lang.String[]')).toMatchObject({
      kind: 'array',
      element: { raw: 'java.lang.String', arrayDepth: 0 },
    })
  })

  it('schema 驱动的分类：enum / pojo / no_ctor / interface / abstract / framework', () => {
    const schemas: Record<string, JavaTypeSchema> = {
      'com.example.Status': schema({ name: 'com.example.Status', kind: 'enum', enum_constants: ['NEW', 'PAID'] }),
      'com.example.Order': schema(),
      'com.example.NoDefault': schema({
        name: 'com.example.NoDefault',
        constructible: false,
        has_no_arg_ctor: false,
      }),
      'com.example.Greeter': schema({ name: 'com.example.Greeter', kind: 'interface', constructible: false }),
      'com.example.Base': schema({ name: 'com.example.Base', kind: 'abstract', constructible: false }),
      'org.apache.kafka.clients.consumer.ConsumerRecord': schema({
        name: 'org.apache.kafka.clients.consumer.ConsumerRecord',
        kind: 'framework',
        third_party: true,
        runtime_context: true,
        constructible: false,
        adapter_ids: ['kafka_consumer_record'],
      }),
    }
    expect(paramTypeInfo('com.example.Status', '', schemas).kind).toBe('enum')
    expect(paramTypeInfo('com.example.Order', '', schemas).kind).toBe('pojo')
    expect(paramTypeInfo('com.example.NoDefault', '', schemas).kind).toBe('no_ctor')
    expect(paramTypeInfo('com.example.Greeter', '', schemas).kind).toBe('interface')
    expect(paramTypeInfo('com.example.Base', '', schemas).kind).toBe('abstract')
    const kafka = paramTypeInfo('org.apache.kafka.clients.consumer.ConsumerRecord', '', schemas)
    expect(kafka.kind).toBe('framework')
    expect(kafka.schema?.adapter_ids).toEqual(['kafka_consumer_record'])
    // 无 schema 时未知 DTO 归为 object
    expect(paramTypeInfo('com.example.Unknown').kind).toBe('object')
  })

  it('isSimpleKind / isComplexParam / paramGroup', () => {
    expect(isSimpleKind('enum')).toBe(true)
    expect(isSimpleKind('pojo')).toBe(false)
    expect(isComplexParam(param({ type_name: 'java.lang.String' }))).toBe(false)
    expect(isComplexParam(param({ type_name: 'com.example.Order' }))).toBe(true)
    // 基本类型数组走逗号分隔控件；对象数组仍为复杂参数
    expect(isComplexParam(param({ type_name: 'java.lang.String[]' }))).toBe(false)
    expect(isComplexParam(param({ type_name: 'com.example.Order[]' }))).toBe(true)
    expect(paramGroup('integer')).toBe('scalar')
    expect(paramGroup('enum')).toBe('enum')
    expect(paramGroup('list')).toBe('collection')
    expect(paramGroup('map')).toBe('map')
    expect(paramGroup('pojo')).toBe('object')
    expect(paramGroup('framework')).toBe('special')
    expect(paramGroup('interface')).toBe('special')
  })
})

describe('参数名来源 / 必填 / 说明', () => {
  it('isInferredName：显式标记优先，否则按 argN 形态兜底', () => {
    expect(isInferredName(param({ name: 'arg0', inferred_name: false }))).toBe(false)
    expect(isInferredName(param({ name: 'user', inferred_name: true }))).toBe(true)
    expect(isInferredName(param({ name: 'arg12' }))).toBe(true)
    expect(isInferredName(param({ name: 'user' }))).toBe(false)
  })

  it('isRequiredParam：基本类型或非空注解', () => {
    expect(isRequiredParam(param({ required: true }))).toBe(true)
    expect(isRequiredParam(param({ required: false }))).toBe(false)
    expect(
      isRequiredParam(param({ annotations: ['javax.validation.constraints.NotNull'] })),
    ).toBe(true)
    expect(
      isRequiredParam(param({ annotations: ['org.jetbrains.annotations.NotNull', 'Deprecated'] })),
    ).toBe(true)
    expect(isRequiredParam(param({ annotations: ['java.lang.Deprecated'] }))).toBe(false)
  })

  it('annotationHint：剥包名、过滤 Deprecated', () => {
    expect(
      annotationHint(['javax.validation.constraints.Size', 'org.springframework.web.bind.annotation.RequestParam', 'java.lang.Deprecated']),
    ).toBe('@Size @RequestParam')
    expect(annotationHint(undefined)).toBe('')
  })
})

describe('模板生成', () => {
  const schemas: Record<string, JavaTypeSchema> = {
    'com.example.Status': schema({
      name: 'com.example.Status',
      simple_name: 'Status',
      kind: 'enum',
      enum_constants: ['NEW', 'PAID'],
      constructible: false,
      has_no_arg_ctor: false,
    }),
    'com.example.Address': schema({
      name: 'com.example.Address',
      simple_name: 'Address',
      fields: [
        { name: 'city', type: 'java.lang.String', generic: '', primitive: false },
        { name: 'zip', type: 'int', generic: '', primitive: true },
      ],
    }),
    'com.example.Order': schema({
      fields: [
        { name: 'id', type: 'java.lang.String', generic: '', primitive: false },
        { name: 'amount', type: 'long', generic: '', primitive: true },
        { name: 'urgent', type: 'boolean', generic: '', primitive: true },
        { name: 'status', type: 'com.example.Status', generic: '', primitive: false },
        { name: 'address', type: 'com.example.Address', generic: '', primitive: false },
        { name: 'tags', type: 'java.util.List', generic: 'java.util.List<java.lang.String>', primitive: false },
        { name: 'counts', type: 'java.util.Map', generic: 'java.util.Map<java.lang.String, java.lang.Integer>', primitive: false },
      ],
    }),
    'com.example.NoDefault': schema({
      name: 'com.example.NoDefault',
      simple_name: 'NoDefault',
      constructible: false,
      has_no_arg_ctor: false,
      reason: '没有无参构造',
    }),
    'com.example.Greeter': schema({
      name: 'com.example.Greeter',
      simple_name: 'Greeter',
      kind: 'interface',
      constructible: false,
    }),
    'com.example.Node': schema({
      name: 'com.example.Node',
      simple_name: 'Node',
      fields: [
        { name: 'name', type: 'java.lang.String', generic: '', primitive: false },
        { name: 'next', type: 'com.example.Node', generic: '', primitive: false },
      ],
    }),
  }

  it('标量 / 枚举 / 容器默认值', () => {
    expect(templateValueFor('java.lang.String')).toBe('')
    expect(templateValueFor('int')).toBe(0)
    expect(templateValueFor('java.math.BigDecimal')).toBe(0)
    expect(templateValueFor('boolean')).toBe(false)
    expect(templateValueFor('java.util.Date')).toBeNull()
    expect(templateValueFor('com.example.Status', '', schemas)).toBe('NEW')
    expect(templateValueFor('java.util.List', 'java.util.List<java.lang.String>', schemas)).toEqual([])
    expect(templateValueFor('java.util.Map', 'java.util.Map<java.lang.String, java.lang.Integer>', schemas)).toEqual({})
    expect(templateValueFor('java.lang.String[]')).toEqual([])
  })

  it('POJO 递归字段；循环引用回退 null；特殊类型回退 null', () => {
    expect(templateValueFor('com.example.Order', '', schemas)).toEqual({
      id: '',
      amount: 0,
      urgent: false,
      status: 'NEW',
      address: { city: '', zip: 0 },
      tags: [],
      counts: {},
    })
    // Node.next 指向自身：seen 命中后返回 null（不会无限递归）
    expect(templateValueFor('com.example.Node', '', schemas)).toEqual({ name: '', next: null })
    expect(templateValueFor('com.example.NoDefault', '', schemas)).toBeNull()
    expect(templateValueFor('com.example.Greeter', '', schemas)).toBeNull()
    expect(templateValueFor('com.example.Unknown')).toBeNull()
  })

  it('深度上限：超过 4 层返回 null', () => {
    expect(templateValueFor('java.lang.String', '', schemas, 4)).toBe('')
    expect(templateValueFor('java.lang.String', '', schemas, 5)).toBeNull()
  })

  it('buildParamTemplate 按参数顺序生成模板', () => {
    const m = method('C#m(String,int,Status)', [
      'java.lang.String',
      'int',
      'com.example.Status',
    ])
    expect(buildParamTemplate(m, schemas)).toEqual(['', 0, 'NEW'])
    expect(buildParamTemplate(null)).toEqual([])
  })
})

describe('表单控件辅助', () => {
  it('formControlFor / inputTypeFor / formValueText', () => {
    expect(formControlFor('boolean')).toBe('checkbox')
    expect(formControlFor('integer')).toBe('number')
    expect(formControlFor('decimal')).toBe('number')
    expect(formControlFor('enum')).toBe('enum')
    expect(formControlFor('date')).toBe('date')
    expect(formControlFor('array')).toBe('array')
    expect(formControlFor('string')).toBe('text')
    expect(formControlFor('pojo')).toBe('json')
    expect(inputTypeFor('date')).toBe('datetime-local')
    expect(inputTypeFor('integer')).toBe('number')
    expect(inputTypeFor('boolean')).toBe('checkbox')
    expect(inputTypeFor('string')).toBe('text')
    expect(formValueText(null)).toBe('')
    expect(formValueText('abc')).toBe('abc')
    expect(formValueText(12)).toBe('12')
    expect(formValueText(true)).toBe('true')
    expect(formValueText({})).toBe('')
  })

  it('coerceScalarInput：数字非法保留原文本由校验拦截', () => {
    expect(coerceScalarInput('integer', '12')).toBe(12)
    expect(coerceScalarInput('integer', 'abc')).toBe('abc')
    expect(coerceScalarInput('integer', '')).toBeNull()
    expect(coerceScalarInput('decimal', '1.5')).toBe(1.5)
    expect(coerceScalarInput('boolean', 'true')).toBe(true)
    expect(coerceScalarInput('boolean', 'false')).toBe(false)
    expect(coerceScalarInput('string', 'x')).toBe('x')
  })

  it('formatArrayText / parseArrayText', () => {
    expect(formatArrayText(['a', 'b'], 'string')).toBe('a, b')
    expect(formatArrayText([1, 2], 'integer')).toBe('1, 2')
    expect(formatArrayText([{ a: 1 }], 'object')).toBe('[{"a":1}]')
    expect(formatArrayText(null, 'string')).toBe('')
    expect(parseArrayText('', 'string')).toEqual([])
    expect(parseArrayText('a, b, ', 'string')).toEqual(['a', 'b'])
    expect(parseArrayText('1, 2', 'integer')).toEqual([1, 2])
    expect(parseArrayText('1, x', 'integer')).toBeNull()
    expect(parseArrayText('true, 0', 'boolean')).toEqual([true, false])
    expect(parseArrayText('yes', 'boolean')).toBeNull()
    expect(parseArrayText('[{"a":1}]', 'object')).toEqual([{ a: 1 }])
    expect(parseArrayText('{"a":1}', 'object')).toBeNull()
  })

  it('dateInputValue / dateInputToValue', () => {
    expect(dateInputValue('2026-12-15T10:30:00')).toBe('2026-12-15T10:30:00')
    expect(dateInputValue('2026-12-15 10:30')).toBe('2026-12-15T10:30:00')
    expect(dateInputValue('2026-12-15')).toBe('2026-12-15T00:00:00')
    expect(dateInputValue('')).toBe('')
    expect(dateInputValue('not-a-date')).toBe('')
    const fromNumber = dateInputValue(Date.UTC(2026, 11, 15, 10, 30, 0))
    expect(fromNumber).toMatch(/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}$/)
    expect(dateInputToValue('')).toBeNull()
    expect(dateInputToValue('2026-12-15T10:30:00')).toBe('2026-12-15T10:30:00')
  })
})

describe('validateParamValue：参数校验', () => {
  const schemas: Record<string, JavaTypeSchema> = {
    'com.example.Status': schema({
      name: 'com.example.Status',
      kind: 'enum',
      enum_constants: ['NEW', 'PAID'],
    }),
    'com.example.Order': schema({
      fields: [{ name: 'id', type: 'java.lang.String', generic: '', primitive: false }],
    }),
    'com.example.Greeter': schema({
      name: 'com.example.Greeter',
      kind: 'interface',
      constructible: false,
    }),
  }

  it('基本类型 null 校验：基本类型不可为 null，引用类型可为 null', () => {
    expect(validateParamValue(param({ type_name: 'int' }), null)).toEqual({
      key: 'java4.errNullPrimitive',
    })
    expect(validateParamValue(param({ type_name: 'boolean' }), null)).toEqual({
      key: 'java4.errNullPrimitive',
    })
    expect(validateParamValue(param({ type_name: 'java.lang.Integer' }), null)).toBeNull()
    expect(validateParamValue(param({ type_name: 'java.lang.String' }), null)).toBeNull()
  })

  it('标量类型校验', () => {
    expect(validateParamValue(param({ type_name: 'java.lang.String' }), 1)).toEqual({
      key: 'java4.errString',
    })
    expect(validateParamValue(param({ type_name: 'java.lang.String' }), 'ok')).toBeNull()
    expect(validateParamValue(param({ type_name: 'char' }), '')).toEqual({ key: 'java4.errChar' })
    expect(validateParamValue(param({ type_name: 'char' }), 'ab')).toEqual({ key: 'java4.errChar' })
    expect(validateParamValue(param({ type_name: 'char' }), 'a')).toBeNull()
    expect(validateParamValue(param({ type_name: 'boolean' }), 'true')).toEqual({
      key: 'java4.errBoolean',
    })
    expect(validateParamValue(param({ type_name: 'boolean' }), true)).toBeNull()
    expect(validateParamValue(param({ type_name: 'int' }), 1.5)).toEqual({ key: 'java4.errInteger' })
    expect(validateParamValue(param({ type_name: 'int' }), '12')).toBeNull()
    expect(validateParamValue(param({ type_name: 'int' }), '1.5')).toEqual({ key: 'java4.errInteger' })
    expect(validateParamValue(param({ type_name: 'int' }), 'abc')).toEqual({ key: 'java4.errInteger' })
    expect(validateParamValue(param({ type_name: 'double' }), 1.5)).toBeNull()
    expect(validateParamValue(param({ type_name: 'double' }), '2.5')).toBeNull()
    expect(validateParamValue(param({ type_name: 'double' }), 'x')).toEqual({ key: 'java4.errNumber' })
  })

  it('枚举：非法常量报错并列出可选常量；缺 schema 常量表时放行字符串', () => {
    const status = param({ type_name: 'com.example.Status' })
    expect(validateParamValue(status, 'PAID', schemas)).toBeNull()
    expect(validateParamValue(status, 'UNKNOWN', schemas)).toEqual({
      key: 'java4.errEnum',
      params: { value: 'UNKNOWN', allowed: 'NEW, PAID' },
    })
    expect(validateParamValue(status, 1, schemas)).toEqual({ key: 'java4.errEnumType' })
    const bare = param({ type_name: 'com.example.BareEnum' })
    const bareSchemas = {
      'com.example.BareEnum': schema({ name: 'com.example.BareEnum', kind: 'enum', enum_constants: [] }),
    }
    expect(validateParamValue(bare, 'ANY', bareSchemas)).toBeNull()
  })

  it('日期：毫秒 / ISO / 纯日期通过，非法字符串报错', () => {
    const date = param({ type_name: 'java.util.Date' })
    expect(validateParamValue(date, 1700000000000)).toBeNull()
    expect(validateParamValue(date, '1700000000000')).toBeNull()
    expect(validateParamValue(date, '2026-12-15')).toBeNull()
    expect(validateParamValue(date, '2026-12-15T10:30:00')).toBeNull()
    expect(validateParamValue(date, '2026-12-15 10:30:00')).toBeNull()
    expect(validateParamValue(date, '2026-12-15T10:30:00Z')).toBeNull()
    expect(validateParamValue(date, '2026-12-15T10:30:00+08:00')).toBeNull()
    expect(validateParamValue(date, '')).toBeNull()
    expect(validateParamValue(date, 'tomorrow')).toEqual({ key: 'java4.errDate' })
    expect(validateParamValue(date, {})).toEqual({ key: 'java4.errDate' })
  })

  it('数组 / 集合：形状 + 元素递归错误带下标', () => {
    const ints = param({ type_name: 'int[]' })
    expect(validateParamValue(ints, [1, 2])).toBeNull()
    expect(validateParamValue(ints, 'not-array')).toEqual({ key: 'java4.errArray' })
    expect(validateParamValue(ints, [1, 'x'])).toEqual({
      key: 'java4.errContainerItem',
      child: { index: 2, issue: { key: 'java4.errInteger' } },
    })
    const list = param({
      type_name: 'java.util.List',
      generic_type: 'java.util.List<java.lang.String>',
    })
    expect(validateParamValue(list, ['a'])).toBeNull()
    expect(validateParamValue(list, [1])).toEqual({
      key: 'java4.errContainerItem',
      child: { index: 1, issue: { key: 'java4.errString' } },
    })
    const chars = param({ type_name: 'char[]' })
    expect(validateParamValue(chars, [''])).toEqual({
      key: 'java4.errContainerItem',
      child: { index: 1, issue: { key: 'java4.errChar' } },
    })
  })

  it('Map：形状 + 值递归错误带键名', () => {
    const map = param({
      type_name: 'java.util.Map',
      generic_type: 'java.util.Map<java.lang.String, java.lang.Integer>',
    })
    expect(validateParamValue(map, { a: 1 })).toBeNull()
    expect(validateParamValue(map, [])).toEqual({ key: 'java4.errMap' })
    expect(validateParamValue(map, { a: 'x' })).toEqual({
      key: 'java4.errContainerKey',
      child: { index: 'a', issue: { key: 'java4.errInteger' } },
    })
    const rawMap = param({ type_name: 'java.util.Map' })
    expect(validateParamValue(rawMap, { any: 'thing' })).toBeNull()
  })

  it('对象 / 接口 / 泛型类型变量', () => {
    expect(validateParamValue(param({ type_name: 'com.example.Order' }), {}, schemas)).toBeNull()
    expect(validateParamValue(param({ type_name: 'com.example.Order' }), [], schemas)).toEqual({
      key: 'java4.errObject',
    })
    expect(validateParamValue(param({ type_name: 'com.example.Greeter' }), { __mock: true }, schemas)).toBeNull()
    // 泛型类型变量 T：擦除后不校验
    expect(
      validateParamValue(param({ type_name: 'java.lang.Object', generic_type: 'T' }), 123),
    ).toBeNull()
  })

  it('formatValidationIssue 展开嵌套子项', () => {
    const translate = (key: string, params?: Record<string, string | number>) =>
      params ? `${key}:${JSON.stringify(params)}` : key
    const issue: ParamValidationIssue = {
      key: 'java4.errContainerItem',
      child: { index: 2, issue: { key: 'java4.errInteger' } },
    }
    expect(formatValidationIssue(issue, translate)).toBe(
      'java4.errContainerItem:{"index":"2","detail":"java4.errInteger"}',
    )
    expect(
      formatValidationIssue(
        { key: 'java4.errEnum', params: { value: 'X', allowed: 'A, B' } },
        translate,
      ),
    ).toBe('java4.errEnum:{"value":"X","allowed":"A, B"}')
  })
})

describe('JSON 错误定位与格式化', () => {
  it('合法 JSON 返回解析值', () => {
    const ok = parseJsonWithLocation('["u1", 10]')
    expect(ok.ok).toBe(true)
    if (ok.ok) expect(ok.value).toEqual(['u1', 10])
  })

  it('非法 JSON 给出消息与行列定位', () => {
    const bad = parseJsonWithLocation('[\n  "a",\n  bad\n]')
    expect(bad.ok).toBe(false)
    if (!bad.ok) {
      expect(bad.issue.message.length).toBeGreaterThan(0)
      expect(bad.issue.line).toBe(3)
      expect(bad.issue.column).toBe(3)
      expect(bad.issue.message).not.toContain('position')
      expect(bad.issue.message).not.toMatch(/line \d+ column \d+/)
    }
    const single = parseJsonWithLocation('{bad')
    expect(single.ok).toBe(false)
    if (!single.ok) {
      expect(single.issue.line).toBe(1)
      expect(single.issue.column).toBe(2)
      expect(single.issue.message).not.toContain('is not valid JSON')
    }
    // 不完整 JSON（Unexpected end of JSON input）也能定位到输入末尾
    const truncated = parseJsonWithLocation('[1,')
    expect(truncated.ok).toBe(false)
    if (!truncated.ok) {
      expect(truncated.issue.line).toBe(1)
      expect(truncated.issue.column).toBe(4)
    }
    // 其它语法错误：多余逗号 / 非法字面量
    const trailingComma = parseJsonWithLocation('[1,]')
    expect(trailingComma.ok).toBe(false)
    if (!trailingComma.ok) {
      expect(trailingComma.issue.line).toBe(1)
      expect(trailingComma.issue.column).toBe(4)
    }
    const badLiteral = parseJsonWithLocation('{"a": tru}')
    expect(badLiteral.ok).toBe(false)
    if (!badLiteral.ok) {
      expect(badLiteral.issue.line).toBe(1)
      expect(badLiteral.issue.column).toBe(7)
    }
  })

  it('formatJsonText：合法格式化 / 非法透传 issue', () => {
    const ok = formatJsonText('{"a":1,"b":[2,3]}')
    expect(ok).toEqual({ ok: true, text: '{\n  "a": 1,\n  "b": [\n    2,\n    3\n  ]\n}' })
    const bad = formatJsonText('[1,')
    expect(bad.ok).toBe(false)
  })
})

describe('兼容方法与适配器示例', () => {
  const current = method('C#deposit(String,long)', ['java.lang.String', 'long'])
  const sameTypes = method('C#withdraw(String,long)', ['java.lang.String', 'long'])
  const diffTypes = method('C#deposit(String,int)', ['java.lang.String', 'int'])
  const diffCount = method('C#deposit(String)', ['java.lang.String'])

  it('compatibleMethods 只返回参数类型完全一致的其他方法', () => {
    const result = compatibleMethods(current, [current, sameTypes, diffTypes, diffCount])
    expect(result.map((m) => m.method_id)).toEqual(['C#withdraw(String,long)'])
    expect(compatibleMethods(null, [sameTypes])).toEqual([])
  })

  it('compatibleMethods 上限 20 条', () => {
    const many = Array.from({ length: 25 }, (_, i) =>
      method(`C#m${i}(String,long)`, ['java.lang.String', 'long']),
    )
    expect(compatibleMethods(current, many)).toHaveLength(20)
  })

  it('adapterExample 覆盖已知适配器，未知返回空对象', () => {
    expect(adapterExample('kafka_consumer_record')).toMatchObject({ topic: 'my-topic', partition: 0 })
    expect(adapterExample('kafka_acknowledgment')).toEqual({})
    expect(adapterExample('servlet_request')).toMatchObject({ method: 'POST', uri: '/api/demo' })
    expect(adapterExample('servlet_response')).toMatchObject({ status: 200 })
    expect(adapterExample('servlet_session')).toMatchObject({ id: 'miyo-mock-session' })
    expect(adapterExample('spring_message')).toMatchObject({ payload: {} })
    expect(adapterExample('interface_mock')).toMatchObject({ __mock: true })
    expect(adapterExample('unknown_adapter')).toEqual({})
  })

  it('shortTypeName 剥包名保留泛型', () => {
    expect(shortTypeName('java.util.List<com.example.Order>')).toBe('List<com.example.Order>')
    expect(shortTypeName('com.example.Order[]')).toBe('Order[]')
    expect(shortTypeName(null)).toBe('')
  })
})
