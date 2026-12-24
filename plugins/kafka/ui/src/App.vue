<script setup lang="ts">
import {
  computed,
  nextTick,
  onMounted,
  onUnmounted,
  ref,
  watch,
  type Component,
} from 'vue'
import PluginIcon from './components/PluginIcon.vue'
import ConfirmDialog from './components/ConfirmDialog.vue'
import OverviewSection from './sections/OverviewSection.vue'
import ClustersSection from './sections/ClustersSection.vue'
import TopicsSection from './sections/TopicsSection.vue'
import WorkbenchSection from './sections/WorkbenchSection.vue'
import GroupsSection from './sections/GroupsSection.vue'
import BrokersSection from './sections/BrokersSection.vue'
import SettingsSection from './sections/SettingsSection.vue'
import { applyTheme, loadSettings, saveSettings, settings } from './settings'
import {
  activeConnection,
  activeConnectionId,
  connectConnection,
  connectedCount,
  connectionConfigs,
  connectionErrorCode,
  connectionErrorMessage,
  connectionListLoading,
  disconnectConnection,
  loadConnections,
  selectActiveConnection,
  type ConnectionConfigView,
} from './connections'
import { sidecarHealth, sidecarHealthError, sidecarRuntime, startSidecarMonitor } from './sidecar'
import { invalidateTopicListCache } from './topics'
import { invalidateConsumerGroupListCache } from './groups'
import { syncClusterSnapshot } from './clusterSnapshot'
import {
  favoritesFor,
  loadResourcePrefs,
  recentGroupsFor,
  recentTopicsFor,
  recordRecentGroup,
  recordRecentTopic,
} from './resourcePrefs'
import { stopConsume } from './consume'
import { consumeStatus } from './consumeStatus'
import { askConfirm, confirmRequest } from './confirm'
import { loadActivity } from './activity'
import { fuzzyScore } from './fuzzy'

type WorkspaceId =
  | 'overview'
  | 'topic'
  | 'produce'
  | 'consume'
  | 'groups'
  | 'brokers'
  | 'clusters'
  | 'settings'
type IconName =
  | 'server'
  | 'list'
  | 'send'
  | 'play'
  | 'users'
  | 'settings'
  | 'info'
  | 'search'
  | 'moon'
  | 'sun'
  | 'close'
  | 'refresh'
  | 'stop'
  | 'activity'
  | 'layers'
  | 'star'

const WORKSPACE_ORDER: WorkspaceId[] = [
  'overview',
  'topic',
  'produce',
  'consume',
  'groups',
  'brokers',
  'clusters',
  'settings',
]

/** 顶部横向主导航；集群管理与插件设置收纳在「更多」菜单。 */
const workspaceTabs: { id: WorkspaceId; label: string; icon: IconName }[] = [
  { id: 'overview', label: '概览', icon: 'activity' },
  { id: 'topic', label: 'Topics', icon: 'list' },
  { id: 'produce', label: '消息生产', icon: 'send' },
  { id: 'consume', label: '消息消费', icon: 'play' },
  { id: 'groups', label: 'Consumer Groups', icon: 'users' },
  { id: 'brokers', label: 'Brokers', icon: 'server' },
]

const workspace = ref<WorkspaceId>('overview')
const splitMode = ref(false)

const selectedTopic = ref('')
const openTopics = ref<string[]>([])
/** Topics 工作区列表态与详情态分离：主导航进入列表，点击行或标签进入详情。 */
const topicListMode = ref(true)
const selectedGroupId = ref('')

/** 从 Consumer Group 排障跳转到 Topic 消息 / 消费者视图时的聚焦上下文。 */
interface TopicInsightFocus {
  tab: 'consumers' | 'messages'
  topic: string
  partition?: number
  offsetMode?: 'latest' | 'earliest' | 'offset'
  startOffset?: number | null
  seq: number
}
const topicInsightFocus = ref<TopicInsightFocus | null>(null)
let insightSeq = 0

const shellNotice = ref('')
const shellError = ref('')
let shellNoticeTimer: number | undefined
const connectionActionBusy = ref('')

const paletteOpen = ref(false)
const paletteQuery = ref('')
const paletteIndex = ref(0)
const paletteInput = ref<HTMLInputElement | null>(null)
const shortcutsOpen = ref(false)
const moreMenuOpen = ref(false)
const moreMenuEl = ref<HTMLElement | null>(null)

const isMac =
  typeof navigator !== 'undefined' && /Mac|iPhone|iPad/i.test(navigator.platform || '')
const modKey = isMac ? '⌘' : 'Ctrl'

const sidecarTopStatus = computed(() => {
  if (sidecarRuntime.value?.phase === 'error') return 'Sidecar 异常'
  if (sidecarHealthError.value) return 'Sidecar 不可用'
  if (!sidecarHealth.value) return 'Sidecar 检测中'
  if (sidecarHealth.value.simulated) return 'Sidecar 联调中（模拟）'
  if (sidecarHealth.value.real_kafka) return 'Sidecar 已连接 · Kafka 后端就绪'
  return 'Sidecar 已连接 · Kafka 未启用'
})

const sidecarTopTone = computed(() => {
  if (sidecarRuntime.value?.phase === 'error' || sidecarHealthError.value) return 'error'
  if (!sidecarHealth.value) return 'pending'
  return 'ok'
})

function stateLabel(state?: string): string {
  if (state === 'connected') return '已连接'
  if (state === 'error') return '连接失败'
  return '未连接'
}

function stateTone(state?: string): string {
  if (state === 'connected') return 'ok'
  if (state === 'error') return 'error'
  return 'pending'
}

function consumeStateLabel(state: string): string {
  switch (state) {
    case 'running':
      return '消费中'
    case 'paused':
      return '已暂停'
    case 'starting':
      return '启动中'
    case 'stopping':
      return '停止中'
    case 'finished':
      return '已完成'
    case 'stopped':
      return '已停止'
    case 'error':
      return '错误'
    default:
      return '未开始'
  }
}

const activeClusterLabel = computed(() => stateLabel(activeConnection.value?.runtime?.state))
const activeClusterTone = computed(() => stateTone(activeConnection.value?.runtime?.state))
const themeLabel = computed(() =>
  settings.theme === 'system' ? '跟随系统' : settings.theme === 'dark' ? '深色' : '浅色',
)
const themeIcon = computed<IconName>(() => (settings.theme === 'dark' ? 'moon' : 'sun'))
const themeNextLabel = computed(() => {
  const order: (typeof settings.theme)[] = ['system', 'light', 'dark']
  const next = order[(order.indexOf(settings.theme) + 1) % order.length]
  return next === 'system' ? '跟随系统' : next === 'dark' ? '深色' : '浅色'
})

