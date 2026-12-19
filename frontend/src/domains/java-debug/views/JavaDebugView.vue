<script setup lang="ts">
/**
 * JavaDebugView：Java 方法调试工作台（顶级路由 /java-debug）。
 *
 * 四模式工作台（localStorage 记忆，默认本地进程）：
 * - attach（默认入口）：本地 JVM 自动发现 → 动态注入 Agent → 类 / Bean / 方法
 *   探测 → 实时调用 + 一键「保存到项目」；零侵入，不要求目标改代码或接 SDK；
 * - saved：项目级 Java 方法资产，支持离线编辑、粘贴签名新建、绑定当前已连接
 *   的本地进程 / Runtime 执行；
 * - remote：远程调试入口（底层 JDWP / 远程 Attach 协议尚未接入，不伪造连接）；
 * - runtime：v1 SDK 嵌入端点工作台，仅作为已接入 SDK 的旧项目高级兼容选项。
 *
 * 四种模式共用同一套三栏工作台骨架（JavaWorkbenchLayout：左方法浏览器 /
 * 中方法调用编辑器 / 右执行结果），顶部只有一条统一连接状态与一个操作组。
 */
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import CustomSelect from '@/components/ui/CustomSelect.vue'
import PageHeader from '@/components/navigation/PageHeader.vue'
import Icon from '@/components/ui/Icon.vue'
import IconButton from '@/components/ui/IconButton.vue'
import StatusBadge from '@/components/ui/StatusBadge.vue'
import { useToast } from '@/composables/useToast'
import { useGoBack } from '@/composables/useGoBack'
import { useLocaleStore } from '@/stores/locale'
import { useWorkspaceStore } from '@/stores/workspace'
import JavaAttachConfirmDialog from '@/domains/java-debug/components/JavaAttachConfirmDialog.vue'
import JavaAttachSidebar from '@/domains/java-debug/components/JavaAttachSidebar.vue'
import JavaClassBrowser from '@/domains/java-debug/components/JavaClassBrowser.vue'
import JavaCreateMethodDialog from '@/domains/java-debug/components/JavaCreateMethodDialog.vue'
import JavaHistoryDrawer from '@/domains/java-debug/components/JavaHistoryDrawer.vue'
import JavaMethodBrowser from '@/domains/java-debug/components/JavaMethodBrowser.vue'
import JavaMethodPanel from '@/domains/java-debug/components/JavaMethodPanel.vue'
import JavaOnboarding from '@/domains/java-debug/components/JavaOnboarding.vue'
import JavaProjectDialog from '@/domains/java-debug/components/JavaProjectDialog.vue'
import JavaRemoteDebugPanel from '@/domains/java-debug/components/JavaRemoteDebugPanel.vue'
import JavaResultPanel from '@/domains/java-debug/components/JavaResultPanel.vue'
import JavaSavedMethodEditor from '@/domains/java-debug/components/JavaSavedMethodEditor.vue'
import JavaSavedTree from '@/domains/java-debug/components/JavaSavedTree.vue'
import JavaSaveTestCaseDialog from '@/domains/java-debug/components/JavaSaveTestCaseDialog.vue'
import JavaSaveToProjectDialog from '@/domains/java-debug/components/JavaSaveToProjectDialog.vue'
import JavaSetupGuide from '@/domains/java-debug/components/JavaSetupGuide.vue'
import JavaWorkbenchLayout from '@/domains/java-debug/components/JavaWorkbenchLayout.vue'
import { savedToMethodInfo, useJavaAssetsStore } from '@/domains/java-debug/stores/javaAssets'
import { useJavaAttachStore } from '@/domains/java-debug/stores/javaAttach'
import { useJavaDebugStore } from '@/domains/java-debug/stores/javaDebug'
import {
  attachErrorHintKey,
  attachErrorTitleKey,
  classifyBlockReason,
} from '@/domains/java-debug/utils/attachError'
import { resolveRuntimeConnection } from '@/domains/java-debug/utils/runtimeConnection'
import { resolveJavaViewMode, type JavaViewMode } from '@/domains/java-debug/utils/viewMode'
import type { MethodRef } from '@/domains/java-debug/utils/methodBrowser'
import { errorText } from '@/utils/errorText'

type ViewMode = JavaViewMode
const MODE_KEY = 'miyo.java.mode'

interface LayoutHandle {
  resetLayout: () => void
  toggleLeft: () => void
  toggleRight: () => void
}
interface SidebarHandle {
  showProcesses: () => void
}

const goBackFrom = useGoBack()
const toast = useToast()
const locale = useLocaleStore()
const t = locale.t
const workspace = useWorkspaceStore()

const assetsStore = useJavaAssetsStore()
const attachStore = useJavaAttachStore()
const runtimeStore = useJavaDebugStore()

const viewMode = ref<ViewMode>(loadMode())

// ---------- 三栏布局（JavaWorkbenchLayout 内部持久化比例与折叠状态） ----------
const layoutRef = ref<LayoutHandle | null>(null)
const sidebarRef = ref<SidebarHandle | null>(null)
const leftCollapsed = ref(false)
const rightCollapsed = ref(false)
const isNarrow = ref(false)

function toggleLeft(): void {
  layoutRef.value?.toggleLeft()
}

function toggleRight(): void {
  layoutRef.value?.toggleRight()
}

function resetLayout(): void {
  layoutRef.value?.resetLayout()
  toast.success(t('java.layoutResetToast'))
}

function loadMode(): ViewMode {
  try {
    return resolveJavaViewMode(localStorage.getItem(MODE_KEY))
  } catch {
    return 'attach'
  }
}

watch(viewMode, (mode) => {
  try {
    localStorage.setItem(MODE_KEY, mode)
  } catch {
    // 静默
  }
  if (mode === 'attach') {
    void attachStore.loadProcesses()
    attachStore.setAutoRefresh(true)
  } else {
    attachStore.setAutoRefresh(false)
    if (mode === 'runtime') {
      void runtimeStore.loadProjects()
    } else if (mode === 'saved') {
      void assetsStore.loadProjects(assetsStore.activeProjectId ?? workspace.project?.id)
    }
  }
})

/** 项目线索：当前 Miyo 项目名 + 已保存方法的类名 → 识别可能属于当前项目的进程。 */
const projectHints = computed(() => {
  const hints: string[] = []
  if (workspace.project?.name) hints.push(workspace.project.name)
  const active = assetsStore.projects.find((p) => p.id === assetsStore.activeProjectId)
  if (active?.name) hints.push(active.name)
  for (const m of assetsStore.methods) {
    if (m.class_name) hints.push(m.class_name)
  }
  return hints
})

watch(
  projectHints,
  (hints) => {
    attachStore.setProjectHints(hints)
  },
  { immediate: true },
)

// ---------------------------------------------------------------------------
// 项目方法工作台（saved）
// ---------------------------------------------------------------------------
const createMethodOpen = ref(false)
const createDefaultFolderId = ref<string | null>(null)
const saveToProjectOpen = ref(false)
const saveToProjectSource = ref<'attach' | 'runtime'>('attach')

