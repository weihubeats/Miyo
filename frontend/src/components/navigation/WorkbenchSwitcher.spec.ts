/**
 * WorkbenchSwitcher 测试：核心工作台跳转、插件动态入口 / 停用 / 卸载、
 * 深链激活、离开守卫（未保存确认）、连续快速切换与返回历史。
 */
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import router from '@/router'
import WorkbenchSwitcher from '@/components/navigation/WorkbenchSwitcher.vue'
import { useLocaleStore } from '@/stores/locale'
import { usePluginManager } from '@/plugins/manager'
import { JAVA_DEBUG_PLUGIN_ID, javaView } from '@/testUtils/pluginFixture'

const { invokeMock } = vi.hoisted(() => ({ invokeMock: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke: invokeMock }))
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => {}) }))

beforeEach(async () => {
  vi.clearAllMocks()
  invokeMock.mockReset()
  setActivePinia(createPinia())
  useLocaleStore().setMode('zh')
  for (const route of router.getRoutes()) {
    if (String(route.name).startsWith('plugin-')) router.removeRoute(String(route.name))
  }
  await router.push('/projects')
})

function mountSwitcher(props: Record<string, unknown> = {}): ReturnType<typeof mount> {
  return mount(WorkbenchSwitcher, { props, global: { plugins: [router] } })
}

async function openMenu(wrapper: ReturnType<typeof mount>): Promise<void> {
  await wrapper.find('.wb-trigger').trigger('click')
  await flushPromises()
  if (!wrapper.find('.wb-menu').exists()) {
    await wrapper.find('.wb-trigger').trigger('click')
    await flushPromises()
  }
}

function itemByText(wrapper: ReturnType<typeof mount>, text: string) {
  const item = wrapper.findAll('.wb-item').find((b) => b.text().includes(text))
  expect(item, text).toBeTruthy()
  return item!
}

