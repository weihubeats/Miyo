/**
 * 进程展示辅助：JVM 参数摘要与工作目录的读取回退。
 *
 * 后端新版本直接返回 `jvm_args_summary` / `working_dir`；旧版后端或测试夹具
 * 缺少字段时，JVM 参数摘要可从已脱敏的 `command_line` 派生（不伪造工作目录：
 * 取不到就返回空串，UI 明确显示「未获取」）。
 */
import type { JavaProcessInfo } from '@/types/miyoApi'

const SENSITIVE_KEYS = [
  'password',
  'passwd',
  'pwd',
  'secret',
  'token',
  'credential',
  'api_key',
  'apikey',
  'access_key',
  'secret_key',
  'private_key',
  'auth',
]

function maskToken(token: string): string {
  const eq = token.indexOf('=')
  if (eq < 0) return token
  const key = token.slice(0, eq)
  const norm = key
    .replace(/^--?/, '')
    .replace(/^D/, '')
    .toLowerCase()
    .replace(/-/g, '_')
  return SENSITIVE_KEYS.some((k) => norm.endsWith(k)) ? `${key}=***` : token
}

/** 从命令行派生 JVM 参数摘要（-X / -D / -XX / -- / -agentlib / -javaagent）。 */
export function deriveJvmArgsSummary(commandLine: string): string {
  const tokens = commandLine.trim().split(/\s+/).filter(Boolean)
  const picked: string[] = []
  for (let i = 0; i < tokens.length; i += 1) {
    const token = tokens[i]
    if (token === '-jar' || token === '-cp' || token === '-classpath' || token === '--class-path') {
      break
    }
    if (
      token.startsWith('-X') ||
      token.startsWith('-D') ||
      token.startsWith('--') ||
      token.startsWith('-agentlib') ||
      token.startsWith('-javaagent')
    ) {
      picked.push(maskToken(token))
      if (token.startsWith('--') && !token.includes('=')) {
        const next = tokens[i + 1]
        if (next && !next.startsWith('-')) {
          picked.push(next)
          i += 1
        }
      }
    } else if (i > 0 && !token.startsWith('-') && token.includes('.') && !token.includes('/')) {
      break
    }
  }
  if (picked.length === 0) return ''
  const joined = picked.join(' ')
  return joined.length > 160 ? `${joined.slice(0, 160)}…` : joined
}

/** 进程 JVM 参数摘要（优先后端字段，缺失时从命令行派生）。 */
export function jvmArgsSummary(p: JavaProcessInfo): string {
  const fromBackend = p.jvm_args_summary?.trim()
  if (fromBackend) return fromBackend
  return deriveJvmArgsSummary(p.command_line)
}

/** 进程工作目录（后端未提供时为空串）。 */
export function workingDirOf(p: JavaProcessInfo): string {
  return p.working_dir?.trim() ?? ''
}

/** 进程主类 / 入口（无则空串）。 */
export function mainClassOf(p: JavaProcessInfo): string {
  return p.main_class?.trim() ?? ''
}

/** 进程展示名（主类优先，其次 PID）。 */
export function displayNameOf(p: JavaProcessInfo): string {
  return p.display_name?.trim() || p.main_class?.trim() || `PID ${p.pid}`
}
