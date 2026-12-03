import { afterEach, describe, expect, it, vi } from 'vitest'
import {
  applyDiagCssOverrides,
  getDiagStartupMode,
  reportStartupStage,
} from '@/utils/startupDiagnostics'

describe('startupDiagnostics', () => {
  afterEach(() => {
    delete (window as unknown as { __MIYO_DIAG_STARTUP__?: unknown }).__MIYO_DIAG_STARTUP__
    delete (window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__
    document.documentElement.removeAttribute('data-safe-fonts')
    document.getElementById('miyo-diag-no-fonts')?.remove()
    document.getElementById('miyo-diag-no-anim')?.remove()
  })

  it('只识别白名单中的启动隔离模式', () => {
    expect(getDiagStartupMode()).toBeNull()
    ;(window as unknown as { __MIYO_DIAG_STARTUP__?: unknown }).__MIYO_DIAG_STARTUP__ = ' NO-FONTS '
    expect(getDiagStartupMode()).toBe('no-fonts')
    ;(window as unknown as { __MIYO_DIAG_STARTUP__?: unknown }).__MIYO_DIAG_STARTUP__ = 'unknown'
    expect(getDiagStartupMode()).toBeNull()
  })

  it('reportStartupStage 同阶段只上报一次', () => {
    const invoke = vi.fn().mockResolvedValue(null)
    ;(window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = { invoke }
    reportStartupStage('spec-stage-unique')
    reportStartupStage('spec-stage-unique')
    expect(invoke).toHaveBeenCalledTimes(1)
    expect(invoke).toHaveBeenCalledWith('plugin:miyo|report_startup_stage', {
      stage: 'spec-stage-unique',
    })
  })

  it('applyDiagCssOverrides 注入对应样式覆盖', () => {
    applyDiagCssOverrides('no-fonts')
    expect(document.documentElement.getAttribute('data-safe-fonts')).toBe('1')
    expect(document.getElementById('miyo-diag-no-fonts')?.textContent).toContain('sans-serif')
    applyDiagCssOverrides('no-anim')
    expect(document.getElementById('miyo-diag-no-anim')?.textContent).toContain('animation: none')
  })
})
