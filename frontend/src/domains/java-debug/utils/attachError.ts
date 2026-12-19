/**
 * Attach 连接错误分类：把后端 / launcher 抛出的错误文本归类到明确原因，
 * 让 UI 给出针对性提示（而不是统一「连接失败」）。
 *
 * 后端错误来源：
 * - launcher 结构化错误码（attach_not_supported / permission_denied /
 *   process_not_found / no_attach_toolchain / agent_load_failed / timeout）；
 * - AttachManager 前置校验（进程不存在 / 非 Java 进程 / 版本不兼容 / 上限）；
 * - Agent 初始化失败文本（UnsupportedClassVersionError / BindException …）。
 *
 * 分类纯函数无副作用，便于单测；展示文案的 i18n key 也集中在这里，组件只负责
 * 用 `t()` 取词。
 */
import { errorText } from '@/utils/errorText'

export type AttachErrorKind =
  | 'unsupported'
  | 'attach_api_unavailable'
  | 'permission_denied'
  | 'process_exited'
  | 'jvm_incompatible'
  | 'agent_load_failed'
  | 'port_in_use'
  | 'timeout'
  | 'connection_refused'
  | 'not_java'
  | 'unknown'

export interface AttachFailure {
  kind: AttachErrorKind
  /** 原始错误文本（展示在详情 / tooltip，便于排查）。 */
  detail: string
}

interface ClassifyRule {
  kind: AttachErrorKind
  patterns: RegExp[]
}

/**
 * 顺序即优先级：
 * - 端口占用必须在 connection_refused / timeout 之前（BindException 文本里常带端口）；
 * - JVM 版本不兼容必须在 agent_load_failed 之前（Agent 初始化失败的根因可能是
 *   UnsupportedClassVersionError）；
 * - 目标 JVM 不支持 attach 优先于权限（launcher 对 DisableAttachMechanism 的报错）。
 */
const RULES: ClassifyRule[] = [
  {
    kind: 'unsupported',
    patterns: [
      /attach_not_supported/,
      /不支持\s*attach/,
      /attachnotsupported/,
      /disabl\w*attachmechanism/,
      /not support(ed)?\s+attach/,
      /动态\s*attach\s*被禁止/,
    ],
  },
  {
    kind: 'port_in_use',
    patterns: [
      /端口.*占用/,
      /port.*(in use|already|occupied)/,
      /address already in use/,
      /bindexception/,
      /eaddrinuse/,
      /bind failed/,
    ],
  },
  {
    kind: 'jvm_incompatible',
    patterns: [
      /版本不兼容/,
      /无法识别目标\s*jvm\s*版本/,
      /unsupportedclassversion/,
      /class file version/,
      /unsupported major/,
      /incompatible\s+jvm/,
      /jvm\s*version.*(unsupported|incompatible)/,
      /(jdk|java)\s*版本(过低|过高|不兼容)/,
    ],
  },
  {
    kind: 'attach_api_unavailable',
    patterns: [
      /no_attach_toolchain/,
      /attach\s*工具\s*jar\s*缺失/,
      /工具\s*jar\s*缺失/,
      /无\s*attach\s*工具链/,
      /未发现可用\s*jdk/,
      /不具备\s*attach\s*能力/,
      /attach\s*api\s*不可用/,
      /attach\s*listener.*(不可用|失败)/,
      /jdk\.attach/,
      /tools\.jar/,
      /attach\s*探测不可用/,
    ],
  },
  {
    kind: 'permission_denied',
    patterns: [
      /permission_denied/,
      /permission denied/,
      /权限不足/,
      /无权\s*attach/,
      /无权连接/,
      /属于其他用户/,
      /accessdenied/,
      /access denied/,
      /operation not permitted/,
      /not permitted/,
      /securityexception/,
    ],
  },
  {
    kind: 'process_exited',
    patterns: [
      /process_not_found/,
      /进程不存在/,
      /进程已退出/,
      /可能已退出/,
      /no such process/,
      /process (exited|not found|terminated)/,
      /pid\s*\d+\s*(不存在|未找到|已退出)/,
    ],
  },
  {
    kind: 'not_java',
    patterns: [/不是\s*java\s*进程/, /not a java process/],
  },
  {
    kind: 'agent_load_failed',
    patterns: [
      /agent_load_failed/,
      /agent_init_failed/,
      /agent\s*加载失败/,
      /agent\s*初始化失败/,
      /agentloadexception/,
      /failed to load agent/,
      /agent\s*load(ing)?\s*failed/,
    ],
  },
  {
    kind: 'connection_refused',
    patterns: [
      /connection refused/,
      /econnrefused/,
      /拒绝连接/,
      /目标进程拒绝连接/,
      /refused/,
    ],
  },
  {
    kind: 'timeout',
    patterns: [/attach\s*超时/, /timeout/, /timed out/, /超时/],
  },
]

