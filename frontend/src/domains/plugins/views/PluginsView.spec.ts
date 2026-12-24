/**
 * 本地 / 远程包安装后的启用交互回归：
 * 检视弹窗默认勾选「安装后立即启用」，装完自动补 enable，Toast 与真实状态一致；
 * 取消勾选则仅安装；启用失败给出明确告警与一键重试入口。
 */
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import router from '@/router'
import PluginsView from './PluginsView.vue'
import { useLocaleStore } from '@/stores/locale'
import { useToast } from '@/composables/useToast'
import { usePluginManager } from '@/plugins/manager'
import { javaView } from '@/testUtils/pluginFixture'

const { invokeMock, openMock } = vi.hoisted(() => ({
  invokeMock: vi.fn(),
  openMock: vi.fn(),
}))
vi.mock('@tauri-apps/api/core', () => ({ invoke: invokeMock }))
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: openMock }))

const PACKAGE_PATH = '/tmp/miyo-kafka-ui.miyo'
const inspectionInfo = {
  manifest: javaView({ manifest: { permissions: ['std.storage', 'std.log', 'std.events'] } }).manifest,
  integrity: 'a'.repeat(64),
  signed: true,
  origin: 'package',
}

function installedView(enabled: boolean) {
  return javaView({ view: { enabled, state: enabled ? 'enabled' : 'installed', source: 'local' } })
}

/** Modal Teleport 到 body，直接查 body 内的弹窗节点。 */
function modalButton(label: string): HTMLButtonElement | undefined {
  return [...document.body.querySelectorAll<HTMLButtonElement>('.m-foot button')].find(
    (b) => b.textContent?.trim() === label,
  )
}
function enableAfterCheckbox(): HTMLInputElement | undefined {
  return [...document.body.querySelectorAll<HTMLInputElement>('label.pg-trust input[type="checkbox"]')].find(
    (el) => el.parentElement?.textContent?.includes('安装后立即启用'),
  )
}

beforeEach(() => {
  vi.clearAllMocks()
  invokeMock.mockReset()
  openMock.mockReset()
  document.body.innerHTML = ''
  setActivePinia(createPinia())
  useLocaleStore().setMode('zh')
  useToast().clearAll()
  for (const route of router.getRoutes()) {
    if (String(route.name).startsWith('plugin-')) router.removeRoute(String(route.name))
  }
  let installed: ReturnType<typeof installedView>[] = []
  invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
    if (cmd.endsWith('plugin_list_installed')) return installed
    if (cmd.endsWith('plugin_list_catalog')) return []
    if (cmd.endsWith('plugin_market_index')) return { plugins: [], trust: 'unsigned' }
    if (cmd.endsWith('plugin_inspect_package')) return inspectionInfo
    if (cmd.endsWith('plugin_install_from_path')) {
      installed = [installedView(false)]
      return installed[0]
    }
    if (cmd.endsWith('plugin_set_enabled')) {
      installed = [installedView(args?.enabled === true)]
      return installed[0]
    }
    throw new Error(`unexpected ${cmd}`)
  })
  openMock.mockResolvedValue(PACKAGE_PATH)
})

async function openInspectModal() {
  const wrapper = mount(PluginsView, {
    attachTo: document.body,
    global: { plugins: [router] },
  })
  await wrapper.find('button[title="从本地 .miyo 包安装"]').trigger('click')
  await vi.waitFor(() => expect(enableAfterCheckbox()).toBeTruthy())
  return wrapper
}

describe('PluginsView 本地包安装启用交互', () => {
  it('默认勾选安装后立即启用：装完自动 enable，Toast 与真实状态一致', async () => {
    const wrapper = await openInspectModal()
    expect(enableAfterCheckbox()?.checked).toBe(true)
    expect(modalButton('安装并启用')).toBeTruthy()

    modalButton('安装并启用')!.click()
    await vi.waitFor(() =>
      expect(useToast().toasts.value.map((t) => t.title)).toContain(
        '已安装并启用「Java 方法调试」',
      ),
    )
    expect(invokeMock).toHaveBeenCalledWith(
      expect.stringContaining('plugin_install_from_path'),
      expect.anything(),
    )
    expect(invokeMock).toHaveBeenCalledWith(
      expect.stringContaining('plugin_set_enabled'),
      { id: inspectionInfo.manifest.id, enabled: true },
    )
    expect(usePluginManager().installedList[0]?.view.enabled).toBe(true)
    wrapper.unmount()
  })

  it('取消勾选后仅安装：不触发 enable，Toast 明确标注未启用', async () => {
    const wrapper = await openInspectModal()
    const checkbox = enableAfterCheckbox()!
    checkbox.checked = false
    checkbox.dispatchEvent(new Event('change'))
    await vi.waitFor(() => expect(modalButton('仅安装')).toBeTruthy())

    modalButton('仅安装')!.click()
    await vi.waitFor(() =>
      expect(useToast().toasts.value.map((t) => t.title)).toContain(
        '已安装「Java 方法调试」，未启用',
      ),
    )
    expect(invokeMock).toHaveBeenCalledWith(
      expect.stringContaining('plugin_install_from_path'),
      expect.anything(),
    )
    expect(invokeMock).not.toHaveBeenCalledWith(
      expect.stringContaining('plugin_set_enabled'),
      expect.anything(),
    )
    expect(usePluginManager().installedList[0]?.view.enabled).toBe(false)
    wrapper.unmount()
  })

  it('安装成功但启用失败：不谎报已启用，给出告警与重试入口', async () => {
    invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      if (cmd.endsWith('plugin_list_installed')) return [installedView(false)]
      if (cmd.endsWith('plugin_list_catalog')) return []
      if (cmd.endsWith('plugin_market_index')) return { plugins: [], trust: 'unsigned' }
      if (cmd.endsWith('plugin_inspect_package')) return inspectionInfo
      if (cmd.endsWith('plugin_install_from_path')) return installedView(false)
      if (cmd.endsWith('plugin_set_enabled') && args?.enabled === true) {
        throw new Error('文件完整性复核失败')
      }
      throw new Error(`unexpected ${cmd}`)
    })
    const wrapper = await openInspectModal()
    modalButton('安装并启用')!.click()
    await vi.waitFor(() =>
      expect(useToast().toasts.value.map((t) => t.title)).toContain(
        '已安装「Java 方法调试」，但启用失败',
      ),
    )
    const warning = useToast().toasts.value.find((t) => t.title.includes('启用失败'))!
    expect(warning.message).toContain('文件完整性复核失败')
    expect(warning.action?.label).toBe('启用插件')
    expect(useToast().toasts.value.map((t) => t.title)).not.toContain('已安装并启用「Java 方法调试」')
    wrapper.unmount()
  })
})
