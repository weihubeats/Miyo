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
import type { MarketEntryView } from '@/types/generated/MarketEntryView'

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


describe('PluginsView 市场模式', () => {
  const entries: MarketEntryView[] = [
    {
      id: 'com.miyo.java-debug',
      name: 'Java 方法调试',
      version: '0.1.0',
      authors: ['Miyo'],
      description: 'Java 调试插件',
      category: 'debuggers',
      permissions: ['std.storage', 'java.runtime.attach'],
      min_app_version: '0.0.86',
      sdk_version: 1,
      changelog: 'Java Debug 2.0',
      download_url: '',
      downloads: null,
    },
    {
      id: 'com.miyo.kafka',
      name: 'Kafka 调试',
      version: '0.1.3',
      authors: ['Miyo'],
      description: 'Kafka 调试与消费组观察',
      category: 'messaging',
      permissions: ['std.storage', 'runtime.process.start'],
      min_app_version: '0.0.86',
      sdk_version: 1,
      changelog: '0.1.3 统一下拉组件',
      download_url: '',
      downloads: { 'macos-arm64': 'https://example.test/kafka.miyo' },
    },
    {
      id: 'com.miyo.xxl-job',
      name: 'XXL-JOB 管理工作台',
      version: '0.0.1',
      authors: ['XXL-JOB Team'],
      description: 'XXL-JOB 调度管理工作台',
      category: 'scheduling',
      permissions: ['std.storage'],
      min_app_version: '0.0.86',
      sdk_version: 1,
      changelog: '0.0.1 首个独立发布',
      download_url: '',
      downloads: { 'macos-arm64': 'https://example.test/xxl.miyo' },
    },
  ]

  async function mountMarket() {
    const catalog = [
      {
        manifest: javaView({ manifest: { min_app_version: '0.0.86' } }).manifest,
        source: 'builtin',
        installed: false,
        installed_version: null,
        compatible: true,
      },
    ]
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd.endsWith('plugin_list_installed')) return []
      if (cmd.endsWith('plugin_list_catalog')) return catalog
      if (cmd.endsWith('plugin_market_index')) {
        return {
          schemaVersion: 1,
          updated_at: '2027-01-01',
          trust: 'official',
          platform: 'macos-arm64',
          plugins: entries,
        }
      }
      throw new Error(`unexpected ${cmd}`)
    })
    const wrapper = mount(PluginsView, {
      attachTo: document.body,
      global: { plugins: [router] },
    })
    await vi.waitFor(() => expect(invokeMock).toHaveBeenCalled())
    await wrapper.find('button.seg-item[data-value="market"]').trigger('click')
    await vi.waitFor(() => expect(wrapper.findAll('.pmc')).toHaveLength(3))
    return wrapper
  }

  it('市场列表支持名称、ID、作者搜索，分类筛选、无结果与清空恢复', async () => {
    const wrapper = await mountMarket()
    const search = wrapper.find('input[placeholder*="搜索插件"]')

    await search.setValue('XXL-JOB')
    await vi.waitFor(() => expect(wrapper.findAll('.pmc')).toHaveLength(1))
    expect(wrapper.find('.pmc-name').text()).toBe('XXL-JOB 管理工作台')

    await search.setValue('com.miyo.kafka')
    await vi.waitFor(() => expect(wrapper.findAll('.pmc')).toHaveLength(1))
    expect(wrapper.find('.pmc-name').text()).toBe('Kafka 调试')

    await search.setValue('XXL-JOB Team')
    await vi.waitFor(() => expect(wrapper.findAll('.pmc')).toHaveLength(1))
    expect(wrapper.find('.pmc-name').text()).toBe('XXL-JOB 管理工作台')

    await search.setValue('no-such-plugin')
    await vi.waitFor(() => expect(wrapper.find('.es-title').text()).toBe('没有匹配的插件'))
    await wrapper.find('.es-actions button').trigger('click')
    await vi.waitFor(() => expect(wrapper.findAll('.pmc')).toHaveLength(3))

    await wrapper.findAll('.pmf-chip').find((el) => el.text() === '消息队列')!.trigger('click')
    await vi.waitFor(() => expect(wrapper.findAll('.pmc')).toHaveLength(1))
    expect(wrapper.find('.pmc-name').text()).toBe('Kafka 调试')
    wrapper.unmount()
  })

  it('内置/独立类型、权限摘要与市场详情抽屉数据来自 MarketEntryView', async () => {
    const wrapper = await mountMarket()
    const cards = wrapper.findAll('.pmc')
    expect(cards[0]!.find('.pmc-type').text()).toBe('随应用内置')
    expect(cards[1]!.find('.pmc-type').text()).toBe('独立插件')
    expect(cards[0]!.find('.pps-summary').text()).toBe('权限 2 项 · 高风险 1 项')

    await cards[1]!.find('.pmc-detail-link').trigger('click')
    await vi.waitFor(() => expect(document.body.querySelector('.pmd')).toBeTruthy())
    const drawer = document.body.querySelector('.pmd')!
    expect(drawer.textContent).toContain('Kafka 调试')
    expect(drawer.textContent).toContain('com.miyo.kafka')
    expect(drawer.textContent).toContain('Kafka 调试与消费组观察')
    expect(drawer.textContent).toContain('0.1.3 统一下拉组件')
    expect(drawer.textContent).toContain('macos-arm64')
    wrapper.unmount()
  })
})
