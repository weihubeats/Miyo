import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { describe, it } from 'node:test'
import { loadRegistry, resolvePluginRelease } from './plugin_release.mjs'

describe('plugin release registry', () => {
  it('loads the kafka plugin entry', () => {
    const plugins = loadRegistry()
    assert.equal(plugins.some((plugin) => plugin.id === 'kafka' && plugin.tag_prefix === 'kafka-v'), true)
  })

  it('resolves kafka-v tags against the current manifest version', () => {
    const plugins = loadRegistry()
    const kafka = plugins.find((plugin) => plugin.id === 'kafka')
    const version = JSON.parse(readFileSync('plugins/kafka/manifest.json', 'utf8')).version
    const resolved = resolvePluginRelease(`${kafka.tag_prefix}${version}`, plugins)
    assert.equal(resolved.plugin_id, 'kafka')
    assert.equal(resolved.version, version)
    assert.equal(resolved.sidecar_bin, 'kafka-sidecar')
    assert.equal(resolved.package_script, 'plugins/kafka/scripts/package.sh')
  })

  it('rejects unknown tags and version mismatches', () => {
    const plugins = loadRegistry()
    assert.throws(() => resolvePluginRelease('redis-v0.1.0', plugins), /未登记的插件 tag/)
    assert.throws(() => resolvePluginRelease('kafka-v9.9.9', plugins), /不一致/)
    assert.throws(() => resolvePluginRelease('kafka-v', plugins), /不是 X.Y.Z/)
    assert.throws(() => resolvePluginRelease('v0.0.86', plugins), /未登记的插件 tag/)
  })

  it('market index kafka entry stays in sync with manifest and platform downloads', () => {
    const manifest = JSON.parse(readFileSync('plugins/kafka/manifest.json', 'utf8'))
    const index = JSON.parse(readFileSync('docs/market/index.json', 'utf8'))
    const entry = index.plugins.find((plugin) => plugin.id === manifest.id)
    assert.ok(entry, 'docs/market/index.json 缺少 com.miyo.kafka')
    assert.equal(entry.version, manifest.version)
    assert.equal(entry.min_app_version, manifest.min_app_version)
    assert.equal(entry.sdk_version, manifest.sdk_version)
    assert.deepEqual(entry.permissions, manifest.permissions)
    for (const platform of ['macos-arm64', 'macos-x64', 'linux-x64', 'windows-x64']) {
      assert.equal(
        entry.downloads[platform],
        `https://github.com/weihubeats/Miyo/releases/download/kafka-v${manifest.version}/com.miyo.kafka-${manifest.version}-${platform}.miyo`,
      )
    }
  })
})