const savedTargetReady = computed(
  () => attachStore.attached || runtimeConnected.value,
)

const savedTargetLabel = computed(() => {
  if (attachStore.attached && attachStore.activePid != null) {
    return t('java3.targetReadyAttach', { pid: attachStore.activePid })
  }
  if (runtimeConnected.value && runtimeStore.activeProject) {
    return t('java3.targetReadyRuntime', { name: runtimeStore.activeProject.name })
  }
  return t('java3.targetMissing')
})

const savedActiveMethodInfo = computed(() =>
  assetsStore.activeMethod ? savedToMethodInfo(assetsStore.activeMethod) : null,
)

function openCreateMethod(folderId: string | null): void {
  createDefaultFolderId.value = folderId
  createMethodOpen.value = true
}

async function handleCreateFolder(name: string, parentId: string | null): Promise<void> {
  try {
    await assetsStore.createFolder(name, parentId)
    toast.success(t('java3.folderCreatedToast'))
  } catch (e) {
    toast.error(errorText(e))
  }
}

async function handleRenameFolder(
  folder: import('@/types/miyoApi').JavaFolder,
  name: string,
): Promise<void> {
  try {
    await assetsStore.renameFolder(folder, name)
    toast.success(t('java3.folderRenamedToast'))
  } catch (e) {
    toast.error(errorText(e))
  }
}

async function handleDeleteFolder(
  folder: import('@/types/miyoApi').JavaFolder,
): Promise<void> {
  if (!window.confirm(t('java3.deleteFolderConfirm', { name: folder.name }))) return
  try {
    await assetsStore.deleteFolder(folder.id)
    toast.success(t('java3.deletedFolderToast'))
  } catch (e) {
    toast.error(errorText(e))
  }
}

async function handleMoveFolder(
  folderId: string,
  newParentId: string | null,
  targetIndex?: number,
): Promise<void> {
  try {
    await assetsStore.moveFolder(folderId, newParentId, targetIndex)
  } catch (e) {
    toast.error(t('java3.moveFail'), { message: errorText(e) })
  }
}

async function handleReorderFolders(
  parentId: string | null,
  orderedIds: string[],
): Promise<void> {
  try {
    await assetsStore.reorderFoldersInParent(parentId, orderedIds)
  } catch (e) {
    toast.error(t('java3.moveFail'), { message: errorText(e) })
  }
}

async function handleMoveMethod(
  methodId: string,
  newFolderId: string | null,
  targetIndex?: number,
): Promise<void> {
  try {
    await assetsStore.moveMethod(methodId, newFolderId, targetIndex)
  } catch (e) {
    toast.error(t('java3.moveFail'), { message: errorText(e) })
  }
}

async function handleReorderMethods(
  folderId: string | null,
  orderedIds: string[],
): Promise<void> {
  try {
    await assetsStore.reorderMethodsInFolder(folderId, orderedIds)
  } catch (e) {
    toast.error(t('java3.moveFail'), { message: errorText(e) })
  }
}

async function handleDeleteSavedMethod(
  method: import('@/types/miyoApi').SavedJavaMethod,
): Promise<void> {
  if (!window.confirm(t('java3.deleteMethodConfirm', { name: method.name }))) return
  try {
    await assetsStore.deleteMethod(method.id)
    toast.success(t('java3.deletedMethodToast'))
  } catch (e) {
    toast.error(errorText(e))
  }
}

/** 从方法浏览器的「保存的方法」打开某条配置（切到项目方法工作台并选中）。 */
function openSavedFromBrowser(id: string): void {
  viewMode.value = 'saved'
  assetsStore.selectMethod(id)
}

/** 从方法浏览器的方法行「保存调用配置」：先回填中间调用编辑器，再打开保存弹窗。 */
async function onBrowserSaveMethod(ref: MethodRef): Promise<void> {
  const ok = await attachStore.openMethod(ref)
  if (!ok) {
    toast.warning(t('java4.openFailed'))
    return
  }
  await openSaveToProject('attach')
}

async function handleCreateMethod(payload: {
  folderId: string | null
  name: string
  description: string
  className: string
  methodId: string
  methodName: string
  methodSignature: string
  returnType: string
  returnGeneric: string
  staticMethod: boolean
  params: import('@/types/miyoApi').JavaParamInfo[]
  instanceKind: 'auto' | 'static' | 'bean' | 'new'
  beanName: string | null
}): Promise<void> {
  try {
    const created = await assetsStore.createMethod(payload)
    createMethodOpen.value = false
    toast.success(t('java3.createdMethodToast', { name: created.name }))
  } catch (e) {
    toast.error(errorText(e))
  }
}

async function handleSaveCurrentMethod(): Promise<void> {
  try {
    await assetsStore.saveCurrentMethod()
    toast.success(t('java3.savedToast'))
  } catch (e) {
    toast.error(errorText(e))
  }
}

async function handleRunSavedMethod(): Promise<void> {
  try {
    const resp = await assetsStore.runCurrent({
      pid: attachStore.attached ? attachStore.activePid : null,
      javaProjectId: !attachStore.attached && runtimeConnected.value ? runtimeStore.activeProjectId : null,
      environmentId: workspace.activeEnvId ?? null,
    })
    if (!resp) return
    if (resp.status === 'success') {
      toast.success(t('java.invokeSuccessToast'), {
        message: t('java.invokeSuccessMeta', {
          duration: String(resp.duration_ms ?? 0),
          instance: attachStore.attached ? 'attach' : 'runtime',
        }),
      })
    } else if (resp.status === 'timeout') {
      toast.warning(t('java.invokeTimeoutToast'))
    } else {
      toast.warning(t('java.invokeFailedToast'))
    }
  } catch (e) {
    toast.error(t('java.invokeErrorToast'), { message: errorText(e), duration: 6000 })
  }
}

async function openSaveToProject(source: 'attach' | 'runtime'): Promise<void> {
  saveToProjectSource.value = source
  if (assetsStore.projects.length === 0) {
    await assetsStore.loadProjects(workspace.project?.id)
  }
  saveToProjectOpen.value = true
}

const saveToProjectMethod = computed(() =>
  saveToProjectSource.value === 'attach' ? attachStore.activeMethod : runtimeStore.activeMethod,
)

const saveToProjectArgsJson = computed(() =>
  saveToProjectSource.value === 'attach' ? attachStore.argsJson : runtimeStore.argsJson,
)

