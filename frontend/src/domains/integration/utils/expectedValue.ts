/** 断言期望值转型（数字 / 布尔 / 空）。 */
export function coerceExpected(raw: string): unknown {
  const v = raw.trim()
  if (v === '') return null
  if (v === 'true') return true
  if (v === 'false') return false
  if (v.startsWith('{') || v.startsWith('[')) {
    try {
      return JSON.parse(v)
    } catch {
      /* 非法 JSON 按字符串 */
    }
  }
  const n = Number(v)
  if (v !== '' && Number.isFinite(n)) return n
  return v
}
