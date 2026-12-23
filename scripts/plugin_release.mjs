#!/usr/bin/env node
/**
 * 独立插件发布解析：把 tag 映射到 .github/plugin-release.json 中的插件，
 * 并校验 tag 版本与 manifest.version 一致。
 *
 * 用法：
 *   node scripts/plugin_release.mjs resolve <tag>
 *   node scripts/plugin_release.mjs resolve <tag> --json
 *
 * 默认输出 KEY=VALUE，供 GitHub Actions 写入 GITHUB_OUTPUT。
 */
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const REGISTRY_PATH = path.join(ROOT, '.github/plugin-release.json')
const SEMVER = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/

export function loadRegistry(registryPath = REGISTRY_PATH) {
  const raw = JSON.parse(fs.readFileSync(registryPath, 'utf8'))
  if (!Array.isArray(raw.plugins) || raw.plugins.length === 0) {
    throw new Error('plugin-release.json 缺少 plugins 列表')
  }
  const prefixes = new Set()
  const ids = new Set()
  for (const plugin of raw.plugins) {
    for (const key of ['id', 'tag_prefix', 'dir', 'release_name', 'package_script', 'packages_dir']) {
      if (!plugin[key] || typeof plugin[key] !== 'string') {
        throw new Error(`插件登记缺少 ${key}`)
      }
    }
    if (!plugin.tag_prefix.endsWith('-v')) {
      throw new Error(`tag_prefix 必须以 -v 结尾：${plugin.tag_prefix}`)
    }
    if (prefixes.has(plugin.tag_prefix) || ids.has(plugin.id)) {
      throw new Error(`插件登记重复：${plugin.id} / ${plugin.tag_prefix}`)
    }
    prefixes.add(plugin.tag_prefix)
    ids.add(plugin.id)
  }
  return raw.plugins
}

export function resolvePluginRelease(tag, plugins, root = ROOT) {
  if (!tag) throw new Error('缺少插件 tag')
  const matches = plugins
    .filter((plugin) => tag.startsWith(plugin.tag_prefix))
    .sort((a, b) => b.tag_prefix.length - a.tag_prefix.length)
  if (matches.length === 0) {
    throw new Error(`未登记的插件 tag：${tag}`)
  }
  const plugin = matches[0]
  const version = tag.slice(plugin.tag_prefix.length)
  if (!SEMVER.test(version)) {
    throw new Error(`tag 版本不是 X.Y.Z：${tag}`)
  }

  const manifestPath = path.join(root, plugin.dir, 'manifest.json')
  if (!fs.existsSync(manifestPath)) {
    throw new Error(`缺少 ${plugin.dir}/manifest.json`)
  }
  const manifest = JSON.parse(fs.readFileSync(manifestPath, 'utf8'))
  if (manifest.version !== version) {
    throw new Error(`tag ${tag} 与 ${plugin.dir}/manifest.json 版本 (${manifest.version}) 不一致`)
  }

  const packageScript = path.join(root, plugin.package_script)
  if (!fs.existsSync(packageScript)) {
    throw new Error(`缺少打包脚本 ${plugin.package_script}`)
  }
  if (plugin.ui_dir) {
    const uiPkg = path.join(root, plugin.ui_dir, 'package.json')
    if (!fs.existsSync(uiPkg)) throw new Error(`缺少 ${plugin.ui_dir}/package.json`)
  }
  if (plugin.sidecar_manifest) {
    if (!plugin.sidecar_bin) throw new Error(`${plugin.id} 声明了 sidecar_manifest 但缺少 sidecar_bin`)
    const sidecarManifest = path.join(root, plugin.sidecar_manifest)
    if (!fs.existsSync(sidecarManifest)) {
      throw new Error(`缺少 ${plugin.sidecar_manifest}`)
    }
  }

  const uiLockfile = plugin.ui_dir ? `${plugin.ui_dir}/package-lock.json` : ''
  return {
    plugin_id: plugin.id,
    plugin_dir: plugin.dir,
    release_name: plugin.release_name,
    version,
    tag,
    ui_dir: plugin.ui_dir || '',
    ui_lockfile: uiLockfile && fs.existsSync(path.join(root, uiLockfile)) ? uiLockfile : '',
    sidecar_manifest: plugin.sidecar_manifest || '',
    sidecar_bin: plugin.sidecar_bin || '',
    package_script: plugin.package_script,
    packages_dir: plugin.packages_dir,
    docs: plugin.docs || `${plugin.dir}/`,
  }
}

function toOutputLines(resolved) {
  return Object.entries(resolved)
    .map(([key, value]) => `${key}=${value}`)
    .join('\n')
}

function main(argv) {
  const [cmd, tag, ...rest] = argv
  if (cmd !== 'resolve' || !tag) {
    console.error('用法：node scripts/plugin_release.mjs resolve <tag> [--json]')
    process.exitCode = 1
    return
  }
  const resolved = resolvePluginRelease(tag, loadRegistry())
  if (rest.includes('--json')) {
    console.log(JSON.stringify(resolved, null, 2))
    return
  }
  console.log(toOutputLines(resolved))
}

if (process.argv[1] && fileURLToPath(import.meta.url) === path.resolve(process.argv[1])) {
  try {
    main(process.argv.slice(2))
  } catch (err) {
    console.error(err instanceof Error ? err.message : err)
    process.exitCode = 1
  }
}
