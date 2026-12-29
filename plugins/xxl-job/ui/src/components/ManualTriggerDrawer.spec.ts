import { beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, mount } from '@vue/test-utils'
import { setLocale } from '../i18n'
import { activeInstanceId, instances } from '../stores/instances'

const trigger = vi.fn()
vi.mock('../services/api', () => ({
  jobApi: { trigger: (...args: unknown[]) => trigger(...args) },
}))

import ManualTriggerDrawer from './ManualTriggerDrawer.vue'

const job = {
  id: 301,
  name: '订单同步',
  jobDesc: '订单同步',
  jobGroup: 1,
  executorHandler: 'orderSyncHandler',
  executorParam: '',
}

describe('ManualTriggerDrawer', () => {
  beforeEach(() => {
    trigger.mockReset()
    setLocale('zh')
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
        is_production: true,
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

  it('warns on a production instance and submits the trigger request', async () => {
    trigger.mockResolvedValue('trigger accepted')
    const wrapper = mount(ManualTriggerDrawer, {
      props: { open: true, instanceId: 'prod', job },
    })
    expect(wrapper.text()).toContain('当前为生产实例')
    await wrapper.find('textarea').setValue('{"source":"test"}')
    await wrapper.find('.job-editor__footer .btn--primary').trigger('click')
    await flushPromises()
    expect(trigger).toHaveBeenCalledWith('prod', 301, '{"source":"test"}', '')
    expect(wrapper.find('.trigger-result--success').exists()).toBe(true)
    expect(wrapper.text()).toContain('触发请求已提交')
  })

  it('keeps the drawer open and displays failures', async () => {
    trigger.mockRejectedValue(Object.assign(new Error('no executor'), { code: 'ADMIN_BUSINESS_ERROR' }))
    const wrapper = mount(ManualTriggerDrawer, {
      props: { open: true, instanceId: 'prod', job },
    })
    await wrapper.find('.job-editor__footer .btn--primary').trigger('click')
    await flushPromises()
    expect(wrapper.find('.trigger-result--error').exists()).toBe(true)
    expect(wrapper.text()).toContain('ADMIN_BUSINESS_ERROR')
  })
})
