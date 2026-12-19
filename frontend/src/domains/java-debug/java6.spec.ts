/**
 * 任务六 UI 单测：
 * - JavaResultPanel：五视图、七状态、业务堆栈优先、大 JSON 预览、入参 / 原始数据脱敏、快速重跑；
 * - JavaHistoryDrawer：七状态筛选、显示更多、异常文本脱敏、删除 / 清空。
 */
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { mount, type VueWrapper } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import JavaResultPanel from '@/domains/java-debug/components/JavaResultPanel.vue'
import JavaHistoryDrawer from '@/domains/java-debug/components/JavaHistoryDrawer.vue'
import { useLocaleStore } from '@/stores/locale'
import type {
  JavaExceptionInfo,
  JavaInvocationRecord,
  JavaInvokeResponse,
  JavaParamInfo,
} from '@/types/miyoApi.d'

const { deleteJavaInvocation, clearJavaHistory } = vi.hoisted(() => ({
  deleteJavaInvocation: vi.fn(async () => undefined),
  clearJavaHistory: vi.fn(async () => undefined),
}))

vi.mock('@/composables/useToast.ts', () => ({
  useToast: () => ({
    success: vi.fn(),
    error: vi.fn(),
    info: vi.fn(),
    warning: vi.fn(),
    toast: vi.fn(),
  }),
}))

vi.mock('@/composables/useMiyoApi.ts', () => ({
  useMiyoApi: () => ({
    deleteJavaInvocation,
    clearJavaHistory,
  }),
}))

/** JsonTree 内部用了全局 tooltip-overflow 指令，测试里注册空实现避免告警。 */
const GLOBAL = { directives: { 'tooltip-overflow': {} } }

beforeEach(() => {
  setActivePinia(createPinia())
  useLocaleStore().setMode('zh')
  vi.clearAllMocks()
})

function response(overrides: Partial<JavaInvokeResponse> = {}): JavaInvokeResponse {
  return {
    invocation_id: 'i-1',
    method_id: 'com.example.WalletService#deposit(java.lang.String,long)',
    status: 'success',
    result: 'OK',
    result_truncated: false,
    exception: null,
    started_at: null,
    finished_at: null,
    duration_ms: 120,
    prepare_ms: 20,
    invoke_ms: 90,
    method_signature: 'public String com.example.WalletService.deposit(String,long)',
    class_name: 'com.example.WalletService',
    method_name: 'deposit',
    param_count: 2,
    return_type: 'java.lang.String',
    return_generic: 'java.lang.String',
    thread_name: 'miyo-worker-1',
    thread_id: 42,
    pid: 12345,
    ...overrides,
  }
}

function exception(overrides: Partial<JavaExceptionInfo> = {}): JavaExceptionInfo {
  return {
    exception_type: 'java.lang.IllegalStateException',
    message: 'boom',
    stack_trace: [
      'at com.example.wallet.WalletService.transfer(WalletService.java:88)',
      'at org.springframework.transaction.support.TransactionTemplate.execute(TransactionTemplate.java:140)',
      'at java.lang.reflect.Method.invoke(Method.java:498)',
    ],
    stack_trace_truncated: false,
    cause_chain: [],
    ...overrides,
  }
}

function record(overrides: Partial<JavaInvocationRecord> = {}): JavaInvocationRecord {
  return {
    id: 'r1',
    project_id: 'p1',
    class_name: 'com.example.WalletService',
    method_id: 'com.example.WalletService#deposit(java.lang.String,long)',
    method_signature: 'public String com.example.WalletService.deposit(String,long)',
    arguments: ['alice', 10],
    status: 'success',
    result: 'OK',
    result_truncated: false,
    exception: null,
    duration_ms: 12,
    started_at: null,
    finished_at: null,
    created_at: '2026-12-15T10:00:00Z',
    ...overrides,
  }
}

function mountResult(
  res: JavaInvokeResponse | null,
  overrides: Record<string, unknown> = {},
): VueWrapper {
  return mount(JavaResultPanel, {
    global: GLOBAL,
    props: {
      response: res,
      startedAt: null,
      argsJson: '[]',
      params: [],
      invoking: false,
      history: [],
      invokeError: null,
      ...overrides,
    },
  })
}