async function handleConfirmSaveToProject(payload: {
  projectId: string
  folderId: string | null
  name: string
  includeArgs: boolean
}): Promise<void> {
  const method = saveToProjectMethod.value
  if (!method) return
  try {
    const isAttach = saveToProjectSource.value === 'attach'
    const agentMethod = isAttach
      ? attachStore.agentMethods.find((m) => m.method_id === method.method_id)
      : undefined
    const classItem = isAttach
      ? attachStore.classes.find((c) => c.class_name === method.class_name)
      : undefined
    const defaultArgs = payload.includeArgs
      ? JSON.parse(saveToProjectArgsJson.value || '[]')
      : undefined

    await assetsStore.createMethod({
      projectId: payload.projectId,
      folderId: payload.folderId,
      name: payload.name,
      className: method.class_name,
      methodId: method.method_id,
      methodName: method.method_name,
      methodSignature: method.signature,
      returnType: method.return_type,
      returnGeneric: method.return_generic,
      staticMethod: method.static_method,
      params: method.params,
      paramTypes: agentMethod?.param_types ?? method.params.map((p) => p.type_name),
      instanceKind: isAttach
        ? attachStore.instanceKind
        : method.static_method
          ? 'static'
          : 'auto',
      beanName: classItem?.bean_name ?? null,
      defaultArgs,
      timeoutMs: isAttach ? attachStore.timeoutOverride : runtimeStore.timeoutOverride,
      targetMode: isAttach ? 'attach' : 'runtime',
      targetHint: isAttach
        ? attachStore.activeSession?.handshake.java_version ?? ''
        : runtimeStore.activeProjectId ?? '',
    })
    saveToProjectOpen.value = false
    const projName =
      assetsStore.projects.find((p) => p.id === payload.projectId)?.name ?? ''
    toast.success(t('java3.savedToProjectToast', { project: projName }))
  } catch (e) {
    toast.error(errorText(e))
  }
}

// ---------------------------------------------------------------------------
// attach 工作台
// ---------------------------------------------------------------------------
const attachDialogPid = ref<number | null>(null)
const historyOpenAttach = ref(false)

const attachTarget = computed(
  () => attachStore.processes.find((p) => p.pid === attachDialogPid.value) ?? null,
)

const activeProcessName = computed(() => {
  if (attachStore.activePid == null) return ''
  return (
    attachStore.activeProcess?.display_name ||
    attachStore.activeProcess?.main_class ||
    `PID ${attachStore.activePid}`
  )
})
const attachAgentChip = computed(() =>
  attachStore.activeSession ? `agent ${attachStore.activeSession.agent_version}` : '',
)

/** 当前 Java 项目（顶栏连接区域展示）。 */
const currentProjectLabel = computed(() => {
  if (workspace.project?.name) return workspace.project.name
  const active = assetsStore.projects.find((p) => p.id === assetsStore.activeProjectId)
  return active?.name || t('java2.noProject')
})

/** 是当前连接状态下最值得重试的本地进程。 */
const attachReconnectPid = computed(
  () =>
    attachStore.lastFailedPid ??
    attachStore.lastDisconnectedPid ??
    attachStore.recentConnection?.pid ??
    null,
)

/** Attach 侧的详细错误文本（扫描失败 / 断开 / 连接失败共用一个详情区）。 */
const attachDetailText = computed(() => {
  if (attachStore.lastScanError) return attachStore.lastScanError
  const failure = attachStore.lastDisconnectError ?? attachStore.lastAttachError
  if (!failure) return ''
  const title = t(attachErrorTitleKey(failure.kind))
  return failure.detail ? `${title}：${failure.detail}` : title
})

/**
 * 全局统一连接状态：顶部连接条只消费这一份视图，不再按模式各自拼状态。
 * 底层 attach / runtime store 的语义保持不变，避免破坏既有连接能力。
 */
const connectionView = computed(() =>
  resolveRuntimeConnection({
    mode: viewMode.value,
    attachState: attachStore.connectionState,
    attachPid:
      attachStore.activePid ??
      attachStore.lastFailedPid ??
      attachStore.lastDisconnectedPid ??
      null,
    attachName: activeProcessName.value,
    attachJavaVersion:
      attachStore.activeSession?.handshake.java_version ??
      attachStore.activeProcess?.java_version ??
      '',
    attachPort: attachStore.activeSession?.port ?? null,
    attachDetail: attachDetailText.value,
    runtimeState: runtimeStore.connection.state,
    runtimeConnecting: connecting.value,
    runtimeName: runtimeStore.activeProject?.name ?? '',
    runtimeJavaVersion: runtimeStore.connection.info?.java_version ?? '',
    runtimeVersion: runtimeStore.connection.info?.runtime_version ?? '',
    runtimeDetail: runtimeStore.connection.message || '',
    hasRuntimeProject: !!runtimeStore.activeProject,
    reconnectPid: attachReconnectPid.value,
  }),
)

const connectionDetail = computed(() => {
  const view = connectionView.value
  return view.detailKey ? t(view.detailKey, view.detailParams) : ''
})

/** 统一操作组：刷新 / 重新连接 / 断开连接 / 去连接，全局只出现一次。 */
function refreshConnection(): void {
  if (viewMode.value === 'attach') {
    void attachStore.loadProcesses()
  } else if (viewMode.value === 'runtime') {
    void runtimeStore.loadProjects()
  }
}

function reconnectConnection(): void {
  if (viewMode.value === 'attach') {
    if (attachReconnectPid.value != null) requestAttach(attachReconnectPid.value)
    else showProcesses()
    return
  }
  if (viewMode.value === 'runtime') void connect()
}

function disconnectConnection(): void {
  if (viewMode.value === 'attach') {
    void detachActive()
  } else if (viewMode.value === 'runtime') {
    disconnect()
  }
}

function showProcesses(): void {
  if (leftCollapsed.value) layoutRef.value?.toggleLeft()
  sidebarRef.value?.showProcesses()
}

onMounted(async () => {
  // 本地进程模式（默认）：立刻开始扫描，不等项目资产加载完成
  if (viewMode.value === 'attach') {
    attachStore.setAutoRefresh(true)
    void attachStore.ensureComponents()
    void attachStore.loadProcesses()
  } else if (viewMode.value !== 'runtime') {
    // 项目方法 / 远程调试模式下后台确保 attach 组件检查即可
    void attachStore.ensureComponents()
  }
  await assetsStore.loadProjects(workspace.project?.id)
  if (viewMode.value === 'runtime') {
    await runtimeStore.loadProjects()
    if (runtimeStore.projects.length > 0 && runtimeStore.connection.state !== 'ok') {
      const ok = await runtimeStore.connect()
      if (ok) await runtimeStore.loadClasses()
    }
  }
})

onBeforeUnmount(() => {
  attachStore.setAutoRefresh(false)
})

function requestAttach(pid: number): void {
  attachDialogPid.value = pid
}

async function confirmAttach(): Promise<void> {
  const pid = attachDialogPid.value
  if (pid == null) return
  const ok = await attachStore.attach(pid)
  attachDialogPid.value = null
  if (ok) {
    toast.success(t('java2.attachedToast', { pid }))
  } else {
    const err = attachStore.lastAttachError
    const title = err ? t(attachErrorTitleKey(err.kind)) : t('java2.attachFailedToast')
    const message = err?.detail || (err ? t(attachErrorHintKey(err.kind)) : '')
    toast.error(title, { message, duration: 8000 })
  }
}

