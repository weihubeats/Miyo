/**
 * Attach 错误分类单测：确保每种失败原因都映射到明确类别（不退化成通用「连接失败」）。
 */
import { describe, expect, it } from 'vitest'
import {
  ATTACH_ERROR_KEYS,
  attachErrorHintKey,
  attachErrorTitleKey,
  classifyAttachError,
  classifyBlockReason,
  CONNECTION_STATE_KEYS,
} from './utils/attachError'
import { zh } from '@/i18n/zh'
import { en } from '@/i18n/en'

describe('classifyAttachError', () => {
  it('目标 JVM 不支持 Attach', () => {
    expect(
      classifyAttachError(new Error('目标 JVM 不支持 attach：DisableAttachMechanism')).kind,
    ).toBe('unsupported')
    expect(classifyAttachError({ code: 'FORBIDDEN', message: 'attach_not_supported' }).kind).toBe(
      'unsupported',
    )
  })

  it('Attach API / 工具链不可用', () => {
    expect(classifyAttachError('Attach 工具 jar 缺失（launcher=...）').kind).toBe(
      'attach_api_unavailable',
    )
    expect(classifyAttachError('未发现可用 JDK：Attach 需要一个完整 JDK').kind).toBe(
      'attach_api_unavailable',
    )
    expect(classifyAttachError({ code: 'NOT_FOUND', message: '无 Attach 工具链' }).kind).toBe(
      'attach_api_unavailable',
    )
  })

  it('权限不足', () => {
    expect(classifyAttachError('attach 权限不足：permission_denied').kind).toBe('permission_denied')
    expect(
      classifyAttachError('进程属于其他用户（uid 0），当前用户（uid 501）无权 attach').kind,
    ).toBe('permission_denied')
  })

  it('进程已退出', () => {
    expect(classifyAttachError('进程不存在：No such process').kind).toBe('process_exited')
    expect(classifyAttachError('进程 1234 不存在（可能已退出）').kind).toBe('process_exited')
  })

  it('JVM 版本不兼容（优先于 Agent 加载失败）', () => {
    expect(
      classifyAttachError('Agent 初始化失败：java.lang.UnsupportedClassVersionError').kind,
    ).toBe('jvm_incompatible')
    expect(classifyAttachError('无法识别目标 JVM 版本（java 可执行不可探测）').kind).toBe(
      'jvm_incompatible',
    )
  })

  it('Agent 加载失败', () => {
    expect(classifyAttachError('Agent 加载失败：AgentLoadException').kind).toBe('agent_load_failed')
    expect(classifyAttachError('Agent 初始化失败：timeout waiting infoFile').kind).toBe(
      'agent_load_failed',
    )
  })

  it('端口占用（优先于连接拒绝 / 超时）', () => {
    expect(classifyAttachError('Agent 初始化失败：java.net.BindException: Address already in use').kind).toBe(
      'port_in_use',
    )
    expect(classifyAttachError('端口 9918 已被占用').kind).toBe('port_in_use')
  })

  it('连接超时', () => {
    expect(classifyAttachError('attach 超时：launcher attach 超时（25000ms）').kind).toBe('timeout')
  })

  it('目标进程拒绝连接', () => {
    expect(classifyAttachError('Connection refused: 127.0.0.1:49152').kind).toBe(
      'connection_refused',
    )
    expect(classifyAttachError('目标进程拒绝连接').kind).toBe('connection_refused')
  })

  it('非 Java 进程', () => {
    expect(classifyAttachError('pid 42 不是 Java 进程：/bin/bash').kind).toBe('not_java')
  })

  it('未知错误保留原始详情', () => {
    const failure = classifyAttachError(new Error('some weird failure'))
    expect(failure.kind).toBe('unknown')
    expect(failure.detail).toBe('some weird failure')
  })

  it('错误文案 key 完整且在中英文词典中存在', () => {
    const zhDict = zh as unknown as Record<string, string>
    const enDict = en as unknown as Record<string, string>
    for (const kind of Object.keys(ATTACH_ERROR_KEYS) as (keyof typeof ATTACH_ERROR_KEYS)[]) {
      for (const key of [attachErrorTitleKey(kind), attachErrorHintKey(kind)]) {
        expect(zhDict[key], `zh missing ${key}`).toBeTruthy()
        expect(enDict[key], `en missing ${key}`).toBeTruthy()
      }
    }
    for (const state of Object.keys(CONNECTION_STATE_KEYS) as (keyof typeof CONNECTION_STATE_KEYS)[]) {
      const key = CONNECTION_STATE_KEYS[state].label
      expect(zhDict[key], `zh missing ${key}`).toBeTruthy()
      expect(enDict[key], `en missing ${key}`).toBeTruthy()
    }
  })
})

describe('classifyBlockReason', () => {
  it('进程扫描 block reason 归类', () => {
    expect(classifyBlockReason('进程属于其他用户（uid 0），当前用户无权 attach')).toBe(
      'permission_denied',
    )
    expect(classifyBlockReason('无法识别目标 JVM 版本（java 可执行不可探测）')).toBe(
      'jvm_incompatible',
    )
    expect(classifyBlockReason('该 pid 不是 Java 进程')).toBe('not_java')
    expect(
      classifyBlockReason('未通过 Attach listener 探测（可能非 HotSpot JVM、禁止 attach）'),
    ).toBe('unsupported')
    expect(classifyBlockReason('某个未知原因')).toBeNull()
    expect(classifyBlockReason(null)).toBeNull()
  })
})
