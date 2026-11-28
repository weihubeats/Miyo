import { describe, expect, it } from 'vitest'
import { classifyRunFailure, classifyStepFailure, firstFailedStep } from '@/utils/failureAnalysis'
import type { ScenarioStepResult } from '@/types/miyoApi.d'

function step(overrides: Partial<ScenarioStepResult>): ScenarioStepResult {
  return {
    endpoint_id: 'e1',
    endpoint_name: '步骤',
    method: 'POST',
    path: '/x',
    ok: false,
    status: 200,
    duration_ms: 1,
    request_error: null,
    outcomes: [],
    step_status: 'failed',
    ...overrides,
  }
}

describe('failureAnalysis', () => {
  it('按请求错误区分超时 / 脚本 / 环境 / 请求失败', () => {
    expect(classifyStepFailure(step({ request_error: '请求超时（30s）' }))).toBe('timeout')
    expect(classifyStepFailure(step({ request_error: '脚本沙箱异常' }))).toBe('script')
    expect(classifyStepFailure(step({ request_error: '环境缺少 base_url' }))).toBe('environment')
    expect(classifyStepFailure(step({ request_error: 'connection refused' }))).toBe('http_request')
  })

  it('断言失败区分状态码与其他断言', () => {
    expect(
      classifyStepFailure(
        step({
          request_error: null,
          outcomes: [{ description: '状态码断言', passed: false, reason: 'mismatch' }],
        }),
      ),
    ).toBe('http_status')
    expect(
      classifyStepFailure(
        step({
          request_error: null,
          outcomes: [{ description: 'JSONPath 值', passed: false, reason: 'mismatch' }],
        }),
      ),
    ).toBe('assertion')
  })

  it('成功 / 取消不算失败；整轮取首个失败步骤', () => {
    expect(classifyStepFailure(step({ step_status: 'success', ok: true }))).toBeNull()
    expect(classifyStepFailure(step({ cancelled: true }))).toBeNull()

    const results: ScenarioStepResult[] = [
      step({ step_status: 'success', ok: true }),
      step({ request_error: 'timeout' }),
    ]
    expect(classifyRunFailure(results)).toBe('timeout')
    expect(firstFailedStep(results)?.index).toBe(1)
  })
})
