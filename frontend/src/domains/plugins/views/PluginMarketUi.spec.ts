import { beforeEach, describe, expect, it, vi } from 'vitest'
import { mount, type VueWrapper } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import router from '@/router'
import PluginsView from './PluginsView.vue'
import { useLocaleStore } from '@/stores/locale'
import { useToast } from '@/composables/useToast'
import { javaManifest, javaView } from '@/testUtils/pluginFixture'
import type { MarketEntryView } from '@/types/generated/MarketEntryView'
import type { PluginCatalogView } from '@/types/generated/PluginCatalogView'

const { invokeMock, openMock } = vi.hoisted(() => ({
  invokeMock: vi.fn(),
  openMock: vi.fn(),
}))
vi.mock('@tauri-apps/api/core', () => ({ invoke: invokeMock }))
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: openMock }))

const javaEntry: MarketEntryView = {
  id: 'com.miyo.java-debug',
  name: 'Java 方法调试',
  version: '0.1.0',
  authors: ['Miyo'],
  description: '来自市场索引的 Java 调试描述',
  category: 'debuggers',
  permissions: [
    'std.storage',
    'std.env.read',
    'std.log',
    'std.events',
    'std.notify',
    'java.process.discover',
    'java.runtime.attach',
    'java.class.inspect',
    'java.method.invoke',
  ],
  min_app_version: '0.0.86',
  sdk_version: 1,
  changelog: '0.1.0 Java Attach 2.0',
  download_url: '',
  downloads: null,
}

const kafkaEntry: MarketEntryView = {
  id: 'com.miyo.kafka',
  name: 'Kafka 调试',
  version: '0.1.3',
  authors: ['Miyo'],
  description: 'Kafka 集群、Topic、消息生产与消费调试工作台',
  category: 'messaging',
  permissions: ['std.storage', 'std.events', 'runtime.process.start', 'runtime.process.stop'],
  min_app_version: '0.0.86',
  sdk_version: 1,
  changelog: '0.1.3 统一下拉组件',
  download_url: '',
  icon: 'data:image/png;base64,AAAA',
  downloads: {
    'macos-arm64': 'https://example.test/kafka-macos-arm64.miyo',
    'linux-x64': 'https://example.test/kafka-linux-x64.miyo',
  },
}

const xxlEntry: MarketEntryView = {
  id: 'com.miyo.xxl-job',
  name: 'XXL-JOB 管理工作台',
  version: '0.0.1',
  authors: ['Miyo'],
  description: 'XXL-JOB 调度管理工作台',
  category: 'scheduling',
  permissions: ['std.storage', 'std.events', 'runtime.process.start', 'runtime.process.stop'],
  min_app_version: '0.0.86',
  sdk_version: 1,
  changelog: '0.0.1 首个独立发布',
  download_url: '',
  icon: 'data:image/png;base64,BBBB',
  downloads: {
    'macos-arm64': 'https://example.test/xxl-macos-arm64.miyo',
    'windows-x64': 'https://example.test/xxl-windows-x64.miyo',
  },
}

const marketEntries = [javaEntry, kafkaEntry, xxlEntry]

function builtinCatalog(overrides: Partial<PluginCatalogView> = {}): PluginCatalogView[] {
  return [
    {
      manifest: javaManifest({ min_app_version: '0.0.86' }),
      source: 'builtin',
      installed: false,
      installed_version: null,
      compatible: true,
      ...overrides,
    },
  ]
}

interface MockOptions {
  catalog?: PluginCatalogView[]
  platform?: string
  entries?: MarketEntryView[]
}

function setupMocks(options: MockOptions = {}) {
  let installed: ReturnType<typeof javaView>[] = []
  const catalog = options.catalog ?? builtinCatalog()
  invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
    if (cmd.endsWith('plugin_list_installed')) return installed
    if (cmd.endsWith('plugin_list_catalog')) return catalog
    if (cmd.endsWith('plugin_market_index')) {
      return {
        schemaVersion: 1,
        updated_at: '2027-01-01',
        trust: 'official',
        platform: options.platform ?? 'macos-arm64',
        plugins: options.entries ?? marketEntries,
      }
    }
    if (cmd.endsWith('plugin_install_builtin')) {
      installed = [javaView({ manifest: { min_app_version: '0.0.86' } })]
      return installed[0]
    }
    if (cmd.endsWith('plugin_set_enabled')) {
      installed = [javaView({ manifest: { min_app_version: '0.0.86' } })]
      return installed[0]
    }
    if (cmd.endsWith('plugin_inspect_from_url')) {
      return {
        manifest: javaManifest({
          permissions: ['std.storage', 'runtime.process.start'],
        }),
        integrity: 'a'.repeat(64),
        signed: true,
        origin: 'remote',
      }
    }
    throw new Error(`unexpected ${cmd} ${args ? JSON.stringify(args) : ''}`)
  })
}