describe('WorkbenchSwitcher 工作台切换', () => {
  it('核心工作台菜单完整，点击切换路由并保留返回历史', async () => {
    await router.push('/workspace')
    const wrapper = mountSwitcher()
    expect(wrapper.find('.wb-trigger-label').text()).toBe('API 调试')

    await openMenu(wrapper)
    const labels = wrapper.findAll('.wb-item .wb-item-label').map((n) => n.text())
    expect(labels).toEqual(['项目', 'API 调试', '集成测试', '实时调试', 'AI 自动化测试', '插件中心'])

    await itemByText(wrapper, '集成测试').trigger('click')
    await vi.waitFor(() => expect(router.currentRoute.value.path).toBe('/integration'), { timeout: 5000 })
    await flushPromises()
    // 菜单关闭，原页成为返回历史（浏览器 / Tauri 返回不回归）
    expect(wrapper.find('.wb-menu').exists()).toBe(false)
    expect(router.options.history.state.back).toBe('/workspace')
    wrapper.unmount()
  })

  it('带通用标签时触发器显示「工作台」，避免与页面标题重复', async () => {
    await router.push('/plugins')
    const wrapper = mountSwitcher({ genericLabel: true })
    expect(wrapper.find('.wb-trigger-label').text()).toBe('工作台')
    expect(wrapper.find('.wb-trigger').attributes('aria-label')).toBe('切换工作台')
    wrapper.unmount()
  })

  it('深链直开识别当前工作台并高亮对应菜单项', async () => {
    await router.push('/ai-test')
    const wrapper = mountSwitcher()
    expect(wrapper.find('.wb-trigger-label').text()).toBe('AI 自动化测试')
    await openMenu(wrapper)
    const active = wrapper.findAll('.wb-item.active')
    expect(active).toHaveLength(1)
    expect(active[0]!.text()).toContain('AI 自动化测试')
    expect(active[0]!.attributes('aria-checked')).toBe('true')
    wrapper.unmount()
  })

  it('插件已启用时动态展示工作台入口，停用 / 卸载后自动消失', async () => {
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd.endsWith('plugin_list_installed')) return [javaView()]
      if (cmd.endsWith('plugin_set_enabled')) {
        return javaView({ view: { enabled: false, state: 'installed' } })
      }
      throw new Error(`unexpected ${cmd}`)
    })
    const manager = usePluginManager()
    await manager.boot()
    await vi.waitFor(() => expect(manager.isActive(JAVA_DEBUG_PLUGIN_ID)).toBe(true))

    const wrapper = mountSwitcher()
    await openMenu(wrapper)
    expect(wrapper.text()).toContain('插件工作台')
    expect(wrapper.text()).toContain('Java 方法调试')

    await manager.disable(JAVA_DEBUG_PLUGIN_ID)
    await flushPromises()
    expect(wrapper.text()).not.toContain('Java 方法调试')
    wrapper.unmount()
  })

  it('插件卸载后入口移除且旧路由不可解析', async () => {
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd.endsWith('plugin_list_installed')) return [javaView()]
      if (cmd.endsWith('plugin_uninstall')) return null
      throw new Error(`unexpected ${cmd}`)
    })
    const manager = usePluginManager()
    await manager.boot()
    await vi.waitFor(() => expect(manager.isActive(JAVA_DEBUG_PLUGIN_ID)).toBe(true))
    expect(router.resolve('/java-debug').matched.length).toBe(1)

    const wrapper = mountSwitcher()
    await openMenu(wrapper)
    expect(itemByText(wrapper, 'Java 方法调试')).toBeTruthy()

    await manager.uninstall(JAVA_DEBUG_PLUGIN_ID)
    await flushPromises()
    expect(wrapper.text()).not.toContain('Java 方法调试')
    expect(router.resolve('/java-debug').matched.length).toBe(0)
    wrapper.unmount()
  })

  it('页面离开守卫仍然生效：被拒绝时不离开当前工作台', async () => {
    let blocked = true
    const guard = router.beforeEach((to) => {
      if (blocked && to.path === '/integration') return false
      return true
    })
    await router.push('/workspace')
    const wrapper = mountSwitcher()
    await openMenu(wrapper)
    await itemByText(wrapper, '集成测试').trigger('click')
    await flushPromises()
    expect(router.currentRoute.value.path).toBe('/workspace')

    blocked = false
    await openMenu(wrapper)
    await itemByText(wrapper, '集成测试').trigger('click')
    await vi.waitFor(() => expect(router.currentRoute.value.path).toBe('/integration'))
    guard()
    wrapper.unmount()
  })

  it('连续快速切换：最后一次目标生效且不残留打开菜单', async () => {
    await router.push('/workspace')
    const wrapper = mountSwitcher()
    await openMenu(wrapper)
    await itemByText(wrapper, '集成测试').trigger('click')
    await openMenu(wrapper)
    await itemByText(wrapper, '实时调试').trigger('click')
    await openMenu(wrapper)
    await itemByText(wrapper, 'AI 自动化测试').trigger('click')
    await vi.waitFor(() => expect(router.currentRoute.value.path).toBe('/ai-test'))
    await flushPromises()
    expect(wrapper.find('.wb-menu').exists()).toBe(false)
    wrapper.unmount()
  })

  it('无启用插件时显示空状态，并可跳转到插件市场页签', async () => {
    await router.push('/workspace')
    const wrapper = mountSwitcher()
    await openMenu(wrapper)
    expect(wrapper.text()).toContain('暂无已启用的插件工作台')
    const browse = wrapper.find('.wb-empty-action')
    expect(browse.text()).toContain('浏览插件市场')
    await browse.trigger('click')
    await vi.waitFor(() =>
      expect(router.currentRoute.value.fullPath).toBe('/plugins?tab=market'),
    )
    expect(wrapper.find('.wb-menu').exists()).toBe(false)
    wrapper.unmount()
  })

  it('Esc 与点击外部关闭菜单', async () => {
    await router.push('/workspace')
    const wrapper = mountSwitcher()
    await openMenu(wrapper)
    expect(wrapper.find('.wb-menu').exists()).toBe(true)
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    await flushPromises()
    expect(wrapper.find('.wb-menu').exists()).toBe(false)

    await openMenu(wrapper)
    document.body.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }))
    await flushPromises()
    expect(wrapper.find('.wb-menu').exists()).toBe(false)
    wrapper.unmount()
  })
})
