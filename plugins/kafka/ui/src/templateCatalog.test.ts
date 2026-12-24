import assert from 'node:assert/strict'
import test from 'node:test'
import {
  duplicateTemplate,
  filterTemplates,
  templateCategories,
  templateCategoryLabel,
  withRecentUse,
  type CatalogTemplate,
} from './templateCatalog.ts'

function tpl(overrides: Partial<CatalogTemplate> & { id: string; name: string }): CatalogTemplate {
  return {
    topic: 'orders',
    format: 'json',
    key: '',
    value: '{"a":1}',
    headers: [],
    saved_at_ms: 1000,
    category: '',
    last_used_ms: 0,
    ...overrides,
  }
}

test('分类、格式与关键字搜索组合过滤', () => {
  const templates = [
    tpl({ id: '1', name: '订单事件', category: '事件', format: 'json', value: '{"event":"created"}' }),
    tpl({ id: '2', name: '调试文本', category: '测试', format: 'text', value: 'ping', topic: 'debug' }),
    tpl({ id: '3', name: '未分类模板', last_used_ms: 5000 }),
  ]
  assert.deepEqual(templateCategories(templates).slice(0, 4), ['常用', '测试', '事件', '通知'])
  assert.equal(templateCategoryLabel(''), '未分类')
  assert.equal(templateCategoryLabel('事件'), '事件')
  assert.equal(
    filterTemplates(templates, { query: '', category: '事件', format: 'all' }).length,
    1,
  )
  assert.equal(
    filterTemplates(templates, { query: 'ping', category: 'all', format: 'all' }).length,
    1,
  )
  assert.equal(
    filterTemplates(templates, { query: '', category: 'uncategorized', format: 'all' }).length,
    1,
  )
  assert.equal(
    filterTemplates(templates, { query: '', category: 'recent', format: 'all' })[0].id,
    '3',
  )
})

test('复制模板生成唯一名称并重置最近使用时间', () => {
  const original = tpl({ id: '1', name: '订单', category: '事件', last_used_ms: 8000 })
  const copy = duplicateTemplate(original, ['订单'], 9000)
  assert.notEqual(copy.id, original.id)
  assert.equal(copy.name, '订单 副本')
  assert.equal(copy.category, '事件')
  assert.equal(copy.last_used_ms, 0)
  assert.equal(copy.saved_at_ms, 9000)
  const second = duplicateTemplate(original, ['订单', '订单 副本'], 9001)
  assert.equal(second.name, '订单 副本 2')
})

test('最近使用按时间倒序排列', () => {
  const templates = [
    tpl({ id: '1', name: 'A', last_used_ms: 1000 }),
    tpl({ id: '2', name: 'B', last_used_ms: 9000 }),
    tpl({ id: '3', name: 'C', last_used_ms: 0 }),
  ]
  const used = withRecentUse(templates[2], 12_000)
  assert.equal(used.last_used_ms, 12_000)
  const recent = filterTemplates([templates[0], templates[1], used], {
    query: '',
    category: 'recent',
    format: 'all',
  })
  assert.deepEqual(recent.map((item) => item.id), ['3', '2', '1'])
})
