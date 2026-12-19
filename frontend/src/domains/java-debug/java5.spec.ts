/**
 * 任务五 UI 单测：实例管理（构造器 / 构造参数 / 失败原因）、危险操作分类提醒、
 * 参数适配器提示与执行报告（Mock 显式标注）。
 */
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import JavaMethodPanel from '@/domains/java-debug/components/JavaMethodPanel.vue'
import JavaResultPanel from '@/domains/java-debug/components/JavaResultPanel.vue'
import { useLocaleStore } from '@/stores/locale'
import type {
  JavaAgentAdapterReport,
  JavaAgentConstructorInfo,
  JavaAgentInvokeResponse,
  JavaAgentParamAdapterInfo,
  JavaMethodInfo,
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

beforeEach(() => {
  setActivePinia(createPinia())
  useLocaleStore().setMode('zh')
})

function method(overrides: Partial<JavaMethodInfo> = {}): JavaMethodInfo {
  return {
    method_id: 'com.example.WalletService#deposit(String,long)',
    class_name: 'com.example.WalletService',
    method_name: 'deposit',
    signature: 'public String deposit(String user, long amount)',
    return_type: 'java.lang.String',
    return_generic: 'java.lang.String',
    params: [
      { name: 'user', type_name: 'java.lang.String', generic_type: '', required: false },
      { name: 'amount', type_name: 'long', generic_type: '', required: true },
    ],
    static_method: false,
    visibility: 'public',
    overloaded: false,
    declaring_class: 'com.example.WalletService',
    ...overrides,
  }
}

const constructors: JavaAgentConstructorInfo[] = [
  { param_types: [], params: [], public: true },
  {
    param_types: ['java.lang.String'],
    params: [
      {
        name: 'arg0',
        type: 'java.lang.String',
        generic: 'java.lang.String',
        inferred_name: true,
      },
    ],
    public: true,
  },
]

const adapters: JavaAgentParamAdapterInfo[] = [
  {
    id: 'kafka_consumer_record',
    title: 'Kafka ConsumerRecord',
    config_hint: 'JSON: {topic, partition?, offset?, key?, value?, headers?}',
  },
  {
    id: 'kafka_acknowledgment',
    title: 'Kafka Acknowledgment（Mock）',
    config_hint: 'JSON: {failOnAcknowledge?, failMessage?}',
  },
]

function mountPanel(overrides: Record<string, unknown> = {}) {
  return mount(JavaMethodPanel, {
    props: {
      className: 'com.example.WalletService',
      methods: [method()],
      loading: false,
      activeMethodId: method().method_id,
      argsJson: '["u1", 10]',
      editMode: 'form',
      invoking: false,
      hasConnection: true,
      hasTemplate: false,
      attachMode: true,
      ...overrides,
    },
  })
}

describe('JavaMethodPanel 任务五：实例管理 / 危险提醒 / 适配器', () => {
  it('新建实例：展示构造器与推断参数名，编辑构造参数并校验个数', async () => {
    const wrapper = mountPanel({
      instanceKind: 'new',
      newConsent: true,
      constructors,
      constructorIndex: 1,
      constructorArgsJson: '["vip"]',
    })
    expect(wrapper.find('[data-testid="java-constructor-params"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="java-constructor-params"]').text()).toContain('arg0')
    expect(wrapper.find('[data-testid="java-constructor-params"]').text()).toContain('推断名')
    const textarea = wrapper.find('[data-testid="java-ctor-args"]')
    expect((textarea.element as HTMLTextAreaElement).value).toBe('["vip"]')

    // 构造参数个数不匹配（无参构造期望 0 个）→ 错误 + 执行按钮禁用
    await wrapper.setProps({ constructorIndex: 0 })
    await textarea.setValue('["other"]')
    expect(wrapper.emitted('update:constructorArgsJson')?.at(-1)).toEqual(['["other"]'])
    await wrapper.setProps({ constructorArgsJson: '["other"]' })
    expect(wrapper.find('[data-testid="java-ctor-error"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="java-invoke-btn"]').attributes('disabled')).toBeDefined()
  })

  it('新建实例：填入模板生成与构造器形参匹配的合法 JSON', async () => {
    const wrapper = mountPanel({
      instanceKind: 'new',
      newConsent: true,
      constructors,
      constructorIndex: 1,
      constructorArgsJson: 'not-json',
    })
    expect(wrapper.find('[data-testid="java-ctor-error"]').exists()).toBe(true)
    await wrapper.find('[data-testid="java-ctor-args-template"]').trigger('click')
    const emitted = wrapper.emitted('update:constructorArgsJson')?.at(-1)?.[0] as string
    expect(JSON.parse(emitted)).toEqual([''])
    await wrapper.setProps({ constructorArgsJson: emitted })
    expect(wrapper.find('[data-testid="java-ctor-error"]').exists()).toBe(false)
  })

  it('危险操作分类：展示提醒；支付类需二次确认后才 emit run', async () => {
    const wrapper = mountPanel({ agentRiskCategories: ['payment', 'db_write'] })
    expect(wrapper.find('[data-testid="java-risk-categories"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="java-risk-payment"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="java-risk-db_write"]').exists()).toBe(true)
    await wrapper.find('[data-testid="java-invoke-btn"]').trigger('click')
    expect(wrapper.emitted('run')).toBeUndefined()
    expect(wrapper.find('[data-testid="java-danger-confirm"]').exists()).toBe(true)
    await wrapper.find('[data-testid="java-danger-run"]').trigger('click')
    expect(wrapper.emitted('run')).toHaveLength(1)
  })

  it('危险操作分类：仅提示类分类（文件 / HTTP）不阻断直接执行', async () => {
    const wrapper = mountPanel({ agentRiskCategories: ['file', 'http'] })
    expect(wrapper.find('[data-testid="java-risk-categories"]').exists()).toBe(true)
    await wrapper.find('[data-testid="java-invoke-btn"]').trigger('click')
    expect(wrapper.find('[data-testid="java-danger-confirm"]').exists()).toBe(false)
    expect(wrapper.emitted('run')).toHaveLength(1)
  })

  it('参数适配器：框架类型参数展示提示并可一键填入示例配置', async () => {
    const kafkaMethod = method({
      method_id: 'com.example.WalletConsumer#onWalletDeposit(ConsumerRecord,Acknowledgment)',
      method_name: 'onWalletDeposit',
      params: [
        {
          name: 'record',
          type_name: 'org.apache.kafka.clients.consumer.ConsumerRecord',
          generic_type: 'org.apache.kafka.clients.consumer.ConsumerRecord<String, WalletEvent>',
          required: false,
        },
        {
          name: 'ack',
          type_name: 'org.springframework.kafka.support.Acknowledgment',
          generic_type: '',
          required: false,
        },
      ],
    })
    const wrapper = mountPanel({
      methods: [kafkaMethod],
      activeMethodId: kafkaMethod.method_id,
      argsJson: '[{}, {}]',
      paramAdapters: adapters,
      instanceKind: 'new',
      constructors,
      constructorIndex: 0,
      constructorArgsJson: '[]',
    })
    expect(wrapper.find('[data-testid="java-param-adapter-0"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="java-param-adapter-0"]').text()).toContain('Kafka ConsumerRecord')
    expect(wrapper.find('[data-testid="java-param-adapter-1"]').text()).toContain(
      'Kafka Acknowledgment（Mock）',
    )
    expect(wrapper.find('[data-testid="java-adapter-catalog"]').exists()).toBe(true)

    await wrapper.find('[data-testid="java-param-adapter-fill-0"]').trigger('click')
    const emitted = JSON.parse(
      wrapper.emitted('update:argsJson')?.at(-1)?.[0] as string,
    ) as unknown[]
    expect(emitted[0]).toMatchObject({ topic: 'my-topic', partition: 0, offset: 0 })
    expect(emitted[1]).toEqual({})
  })

  it('调用失败原因（实例创建 / 构造参数 / 适配失败）内联展示', () => {
    const wrapper = mountPanel({ invokeError: '类没有无参构造，无法新建临时实例' })
    const box = wrapper.find('[data-testid="java-invoke-error"]')
    expect(box.exists()).toBe(true)
    expect(box.text()).toContain('类没有无参构造')
  })
})

function invokeResponse(overrides: Partial<JavaAgentInvokeResponse> = {}): JavaAgentInvokeResponse {
  return {
    invocation_id: 'i-1',
    method_id: 'com.example.WalletConsumer#onWalletDeposit(ConsumerRecord,Acknowledgment)',
    status: 'success',
    result: 'wallet-deposit:1:42:O-9',
    result_truncated: false,
    exception: null,
    duration_ms: 3.2,
    started_at: null,
    finished_at: null,
    ...overrides,
  }
}

describe('JavaResultPanel 任务五：参数适配器执行报告', () => {
  const reports: JavaAgentAdapterReport[] = [
    {
      adapter: 'kafka_consumer_record',
      mock: false,
      topic: 'wallet-deposit',
      partition: 1,
      offset: 42,
      note: 'ConsumerRecord 由参数 JSON 构造（真实 Kafka ConsumerRecord 实例）',
    },
    {
      adapter: 'kafka_acknowledgment',
      mock: true,
      acknowledge_count: 1,
      acknowledged: true,
      failed: false,
      calls: ['acknowledge'],
      note: 'Mock Acknowledgment：仅记录 acknowledge 调用，不提交 Kafka 位点，不代表真实 Kafka 消费上下文',
    },
  ]

  function mountResult(response: JavaAgentInvokeResponse | null) {
    return mount(JavaResultPanel, {
      props: {
        response,
        startedAt: null,
        argsJson: '[]',
        params: [],
        invoking: false,
        history: [],
      },
    })
  }

  it('展示适配器报告：Mock 显式标注 + acknowledge 次数 + 真实实例标注', () => {
    const wrapper = mountResult(invokeResponse({ adapter_reports: reports }))
    const block = wrapper.find('[data-testid="java-adapter-reports"]')
    expect(block.exists()).toBe(true)
    const record = wrapper.find('[data-testid="java-adapter-report-kafka_consumer_record"]')
    expect(record.exists()).toBe(true)
    expect(record.text()).toContain('真实实例')
    expect(record.text()).toContain('wallet-deposit')

    const ack = wrapper.find('[data-testid="java-adapter-report-kafka_acknowledgment"]')
    expect(ack.exists()).toBe(true)
    expect(ack.text()).toContain('Mock')
    expect(ack.text()).toContain('不提交 Kafka 位点')
    expect(ack.text()).toContain('1')
  })

  it('无适配器报告时不渲染该区域', () => {
    const wrapper = mountResult(invokeResponse())
    expect(wrapper.find('[data-testid="java-adapter-reports"]').exists()).toBe(false)
  })

  it('业务异常时仍展示已收集的适配器报告', () => {
    const wrapper = mountResult(
      invokeResponse({
        status: 'failed',
        result: null,
        exception: {
          exception_type: 'java.lang.IllegalStateException',
          message: 'business failed after ack',
          stack_trace: [],
          stack_trace_truncated: false,
          cause_chain: [],
        },
        adapter_reports: [reports[1]],
      }),
    )
    const ack = wrapper.find('[data-testid="java-adapter-report-kafka_acknowledgment"]')
    expect(ack.exists()).toBe(true)
    expect(ack.text()).toContain('Mock')
  })
})
