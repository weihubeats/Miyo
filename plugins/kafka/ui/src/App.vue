<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, reactive, ref, watch, type Component } from 'vue'
import PluginIcon from './components/PluginIcon.vue'
import ConfirmDialog from './components/ConfirmDialog.vue'
import OverviewSection from './sections/OverviewSection.vue'
import ClustersSection from './sections/ClustersSection.vue'
import TopicsSection from './sections/TopicsSection.vue'
import ProduceSection from './sections/ProduceSection.vue'
import ConsumeSection from './sections/ConsumeSection.vue'
import GroupsSection from './sections/GroupsSection.vue'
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
  connectionListError,
  connectionListLoading,
  disconnectConnection,
  loadConnections,
  selectActiveConnection,
  type ConnectionConfigView,
} from './connections'
import { sidecarHealth, sidecarHealthError, sidecarRuntime, startSidecarMonitor } from './sidecar'
import { listTopics, type TopicSummary } from './topics'
import {
  groupStateClass,
  groupStateLabel,
  listConsumerGroups,
  type ConsumerGroupSummary,
} from './groups'
import { stopConsume } from './consume'
import { consumeStatus } from './consumeStatus'
import { askConfirm, confirmRequest } from './confirm'

type WorkspaceId = 'overview' | 'topic' | 'produce' | 'consume' | 'groups' | 'clusters' | 'settings'
type IconName =
  | 'server'
  | 'list'
  | 'send'
  | 'play'
  | 'users'
  | 'settings'
  | 'info'
  | 'panel'
  | 'search'
  | 'moon'
  | 'sun'
  | 'command'
  | 'close'
  | 'chevron'
  | 'refresh'

const WORKSPACE_ORDER: WorkspaceId[] = [
  'overview',
  'topic',
  'produce',
  'consume',
  'groups',
  'clusters',
  'settings',
]

const workspaceTabs: { id: WorkspaceId; label: string; icon: IconName }[] = [
  { id: 'overview', label: '概览', icon: 'info' },
  { id: 'topic', label: 'Topic', icon: 'list' },
  { id: 'produce', label: '消息生产', icon: 'send' },
  { id: 'consume', label: '消息消费', icon: 'play' },
  { id: 'groups', label: 'Consumer Groups', icon: 'users' },
]

const workspace = ref<WorkspaceId>('overview')
const sidebarCollapsed = ref(false)
const mobileSidebarOpen = ref(false)
const narrowQuery =
  typeof window !== 'undefined' ? window.matchMedia('(max-width: 900px)') : null
const isNarrow = ref(narrowQuery?.matches ?? false)
const activeSidebarSections = reactive({ clusters: true, topics: true, groups: true })

const selectedTopic = ref('')
const openTopics = ref<string[]>([])
const selectedGroupId = ref('')

const sidebarTopics = ref<TopicSummary[]>([])
const sidebarGroups = ref<ConsumerGroupSummary[]>([])
const sidebarTopicsLoading = ref(false)
const sidebarGroupsLoading = ref(false)
const sidebarTopicsError = ref('')
const sidebarGroupsError = ref('')
const sidebarTopicSearch = ref('')
const sidebarGroupSearch = ref('')
let sidebarTopicsSeq = 0
let sidebarGroupsSeq = 0

const shellNotice = ref('')
const shellError = ref('')
let shellNoticeTimer: number | undefined
const connectionActionBusy = ref('')

const paletteOpen = ref(false)
const paletteQuery = ref('')
const paletteIndex = ref(0)
const paletteInput = ref<HTMLInputElement | null>(null)
const shortcutsOpen = ref(false)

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

const filteredSidebarTopics = computed(() => {
  const query = sidebarTopicSearch.value.trim().toLowerCase()
  return sidebarTopics.value
    .filter((topic) => !topic.internal)
    .filter((topic) => !query || topic.name.toLowerCase().includes(query))
    .slice()
    .sort((a, b) => a.name.localeCompare(b.name))
})

const filteredSidebarGroups = computed(() => {
  const query = sidebarGroupSearch.value.trim().toLowerCase()
  return sidebarGroups.value
    .filter((group) => !query || group.group_id.toLowerCase().includes(query))
    .slice()
    .sort((a, b) => a.group_id.localeCompare(b.group_id))
})

const topicCount = computed(() => sidebarTopics.value.filter((topic) => !topic.internal).length)

const workspaceComponents: Record<WorkspaceId, Component> = {
  overview: OverviewSection,
  topic: TopicsSection,
  produce: ProduceSection,
  consume: ConsumeSection,
  groups: GroupsSection,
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
        topicCount: topicCount.value,
        groupCount: sidebarGroups.value.length,
        topicsLoading: sidebarTopicsLoading.value,
        groupsLoading: sidebarGroupsLoading.value,
        consume: consumeStatus,
        sidecarLabel: sidecarTopStatus.value,
        sidecarTone: sidecarTopTone.value,
      }
    case 'topic':
      return { workbench: true, selectedTopicName: selectedTopic.value }
    case 'produce':
      return { workbench: true, initialTopic: selectedTopic.value }
    case 'consume':
      return { workbench: true, initialTopic: selectedTopic.value }
    case 'groups':
      return { workbench: true, focusGroupId: selectedGroupId.value }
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

