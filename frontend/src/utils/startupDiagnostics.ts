/**
 * 启动期诊断辅助（issue #192）：
 * 1. reportStartupStage：向壳侧内存面包屑写入当前到达的里程碑；
 * 2. getDiagStartupMode / applyDiagCssOverrides：读取壳侧注入的
 *    `window.__MIYO_DIAG_STARTUP__`（对应环境变量 `MIYO_DIAG_STARTUP`），
 *    在问题复现机器上二分隔离字体 / 动画 / 插件 / ProjectList。
 */

export type DiagStartupMode =
  | 'plain-html'
  | 'no-projectlist'
  | 'no-fonts'
  | 'no-plugins'
  | 'no-anim'

const VALID_MODES = new Set<string>([
  'plain-html',
  'no-projectlist',
  'no-fonts',
  'no-plugins',
  'no-anim',
])

const reportedStages = new Set<string>()

export function getDiagStartupMode(): DiagStartupMode | null {
  const raw = (window as unknown as { __MIYO_DIAG_STARTUP__?: unknown }).__MIYO_DIAG_STARTUP__
  if (typeof raw !== 'string') return null
  const normalized = raw.trim().toLowerCase()
  return VALID_MODES.has(normalized) ? (normalized as DiagStartupMode) : null
}

/**
 * 向上报一次启动阶段（同阶段去重，只在启动期触发极少数次，零常驻开销）。
 */
export function reportStartupStage(stage: string): void {
  if (!stage || reportedStages.has(stage)) return
  reportedStages.add(stage)
  const internals = (
    window as unknown as {
      __TAURI_INTERNALS__?: { invoke?: (cmd: string, args?: unknown) => Promise<unknown> }
    }
  ).__TAURI_INTERNALS__
  if (!internals?.invoke) return
  void internals.invoke('plugin:miyo|report_startup_stage', { stage }).catch(() => {})
}

/**
 * 在样式表加载后应用隔离开关对应的运行期 CSS 覆盖（默认无任何动作）。
 */
export function applyDiagCssOverrides(mode: DiagStartupMode | null): void {
  if (!mode || typeof document === 'undefined') return
  if (mode === 'no-fonts') {
    document.documentElement?.setAttribute('data-safe-fonts', '1')
    const style = document.createElement('style')
    style.id = 'miyo-diag-no-fonts'
    style.textContent =
      ':root { --font-ui: sans-serif !important; --font-mono: monospace !important; } body, * { font-family: sans-serif !important; }'
    document.head?.appendChild(style)
  } else if (mode === 'no-anim') {
    const style = document.createElement('style')
    style.id = 'miyo-diag-no-anim'
    style.textContent =
      '*, *::before, *::after { animation: none !important; transition: none !important; backdrop-filter: none !important; -webkit-backdrop-filter: none !important; }'
    document.head?.appendChild(style)
  }
}
