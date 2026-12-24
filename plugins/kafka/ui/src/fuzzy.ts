/**
 * 轻量模糊匹配：优先精确 / 子串命中，其次按顺序的子序列命中；未命中返回 -1。
 * 多词查询按空格拆分，要求每个词都命中，返回总分。
 */
export function fuzzyScore(label: string, query: string): number {
  if (!query) return 0
  const text = label.toLowerCase()
  if (text === query) return 1000
  const index = text.indexOf(query)
  if (index >= 0) {
    return 700 - index * 2 - (text.length - query.length) * 0.15
  }
  let cursor = 0
  let score = 0
  let streak = 0
  for (let i = 0; i < query.length; i += 1) {
    const char = query[i]
    let found = -1
    while (cursor < text.length) {
      if (text[cursor] === char) {
        found = cursor
        break
      }
      cursor += 1
    }
    if (found < 0) return -1
    if (streak > 0) score += 6 + streak * 2
    else score += 4
    const previous = found > 0 ? text[found - 1] : ''
    if (found === 0 || previous === '.' || previous === '_' || previous === '-' || previous === '/') {
      score += 8
    }
    streak += 1
    cursor = found + 1
  }
  return score - text.length * 0.04
}

/** 多词模糊匹配：所有词都需命中，返回累计分数；任一未命中返回 -1。 */
export function fuzzyMatchScore(label: string, query: string): number {
  const trimmed = query.trim().toLowerCase()
  if (!trimmed) return 0
  const tokens = trimmed.split(/\s+/)
  let total = 0
  for (const token of tokens) {
    const score = fuzzyScore(label, token)
    if (score < 0) return -1
    total += score
  }
  return total
}
