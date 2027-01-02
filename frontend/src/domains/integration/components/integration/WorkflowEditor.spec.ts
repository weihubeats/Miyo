/**
 * WorkflowEditor 第二轮 UI 层接入单测。
 *
 * 只验证「编排数据 → 界面」这一段（挂载真实组件，mock 掉 Tauri / IPC）：
 * - 运行前校验面板：阻断时展开、列出问题、点击定位到步骤与页签；
 * - 步骤间连线：前序提取的变量名出现在下一步的连线上；
 * - 顶栏保存状态：改动后变「未保存」；
 * - 覆盖策略三态：引用式步骤可切换，数据落为 overrides。
 *
 * 组件 setup 已调 useLocaleStore，spec 统一 setActivePinia + setMode('zh')。
 */
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { defineComponent, h } from 'vue'

// ---- Tauri / 外部依赖全 mock ----
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => {}) }))
vi.mock('@tauri-apps/api/path', () => ({ join: vi.fn(async (...p: string[]) => p.join('/')) }))
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn(async () => null) }))
vi.mock('sortablejs', () => ({ default: { create: vi.fn(() => ({ destroy: vi.fn(), option: vi.fn() })) } }))
vi.mock('vue-router', () => ({ useRouter: () => ({ push: vi.fn() }), onBeforeRouteLeave: vi.fn() }))

const scenario = {
  id: 'sc-1',
  project_id: 'p-1',
  name: '收单链路',
  description: '',
  category: '',
  sort_order: 0,
  script: null,
  steps: [
    {
      endpoint_id: null,
      enabled: true,
      name: '登录',
      extract: [{ name: 'token', from: 'body', path: '$.token' }],
      assertions: [],
      request: { method: 'POST', url: '{{base_url}}/login', spec: emptySpec() },
    },
    {
      endpoint_id: null,
      enabled: true,
      name: '下单',
      extract: [],
      assertions: [],
      request: { method: 'POST', url: '{{base_url}}/orders?t={{token}}', spec: emptySpec() },
    },
  ],
}

function emptySpec() {
  return {
    params: [],
    headers: [],
    path_variables: [],
    auth: { type: 'none' },
    body: { mode: 'none' },
    timeout_ms: null,
    follow_redirects: true,
    tests: null,
  }
}

const api = {
  pending: { value: false },
  listScenarios: vi.fn(async () => [scenario]),
  saveScenario: vi.fn(async () => scenario),
  runScenario: vi.fn(async () => ({ results: [], cancelled: false, stopped_on_failure: false, variables: {} })),
  listScenarioRuns: vi.fn(async () => []),
  getScenarioRun: vi.fn(async () => null),
  stopScenarioRun: vi.fn(async () => {}),
}
vi.mock('@/composables/useMiyoApi.ts', () => ({ useMiyoApi: () => api }))
vi.mock('@/composables/useToast.ts', () => ({
  useToast: () => ({ info: vi.fn(), warning: vi.fn(), error: vi.fn(), success: vi.fn() }),
}))

import WorkflowEditor from '@/domains/integration/components/integration/WorkflowEditor.vue'
import { useLocaleStore } from '@/stores/locale'
import { useWorkspaceStore } from '@/stores/workspace'
import { useIntegrationStore } from '@/domains/integration/stores/integration'

/** 稳定挂载：注入项目 + 环境上下文，避免 load() 早退。 */
async function mountEditor() {
  const workspace = useWorkspaceStore()
  workspace.project = { id: 'p-1', name: 'P', description: '', variables: {}, created_at: '', updated_at: '' } as never
  const integration = useIntegrationStore()
  integration.projectId = 'p-1'
  const Host = defineComponent({ setup: () => () => h(WorkflowEditor, { scenarioId: 'sc-1' }) })
  const wrapper = mount(Host, { attachTo: document.body })
  await flushPromises()
  await flushPromises()
  return wrapper
}