/** 把任意抛出值归类为明确的 Attach 失败原因。 */
export function classifyAttachError(e: unknown): AttachFailure {
  const detail = errorText(e).trim()
  const lower = detail.toLowerCase()
  for (const rule of RULES) {
    if (rule.patterns.some((p) => p.test(lower))) {
      return { kind: rule.kind, detail }
    }
  }
  return { kind: 'unknown', detail }
}

/**
 * 进程扫描给出的 `attach_block_reason` 归类（不可 attach 的诚实原因）。
 * 无法归类返回 null（UI 退回展示后端原始原因，不隐藏信息）。
 */
export function classifyBlockReason(reason: string | null | undefined): AttachErrorKind | null {
  if (!reason) return null
  const lower = reason.toLowerCase()
  if (/其他用户|无权|权限|permission|access denied/.test(lower)) return 'permission_denied'
  if (/无法识别目标\s*jvm\s*版本|版本/.test(lower)) return 'jvm_incompatible'
  if (/不是\s*java\s*进程|not a java process/.test(lower)) return 'not_java'
  if (/attach listener|非\s*hotspot|禁止\s*attach|不支持\s*attach/.test(lower)) return 'unsupported'
  return null
}

/** 失败原因 → i18n 文案键（标题 + 排查建议）。 */
export const ATTACH_ERROR_KEYS: Record<AttachErrorKind, { title: string; hint: string }> = {
  unsupported: { title: 'java2.errUnsupportedTitle', hint: 'java2.errUnsupportedHint' },
  attach_api_unavailable: {
    title: 'java2.errAttachApiTitle',
    hint: 'java2.errAttachApiHint',
  },
  permission_denied: { title: 'java2.errPermissionTitle', hint: 'java2.errPermissionHint' },
  process_exited: { title: 'java2.errProcessExitedTitle', hint: 'java2.errProcessExitedHint' },
  jvm_incompatible: {
    title: 'java2.errJvmIncompatibleTitle',
    hint: 'java2.errJvmIncompatibleHint',
  },
  agent_load_failed: { title: 'java2.errAgentLoadTitle', hint: 'java2.errAgentLoadHint' },
  port_in_use: { title: 'java2.errPortInUseTitle', hint: 'java2.errPortInUseHint' },
  timeout: { title: 'java2.errTimeoutTitle', hint: 'java2.errTimeoutHint' },
  connection_refused: {
    title: 'java2.errConnectionRefusedTitle',
    hint: 'java2.errConnectionRefusedHint',
  },
  not_java: { title: 'java2.errNotJavaTitle', hint: 'java2.errNotJavaHint' },
  unknown: { title: 'java2.errUnknownTitle', hint: 'java2.errUnknownHint' },
}

export function attachErrorTitleKey(kind: AttachErrorKind): string {
  return ATTACH_ERROR_KEYS[kind].title
}

export function attachErrorHintKey(kind: AttachErrorKind): string {
  return ATTACH_ERROR_KEYS[kind].hint
}

/**
 * Attach 连接状态机（store 内部事实来源）。
 *
 * `scan_failed` 与 `disconnected` 是 Runtime 连接体验优化新增的独立状态：
 * 前者表示本机进程扫描失败（还没到连接阶段），后者表示用户主动断开或
 * 目标进程退出（曾经连接过）。二者都不能退化成通用的 `failed`。
 */
export type AttachConnectionState =
  | 'idle'
  | 'scanning'
  | 'scan_failed'
  | 'connecting'
  | 'connected'
  | 'disconnected'
  | 'failed'
  | 'unsupported'

export const CONNECTION_STATE_KEYS: Record<
  AttachConnectionState,
  { label: string; tone: 'ok' | 'fail' | 'wait' | 'warn' }
> = {
  idle: { label: 'java2.connStateIdle', tone: 'wait' },
  scanning: { label: 'java2.connStateScanning', tone: 'wait' },
  scan_failed: { label: 'java2.connStateScanFailed', tone: 'fail' },
  connecting: { label: 'java2.connStateConnecting', tone: 'wait' },
  connected: { label: 'java2.connStateConnected', tone: 'ok' },
  disconnected: { label: 'java2.connStateDisconnected', tone: 'warn' },
  failed: { label: 'java2.connStateFailed', tone: 'fail' },
  unsupported: { label: 'java2.connStateUnsupported', tone: 'fail' },
}