async function detachActive(): Promise<void> {
  const pid = attachStore.activePid
  if (pid == null) return
  try {
    await attachStore.detach(pid)
    toast.success(t('java2.detachedToast'))
  } catch (e) {
    toast.error(errorText(e))
  }
}

async function unloadActive(): Promise<void> {
  const pid = attachStore.activePid
  if (pid == null) return
  try {
    await attachStore.unloadAgent(pid)
    toast.success(t('java2.unloadedToast'))
  } catch (e) {
    toast.error(errorText(e))
  }
}

async function manualProbe(pid: number): Promise<void> {
  const info = await attachStore.probeManualPid(pid)
  if (info && info.attachable) {
    requestAttach(pid)
    return
  }
  const err = attachStore.lastAttachError
  if (err) {
    toast.error(t(attachErrorTitleKey(err.kind)), {
      message: err.detail || t(attachErrorHintKey(err.kind)),
      duration: 7000,
    })
    return
  }
  const reason = info?.attach_block_reason ?? t('java2.manualPidNotFound')
  const kind = classifyBlockReason(reason)
  if (kind) {
    toast.error(t(attachErrorTitleKey(kind)), {
      message: t(attachErrorHintKey(kind)),
      duration: 7000,
    })
  } else {
    toast.error(reason)
  }
}

async function attachRun(): Promise<void> {
  try {
    const response = await attachStore.invoke()
    if (!response) return
    if (response.status === 'success') {
      toast.success(t('java.invokeSuccessToast'), {
        message: t('java.invokeSuccessMeta', {
          duration: String(response.duration_ms ?? 0),
          instance: response.instance_kind ?? '',
        }),
      })
    } else if (response.status === 'timeout') {
      toast.warning(t('java.invokeTimeoutToast'))
    } else {
      toast.warning(t('java.invokeFailedToast'))
    }
  } catch (e) {
    toast.error(t('java.invokeErrorToast'), { message: errorText(e), duration: 6000 })
  }
}

async function attachCancel(): Promise<void> {
  try {
    await attachStore.cancelLast()
    toast.success(t('java.cancelSent'))
  } catch (e) {
    toast.error(errorText(e))
  }
}

function agentMethodOf(method: import('@/types/miyoApi').JavaMethodInfo):
  | import('@/types/miyoApi').JavaAgentMethodInfo
  | undefined {
  return attachStore.agentMethods.find((m) => m.method_id === method.method_id)
}

function rerunAttach(record: import('@/types/miyoApi').JavaInvocationRecord): void {
  const method = attachStore.methods.find((m) => m.method_id === record.method_id)
  if (method) {
    attachStore.selectMethod(method)
  }
  attachStore.setArgsJson(JSON.stringify(record.arguments ?? [], null, 2))
  attachStore.editMode = 'json'
  attachStore.lastResponse = null
  attachStore.lastInvokeError = null
  historyOpenAttach.value = false
}

// ---------- 参数配置导入 / 导出（任务四：JSON 文件） ----------
async function exportArgsConfig(): Promise<void> {
  const isAttach = viewMode.value === 'attach'
  const method = isAttach ? attachStore.activeMethod : runtimeStore.activeMethod
  if (!method) return
  const argsText = isAttach ? attachStore.argsJson : runtimeStore.argsJson
  let parsedArgs: unknown = []
  try {
    parsedArgs = JSON.parse(argsText || '[]') as unknown
  } catch {
    parsedArgs = []
  }
  const payload = JSON.stringify(
    {
      method_id: method.method_id,
      class_name: method.class_name,
      method_name: method.method_name,
      signature: method.signature,
      param_types: method.params.map((p) => p.type_name),
      args: parsedArgs,
    },
    null,
    2,
  )
  try {
    const { save } = await import('@tauri-apps/plugin-dialog')
    const path = await save({
      defaultPath: `${method.method_name}-args.json`,
      filters: [{ name: 'JSON', extensions: ['json'] }],
    })
    if (!path) return
    const { useMiyoApi } = await import('@/composables/useMiyoApi')
    await useMiyoApi().writeTextFile(path, payload)
    toast.success(t('java4.exportOk'))
  } catch (e) {
    toast.error(t('java4.exportFailed', { message: errorText(e) }))
  }
}

async function importArgsConfig(): Promise<void> {
  try {
    const { open } = await import('@tauri-apps/plugin-dialog')
    const selected = await open({
      multiple: false,
      filters: [{ name: 'JSON', extensions: ['json'] }],
    })
    const path = Array.isArray(selected) ? selected[0] : selected
    if (!path) return
    const { useMiyoApi } = await import('@/composables/useMiyoApi')
    const text = await useMiyoApi().readTextFile(path)
    const parsed = JSON.parse(text) as unknown
    let rawArgs: unknown[] | null = null
    if (Array.isArray(parsed)) {
      rawArgs = parsed
    } else if (parsed && typeof parsed === 'object') {
      const candidate = (parsed as { args?: unknown }).args
      if (Array.isArray(candidate)) rawArgs = candidate
    }
    if (!rawArgs) {
      toast.warning(t('java4.importInvalid'))
      return
    }
    const formatted = JSON.stringify(rawArgs, null, 2)
    if (viewMode.value === 'attach') {
      attachStore.setArgsJson(formatted)
    } else {
      runtimeStore.argsJson = formatted
    }
    toast.success(t('java4.importOk'))
  } catch (e) {
    toast.error(t('java4.importFailed', { message: errorText(e) }))
  }
}

// ---------------------------------------------------------------------------
// runtime 工作台（v1 原样保留）
// ---------------------------------------------------------------------------
const projectDialogOpen = ref(false)
const editingProject = ref<import('@/types/miyoApi').JavaDebugProject | null>(null)
const projectPreset = ref<{ name?: string; endpoint?: string } | null>(null)
const historyOpen = ref(false)
const connecting = ref(false)
const guideOpen = ref(false)
const saveCaseOpen = ref(false)

const runtimeConnected = computed(() => runtimeStore.connection.state === 'ok')
const needsOnboarding = computed(
  () => viewMode.value === 'runtime' && runtimeStore.projects.length === 0,
)

const projectOptions = computed(() =>
  runtimeStore.projects.map((p) => ({ value: p.id, label: p.name })),
)

const linkedEnvName = computed(() => {
  const envId = runtimeStore.activeProject?.environment_id
  if (!envId) return null
  return workspace.environments.find((e) => e.id === envId)?.name ?? null
})

async function connect(): Promise<void> {
  if (!runtimeStore.activeProject) return
  connecting.value = true
  const ok = await runtimeStore.connect().finally(() => {
    connecting.value = false
  })
  if (ok) {
    toast.success(t('java.connectedToast', { app: runtimeStore.activeProject.name }))
    await runtimeStore.loadClasses()
  } else {
    toast.error(runtimeStore.connection.message || t('java.connFail'))
  }
}

function disconnect(): void {
  runtimeStore.disconnect()
}

function goBack(): void {
  goBackFrom()
}

function openNewProject(): void {
  editingProject.value = null
  projectPreset.value = null
  projectDialogOpen.value = true
}

