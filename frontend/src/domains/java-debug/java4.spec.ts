/**
 * 任务四 UI 单测：参数编辑器三模式（表单 / JSON / 对象构造）、参数分组与信息、
 * 按类型控件、校验拦截、JSON 工具栏、模板与恢复弹窗、递归对象构造编辑器。
 */
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { defineComponent, h, nextTick } from 'vue'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import JavaMethodPanel from '@/domains/java-debug/components/JavaMethodPanel.vue'
import JavaObjectEditor from '@/domains/java-debug/components/JavaObjectEditor.vue'
import SegmentedControl from '@/components/ui/SegmentedControl.vue'
import { useLocaleStore } from '@/stores/locale'
import type {
  JavaInvocationRecord,
  JavaMethodInfo,
  JavaTypeSchema,
} from '@/types/miyoApi.d'

vi.mock('@/composables/useToast.ts', () => ({
  useToast: () => ({
    success: vi.fn(),
    error: vi.fn(),
    info: vi.fn(),
    warning: vi.fn(),
    toast: vi.fn(),
  }),
}))

const ModalStub = defineComponent({
  props: { open: Boolean },
  setup(props, { slots }) {
    return () => (props.open ? h('div', { 'data-testid': 'modal-stub' }, slots.default?.()) : null)
  },
})

const JsonEditorStub = defineComponent({
  props: { modelValue: { type: String, default: '' } },
  emits: ['update:modelValue'],
  setup(props, { emit }) {
    return () =>
      h('textarea', {
        'data-testid': 'json-editor-stub',
        value: props.modelValue,
        onInput: (e: Event) => emit('update:modelValue', (e.target as HTMLTextAreaElement).value),
      })
  },
})

beforeEach(() => {
  setActivePinia(createPinia())
  useLocaleStore().setMode('zh')
})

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

const schemas: Record<string, JavaTypeSchema> = {
  'com.example.Order': schema({
    fields: [
      { name: 'id', type: 'java.lang.String', generic: '', primitive: false },
      { name: 'amount', type: 'long', generic: '', primitive: true },
      { name: 'address', type: 'com.example.Address', generic: '', primitive: false },
    ],
  }),
  'com.example.Address': schema({
    name: 'com.example.Address',
    simple_name: 'Address',
    fields: [{ name: 'city', type: 'java.lang.String', generic: '', primitive: false }],
  }),
  'com.example.Status': schema({
    name: 'com.example.Status',
    simple_name: 'Status',
    kind: 'enum',
    enum_constants: ['NEW', 'PAID', 'CANCELLED'],
    constructible: false,
    has_no_arg_ctor: false,
  }),
  'com.example.Greeter': schema({
    name: 'com.example.Greeter',
    simple_name: 'Greeter',
    kind: 'interface',
    constructible: false,
    has_no_arg_ctor: false,
    adapter_ids: ['interface_mock'],
    reason: '接口类型需要 Mock 或参数适配器',
  }),
  'com.example.NoDefault': schema({
    name: 'com.example.NoDefault',
    simple_name: 'NoDefault',
    constructible: false,
    has_no_arg_ctor: false,
    reason: '缺少无参构造函数，请使用参数适配器',
  }),
  'org.apache.kafka.clients.consumer.ConsumerRecord': schema({
    name: 'org.apache.kafka.clients.consumer.ConsumerRecord',
    simple_name: 'ConsumerRecord',
    package_name: 'org.apache.kafka.clients.consumer',
    kind: 'framework',
    third_party: true,
    runtime_context: true,
    constructible: false,
    has_no_arg_ctor: false,
    adapter_ids: ['kafka_consumer_record'],
    reason: '第三方框架对象依赖运行时上下文',
  }),
}

const richMethod: JavaMethodInfo = {
  method_id: 'com.example.OrderService#create(String,long,boolean,Status,Date,List,String[],Map,Order,Greeter)',
  class_name: 'com.example.OrderService',
  method_name: 'create',
  signature: 'public void create(String user, long arg1, boolean flag, Status status, Date when, List<String> tags, String[] ids, Map<String,Integer> extra, Order order, Greeter greeter)',
  return_type: 'void',
  return_generic: 'void',
  params: [
    {
      name: 'user',
      type_name: 'java.lang.String',
      generic_type: '',
      required: false,
      annotations: ['javax.validation.constraints.NotNull'],
    },
    {
      name: 'arg1',
      type_name: 'long',
      generic_type: '',
      required: true,
      inferred_name: true,
    },
    { name: 'flag', type_name: 'boolean', generic_type: '', required: true },
    { name: 'status', type_name: 'com.example.Status', generic_type: '', required: false },
    { name: 'when', type_name: 'java.util.Date', generic_type: '', required: false },
    {
      name: 'tags',
      type_name: 'java.util.List',
      generic_type: 'java.util.List<java.lang.String>',
      required: false,
    },
    { name: 'ids', type_name: 'java.lang.String[]', generic_type: '', required: false },
    {
      name: 'extra',
      type_name: 'java.util.Map',
      generic_type: 'java.util.Map<java.lang.String, java.lang.Integer>',
      required: false,
    },
    { name: 'order', type_name: 'com.example.Order', generic_type: '', required: false },
    { name: 'greeter', type_name: 'com.example.Greeter', generic_type: '', required: false },
  ],
  static_method: true,
  visibility: 'public',
  overloaded: false,
  declaring_class: 'com.example.OrderService',
}

