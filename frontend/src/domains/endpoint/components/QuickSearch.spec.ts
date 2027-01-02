/**
 * QuickSearch 单测：分组检索（最近 / 接口 / 场景 / 环境 / 历史 / 用例 / 命令）、
 * 异步防抖与乱序保护、项目隔离、快捷键、执行防重。
 * 面板 Teleport 到 body——断言与事件都走 document（CodeExportDialog.spec 同款）。
 * store 直接置数据（无 IPC 依赖；store 创建期的后台项目恢复失败已被吞掉）。
 */

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const scenarioState = vi.hoisted(() => ({
  impl: (_projectId: string): Promise<unknown[]> => Promise.resolve([]),
}))
const pluginState = vi.hoisted(() => ({
  commands: [] as { pluginId: string; id: string; label: string; icon?: string }[],
  execute: vi.fn(),
}))

vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(async (cmd: string, args?: Record<string, unknown>) => {
    if (cmd === 'plugin:miyo|list_scenarios') {
      return scenarioState.impl(String(args?.projectId ?? ''))
    }
    if (cmd === 'plugin:miyo|list_test_cases') return []
    return null
  }),
}))
vi.mock('@/plugins/manager', () => ({
  usePluginManager: () => ({
    activeCommandItems: pluginState.commands,
    executePluginCommand: pluginState.execute,
  }),
}))

import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { nextTick } from 'vue'
import QuickSearch from '@/domains/endpoint/components/QuickSearch.vue'
import { useLocaleStore } from '@/stores/locale'
import { useWorkspaceStore } from '@/stores/workspace'
import { useIntegrationStore } from '@/domains/integration/stores/integration'
import type { Endpoint, RequestHistory, Scenario, TestCase } from '@/types/miyoApi'

function makeEndpoint(): Endpoint {
  const now = '2026-01-01T00:00:00.000Z'
  return {
    id: 'ep-1',
    project_id: 'p-1',
    folder_id: null,
    name: '用户文章',
    method: 'GET',
    path: '/users/{{userId}}/posts',
    description: '',
    status: 'developing',
    sort_order: 0,
    request: {
      params: [],
      headers: [],
      path_variables: [],
      auth: { type: 'none' },
      body: { mode: 'none' },
      active_tab: null,
      timeout_ms: null,
      follow_redirects: true,
      tests: null,
      disable_cookies: false,
      body_docs: {},
    },
    created_at: now,
    updated_at: now,
  }
}

function makeScenario(overrides: Partial<Scenario> = {}): Scenario {
  return {
    id: 'sc-1',
    project_id: 'p-1',
    name: '登录链路',
    description: '',
    category: '',
    sort_order: 0,
    steps: [],
    created_at: '2026-01-01T00:00:00.000Z',
    updated_at: '2026-01-01T00:00:00.000Z',
    ...overrides,
  }
}

function makeHistory(): RequestHistory {
  return {
    id: 'h-1',
    project_id: 'p-1',
    endpoint_id: null,
    method: 'GET',
    url: '/api/orders',
    status: 200,
    duration_ms: 12,
    request_summary_json: '{}',
    response_summary_json: '{}',
    created_at: '2026-01-01T00:00:00.000Z',
  }
}

function makeTestCase(): TestCase {
  return {
    id: 'tc-1',
    request_id: 'ep-1',
    name: '缺少用户 ID 应报错',
    category: '负向',
    folder: '',
    method: 'GET',
    url_path: '/users/{id}/posts',
    path_variables: [],
    params: [],
    headers: [],
    body_type: 'none',
    body_content: '',
    assertions: [],
    extractors: [],
    last_run_status: 'Untested',
    created_at: '2026-01-01T00:00:00.000Z',
  }
}

function bodyText(): string {
  return document.body.textContent ?? ''
}

function inputEl(): HTMLInputElement {
  const el = document.body.querySelector<HTMLInputElement>('.qs-input')
  expect(el).toBeTruthy()
  return el!
}

