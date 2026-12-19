/**
 * Runtime 连接状态单源模型。
 *
 * 背景：Java 调试工作台原有三套彼此独立的连接状态——本地 Attach 的
 * `AttachConnectionState`、Runtime SDK 的 `connection.state`、以及 saved /
 * remote 视图各自拼出来的临时文案。顶部条、左栏状态区、模式面板各自渲染，
 * 同一事实会出现多处「连接失败 / 重试连接」入口，状态也容易互相矛盾。
 *
 * 这里把四种模式收敛为一个只读视图：顶层组件只按 `RuntimeConnectionView`
 * 渲染一个状态徽章、一条详情和一组操作；底层 store 的语义保持不变。
 * 纯函数、无副作用，便于覆盖状态映射与操作可用性。
 */
import type { StatusTone } from '@/components/ui/StatusBadge.vue'
import type { AttachConnectionState } from './attachError'
import type { JavaViewMode } from './viewMode'

export type RuntimeConnectionState =
  | 'idle'
  | 'scanning'
  | 'scan_failed'
  | 'connecting'
  | 'connected'
  | 'disconnected'
  | 'failed'
  | 'unsupported'
  /** 远程调试：UI 入口存在，但底层 JDWP / 远程 Attach 协议尚未接入。 */
  | 'unavailable'

export const RUNTIME_CONNECTION_STATE_KEYS: Record<
  RuntimeConnectionState,
  { label: string; tone: StatusTone }
> = {
  idle: { label: 'java2.connStateIdle', tone: 'wait' },
  scanning: { label: 'java2.connStateScanning', tone: 'wait' },
  scan_failed: { label: 'java2.connStateScanFailed', tone: 'fail' },
  connecting: { label: 'java2.connStateConnecting', tone: 'wait' },
  connected: { label: 'java2.connStateConnected', tone: 'ok' },
  disconnected: { label: 'java2.connStateDisconnected', tone: 'warn' },
  failed: { label: 'java2.connStateFailed', tone: 'fail' },
  unsupported: { label: 'java2.connStateUnsupported', tone: 'fail' },
  unavailable: { label: 'java2.connStateUnavailable', tone: 'warn' },
}

/** 四种模式在统一连接条上的身份与边界说明。 */
export const JAVA_MODE_KEYS: Record<
  JavaViewMode,
  { label: string; hint: string }
> = {
  attach: { label: 'java2.modeAttach', hint: 'java2.modeDescAttach' },
  saved: { label: 'java3.modeSaved', hint: 'java2.modeDescSaved' },
  remote: { label: 'java2.modeRemote', hint: 'java2.modeDescRemote' },
  runtime: { label: 'java2.modeRuntime', hint: 'java2.modeDescRuntime' },
}

export interface RuntimeConnectionSource {
  mode: JavaViewMode
  /** 本地 Attach store 的状态机。 */
  attachState: AttachConnectionState
  attachPid: number | null
  attachName: string
  attachJavaVersion: string
  /** Agent 监听端口（连接成功后由会话快照透传）。 */
  attachPort?: number | null
  /** 已分类的 Attach 失败详情（由视图层翻译并拼接原始错误）。 */
  attachDetail: string
  /** Runtime SDK v1 store 的状态。 */
  runtimeState: 'idle' | 'ok' | 'fail'
  runtimeConnecting: boolean
  runtimeName: string
  runtimeJavaVersion: string
  runtimeVersion: string
  runtimeDetail: string
  /** Runtime 模式是否已选择项目（决定能否重连）。 */
  hasRuntimeProject: boolean
  /** 本地 Attach 的重连目标：最近失败 / 最近断开 / 最近成功连接。 */
  reconnectPid: number | null
}

export interface RuntimeConnectionView {
  state: RuntimeConnectionState
  labelKey: string
  tone: StatusTone
  modeLabelKey: string
  modeHintKey: string
  /** 目标简称（进程名 / 项目名）；无目标时为空。 */
  target: string
  /** 仅在目标已连接且后端给出端口时有值。 */
  port: number | null
  detailKey: string | null
  detailParams: Record<string, string | number>
  /** 统一操作组：刷新进程 / 选择进程 / 重连 / 断开 / 去连接。 */
  canRefresh: boolean
  canChooseProcess: boolean
  canReconnect: boolean
  canDisconnect: boolean
  canGoAttach: boolean
}

function mapAttachState(state: AttachConnectionState): RuntimeConnectionState {
  switch (state) {
    case 'connected':
    case 'connecting':
    case 'scanning':
    case 'scan_failed':
    case 'disconnected':
    case 'unsupported':
      return state
    case 'failed':
      return 'failed'
    case 'idle':
    default:
      return 'idle'
  }
}

