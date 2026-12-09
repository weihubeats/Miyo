/**
 * MockRuleDialog 单测：挂载后必须渲染出 Modal 弹层。
 * 回归背景：曾漏 import Modal，Vue 解析失败导致「打开 Mock 管理」看似无反应。
 */
import { describe, expect, it, vi } from 'vitest'
import { flushPromises, mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import MockRuleDialog from '@/domains/mock/components/MockRuleDialog.vue'
import { useLocaleStore } from '@/stores/locale'

vi.mock('@/stores/workspace.ts', () => ({
  useWorkspaceStore: () => ({
    project: { id: 'p-1', name: 'P' },
  }),
}))

const listed = vi.hoisted(() => ({ rules: [] as unknown[] }))

vi.mock('@/composables/useMiyoApi.ts', () => ({
  useMiyoApi: () => ({
    listMockRules: vi.fn(async () => listed.rules),
    saveMockRule: vi.fn(),
    deleteMockRule: vi.fn(),
  }),
}))

vi.mock('@/composables/useToast.ts', () => ({
  useToast: () => ({ success: vi.fn(), error: vi.fn(), info: vi.fn() }),
}))

describe('MockRuleDialog', () => {
  it('应渲染 Modal 弹层（标题含规则计数）', async () => {
    listed.rules = []
    setActivePinia(createPinia())
    // 文案断言锁定中文（jsdom 默认语言为英文，跟随系统会解析出英文）
    useLocaleStore().setMode('zh')
    mount(MockRuleDialog)
    await flushPromises()
    // Modal Teleport 到 body，需查 document 而非 wrapper
    const mask = document.body.querySelector('.m-mask')
    expect(mask, 'Modal 遮罩应渲染到 body').not.toBeNull()
    expect(mask?.textContent).toContain('Mock 规则')
  })

  it('编辑规则时标出四个数字，并原样显示不在 0/1/2 里的优先级', async () => {
    setActivePinia(createPinia())
    useLocaleStore().setMode('zh')
    listed.rules = [
      {
        id: 'r-1',
        project_id: 'p-1',
        endpoint_id: null,
        name: 'page=7',
        method: 'GET',
        path: '/users',
        match_query: [],
        match_headers: [],
        response_status: 200,
        response_headers: {},
        response_body_template: '',
        delay_ms: 0,
        fault_rate_pct: 0,
        fault_status: 500,
        enabled: true,
        priority: 20,
        created_at: '2026-12-09T00:00:00Z',
        updated_at: '2026-12-09T00:00:00Z',
      },
    ]
    const wrapper = mount(MockRuleDialog)
    await flushPromises()
    const edit = [...document.body.querySelectorAll('button')].find((b) => b.textContent?.includes('编辑'))
    expect(edit).toBeTruthy()
    await edit!.click()
    await flushPromises()
    const text = document.body.textContent ?? ''
    expect(text).toContain('状态码')
    expect(text).toContain('延迟')
    expect(text).toContain('故障比例')
    expect(text).toContain('故障码')
    expect(text).toContain('优先级')
    const inputs = [...document.body.querySelectorAll('.rule-metrics input')].map(
      (el) => (el as HTMLInputElement).value,
    )
    expect(inputs).toEqual(['200', '0', '0', '500', '20'])
    wrapper.unmount()
    listed.rules = []
  })
})
