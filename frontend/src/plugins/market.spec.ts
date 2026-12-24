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