const workspaceComponents: Record<WorkspaceId, Component> = {
  overview: OverviewSection,
  topic: TopicsSection,
  produce: WorkbenchSection,
  consume: WorkbenchSection,
  groups: GroupsSection,
  brokers: BrokersSection,
  clusters: ClustersSection,
  settings: SettingsSection,
}

const workspaceComponent = computed<Component>(() => workspaceComponents[workspace.value])

const workspaceProps = computed<Record<string, unknown>>(() => {
  switch (workspace.value) {
    case 'overview':
      return {
        connection: activeConnection.value,
        connectionCount: connectionConfigs.value.length,
        connectedCount: connectedCount.value,
        consume: consumeStatus,
        selectedTopic: selectedTopic.value,
      }
    case 'topic':
      return {
        selectedTopicName: topicListMode.value ? '' : selectedTopic.value,
        insightFocus: topicInsightFocus.value,
      }
    case 'produce':
      return { mode: splitMode.value ? 'split' : 'produce', initialTopic: selectedTopic.value }
    case 'consume':
      return { mode: splitMode.value ? 'split' : 'consume', initialTopic: selectedTopic.value }
    case 'groups':
      return { focusGroupId: selectedGroupId.value }
    default:
      return {}
  }
})

function setShellNotice(message: string): void {
  shellNotice.value = message
  if (shellNoticeTimer) window.clearTimeout(shellNoticeTimer)
  shellNoticeTimer = window.setTimeout(() => {
    if (shellNotice.value === message) shellNotice.value = ''
  }, 4000)
}

function toggleSplitMode(): void {
  splitMode.value = !splitMode.value
  if (splitMode.value && workspace.value !== 'produce' && workspace.value !== 'consume') {
    workspace.value = 'produce'
  }
}

function addOpenTopic(name: string): void {
  if (!name) return
  const index = openTopics.value.indexOf(name)
  if (index >= 0) openTopics.value.splice(index, 1)
  openTopics.value.push(name)
  while (openTopics.value.length > 8) openTopics.value.shift()
}

function showTopicList(): void {
  splitMode.value = false
  topicListMode.value = true
  workspace.value = 'topic'
  moreMenuOpen.value = false
}

function focusTopicTab(name: string): void {
  splitMode.value = false
  topicListMode.value = false
  selectedTopic.value = name
  addOpenTopic(name)
  recordRecentTopic(activeConnectionId.value, name)
  workspace.value = 'topic'
}

function openTopicShortcut(
  name: string,
  target: 'topic' | 'produce' | 'consume' = 'topic',
): void {
  if (!name) return
  splitMode.value = false
  topicListMode.value = target !== 'topic'
  selectedTopic.value = name
  addOpenTopic(name)
  recordRecentTopic(activeConnectionId.value, name)
  workspace.value = target
}

function closeTopicTab(name: string): void {
  const index = openTopics.value.indexOf(name)
  if (index < 0) return
  openTopics.value.splice(index, 1)
  if (selectedTopic.value !== name) return
  const next = openTopics.value[Math.min(index, openTopics.value.length - 1)] ?? ''
  selectedTopic.value = next
  if (!next) topicListMode.value = true
}

/** 直达指定 Consumer Group（打开 Groups 工作区详情）。 */
function openGroupWorkspace(groupId: string): void {
  if (!groupId) return
  splitMode.value = false
  selectedGroupId.value = groupId
  recordRecentGroup(activeConnectionId.value, groupId)
  workspace.value = 'groups'
}

/** 从 Consumer Group 的 Partition 排障入口跳转到 Topic 的消息 / 消费者视图。 */
function openTopicInsight(
  payload: Omit<TopicInsightFocus, 'seq'>,
): void {
  if (!payload.topic) return
  splitMode.value = false
  selectedTopic.value = payload.topic
  addOpenTopic(payload.topic)
  recordRecentTopic(activeConnectionId.value, payload.topic)
  topicInsightFocus.value = { ...payload, seq: ++insightSeq }
  topicListMode.value = false
  workspace.value = 'topic'
}

function openTopicMessagesFromGroup(payload: {
  topic: string
  partition: number
  offsetMode: 'latest' | 'earliest' | 'offset'
  startOffset?: number | null
}): void {
  openTopicInsight({ tab: 'messages', ...payload })
}

function openTopicConsumersFromGroup(payload: { topic: string; partition: number }): void {
  openTopicInsight({ tab: 'consumers', ...payload })
}

/** 从 Topic 消息详情复制或发起回放后，跳转到现有 Producer 工作台确认并发送。 */
function openProducerWorkspace(): void {
  workspace.value = 'produce'
}

function openWorkspace(id: WorkspaceId): void {
  splitMode.value = false
  if (id === 'topic') {
    topicListMode.value = true
    if (selectedTopic.value) addOpenTopic(selectedTopic.value)
  }
  if (id === 'groups') {
    // 从顶部导航进入 Consumer Groups 时回到完整宽度的 Group 列表工作区。
    selectedGroupId.value = ''
  }
  workspace.value = id
  moreMenuOpen.value = false
}

function handleTopicSelected(topic: string): void {
  if (!topic) {
    topicListMode.value = true
    return
  }
  topicListMode.value = false
  selectedTopic.value = topic
  addOpenTopic(topic)
  recordRecentTopic(activeConnectionId.value, topic)
}

function handleTopicChange(topic: string): void {
  if (!topic) return
  selectedTopic.value = topic
}

async function stopConsumeForClusterSwitch(): Promise<void> {
  const taskId = consumeStatus.taskId
  if (!consumeStatus.active || !taskId) return
  try {
    await stopConsume(taskId)
  } catch (err) {
    if (connectionErrorCode(err) !== 'TASK_NOT_FOUND') throw err
  }
}

/** 顶部运行状态胶囊的安全停止：二次确认后调用现有 Consumer 停止接口。 */
function requestStopActiveConsume(): void {
  const taskId = consumeStatus.taskId
  if (!consumeStatus.active || !taskId) return
  askConfirm({
    title: '停止当前消费任务',
    message: `将停止 Topic「${consumeStatus.topic || '—'}」的调试消费任务，已接收 ${consumeStatus.consumed} 条。`,
    detail: '调试 Consumer 不提交 Offset，不会影响业务 Consumer Group；任务停止后可在消费工作台重新启动。',
    confirmLabel: '停止消费',
    danger: true,
    action: async () => {
      await stopConsumeForClusterSwitch()
      setShellNotice('已停止当前消费任务')
    },
  })
}