function openEditProject(): void {
  if (!runtimeStore.activeProject) return
  editingProject.value = runtimeStore.activeProject
  projectDialogOpen.value = true
}

function useCandidate(runtime: import('@/types/miyoApi').JavaDiscoveredRuntime): void {
  editingProject.value = null
  projectPreset.value = {
    endpoint: runtime.endpoint,
    name: runtime.app_name || undefined,
  }
  projectDialogOpen.value = true
}

async function onProjectSaved(project: import('@/types/miyoApi').JavaDebugProject): Promise<void> {
  await runtimeStore.loadProjects()
  runtimeStore.activeProjectId = project.id
  const ok = await runtimeStore.connect()
  if (ok) await runtimeStore.loadClasses()
}

function editSettings(): void {
  openEditProject()
}

async function run(): Promise<void> {
  const response = await runtimeStore.invoke()
  if (response && response.status !== 'success') {
    toast.warning(t('java.invokeFailedToast'))
  }
}

async function cancelRun(): Promise<void> {
  try {
    await runtimeStore.cancelLast()
    toast.success(t('java.cancelSent'))
  } catch (e) {
    toast.error(errorText(e))
  }
}

async function refreshHistory(): Promise<void> {
  await runtimeStore.loadHistory()
}

function rerun(record: import('@/types/miyoApi').JavaInvocationRecord): void {
  runtimeStore.applyFromRecord(record)
  historyOpen.value = false
}

function rerunFromPanel(record: import('@/types/miyoApi').JavaInvocationRecord): void {
  runtimeStore.applyFromRecord(record)
  void runtimeStore.selectClass(record.class_name).then(() => {
    const found = runtimeStore.methods.find((m) => m.method_id === record.method_id)
    if (found) runtimeStore.selectMethod(found)
    runtimeStore.applyFromRecord(record)
  })
}

function pickRecent(methodId: string): void {
  const method = runtimeStore.methods.find((m) => m.method_id === methodId)
  if (method) {
    runtimeStore.selectMethod(method)
    return
  }
  const className = methodId.split('#')[0] ?? ''
  void runtimeStore.selectClass(className).then(() => {
    const found = runtimeStore.methods.find((m) => m.method_id === methodId)
    if (found) runtimeStore.selectMethod(found)
  })
}

async function copyArgs(): Promise<void> {
  try {
    await navigator.clipboard.writeText(runtimeStore.argsJson)
    toast.success(t('java.copied'))
  } catch {
    toast.error(t('java.copyFailed'))
  }
}

function onSaveTemplate(): void {
  runtimeStore.saveArgsTemplate()
  toast.success(t('java.argsTemplateSaved'))
}

function onUseTemplate(): void {
  if (runtimeStore.argsTemplate != null) runtimeStore.argsJson = runtimeStore.argsTemplate
}

// 连接方式顺序：本地 Attach（默认推荐）→ 项目方法 → 远程调试（底层待接入）→ Runtime SDK（兼容）
const modeOptions = computed(() => [
  { value: 'attach', label: t('java2.modeAttach') },
  { value: 'saved', label: t('java3.modeSaved') },
  { value: 'remote', label: t('java2.modeRemote') },
  { value: 'runtime', label: t('java2.modeRuntime') },
])
</script>

