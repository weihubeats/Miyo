/**
 * 网络与代理：地址框不能藏在开关后面（issue #235）。
 * 开关关闭时地址可见；空地址或非法协议不能把开关打开，也不写后端。
 */
import { mount, flushPromises } from '@vue/test-utils'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { nextTick } from 'vue'
import SettingsDialog from '@/domains/workspace/components/SettingsDialog.vue'
import { useLocaleStore } from '@/stores/locale'

const setHttpProxy = vi.fn(async () => undefined)

vi.mock('@/composables/useMiyoApi.ts', () => ({
  useMiyoApi: () =>
    new Proxy(
      {},
      {
        get(_target, prop) {
          if (prop === 'getHttpProxy') return async () => null
          if (prop === 'setHttpProxy') return setHttpProxy
          if (prop === 'getTlsSettings') return async () => ({ identityPath: '', acceptInvalidCerts: false })
          if (prop === 'getProjects') return async () => []
          if (prop === 'listSeqCounters') return async () => []
          if (prop === 'getActiveProject') return async () => null
          return async () => null
        },
      },
    ),
}))

vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn() }))
vi.mock('@tauri-apps/plugin-opener', () => ({ revealItemInDir: vi.fn() }))
vi.mock('@tauri-apps/plugin-process', () => ({ relaunch: vi.fn() }))

function buttonNamed(name: string): HTMLButtonElement {
  const found = [...document.querySelectorAll('button')].find((b) => b.textContent?.includes(name) || b.getAttribute('aria-label') === name)
  if (!found) throw new Error(`找不到按钮「${name}」`)
  return found as HTMLButtonElement
}

async function openNetwork() {
  const wrapper = mount(SettingsDialog, { attachTo: document.body })
  await flushPromises()
  buttonNamed('网络与代理').click()
  await nextTick()
  return wrapper
}

describe('SettingsDialog 代理地址', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    useLocaleStore().setMode('zh')
    setHttpProxy.mockClear()
    document.body.innerHTML = ''
  })

  it('开关关闭时地址框仍然可见', async () => {
    const wrapper = await openNetwork()
    const input = document.querySelector('input[placeholder="http://127.0.0.1:7890"]') as HTMLInputElement
    expect(input).toBeTruthy()
    expect(input.value).toBe('')
    expect(buttonNamed('启用代理').getAttribute('aria-checked')).toBe('false')
    wrapper.unmount()
  })

  it('空地址点开关不启用、不写后端', async () => {
    const wrapper = await openNetwork()
    buttonNamed('启用代理').click()
    await flushPromises()
    expect(setHttpProxy).not.toHaveBeenCalled()
    expect(buttonNamed('启用代理').getAttribute('aria-checked')).toBe('false')
    wrapper.unmount()
  })

  it('填好地址后再开开关，才把地址交给后端', async () => {
    const wrapper = await openNetwork()
    const input = document.querySelector('input[placeholder="http://127.0.0.1:7890"]') as HTMLInputElement
    input.value = 'http://127.0.0.1:7890'
    input.dispatchEvent(new Event('input'))
    input.dispatchEvent(new Event('change'))
    await flushPromises()
    expect(setHttpProxy).not.toHaveBeenCalled()

    buttonNamed('启用代理').click()
    await flushPromises()
    expect(setHttpProxy).toHaveBeenCalledWith('http://127.0.0.1:7890')
    expect(buttonNamed('启用代理').getAttribute('aria-checked')).toBe('true')
    wrapper.unmount()
  })

  it('协议不对时开关保持关闭', async () => {
    const wrapper = await openNetwork()
    const input = document.querySelector('input[placeholder="http://127.0.0.1:7890"]') as HTMLInputElement
    input.value = '127.0.0.1:7890'
    input.dispatchEvent(new Event('input'))
    buttonNamed('启用代理').click()
    await flushPromises()
    expect(setHttpProxy).not.toHaveBeenCalled()
    expect(buttonNamed('启用代理').getAttribute('aria-checked')).toBe('false')
    wrapper.unmount()
  })
})
