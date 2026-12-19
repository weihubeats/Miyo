import { describe, expect, it } from 'vitest'
import { JAVA_VIEW_MODES, resolveJavaViewMode } from './utils/viewMode'

describe('resolveJavaViewMode', () => {
  it('缺省 / 非法值默认本地进程 Attach（不默认 Runtime SDK）', () => {
    expect(resolveJavaViewMode(null)).toBe('attach')
    expect(resolveJavaViewMode(undefined)).toBe('attach')
    expect(resolveJavaViewMode('')).toBe('attach')
    expect(resolveJavaViewMode('bogus')).toBe('attach')
    expect(resolveJavaViewMode('runtime')).toBe('runtime')
  })

  it('四种模式顺序：本地 Attach 在前，Runtime SDK 兼容模式在最后', () => {
    expect(JAVA_VIEW_MODES).toEqual(['attach', 'saved', 'remote', 'runtime'])
  })
})