async function stopActiveConsume(): Promise<void> {
  const taskId = consumeStatus.taskId
  if (!consumeStatus.active || !taskId) return
  try {
    await stopConsume(taskId)
    setShellNotice(`已停止消费任务：${consumeStatus.topic || taskId}`)
  } catch (err) {
    if (connectionErrorCode(err) === 'TASK_NOT_FOUND') {
      setShellNotice('消费任务已结束')
      return
    }
    shellError.value = `停止消费失败：${connectionErrorMessage(err)}`
  }
}

function requestClusterChange(connectionId: string): void {
  if (!connectionId || connectionId === activeConnectionId.value) return
  if (consumeStatus.active) {
    askConfirm({
      title: '切换集群将停止当前消费任务',
      message: `当前正在消费 Topic「${consumeStatus.topic || '—'}」，已接收 ${consumeStatus.consumed} 条。`,
      detail:
        '切换集群前需要停止当前消费任务并释放 Consumer；调试 Consumer 不提交 Offset，不会影响业务 Consumer Group。',
      confirmLabel: '停止消费并切换',
      danger: true,
      action: async () => {
        await stopConsumeForClusterSwitch()
        selectActiveConnection(connectionId)
        shellError.value = ''
        setShellNotice(
          `已切换到集群「${
            connectionConfigs.value.find((item) => item.connection_id === connectionId)?.name ??
            connectionId
          }」`,
        )
      },
    })
    return
  }
  selectActiveConnection(connectionId)
}

function onTopClusterChange(event: Event): void {
  const target = event.target as HTMLSelectElement
  const connectionId = target.value
  target.value = activeConnectionId.value
  requestClusterChange(connectionId)
}

async function performConnect(config: ConnectionConfigView): Promise<void> {
  connectionActionBusy.value = config.connection_id
  shellError.value = ''
  try {
    await connectConnection(config.connection_id)
    setShellNotice(`已连接集群「${config.name}」`)
  } catch (err) {
    shellError.value = `连接「${config.name}」失败：${connectionErrorMessage(err)}`
  } finally {
    if (connectionActionBusy.value === config.connection_id) connectionActionBusy.value = ''
  }
}

async function performDisconnect(config: ConnectionConfigView): Promise<void> {
  connectionActionBusy.value = config.connection_id
  shellError.value = ''
  try {
    await disconnectConnection(config.connection_id)
    setShellNotice(`已断开集群「${config.name}」`)
  } catch (err) {
    shellError.value = `断开「${config.name}」失败：${connectionErrorMessage(err)}`
  } finally {
    if (connectionActionBusy.value === config.connection_id) connectionActionBusy.value = ''
  }
}

function handleConnectionToggle(config: ConnectionConfigView): void {
  if (connectionActionBusy.value === config.connection_id) return
  const connected = config.runtime?.state === 'connected'
  if (!connected) {
    void performConnect(config)
    return
  }
  const activeConsumers = config.runtime?.active_consumers ?? 0
  if (activeConsumers > 0) {
    askConfirm({
      title: `断开连接「${config.name}」`,
      message: `当前有 ${activeConsumers} 个运行中的 Consumer 任务，断开连接会停止这些任务并释放资源。`,
      detail: '不会删除连接配置，也不会提交调试 Consumer Offset。',
      confirmLabel: '停止任务并断开',
      danger: true,
      action: async () => {
        await disconnectConnection(config.connection_id)
        setShellNotice(`已断开集群「${config.name}」`)
      },
    })
    return
  }
  void performDisconnect(config)
}

function cycleTheme(): void {
  const order: (typeof settings.theme)[] = ['system', 'light', 'dark']
  const next = order[(order.indexOf(settings.theme) + 1) % order.length]
  settings.theme = next
  applyTheme(next)
  void saveSettings().then((ok) => {
    if (!ok) {
      shellError.value = `保存主题失败：${settings.theme === 'system' ? '跟随系统' : settings.theme}`
    }
  })
}

function toggleMoreMenu(): void {
  moreMenuOpen.value = !moreMenuOpen.value
}

function onDocumentClick(event: MouseEvent): void {
  if (!moreMenuOpen.value) return
  if (moreMenuEl.value?.contains(event.target as Node)) return
  moreMenuOpen.value = false
}

interface PaletteItem {
  id: string
  group: string
  label: string
  description: string
  icon: IconName
  favorite: boolean
  run: () => void
  runConsume?: () => void
  runProduce?: () => void
}

const PALETTE_LIMIT = 80
const paletteListEl = ref<HTMLElement | null>(null)

const favoriteTopicSet = computed(() => new Set(favoritesFor(activeConnectionId.value).topics))
const favoriteGroupSet = computed(() => new Set(favoritesFor(activeConnectionId.value).groups))

const paletteGroupRank: Record<string, number> = {
  工作区: 0,
  集群连接: 1,
  '最近 Topic': 2,
  '最近 Consumer Group': 3,
}

/** 快速跳转只依赖本地最近访问记录与集群配置，启动期不会加载全量 Topic / Group。 */
const paletteBaseItems = computed<PaletteItem[]>(() => {
  const items: PaletteItem[] = []
  for (const tab of workspaceTabs) {
    items.push({
      id: `workspace:${tab.id}`,
      group: '工作区',
      label: tab.label,
      description: `切换到「${tab.label}」工作区`,
      icon: tab.icon,
      favorite: false,
      run: () => openWorkspace(tab.id),
    })
  }
  items.push(
    {
      id: 'workspace:clusters',
      group: '工作区',
      label: 'Kafka 集群',
      description: '管理连接配置、连接与元数据',
      icon: 'server',
      favorite: false,
      run: () => openWorkspace('clusters'),
    },
    {
      id: 'workspace:settings',
      group: '工作区',
      label: '插件设置',
      description: '主题、默认格式、消息上限与 Sidecar 自检',
      icon: 'settings',
      favorite: false,
      run: () => openWorkspace('settings'),
    },
  )
  for (const config of connectionConfigs.value) {
    items.push({
      id: `cluster:${config.connection_id}`,
      group: '集群连接',
      label: config.name,
      description: `${config.bootstrap_servers} · ${stateLabel(config.runtime?.state)}`,
      icon: 'server',
      favorite: false,
      run: () => requestClusterChange(config.connection_id),
    })
  }
  const favoriteTopics = favoriteTopicSet.value
  for (const name of recentTopicsFor(activeConnectionId.value)) {
    const favorite = favoriteTopics.has(name)
    items.push({
      id: `topic:${name}`,
      group: '最近 Topic',
      label: name,
      description: favorite ? '最近访问 · 已收藏' : '最近访问的 Topic',
      icon: 'list',
      favorite,
      run: () => openTopicShortcut(name, 'topic'),
      runConsume: () => openTopicShortcut(name, 'consume'),
      runProduce: () => openTopicShortcut(name, 'produce'),
    })
  }
  const favoriteGroups = favoriteGroupSet.value
  for (const groupId of recentGroupsFor(activeConnectionId.value)) {
    items.push({
      id: `group:${groupId}`,
      group: '最近 Consumer Group',
      label: groupId,
      description: favoriteGroups.has(groupId) ? '最近访问 · 已收藏' : '最近访问的 Consumer Group',
      icon: 'users',
      favorite: favoriteGroups.has(groupId),
      run: () => openGroupWorkspace(groupId),
    })
  }
  return items
})

