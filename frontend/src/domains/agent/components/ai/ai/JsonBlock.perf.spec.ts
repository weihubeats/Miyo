import { afterAll, beforeEach, describe, expect, it } from 'vitest'
import { writeFileSync } from 'node:fs'
import { mount } from '@vue/test-utils'
import { createPinia, setActivePinia } from 'pinia'
import { nextTick } from 'vue'
import JsonBlock from '@/domains/agent/components/ai/ai/JsonBlock.vue'
import { useLocaleStore } from '@/stores/locale'
import { clearPerf, perfSnapshot } from '@/utils/perfMetrics'

afterAll(() => {
  const out = process.env.MIYO_PERF_OUT
  if (out) writeFileSync(out, JSON.stringify({ summaries: perfSnapshot().summaries }, null, 2), 'utf8')
})

describe('perf: JsonBlock 大型 JSON 渲染', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    useLocaleStore().setMode('zh')
    clearPerf()
  })

  it('记录大型 JSON 渲染耗时', async () => {
    const large = {
      items: Array.from({ length: 2000 }, (_, i) => ({
        id: i,
        name: `item-${i}`,
        nested: { active: i % 2 === 0, tags: ['a', 'b', 'c'] },
      })),
    }
    const wrapper = mount(JsonBlock, {
      props: { value: large, label: 'Result', defaultOpen: true },
    })
    await nextTick()
    expect(wrapper.find('.json-body').exists()).toBe(true)
    const row = perfSnapshot().summaries.find((s) => s.name === 'json_block.render')
    expect(row).toBeTruthy()
    expect(row!.count).toBeGreaterThanOrEqual(1)
  })
})