const richArgs = [
  'u1',
  10,
  true,
  'NEW',
  '2026-12-15T10:00:00',
  ['a'],
  ['x'],
  { k: 1 },
  { id: 'o1', amount: 5, address: { city: 'SH' } },
  { __mock: true },
]

const pairMethod: JavaMethodInfo = {
  method_id: 'com.example.C#pair(String,int)',
  class_name: 'com.example.C',
  method_name: 'pair',
  signature: 'static void pair(String a, int b)',
  return_type: 'void',
  return_generic: 'void',
  params: [
    { name: 'a', type_name: 'java.lang.String', generic_type: '', required: false },
    { name: 'b', type_name: 'int', generic_type: '', required: true },
  ],
  static_method: true,
  visibility: 'public',
  overloaded: false,
  declaring_class: 'com.example.C',
}

function mountPanel(overrides: Record<string, unknown> = {}) {
  return mount(JavaMethodPanel, {
    props: {
      className: 'com.example.OrderService',
      methods: [richMethod, pairMethod],
      loading: false,
      activeMethodId: richMethod.method_id,
      argsJson: JSON.stringify(richArgs, null, 2),
      editMode: 'form',
      invoking: false,
      hasConnection: true,
      hasTemplate: false,
      attachMode: true,
      schemas,
      ...overrides,
    },
    global: {
      stubs: {
        Modal: ModalStub,
        JsonCodeMirror: JsonEditorStub,
      },
    },
  })
}

function lastArgs(wrapper: ReturnType<typeof mountPanel>): unknown[] {
  const raw = wrapper.emitted('update:argsJson')?.at(-1)?.[0] as string
  return JSON.parse(raw) as unknown[]
}