const paletteItems = computed<PaletteItem[]>(() => {
  const query = paletteQuery.value.trim().toLowerCase()
  const base = paletteBaseItems.value
  if (!query) {
    return base
      .slice()
      .sort((a, b) => {
        if (a.favorite !== b.favorite) return a.favorite ? -1 : 1
        const rank = (paletteGroupRank[a.group] ?? 9) - (paletteGroupRank[b.group] ?? 9)
        if (rank !== 0) return rank
        return a.label.localeCompare(b.label)
      })
      .slice(0, PALETTE_LIMIT)
  }
  const matched: { item: PaletteItem; score: number }[] = []
  for (const item of base) {
    let score = fuzzyScore(item.label, query)
    if (score < 0) {
      const metaScore = fuzzyScore(`${item.group} ${item.description}`, query)
      if (metaScore < 0) continue
      score = metaScore * 0.45
    }
    matched.push({ item, score })
  }
  matched.sort((a, b) => {
    if (a.item.favorite !== b.item.favorite) return a.item.favorite ? -1 : 1
    if (b.score !== a.score) return b.score - a.score
    if (a.item.label.length !== b.item.label.length) {
      return a.item.label.length - b.item.label.length
    }
    return a.item.label.localeCompare(b.item.label)
  })
  return matched.slice(0, PALETTE_LIMIT).map((entry) => entry.item)
})

function openPalette(): void {
  if (confirmRequest.value) return
  shortcutsOpen.value = false
  moreMenuOpen.value = false
  paletteOpen.value = true
  paletteQuery.value = ''
  paletteIndex.value = 0
  void nextTick(() => {
    paletteInput.value?.focus()
    paletteInput.value?.select()
  })
}

function closePalette(): void {
  paletteOpen.value = false
  paletteQuery.value = ''
}

function runPaletteItem(
  item?: PaletteItem,
  mode: 'default' | 'consume' | 'produce' = 'default',
): void {
  if (!item) return
  closePalette()
  if (mode === 'consume' && item.runConsume) {
    item.runConsume()
    return
  }
  if (mode === 'produce' && item.runProduce) {
    item.runProduce()
    return
  }
  item.run()
}

function onPaletteKeydown(event: KeyboardEvent): void {
  if (event.key === 'ArrowDown') {
    event.preventDefault()
    if (!paletteItems.value.length) return
    paletteIndex.value = (paletteIndex.value + 1) % paletteItems.value.length
  } else if (event.key === 'ArrowUp') {
    event.preventDefault()
    if (!paletteItems.value.length) return
    paletteIndex.value = (paletteIndex.value - 1 + paletteItems.value.length) % paletteItems.value.length
  } else if (event.key === 'Enter') {
    event.preventDefault()
    const item = paletteItems.value[paletteIndex.value]
    if (!item) return
    if (event.metaKey || event.ctrlKey) runPaletteItem(item, 'consume')
    else if (event.shiftKey) runPaletteItem(item, 'produce')
    else runPaletteItem(item, 'default')
  } else if (event.key === 'Escape') {
    event.preventDefault()
    closePalette()
  }
}

watch(paletteQuery, () => {
  paletteIndex.value = 0
})

watch(paletteIndex, (index) => {
  void nextTick(() => {
    const active = paletteListEl.value?.querySelector<HTMLElement>('.palette-item.active')
    if (active && index >= 0) active.scrollIntoView({ block: 'nearest' })
  })
})

function isTypingTarget(target: EventTarget | null): boolean {
  const el = target as HTMLElement | null
  if (!el) return false
  const tag = el.tagName
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || el.isContentEditable
}

function onGlobalKeydown(event: KeyboardEvent): void {
  if (event.defaultPrevented) return
  if (confirmRequest.value) return
  const mod = event.metaKey || event.ctrlKey

  if (paletteOpen.value) {
    if (event.key === 'Escape') {
      event.preventDefault()
      closePalette()
    }
    return
  }

  if (mod && event.key.toLowerCase() === 'k') {
    event.preventDefault()
    openPalette()
    return
  }
  if (mod && event.key.toLowerCase() === 'b') {
    event.preventDefault()
    toggleMoreMenu()
    return
  }
  if (shortcutsOpen.value) {
    if (event.key === 'Escape') {
      event.preventDefault()
      shortcutsOpen.value = false
    }
    return
  }
  if (moreMenuOpen.value && event.key === 'Escape') {
    event.preventDefault()
    moreMenuOpen.value = false
    return
  }
  if (!isTypingTarget(event.target) && event.key === '?') {
    event.preventDefault()
    shortcutsOpen.value = true
    return
  }
  if (mod && /^[1-8]$/.test(event.key)) {
    const target = WORKSPACE_ORDER[Number(event.key) - 1]
    if (target) {
      event.preventDefault()
      openWorkspace(target)
    }
  }
}

const shortcuts = computed(() => [
  { keys: [`${modKey} K`], label: '打开快速跳转（工作区 / 集群 / 最近 Topic / 最近 Consumer Group）' },
  {
    keys: [`${modKey} Enter`],
    label: '命令面板：直接进入所选最近 Topic 的消息消费页',
  },
  { keys: ['⇧ Enter'], label: '命令面板：直接进入所选最近 Topic 的消息生产页' },
  { keys: [`${modKey} B`], label: '打开 / 关闭顶部「更多」菜单（集群管理与插件设置）' },
  {
    keys: [`${modKey} 1 – ${modKey} 8`],
    label: '切换工作区：概览 / Topics / 消息生产 / 消息消费 / Consumer Groups / Brokers / 集群 / 设置',
  },
  { keys: ['?'], label: '显示本快捷键面板' },
  { keys: ['Esc'], label: '关闭弹窗、快速跳转或退出消息详情放大' },
])

onMounted(async () => {
  window.addEventListener('keydown', onGlobalKeydown)
  document.addEventListener('click', onDocumentClick)
  void loadResourcePrefs()
  void loadActivity()
  await loadSettings()
  applyTheme(settings.theme)
  void startSidecarMonitor()
  void loadConnections()
})

onUnmounted(() => {
  window.removeEventListener('keydown', onGlobalKeydown)
  document.removeEventListener('click', onDocumentClick)
  if (shellNoticeTimer) window.clearTimeout(shellNoticeTimer)
})