describe('JavaResultPanel 任务六：五视图 / 七状态 / 执行元数据', () => {
  it('五个视图齐全，耗时视图展示线程 / PID / 签名 / 参数数量 / 返回类型', async () => {
    const wrapper = mountResult(response())
    expect(wrapper.findAll('[role="tab"]')).toHaveLength(5)
    expect(wrapper.find('[data-testid="java6-status-detail"]').text()).toContain('目标方法正常返回')
    expect(wrapper.find('[data-testid="java-result-scalar"]').text()).toBe('OK')

    await wrapper.find('[data-key="timing"]').trigger('click')
    const timing = wrapper.find('[data-testid="java6-timing"]').text()
    expect(timing).toContain('准备（实例 + 参数）')
    expect(timing).toContain('20 ms')
    expect(timing).toContain('目标方法调用')
    const info = wrapper.find('[data-testid="java6-info"]').text()
    expect(info).toContain('miyo-worker-1 (#42)')
    expect(info).toContain('12345')
    expect(info).toContain('public String com.example.WalletService.deposit')
    expect(info).toContain('java.lang.String')
    wrapper.unmount()
  })

  it('业务异常自动切异常页，业务堆栈优先且框架 / 运行时堆栈可展开', async () => {
    const wrapper = mountResult(response({ status: 'failed', result: null, exception: exception() }))
    expect(wrapper.find('[data-testid="java6-status-detail"]').text()).toContain('业务失败而非链路错误')
    expect(wrapper.find('[data-key="exception"]').attributes('aria-selected')).toBe('true')

    const business = wrapper.find('[data-testid="java6-stack-business"]').text()
    expect(business).toContain('WalletService.transfer')
    expect(business).not.toContain('org.springframework')
    expect(business).not.toContain('java.lang.reflect')

    await wrapper.find('[data-testid="java6-stack-toggle"]').trigger('click')
    const full = wrapper.find('[data-testid="java-result-body"]').text()
    expect(full).toContain('org.springframework')
    expect(full).toContain('java.lang.reflect')
    wrapper.unmount()
  })

  it('参数错误与连接断开有独立状态说明和内联错误', async () => {
    const wrapper = mountResult(null, { invokeError: 'BAD_ARGUMENTS: 参数个数不匹配' })
    expect(wrapper.find('[data-testid="java6-invoke-error"]').text()).toContain('BAD_ARGUMENTS')
    expect(wrapper.find('[data-testid="java6-status-detail"]').text()).toContain('目标方法未执行')
    expect(wrapper.find('[data-testid="java-result-empty"]').exists()).toBe(true)

    await wrapper.setProps({ invokeError: 'socket closed' })
    expect(wrapper.find('[data-testid="java6-status-detail"]').text()).toContain('连接断开或调用通道关闭')
    wrapper.unmount()
  })

  it('大结果 / 原始数据默认预览，手动展开后渲染完整内容', async () => {
    const big = { payload: 'x'.repeat(13_000) }
    const wrapper = mountResult(response({ result: big }))
    const preview = wrapper.find('[data-testid="java6-result-preview"]')
    expect(preview.exists()).toBe(true)
    expect(preview.text().length).toBeLessThanOrEqual(12_000)
    await wrapper.find('[data-testid="java6-load-result"]').trigger('click')
    expect(wrapper.find('[data-testid="java6-load-result"]').exists()).toBe(false)
    expect(wrapper.text()).toContain('payload')

    await wrapper.find('[data-key="raw"]').trigger('click')
    const raw = wrapper.find('[data-testid="java6-raw-response"]')
    expect(raw.exists()).toBe(true)
    expect(raw.text().length).toBeLessThanOrEqual(12_000)
    expect(wrapper.find('[data-testid="java6-load-raw"]').exists()).toBe(true)
    await wrapper.find('[data-testid="java6-load-raw"]').trigger('click')
    expect(wrapper.find('[data-testid="java6-raw-response"]').text()).toContain('payload')
    wrapper.unmount()
  })

  it('输入参数与原始数据按形参名脱敏', async () => {
    const params: JavaParamInfo[] = [
      { name: 'username', type_name: 'java.lang.String', generic_type: '', required: false },
      { name: 'password', type_name: 'java.lang.String', generic_type: '', required: false },
    ]
    const wrapper = mountResult(response(), {
      argsJson: JSON.stringify(['alice', 'p@ss']),
      params,
    })
    await wrapper.find('[data-key="args"]').trigger('click')
    const args = wrapper.find('[data-testid="java-result-args"]').text()
    expect(args).toContain('alice')
    expect(args).toContain('******')
    expect(args).not.toContain('p@ss')

    await wrapper.find('[data-key="raw"]').trigger('click')
    const raw = wrapper.find('[data-testid="java6-raw-response"]').text()
    expect(raw).toContain('arguments_masked')
    expect(raw).not.toContain('p@ss')
  })

  it('历史折叠区可展开并快速恢复重跑', async () => {
    const target = record({ id: 'r9' })
    const wrapper = mountResult(response(), { history: [target] })
    expect(wrapper.find('[data-testid="java-result-history-toggle"]').text()).toContain('(1)')
    await wrapper.find('[data-testid="java-result-history-toggle"]').trigger('click')
    await wrapper.findAll('.jrp-history-rerun')[0].trigger('click')
    expect(wrapper.emitted('rerun')?.[0]).toEqual([target])
    wrapper.unmount()
  })
})

function mountHistory(records: JavaInvocationRecord[]): VueWrapper {
  return mount(JavaHistoryDrawer, {
    attachTo: document.body,
    props: { open: true, records, loading: false },
  })
}

