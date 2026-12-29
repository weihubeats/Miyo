import { beforeAll, describe, expect, it } from 'vitest'
import { mount } from '@vue/test-utils'
import { setLocale } from '../i18n'
import DiffViewer from './DiffViewer.vue'

beforeAll(() => setLocale('zh'))

describe('DiffViewer', () => {
  it('renders additions, deletions and unchanged lines', () => {
    const wrapper = mount(DiffViewer, {
      props: { previous: 'echo one\necho two', next: 'echo one\necho THREE' },
    })
    expect(wrapper.findAll('.diff-row--del')).toHaveLength(1)
    expect(wrapper.findAll('.diff-row--add')).toHaveLength(1)
    expect(wrapper.findAll('.diff-row--equal')).toHaveLength(1)
    expect(wrapper.find('.diff-row--add').text()).toContain('echo THREE')
    expect(wrapper.text()).toContain('+1')
    expect(wrapper.text()).toContain('-1')
  })

  it('shows no-difference hint for identical source', () => {
    const wrapper = mount(DiffViewer, { props: { previous: 'same', next: 'same' } })
    expect(wrapper.text()).toContain('没有差异')
  })
})