watch(
  () => settings.theme,
  (mode) => applyTheme(mode),
)

watch(
  () =>
    [
      activeConnectionId.value,
      activeConnection.value?.runtime?.state,
      activeConnection.value?.runtime?.connected_at_ms,
    ] as const,
  ([connectionId, state, connectedAt], previous) => {
    // 连接 / 重连 / 切换集群后失效列表短期缓存，确保各工作区共享同一轮新请求。
    invalidateTopicListCache()
    invalidateConsumerGroupListCache()
    const changed = !previous || previous[0] !== connectionId
    if (changed) {
      selectedTopic.value = ''
      openTopics.value = []
      topicListMode.value = true
      selectedGroupId.value = ''
      topicInsightFocus.value = null
    }
    const connected = !!connectionId && state === 'connected'
    // 仅同步一次轻量集群健康快照；Topic / Group 列表由各工作区按需加载。
    syncClusterSnapshot(connectionId, connected, connectedAt ?? null)
    if (!connected) {
      selectedTopic.value = ''
      openTopics.value = []
      topicListMode.value = true
      selectedGroupId.value = ''
      topicInsightFocus.value = null
    }
  },
  { immediate: true },
)
</script>

<template>
  <div class="app-shell">
    <header class="topbar">
      <div class="topbar-row">
        <div class="topbar-left">
          <div class="brand">
            <span class="brand-mark"><PluginIcon name="layers" :size="17" /></span>
            <span class="brand-name">Miyo Kafka</span>
            <span class="stage-badge">调试工作台</span>
          </div>
        </div>

        <div class="topbar-center">
          <label class="top-cluster-select">
            <span class="top-label">集群</span>
            <select
              :value="activeConnectionId"
              aria-label="切换 Kafka 集群"
              :disabled="connectionListLoading"
              @change="onTopClusterChange"
            >
              <option value="" disabled>选择集群</option>
              <option
                v-for="config in connectionConfigs"
                :key="config.connection_id"
                :value="config.connection_id"
              >
                {{ config.name }} · {{ stateLabel(config.runtime?.state) }}
              </option>
            </select>
          </label>
          <span
            v-if="activeConnection"
            class="top-cluster-state"
            :class="`tone-${activeClusterTone}`"
            :title="`当前集群：${activeConnection.name}`"
          >
            <span class="status-dot" aria-hidden="true"></span>
            <span>{{ activeClusterLabel }}</span>
          </span>
        </div>

        <div class="topbar-right">
          <button
            v-if="consumeStatus.active"
            class="consume-pill"
            :class="{ paused: consumeStatus.paused }"
            type="button"
            :title="`打开消息消费工作台：${consumeStatus.topic || '—'}`"
            @click="openWorkspace('consume')"
          >
            <span class="status-dot" aria-hidden="true"></span>
            <span class="consume-pill-text">
              {{ consumeStateLabel(consumeStatus.state) }} · {{ consumeStatus.topic || '—' }} ·
              {{ consumeStatus.consumed }} 条
            </span>
          </button>
          <button
            v-if="consumeStatus.active"
            class="icon-btn consume-stop"
            type="button"
            aria-label="停止当前消费任务"
            title="安全停止当前消费任务"
            @click.stop="requestStopActiveConsume"
          >
            <PluginIcon name="stop" :size="13" />
          </button>
          <button
            class="icon-btn compact-label"
            type="button"
            :aria-label="`主题：${themeLabel}`"
            :title="`主题：${themeLabel}（点击切换为${themeNextLabel}）`"
            @click="cycleTheme"
          >
            <PluginIcon :name="themeIcon" :size="16" />
            <span class="theme-label">{{ themeLabel }}</span>
          </button>
          <button
            class="palette-trigger"
            type="button"
            aria-label="打开快速跳转"
            :title="`快速跳转（${modKey}+K）`"
            @click="openPalette"
          >
            <PluginIcon name="search" :size="15" />
            <span class="palette-placeholder">快速跳转</span>
            <kbd>{{ modKey }}K</kbd>
          </button>
          <div
            class="top-status"
            :class="`tone-${sidecarTopTone}`"
            :title="sidecarTopStatus"
            role="status"
          >
            <span class="status-dot" aria-hidden="true"></span>
            <span class="sidecar-text">{{ sidecarTopStatus }}</span>
          </div>
          <div ref="moreMenuEl" class="more-wrap">
            <button
              class="icon-btn"
              type="button"
              aria-label="更多菜单"
              aria-haspopup="menu"
              :aria-expanded="moreMenuOpen"
              title="集群管理与插件设置"
              @click="toggleMoreMenu"
            >
              <PluginIcon name="more" :size="16" />
            </button>
            <div v-if="moreMenuOpen" class="more-menu menu-surface" role="menu" aria-label="更多菜单">
              <button
                class="more-item"
                :class="{ active: workspace === 'clusters' }"
                type="button"
                role="menuitem"
                @click="openWorkspace('clusters')"
              >
                <PluginIcon name="server" :size="15" />
                <span>Kafka 集群</span>
              </button>
              <button
                class="more-item"
                :class="{ active: workspace === 'settings' }"
                type="button"
                role="menuitem"
                @click="openWorkspace('settings')"
              >
                <PluginIcon name="settings" :size="15" />
                <span>插件设置</span>
              </button>
              <div class="more-divider"></div>
              <button
                class="more-item"
                type="button"
                role="menuitem"
                @click="shortcutsOpen = true; moreMenuOpen = false"
              >
                <PluginIcon name="info" :size="15" />
                <span>键盘快捷键</span>
              </button>
              <div class="more-version">
                <span>com.miyo.kafka</span>
                <span>v0.1.2</span>
              </div>
            </div>
          </div>
        </div>
      </div>

      <nav class="main-nav" role="tablist" aria-label="主导航">
        <button
          v-for="tab in workspaceTabs"
          :key="tab.id"
          class="main-tab"
          :class="{ active: workspace === tab.id }"
          type="button"
          role="tab"
          :aria-selected="workspace === tab.id"
          @click="openWorkspace(tab.id)"
        >
          <PluginIcon :name="tab.icon" :size="14" />
          <span>{{ tab.label }}</span>
          <span v-if="tab.id === 'consume' && consumeStatus.active" class="tab-badge" aria-hidden="true"></span>
        </button>
        <span class="nav-spacer"></span>
        <button
          v-if="workspace === 'clusters' || workspace === 'settings'"
          class="main-tab context-tab active"
          type="button"
          @click="moreMenuOpen = !moreMenuOpen"
        >
          <PluginIcon :name="workspace === 'clusters' ? 'server' : 'settings'" :size="14" />
          <span>{{ workspace === 'clusters' ? 'Kafka 集群' : '插件设置' }}</span>
        </button>
      </nav>
    </header>

    <main class="workspace">
      <div v-if="shellError" class="shell-banner error" role="alert">
        <span>{{ shellError }}</span>
        <button type="button" class="shell-banner-close" aria-label="关闭错误提示" @click="shellError = ''">
          <PluginIcon name="close" :size="13" />
        </button>
      </div>
      <div v-if="shellNotice" class="shell-banner ok" role="status">
        <span>{{ shellNotice }}</span>
        <button type="button" class="shell-banner-close" aria-label="关闭提示" @click="shellNotice = ''">
          <PluginIcon name="close" :size="13" />
        </button>
      </div>

      <div v-if="workspace === 'topic' && openTopics.length" class="topic-tabs" role="tablist" aria-label="Topic 工作区标签">
        <button
          class="topic-tab-main topic-list-tab"
          :class="{ active: topicListMode }"
          type="button"
          role="tab"
          :aria-selected="topicListMode"
          @click="showTopicList"
        >
          <PluginIcon name="list" :size="13" />
          <span>Topic 列表</span>
        </button>
        <span class="topic-tabs-divider" aria-hidden="true"></span>
        <div
          v-for="name in openTopics"
          :key="name"
          class="topic-tab"
          :class="{ active: !topicListMode && selectedTopic === name }"
          role="presentation"
        >
          <button
            class="topic-tab-main"
            type="button"
            role="tab"
            :aria-selected="!topicListMode && selectedTopic === name"
            :title="name"
            @click="focusTopicTab(name)"
          >
            {{ name }}
          </button>
          <button
            class="topic-tab-close"
            type="button"
            :aria-label="`关闭 Topic ${name}`"
            title="关闭标签"
            @click="closeTopicTab(name)"
          >
            <PluginIcon name="close" :size="11" />
          </button>
        </div>
      </div>

      <KeepAlive include="WorkbenchSection">
        <component
          :is="workspaceComponent"
          v-bind="workspaceProps"
          @open="openWorkspace"
          @toggle-connection="handleConnectionToggle"
          @select-topic="handleTopicSelected"
          @topic-change="handleTopicChange"
          @open-topic="openTopicShortcut"
          @open-group="openGroupWorkspace"
          @open-topic-messages="openTopicMessagesFromGroup"
          @open-topic-consumers="openTopicConsumersFromGroup"
          @open-producer="openProducerWorkspace"
          @stop-consume="stopActiveConsume"
          @toggle-split="toggleSplitMode"
        />
      </KeepAlive>
    </main>

    <ConfirmDialog />

    <Teleport to="body">
      <div v-if="paletteOpen" class="palette-backdrop" @click.self="closePalette">
        <div class="palette-card menu-surface" role="dialog" aria-modal="true" aria-label="快速跳转">
          <div class="palette-input-row">
            <PluginIcon name="search" :size="16" />
            <input
              ref="paletteInput"
              v-model="paletteQuery"
              type="text"
              placeholder="跳转到工作区、集群、最近 Topic 或 Consumer Group…"
              aria-label="快速跳转搜索"
              autocomplete="off"
              @keydown="onPaletteKeydown"
            />
            <kbd>Esc</kbd>
          </div>
          <div ref="paletteListEl" class="palette-list" role="listbox" aria-label="快速跳转结果">
            <p v-if="!paletteItems.length" class="palette-empty">没有匹配项</p>
            <button
              v-for="(item, index) in paletteItems"
              :key="item.id"
              class="palette-item"
              :class="{ active: index === paletteIndex }"
              type="button"
              role="option"
              :aria-selected="index === paletteIndex"
              @mouseenter="paletteIndex = index"
              @click="runPaletteItem(item)"
            >
              <PluginIcon :name="item.icon" :size="15" />
              <span class="palette-item-body">
                <strong>{{ item.label }}</strong>
                <small>{{ item.description }}</small>
              </span>
              <PluginIcon
                v-if="item.favorite"
                name="star"
                :size="12"
                class="palette-item-fav"
              />
              <span class="palette-item-group">{{ item.group }}</span>
            </button>
          </div>
          <footer class="palette-foot palette-foot-keys">
            <span><kbd>↑</kbd> <kbd>↓</kbd> 选择</span>
            <span><kbd>Enter</kbd> 工作区 / 最近 Topic / Group</span>
            <span><kbd>{{ modKey }}</kbd> + <kbd>Enter</kbd> 消息消费</span>
            <span><kbd>⇧</kbd> + <kbd>Enter</kbd> 消息生产</span>
            <span><kbd>Esc</kbd> 关闭</span>
          </footer>
        </div>
      </div>
    </Teleport>

    <Teleport to="body">
      <div v-if="shortcutsOpen" class="palette-backdrop" @click.self="shortcutsOpen = false">
        <div class="shortcuts-card menu-surface" role="dialog" aria-modal="true" aria-label="键盘快捷键">
          <header class="shortcuts-head">
            <div>
              <h3>键盘快捷键</h3>
              <p>在输入框外使用；输入文字时不会抢占按键。</p>
            </div>
            <button
              class="icon-btn"
              type="button"
              aria-label="关闭快捷键"
              @click="shortcutsOpen = false"
            >
              <PluginIcon name="close" :size="16" />
            </button>
          </header>
          <ul class="shortcuts-list">
            <li v-for="item in shortcuts" :key="item.label">
              <span class="shortcut-keys">
                <kbd v-for="key in item.keys" :key="key">{{ key }}</kbd>
              </span>
              <span>{{ item.label }}</span>
            </li>
          </ul>
        </div>
      </div>
    </Teleport>
  </div>