function selectStatus(value: string): void {
  const select = document.body.querySelector('[data-testid="java-history-status"]') as HTMLSelectElement
  select.value = value
  select.dispatchEvent(new Event('change', { bubbles: true }))
}

describe('JavaHistoryDrawer 任务六：七状态筛选 / 上限 / 脱敏', () => {
  it('七状态筛选各自只显示对应类别', async () => {
    const records = [
      record({ id: 'r-ok', method_signature: 'public void payOk()', status: 'success' }),
      record({
        id: 'r-biz',
        method_signature: 'public void payBiz()',
        status: 'failed',
        exception: exception({ message: 'biz' }),
      }),
      record({ id: 'r-timeout', method_signature: 'public void payTimeout()', status: 'timeout' }),
      record({ id: 'r-failed', method_signature: 'public void payFailed()', status: 'failed' }),
      record({ id: 'r-cancel', method_signature: 'public void payCancel()', status: 'cancelled' }),
      record({
        id: 'r-lost',
        method_signature: 'public void payLost()',
        status: 'runtime_disconnected',
      }),
      record({ id: 'r-args', method_signature: 'public void payArgs()', status: 'param_error' }),
    ]
    const wrapper = mountHistory(records)
    const cases: Array<[string, string, string]> = [
      ['business_exception', 'payBiz()', 'payOk()'],
      ['timeout', 'payTimeout()', 'payBiz()'],
      ['failed', 'payFailed()', 'payTimeout()'],
      ['cancelled', 'payCancel()', 'payFailed()'],
      ['disconnected', 'payLost()', 'payCancel()'],
      ['param_error', 'payArgs()', 'payLost()'],
    ]
    for (const [value, shown, hidden] of cases) {
      selectStatus(value)
      await vi.waitFor(() => {
        const text = document.body.textContent ?? ''
        expect(text).toContain(shown)
        expect(text).not.toContain(hidden)
      })
    }
    wrapper.unmount()
  })

  it('超过 50 条分页展示，显示更多后追加', async () => {
    const records = Array.from({ length: 55 }, (_, i) =>
      record({
        id: `r-${i}`,
        method_signature: `public void method${String(i).padStart(2, '0')}()`,
      }),
    )
    const wrapper = mountHistory(records)
    const limit = document.body.querySelector('[data-testid="java6-history-limit"]')?.textContent ?? ''
    expect(limit).toContain('显示 50 / 55 条')
    expect(document.body.textContent).toContain('method49()')
    expect(document.body.textContent).not.toContain('method50()')
    const more = document.body.querySelector('[data-testid="java6-history-more"]') as HTMLButtonElement
    expect(more).not.toBeNull()
    more.click()
    await vi.waitFor(() => {
      expect(document.body.textContent).toContain('method54()')
      expect(document.body.querySelector('[data-testid="java6-history-more"]')).toBeNull()
    })
    wrapper.unmount()
  })

  it('展开详情：参数与异常中的明文凭据脱敏', async () => {
    const wrapper = mountHistory([
      record({
        id: 'r-secret',
        arguments: [{ token: 'raw-token', username: 'alice' }],
        exception: exception({
          message: 'token=abc123 password: p@ss',
          stack_trace: ['at com.example.WalletService.deposit(WalletService.java:20)'],
        }),
      }),
    ])
    const item = document.body.querySelector('[data-testid="java-history-list"] article') as HTMLElement
    item.click()
    await vi.waitFor(() => {
      const text = document.body.textContent ?? ''
      expect(text).toContain('token=******')
      expect(text).toContain('password=******')
      expect(text).not.toContain('abc123')
      expect(text).not.toContain('p@ss')
      expect(text).not.toContain('raw-token')
      expect(text).toContain('alice')
    })
    wrapper.unmount()
  })

  it('删除单条与确认清空都调用持久化命令并通知刷新', async () => {
    const wrapper = mountHistory([record({ id: 'r-del' })])
    const trash = document.body.querySelector('button[title="删除"]') as HTMLButtonElement
    expect(trash).not.toBeNull()
    trash.click()
    await vi.waitFor(() => {
      expect(deleteJavaInvocation).toHaveBeenCalledWith('r-del')
      expect(wrapper.emitted('changed')).toHaveLength(1)
    })

    const clearButton = [...document.body.querySelectorAll('button')].find((b) =>
      b.textContent?.includes('清空历史'),
    ) as HTMLButtonElement | undefined
    expect(clearButton).toBeDefined()
    clearButton?.click()
    const confirmButton = await vi.waitFor(() => {
      const found = [...document.body.querySelectorAll('button')].find((b) =>
        b.textContent?.includes('清空该项目全部调用历史？'),
      ) as HTMLButtonElement | undefined
      expect(found).toBeDefined()
      return found as HTMLButtonElement
    })
    confirmButton.click()
    await vi.waitFor(() => {
      expect(clearJavaHistory).toHaveBeenCalledTimes(1)
      expect(wrapper.emitted('changed')).toHaveLength(2)
    })
    wrapper.unmount()
  })
})
