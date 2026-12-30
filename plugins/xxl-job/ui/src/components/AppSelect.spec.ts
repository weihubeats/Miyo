import { describe, expect, it } from 'vitest'
import { mount } from '@vue/test-utils'
import AppSelect from './AppSelect.vue'

const options = [
  { value: 'alpha', label: 'Alpha' },
  { value: 'beta', label: 'Beta' },
  { value: 'gamma', label: 'Gamma' },
]

function mountSelect(overrides: Record<string, unknown> = {}) {
  return mount(AppSelect, {
    props: {
      modelValue: 'alpha',
      options,
      ...overrides,
    },
    global: { stubs: { teleport: true } },
  })
}

describe('AppSelect', () => {
  it('opens and emits update plus change when an option is selected', async () => {
    const wrapper = mountSelect()
    expect(wrapper.text()).toContain('Alpha')
    await wrapper.find('.app-select__trigger').trigger('click')
    expect(wrapper.find('.app-select-menu').exists()).toBe(true)
    const items = wrapper.findAll('.app-select-option')
    expect(items).toHaveLength(3)
    expect(items[0].classes()).toContain('app-select-option--selected')

    await items[1].trigger('click')
    expect(wrapper.emitted('update:modelValue')?.[0]).toEqual(['beta'])
    expect(wrapper.emitted('change')?.[0]).toEqual(['beta'])
    expect(wrapper.find('.app-select-menu').exists()).toBe(false)
  })

  it('supports keyboard navigation and Enter selection', async () => {
    const wrapper = mountSelect()
    const trigger = wrapper.find('.app-select__trigger')
    await trigger.trigger('keydown', { key: 'ArrowDown' })
    expect(wrapper.find('.app-select-menu').exists()).toBe(true)
    await trigger.trigger('keydown', { key: 'ArrowDown' })
    await trigger.trigger('keydown', { key: 'Enter' })
    expect(wrapper.emitted('update:modelValue')?.[0]).toEqual(['beta'])
  })

  it('closes on Escape and outside pointer down', async () => {
    const wrapper = mountSelect()
    const trigger = wrapper.find('.app-select__trigger')
    await trigger.trigger('click')
    expect(wrapper.find('.app-select-menu').exists()).toBe(true)
    await trigger.trigger('keydown', { key: 'Escape' })
    expect(wrapper.find('.app-select-menu').exists()).toBe(false)

    await trigger.trigger('click')
    document.body.dispatchEvent(new Event('pointerdown', { bubbles: true }))
    await wrapper.vm.$nextTick()
    expect(wrapper.find('.app-select-menu').exists()).toBe(false)
    wrapper.unmount()
  })

  it('does not open when disabled', async () => {
    const wrapper = mountSelect({ disabled: true })
    const trigger = wrapper.find('.app-select__trigger')
    expect(trigger.attributes('disabled')).toBeDefined()
    await trigger.trigger('click')
    expect(wrapper.find('.app-select-menu').exists()).toBe(false)
  })
})