</template>

<style scoped>
.app-shell {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  color: var(--text-1);
  background: var(--bg-app);
}

.topbar {
  flex: 0 0 auto;
  border-bottom: 1px solid var(--border);
  background: var(--bg-panel);
}

.topbar-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  min-height: 52px;
  padding: 0 18px;
}

.topbar-left,
.topbar-right,
.topbar-center {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.topbar-left {
  flex: 0 1 auto;
}

.topbar-center {
  flex: 1 1 auto;
  justify-content: center;
}

.topbar-right {
  /* 不压缩：子项均 flex:0 0 auto，容器变窄会导致相邻按钮互相覆盖 */
  flex: 0 0 auto;
  justify-content: flex-end;
}

.icon-btn,
.palette-trigger {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  flex: 0 0 auto;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  color: var(--text-2);
  background: var(--bg-app);
  font: inherit;
  cursor: pointer;
}

.icon-btn {
  /* 覆盖全局 styles.css 的 width:24px：带文字的主题按钮需按内容伸展，否则被相邻按钮遮挡 */
  width: auto;
  min-width: 32px;
  height: 32px;
  padding: 0 7px;
}

.compact-label {
  padding: 0 9px;
}

.icon-btn:hover,
.palette-trigger:hover {
  color: var(--text-1);
  border-color: var(--border-strong);
  background: var(--bg-hover);
}

.icon-btn:focus-visible,
.palette-trigger:focus-visible,
.main-tab:focus-visible,
.topic-tab-main:focus-visible,
.topic-tab-close:focus-visible,
.more-item:focus-visible,
.shell-banner-close:focus-visible,
.palette-item:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 1px;
}