function closeMobileSidebar(): void {
  mobileSidebarOpen.value = false
}

function toggleSidebar(): void {
  if (isNarrow.value) mobileSidebarOpen.value = !mobileSidebarOpen.value
  else sidebarCollapsed.value = !sidebarCollapsed.value
}

function toggleSidebarSection(section: keyof typeof activeSidebarSections): void {
  activeSidebarSections[section] = !activeSidebarSections[section]
}

function addOpenTopic(name: string): void {
  if (!name) return
  const index = openTopics.value.indexOf(name)
  if (index >= 0) openTopics.value.splice(index, 1)
  openTopics.value.push(name)
  while (openTopics.value.length > 8) openTopics.value.shift()
}

function focusTopicTab(name: string): void {
  selectedTopic.value = name
  addOpenTopic(name)
  workspace.value = 'topic'
  closeMobileSidebar()
}

function selectSidebarTopic(name: string): void {
  selectedTopic.value = name
  addOpenTopic(name)
  workspace.value = 'topic'
  closeMobileSidebar()
}

function closeTopicTab(name: string): void {
  const index = openTopics.value.indexOf(name)
  if (index < 0) return
  openTopics.value.splice(index, 1)
  if (selectedTopic.value !== name) return
  const next = openTopics.value[Math.min(index, openTopics.value.length - 1)] ?? ''
  selectedTopic.value = next
}

function selectSidebarGroup(groupId: string): void {
  selectedGroupId.value = groupId
  workspace.value = 'groups'
  closeMobileSidebar()
}

function openWorkspace(id: WorkspaceId): void {
  if (id === 'topic') {
    if (!selectedTopic.value) {
      const first = filteredSidebarTopics.value[0] ?? sidebarTopics.value.find((topic) => !topic.internal)
      if (first) {
        selectSidebarTopic(first.name)
        return
      }
    } else {
      addOpenTopic(selectedTopic.value)
    }
  }
  if (id === 'groups' && !selectedGroupId.value) {
    const firstGroup = filteredSidebarGroups.value[0] ?? sidebarGroups.value[0]
    if (firstGroup) selectedGroupId.value = firstGroup.group_id
  }
  if (id === 'clusters' || id === 'settings') {
    // These are secondary workspace pages; keep topic tabs unchanged.
  }
  workspace.value = id
  closeMobileSidebar()
}

function handleTopicSelected(topic: string): void {
  if (!topic) {
    if (!selectedTopic.value) return
    const index = openTopics.value.indexOf(selectedTopic.value)
    if (index >= 0) openTopics.value.splice(index, 1)
    selectedTopic.value = openTopics.value[Math.min(index, openTopics.value.length - 1)] ?? ''
    return
  }
  selectedTopic.value = topic
  addOpenTopic(topic)
}

function handleTopicChange(topic: string): void {
  if (!topic) return
  selectedTopic.value = topic
}

function reconcileTopicSelection(): void {
  const names = new Set(
    sidebarTopics.value.filter((topic) => !topic.internal).map((topic) => topic.name),
  )
  openTopics.value = openTopics.value.filter((name) => names.has(name))
  if (selectedTopic.value && !names.has(selectedTopic.value)) selectedTopic.value = ''
  if (!selectedTopic.value && workspace.value === 'topic' && openTopics.value.length) {
    selectedTopic.value = openTopics.value[openTopics.value.length - 1]
  }
}

function reconcileGroupSelection(): void {
  const ids = new Set(sidebarGroups.value.map((group) => group.group_id))
  if (selectedGroupId.value && !ids.has(selectedGroupId.value)) selectedGroupId.value = ''
}

async function loadSidebarTopics(): Promise<void> {
  const connectionId = activeConnectionId.value
  if (!connectionId || activeConnection.value?.runtime?.state !== 'connected') return
  const seq = ++sidebarTopicsSeq
  sidebarTopicsLoading.value = true
  sidebarTopicsError.value = ''
  try {
    const data = await listTopics(connectionId)
    if (seq !== sidebarTopicsSeq) return
    sidebarTopics.value = Array.isArray(data) ? data : []
    reconcileTopicSelection()
  } catch (err) {
    if (seq !== sidebarTopicsSeq) return
    sidebarTopics.value = []
    sidebarTopicsError.value = connectionErrorMessage(err)
    reconcileTopicSelection()
  } finally {
    if (seq === sidebarTopicsSeq) sidebarTopicsLoading.value = false
  }
}

async function loadSidebarGroups(): Promise<void> {
  const connectionId = activeConnectionId.value
  if (!connectionId || activeConnection.value?.runtime?.state !== 'connected') return
  const seq = ++sidebarGroupsSeq
  sidebarGroupsLoading.value = true
  sidebarGroupsError.value = ''
  try {
    const data = await listConsumerGroups(connectionId)
    if (seq !== sidebarGroupsSeq) return
    sidebarGroups.value = Array.isArray(data.groups) ? data.groups : []
    reconcileGroupSelection()
  } catch (err) {
    if (seq !== sidebarGroupsSeq) return
    sidebarGroups.value = []
    sidebarGroupsError.value = connectionErrorMessage(err)
    reconcileGroupSelection()
  } finally {
    if (seq === sidebarGroupsSeq) sidebarGroupsLoading.value = false
  }
}