function emptyView(source: RuntimeConnectionSource): RuntimeConnectionView {
  const mode = JAVA_MODE_KEYS[source.mode]
  const stateInfo = RUNTIME_CONNECTION_STATE_KEYS.idle
  return {
    state: 'idle',
    labelKey: stateInfo.label,
    tone: stateInfo.tone,
    modeLabelKey: mode.label,
    modeHintKey: mode.hint,
    target: '',
    port: null,
    detailKey: null,
    detailParams: {},
    canRefresh: false,
    canChooseProcess: false,
    canReconnect: false,
    canDisconnect: false,
    canGoAttach: false,
  }
}

function withState(
  view: RuntimeConnectionView,
  state: RuntimeConnectionState,
): RuntimeConnectionView {
  const info = RUNTIME_CONNECTION_STATE_KEYS[state]
  return { ...view, state, labelKey: info.label, tone: info.tone }
}

/**
 * 把三套底层状态映射成一份顶部连接条视图。
 *
 * 约束：
 * - 未明确断开前不显示「连接断开」（首次进入永远是「未连接」）；
 * - 扫描失败与连接失败分开，前者重试的是扫描，后者重试的是连接；
 * - 远程调试不伪造连接状态，只诚实标注协议未接入；
 * - 端口只有会话快照真的给出才展示，未连接时显示「连接后分配」提示。
 */
export function resolveRuntimeConnection(
  source: RuntimeConnectionSource,
): RuntimeConnectionView {
  const view = emptyView(source)

  if (source.mode === 'remote') {
    const next = withState(view, 'unavailable')
    return {
      ...next,
      detailKey: 'java2.remoteUnsupportedTitle',
    }
  }

  if (source.mode === 'saved') {
    const attachReady = source.attachState === 'connected'
    const runtimeReady = source.runtimeState === 'ok'
    const state: RuntimeConnectionState = attachReady || runtimeReady ? 'connected' : 'idle'
    const next = withState(view, state)
    return {
      ...next,
      target: attachReady
        ? source.attachName
        : runtimeReady
          ? source.runtimeName
          : '',
      port: attachReady ? (source.attachPort ?? null) : null,
      detailKey: state === 'connected' ? null : 'java2.connSavedIdleHint',
      canGoAttach: state !== 'connected',
    }
  }

  if (source.mode === 'runtime') {
    let state: RuntimeConnectionState
    if (source.runtimeConnecting) state = 'connecting'
    else if (source.runtimeState === 'ok') state = 'connected'
    else if (source.runtimeState === 'fail') state = 'failed'
    else state = 'idle'
    const next = withState(view, state)
    return {
      ...next,
      target: state === 'connected' ? source.runtimeName : '',
      detailKey:
        state === 'failed'
          ? 'java2.connRuntimeFailedHint'
          : state === 'idle'
            ? 'java2.connRuntimeIdleHint'
            : null,
      detailParams:
        state === 'failed' ? { message: source.runtimeDetail } : {},
      canReconnect: state !== 'connected' && source.hasRuntimeProject,
      canDisconnect: state === 'connected',
    }
  }

  // 本地进程（默认入口）：Attach store 是连接事实的唯一来源。
  let state = mapAttachState(source.attachState)
  if (state === 'idle' && source.attachDetail && source.reconnectPid != null) {
    // 兼容后端尚未上报显式 disconnect 事件的旧路径：有断开目标但状态已复位。
    state = 'disconnected'
  }
  const next = withState(view, state)
  const connected = state === 'connected'
  const reconnectable =
    state === 'failed' || state === 'disconnected' || state === 'unsupported'
  let detailKey: string | null = null
  let detailParams: Record<string, string | number> = {}
  switch (state) {
    case 'connected':
      detailKey = 'java2.zeroIntrusionNote'
      break
    case 'scanning':
      detailKey = 'java2.connScanningHint'
      break
    case 'connecting':
      detailKey = 'java2.connConnectingHint'
      detailParams = { pid: String(source.attachPid ?? '') }
      break
    case 'scan_failed':
      detailKey = 'java2.connScanFailedHint'
      detailParams = { message: source.attachDetail }
      break
    case 'disconnected':
      detailKey = 'java2.connDisconnectedHint'
      detailParams = { pid: String(source.reconnectPid ?? source.attachPid ?? '') }
      break
    case 'failed':
    case 'unsupported':
      detailKey = 'java2.connAttachFailedHint'
      detailParams = { message: source.attachDetail }
      break
    case 'idle':
      detailKey = 'java2.connIdleHint'
      break
  }
  return {
    ...next,
    target: connected ? source.attachName : '',
    port: connected ? (source.attachPort ?? null) : null,
    detailKey,
    detailParams,
    canRefresh: true,
    canChooseProcess: !connected,
    canReconnect: reconnectable && source.reconnectPid != null,
    canDisconnect: connected,
  }
}
