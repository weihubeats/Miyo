/**
 * 进程展示辅助单测：JVM 参数摘要派生、脱敏、后端字段优先。
 */
import { describe, expect, it } from 'vitest'
import {
  deriveJvmArgsSummary,
  jvmArgsSummary,
  mainClassOf,
  workingDirOf,
} from './utils/processInfo'
import type { JavaProcessInfo } from '@/types/miyoApi'

function proc(overrides: Partial<JavaProcessInfo> = {}): JavaProcessInfo {
  return {
    pid: 100,
    main_class: 'com.example.App',
    display_name: 'com.example.App',
    command_line: '/usr/bin/java -Xmx512m -Dspring.datasource.password=pg123 -jar /opt/app.jar --port=8080',
    java_executable: '/usr/bin/java',
    java_home: '/jdk',
    java_version: '17.0.16',
    jvm_vendor: 'Azul',
    kind: 'jdk',
    started_at: '',
    elapsed: '01:00',
    uid: '501',
    attachable: true,
    attach_block_reason: null,
    attached: false,
    source: 'os_scan',
    ...overrides,
  }
}

describe('processInfo', () => {
  it('从命令行派生 JVM 参数摘要并脱敏敏感值', () => {
    const summary = deriveJvmArgsSummary(
      '/usr/bin/java -Xmx512m -Dspring.datasource.password=pg123 -XX:+UseG1GC -jar /opt/app.jar --port=8080',
    )
    expect(summary).toContain('-Xmx512m')
    expect(summary).toContain('-XX:+UseG1GC')
    expect(summary).toContain('-Dspring.datasource.password=***')
    expect(summary).not.toContain('pg123')
    expect(summary).not.toContain('--port=8080')
  })

  it('无 JVM 参数时返回空串', () => {
    expect(deriveJvmArgsSummary('/usr/bin/java com.example.App')).toBe('')
    expect(deriveJvmArgsSummary('java -jar app.jar')).toBe('')
  })

  it('优先后端返回的 jvm_args_summary / working_dir', () => {
    const p = proc({ jvm_args_summary: '-Xms128m -Xmx256m', working_dir: '/srv/app' })
    expect(jvmArgsSummary(p)).toBe('-Xms128m -Xmx256m')
    expect(workingDirOf(p)).toBe('/srv/app')
    expect(mainClassOf(p)).toBe('com.example.App')
  })

  it('旧后端缺字段时工作目录返回空串（不伪造）', () => {
    const p = proc({ working_dir: undefined, jvm_args_summary: undefined })
    expect(workingDirOf(p)).toBe('')
    expect(jvmArgsSummary(p)).toContain('-Xmx512m')
  })
})
