import { describe, expect, it } from 'vitest'
import {
  initialSidecarState,
  reduceSidecarLifecycle,
  runningSidecarState,
} from '@/plugins/sidecarState'

describe('sidecarState', () => {
  it('crashed → restarting → started clears last error and updates pid', () => {
    let state = runningSidecarState({
      pid: 100,
      sidecar_version: '0.1.0',
      restarts_last_hour: 0,
      last_error: null,
    })
    state = reduceSidecarLifecycle(state, {
      type: 'crashed',
      plugin_id: 'com.miyo.kafka',
      pid: 100,
      code: 1,
      reason: 'process exited',
      will_restart: true,
    })
    expect(state.phase).toBe('restarting')
    expect(state.lastError).toContain('process exited')
    expect(state.lastError).toContain('code=1')

    state = reduceSidecarLifecycle(state, {
      type: 'restarting',
      plugin_id: 'com.miyo.kafka',
      attempt: 1,
      backoff_ms: 200,
    })
    expect(state.restarts).toBe(1)
    state = reduceSidecarLifecycle(state, {
      type: 'started',
      plugin_id: 'com.miyo.kafka',
      pid: 200,
      sidecar_version: '0.1.0',
      restarts: 1,
    })
    expect(state.phase).toBe('running')
    expect(state.pid).toBe(200)
    expect(state.lastError).toBe('')
  })

  it('ignores a late stopped/crashed event from an old generation', () => {
    const current = runningSidecarState({
      pid: 200,
      sidecar_version: '0.1.0',
      restarts_last_hour: 1,
      last_error: null,
    })
    expect(
      reduceSidecarLifecycle(current, {
        type: 'stopped',
        plugin_id: 'com.miyo.kafka',
        pid: 100,
        reason: 'old process',
      }),
    ).toBe(current)
    expect(
      reduceSidecarLifecycle(current, {
        type: 'crashed',
        plugin_id: 'com.miyo.kafka',
        pid: 100,
        code: 1,
        reason: 'old process',
        will_restart: false,
      }),
    ).toBe(current)
  })

  it('off-policy crash and abandoned restart surface as error', () => {
    let state = runningSidecarState({
      pid: 1,
      sidecar_version: '0.1.0',
      restarts_last_hour: 0,
      last_error: null,
    })
    state = reduceSidecarLifecycle(state, {
      type: 'crashed',
      plugin_id: 'com.miyo.kafka',
      pid: 1,
      code: 137,
      reason: 'killed',
      will_restart: false,
    })
    expect(state.phase).toBe('error')
    expect(state.lastError).toContain('code=137')

    state = reduceSidecarLifecycle(initialSidecarState(), {
      type: 'abandoned',
      plugin_id: 'com.miyo.kafka',
      message: 'restart limit reached',
    })
    expect(state.phase).toBe('error')
    expect(state.lastError).toBe('restart limit reached')
    expect(state.pid).toBeNull()
  })
})