describe('JavaMethodPanel 任务四：参数信息 / 分组 / 控件', () => {
  it('按类型分组并展示真实/推断参数名、来源、说明与必填标记', () => {
    const wrapper = mountPanel()
    for (const group of ['scalar', 'enum', 'collection', 'map', 'object', 'special']) {
      expect(wrapper.find(`[data-testid="java-param-group-${group}"]`).exists()).toBe(true)
    }
    // 真实参数名 vs 推断名
    expect(wrapper.find('[data-testid="java-param-inferred-0"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="java-param-source-0"]').text()).toContain('真实参数名')
    expect(wrapper.find('[data-testid="java-param-inferred-1"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="java-param-source-1"]').text()).toContain('推断名（非真实参数名）')
    // 参数说明：注解来源 / 字节码不可用
    expect(wrapper.find('[data-testid="java-param-desc-0"]').text()).toContain('@NotNull')
    expect(wrapper.find('[data-testid="java-param-desc-1"]').text()).toContain('不可用')
    // 必填：基本类型 + 非空注解（@NotNull）
    expect(wrapper.find('[data-testid="java-param-0"] .jmp-param-req').exists()).toBe(true)
    expect(wrapper.find('[data-testid="java-param-1"] .jmp-param-req').exists()).toBe(true)
    // 按类型控件
    const userInput = wrapper.find('[data-testid="java-param-input-0"]')
    expect((userInput.element as HTMLInputElement).value).toBe('u1')
    const numInput = wrapper.find('[data-testid="java-param-input-1"]')
    expect(numInput.attributes('type')).toBe('number')
    expect((numInput.element as HTMLInputElement).value).toBe('10')
    expect(
      (wrapper.find('[data-testid="java-param-bool-2"]').element as HTMLInputElement).checked,
    ).toBe(true)
    const enumSelect = wrapper.find('[data-testid="java-param-enum-3"]')
    expect(enumSelect.exists()).toBe(true)
    expect(enumSelect.text()).toContain('PAID')
    const dateInput = wrapper.find('[data-testid="java-param-date-4"]')
    expect(dateInput.attributes('type')).toBe('datetime-local')
    // datetime-local 在无秒输入时按浏览器规范归一为分钟精度
    expect((dateInput.element as HTMLInputElement).value).toBe('2026-12-15T10:00')
    // 基本数组文本化
    expect(
      (wrapper.find('[data-testid="java-param-array-6"]').element as HTMLInputElement).value,
    ).toBe('x')
    // 复杂类型：内联 JSON + 展开 + 对象构造入口 + 折叠按钮
    expect(wrapper.find('[data-testid="java-param-inline-8"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="java-param-json-8"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="java-param-to-object-8"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="java-param-collapse-8"]').exists()).toBe(true)
    // 合法参数不显示错误、可执行
    expect(wrapper.find('[data-testid="java-args-error"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="java-invoke-btn"]').attributes('disabled')).toBeUndefined()
  })

  it('按类型控件输入回写 argsJson：布尔 / 数字 / 枚举 / 日期 / 数组', async () => {
    const wrapper = mountPanel()
    await wrapper.find('[data-testid="java-param-bool-2"]').setValue(false)
    expect(lastArgs(wrapper)[2]).toBe(false)

    await wrapper.find('[data-testid="java-param-input-1"]').setValue('25')
    expect(lastArgs(wrapper)[1]).toBe(25)

    await wrapper.find('[data-testid="java-param-enum-3"]').setValue('PAID')
    expect(lastArgs(wrapper)[3]).toBe('PAID')

    await wrapper.find('[data-testid="java-param-date-4"]').setValue('2026-12-20T08:30:00')
    expect(lastArgs(wrapper)[4]).toBe('2026-12-20T08:30')

    await wrapper.find('[data-testid="java-param-array-6"]').setValue('p, q')
    expect(lastArgs(wrapper)[6]).toEqual(['p', 'q'])
  })

  it('数组解析失败：展示内联错误并禁用执行', async () => {
    const numsMethod: JavaMethodInfo = {
      ...pairMethod,
      method_id: 'com.example.C#sum(int[])',
      method_name: 'sum',
      signature: 'static int sum(int[] nums)',
      params: [{ name: 'nums', type_name: 'int[]', generic_type: '', required: true }],
    }
    const wrapper = mountPanel({
      methods: [numsMethod],
      activeMethodId: numsMethod.method_id,
      argsJson: '[1, 2]',
    })
    await wrapper.find('[data-testid="java-param-array-0"]').setValue('1, x')
    expect(wrapper.find('[data-testid="java-param-array-error-0"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="java-args-error"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="java-invoke-btn"]').attributes('disabled')).toBeDefined()
    // 合法输入后错误消失
    await wrapper.find('[data-testid="java-param-array-0"]').setValue('3, 4')
    expect(wrapper.find('[data-testid="java-param-array-error-0"]').exists()).toBe(false)
    expect(lastArgs(wrapper)[0]).toEqual([3, 4])
  })

  it('复杂参数折叠 / 展开', async () => {
    const wrapper = mountPanel()
    const btn = wrapper.find('[data-testid="java-param-collapse-8"]')
    expect(btn.text()).toContain('折叠')
    await btn.trigger('click')
    expect(btn.text()).toContain('展开')
    expect(wrapper.find('[data-testid="java-param-inline-8"]').attributes('style')).toContain(
      'display: none',
    )
  })

  it('复杂参数编辑入口：对象构造按钮切换模式，内联 JSON 解析', async () => {
    const wrapper = mountPanel()
    await wrapper.find('[data-testid="java-param-to-object-8"]').trigger('click')
    expect(wrapper.emitted('update:editMode')?.at(-1)).toEqual(['object'])

    const inline = wrapper.find('[data-testid="java-param-inline-8"]')
    await inline.setValue('{"id":"o2","amount":7,"address":{"city":"BJ"}}')
    expect(lastArgs(wrapper)[8]).toEqual({ id: 'o2', amount: 7, address: { city: 'BJ' } })
    await inline.setValue('not-json')
    expect(wrapper.find('[data-testid="java-args-error"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="java-invoke-btn"]').attributes('disabled')).toBeDefined()
  })
})

