import { describe, expect, it } from 'vitest'
import { isMarketPlatformSupported, resolveMarketDownloadUrl } from '@/plugins/market'

describe('市场索引下载地址解析', () => {
  const kafka = {
    download_url: '',
    downloads: {
      'macos-arm64': 'https://example.com/kafka-macos-arm64.miyo',
      'linux-x64': 'https://example.com/kafka-linux-x64.miyo',
    },
  }

  it('命中平台时取 downloads 对应地址', () => {
    expect(resolveMarketDownloadUrl(kafka, 'macos-arm64')).toBe(
      'https://example.com/kafka-macos-arm64.miyo',
    )
  })

  it('平台缺失且无通用地址时返回空串并判定不支持', () => {
    expect(resolveMarketDownloadUrl(kafka, 'windows-x64')).toBe('')
    expect(isMarketPlatformSupported(kafka, 'windows-x64')).toBe(false)
  })

  it('无 downloads 映射的平台无关插件用 download_url', () => {
    const generic = { download_url: 'https://example.com/hello.miyo' }
    expect(resolveMarketDownloadUrl(generic, 'linux-x64')).toBe('https://example.com/hello.miyo')
    expect(isMarketPlatformSupported(generic, 'linux-x64')).toBe(true)
  })

  it('平台缺失但有通用回退地址时仍可用', () => {
    const fallback = { download_url: 'https://example.com/any.miyo', downloads: kafka.downloads }
    expect(resolveMarketDownloadUrl(fallback, 'windows-x64')).toBe('https://example.com/any.miyo')
    expect(isMarketPlatformSupported(fallback, 'windows-x64')).toBe(true)
  })
})

import fs from 'node:fs'
import path from 'node:path'
import crypto from 'node:crypto'
import { isMarketVersionNewer } from '@/plugins/market'

const OFFICIAL_PUBKEYS = [
  '92739639878299e7f459b10fe3ba2c6994559594ff2feb1cbf61eef3d71cd206',
  'c65be358e769862ea79ce4edbd71543df6ef365d85fd054bb4a80071f399d79c',
]

interface MarketIndexJson {
  signature?: string
  plugins: Array<{
    id: string
    version: string
    min_app_version: string
    sdk_version: number
    permissions: string[]
    download_url: string
    downloads?: Record<string, string>
  }>
}

function readIndex(): MarketIndexJson {
  const file = path.resolve(process.cwd(), '../docs/market/index.json')
  return JSON.parse(fs.readFileSync(file, 'utf8')) as MarketIndexJson
}

function canonicalize(value: unknown): string {
  if (Array.isArray(value)) return `[${value.map(canonicalize).join(',')}]`
  if (value !== null && typeof value === 'object') {
    const obj = value as Record<string, unknown>
    return `{${Object.keys(obj)
      .sort()
      .map((k) => `${JSON.stringify(k)}:${canonicalize(obj[k])}`)
      .join(',')}}`
  }
  return JSON.stringify(value)
}

function verifyIndexSignature(index: MarketIndexJson): boolean {
  if (!index.signature) return false
  const unsigned = { ...index } as Record<string, unknown>
  delete unsigned.signature
  const payload = Buffer.from(canonicalize(unsigned), 'utf8')
  for (const pub of OFFICIAL_PUBKEYS) {
    const spki = Buffer.concat([
      Buffer.from('302a300506032b6570032100', 'hex'),
      Buffer.from(pub, 'hex'),
    ])
    const key = crypto.createPublicKey({ key: spki, format: 'der', type: 'spki' })
    if (crypto.verify(null, payload, key, Buffer.from(index.signature, 'hex'))) return true
  }
  return false
}

describe('官方市场索引：XXL-JOB 条目与信任等级', () => {
  const index = readIndex()
  const xxl = index.plugins.find((p) => p.id === 'com.miyo.xxl-job')
  const PLATFORMS = ['macos-arm64', 'macos-x64', 'linux-x64', 'windows-x64']

  it('XXL-JOB 条目元数据与 manifest 一致，四平台下载地址真实可解析', () => {
    expect(xxl).toBeTruthy()
    expect(xxl!.version).toBe('0.0.1')
    expect(xxl!.min_app_version).toBe('0.0.86')
    expect(xxl!.sdk_version).toBe(1)
    expect(xxl!.permissions).toEqual([
      'std.storage',
      'std.events',
      'runtime.process.start',
      'runtime.process.stop',
    ])
    expect(Object.keys(xxl!.downloads ?? {}).sort()).toEqual([...PLATFORMS].sort())
    for (const platform of PLATFORMS) {
      const expected = `https://github.com/weihubeats/Miyo/releases/download/xxl-job-v0.0.1/com.miyo.xxl-job-0.0.1-${platform}.miyo`
      expect(resolveMarketDownloadUrl(xxl!, platform)).toBe(expected)
      expect(isMarketPlatformSupported(xxl!, platform)).toBe(true)
    }
    // 缺失平台且无通用回退：正确判定不可用
    expect(resolveMarketDownloadUrl(xxl!, 'linux-arm64')).toBe('')
    expect(isMarketPlatformSupported(xxl!, 'linux-arm64')).toBe(false)
  })

  it('版本比较：逐段比较且不把同版本 / 旧版本误判为可更新', () => {
    expect(isMarketVersionNewer('0.0.1', '0.0.1')).toBe(false)
    expect(isMarketVersionNewer('0.0.1', '0.0.0')).toBe(true)
    expect(isMarketVersionNewer('0.0.10', '0.0.9')).toBe(true)
    expect(isMarketVersionNewer('0.1.0', '0.0.99')).toBe(true)
    expect(isMarketVersionNewer('0.0.1', '0.1.0')).toBe(false)
    expect(isMarketVersionNewer('0.0.1', null)).toBe(true)
  })

  it('市场索引为官方签名（信任等级 official），篡改后验签失败', () => {
    expect(index.signature).toMatch(/^[0-9a-f]{128}$/)
    expect(verifyIndexSignature(index)).toBe(true)
    // 篡改条目后签名不再匹配（宿主会硬失败拒绝展示）
    const tampered: MarketIndexJson = JSON.parse(JSON.stringify(index))
    const entry = tampered.plugins.find((p) => p.id === 'com.miyo.xxl-job')!
    entry.version = '9.9.9'
    expect(verifyIndexSignature(tampered)).toBe(false)
  })
})