.brand {
  display: flex;
  align-items: center;
  gap: 9px;
  min-width: 0;
}

.brand-mark {
  display: grid;
  place-items: center;
  width: 29px;
  height: 29px;
  flex: 0 0 auto;
  border-radius: var(--radius-md);
  color: var(--accent);
  background: var(--accent-tint);
}

.brand-name {
  font-size: 15px;
  font-weight: 680;
  letter-spacing: -0.01em;
  white-space: nowrap;
}

.stage-badge {
  padding: 2px 7px;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  color: var(--text-3);
  background: var(--bg-hover);
  font-size: 10.5px;
  white-space: nowrap;
}

.top-cluster-select {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}

.top-label {
  color: var(--text-3);
  font-size: 11px;
  white-space: nowrap;
}

.top-cluster-select select {
  width: 100%;
  max-width: 240px;
  height: 30px;
  padding: 0 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  color: var(--text-1);
  background: var(--bg-app);
  font: inherit;
  font-size: 12px;
  text-overflow: ellipsis;
}

.top-cluster-select select:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 1px;
}

.top-cluster-state {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 3px 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  color: var(--text-2);
  background: var(--bg-hover);
  font-size: 11px;
  white-space: nowrap;
}

.top-cluster-state.tone-ok {
  color: var(--success);
}

.top-cluster-state.tone-error {
  color: var(--danger-fg);
}

.status-dot {
  width: 7px;
  height: 7px;
  flex: 0 0 auto;
  border-radius: 50%;
  background: var(--text-3);
}

.status-dot.tone-ok,
.status-dot.ok {
  background: var(--success);
}

.status-dot.tone-pending,
.status-dot.pending {
  background: var(--warning);
}

.status-dot.tone-error,
.status-dot.error {
  background: var(--danger);
}

.consume-pill {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
  max-width: 240px;
  height: 30px;
  padding: 0 9px;
  border: 1px solid color-mix(in srgb, var(--success) 35%, transparent);
  border-radius: var(--radius-pill);
  color: var(--success);
  background: color-mix(in srgb, var(--success) 9%, transparent);
  font: inherit;
  font-size: 11px;
  cursor: pointer;
}

.consume-pill.paused {
  border-color: color-mix(in srgb, var(--warning) 40%, transparent);
  color: var(--warning);
  background: color-mix(in srgb, var(--warning) 10%, transparent);
}

.consume-pill .status-dot {
  background: currentColor;
}

.consume-pill-text {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.consume-stop {
  color: var(--danger-fg);
  border-color: var(--danger-border);
  background: var(--danger-tint);
}

.consume-stop:hover {
  color: var(--danger-fg);
  border-color: var(--danger-fg);
  background: color-mix(in srgb, var(--danger-fg) 14%, transparent);
}

.theme-label,
.palette-placeholder {
  font-size: 11px;
  white-space: nowrap;
}

.palette-trigger {
  height: 30px;
  padding: 0 9px;
  font-size: 11px;
}

.palette-trigger kbd,
.palette-input-row kbd {
  padding: 1px 5px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  color: var(--text-3);
  background: var(--bg-hover);
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: 10px;
}

.top-status {
  display: flex;
  align-items: center;
  gap: 6px;
  max-width: 220px;
  color: var(--text-3);
  font-size: 11px;
  white-space: nowrap;
}

.top-status.tone-ok .status-dot {
  background: var(--success);
}

.top-status.tone-pending .status-dot {
  background: var(--warning);
}

.top-status.tone-error .status-dot {
  background: var(--danger);
}

.top-status.tone-error {
  color: var(--danger);
}

.sidecar-text {
  overflow: hidden;
  text-overflow: ellipsis;
}

.more-wrap {
  position: relative;
  flex: 0 0 auto;
}

.more-menu {
  position: absolute;
  top: calc(100% + 6px);
  right: 0;
  z-index: 60;
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 182px;
  padding: 6px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-lg);
  background: var(--bg-panel);
  box-shadow: var(--shadow-menu);
}

.more-item {
  display: flex;
  align-items: center;
  gap: 9px;
  width: 100%;
  padding: 7px 9px;
  border: 1px solid transparent;
  border-radius: var(--radius-md);
  color: var(--text-2);
  background: transparent;
  font: inherit;
  font-size: 12px;
  text-align: left;
  cursor: pointer;
}

.more-item:hover,
.more-item.active {
  color: var(--text-1);
  border-color: color-mix(in srgb, var(--accent) 22%, transparent);
  background: var(--accent-tint);
}

.more-divider {
  height: 1px;
  margin: 4px 2px;
  background: var(--border);
}

.more-version {
  display: flex;
  justify-content: space-between;
  gap: 10px;
  padding: 4px 9px 2px;
  color: var(--text-3);
  font-size: 9.5px;
}

.main-nav {
  display: flex;
  align-items: center;
  gap: 4px;
  min-height: 42px;
  padding: 0 14px;
  border-top: 1px solid var(--border);
  background: var(--bg-panel);
  overflow-x: auto;
}

.main-tab {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  flex: 0 0 auto;
  height: 30px;
  padding: 0 12px;
  border: 1px solid transparent;
  border-radius: var(--radius-md);
  color: var(--text-2);
  background: transparent;
  font: inherit;
  font-size: 12px;
  white-space: nowrap;
  cursor: pointer;
}

.main-tab:hover {
  color: var(--text-1);
  background: var(--bg-hover);
}

.main-tab.active {
  color: var(--accent);
  border-color: color-mix(in srgb, var(--accent) 28%, transparent);
  background: var(--accent-tint);
  font-weight: 600;
}

.nav-spacer {
  flex: 1 1 auto;
}

.context-tab {
  color: var(--text-3);
  font-size: 11px;
}

.tab-badge {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--success);
}

.workspace {
  flex: 1 1 auto;
  min-width: 0;
  overflow: auto;
  padding: 18px 24px 32px;
}

.shell-banner {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 8px;
  margin-bottom: 10px;
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  color: var(--text-2);
  background: var(--bg-panel);
  font-size: 11.5px;
  line-height: 1.5;
  overflow-wrap: anywhere;
}

