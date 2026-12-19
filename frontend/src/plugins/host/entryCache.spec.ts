import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { PluginManifest } from '@/types/generated/PluginManifest'
import type { PluginView } from '@/types/generated/PluginView'
import {
  clearPluginEntryCache,
  isPluginEntryCached,
  loadPluginEntry,
  preloadPluginEntry,
} from '@/plugins/host/entryCache'

const { invokeMock } = vi.hoisted(() => ({ invokeMock: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke: invokeMock }))

function manifest(overrides?: Partial<PluginManifest>): PluginManifest {
  return {
    id: 'com.miyo.kafka',
    name: 'Kafka 调试',
    description: 'Kafka 调试插件',
    version: '0.1.0',
    authors: ['Miyo'],
    kind: 'ui-sidecar',
    entry: 'index.html',
    min_app_version: '0.0.85',
    sdk_version: 1,
    nav: [{ id: 'main', label: 'Kafka 调试', icon: 'server', route: '/p/com-miyo-kafka', order: 45 }],
    permissions: ['std.storage', 'std.events', 'runtime.process.start', 'runtime.process.stop'],
    ...overrides,
  }
}

function view(overrides?: { manifest?: Partial<PluginManifest>; view?: Partial<PluginView> }): PluginView {
  const m = manifest(overrides?.manifest)
  return {
    id: m.id,
    kind: 'ui-sidecar',
    version: m.version,
    state: 'enabled',
    source: 'local',
    manifest: m,
    integrity: 'sha256-a',
    signed: false,
    granted_permissions: m.permissions,
    install_path: '/tmp/plugins/com.miyo.kafka',
    error: null,
    installed_at: '2026-01-01T00:00:00Z',
    updated_at: '2026-01-01T00:00:00Z',
    enabled: true,
    files_verified: false,
    last_verified_at: null,
    ...overrides?.view,
  }
}

beforeEach(() => {
  clearPluginEntryCache()
  invokeMock.mockReset()
})

describe('plugin entry cache', () => {
  it('caches the entry per plugin version and avoids repeated IPC', async () => {
    invokeMock.mockResolvedValue('<html>kafka</html>')
    await expect(loadPluginEntry(view())).resolves.toBe('<html>kafka</html>')
    await expect(loadPluginEntry(view())).resolves.toBe('<html>kafka</html>')
    expect(invokeMock).toHaveBeenCalledTimes(1)
    expect(invokeMock).toHaveBeenCalledWith('plugin:miyo|plugin_read_asset', {
      id: 'com.miyo.kafka',
      relPath: 'index.html',
    })
    expect(isPluginEntryCached(view())).toBe(true)
  })

  it('deduplicates concurrent loads for the same entry', async () => {
    let release: ((value: string) => void) | undefined
    invokeMock.mockImplementation(
      () =>
        new Promise<string>((resolve) => {
          release = resolve
        }),
    )
    const first = loadPluginEntry(view())
    const second = loadPluginEntry(view())
    await vi.waitFor(() => expect(release).toBeTypeOf('function'))
    release?.('<html>once</html>')
    await expect(Promise.all([first, second])).resolves.toEqual([
      '<html>once</html>',
      '<html>once</html>',
    ])
    expect(invokeMock).toHaveBeenCalledTimes(1)
  })

  it('refetches when the plugin version / update marker changes', async () => {
    invokeMock.mockResolvedValueOnce('<html>v1</html>').mockResolvedValueOnce('<html>v2</html>')
    await expect(loadPluginEntry(view())).resolves.toBe('<html>v1</html>')
    const updated = view({
      manifest: { version: '0.1.1' },
      view: { version: '0.1.1', updated_at: '2026-01-02T00:00:00Z', integrity: 'sha256-b' },
    })
    await expect(loadPluginEntry(updated)).resolves.toBe('<html>v2</html>')
    expect(invokeMock).toHaveBeenCalledTimes(2)
  })

  it('preloads only enabled external plugins with an entry', () => {
    invokeMock.mockResolvedValue('<html>pre</html>')
    preloadPluginEntry(view({ view: { enabled: false } }))
    preloadPluginEntry(view({ view: { install_path: null } }))
    preloadPluginEntry(view({ manifest: { entry: undefined }, view: { kind: 'ui' } }))
    expect(invokeMock).not.toHaveBeenCalled()
    preloadPluginEntry(view())
    expect(invokeMock).toHaveBeenCalledTimes(1)
  })
})