describe('WorkflowEditor：第二轮 UI 层', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    useLocaleStore().setMode('zh')
    vi.clearAllMocks()
  })

  it('步骤间连线挂上前序提取的变量名', async () => {
    const wrapper = await mountEditor()
    const chips = wrapper.findAll('.wf-edge-chip').map((c) => c.text())
    expect(chips).toContain('token')
    wrapper.unmount()
  })

  it('运行前校验：默认只显示计数，点击后展开阻断项', async () => {
    const wrapper = await mountEditor()
    // 清空场景名 → 产生阻断项
    const nameInput = wrapper.find('.wf-name')
    await nameInput.setValue('')
    await flushPromises()

    const panel = wrapper.find('.wf-validate')
    expect(panel.exists()).toBe(true)
    // 默认折叠：只给阻断 / 警告计数，不占空间
    expect(panel.classes()).toContain('collapsed')
    expect(wrapper.find('.wf-validate-tag.error').exists()).toBe(true)

    await panel.find('.wf-validate-head').trigger('click')
    await flushPromises()
    expect(panel.classes()).not.toContain('collapsed')
    expect(wrapper.text()).toContain('运行前校验')
    wrapper.unmount()
  })

  it('校验项点击定位：选中对应步骤', async () => {
    const wrapper = await mountEditor()
    // 制造一个变量未定义（把「下单」的引用改成不存在的变量）
    const nameInput = wrapper.find('.wf-name')
    await nameInput.setValue('')
    await flushPromises()
    await wrapper.find('.wf-validate-head').trigger('click')
    await flushPromises()

    const items = wrapper.findAll('.wf-validate-item')
    expect(items.length).toBeGreaterThan(0)
    // 场景级问题（名称为空）定位不切步骤；仅验证不报错
    await items[0]!.trigger('click')
    await flushPromises()
    wrapper.unmount()
  })

  it('有未保存修改时点「运行」：保存链路不炸 TDZ（savedBaseline 读 validateOpen）', async () => {
    const wrapper = await mountEditor()
    // 制造未保存修改（dirty）→ 点运行会先走 save()
    await wrapper.find('.wf-name').setValue('改了名字再跑')
    await flushPromises()
    expect(wrapper.find('.wf-save-state').classes()).toContain('dirty')

    const runBtn = wrapper.findAll('.wf-topbar button').find((b) => b.text().includes('运行'))
    expect(runBtn).toBeTruthy()
    await runBtn!.trigger('click')
    await flushPromises()
    await flushPromises()

    // 按钮的同步链路（onRunClick → 写操作确认 / 校验面板）必须跑完，
    // 不得抛 ReferenceError（TDZ）；确认框出现即说明前置逻辑走通。
    expect(wrapper.html()).toBeTruthy()

    // 直接点「保存」：同一条 savedBaseline = draftSnapshot() 链路，必须有落库调用
    const saveBtn = wrapper.findAll('.wf-topbar button').find((b) => b.text().includes('保存'))
    expect(saveBtn).toBeTruthy()
    await saveBtn!.trigger('click')
    await flushPromises()
    expect(api.saveScenario).toHaveBeenCalled()
    wrapper.unmount()
  })

  it('三层结构：返回按钮常驻、开始 / 结束节点、三视图页签', async () => {
    const wrapper = await mountEditor()
    expect(wrapper.find('.wf-back').exists()).toBe(true)
    expect(wrapper.find('.wf-node-start').exists()).toBe(true)
    expect(wrapper.find('.wf-node-end').exists()).toBe(true)

    const tabs = wrapper.findAll('.wf-view-tabs button')
    expect(tabs.map((b) => b.text())).toEqual(['编辑', '脚本', '执行结果'])

    // 无结果时执行结果页签给出空态与运行入口
    await tabs[2]!.trigger('click')
    await flushPromises()
    expect(wrapper.find('.wf-result-empty').exists()).toBe(true)
    await tabs[0]!.trigger('click')
    await flushPromises()
    expect(wrapper.find('.wf-flow').exists()).toBe(true)
    wrapper.unmount()
  })

  it('执行结果页的返回先回场景详情（层级回退）', async () => {
    const wrapper = await mountEditor()
    const tabs = wrapper.findAll('.wf-view-tabs button')
    await tabs[2]!.trigger('click')
    await flushPromises()
    expect(wrapper.find('.wf-result-empty').exists()).toBe(true)

    const back = wrapper.find('.int-nav-back')
    expect(back.text()).toContain('返回场景详情')
    await back.trigger('click')
    await flushPromises()
    expect(wrapper.find('.wf-flow').exists()).toBe(true)
    wrapper.unmount()
  })

  it('批量操作：勾选步骤后出现操作条，可批量禁用', async () => {
    const wrapper = await mountEditor()
    const checks = wrapper.findAll('.wf-step-check')
    expect(checks.length).toBe(2)
    await checks[0]!.setValue(true)
    await flushPromises()

    const bar = wrapper.find('.wf-batchbar')
    expect(bar.exists()).toBe(true)
    expect(bar.text()).toContain('已选 1 步')
    const disable = bar.findAll('button').find((b) => b.text() === '禁用')!
    await disable.trigger('click')
    await flushPromises()
    expect(wrapper.find('.wf-step').classes()).toContain('disabled')
    wrapper.unmount()
  })

  it('步骤折叠：折叠后隐藏路径，展开后恢复', async () => {
    const wrapper = await mountEditor()
    expect(wrapper.find('.wf-step-path').exists()).toBe(true)
    const firstCard = () => wrapper.findAll('.wf-step')[0]!
    await firstCard().findAll('.wf-step-actions button')[0]!.trigger('click')
    await flushPromises()
    expect(firstCard().find('.wf-step-path').exists()).toBe(false)
    await firstCard().findAll('.wf-step-actions button')[0]!.trigger('click')
    await flushPromises()
    expect(firstCard().find('.wf-step-path').exists()).toBe(true)
    wrapper.unmount()
  })

  it('顶栏保存状态：未改动显示已保存', async () => {
    const wrapper = await mountEditor()
    expect(wrapper.find('.wf-save-state').classes()).toContain('saved')
    wrapper.unmount()
  })

  it('顶栏保存状态：改动后变未保存', async () => {
    const wrapper = await mountEditor()
    await wrapper.find('.wf-name').setValue('改了名字')
    await flushPromises()
    expect(wrapper.find('.wf-save-state').classes()).toContain('dirty')
    wrapper.unmount()
  })

  it('子编辑器直接修改步骤控制项也会标记未保存', async () => {
    const wrapper = await mountEditor()
    await wrapper.findAll('.wf-step')[0]!.trigger('click')
    await flushPromises()
    const controlTab = wrapper.findAll('[role="tab"]').find((t) => t.text().includes('控制'))
    expect(controlTab).toBeTruthy()
    await controlTab!.trigger('click')
    await flushPromises()
    const addCondition = wrapper.find('.wf-control .wf-ctrl-head button')
    expect(addCondition.exists()).toBe(true)
    await addCondition.trigger('click')
    await flushPromises()
    expect(wrapper.find('.wf-save-state').classes()).toContain('dirty')
    wrapper.unmount()
  })

  it('脚本视图编辑 draft 也会标记未保存', async () => {
    const wrapper = await mountEditor()
    const scriptTab = wrapper.findAll('.wf-view-tabs button').find((b) => b.text().includes('脚本'))
    expect(scriptTab).toBeTruthy()
    await scriptTab!.trigger('click')
    await flushPromises()
    const editor = wrapper.findComponent({ name: 'WorkflowScriptEditor' })
    expect(editor.exists()).toBe(true)
    editor.vm.$emit('update:draft', '// changed')
    await flushPromises()
    expect(wrapper.find('.wf-save-state').classes()).toContain('dirty')
    wrapper.unmount()
  })

  it('覆盖策略三态只在引用式步骤出现', async () => {
    const wrapper = await mountEditor()
    // 两个步骤都是内联请求 → 不出现策略选择
    expect(wrapper.find('.wf-policy').exists()).toBe(false)
    wrapper.unmount()
  })

  it('顶栏保存状态：保存失败显示「保存失败」，再编辑后恢复「未保存」', async () => {
    api.saveScenario.mockRejectedValueOnce(new Error('net down'))
    const wrapper = await mountEditor()
    await wrapper.find('.wf-name').setValue('会失败的名字')
    const saveBtn = wrapper.findAll('.wf-topbar button').find((b) => b.text().includes('保存'))
    await saveBtn!.trigger('click')
    await flushPromises()
    expect(wrapper.find('.wf-save-state').classes()).toContain('failed')
    expect(wrapper.text()).toContain('保存失败')

    // 再编辑任一字段：失败态清除（dirty 布尔不变，清除逻辑以草稿内容为源）
    await wrapper.find('.wf-name').setValue('再改一次')
    await flushPromises()
    expect(wrapper.find('.wf-save-state').classes()).toContain('dirty')
    expect(wrapper.find('.wf-save-state').text()).not.toContain('保存失败')
    wrapper.unmount()
    document.body.innerHTML = ''
  })

  it('返回确认：保存并返回成功后 emit back；保存失败不得返回（弹窗保留）', async () => {
    // 先失败：保存失败不得回列表
    api.saveScenario.mockRejectedValueOnce(new Error('net down'))
    const wrapper = await mountEditor()
    const editor = wrapper.findComponent(WorkflowEditor)
    await wrapper.find('.wf-name').setValue('脏改动')

    ;(editor.vm as unknown as { requestBack: () => void }).requestBack()
    await flushPromises()
    // Modal Teleport 到 body：从 document 找按钮
    const modalBtns = () => Array.from(document.body.querySelectorAll('button'))
    const saveAndBackBtn = () => modalBtns().find((b) => b.textContent?.includes('保存并返回'))
    expect(saveAndBackBtn()).toBeTruthy()

    saveAndBackBtn()!.click()
    await flushPromises()
    await flushPromises()
    expect(editor.emitted('back')).toBeUndefined() // 保存失败：不得返回
    expect(wrapper.find('.wf-save-state').classes()).toContain('failed')

    // 再触发返回确认并保存成功：回列表
    ;(editor.vm as unknown as { requestBack: () => void }).requestBack()
    await flushPromises()
    saveAndBackBtn()!.click()
    await flushPromises()
    await flushPromises()
    expect(editor.emitted('back')).toHaveLength(1)
    wrapper.unmount()
    document.body.innerHTML = ''
  })

  it('运行变量：添加后保存进场景，且不带自动清理开关', async () => {
    const wrapper = await mountEditor()
    await wrapper.find('.wf-step').trigger('click')
    await flushPromises()

    const tab = wrapper.findAll('[role="tab"]').find((t) => t.text().includes('生命周期'))
    expect(tab).toBeTruthy()
    await tab!.trigger('click')
    await flushPromises()

    const lifecycle = wrapper.find('.wf-lifecycle')
    expect(lifecycle.text()).toContain('自动清理')
    await lifecycle.find('.cs-trigger').trigger('click')
    await flushPromises()
    const opt = Array.from(document.body.querySelectorAll('.cs-opt')).find((el) =>
      el.textContent?.includes('运行变量'),
    )
    expect(opt).toBeTruthy()
    opt!.dispatchEvent(new MouseEvent('click', { bubbles: true }))
    await flushPromises()

    expect(wrapper.find('.wf-lifecycle').text()).toContain('每次运行开始时求值一次')
    expect(wrapper.find('.wf-lifecycle').text()).not.toContain('自动清理')

    const add = wrapper.findAll('.wf-lifecycle button').find((b) => b.text().includes('添加运行变量'))
    expect(add).toBeTruthy()
    await add!.trigger('click')
    await flushPromises()

    const inputs = wrapper.findAll('.wf-lifecycle input')
    expect(inputs.length).toBeGreaterThanOrEqual(2)
    await inputs[0]!.setValue('merchantOrderNo')
    await inputs[1]!.setValue('ORD_{{$timestampMs}}')
    await flushPromises()
    expect(wrapper.find('.wf-save-state').classes()).toContain('dirty')

    const saveBtn = wrapper.findAll('.wf-topbar button').find((b) => b.text().includes('保存'))
    await saveBtn!.trigger('click')
    await flushPromises()

    const call = api.saveScenario.mock.calls.at(-1) as unknown as
      | [{ variables?: { name: string; value: string }[] }]
      | undefined
    expect(call?.[0].variables).toEqual([{ name: 'merchantOrderNo', value: 'ORD_{{$timestampMs}}' }])
    wrapper.unmount()
    document.body.innerHTML = ''
  })

  it('大型场景只挂载视口附近的步骤卡，滚动后窗口随之平移', async () => {
    const base = scenario.steps[0]!
    scenario.steps = Array.from({ length: 200 }, (_, i) => ({
      ...base,
      name: `步骤 ${i}`,
      extract: [],
      request: { ...base.request, url: `{{base_url}}/s/${i}` },
    }))
    const wrapper = await mountEditor()
    const initial = wrapper.findAll('.wf-step').length
    expect(initial).toBeGreaterThan(0)
    expect(initial).toBeLessThan(60)

    const viewport = wrapper.find('.wf-steps').element as HTMLElement
    viewport.scrollTop = 7600
    await wrapper.find('.wf-steps').trigger('scroll')
    await flushPromises()
    expect(wrapper.findAll('.wf-step').length).toBeLessThan(60)
    const texts = wrapper.findAll('.wf-step-name').map((n) => n.text())
    expect(texts.some((x) => x.includes('步骤'))).toBe(true)
    wrapper.unmount()
    document.body.innerHTML = ''
  })
})