.shell-banner.ok {
  border-color: color-mix(in srgb, var(--success) 32%, transparent);
  color: var(--success);
}

.shell-banner.error {
  border-color: var(--danger-border);
  color: var(--danger-fg);
  background: var(--danger-tint);
}

.shell-banner-close {
  display: grid;
  place-items: center;
  flex: 0 0 auto;
  width: 20px;
  height: 20px;
  padding: 0;
  border: 0;
  border-radius: var(--radius-sm);
  color: inherit;
  background: transparent;
  cursor: pointer;
}

.topic-tabs {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 5px;
  margin: 0 0 12px;
}

.topic-tabs-label {
  margin-right: 2px;
  color: var(--text-3);
  font-size: 10.5px;
}

.topic-tabs-divider {
  width: 1px;
  height: 16px;
  margin: 0 2px;
  background: var(--border);
}

.topic-list-tab {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-panel);
}

.topic-list-tab.active {
  border-color: color-mix(in srgb, var(--accent) 40%, transparent);
  color: var(--accent);
  background: var(--accent-tint);
  font-weight: 600;
}

.topic-tab {
  display: inline-flex;
  align-items: center;
  max-width: 260px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-panel);
  overflow: hidden;
}

.topic-tab.active {
  border-color: color-mix(in srgb, var(--accent) 40%, transparent);
  background: var(--accent-tint);
}

.topic-tab-main {
  min-width: 0;
  padding: 5px 8px;
  border: 0;
  color: var(--text-2);
  background: transparent;
  font: inherit;
  font-size: 11px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  cursor: pointer;
}

.topic-tab.active .topic-tab-main {
  color: var(--accent);
  font-weight: 600;
}

.topic-tab-close {
  display: grid;
  place-items: center;
  width: 22px;
  height: 24px;
  flex: 0 0 auto;
  padding: 0;
  border: 0;
  border-left: 1px solid var(--border);
  color: var(--text-3);
  background: transparent;
  cursor: pointer;
}

.topic-tab-close:hover {
  color: var(--danger-fg);
  background: var(--danger-tint);
}

.palette-backdrop {
  position: fixed;
  inset: 0;
  z-index: 900;
  display: flex;
  justify-content: center;
  align-items: flex-start;
  padding: 8vh 16px 20px;
  background: rgba(4, 5, 12, 0.58);
  backdrop-filter: blur(2px);
}

.palette-card,
.shortcuts-card {
  width: min(560px, 100%);
  max-height: min(72vh, 600px);
  display: flex;
  flex-direction: column;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-lg);
  color: var(--text-1);
  background: var(--bg-panel);
  box-shadow: 0 24px 70px rgba(0, 0, 0, 0.4);
  overflow: hidden;
}

.palette-input-row {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 10px 12px;
  border-bottom: 1px solid var(--border);
  color: var(--text-3);
}

.palette-input-row input {
  flex: 1 1 auto;
  min-width: 0;
  min-height: 30px;
  border: 0;
  outline: 0;
  color: var(--text-1);
  background: transparent;
  font: inherit;
  font-size: 13px;
}

.palette-list {
  flex: 1 1 auto;
  overflow: auto;
  padding: 6px;
}

.palette-empty {
  margin: 0;
  padding: 20px 12px;
  color: var(--text-3);
  font-size: 12px;
  text-align: center;
}

.palette-item {
  display: flex;
  align-items: center;
  gap: 9px;
  width: 100%;
  padding: 8px 9px;
  border: 1px solid transparent;
  border-radius: var(--radius-md);
  color: var(--text-2);
  background: transparent;
  font: inherit;
  text-align: left;
  cursor: pointer;
}

.palette-item.active,
.palette-item:hover {
  color: var(--text-1);
  border-color: color-mix(in srgb, var(--accent) 22%, transparent);
  background: var(--accent-tint);
}

.palette-item-body {
  display: flex;
  flex-direction: column;
  gap: 2px;
  flex: 1 1 auto;
  min-width: 0;
}

.palette-item-body strong {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text-1);
  font-size: 12px;
  font-weight: 600;
}

.palette-item-body small {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text-3);
  font-size: 10.5px;
}

.palette-item-group {
  flex: 0 0 auto;
  padding: 2px 6px;
  border-radius: var(--radius-pill);
  color: var(--text-3);
  background: var(--bg-hover);
  font-size: 9.5px;
  white-space: nowrap;
}

.palette-foot {
  padding: 7px 12px;
  border-top: 1px solid var(--border);
  color: var(--text-3);
  background: var(--bg-app);
  font-size: 10.5px;
}

.palette-foot-keys {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 4px 12px;
}

.palette-foot-keys kbd {
  padding: 1px 5px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  color: var(--text-2);
  background: var(--bg-panel);
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: 9.5px;
}

.palette-item-fav {
  flex: 0 0 auto;
  color: var(--warning);
  fill: currentColor;
}

.shortcuts-card {
  max-height: none;
  padding: 15px 16px;
}

.shortcuts-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 10px;
  margin-bottom: 12px;
}

.shortcuts-head h3 {
  margin: 0 0 3px;
  color: var(--text-1);
  font-size: 14px;
  font-weight: 650;
}

.shortcuts-head p {
  margin: 0;
  color: var(--text-3);
  font-size: 11px;
}

.shortcuts-list {
  display: flex;
  flex-direction: column;
  gap: 9px;
  margin: 0;
  padding: 0;
  list-style: none;
}

.shortcuts-list li {
  display: flex;
  align-items: flex-start;
  gap: 12px;
  color: var(--text-2);
  font-size: 12px;
  line-height: 1.5;
}

.shortcut-keys {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
  width: 116px;
  flex: 0 0 auto;
}

.shortcut-keys kbd {
  padding: 2px 6px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  color: var(--text-1);
  background: var(--bg-app);
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: 10px;
}

@media (max-width: 1180px) {
  .stage-badge,
  .theme-label,
  .palette-placeholder,
  .sidecar-text {
    display: none;
  }

  .top-status {
    max-width: none;
  }
}

@media (max-width: 720px) {
  .topbar-row {
    flex-wrap: wrap;
    gap: 6px;
    padding: 7px 12px;
  }

  .topbar-left {
    order: 1;
  }

  .topbar-right {
    order: 2;
  }

  .topbar-center {
    order: 3;
    flex-basis: 100%;
    justify-content: flex-start;
  }

  .top-cluster-select {
    flex: 1 1 auto;
  }

  .top-cluster-select select {
    max-width: none;
  }

  .top-label {
    display: none;
  }

  .consume-pill {
    max-width: 140px;
  }

  .workspace {
    padding: 12px 14px 24px;
  }
}
</style>