async function refreshSidebarLists(): Promise<void> {
  await loadConnections({ silent: true })
  if (activeConnection.value?.runtime?.state === 'connected') {
    void loadSidebarTopics()
    void loadSidebarGroups()
  }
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

function chooseSidebarCluster(connectionId: string): void {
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

interface PaletteItem {
  id: string
  group: string
  label: string
  description: string
  icon: IconName
  run: () => void
}

const paletteItems = computed<PaletteItem[]>(() => {
  const items: PaletteItem[] = []
  for (const tab of workspaceTabs) {
    items.push({
      id: `workspace:${tab.id}`,
      group: '工作区',
      label: tab.label,
      description: `切换到「${tab.label}」工作区`,
      icon: tab.icon,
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
      run: () => openWorkspace('clusters'),
    },
    {
      id: 'workspace:settings',
      group: '工作区',
      label: '插件设置',
      description: '主题、默认格式、消息上限与 Sidecar 自检',
      icon: 'settings',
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
      run: () => requestClusterChange(config.connection_id),
    })
  }
  for (const topic of sidebarTopics.value.filter((item) => !item.internal)) {
    items.push({
      id: `topic:${topic.name}`,
      group: 'Topic',
      label: topic.name,
      description: `${topic.partitions} 分区 · RF ${topic.replication_factor}`,
      icon: 'list',
      run: () => selectSidebarTopic(topic.name),
    })
  }
  for (const group of sidebarGroups.value) {
    items.push({
      id: `group:${group.group_id}`,
      group: 'Consumer Group',
      label: group.group_id,
      description: `${groupStateLabel(group.state)} · ${group.group_type}`,
      icon: 'users',
      run: () => selectSidebarGroup(group.group_id),
    })
  }
  const query = paletteQuery.value.trim().toLowerCase()
  if (!query) return items
  return items.filter((item) =>
    `${item.group} ${item.label} ${item.description}`.toLowerCase().includes(query),
  )
})

function openPalette(): void {
  if (confirmRequest.value) return
  shortcutsOpen.value = false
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

function runPaletteItem(item?: PaletteItem): void {
  if (!item) return
  closePalette()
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
    runPaletteItem(paletteItems.value[paletteIndex.value])
  } else if (event.key === 'Escape') {
    event.preventDefault()
    closePalette()
  }
}

watch(paletteQuery, () => {
  paletteIndex.value = 0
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
    toggleSidebar()
    return
  }
  if (shortcutsOpen.value) {
    if (event.key === 'Escape') {
      event.preventDefault()
      shortcutsOpen.value = false
    }
    return
  }
  if (!isTypingTarget(event.target) && event.key === '?') {
    event.preventDefault()
    shortcutsOpen.value = true
    return
  }
  if (mod && /^[1-7]$/.test(event.key)) {
    const target = WORKSPACE_ORDER[Number(event.key) - 1]
    if (target) {
      event.preventDefault()
      openWorkspace(target)
    }
  }
}

const shortcuts = computed(() => [
  { keys: [`${modKey} K`], label: '打开快速跳转（工作区 / 集群 / Topic / Consumer Group）' },
  { keys: [`${modKey} B`], label: '折叠 / 展开左侧栏' },
  {
    keys: [`${modKey} 1 – ${modKey} 7`],
    label: '切换工作区：概览 / Topic / 消息生产 / 消息消费 / Consumer Groups / 集群 / 设置',
  },
  { keys: ['?'], label: '显示本快捷键面板' },
  { keys: ['Esc'], label: '关闭弹窗、快速跳转或退出消息详情放大' },
])

function onNarrowChange(event: MediaQueryListEvent): void {
  isNarrow.value = event.matches
  if (!event.matches) mobileSidebarOpen.value = false
}

onMounted(async () => {
  narrowQuery?.addEventListener('change', onNarrowChange)
  window.addEventListener('keydown', onGlobalKeydown)
  await loadSettings()
  applyTheme(settings.theme)
  void startSidecarMonitor()
  void loadConnections()
})

onUnmounted(() => {
  narrowQuery?.removeEventListener('change', onNarrowChange)
  window.removeEventListener('keydown', onGlobalKeydown)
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
  ([connectionId, state], previous) => {
    const changed = !previous || previous[0] !== connectionId
    if (changed) {
      selectedTopic.value = ''
      openTopics.value = []
      selectedGroupId.value = ''
      sidebarTopicSearch.value = ''
      sidebarGroupSearch.value = ''
      sidebarTopics.value = []
      sidebarGroups.value = []
      sidebarTopicsError.value = ''
      sidebarGroupsError.value = ''
      sidebarTopicsLoading.value = false
      sidebarGroupsLoading.value = false
      sidebarTopicsSeq += 1
      sidebarGroupsSeq += 1
    }
    if (connectionId && state === 'connected') {
      void loadSidebarTopics()
      void loadSidebarGroups()
    } else {
      sidebarTopicsSeq += 1
      sidebarGroupsSeq += 1
      sidebarTopics.value = []
      sidebarGroups.value = []
      sidebarTopicsError.value = ''
      sidebarGroupsError.value = ''
      sidebarTopicsLoading.value = false
      sidebarGroupsLoading.value = false
      selectedTopic.value = ''
      openTopics.value = []
      selectedGroupId.value = ''
    }
  },
  { immediate: true },
)
</script>

<template>
  <div class="app-shell">
    <header class="topbar">
      <div class="topbar-left">
        <button
          class="icon-btn"
          type="button"
          :aria-label="isNarrow ? '打开或关闭侧边栏' : sidebarCollapsed ? '展开侧边栏' : '折叠侧边栏'"
          :title="`${modKey}+B`"
          @click="toggleSidebar"
        >
          <PluginIcon name="panel" :size="17" />
        </button>
        <div class="brand">
          <span class="brand-mark"><PluginIcon name="server" :size="17" /></span>
          <span class="brand-name">Kafka 调试</span>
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
      </div>
    </header>

    <div class="layout">
      <div
        v-if="isNarrow && mobileSidebarOpen"
        class="sidebar-backdrop"
        aria-hidden="true"
        @click="closeMobileSidebar"
      ></div>

      <aside
        class="sidebar"
        :class="{
          'sidebar-collapsed': !isNarrow && sidebarCollapsed,
          'mobile-open': isNarrow && mobileSidebarOpen,
        }"
        aria-label="Kafka 工作台导航"
      >
        <div class="side-active" :class="`tone-${activeClusterTone}`">
          <div class="side-active-head">
            <span class="side-label">当前集群</span>
            <span class="status-dot" aria-hidden="true"></span>
          </div>
          <strong v-if="activeConnection">{{ activeConnection.name }}</strong>
          <strong v-else>未选择集群</strong>
          <p v-if="activeConnection">
            {{ stateLabel(activeConnection.runtime?.state) }} · {{ activeConnection.bootstrap_servers }}
          </p>
          <p v-else>连接集群后显示 Topic 与 Consumer Groups</p>
          <button
            v-if="consumeStatus.active"
            class="side-consume"
            type="button"
            @click="openWorkspace('consume')"
          >
            <span class="status-dot" :class="{ paused: consumeStatus.paused }" aria-hidden="true"></span>
            <span>{{ consumeStateLabel(consumeStatus.state) }} · {{ consumeStatus.topic || '—' }}</span>
            <span class="side-consume-count">{{ consumeStatus.consumed }} 条</span>
          </button>
        </div>

        <div class="side-scroll">
          <section class="side-section">
            <div class="side-section-head">
              <button
                class="side-section-toggle"
                type="button"
                :aria-expanded="activeSidebarSections.clusters"
                @click="toggleSidebarSection('clusters')"
              >
                <PluginIcon
                  name="chevron"
                  :size="12"
                  class="chevron"
                  :class="{ open: activeSidebarSections.clusters }"
                />
                <span>Kafka 集群</span>
                <span class="side-count">{{ connectionConfigs.length }}</span>
              </button>
              <button
                class="mini-icon-btn"
                type="button"
                aria-label="刷新集群连接"
                title="刷新集群连接"
                :disabled="connectionListLoading"
                @click="void refreshSidebarLists()"
              >
                <PluginIcon name="refresh" :size="13" />
              </button>
            </div>
            <div v-if="activeSidebarSections.clusters" class="side-section-body">
              <p v-if="connectionListError" class="side-error" role="alert">{{ connectionListError }}</p>
              <p v-if="connectionListLoading && !connectionConfigs.length" class="side-hint">正在加载连接…</p>
              <p v-else-if="!connectionConfigs.length" class="side-hint">还没有 Kafka 集群连接。</p>
              <div v-else class="side-list cluster-list">
                <div
                  v-for="config in connectionConfigs"
                  :key="config.connection_id"
                  class="cluster-row"
                  :class="{ active: config.connection_id === activeConnectionId }"
                >
                  <button
                    class="cluster-row-main"
                    type="button"
                    :title="`${config.name} · ${stateLabel(config.runtime?.state)}`"
                    @click="chooseSidebarCluster(config.connection_id)"
                  >
                    <span
                      class="status-dot"
                      :class="`tone-${stateTone(config.runtime?.state)}`"
                      aria-hidden="true"
                    ></span>
                    <span class="cluster-row-text">
                      <strong>{{ config.name }}</strong>
                      <small>{{ stateLabel(config.runtime?.state) }} · {{ config.bootstrap_servers }}</small>
                    </span>
                  </button>
                  <button
                    class="cluster-row-action"
                    type="button"
                    :disabled="connectionActionBusy === config.connection_id"
                    :title="config.runtime?.state === 'connected' ? '断开连接' : '连接集群'"
                    @click="handleConnectionToggle(config)"
                  >
                    {{
                      connectionActionBusy === config.connection_id
                        ? '…'
                        : config.runtime?.state === 'connected'
                          ? '断开'
                          : '连接'
                    }}
                  </button>
                </div>
              </div>
            </div>
          </section>

          <section class="side-section">
            <div class="side-section-head">
              <button
                class="side-section-toggle"
                type="button"
                :aria-expanded="activeSidebarSections.topics"
                @click="toggleSidebarSection('topics')"
              >
                <PluginIcon
                  name="chevron"
                  :size="12"
                  class="chevron"
                  :class="{ open: activeSidebarSections.topics }"
                />
                <span>Topic 列表</span>
                <span class="side-count">{{ topicCount }}</span>
              </button>
              <button
                class="mini-icon-btn"
                type="button"
                aria-label="刷新 Topic 列表"
                title="刷新 Topic 列表"
                :disabled="!activeConnection || activeConnection.runtime?.state !== 'connected' || sidebarTopicsLoading"
                @click="void loadSidebarTopics()"
              >
                <PluginIcon name="refresh" :size="13" />
              </button>
            </div>
            <div v-if="activeSidebarSections.topics" class="side-section-body">
              <template v-if="activeConnection?.runtime?.state === 'connected'">
                <input
                  v-model="sidebarTopicSearch"
                  class="side-search"
                  type="search"
                  placeholder="筛选 Topic"
                  aria-label="筛选 Topic"
                />
                <p v-if="sidebarTopicsLoading && !sidebarTopics.length" class="side-hint">
                  正在读取 Topic…
                </p>
                <p v-else-if="sidebarTopicsError" class="side-error" role="alert">
                  {{ sidebarTopicsError }}
                </p>
                <p v-else-if="!filteredSidebarTopics.length" class="side-hint">
                  {{ sidebarTopics.length ? '没有匹配的 Topic' : '当前集群暂无 Topic' }}
                </p>
                <div v-else class="side-list topic-list">
                  <button
                    v-for="topic in filteredSidebarTopics"
                    :key="topic.name"
                    class="side-item"
                    :class="{ active: selectedTopic === topic.name && workspace === 'topic' }"
                    type="button"
                    :title="topic.name"
                    @click="selectSidebarTopic(topic.name)"
                  >
                    <PluginIcon name="list" :size="12" />
                    <span class="side-item-label">{{ topic.name }}</span>
                    <span class="side-item-meta">{{ topic.partitions }}</span>
                  </button>
                </div>
              </template>
              <p v-else class="side-hint">连接集群后在此显示 Topic 列表。</p>
            </div>
          </section>

          <section class="side-section">
            <div class="side-section-head">
              <button
                class="side-section-toggle"
                type="button"
                :aria-expanded="activeSidebarSections.groups"
                @click="toggleSidebarSection('groups')"
              >
                <PluginIcon
                  name="chevron"
                  :size="12"
                  class="chevron"
                  :class="{ open: activeSidebarSections.groups }"
                />
                <span>Consumer Groups</span>
                <span class="side-count">{{ sidebarGroups.length }}</span>
              </button>
              <button
                class="mini-icon-btn"
                type="button"
                aria-label="刷新 Consumer Groups"
                title="刷新 Consumer Groups"
                :disabled="!activeConnection || activeConnection.runtime?.state !== 'connected' || sidebarGroupsLoading"
                @click="void loadSidebarGroups()"
              >
                <PluginIcon name="refresh" :size="13" />
              </button>
            </div>
            <div v-if="activeSidebarSections.groups" class="side-section-body">
              <template v-if="activeConnection?.runtime?.state === 'connected'">
                <input
                  v-model="sidebarGroupSearch"
                  class="side-search"
                  type="search"
                  placeholder="筛选 Group"
                  aria-label="筛选 Consumer Group"
                />
                <p v-if="sidebarGroupsLoading && !sidebarGroups.length" class="side-hint">
                  正在读取 Consumer Groups…
                </p>
                <p v-else-if="sidebarGroupsError" class="side-error" role="alert">
                  {{ sidebarGroupsError }}
                </p>
                <p v-else-if="!filteredSidebarGroups.length" class="side-hint">
                  {{ sidebarGroups.length ? '没有匹配的 Group' : '当前集群暂无 Consumer Group' }}
                </p>
                <div v-else class="side-list group-list">
                  <button
                    v-for="group in filteredSidebarGroups"
                    :key="group.group_id"
                    class="side-item group-item"
                    :class="{ active: selectedGroupId === group.group_id && workspace === 'groups' }"
                    type="button"
                    :title="`${group.group_id} · ${groupStateLabel(group.state)}`"
                    @click="selectSidebarGroup(group.group_id)"
                  >
                    <span class="group-dot" :class="groupStateClass(group.state)" aria-hidden="true"></span>
                    <span class="side-item-label">{{ group.group_id }}</span>
                    <span class="side-item-meta">{{ groupStateLabel(group.state).split('（')[0] }}</span>
                  </button>
                </div>
              </template>
              <p v-else class="side-hint">连接集群后在此显示 Consumer Groups。</p>
            </div>
          </section>
        </div>

        <nav class="sidebar-footer" aria-label="更多工作区">
          <button
            class="side-nav-btn"
            :class="{ active: workspace === 'clusters' }"
            type="button"
            @click="openWorkspace('clusters')"
          >
            <PluginIcon name="server" :size="16" />
            <span>Kafka 集群</span>
          </button>
          <button
            class="side-nav-btn"
            :class="{ active: workspace === 'settings' }"
            type="button"
            @click="openWorkspace('settings')"
          >
            <PluginIcon name="settings" :size="16" />
            <span>插件设置</span>
          </button>
          <div class="side-version">
            <span>com.miyo.kafka</span>
            <span>v0.1.1</span>
          </div>
        </nav>
      </aside>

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

        <div class="workspace-tabs" role="tablist" aria-label="工作区标签">
          <button
            v-for="tab in workspaceTabs"
            :key="tab.id"
            class="workspace-tab"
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
        </div>

        <div v-if="workspace === 'topic' && openTopics.length" class="topic-tabs" role="tablist" aria-label="已打开 Topic">
          <span class="topic-tabs-label">已打开 Topic</span>
          <div
            v-for="name in openTopics"
            :key="name"
            class="topic-tab"
            :class="{ active: selectedTopic === name }"
            role="presentation"
          >
            <button
              class="topic-tab-main"
              type="button"
              role="tab"
              :aria-selected="selectedTopic === name"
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

        <KeepAlive include="ProduceSection,ConsumeSection">
          <component
            :is="workspaceComponent"
            v-bind="workspaceProps"
            @open="openWorkspace"
            @toggle-connection="handleConnectionToggle"
            @select-topic="handleTopicSelected"
            @topic-change="handleTopicChange"
          />
        </KeepAlive>
      </main>
    </div>

    <ConfirmDialog />

    <Teleport to="body">
      <div v-if="paletteOpen" class="palette-backdrop" @click.self="closePalette">
        <div class="palette-card" role="dialog" aria-modal="true" aria-label="快速跳转">
          <div class="palette-input-row">
            <PluginIcon name="search" :size="16" />
            <input
              ref="paletteInput"
              v-model="paletteQuery"
              type="text"
              placeholder="跳转到工作区、集群、Topic 或 Consumer Group…"
              aria-label="快速跳转搜索"
              autocomplete="off"
              @keydown="onPaletteKeydown"
            />
            <kbd>Esc</kbd>
          </div>
          <div class="palette-list" role="listbox" aria-label="快速跳转结果">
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
              <span class="palette-item-group">{{ item.group }}</span>
            </button>
          </div>
          <footer class="palette-foot">↑ ↓ 选择 · Enter 打开 · Esc 关闭</footer>
        </div>
      </div>
    </Teleport>

    <Teleport to="body">
      <div v-if="shortcutsOpen" class="palette-backdrop" @click.self="shortcutsOpen = false">
        <div class="shortcuts-card" role="dialog" aria-modal="true" aria-label="键盘快捷键">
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
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  min-height: 50px;
  padding: 0 14px;
  flex: 0 0 auto;
  border-bottom: 1px solid var(--border);
  background: var(--bg-panel);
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
  flex: 0 1 auto;
  justify-content: flex-end;
}

.icon-btn,
.mini-icon-btn,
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
  min-width: 32px;
  height: 32px;
  padding: 0 7px;
}