describe('JavaMethodPanel 任务四：参数校验', () => {
  it('JSON 语法错误带行列定位', () => {
    const wrapper = mountPanel({ argsJson: '[\n  "u1",\n  bad\n]' })
    const error = wrapper.find('[data-testid="java-args-error"]')
    expect(error.exists()).toBe(true)
    expect(error.text()).toContain('第 3 行')
    expect(error.text()).toContain('第 3 列')
    expect(wrapper.find('[data-testid="java-invoke-btn"]').attributes('disabled')).toBeDefined()
  })

  it('非数组 / 参数个数不匹配给出明确错误', () => {
    const notArray = mountPanel({ argsJson: '{"a":1}' })
    expect(notArray.find('[data-testid="java-args-error"]').text()).toContain('JSON 数组')

    const mismatch = mountPanel({ argsJson: '["u1"]' })
    expect(mismatch.find('[data-testid="java-args-error"]').exists()).toBe(true)
    expect(mismatch.find('[data-testid="java-invoke-btn"]').attributes('disabled')).toBeDefined()
  })

  it('类型校验：整数非法 / 枚举常量不存在 / 基本类型 null', () => {
    const badInt = mountPanel({
      methods: [pairMethod],
      activeMethodId: pairMethod.method_id,
      argsJson: '["a", "abc"]',
    })
    expect(badInt.find('[data-testid="java-param-error-1"]').text()).toContain('需要整数')
    expect(badInt.find('[data-testid="java-args-error"]').text()).toContain('第 2 个参数 b 校验失败')
    expect(badInt.find('[data-testid="java-invoke-btn"]').attributes('disabled')).toBeDefined()

    const badEnumArgs = [...richArgs]
    badEnumArgs[3] = 'UNKNOWN'
    const badEnum = mountPanel({ argsJson: JSON.stringify(badEnumArgs) })
    const enumError = badEnum.find('[data-testid="java-param-error-3"]')
    expect(enumError.text()).toContain('枚举常量不存在')
    expect(enumError.text()).toContain('PAID')

    const nullPrimitive = mountPanel({
      methods: [pairMethod],
      activeMethodId: pairMethod.method_id,
      argsJson: '["a", null]',
    })
    expect(nullPrimitive.find('[data-testid="java-param-error-1"]').text()).toContain(
      '基本类型参数不能为 null',
    )
  })

  it('模板与重置：按 schema 生成完整参数模板', async () => {
    const wrapper = mountPanel()
    await wrapper.find('[data-testid="java-args-template-fill"]').trigger('click')
    expect(lastArgs(wrapper)).toEqual([
      '',
      0,
      false,
      'NEW',
      null,
      [],
      [],
      {},
      { id: '', amount: 0, address: { city: '' } },
      null,
    ])
    await wrapper.find('[data-testid="java-args-reset"]').trigger('click')
    expect(lastArgs(wrapper)).toEqual([
      '',
      0,
      false,
      'NEW',
      null,
      [],
      [],
      {},
      { id: '', amount: 0, address: { city: '' } },
      null,
    ])
  })
})

describe('JavaMethodPanel 任务四：JSON 模式工具栏', () => {
  it('格式化 / 生成模板 / 非法 JSON 定位', async () => {
    const wrapper = mountPanel({
      methods: [pairMethod],
      activeMethodId: pairMethod.method_id,
      argsJson: '{"a":1}',
      editMode: 'json',
    })
    expect(wrapper.find('[data-testid="java-json-editor"]').exists()).toBe(true)
    await wrapper.find('[data-testid="java-json-format"]').trigger('click')
    expect(wrapper.emitted('update:argsJson')?.at(-1)).toEqual(['{\n  "a": 1\n}'])

    await wrapper.find('[data-testid="java-json-template"]').trigger('click')
    expect(JSON.parse(wrapper.emitted('update:argsJson')?.at(-1)?.[0] as string)).toEqual(['', 0])

    // 非法 JSON：格式化不发事件，校验区展示行列
    await wrapper.setProps({ argsJson: '[1,' })
    const before = wrapper.emitted('update:argsJson')?.length ?? 0
    await wrapper.find('[data-testid="java-json-format"]').trigger('click')
    expect(wrapper.emitted('update:argsJson')?.length ?? 0).toBe(before)
    expect(wrapper.find('[data-testid="java-args-error"]').text()).toContain('第 1 行')
  })

  it('复制 / 粘贴：成功提示与回写格式化 JSON；剪贴板非法 JSON 给出定位', async () => {
    const writeText = vi.fn().mockResolvedValue(undefined)
    const readText = vi.fn().mockResolvedValue('["p", 2]')
    Object.defineProperty(navigator, 'clipboard', {
      value: { writeText, readText },
      configurable: true,
    })
    const wrapper = mountPanel({
      methods: [pairMethod],
      activeMethodId: pairMethod.method_id,
      argsJson: '["a", 1]',
      editMode: 'json',
    })
    await wrapper.find('[data-testid="java-json-copy"]').trigger('click')
    await flushPromises()
    expect(writeText).toHaveBeenCalledWith('["a", 1]')
    expect(wrapper.find('[data-testid="java-json-notice"]').text()).toContain('已复制')

    await wrapper.find('[data-testid="java-json-paste"]').trigger('click')
    await flushPromises()
    expect(readText).toHaveBeenCalled()
    expect(JSON.parse(wrapper.emitted('update:argsJson')?.at(-1)?.[0] as string)).toEqual(['p', 2])

    // 剪贴板内容非法
    readText.mockResolvedValueOnce('[1,')
    await wrapper.find('[data-testid="java-json-paste"]').trigger('click')
    await flushPromises()
    expect(wrapper.find('[data-testid="java-json-notice"]').text()).toContain('JSON 语法错误')
  })
})

