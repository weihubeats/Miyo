/**
 * 公共浮层组件（Modal / Drawer）交互与可访问性回归：
 * - 标题栏 / 内容区 / 底部操作三段的 ARIA 角色与语义；
 * - 打开后焦点进入、关闭后焦点归还触发元素；
 * - Esc 走全局 escStack 关闭；
 * - Tab 焦点陷阱圈定在对话框内。
 */
import { mount } from '@vue/test-utils'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { nextTick } from 'vue'
import Modal from '@/components/ui/Modal.vue'
import Drawer from '@/components/ui/Drawer.vue'
import { useLocaleStore } from '@/stores/locale'

async function flush(): Promise<void> {
  await nextTick()
  await nextTick()
}

beforeEach(() => {
  setActivePinia(createPinia())
  useLocaleStore().setMode('zh')
})

afterEach(() => {
  document.body.innerHTML = ''
})

describe('Modal 交互契约', () => {
  it('渲染标题 / 内容 / 底部操作，并带 dialog ARIA 语义', async () => {
    const wrapper = mount(Modal, {
      props: { open: true, title: '编辑项目' },
      slots: {
        default: '<p class="body-text">内容</p>',
        footer: '<button class="ok">保存</button>',
      },
      attachTo: document.body,
    })
    await flush()

    const dialog = document.body.querySelector('[role="dialog"]')
    expect(dialog).toBeTruthy()
    expect(dialog?.getAttribute('aria-modal')).toBe('true')
    const titleId = dialog?.getAttribute('aria-labelledby')
    expect(titleId).toBeTruthy()
    expect(document.getElementById(titleId!)?.textContent).toBe('编辑项目')
    expect(document.querySelector('.body-text')?.textContent).toBe('内容')
    expect(document.querySelector('.m-foot .ok')).toBeTruthy()

    wrapper.unmount()
  })

  it('打开时焦点进入、Esc 关闭并把焦点还给触发元素', async () => {
    const trigger = document.createElement('button')
    trigger.textContent = '打开'
    document.body.appendChild(trigger)
    trigger.focus()
    expect(document.activeElement).toBe(trigger)

    const wrapper = mount(Modal, {
      props: { open: true, title: '确认' },
      slots: { default: '<button class="first">第一项</button>' },
      attachTo: document.body,
    })
    await flush()
    expect(document.activeElement?.getAttribute('aria-label')).toBe('关闭')

    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    await flush()
    expect(wrapper.emitted('update:open')?.[0]).toEqual([false])
    expect(wrapper.emitted('close')).toHaveLength(1)

    await wrapper.setProps({ open: false })
    await flush()
    expect(document.activeElement).toBe(trigger)

    wrapper.unmount()
  })

  it('Tab 焦点陷阱：末尾项 Tab 回到首个可聚焦元素', async () => {
    const wrapper = mount(Modal, {
      props: { open: true, title: '焦点' },
      attachTo: document.body,
    })
    await flush()

    const dialog = document.body.querySelector<HTMLElement>('[role="dialog"]')!
    const last = dialog.querySelector<HTMLElement>('.m-head button:last-of-type')
    expect(last).toBeTruthy()
    last!.focus()

    const event = new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true })
    dialog.dispatchEvent(event)
    await flush()
    expect(event.defaultPrevented).toBe(true)
    expect(document.activeElement?.getAttribute('aria-label')).toBe('关闭')

    wrapper.unmount()
  })
})

describe('Drawer 交互契约', () => {
  it('带头部 / 底部区域并可经 Esc 关闭，焦点归还', async () => {
    const trigger = document.createElement('button')
    document.body.appendChild(trigger)
    trigger.focus()

    const wrapper = mount(Drawer, {
      props: { open: true, title: '场景详情' },
      slots: { default: '<p class="drawer-body">内容</p>' },
      attachTo: document.body,
    })
    await flush()
    expect(document.body.querySelector('.drawer-body')?.textContent).toBe('内容')
    expect(document.body.querySelector('[role="dialog"]')?.getAttribute('aria-modal')).toBe('true')

    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    await flush()
    expect(wrapper.emitted('update:open')?.[0]).toEqual([false])

    await wrapper.setProps({ open: false })
    await flush()
    expect(document.activeElement).toBe(trigger)

    wrapper.unmount()
  })
})