async function mountMarket(): Promise<VueWrapper> {
  const wrapper = mount(PluginsView, {
    attachTo: document.body,
    global: { plugins: [router] },
  })
  await vi.waitFor(() => expect(invokeMock).toHaveBeenCalled())
  await wrapper.find('button.seg-item[data-value="market"]').trigger('click')
  await vi.waitFor(() => expect(wrapper.findAll('.pmc')).toHaveLength(3))
  return wrapper
}

beforeEach(() => {
  vi.clearAllMocks()
  invokeMock.mockReset()
  openMock.mockReset()
  document.body.innerHTML = ''
  localStorage.clear()
  setActivePinia(createPinia())
  useLocaleStore().setMode('zh')
  useToast().clearAll()
  setupMocks()
})

describe('插件中心市场页面', () => {
  it('按目录命中关系区分内置与独立插件，并展示正确操作', async () => {
    const wrapper = await mountMarket()
    const cards = wrapper.findAll('.pmc')

    expect(cards[0]!.find('.pmc-type').text()).toBe('随应用内置')
    expect(cards[0]!.find('.pmc-actions').text()).toContain('安装')
    expect(cards[0]!.find('.pmc-actions').text()).not.toContain('远程安装')

    for (const card of [cards[1]!, cards[2]!]) {
      expect(card.find('.pmc-type').text()).toBe('独立插件')
      expect(card.find('.pmc-actions').text()).toContain('远程安装')
    }
    expect(cards[1]!.text()).toContain('macOS / Linux')
    expect(cards[2]!.text()).toContain('macOS / Windows')
    wrapper.unmount()
  })

  it('市场卡片与详情抽屉优先展示市场索引提供的品牌图标', async () => {
    const wrapper = await mountMarket()
    const cards = wrapper.findAll('.pmc')

    expect(cards[0]!.find('.pmc-icon img').exists()).toBe(false)
    expect(cards[0]!.find('.pmc-icon svg').exists()).toBe(true)
    expect(cards[1]!.find('.pmc-icon img').attributes('src')).toBe(kafkaEntry.icon)
    expect(cards[2]!.find('.pmc-icon img').attributes('src')).toBe(xxlEntry.icon)

    await cards[1]!.find('.pmc-detail-link').trigger('click')
    await vi.waitFor(() => {
      expect(document.querySelector('.pmd-icon img')?.getAttribute('src')).toBe(kafkaEntry.icon)
    })
    wrapper.unmount()
  })

  it('分类由市场索引动态生成，搜索支持名称、ID、描述、作者，且可清除筛选', async () => {
    const wrapper = await mountMarket()
    const chips = wrapper.findAll('.pmf-chip').map((el) => el.text())
    expect(chips).toEqual(['全部分类', '调试器', '消息队列', '调度器'])

    const search = wrapper.find('input[placeholder*="搜索插件"]')
    await search.setValue('调度')
    // 描述里包含调度
    await vi.waitFor(() => expect(wrapper.findAll('.pmc')).toHaveLength(1))
    expect(wrapper.find('.pmf-result').text()).toContain('找到 1 个插件')

    await wrapper.find('.pmf-clear').trigger('click')
    await vi.waitFor(() => expect(wrapper.findAll('.pmc')).toHaveLength(3))

    await search.setValue('Miyo')
    await vi.waitFor(() => expect(wrapper.findAll('.pmc')).toHaveLength(3))

    await search.setValue('com.miyo.xxl')
    await vi.waitFor(() => expect(wrapper.findAll('.pmc')).toHaveLength(1))
    expect(wrapper.find('.pmc-name').text()).toBe('XXL-JOB 管理工作台')

    await search.setValue('not-exist-plugin')
    await vi.waitFor(() => expect(wrapper.find('.es-title').text()).toBe('没有匹配的插件'))
    expect(wrapper.find('.es-actions button').exists()).toBe(true)
    await wrapper.find('.es-actions button').trigger('click')
    await vi.waitFor(() => expect(wrapper.findAll('.pmc')).toHaveLength(3))

    await wrapper.findAll('.pmf-chip').find((el) => el.text() === '调度器')!.trigger('click')
    await vi.waitFor(() => expect(wrapper.findAll('.pmc')).toHaveLength(1))
    expect(wrapper.find('.pmc-name').text()).toBe('XXL-JOB 管理工作台')
    wrapper.unmount()
  })

  it('权限摘要与实际权限清单一致，展开后包含名称、ID 与风险等级', async () => {
    const wrapper = await mountMarket()
    const javaCard = wrapper.findAll('.pmc')[0]!
    expect(javaCard.find('.pps-summary').text()).toBe('权限 9 项 · 高风险 3 项 · 中风险 2 项')
    await javaCard.find('.pps-toggle').trigger('click')
    const rows = javaCard.findAll('.pps-item')
    expect(rows).toHaveLength(9)
    expect(rows[0]!.text()).toContain('私有存储')
    expect(rows[0]!.text()).toContain('std.storage')
    expect(rows[0]!.find('.pps-risk').text()).toBe('低风险')
    const high = rows.filter((row) => row.find('.pps-risk').text() === '高风险')
    expect(high).toHaveLength(3)
    expect(rows.some((row) => row.text().includes('java.runtime.attach'))).toBe(true)
    wrapper.unmount()
  })

  it('已安装且目录存在更新版本时显示可更新与更新操作', async () => {
    setupMocks({
      catalog: builtinCatalog({
        installed: true,
        installed_version: '0.0.9',
        manifest: javaManifest({ version: '0.1.0', min_app_version: '0.0.86' }),
      }),
    })
    const wrapper = await mountMarket()
    const card = wrapper.findAll('.pmc')[0]!
    expect(card.text()).toContain('可更新')
    expect(card.text()).toContain('更新到 v0.1.0')
    expect(card.find('.pmc-actions button').attributes('disabled')).toBeUndefined()
    wrapper.unmount()
  })

  it('内置插件优先使用 manifest.icon，data URI 以图片渲染', async () => {
    setupMocks({
      catalog: builtinCatalog({
        manifest: javaManifest({
          min_app_version: '0.0.86',
          icon: 'data:image/svg+xml;base64,PHN2Zz48L3N2Zz4=',
        }),
      }),
      entries: [javaEntry, { ...kafkaEntry, icon: undefined }, xxlEntry],
    })
    const wrapper = await mountMarket()
    const javaIcon = wrapper.findAll('.pmc')[0]!.find('.pmc-icon img')
    expect(javaIcon.exists()).toBe(true)
    expect(javaIcon.attributes('src')).toContain('data:image/svg+xml')
    expect(wrapper.findAll('.pmc')[1]!.find('.pmc-icon svg').exists()).toBe(true)
    wrapper.unmount()
  })

  it('不兼容与平台无包状态展示原因并禁用操作', async () => {
    setupMocks({
      catalog: builtinCatalog({ compatible: false }),
      platform: 'linux-arm64',
    })
    const wrapper = await mountMarket()
    const cards = wrapper.findAll('.pmc')
    // Java 内置目录不兼容
    expect(cards[0]!.text()).toContain('需 Miyo ≥ 0.0.86')
    expect(cards[0]!.text()).toContain('无法安装')
    expect(cards[0]!.find('.pmc-actions button').attributes('disabled')).toBeDefined()
    // Kafka / XXL 当前平台没有包
    for (const card of [cards[1]!, cards[2]!]) {
      expect(card.text()).toContain('当前平台不支持')
      expect(card.find('.pmc-actions button').attributes('disabled')).toBeDefined()
    }
    wrapper.unmount()
  })

  it('查看详情打开市场详情抽屉并展示完整权限与更新日志', async () => {
    const wrapper = await mountMarket()
    await wrapper.findAll('.pmc')[0]!.find('.pmc-detail-link').trigger('click')
    await vi.waitFor(() => expect(document.body.textContent).toContain('更新日志'))
    expect(document.body.textContent).toContain('Java 方法调试')
    expect(document.body.textContent).toContain('java.method.invoke')
    expect(document.body.textContent).toContain('0.1.0 Java Attach 2.0')
    wrapper.unmount()
  })

  it('详情抽屉展示完整元信息、当前平台、权限与安装说明', async () => {
    const wrapper = await mountMarket()
    await wrapper.findAll('.pmc')[0]!.find('.pmc-detail-link').trigger('click')
    await vi.waitFor(() => expect(document.body.querySelector('.pmd')).toBeTruthy())
    const pmd = document.body.querySelector('.pmd')!
    expect(pmd.textContent).toContain('com.miyo.java-debug')
    expect(pmd.textContent).toContain('SDK 版本')
    expect(pmd.textContent).toContain('当前平台')
    expect(pmd.textContent).toContain('macos-arm64')
    expect(pmd.textContent).toContain('安装来源')
    expect(pmd.textContent).toContain('随应用内置')
    expect(pmd.textContent).toContain('安装说明')
    expect(pmd.textContent).toContain('由 Miyo 应用提供')
    expect(pmd.textContent).toContain('不代表已获得批准')
    expect(pmd.querySelectorAll('.pps-item')).toHaveLength(9)
    expect(pmd.querySelectorAll('.pps-risk.risk-high')).toHaveLength(3)
    wrapper.unmount()
  })

  it('独立插件详情展示远程安装说明，且远程安装仍经过检视流程', async () => {
    const wrapper = await mountMarket()
    await wrapper.findAll('.pmc')[1]!.find('.pmc-detail-link').trigger('click')
    await vi.waitFor(() => expect(document.body.querySelector('.pmd')).toBeTruthy())
    expect(document.body.querySelector('.pmd')!.textContent).toContain(
      '需要下载当前平台对应的 .miyo 包',
    )
    const primary = document.body.querySelector<HTMLButtonElement>('.pmd-actions button.miyo-btn-primary')
    expect(primary?.textContent).toContain('远程安装')
    primary!.click()
    await vi.waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith(
        expect.stringContaining('plugin_inspect_from_url'),
        { url: 'https://example.test/kafka-macos-arm64.miyo' },
      ),
    )
    expect(invokeMock).not.toHaveBeenCalledWith(
      expect.stringContaining('plugin_install_from_cached'),
      expect.anything(),
    )
    wrapper.unmount()
  })

  it('远程安装期间禁用按钮，重复点击不会重复下载检视', async () => {
    let resolveInspect: (value: unknown) => void = () => {}
    setupMocks()
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd.endsWith('plugin_list_installed')) return []
      if (cmd.endsWith('plugin_list_catalog')) return builtinCatalog()
      if (cmd.endsWith('plugin_market_index')) {
        return {
          schemaVersion: 1,
          updated_at: '2027-01-01',
          trust: 'official',
          platform: 'macos-arm64',
          plugins: marketEntries,
        }
      }
      if (cmd.endsWith('plugin_inspect_from_url')) {
        return new Promise((resolve) => {
          resolveInspect = resolve
        })
      }
      throw new Error(`unexpected ${cmd}`)
    })
    const wrapper = await mountMarket()
    const button = wrapper.findAll('.pmc')[1]!.find('.pmc-actions button')
    await button.trigger('click')
    await vi.waitFor(() => expect(button.attributes('disabled')).toBeDefined())
    const calls = () =>
      invokeMock.mock.calls.filter(([cmd]) => String(cmd).includes('plugin_inspect_from_url'))
    expect(calls()).toHaveLength(1)
    await button.trigger('click')
    expect(calls()).toHaveLength(1)
    resolveInspect({
      manifest: javaManifest({ permissions: ['std.storage', 'runtime.process.start'] }),
      integrity: 'a'.repeat(64),
      signed: true,
      origin: 'remote',
    })
    wrapper.unmount()
  })

  it('远程安装下载失败时给出错误提示且不进入安装确认', async () => {
    setupMocks()
    const base = invokeMock.getMockImplementation()
    invokeMock.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      if (cmd.endsWith('plugin_inspect_from_url')) throw new Error('network failed')
      return base!(cmd, args)
    })
    const wrapper = await mountMarket()
    await wrapper.findAll('.pmc')[1]!.find('.pmc-actions button').trigger('click')
    await vi.waitFor(() =>
      expect(useToast().toasts.value.map((toast) => toast.title)).toContain('远程下载失败'),
    )
    expect(document.body.querySelector('.pg-inspect-head')).toBeNull()
    wrapper.unmount()
  })

  it('保留真实安装调用：内置插件走 install_builtin', async () => {
    const wrapper = await mountMarket()
    await wrapper.findAll('.pmc')[0]!.find('.pmc-actions button').trigger('click')
    await vi.waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith(
        expect.stringContaining('plugin_install_builtin'),
        { id: 'com.miyo.java-debug' },
      ),
    )
    wrapper.unmount()
  })

  it('保留真实安装调用：独立插件走远程检视', async () => {
    const wrapper = await mountMarket()
    await wrapper.findAll('.pmc')[1]!.find('.pmc-actions button').trigger('click')
    await vi.waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith(
        expect.stringContaining('plugin_inspect_from_url'),
        { url: 'https://example.test/kafka-macos-arm64.miyo' },
      ),
    )
    wrapper.unmount()
  })
})
