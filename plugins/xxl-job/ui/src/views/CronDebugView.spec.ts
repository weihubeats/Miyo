import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, mount } from '@vue/test-utils'
import AppSelect from '../components/AppSelect.vue'
import { setLocale } from '../i18n'
import { activeInstanceId, instances } from '../stores/instances'

const nextTriggerTime = vi.fn()
vi.mock('../services/api', () => ({
  jobApi: { nextTriggerTime: (...args: unknown[]) => nextTriggerTime(...args) },
}))

import CronDebugView from './CronDebugView.vue'

describe('CronDebugView', () => {
  beforeEach(() => {
    vi.useFakeTimers()
    vi.setSystemTime(new Date('2026-12-29T10:00:00Z'))
    setLocale('zh')
    nextTriggerTime.mockReset()
    nextTriggerTime.mockResolvedValue({
      times: [
        '2026-12-30 02:00:00',
        '2026-12-31 02:00:00',
        '2027-01-01 02:00:00',
        '2027-01-02 02:00:00',
        '2027-01-03 02:00:00',
      ],
    })
    instances.value = [
      {
        instance_id: 'prod',
        name: '生产 Admin',
        base_url: 'http://127.0.0.1:8080',
        username: 'admin',
        xxl_job_version: 'auto',
        timeout_ms: 5000,
        https: { verify_tls: true },
        is_default: true,
        is_production: false,
        has_password: true,
        authenticated: true,
        session_expired: false,
        state: 'authenticated',
        created_at_ms: 1,
        updated_at_ms: 1,
      },
    ]
    activeInstanceId.value = 'prod'
  })

  afterEach(() => {
    vi.useRealTimers()
  })

  it('shows Admin and local next run times after validation', async () => {
    const wrapper = mount(CronDebugView)
    const zoneSelect = wrapper.findAllComponents(AppSelect)[0]
    zoneSelect.vm.$emit('update:modelValue', 'Asia/Shanghai')
    await wrapper.vm.$nextTick()
    await vi.advanceTimersByTimeAsync(500)
    await flushPromises()
    expect(nextTriggerTime).toHaveBeenCalledWith('prod', 'CRON', '0 0/5 * * * ?', expect.anything())
    const cards = wrapper.findAll('.cron-result-card')
    expect(cards).toHaveLength(2)
    expect(cards[0].text()).toContain('2026-12-30 02:00:00')
    expect(cards[1].text()).toContain('Asia/Shanghai')
  })

  it('marks local and Admin errors for an invalid expression', async () => {
    const wrapper = mount(CronDebugView)
    await vi.advanceTimersByTimeAsync(500)
    await flushPromises()
    nextTriggerTime.mockRejectedValueOnce(new Error('invalid cron'))
    await wrapper.find('.cron-debug-expression').setValue('0 61 2 * * ?')
    await vi.advanceTimersByTimeAsync(500)
    await flushPromises()
    expect(wrapper.text()).toContain('Cron 表达式无效')
    expect(wrapper.text()).toContain('Admin 校验失败')
  })
})