<template>
  <div class="jdv">
    <PageHeader :title="t('java.viewTitle')" @back="goBack">
      <!-- 三模式切换：项目方法 / 本地进程 / Runtime (SDK) -->
      <div class="jdv-mode" data-testid="java-mode-switch">
        <button
          v-for="opt in modeOptions"
          :key="opt.value"
          type="button"
          class="jdv-mode-btn"
          :class="{ active: viewMode === opt.value }"
          :data-testid="`java-mode-${opt.value}`"
          @click="viewMode = opt.value as ViewMode"
        >
          {{ opt.label }}
        </button>
      </div>

      <template #actions>
        <IconButton
          v-if="viewMode === 'runtime'"
          name="code"
          :title="t('java.setupGuide')"
          @click="guideOpen = true"
        />
        <IconButton
          v-if="viewMode === 'runtime'"
          name="save"
          :title="t('java.saveCase')"
          :disabled="!runtimeStore.activeMethod"
          @click="saveCaseOpen = true"
        />
        <IconButton
          v-if="viewMode === 'runtime'"
          name="pencil"
          :title="t('java.projectEdit')"
          :disabled="!runtimeStore.activeProject"
          @click="editSettings"
        />
        <IconButton
          v-if="viewMode === 'runtime'"
          name="copy"
          :title="t('java.copyArgs')"
          :disabled="!runtimeStore.activeMethod"
          @click="copyArgs"
        />
        <IconButton
          v-if="viewMode !== 'saved'"
          name="history"
          :title="t('java.historyTitle')"
          :disabled="viewMode === 'runtime' ? !runtimeStore.activeProject : !attachStore.historyProjectId"
          @click="viewMode === 'attach' ? (historyOpenAttach = true) : (historyOpen = true)"
        />
      </template>
    </PageHeader>

    <!-- 顶部连接状态条：统一连接状态 / 目标信息 / 连接入口 / 布局控制 -->
    <div class="jdv-bar" data-testid="java-connection-bar">
      <div class="jdv-bar-main">
        <!-- 模式身份：四种连接模式在同一位置区分，SDK 兼容模式明确降级为高级选项 -->
        <span
          class="jdv-chip method"
          data-testid="java-connection-mode"
          :title="t(connectionView.modeHintKey)"
        >{{ t(connectionView.modeLabelKey) }}</span>
        <span class="jdv-mode-desc" data-testid="java-connection-mode-desc">
          {{ t(connectionView.modeHintKey) }}
        </span>

        <CustomSelect
          v-if="viewMode === 'runtime'"
          :model-value="runtimeStore.activeProjectId ?? ''"
          :options="projectOptions"
          size="sm"
          pop-auto-width
          :placeholder="t('java.projectSelect')"
          data-testid="java-project-select"
          @update:model-value="(v: string | number | null) => (runtimeStore.activeProjectId = v ? String(v) : null)"
        />
        <IconButton
          v-if="viewMode === 'runtime'"
          name="plus"
          :title="t('java.projectNew')"
          @click="openNewProject"
        />

        <span
          v-if="viewMode === 'attach'"
          class="jdv-project"
          data-testid="java-connection-project"
          :title="currentProjectLabel"
        >
          <span class="jdv-project-label">{{ t('java2.connProject') }}</span>
          <span class="jdv-project-name">{{ currentProjectLabel }}</span>
        </span>

        <!-- 全局唯一状态徽章：五类核心状态 + 连接中 / 不支持 / 协议未接入 -->
        <StatusBadge
          :tone="connectionView.tone"
          :label="t(connectionView.labelKey)"
          :dot="connectionView.state === 'connected'"
          data-testid="java-connection-state"
        />
        <span
          v-if="connectionView.target"
          class="jdv-bar-target"
          :title="connectionView.target"
          data-testid="java-connection-target"
        >{{ connectionView.target }}</span>
        <span v-if="savedTargetReady && viewMode === 'saved'" class="jdv-bar-target">{{ savedTargetLabel }}</span>
        <span
          v-if="connectionView.port"
          class="jdv-chip"
          data-testid="java-connection-port"
        >{{ t('java2.procPort') }} {{ connectionView.port }}</span>
        <span
          v-if="viewMode === 'attach' && connectionView.state === 'connected' && attachStore.activePid != null"
          class="jdv-chip"
          :title="attachStore.activeSession?.handshake.java_home"
        >PID {{ attachStore.activePid }}</span>
        <span
          v-if="viewMode === 'attach' && connectionView.state === 'connected' && attachStore.activeSession"
          class="jdv-chip"
        >{{ t('java.chipJava') }} {{ attachStore.activeSession.handshake.java_version }}</span>
        <span
          v-if="viewMode === 'attach' && connectionView.state === 'connected' && attachAgentChip"
          class="jdv-chip"
          :title="`protocol v${attachStore.activeSession?.protocol ?? ''}`"
        >{{ attachAgentChip }}</span>
        <span v-if="linkedEnvName" class="jdv-env">{{ linkedEnvName }}</span>
        <span
          v-if="connectionDetail"
          class="jdv-bar-hint"
          :class="{ danger: connectionView.tone === 'fail' || connectionView.tone === 'warn' }"
          data-testid="java-connection-detail"
        >{{ connectionDetail }}</span>
      </div>

      <!-- 统一操作组：刷新 / 选择进程 / 重连 / 断开；全局只有这一处 -->
      <div class="jdv-bar-actions" data-testid="java-connection-actions">
        <button
          v-if="connectionView.canRefresh"
          type="button"
          class="miyo-btn miyo-btn-sm"
          data-testid="java-connection-refresh"
          :disabled="attachStore.scanning"
          @click="refreshConnection"
        >
          <Icon name="refresh" :size="12" />
          {{ t('java2.connectionRefresh') }}
        </button>
        <button
          v-if="connectionView.canChooseProcess"
          type="button"
          class="miyo-btn miyo-btn-sm"
          data-testid="java-top-choose-process"
          @click="showProcesses"
        >
          {{ t('java2.chooseProcess') }}
        </button>
        <button
          v-if="connectionView.canReconnect"
          type="button"
          class="miyo-btn miyo-btn-sm miyo-btn-primary"
          data-testid="java-connect-btn"
          :disabled="viewMode === 'runtime' && connecting"
          @click="reconnectConnection"
        >
          <Icon name="plug" :size="12" />
          {{ connectionView.state === 'connecting' ? t('java.connecting') : t('java2.connectionReconnect') }}
        </button>
        <button
          v-if="connectionView.canDisconnect"
          type="button"
          class="miyo-btn miyo-btn-sm"
          data-testid="java-top-detach"
          @click="disconnectConnection"
        >
          {{ viewMode === 'attach' ? t('java2.detach') : t('java.disconnect') }}
        </button>
        <button
          v-if="viewMode === 'saved' && connectionView.canGoAttach"
          type="button"
          class="miyo-btn miyo-btn-sm miyo-btn-primary"
          data-testid="java-saved-connect-target"
          @click="viewMode = 'attach'"
        >
          {{ t('java3.connectTargetBtn') }}
        </button>
        <button
          v-if="viewMode === 'attach' && connectionView.state === 'connected'"
          type="button"
          class="miyo-btn miyo-btn-sm"
          data-testid="java-top-unload"
          @click="unloadActive"
        >
          {{ t('java2.unload') }}
        </button>

        <!-- 布局控制：折叠左 / 右侧 + 恢复默认 -->
        <button
          v-if="!isNarrow"
          type="button"
          class="jdv-icon-btn"
          :title="leftCollapsed ? t('java.layoutExpandLeft') : t('java.layoutCollapseLeft')"
          :aria-label="leftCollapsed ? t('java.layoutExpandLeft') : t('java.layoutCollapseLeft')"
          data-testid="java-layout-toggle-left"
          @click="toggleLeft"
        >
          <Icon :name="leftCollapsed ? 'panel-left-open' : 'panel-left-close'" :size="15" />
        </button>
        <button
          v-if="!isNarrow"
          type="button"
          class="jdv-icon-btn"
          :title="rightCollapsed ? t('java.layoutExpandRight') : t('java.layoutCollapseRight')"
          :aria-label="rightCollapsed ? t('java.layoutExpandRight') : t('java.layoutCollapseRight')"
          data-testid="java-layout-toggle-right"
          @click="toggleRight"
        >
          <Icon :name="rightCollapsed ? 'panel-right-open' : 'panel-right-close'" :size="15" />
        </button>
        <button
          type="button"
          class="jdv-icon-btn"
          :title="t('java.layoutReset')"
          :aria-label="t('java.layoutReset')"
          data-testid="java-layout-reset"
          @click="resetLayout"
        >
          <Icon name="rotate-ccw" :size="15" />
        </button>
      </div>
    </div>

    <!-- 项目方法工作台（saved） -->
    <div v-if="viewMode === 'saved'" class="jdv-body" data-testid="java-saved-workbench">
      <JavaWorkbenchLayout
        ref="layoutRef"
        v-model:leftCollapsed="leftCollapsed"
        v-model:rightCollapsed="rightCollapsed"
        :left-label="t('java.layoutLeftTitle')"
        :right-label="t('java.layoutRightTitle')"
        @narrow-change="isNarrow = $event"
      >
        <template #left>
          <JavaMethodBrowser
            initial-section="saved"
            :project-name="currentProjectLabel"
            @open-saved="openSavedFromBrowser"
            @delete-saved="handleDeleteSavedMethod"
            @save-method="onBrowserSaveMethod"
            @go-attach="viewMode = 'attach'"
          >
            <template #saved>
              <JavaSavedTree
                :projects="assetsStore.projects"
                :active-project-id="assetsStore.activeProjectId"
                :folders="assetsStore.folders"
                :methods="assetsStore.methods"
                :active-method-id="assetsStore.activeMethodId"
                :search="assetsStore.search"
                :loading="assetsStore.loading"
                @update:active-project-id="assetsStore.selectProject($event)"
                @update:search="assetsStore.search = $event"
                @select-method="assetsStore.selectMethod($event)"
                @create-folder="handleCreateFolder"
                @rename-folder="handleRenameFolder"
                @delete-folder="handleDeleteFolder"
                @delete-method="handleDeleteSavedMethod"
                @open-create-method="openCreateMethod"
                @move-folder="handleMoveFolder"
                @reorder-folders="handleReorderFolders"
                @move-method="handleMoveMethod"
                @reorder-methods="handleReorderMethods"
                @go-attach="viewMode = 'attach'"
              />
            </template>
          </JavaMethodBrowser>
        </template>
        <template #center>
          <JavaSavedMethodEditor
            :method="assetsStore.activeMethod"
            :folders="assetsStore.folders"
            v-model:name="assetsStore.draftName"
            v-model:description="assetsStore.draftDescription"
            v-model:folder-id="assetsStore.draftFolderId"
            v-model:args-json="assetsStore.draftArgsJson"
            v-model:edit-mode="assetsStore.draftEditMode"
            v-model:instance-kind="assetsStore.draftInstanceKind"
            v-model:new-consent="assetsStore.draftNewConsent"
            v-model:timeout-override="assetsStore.draftTimeoutOverride"
            :dirty="assetsStore.dirty"
            :saving="assetsStore.saving"
            :invoking="assetsStore.invoking"
            :target-ready="savedTargetReady"
            :target-label="savedTargetLabel"
            @save="handleSaveCurrentMethod"
            @run="handleRunSavedMethod"
            @delete="assetsStore.activeMethod && handleDeleteSavedMethod(assetsStore.activeMethod)"
            @go-attach="viewMode = 'attach'"
          />
        </template>
        <template #right>
          <JavaResultPanel
            :response="assetsStore.lastResponse"
            :started-at="assetsStore.lastStartedAt"
            :args-json="assetsStore.draftArgsJson"
            :params="savedActiveMethodInfo?.params ?? []"
            :invoking="assetsStore.invoking"
            :invoke-error="assetsStore.lastInvokeError"
            :history="assetsStore.history.slice(0, 10)"
            @rerun="assetsStore.applyHistoryRecord($event)"
          />
        </template>
      </JavaWorkbenchLayout>
    </div>

    <!-- runtime 首次进入：整页接入向导（v1 流程） -->
    <JavaOnboarding
      v-else-if="needsOnboarding"
      @new-remote="openNewProject"
      @open-guide="guideOpen = true"
      @use-candidate="useCandidate"
    />

    <!-- attach 工作台：左侧方法浏览器（目标 JVM + 类 / 进程 / Bean）| 中间调用编辑器 | 右侧结果 -->
    <div v-else-if="viewMode === 'attach'" class="jdv-body" data-testid="java-attach-workbench">
      <JavaWorkbenchLayout
        ref="layoutRef"
        v-model:leftCollapsed="leftCollapsed"
        v-model:rightCollapsed="rightCollapsed"
        :left-label="t('java.layoutLeftTitle')"
        :right-label="t('java.layoutRightTitle')"
        @narrow-change="isNarrow = $event"
      >
        <template #left>
          <JavaAttachSidebar
            ref="sidebarRef"
            :project-name="currentProjectLabel"
            @attach="requestAttach"
            @manual-pid="manualProbe"
            @open-saved="openSavedFromBrowser"
            @delete-saved="handleDeleteSavedMethod"
            @save-method="onBrowserSaveMethod"
          />
        </template>
        <template #center>
          <JavaMethodPanel
            :class-name="attachStore.activeClassName"
            :methods="attachStore.methods"
            :loading="attachStore.methodsLoading"
            :active-method-id="attachStore.activeMethodId"
            :args-json="attachStore.argsJson"
            :edit-mode="attachStore.editMode"
            :invoking="attachStore.invoking"
            :has-connection="attachStore.attached"
            :has-template="false"
            attach-mode
            can-save-to-project
            :can-instantiate="true"
            :agent-risk-categories="attachStore.activeAgentMethod?.risk_categories ?? []"
            :constructors="attachStore.constructors"
            :param-adapters="attachStore.activeClassMeta?.param_adapters ?? []"
            :invoke-error="attachStore.lastInvokeError"
            :schemas="attachStore.typeSchemas"
            :schema-loading="attachStore.schemaLoading"
            :history-records="attachStore.history"
            :param-templates="attachStore.activeParamTemplates"
            :compatible-templates="attachStore.compatibleParamTemplates"
            :compatible-methods="attachStore.compatibleParamMethods"
            v-model:instance-kind="attachStore.instanceKind"
            v-model:new-consent="attachStore.newConsent"
            v-model:constructor-index="attachStore.constructorIndex"
            v-model:constructor-args-json="attachStore.constructorArgsJson"
            @select-method="attachStore.selectMethod($event, agentMethodOf($event))"
            @update:args-json="attachStore.setArgsJson($event)"
            @update:edit-mode="attachStore.editMode = $event"
            @update:timeout="attachStore.timeoutOverride = $event"
            @request-schema="attachStore.ensureTypeSchema($event)"
            @save-param-template="attachStore.saveParamTemplate($event)"
            @delete-param-template="attachStore.deleteParamTemplate($event)"
            @import-args="importArgsConfig"
            @export-args="exportArgsConfig"
            @save-to-project="openSaveToProject('attach')"
            @run="attachRun"
            @cancel="attachCancel"
          />
        </template>
        <template #right>
          <JavaResultPanel
            :response="attachStore.lastResponse"
            :started-at="attachStore.lastStartedAt"
            :args-json="attachStore.argsJson"
            :params="attachStore.activeMethod?.params ?? []"
            :invoking="attachStore.invoking"
            :history="attachStore.history.slice(0, 10)"
            @rerun="rerunAttach"
          />
        </template>
      </JavaWorkbenchLayout>
    </div>

    <!-- 远程调试：界面入口已完成，底层协议待接入（诚实标注，不伪造连接） -->
    <div v-else-if="viewMode === 'remote'" class="jdv-body" data-testid="java-remote-workbench">
      <JavaRemoteDebugPanel @go-attach="viewMode = 'attach'" @go-runtime="viewMode = 'runtime'" />
    </div>

    <!-- runtime 工作台（v1 原样 + 保存到项目） -->
    <div v-else class="jdv-body" data-testid="java-runtime-workbench">
      <JavaWorkbenchLayout
        ref="layoutRef"
        v-model:leftCollapsed="leftCollapsed"
        v-model:rightCollapsed="rightCollapsed"
        :left-label="t('java.layoutLeftTitle')"
        :right-label="t('java.layoutRightTitle')"
        @narrow-change="isNarrow = $event"
      >
        <template #left>
          <JavaClassBrowser
            :classes="runtimeStore.classes"
            :loading="runtimeStore.classesLoading"
            :connected="runtimeConnected"
            :active-class-name="runtimeStore.activeClassName"
            :search="runtimeStore.classSearch"
            :recent="runtimeStore.recentMethods.filter((r) => r.projectId === runtimeStore.activeProjectId)"
            :is-favorite="runtimeStore.isFavorite"
            @update:search="runtimeStore.classSearch = $event"
            @select="runtimeStore.selectClass($event)"
            @toggle-favorite="runtimeStore.toggleFavorite($event)"
            @pick-recent="pickRecent"
          />
        </template>
        <template #center>
          <JavaMethodPanel
            :class-name="runtimeStore.activeClassName"
            :methods="runtimeStore.methods"
            :loading="runtimeStore.methodsLoading"
            :active-method-id="runtimeStore.activeMethodId"
            :args-json="runtimeStore.argsJson"
            :edit-mode="runtimeStore.editMode"
            :invoking="runtimeStore.invoking"
            :has-connection="runtimeConnected"
            :has-template="!!runtimeStore.argsTemplate"
            can-save-to-project
            @select-method="runtimeStore.selectMethod($event)"
            @update:args-json="runtimeStore.argsJson = $event"
            @update:edit-mode="runtimeStore.editMode = $event"
            @update:timeout="runtimeStore.timeoutOverride = $event"
            @import-args="importArgsConfig"
            @export-args="exportArgsConfig"
            @save-template="onSaveTemplate"
            @use-template="onUseTemplate"
            @save-to-project="openSaveToProject('runtime')"
            @connect="connect"
            @run="run"
            @cancel="cancelRun"
          />
        </template>
        <template #right>
          <JavaResultPanel
            :response="runtimeStore.lastResponse"
            :started-at="runtimeStore.lastStartedAt"
            :args-json="runtimeStore.argsJson"
            :params="runtimeStore.activeMethod?.params ?? []"
            :invoking="runtimeStore.invoking"
            :invoke-error="runtimeStore.lastInvokeError"
            :history="runtimeStore.history.slice(0, 10)"
            @rerun="rerunFromPanel"
          />
        </template>
      </JavaWorkbenchLayout>
    </div>

    <!-- 历史抽屉（attach / runtime 模式） -->
    <JavaHistoryDrawer
      v-if="viewMode === 'runtime'"
      :open="historyOpen"
      :records="runtimeStore.history"
      :loading="runtimeStore.historyLoading"
      @close="historyOpen = false"
      @rerun="rerun"
      @changed="refreshHistory"
    />
    <JavaHistoryDrawer
      v-else-if="viewMode === 'attach'"
      :open="historyOpenAttach"
      :records="attachStore.history"
      :loading="attachStore.historyLoading"
      @close="historyOpenAttach = false"
      @rerun="rerunAttach"
      @changed="attachStore.loadHistory()"
    />

    <JavaAttachConfirmDialog
      :open="attachDialogPid != null"
      :target="attachTarget"
      :busy="attachStore.attachingPid != null"
      @close="attachDialogPid = null"
      @confirm="confirmAttach"
    />

    <JavaProjectDialog
      :open="projectDialogOpen"
      :editing="editingProject"
      :preset="projectPreset"
      @close="projectDialogOpen = false"
      @saved="onProjectSaved"
    />

    <JavaSetupGuide :open="guideOpen" @close="guideOpen = false" />

    <JavaSaveTestCaseDialog
      :open="saveCaseOpen"
      @close="saveCaseOpen = false"
    />

    <JavaCreateMethodDialog
      :open="createMethodOpen"
      :folders="assetsStore.folders"
      :default-folder-id="createDefaultFolderId"
      @close="createMethodOpen = false"
      @create="handleCreateMethod"
    />

    <JavaSaveToProjectDialog
      :open="saveToProjectOpen"
      :projects="assetsStore.projects"
      :default-project-id="assetsStore.activeProjectId"
      :method="saveToProjectMethod"
      :current-args-json="saveToProjectArgsJson"
      @close="saveToProjectOpen = false"
      @confirm="handleConfirmSaveToProject"
    />
  </div>
