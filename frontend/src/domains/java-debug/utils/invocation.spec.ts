/**
 * 任务六纯函数单测：七状态分类 / 错误文本归类 / 堆栈业务优先 /
 * 按类型展示结果 / 大 JSON 预览 / 耗时分段。
 */
import { describe, expect, it } from 'vitest'
import {
  classifyInvocation,
  classifyRecord,
  classifyResponse,
  formatDuration,
  fullStack,
  isArgumentError,
  isDisconnectError,
  isLargeValue,
  previewText,
  prioritizeStack,
  resultKind,
  resultText,
  statusView,
  timingBreakdown,
  type InvocationCategory,
} from '@/domains/java-debug/utils/invocation'

describe('状态分类', () => {
  it('七状态 + idle/running 均有独立文案键与色调', () => {
    const categories: InvocationCategory[] = [
      'idle',
      'running',
      'success',
      'business_exception',
      'timeout',
      'failed',
      'cancelled',
      'disconnected',
      'param_error',
    ]
    const keys = new Set<string>()
    for (const category of categories) {
      const view = statusView(category)
      expect(view.category).toBe(category)
      expect(view.labelKey).toMatch(/^java6?\./)
      expect(view.detailKey).toMatch(/^java6\./)
      expect(view.tone).toBeTruthy()
      keys.add(view.labelKey)
    }
    expect(keys.size).toBe(categories.length)
  })

  it('未知分类退化为失败，不伪装成功', () => {
    expect(statusView('unknown' as InvocationCategory).category).toBe('failed')
  })

  it('响应状态映射：成功 / 超时 / 取消 / 断开', () => {
    expect(classifyInvocation({ status: 'success' })).toBe('success')
    expect(classifyInvocation({ status: 'timeout' })).toBe('timeout')
    expect(classifyInvocation({ status: 'cancelled' })).toBe('cancelled')
    expect(classifyInvocation({ status: 'runtime_disconnected' })).toBe('disconnected')
    expect(classifyInvocation({ status: 'disconnected' })).toBe('disconnected')
  })

  it('failed + exception 归为业务异常；failed 无异常才是链路失败', () => {
    expect(classifyInvocation({ status: 'failed', hasException: true })).toBe('business_exception')
    expect(classifyInvocation({ status: 'failed', hasException: false })).toBe('failed')
  })

  it('显式业务异常 / 参数错误状态原样保留', () => {
    expect(classifyInvocation({ status: 'business_exception', hasResponse: true })).toBe(
      'business_exception',
    )
    expect(classifyInvocation({ status: 'param_error' })).toBe('param_error')
  })

  it('无状态无错误为 idle；invoking 优先于一切', () => {
    expect(classifyInvocation({})).toBe('idle')
    expect(classifyInvocation({ status: 'success', invoking: true })).toBe('running')
    expect(
      classifyInvocation({ status: 'failed', error: 'BAD_ARGUMENTS', invoking: true }),
    ).toBe('running')
  })

  it('错误文本优先归为参数错误 / 连接断开 / 普通失败', () => {
    expect(classifyInvocation({ error: 'BAD_ARGUMENTS: 参数个数不匹配' })).toBe('param_error')
    expect(classifyInvocation({ error: 'argument conversion failed' })).toBe('param_error')
    expect(classifyInvocation({ error: 'socket closed: connection lost' })).toBe('disconnected')
    expect(classifyInvocation({ error: 'no such process' })).toBe('disconnected')
    expect(classifyInvocation({ error: '内部错误' })).toBe('failed')
  })

  it('参数错误判定优先于连接词，避免误分类', () => {
    expect(isArgumentError('BAD_ARGUMENTS: invalid JSON')).toBe(true)
    expect(isArgumentError('参数转换失败')).toBe(true)
    expect(isArgumentError('连接已断开')).toBe(false)
    expect(isDisconnectError('连接已断开')).toBe(true)
    expect(isDisconnectError('no such process')).toBe(true)
    expect(isDisconnectError('参数个数不匹配')).toBe(false)
  })

  it('classifyResponse / classifyRecord 复用同一口径', () => {
    expect(
      classifyResponse(
        { status: 'failed', exception: { exception_type: 'BizException', stack_trace: [], cause_chain: [] } },
      ),
    ).toBe('business_exception')
    expect(classifyResponse(null, 'BAD_ARGUMENTS')).toBe('param_error')
    expect(classifyResponse(null, null, true)).toBe('running')
    expect(classifyRecord({ status: 'failed', exception: null })).toBe('failed')
    expect(
      classifyRecord({
        status: 'failed',
        exception: { exception_type: 'BizException', stack_trace: [], cause_chain: [] },
      }),
    ).toBe('business_exception')
  })
})

