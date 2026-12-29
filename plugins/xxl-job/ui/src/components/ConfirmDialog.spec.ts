import { beforeAll, describe, expect, it } from 'vitest'
import { mount } from '@vue/test-utils'
import { setLocale } from '../i18n'
import ConfirmDialog from './ConfirmDialog.vue'

beforeAll(() => setLocale('zh'))

describe('ConfirmDialog', () => {
  it('shows production warning and emits actions', async () => {
    const wrapper = mount(ConfirmDialog, {
      props: {
        open: true,
        title: 'Delete job',
        message: 'Delete this job?',
        confirmText: 'Delete',
        danger: true,
        production: true,
      },
    })
    expect(wrapper.text()).toContain('生产实例高风险操作')
    const buttons = wrapper.findAll('button')
    expect(buttons).toHaveLength(2)
    await buttons[1].trigger('click')
    await buttons[0].trigger('click')
    expect(wrapper.emitted('confirm')).toHaveLength(1)
    expect(wrapper.emitted('cancel')).toHaveLength(1)
  })

  it('does not render anything when closed and disables while busy', () => {
    const closed = mount(ConfirmDialog, {
      props: { open: false, title: 'x', message: 'y' },
    })
    expect(closed.find('.dialog-backdrop').exists()).toBe(false)
    const busy = mount(ConfirmDialog, {
      props: { open: true, title: 'x', message: 'y', busy: true },
    })
    const buttons = busy.findAll('button')
    expect(buttons.every((button) => button.attributes('disabled') !== undefined)).toBe(true)
  })
})