</template>

<style scoped>
.jdv {
  display: flex;
  flex-direction: column;
  height: 100vh;
  min-height: 0;
}
.jdv-mode {
  display: flex;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  overflow: hidden;
  flex-shrink: 0;
}
.jdv-mode-btn {
  font-size: var(--fs-xxs);
  padding: 3px 10px;
  color: var(--text-2);
  background: transparent;
  border: none;
  cursor: pointer;
  white-space: nowrap;
}
.jdv-mode-btn:hover {
  color: var(--text-1);
  background: var(--bg-hover);
}
.jdv-mode-btn.active {
  background: var(--bg-active);
  color: var(--text-1);
  font-weight: 600;
}

/* 顶部连接状态条 */
.jdv-bar {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
  padding: 6px 12px;
  min-height: 40px;
  border-bottom: 1px solid var(--border);
  background: var(--bg-panel);
  flex-shrink: 0;
}
.jdv-bar-main {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
  flex: 1;
  min-width: 0;
}
.jdv-bar-target {
  font-size: var(--fs-xs);
  font-weight: 600;
  color: var(--text-1);
  font-family: var(--font-mono, monospace);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  max-width: 320px;
}
.jdv-bar-hint {
  font-size: var(--fs-xs);
  color: var(--text-2);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  min-width: 0;
}
.jdv-bar-hint.danger {
  color: var(--danger);
}
.jdv-mode-desc {
  font-size: var(--fs-2xxs);
  color: var(--text-3);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  max-width: 280px;
}
.jdv-bar-actions {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  margin-left: auto;
  flex-shrink: 0;
}
.jdv-icon-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 28px;
  height: 28px;
  border: none;
  border-radius: var(--radius-md);
  background: transparent;
  color: var(--text-2);
  cursor: pointer;
}
.jdv-icon-btn:hover {
  background: var(--bg-hover);
  color: var(--text-1);
}
.jdv-env {
  font-size: var(--fs-xxs);
  padding: 2px 8px;
  border-radius: var(--radius-pill);
  background: var(--bg-hover);
  color: var(--text-2);
  white-space: nowrap;
}
.jdv-chip {
  font-size: var(--fs-xxs);
  padding: 2px 8px;
  border-radius: var(--radius-pill);
  background: var(--bg-hover);
  color: var(--text-2);
  white-space: nowrap;
  max-width: 220px;
  overflow: hidden;
  text-overflow: ellipsis;
  font-family: var(--font-mono, monospace);
}
.jdv-chip.method {
  background: var(--accent-tint);
  color: var(--accent);
  font-family: inherit;
}
.jdv-project {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  min-width: 0;
  max-width: 220px;
  font-size: var(--fs-xxs);
  padding: 2px 8px;
  border-radius: var(--radius-pill);
  background: var(--bg-hover);
  color: var(--text-2);
}
.jdv-project-label {
  color: var(--text-3);
  flex-shrink: 0;
}
.jdv-project-name {
  color: var(--text-1);
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.jdv-attach-error {
  display: inline-flex;
  align-items: flex-start;
  gap: 6px;
  min-width: 0;
  max-width: 520px;
  padding: 4px 8px;
  border-radius: var(--radius-sm);
  background: var(--danger-tint);
  color: var(--danger);
}
.jdv-attach-error-text {
  display: flex;
  flex-direction: column;
  gap: 1px;
  min-width: 0;
}
.jdv-attach-error-title {
  font-size: var(--fs-xxs);
  font-weight: 600;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.jdv-attach-error-hint {
  font-size: var(--fs-2xxs);
  color: var(--text-2);
  line-height: 1.4;
  overflow: hidden;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
}
.jdv-conn-error {
  font-size: var(--fs-xxs);
  color: var(--danger);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  max-width: 320px;
}
.jdv-body {
  flex: 1;
  min-height: 0;
  display: flex;
}
</style>