describe('JavaMethodPanel 任务四：模板与恢复弹窗', () => {
  const savedTemplate = {
    id: 'tpl-1',
    name: '正常订单',
    method_id: pairMethod.method_id,
    method_name: 'pair',
    signature: pairMethod.signature,
    param_types: ['java.lang.String', 'int'],
    args: ['saved', 2],
    created_at: '2026-12-15T09:00:00Z',
  }
  const compatTemplate = {
    ...savedTemplate,
    id: 'tpl-compat',
    name: '其他方法模板',
    method_id: 'com.example.C#other(String,int)',
    method_name: 'other',
  }
  const historyRecord: JavaInvocationRecord = {
    id: 'rec-1',
    project_id: 'p1',
    class_name: 'com.example.C',
    method_id: pairMethod.method_id,
    method_signature: pairMethod.signature,
    arguments: ['history', 3],
    status: 'success',
    result_truncated: false,
    created_at: '2026-12-15T08:00:00Z',
    started_at: '2026-12-15T08:00:00Z',
  }

  function mountWithModal() {
    return mountPanel({
      methods: [pairMethod],
      activeMethodId: pairMethod.method_id,
      argsJson: '["x", 1]',
      paramTemplates: [savedTemplate],
      compatibleTemplates: [compatTemplate],
      compatibleMethods: [
        {
          method_id: 'com.example.C#other(String,int)',
          method_name: 'other',
          signature: 'static void other(String a, int b)',
          args: ['other', 9],
        },
      ],
      historyRecords: [
        historyRecord,
        { ...historyRecord, id: 'rec-2', method_id: 'com.example.C#different()' },
      ],
    })
  }

  it('打开弹窗：展示模板 / 兼容模板 / 兼容方法 / 历史，校验模板名并触发保存', async () => {
    const wrapper = mountWithModal()
    expect(wrapper.find('[data-testid="java-template-modal"]').exists()).toBe(false)
    await wrapper.find('[data-testid="java-param-tools"]').trigger('click')
    expect(wrapper.find('[data-testid="java-template-modal"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="java-template-item-tpl-1"]').text()).toContain('正常订单')
    expect(wrapper.find('[data-testid="java-compatible-templates"]').text()).toContain('其他方法模板')
    expect(wrapper.find('[data-testid="java-compatible-list"]').text()).toContain('other')
    expect(wrapper.find('[data-testid="java-history-restore-list"]').text()).toContain('success')
    // 仅当前方法的记录进入历史恢复
    expect(wrapper.find('[data-testid="java-history-restore-0"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="java-history-restore-1"]').exists()).toBe(false)

    // 空名称：不触发保存并提示
    await wrapper.find('[data-testid="java-template-save-btn"]').trigger('click')
    expect(wrapper.emitted('saveParamTemplate')).toBeUndefined()
    expect(wrapper.text()).toContain('请填写模板名称')

    await wrapper.find('[data-testid="java-template-name"]').setValue(' 正常订单 ')
    await wrapper.find('[data-testid="java-template-save-btn"]').trigger('click')
    expect(wrapper.emitted('saveParamTemplate')?.at(-1)).toEqual(['正常订单'])
  })

  it('应用模板 / 兼容模板 / 兼容方法 / 历史恢复：回写参数并关闭弹窗', async () => {
    const wrapper = mountWithModal()
    const open = () => wrapper.find('[data-testid="java-param-tools"]').trigger('click')

    await open()
    await wrapper.find('[data-testid="java-template-apply-tpl-1"]').trigger('click')
    expect(JSON.parse(wrapper.emitted('update:argsJson')?.at(-1)?.[0] as string)).toEqual([
      'saved',
      2,
    ])
    expect(wrapper.find('[data-testid="java-template-modal"]').exists()).toBe(false)

    await open()
    await wrapper.find('[data-testid="java-compatible-template-apply-tpl-compat"]').trigger('click')
    expect(JSON.parse(wrapper.emitted('update:argsJson')?.at(-1)?.[0] as string)).toEqual([
      'saved',
      2,
    ])
    expect(wrapper.find('[data-testid="java-template-modal"]').exists()).toBe(false)

    await open()
    await wrapper
      .find('[data-testid="java-compatible-method-apply-com.example.C#other(String,int)"]')
      .trigger('click')
    expect(JSON.parse(wrapper.emitted('update:argsJson')?.at(-1)?.[0] as string)).toEqual([
      'other',
      9,
    ])
    expect(wrapper.find('[data-testid="java-template-modal"]').exists()).toBe(false)

    await open()
    await wrapper.find('[data-testid="java-history-restore-0"]').trigger('click')
    expect(JSON.parse(wrapper.emitted('update:argsJson')?.at(-1)?.[0] as string)).toEqual([
      'history',
      3,
    ])
    expect(wrapper.find('[data-testid="java-template-modal"]').exists()).toBe(false)
  })

  it('删除模板 / 导入导出事件', async () => {
    const wrapper = mountWithModal()
    await wrapper.find('[data-testid="java-param-tools"]').trigger('click')
    await wrapper.find('[data-testid="java-template-delete-tpl-1"]').trigger('click')
    expect(wrapper.emitted('deleteParamTemplate')?.at(-1)).toEqual(['tpl-1'])

    await wrapper.find('[data-testid="java-json-import"]').trigger('click')
    expect(wrapper.emitted('importArgs')).toHaveLength(1)
    await wrapper.find('[data-testid="java-json-export"]').trigger('click')
    expect(wrapper.emitted('exportArgs')).toHaveLength(1)
  })

  it('弹窗内「生成模板 / 重置」同样回写参数模板', async () => {
    const wrapper = mountWithModal()
    await wrapper.find('[data-testid="java-param-tools"]').trigger('click')
    await wrapper.find('[data-testid="java-args-template-fill-modal"]').trigger('click')
    expect(JSON.parse(wrapper.emitted('update:argsJson')?.at(-1)?.[0] as string)).toEqual(['', 0])
    await wrapper.find('[data-testid="java-args-reset-modal"]').trigger('click')
    expect(JSON.parse(wrapper.emitted('update:argsJson')?.at(-1)?.[0] as string)).toEqual(['', 0])
  })
})