describe('异常堆栈业务代码优先', () => {
  const trace = [
    'at com.example.wallet.WalletService.transfer(WalletService.java:88)',
    'at org.springframework.transaction.support.TransactionTemplate.execute(TransactionTemplate.java:140)',
    'at java.lang.reflect.Method.invoke(Method.java:498)',
    'at MyBizHelper.check(MyBizHelper.java:12)',
  ]

  it('业务帧（含项目包前缀）优先，框架 / 运行时分组', () => {
    const groups = prioritizeStack(trace, ['com.example.wallet'])
    expect(groups.business).toEqual([trace[0], trace[3]])
    expect(groups.framework).toEqual([trace[1]])
    expect(groups.runtime).toEqual([trace[2]])
  })

  it('未给项目包时未知类也归业务，完整堆栈保留原分组内容', () => {
    const groups = prioritizeStack(trace)
    expect(groups.business).toEqual([trace[0], trace[3]])
    expect(fullStack(groups)).toHaveLength(trace.length)
    // 完整堆栈按「业务 → 框架 → 运行时」分组顺序输出，业务帧仍在最前。
    expect(fullStack(groups)).toEqual([trace[0], trace[3], trace[1], trace[2]])
  })
})

describe('按类型展示结果', () => {
  it('void / null / 标量 / 数组 / 对象类型可区分', () => {
    expect(resultKind(undefined, true)).toBe('void')
    expect(resultKind(null)).toBe('null')
    expect(resultKind('ok')).toBe('string')
    expect(resultKind(42)).toBe('number')
    expect(resultKind(true)).toBe('boolean')
    expect(resultKind([1, 2])).toBe('array')
    expect(resultKind({ a: 1 })).toBe('object')
  })

  it('结果文本：字符串原样，对象格式化 JSON，循环引用兜底', () => {
    expect(resultText('plain')).toBe('plain')
    expect(resultText(null)).toBe('')
    expect(resultText({ a: 1 })).toBe('{\n  "a": 1\n}')
    const circular: Record<string, unknown> = {}
    circular.self = circular
    expect(resultText(circular)).toBe('[object Object]')
  })
})

describe('大 JSON 安全预览', () => {
  it('超长文本按字符截断并标记截断', () => {
    const preview = previewText('x'.repeat(100), 10)
    expect(preview.truncated).toBe(true)
    expect(preview.text).toHaveLength(10)
    expect(preview.totalChars).toBe(100)
    expect(preview.totalLines).toBe(1)
    expect(isLargeValue('x'.repeat(100), 10)).toBe(true)
  })

  it('超多行按行截断，统计完整行数', () => {
    const preview = previewText([1, 2, 3], 1000, 2)
    expect(preview.truncated).toBe(true)
    expect(preview.totalLines).toBeGreaterThan(2)
    expect(preview.text).toBe('[\n  1,')
  })

  it('小结果原样返回，不触发截断', () => {
    const value = { ok: true }
    const preview = previewText(value)
    expect(preview.truncated).toBe(false)
    expect(preview.text).toBe(resultText(value))
    expect(isLargeValue(value)).toBe(false)
  })
})

describe('耗时分段', () => {
  it('格式化毫秒 / 秒 / 空值', () => {
    expect(formatDuration(null)).toBe('—')
    expect(formatDuration(Number.NaN)).toBe('—')
    expect(formatDuration(0.5)).toBe('0.50 ms')
    expect(formatDuration(12.34)).toBe('12.3 ms')
    expect(formatDuration(1500)).toBe('1.50 s')
  })

  it('总耗时拆为准备 / 调用 / 其它，负数归零', () => {
    expect(timingBreakdown({ duration_ms: 100, prepare_ms: 20, invoke_ms: 70 })).toEqual([
      { key: 'prepare', ms: 20 },
      { key: 'invoke', ms: 70 },
      { key: 'other', ms: 10 },
    ])
    expect(timingBreakdown({ duration_ms: 50, prepare_ms: 80, invoke_ms: 0 })).toEqual([
      { key: 'prepare', ms: 80 },
      { key: 'invoke', ms: 0 },
      { key: 'other', ms: 0 },
    ])
  })
})
