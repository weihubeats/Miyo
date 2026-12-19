/**
 * JavaRemoteDebugPanel 单测：诚实标注底层未支持，不伪造连接成功；引导入口可跳转。
 */
import { beforeEach, describe, expect, it } from 'vitest'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import JavaRemoteDebugPanel from './components/JavaRemoteDebugPanel.vue'
import { useLocaleStore } from '@/stores/locale'

beforeEach(() => {
  setActivePinia(createPinia())
  useLocaleStore().setMode('zh')
})

describe('JavaRemoteDebugPanel', () => {
  it('明确展示「界面已就绪 / 底层尚未支持」，不提供伪造连接按钮', () => {
    const wrapper = mount(JavaRemoteDebugPanel)
    expect(wrapper.get('[data-testid="java-remote-unsupported"]').text()).toContain('尚未接入')
    const text = wrapper.text()
    expect(text).toContain('界面已就绪')
    expect(text).toContain('底层尚未支持')
    // 不出现任何「已连接」或可点击的「连接」成功状态
    expect(text).not.toContain('已连接')
  })

  it('引导跳转到本地进程 / Runtime SDK', async () => {
    const wrapper = mount(JavaRemoteDebugPanel)
    await wrapper.get('[data-testid="java-remote-go-attach"]').trigger('click')
    await wrapper.get('[data-testid="java-remote-go-runtime"]').trigger('click')
    expect(wrapper.emitted('go-attach')).toBeTruthy()
    expect(wrapper.emitted('go-runtime')).toBeTruthy()
  })
})