describe('JavaMethodPanel 任务四：对象构造模式 / 全屏 / 模式切换', () => {
  it('对象构造模式：按 schema 渲染字段表单并回写参数', async () => {
    const wrapper = mountPanel({ editMode: 'object' })
    expect(wrapper.find('[data-testid="java-object-editor"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="java-object-group-object"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="java-object-group-special"]').exists()).toBe(true)
    const orderEditor = wrapper.find('[data-testid="java-param-object-editor-8"]')
    expect(orderEditor.find('[data-testid="joe-object"]').exists()).toBe(true)
    expect(orderEditor.find('[data-testid="joe-field-id"]').exists()).toBe(true)
    expect(orderEditor.find('[data-testid="joe-field-amount"]').exists()).toBe(true)
    expect(orderEditor.find('[data-testid="joe-field-address"]').exists()).toBe(true)

    const idInput = orderEditor.find(
      '[data-testid="joe-field-id"] [data-testid="joe-input-string"]',
    )
    await idInput.setValue('o2')
    expect(lastArgs(wrapper)[8]).toEqual({ id: 'o2', amount: 5, address: { city: 'SH' } })

    // 接口类型：特殊类型提示 + 适配器示例填入
    const greeterEditor = wrapper.find('[data-testid="java-param-object-editor-9"]')
    expect(greeterEditor.find('[data-testid="joe-special-hint"]').exists()).toBe(true)
    await greeterEditor.find('[data-testid="joe-adapter-fill"]').trigger('click')
    expect(lastArgs(wrapper)[9]).toEqual({ __mock: true, returns: {}, throws: {} })
  })

  it('对象构造模式：缺失 schema 时请求类型结构', async () => {
    const wrapper = mountPanel({
      editMode: 'object',
      schemas: {},
      methods: [richMethod],
      activeMethodId: richMethod.method_id,
      argsJson: JSON.stringify(richArgs, null, 2),
    })
    const requested = (wrapper.emitted('requestSchema') ?? []).map((e) => e[0])
    expect(requested).toContain('com.example.Order')
    expect(requested).toContain('com.example.Greeter')
  })

  it('模式切换：表单切 JSON 回写当前表单值；SegmentedControl 事件', async () => {
    const wrapper = mountPanel()
    const seg = wrapper.findComponent(SegmentedControl)
    seg.vm.$emit('update:modelValue', 'json')
    await nextTick()
    expect(wrapper.emitted('update:editMode')?.at(-1)).toEqual(['json'])
    expect(lastArgs(wrapper)).toEqual(richArgs)
  })

  it('全屏切换与 Escape 退出', async () => {
    const wrapper = mountPanel()
    const editor = () => wrapper.find('.jmp-editor')
    expect(editor().classes()).not.toContain('jmp-fullscreen')
    await wrapper.find('[data-testid="java-editor-fullscreen"]').trigger('click')
    expect(editor().classes()).toContain('jmp-fullscreen')
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    await nextTick()
    expect(editor().classes()).not.toContain('jmp-fullscreen')
  })
})

