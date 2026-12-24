/**
 * 消息模板目录辅助：分类、搜索、复制与最近使用。
 * 纯函数模块，便于 Node 单测；持久化仍由 messageTemplates.ts 负责。
 */
import type { MessageFormat, ProduceHeader } from './produce'

export interface CatalogTemplate {
  id: string
  name: string
  topic: string
  format: MessageFormat
  key: string
  value: string
  headers: ProduceHeader[]
  category?: string
  last_used_ms?: number
  saved_at_ms: number
}

export interface TemplateFilter {
  query: string
  /** 'all' | 'recent' | 'uncategorized' | 具体分类名 */
  category: string
  format: MessageFormat | 'all'
}

export const DEFAULT_TEMPLATE_CATEGORIES = ['常用', '测试', '事件', '通知']
export const UNCATEGORIZED_LABEL = '未分类'
export const TEMPLATE_CATEGORY_MAX_LEN = 24

export function templateCategoryLabel(category?: string): string {
  return category && category.trim() ? category.trim() : UNCATEGORIZED_LABEL
}

export function templateCategories(templates: CatalogTemplate[]): string[] {
  const set = new Set<string>(DEFAULT_TEMPLATE_CATEGORIES)
  for (const template of templates) {
    const category = template.category?.trim()
    if (category) set.add(category)
  }
  return [...set]
}

export function filterTemplates<T extends CatalogTemplate>(
  templates: T[],
  filter: TemplateFilter,
): T[] {
  const query = filter.query.trim().toLowerCase()
  const matched = templates.filter((template) => {
    if (filter.format !== 'all' && template.format !== filter.format) return false
    if (filter.category === 'recent') {
      if (!template.last_used_ms || template.last_used_ms <= 0) return false
    } else if (filter.category === 'uncategorized') {
      if (template.category?.trim()) return false
    } else if (filter.category !== 'all') {
      if (template.category?.trim() !== filter.category) return false
    }
    if (!query) return true
    const haystack = [
      template.name,
      template.topic,
      template.key,
      template.value,
      template.category ?? '',
      ...template.headers.flatMap((header) => [header.key, header.value]),
    ]
      .join('\n')
      .toLowerCase()
    return haystack.includes(query)
  })
  const recentMode = filter.category === 'recent'
  return matched.sort((a, b) => {
    if (recentMode) {
      const diff = (b.last_used_ms ?? 0) - (a.last_used_ms ?? 0)
      if (diff !== 0) return diff
    }
    return b.saved_at_ms - a.saved_at_ms
  })
}

export function uniqueTemplateName(base: string, existingNames: string[]): string {
  const taken = new Set(existingNames)
  if (!taken.has(base)) return base
  for (let index = 2; index < 1000; index += 1) {
    const candidate = `${base} ${index}`
    if (!taken.has(candidate)) return candidate
  }
  return `${base} 副本 ${Date.now()}`
}

/** 复制模板：生成新 id 与不冲突的名称，不继承最近使用时间。 */
export function duplicateTemplate<T extends CatalogTemplate>(
  template: T,
  existingNames: string[],
  nowMs = Date.now(),
): T {
  return {
    ...template,
    id: `tpl-${nowMs}-${Math.random().toString(16).slice(2)}`,
    name: uniqueTemplateName(`${template.name} 副本`, existingNames),
    saved_at_ms: nowMs,
    last_used_ms: 0,
  }
}

/** 记录模板最近一次使用；不改变其余字段。 */
export function withRecentUse<T extends CatalogTemplate>(template: T, nowMs = Date.now()): T {
  return { ...template, last_used_ms: nowMs }
}