async function setQuery(value: string): Promise<void> {
  const el = inputEl()
  el.value = value
  el.dispatchEvent(new Event('input'))
  await nextTick()
}

async function pressKey(key: string): Promise<void> {
  inputEl().dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }))
  await nextTick()
}

/** 推进防抖计时器并等待微任务 / DOM 更新。 */
async function flushAsync(): Promise<void> {
  for (let i = 0; i < 6; i += 1) await Promise.resolve()
  await nextTick()
}

async function advance(ms = 0): Promise<void> {
  await vi.advanceTimersByTimeAsync(ms)
  await flushAsync()
}

function mountPanel(): ReturnType<typeof mount> {
  return mount(QuickSearch, { props: { open: true }, attachTo: document.body })
}

describe('QuickSearch 命令面板', () => {
  beforeEach(() => {
    vi.useFakeTimers()
    setActivePinia(createPinia())
    useLocaleStore().setMode('zh')
    scenarioState.impl = async () => [makeScenario()]
    pluginState.commands = []
    pluginState.execute.mockClear()
    const store = useWorkspaceStore()
    store.endpoints = [makeEndpoint()]
    store.environments = []
    // 场景搜索按项目拉取（list_scenarios IPC），需要项目上下文
    store.project = {
      id: 'p-1',
      name: '演示项目',
      description: '',
      variables: {},
      created_at: '2026-01-01T00:00:00.000Z',
      updated_at: '2026-01-01T00:00:00.000Z',
    }
    store.histories = []
    store.recentEndpointIds = ['ep-1']
  })

  afterEach(() => {
    vi.useRealTimers()
    document.body.innerHTML = ''
  })

  it('空查询展示最近打开与全局命令，并标记当前接口', async () => {
    useWorkspaceStore().activeTabId = 'ep-1'
    const wrapper = mountPanel()
    await nextTick()
    expect(bodyText()).toContain('最近打开')
    expect(bodyText()).toContain('用户文章')
    expect(bodyText()).toContain('新建请求')
    expect(bodyText()).toContain('打开设置')
    // 最近打开里的当前接口带轻量状态标识
    expect(bodyText()).toContain('当前接口')
    wrapper.unmount()
  })

  it('Enter 打开最近接口：激活页签切换并请求关闭', async () => {
    const store = useWorkspaceStore()
    const wrapper = mountPanel()
    await nextTick()
    await pressKey('Enter')
    expect(store.activeTabId).toBe('ep-1')
    expect(wrapper.emitted('update:open')?.at(-1)).toEqual([false])
    wrapper.unmount()
  })

  it('多次 Enter 不会重复执行动作（关闭后面板重开才复位）', async () => {
    const wrapper = mountPanel()
    await nextTick()
    await pressKey('Enter')
    expect(wrapper.emitted('update:open')).toHaveLength(1)
    await pressKey('Enter')
    await pressKey('Enter')
    expect(wrapper.emitted('update:open')).toHaveLength(1)
    // 重新打开后恢复可执行
    await wrapper.setProps({ open: false })
    await wrapper.setProps({ open: true })
    await nextTick()
    await pressKey('Enter')
    expect(wrapper.emitted('update:open')).toHaveLength(2)
    wrapper.unmount()
  })

  it('模糊查询命中场景（子序列），Enter 跳转集成测试编辑', async () => {
    const integration = useIntegrationStore()
    const wrapper = mountPanel()
    await nextTick()
    await setQuery('登链')
    // 防抖 200ms 后再拉取场景（list_scenarios IPC）
    await advance(200)
    expect(bodyText()).toContain('登录链路')
    // 接口名不含该子序列（「用户文章」），不应混入结果
    expect(bodyText()).not.toContain('用户文章')
    await pressKey('Enter')
    expect(integration.activeScenarioId).toBe('sc-1')
    wrapper.unmount()
  })

  it('高频输入：防抖合并、乱序响应不覆盖新查询、场景结果按项目缓存', async () => {
    const pending: Array<(list: unknown[]) => void> = []
    scenarioState.impl = () => new Promise((resolve) => pending.push(resolve))
    const wrapper = mountPanel()
    await nextTick()

    await setQuery('登')
    await setQuery('登录')
    await setQuery('登录链')
    // 连续输入未到 200ms：不发请求
    expect(pending).toHaveLength(0)
    await advance(200)
    expect(pending).toHaveLength(1)

    await setQuery('登录链路')
    await advance(200)
    expect(pending).toHaveLength(2)

    // 新请求先返回
    pending[1]!([makeScenario({ id: 'sc-new', name: '登录链路新结果' })])
    await flushAsync()
    expect(bodyText()).toContain('登录链路新结果')

    // 旧请求迟到返回：不得覆盖当前查询结果
    pending[0]!([makeScenario({ id: 'sc-old', name: '过期结果不应出现' })])
    await flushAsync()
    expect(bodyText()).not.toContain('过期结果不应出现')
    expect(bodyText()).toContain('登录链路新结果')

    // 同项目再次搜索命中缓存，不重复请求后端
    await setQuery('链路')
    await advance(200)
    expect(pending).toHaveLength(2)
    expect(bodyText()).toContain('登录链路新结果')
    wrapper.unmount()
  })

  it('项目切换隔离：旧项目场景迟到返回不污染新项目', async () => {
    const pending: Array<(list: unknown[]) => void> = []
    scenarioState.impl = () => new Promise((resolve) => pending.push(resolve))
    const wrapper = mountPanel()
    await nextTick()

    await setQuery('链路')
    await advance(200)
    expect(pending).toHaveLength(1)

    const store = useWorkspaceStore()
    store.project = { ...store.project!, id: 'p-2', name: '项目 B' }
    await nextTick()

    // 旧项目响应迟到
    pending[0]!([makeScenario({ id: 'sc-a', project_id: 'p-1', name: 'A 项目专属场景' })])
    await flushAsync()
    expect(bodyText()).not.toContain('A 项目专属场景')

    // 新项目按当前关键词重新查询
    await advance(200)
    expect(pending).toHaveLength(2)
    pending[1]!([makeScenario({ id: 'sc-b', project_id: 'p-2', name: 'B 项目链路' })])
    await flushAsync()
    expect(bodyText()).toContain('B 项目链路')
    expect(bodyText()).not.toContain('A 项目专属场景')
    wrapper.unmount()
  })

  it('快捷键：Ctrl+K / Cmd+K 唤起命令面板', async () => {
    const wrapper = mount(QuickSearch, { props: { open: false } })
    window.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'k', ctrlKey: true, bubbles: true, cancelable: true }),
    )
    await nextTick()
    expect(wrapper.emitted('update:open')?.at(-1)).toEqual([true])
    window.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'k', metaKey: true, bubbles: true, cancelable: true }),
    )
    await nextTick()
    expect(wrapper.emitted('update:open')?.at(-1)).toEqual([true])
    wrapper.unmount()
  })

  it('请求历史结果：展示分组与上下文，Enter 触发恢复', async () => {
    const store = useWorkspaceStore()
    store.histories = [makeHistory()]
    // 历史恢复会落一条新开页签/记录，这里只关心能被检索与执行。
    const restoreSpy = vi.fn()
    const original = store.restoreFromHistory
    store.restoreFromHistory = restoreSpy
    const wrapper = mountPanel()
    await nextTick()
    await setQuery('orders')
    await advance(200)
    expect(bodyText()).toContain('请求历史')
    expect(bodyText()).toContain('/api/orders')
    expect(bodyText()).toContain('GET · 200')
    await pressKey('Enter')
    expect(restoreSpy).toHaveBeenCalled()
    store.restoreFromHistory = original
    wrapper.unmount()
  })

  it('测试用例结果：使用已加载用例数据源并可打开调试', async () => {
    const store = useWorkspaceStore()
    store.testCases.set('ep-1', [makeTestCase()])
    const wrapper = mountPanel()
    await nextTick()
    await setQuery('缺少用户')
    await advance(200)
    expect(bodyText()).toContain('测试用例')
    expect(bodyText()).toContain('缺少用户 ID 应报错')
    await pressKey('Enter')
    // 打开用例调试：接口激活 + 调试视图
    expect(store.activeTabId).toBe('ep-1')
    wrapper.unmount()
  })

  it('已安装插件命令可检索并执行', async () => {
    pluginState.commands = [
      { pluginId: 'plg-1', id: 'export-report', label: '导出测试报告' },
      { pluginId: 'plg-1', id: 'other', label: '其他动作' },
    ]
    const wrapper = mountPanel()
    await nextTick()
    await setQuery('导出')
    await advance(200)
    expect(bodyText()).toContain('插件操作')
    expect(bodyText()).toContain('导出测试报告')
    expect(bodyText()).not.toContain('其他动作')
    await pressKey('Enter')
    expect(pluginState.execute).toHaveBeenCalledWith('plg-1', 'export-report')
    wrapper.unmount()
  })

  it('空结果给出清晰提示', async () => {
    scenarioState.impl = async () => []
    const wrapper = mountPanel()
    await nextTick()
    await setQuery('完全不存在的关键词xyz')
    await advance(200)
    expect(bodyText()).toContain('无匹配结果')
    wrapper.unmount()
  })

  it('场景异步搜索失败时展示错误状态', async () => {
    scenarioState.impl = async () => {
      throw new Error('boom')
    }
    const wrapper = mountPanel()
    await nextTick()
    await setQuery('登录')
    await advance(200)
    expect(bodyText()).toContain('场景搜索失败')
    wrapper.unmount()
  })

  it('Esc 关闭面板', async () => {
    const wrapper = mountPanel()
    await nextTick()
    await pressKey('Escape')
    expect(wrapper.emitted('update:open')?.at(-1)).toEqual([false])
    wrapper.unmount()
  })

  it('关闭后不渲染（v-if 卸载）', async () => {
    const wrapper = mount(QuickSearch, { props: { open: false } })
    expect(document.body.querySelector('.qs-backdrop')).toBeNull()
    wrapper.unmount()
  })

  it('场景缓存随 libraryRevision 立即失效：改名 / 删除后重新搜索', async () => {
    let list = [makeScenario({ id: 'sc-1', name: '旧场景名' })]
    scenarioState.impl = async () => list
    const integration = useIntegrationStore()
    const wrapper = mountPanel()
    await nextTick()

    await setQuery('场景')
    await advance(200)
    expect(bodyText()).toContain('旧场景名')

    list = [makeScenario({ id: 'sc-1', name: '新场景名' })]
    integration.invalidateLibraryCache()
    await flushAsync()
    expect(bodyText()).toContain('新场景名')
    expect(bodyText()).not.toContain('旧场景名')

    list = []
    integration.invalidateLibraryCache()
    await flushAsync()
    expect(bodyText()).not.toContain('新场景名')
    expect(bodyText()).toContain('无匹配结果')
    wrapper.unmount()
  })

  it('项目切换后的场景搜索只展示新项目结果', async () => {
    scenarioState.impl = async (pid: string) => [
      makeScenario({ id: 'sc-' + pid, project_id: pid, name: pid === 'p-1' ? '项目一场景' : '项目二场景' }),
    ]
    const wrapper = mountPanel()
    await nextTick()
    await setQuery('场景')
    await advance(200)
    expect(bodyText()).toContain('项目一场景')

    const store = useWorkspaceStore()
    store.project = { ...store.project!, id: 'p-2', name: '项目 B' }
    await nextTick()
    await advance(200)
    expect(bodyText()).toContain('项目二场景')
    expect(bodyText()).not.toContain('项目一场景')
    wrapper.unmount()
  })
})