function mountObjectEditor(overrides: Record<string, unknown> = {}) {
  return mount(JavaObjectEditor, {
    props: {
      value: null,
      typeName: 'com.example.Order',
      genericType: 'com.example.Order',
      schemas,
      depth: 0,
      disabled: false,
      ...overrides,
    },
  })
}

describe('JavaObjectEditor 任务四：递归对象构造器', () => {
  it('POJO 字段表单：标量 / 嵌套字段（默认展开）与回写', async () => {
    const wrapper = mountObjectEditor({
      value: { id: 'o1', amount: 5, address: { city: 'SH' } },
    })
    expect(wrapper.find('[data-testid="joe-object"]').exists()).toBe(true)
    const idInput = wrapper.find('[data-testid="joe-field-id"] [data-testid="joe-input-string"]')
    expect((idInput.element as HTMLInputElement).value).toBe('o1')
    const amountInput = wrapper.find('[data-testid="joe-field-amount"] [data-testid="joe-input-integer"]')
    expect((amountInput.element as HTMLInputElement).value).toBe('5')
    // 嵌套 POJO 字段在根层默认展开
    const details = wrapper.find('[data-testid="joe-field-address"] details')
    expect(details.attributes('open')).toBeDefined()
    expect(wrapper.find('[data-testid="joe-field-city"]').exists()).toBe(true)

    await idInput.setValue('o2')
    expect(wrapper.emitted('update:value')?.at(-1)).toEqual([
      { id: 'o2', amount: 5, address: { city: 'SH' } },
    ])
    await amountInput.setValue('9')
    expect(wrapper.emitted('update:value')?.at(-1)).toEqual([
      { id: 'o1', amount: 9, address: { city: 'SH' } },
    ])
    const cityInput = wrapper.find('[data-testid="joe-field-city"] [data-testid="joe-input-string"]')
    await cityInput.setValue('BJ')
    expect(wrapper.emitted('update:value')?.at(-1)).toEqual([
      { id: 'o1', amount: 5, address: { city: 'BJ' } },
    ])
  })

  it('标量控件：boolean / enum / date', async () => {
    const boolWrapper = mountObjectEditor({ value: false, typeName: 'boolean', genericType: 'boolean' })
    await boolWrapper.find('[data-testid="joe-checkbox"]').setValue(true)
    expect(boolWrapper.emitted('update:value')?.at(-1)).toEqual([true])

    const enumWrapper = mountObjectEditor({
      value: null,
      typeName: 'com.example.Status',
      genericType: 'com.example.Status',
    })
    const select = enumWrapper.find('[data-testid="joe-enum"]')
    expect(select.text()).toContain('PAID')
    await select.setValue('PAID')
    expect(enumWrapper.emitted('update:value')?.at(-1)).toEqual(['PAID'])

    const dateWrapper = mountObjectEditor({
      value: '2026-12-15T10:30:00',
      typeName: 'java.util.Date',
      genericType: 'java.util.Date',
    })
    const dateInput = dateWrapper.find('[data-testid="joe-date"]')
    expect((dateInput.element as HTMLInputElement).value).toBe('2026-12-15T10:30')
    await dateInput.setValue('2026-12-20T08:00:00')
    expect(dateWrapper.emitted('update:value')?.at(-1)).toEqual(['2026-12-20T08:00'])
  })

  it('List：添加元素按元素类型生成模板；移除元素', async () => {
    const empty = mountObjectEditor({
      value: [],
      typeName: 'java.util.List',
      genericType: 'java.util.List<com.example.Order>',
    })
    expect(empty.find('[data-testid="joe-list"]').exists()).toBe(true)
    await empty.find('[data-testid="joe-add"]').trigger('click')
    expect(empty.emitted('update:value')?.at(-1)).toEqual([
      [{ id: '', amount: 0, address: { city: '' } }],
    ])

    const filled = mountObjectEditor({
      value: [{ id: 'o1', amount: 5, address: { city: 'SH' } }],
      typeName: 'java.util.List',
      genericType: 'java.util.List<com.example.Order>',
    })
    expect(filled.findAll('[data-testid="joe-item"]')).toHaveLength(1)
    await filled.find('[data-testid="joe-remove-0"]').trigger('click')
    expect(filled.emitted('update:value')?.at(-1)).toEqual([[]])
  })

  it('Map：添加键值 / 改键去重校验 / 改值 / 移除', async () => {
    const wrapper = mountObjectEditor({
      value: { a: 1 },
      typeName: 'java.util.Map',
      genericType: 'java.util.Map<java.lang.String, java.lang.Integer>',
    })
    expect(wrapper.find('[data-testid="joe-map"]').exists()).toBe(true)
    expect(wrapper.findAll('[data-testid="joe-map-row"]')).toHaveLength(1)

    await wrapper.find('[data-testid="joe-map-add"]').trigger('click')
    expect(wrapper.emitted('update:value')?.at(-1)).toEqual([{ a: 1, key2: 0 }])

    const keyInput = wrapper.find('[data-testid="joe-map-key-0"]')
    ;(keyInput.element as HTMLInputElement).value = 'b'
    await keyInput.trigger('change')
    expect(wrapper.emitted('update:value')?.at(-1)).toEqual([{ b: 1 }])

    const valueInput = wrapper.find('[data-testid="joe-map-row"] [data-testid="joe-input-integer"]')
    await valueInput.setValue('7')
    expect(wrapper.emitted('update:value')?.at(-1)).toEqual([{ a: 7 }])

    await wrapper.find('[data-testid="joe-map-remove-0"]').trigger('click')
    expect(wrapper.emitted('update:value')?.at(-1)).toEqual([{}])
  })

  it('Map：重复键被拒绝并还原输入', async () => {
    const wrapper = mountObjectEditor({
      value: { a: 1, b: 2 },
      typeName: 'java.util.Map',
      genericType: 'java.util.Map<java.lang.String, java.lang.Integer>',
    })
    const keyInput = wrapper.find('[data-testid="joe-map-key-0"]')
    ;(keyInput.element as HTMLInputElement).value = 'b'
    await keyInput.trigger('change')
    expect(wrapper.emitted('update:value')).toBeUndefined()
    expect((keyInput.element as HTMLInputElement).value).toBe('a')
  })

  it('接口 / 无默认构造 / 框架对象：明确提示 + 适配器示例', async () => {
    const iface = mountObjectEditor({
      value: null,
      typeName: 'com.example.Greeter',
      genericType: 'com.example.Greeter',
    })
    expect(iface.find('[data-testid="joe-special-hint"]').text()).toContain('接口类型需要 Mock')
    await iface.find('[data-testid="joe-adapter-fill"]').trigger('click')
    expect(iface.emitted('update:value')?.at(-1)).toEqual([
      { __mock: true, returns: {}, throws: {} },
    ])

    const noCtor = mountObjectEditor({
      value: null,
      typeName: 'com.example.NoDefault',
      genericType: 'com.example.NoDefault',
    })
    expect(noCtor.find('[data-testid="joe-special-hint"]').text()).toContain('缺少无参构造函数')

    const framework = mountObjectEditor({
      value: null,
      typeName: 'org.apache.kafka.clients.consumer.ConsumerRecord',
      genericType: 'org.apache.kafka.clients.consumer.ConsumerRecord',
    })
    expect(framework.find('[data-testid="joe-special-hint"]').text()).toContain('第三方框架对象')
    await framework.find('[data-testid="joe-adapter-fill"]').trigger('click')
    expect(framework.emitted('update:value')?.at(-1)).toEqual([
      { topic: 'my-topic', partition: 0, offset: 0, key: 'key', value: {}, headers: {} },
    ])
  })

  it('schema 缺失：请求类型结构并回退 JSON 文本编辑（非法 JSON 拦截）', async () => {
    const wrapper = mountObjectEditor({
      value: null,
      typeName: 'com.example.Unknown',
      genericType: 'com.example.Unknown',
      schemas: {},
    })
    expect(wrapper.emitted('request-schema')?.at(-1)).toEqual(['com.example.Unknown'])
    expect(wrapper.find('[data-testid="joe-json-fallback"]').exists()).toBe(true)
    const textarea = wrapper.find('[data-testid="joe-json-input"]')
    await textarea.setValue('{"a":1}')
    expect(wrapper.emitted('update:value')?.at(-1)).toEqual([{ a: 1 }])
    const countBefore = wrapper.emitted('update:value')?.length ?? 0
    await textarea.setValue('{bad')
    expect(wrapper.emitted('update:value')?.length ?? 0).toBe(countBefore)
    expect(wrapper.find('.joe-error').exists()).toBe(true)
  })

  it('集合元素类型缺失时请求元素 schema；深度 >= 5 回退 JSON 编辑', async () => {
    const wrapper = mountObjectEditor({
      value: [],
      typeName: 'java.util.List',
      genericType: 'java.util.List<com.example.Unknown>',
      schemas: {},
    })
    expect(wrapper.emitted('request-schema')?.at(-1)).toEqual(['com.example.Unknown'])

    const deep = mountObjectEditor({
      value: [{ x: 1 }],
      typeName: 'java.util.List',
      genericType: 'java.util.List<com.example.Unknown>',
      schemas: {},
      depth: 5,
    })
    expect(deep.find('[data-testid="joe-json-input"]').exists()).toBe(true)
    expect(deep.find('[data-testid="joe-add"]').exists()).toBe(false)
  })
})
