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
})