.compact-label {
  padding: 0 9px;
}

.icon-btn:hover,
.mini-icon-btn:hover:not(:disabled),
.palette-trigger:hover {
  color: var(--text-1);
  border-color: var(--border-strong);
  background: var(--bg-hover);
}

.icon-btn:focus-visible,
.mini-icon-btn:focus-visible,
.palette-trigger:focus-visible,
.workspace-tab:focus-visible,
.topic-tab-main:focus-visible,
.topic-tab-close:focus-visible,
.side-section-toggle:focus-visible,
.cluster-row-main:focus-visible,
.cluster-row-action:focus-visible,
.side-item:focus-visible,
.side-nav-btn:focus-visible,
.shell-banner-close:focus-visible,
.palette-item:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 1px;
}

.mini-icon-btn {
  width: 22px;
  height: 22px;
  padding: 0;
  border-color: transparent;
  background: transparent;
}

.mini-icon-btn:disabled {
  opacity: 0.4;
  cursor: not-allowed;
}

.brand {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.brand-mark {
  display: grid;
  place-items: center;
  width: 28px;
  height: 28px;
  flex: 0 0 auto;
  border-radius: var(--radius-md);
  color: var(--accent);
  background: var(--accent-tint);
}

.brand-name {
  font-size: 14px;
  font-weight: 650;
  white-space: nowrap;
}

.stage-badge {
  padding: 2px 7px;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  color: var(--text-2);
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
  max-width: 230px;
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

.status-dot.paused {
  background: var(--warning);
}

.consume-pill {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
  max-width: 250px;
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

.theme-label {
  font-size: 11px;
  white-space: nowrap;
}

.palette-trigger {
  height: 30px;
  padding: 0 8px;
  border-radius: var(--radius-md);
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
  max-width: 240px;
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

.layout {
  position: relative;
  display: flex;
  flex: 1 1 auto;
  min-height: 0;
}

.sidebar {
  display: flex;
  flex-direction: column;
  width: 268px;
  flex: 0 0 auto;
  min-height: 0;
  padding: 10px 9px 8px;
  border-right: 1px solid var(--border);
  background: var(--bg-panel);
  transition: width 0.16s ease, padding 0.16s ease;
}

.sidebar.sidebar-collapsed {
  width: 0;
  padding-left: 0;
  padding-right: 0;
  border-right-width: 0;
  overflow: hidden;
}

.side-active {
  flex: 0 0 auto;
  margin-bottom: 8px;
  padding: 9px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.side-active.tone-ok {
  border-color: color-mix(in srgb, var(--success) 26%, var(--border));
}

.side-active.tone-error {
  border-color: var(--danger-border);
}

.side-active-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin-bottom: 3px;
}

.side-label {
  color: var(--text-3);
  font-size: 10px;
  letter-spacing: 0.02em;
}

.side-active strong {
  display: block;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text-1);
  font-size: 12.5px;
  font-weight: 650;
}

.side-active p {
  margin: 3px 0 0;
  overflow: hidden;
  text-overflow: ellipsis;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  color: var(--text-3);
  font-size: 10.5px;
  line-height: 1.45;
  overflow-wrap: anywhere;
}

.side-consume {
  display: flex;
  align-items: center;
  gap: 5px;
  width: 100%;
  margin-top: 7px;
  padding: 4px 6px;
  border: 1px solid color-mix(in srgb, var(--success) 30%, transparent);
  border-radius: var(--radius-sm);
  color: var(--text-2);
  background: color-mix(in srgb, var(--success) 8%, transparent);
  font: inherit;
  font-size: 10.5px;
  text-align: left;
  cursor: pointer;
}

.side-consume > span:nth-child(2) {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.side-consume-count {
  margin-left: auto;
  color: var(--text-3);
  white-space: nowrap;
}

.side-scroll {
  display: flex;
  flex-direction: column;
  gap: 10px;
  flex: 1 1 auto;
  min-height: 0;
  overflow-y: auto;
  padding-right: 2px;
}

.side-section {
  min-width: 0;
}

.side-section-head {
  display: flex;
  align-items: center;
  gap: 4px;
  margin-bottom: 4px;
}

.side-section-toggle {
  display: flex;
  align-items: center;
  gap: 5px;
  flex: 1 1 auto;
  min-width: 0;
  padding: 4px 4px;
  border: 0;
  border-radius: var(--radius-sm);
  color: var(--text-2);
  background: transparent;
  font: inherit;
  font-size: 11px;
  font-weight: 650;
  letter-spacing: 0.01em;
  text-align: left;
  cursor: pointer;
}

.side-section-toggle:hover {
  color: var(--text-1);
  background: var(--bg-hover);
}

.chevron {
  transition: transform 0.15s ease;
}

.chevron.open {
  transform: rotate(90deg);
}

.side-count {
  margin-left: auto;
  padding: 0 5px;
  border-radius: var(--radius-pill);
  color: var(--text-3);
  background: var(--bg-hover);
  font-size: 10px;
  font-weight: 500;
}

.side-section-body {
  display: flex;
  flex-direction: column;
  gap: 5px;
  min-width: 0;
}

.side-search {
  width: 100%;
  height: 26px;
  padding: 0 7px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  color: var(--text-1);
  background: var(--bg-app);
  font: inherit;
  font-size: 11px;
}

.side-search:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 0;
}

.side-hint,
.side-error {
  margin: 0;
  padding: 4px 5px;
  font-size: 10.5px;
  line-height: 1.5;
  overflow-wrap: anywhere;
}

.side-hint {
  color: var(--text-3);
}

.side-error {
  border: 1px solid var(--danger-border);
  border-radius: var(--radius-sm);
  color: var(--danger-fg);
  background: var(--danger-tint);
}

.side-list {
  display: flex;
  flex-direction: column;
  gap: 2px;
  overflow-y: auto;
  padding-right: 1px;
}

.topic-list,
.group-list {
  max-height: 176px;
}

.cluster-list {
  max-height: 196px;
}

.cluster-row {
  display: flex;
  align-items: stretch;
  gap: 3px;
  min-width: 0;
  border: 1px solid transparent;
  border-radius: var(--radius-md);
}

.cluster-row:hover {
  background: var(--bg-hover);
}

.cluster-row.active {
  border-color: color-mix(in srgb, var(--accent) 28%, transparent);
  background: var(--accent-tint);
}

.cluster-row-main {
  display: flex;
  align-items: center;
  gap: 7px;
  flex: 1 1 auto;
  min-width: 0;
  padding: 6px 7px;
  border: 0;
  border-radius: var(--radius-md);
  color: var(--text-2);
  background: transparent;
  font: inherit;
  text-align: left;
  cursor: pointer;
}

.cluster-row-text {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.cluster-row-text strong {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text-1);
  font-size: 11.5px;
  font-weight: 600;
}

.cluster-row-text small {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text-3);
  font-size: 9.5px;
}

.cluster-row-action {
  flex: 0 0 auto;
  align-self: center;
  padding: 3px 6px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  color: var(--text-2);
  background: var(--bg-panel);
  font: inherit;
  font-size: 10px;
  cursor: pointer;
}

.cluster-row-action:hover:not(:disabled) {
  color: var(--text-1);
  border-color: var(--border-strong);
  background: var(--bg-hover);
}

.cluster-row-action:disabled {
  opacity: 0.5;
  cursor: wait;
}

.side-item {
  display: flex;
  align-items: center;
  gap: 6px;
  width: 100%;
  min-width: 0;
  padding: 5px 7px;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  color: var(--text-2);
  background: transparent;
  font: inherit;
  font-size: 11px;
  text-align: left;
  cursor: pointer;
}

.side-item:hover {
  color: var(--text-1);
  background: var(--bg-hover);
}

.side-item.active {
  color: var(--accent);
  border-color: color-mix(in srgb, var(--accent) 26%, transparent);
  background: var(--accent-tint);
}

.side-item-label {
  flex: 1 1 auto;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.side-item-meta {
  flex: 0 0 auto;
  max-width: 76px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text-3);
  font-size: 9.5px;
}

.group-item {
  padding-left: 6px;
}

.group-dot {
  width: 6px;
  height: 6px;
  flex: 0 0 auto;
  border-radius: 50%;
  background: var(--text-3);
}

.group-dot.ok {
  background: var(--success);
}

.group-dot.warn {
  background: var(--warning);
}

.group-dot.error {
  background: var(--danger);
}

.side-nav-btn {
  display: flex;
  align-items: center;
  gap: 8px;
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

.side-nav-btn:hover {
  color: var(--text-1);
  background: var(--bg-hover);
}

.side-nav-btn.active {
  color: var(--accent);
  border-color: color-mix(in srgb, var(--accent) 28%, transparent);
  background: var(--accent-tint);
}

.sidebar-footer {
  display: flex;
  flex-direction: column;
  gap: 3px;
  flex: 0 0 auto;
  margin-top: 8px;
  padding-top: 8px;
  border-top: 1px solid var(--border);
}

.side-version {
  display: flex;
  justify-content: space-between;
  gap: 8px;
  padding: 5px 8px 0;
  color: var(--text-3);
  font-size: 9.5px;
}

.workspace {
  flex: 1 1 auto;
  min-width: 0;
  overflow: auto;
  padding: 14px 20px 28px;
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

.workspace-tabs {
  display: flex;
  align-items: center;
  gap: 4px;
  margin: 0 0 12px;
  padding-bottom: 8px;
  border-bottom: 1px solid var(--border);
  overflow-x: auto;
}

.workspace-tab {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  flex: 0 0 auto;
  padding: 6px 10px;
  border: 1px solid transparent;
  border-radius: var(--radius-md);
  color: var(--text-2);
  background: transparent;
  font: inherit;
  font-size: 12px;
  cursor: pointer;
}

.workspace-tab:hover {
  color: var(--text-1);
  background: var(--bg-hover);
}

.workspace-tab.active {
  color: var(--accent);
  border-color: color-mix(in srgb, var(--accent) 28%, transparent);
  background: var(--accent-tint);
  font-weight: 600;
}

.tab-badge {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--success);
}

.topic-tabs {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 5px;
  margin: -2px 0 12px;
}

.topic-tabs-label {
  margin-right: 2px;
  color: var(--text-3);
  font-size: 10.5px;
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

.sidebar-backdrop {
  position: absolute;
  inset: 0;
  z-index: 45;
  background: rgba(4, 5, 12, 0.5);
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
  .sidecar-text {
    display: none;
  }

  .top-status {
    max-width: none;
  }
}

@media (max-width: 900px) {
  .sidebar {
    position: absolute;
    top: 0;
    bottom: 0;
    left: 0;
    z-index: 50;
    width: 286px;
    max-width: 86vw;
    transform: translateX(-102%);
    transition: transform 0.18s ease;
    box-shadow: 18px 0 50px rgba(0, 0, 0, 0.3);
  }

  .sidebar.mobile-open {
    transform: translateX(0);
  }

  .sidebar.sidebar-collapsed {
    width: 286px;
    padding: 10px 9px 8px;
    border-right-width: 1px;
    overflow: visible;
  }

  .topbar-center {
    justify-content: flex-start;
  }

  .top-cluster-select select {
    max-width: 190px;
  }

  .workspace {
    padding: 12px 14px 24px;
  }
}

@media (max-width: 640px) {
  .topbar {
    flex-wrap: wrap;
    gap: 6px;
    padding: 7px 10px;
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
  }

  .top-cluster-select {
    flex: 1 1 auto;
  }

  .top-cluster-select select {
    max-width: none;
  }

  .brand-name {
    font-size: 13px;
  }

  .top-label {
    display: none;
  }

  .consume-pill {
    max-width: 140px;
  }

  .workspace-tabs {
    margin-bottom: 10px;
  }

  .topic-tab {
    max-width: 200px;
  }
}
</style>
