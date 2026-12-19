/**
 * Java 调试工作台视图模式解析：默认本地进程（动态 Attach，零侵入）。
 */
export type JavaViewMode = 'attach' | 'saved' | 'remote' | 'runtime'

export const JAVA_VIEW_MODES: JavaViewMode[] = ['attach', 'saved', 'remote', 'runtime']

/** 解析持久化的视图模式；缺省 / 非法值一律回落到默认的本地 Attach。 */
export function resolveJavaViewMode(raw: string | null | undefined): JavaViewMode {
  if (raw === 'attach' || raw === 'saved' || raw === 'remote' || raw === 'runtime') return raw
  return 'attach'
}
