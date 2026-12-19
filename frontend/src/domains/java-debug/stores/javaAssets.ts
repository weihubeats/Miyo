/**
 * javaAssets store：项目级 Java 方法资产（目录树 + 已保存方法 CRUD + 目标执行）。
 *
 * 与实时探测 store（javaAttach / javaDebug）解耦：
 * - 方法定义（class_name / method_id / params / default_args / instance_kind）
 *   持久化到 Miyo `Project` 维度，不与易失的 PID 绑定；
 * - 执行时再按需绑定当前活跃的 Attach 会话（pid）或 Runtime 项目。
 */
import { computed, ref } from 'vue'
import { defineStore } from 'pinia'
import { useMiyoApi } from '@/composables/useMiyoApi'
import { errorText } from '@/utils/errorText'
import { defaultArgFor, mergeArgs } from '@/domains/java-debug/utils/argsSkeleton'
import { planCrossGroupMove, planSameGroupMove, wouldCreateCycle } from '@/stores/treeOps'
import type {
  JavaFolder,
  JavaFolderOrderPatch,
  JavaInvocationRecord,
  JavaInvokeResponse,
  JavaMethodInfo,
  JavaMethodOrderPatch,
  JavaParamInfo,
  Project,
  SavedJavaMethod,
} from '@/types/miyoApi.d'

function sortByOrder<T extends { sort_order: number; created_at: string }>(items: T[]): T[] {
  return [...items].sort(
    (a, b) => a.sort_order - b.sort_order || a.created_at.localeCompare(b.created_at),
  )
}

const PROJECT_KEY = 'miyo.javaAssets.projectId'

function loadPersistedProjectId(): string | null {
  try {
    return localStorage.getItem(PROJECT_KEY) || null
  } catch {
    return null
  }
}

function persistProjectId(id: string | null): void {
  try {
    if (id) localStorage.setItem(PROJECT_KEY, id)
    else localStorage.removeItem(PROJECT_KEY)
  } catch {
    // localStorage 不可用：静默降级
  }
}

/** SavedJavaMethod → v1 JavaMethodInfo 形状（供复用 JavaResultPanel 脱敏等）。 */
export function savedToMethodInfo(m: SavedJavaMethod): JavaMethodInfo {
  return {
    method_id: m.method_id,
    class_name: m.class_name,
    method_name: m.method_name,
    signature: m.method_signature,
    return_type: m.return_type,
    return_generic: m.return_generic,
    params: m.params,
    static_method: m.static_method,
    visibility: 'public',
    overloaded: false,
    declaring_class: m.class_name,
  }
}

export const useJavaAssetsStore = defineStore('javaAssets', () => {
  const api = useMiyoApi()

  // ---------- 项目与资产树 ----------
  const projects = ref<Project[]>([])
  const activeProjectId = ref<string | null>(loadPersistedProjectId())
  const folders = ref<JavaFolder[]>([])
  const methods = ref<SavedJavaMethod[]>([])
  const search = ref('')
  const loading = ref(false)
  const activeMethodId = ref<string | null>(null)

  const activeProject = computed(
    () => projects.value.find((p) => p.id === activeProjectId.value) ?? null,
  )
  const activeMethod = computed(
    () => methods.value.find((m) => m.id === activeMethodId.value) ?? null,
  )

  // ---------- 编辑草稿 ----------
  const draftName = ref('')
  const draftDescription = ref('')
  const draftFolderId = ref<string | null>(null)
  const draftArgsJson = ref('[]')
  const draftEditMode = ref<'form' | 'json'>('form')
  const draftInstanceKind = ref<'auto' | 'static' | 'bean' | 'new'>('auto')
  const draftNewConsent = ref(false)
  const draftTimeoutOverride = ref<number | null>(null)
  const saving = ref(false)

  const dirty = computed(() => {
    const m = activeMethod.value
    if (!m) return false
    if (draftName.value.trim() !== m.name) return true
    if (draftDescription.value.trim() !== m.description) return true
    if ((draftFolderId.value ?? null) !== (m.folder_id ?? null)) return true
    if (draftInstanceKind.value !== m.instance_kind) return true
    if ((draftTimeoutOverride.value ?? null) !== (m.timeout_ms ?? null)) return true
    try {
      const a = JSON.stringify(JSON.parse(draftArgsJson.value || '[]'))
      const b = JSON.stringify(Array.isArray(m.default_args) ? m.default_args : [])
      if (a !== b) return true
    } catch {
      return true
    }
    return false
  })

  /** 未保存草稿表（methodId → 草稿快照）：切换已保存方法时不丢失编辑内容。 */
  interface MethodDraft {
    name: string
    description: string
    folderId: string | null
    argsJson: string
    editMode: 'form' | 'json'
    instanceKind: 'auto' | 'static' | 'bean' | 'new'
    newConsent: boolean
    timeoutOverride: number | null
  }
  const drafts = new Map<string, MethodDraft>()

  function takeDraftSnapshot(): MethodDraft {
    return {
      name: draftName.value,
      description: draftDescription.value,
      folderId: draftFolderId.value,
      argsJson: draftArgsJson.value,
      editMode: draftEditMode.value,
      instanceKind: draftInstanceKind.value,
      newConsent: draftNewConsent.value,
      timeoutOverride: draftTimeoutOverride.value,
    }
  }

  function applyDraftSnapshot(d: MethodDraft): void {
    draftName.value = d.name
    draftDescription.value = d.description
    draftFolderId.value = d.folderId
    draftArgsJson.value = d.argsJson
    draftEditMode.value = d.editMode
    draftInstanceKind.value = d.instanceKind
    draftNewConsent.value = d.newConsent
    draftTimeoutOverride.value = d.timeoutOverride
  }

  function syncDraftFromActive(): void {
    const m = activeMethod.value
    if (!m) {
      draftName.value = ''
      draftDescription.value = ''
      draftFolderId.value = null
      draftArgsJson.value = '[]'
      draftEditMode.value = 'form'
      draftInstanceKind.value = 'auto'
      draftNewConsent.value = false
      draftTimeoutOverride.value = null
      return
    }
    draftName.value = m.name
    draftDescription.value = m.description
    draftFolderId.value = m.folder_id ?? null
    const skeleton = m.params.map((p) => defaultArgFor(p.type_name, p.generic_type))
    const prev = Array.isArray(m.default_args) ? m.default_args : null
    const merged = mergeArgs(prev, skeleton)
    draftArgsJson.value = JSON.stringify(merged, null, 2)
    draftEditMode.value = 'form'
    draftInstanceKind.value = m.instance_kind ?? 'auto'
    draftNewConsent.value = false
    draftTimeoutOverride.value = m.timeout_ms ?? null
  }

  // ---------- 执行与方法历史 ----------
  const invoking = ref(false)
  const lastResponse = ref<JavaInvokeResponse | null>(null)
  /** 链路层调用错误（参数错误 / 连接断开等；结果面板据此归类七状态）。 */
  const lastInvokeError = ref<string | null>(null)
  const lastStartedAt = ref<number | null>(null)
  const history = ref<JavaInvocationRecord[]>([])
  const historyLoading = ref(false)

  async function loadProjects(preferredId?: string | null): Promise<void> {
    const list = await api.getProjects()
    projects.value = list
    const candidates = [preferredId, activeProjectId.value].filter(
      (v): v is string => !!v && list.some((p) => p.id === v),
    )
    const nextId = candidates[0] ?? list[0]?.id ?? null
    activeProjectId.value = nextId
    persistProjectId(nextId)
    if (nextId) {
      await loadAssets()
    } else {
      folders.value = []
      methods.value = []
      activeMethodId.value = null
      syncDraftFromActive()
    }
  }

  async function selectProject(projectId: string | null): Promise<void> {
    activeProjectId.value = projectId
    persistProjectId(projectId)
    activeMethodId.value = null
    lastResponse.value = null
    history.value = []
    syncDraftFromActive()
    if (projectId) await loadAssets()
    else {
      folders.value = []
      methods.value = []
    }
  }

  async function loadAssets(): Promise<void> {
    const pid = activeProjectId.value
    if (!pid) return
    loading.value = true
    try {
      const [fList, mList] = await Promise.all([
        api.listJavaFolders(pid),
        api.listSavedJavaMethods(pid),
      ])
      folders.value = sortByOrder(fList)
      methods.value = sortByOrder(mList)
      if (activeMethodId.value && !mList.some((m) => m.id === activeMethodId.value)) {
        drafts.delete(activeMethodId.value)
        activeMethodId.value = null
        syncDraftFromActive()
      }
    } finally {
      loading.value = false
    }
  }

  async function createFolder(name: string, parentId: string | null = null): Promise<JavaFolder | null> {
    const pid = activeProjectId.value
    const trimmed = name.trim()
    if (!pid || !trimmed) return null
    const now = new Date().toISOString()
    const siblingMax = folders.value
      .filter((f) => (f.parent_id ?? null) === parentId)
      .reduce((acc, f) => Math.max(acc, f.sort_order), -1)
    const saved = await api.saveJavaFolder({
      id: crypto.randomUUID(),
      project_id: pid,
      parent_id: parentId,
      name: trimmed,
      sort_order: siblingMax + 1,
      created_at: now,
      updated_at: now,
    })
    folders.value = sortByOrder([...folders.value, saved])
    return saved
  }

  async function renameFolder(folder: JavaFolder, name: string): Promise<JavaFolder> {
    const saved = await api.saveJavaFolder({
      ...folder,
      name: name.trim(),
      updated_at: new Date().toISOString(),
    })
    folders.value = folders.value.map((f) => (f.id === saved.id ? saved : f))
    return saved
  }

  async function deleteFolder(id: string): Promise<void> {
    await api.deleteJavaFolder(id)
    await loadAssets()
  }

  async function moveFolder(
    folderId: string,
    newParentId: string | null,
    targetIndex?: number,
  ): Promise<void> {
    const pid = activeProjectId.value
    const moved = folders.value.find((f) => f.id === folderId)
    if (!pid || !moved) return
    const normalizedFolders = folders.value.map((f) => ({
      id: f.id,
      parent_id: f.parent_id ?? null,
    }))
    if (wouldCreateCycle(normalizedFolders, folderId, newParentId)) return

    const oldParentId = moved.parent_id ?? null
    const oldGroup = sortByOrder(folders.value.filter((f) => (f.parent_id ?? null) === oldParentId))
    const newGroup = sortByOrder(folders.value.filter((f) => (f.parent_id ?? null) === newParentId))
    const insertIdx = targetIndex ?? (oldParentId === newParentId ? oldGroup.length - 1 : newGroup.length)

    const changed =
      oldParentId === newParentId
        ? planSameGroupMove(oldGroup, folderId, insertIdx)
        : planCrossGroupMove(oldGroup, newGroup, folderId, insertIdx)

    const patches: JavaFolderOrderPatch[] = []
    for (const [id, order] of changed) {
      patches.push({
        id,
        parent_id: id === folderId ? newParentId : (folders.value.find((x) => x.id === id)?.parent_id ?? null),
        sort_order: order,
      })
    }
    if (!patches.length) return

    folders.value = sortByOrder(
      folders.value.map((f) => {
        if (f.id === folderId) {
          return { ...f, parent_id: newParentId, sort_order: changed.get(f.id) ?? f.sort_order }
        }
        const order = changed.get(f.id)
        return order !== undefined ? { ...f, sort_order: order } : f
      }),
    )
    try {
      await api.applyJavaTreeOrder(pid, patches, [])
    } catch (err) {
      await loadAssets()
      throw err
    }
  }

  async function reorderFoldersInParent(
    parentId: string | null,
    orderedIds: string[],
  ): Promise<void> {
    const pid = activeProjectId.value
    if (!pid) return
    const members = orderedIds.filter((id) => {
      const f = folders.value.find((x) => x.id === id)
      return !!f && (f.parent_id ?? null) === parentId
    })
    const patches: JavaFolderOrderPatch[] = []
    members.forEach((id, index) => {
      const f = folders.value.find((x) => x.id === id)
      if (!f || f.sort_order === index) return
      patches.push({ id, parent_id: parentId, sort_order: index })
    })
    if (!patches.length) return
    const orderById = new Map(patches.map((p) => [p.id, p.sort_order]))
    folders.value = sortByOrder(
      folders.value.map((f) => {
        const order = orderById.get(f.id)
        return order !== undefined ? { ...f, sort_order: order } : f
      }),
    )
    try {
      await api.applyJavaTreeOrder(pid, patches, [])
    } catch (err) {
      await loadAssets()
      throw err
    }
  }

  async function moveMethod(
    methodId: string,
    newFolderId: string | null,
    targetIndex?: number,
  ): Promise<void> {
    const pid = activeProjectId.value
    const moved = methods.value.find((m) => m.id === methodId)
    if (!pid || !moved) return

    const oldFolderId = moved.folder_id ?? null
    const oldGroup = sortByOrder(methods.value.filter((m) => (m.folder_id ?? null) === oldFolderId))
    const newGroup = sortByOrder(methods.value.filter((m) => (m.folder_id ?? null) === newFolderId))
    const insertIdx = targetIndex ?? (oldFolderId === newFolderId ? oldGroup.length - 1 : newGroup.length)

    const changed =
      oldFolderId === newFolderId
        ? planSameGroupMove(oldGroup, methodId, insertIdx)
        : planCrossGroupMove(oldGroup, newGroup, methodId, insertIdx)

    const patches: JavaMethodOrderPatch[] = []
    for (const [id, order] of changed) {
      patches.push({
        id,
        folder_id: id === methodId ? newFolderId : (methods.value.find((x) => x.id === id)?.folder_id ?? null),
        sort_order: order,
      })
    }
    if (!patches.length && oldFolderId === newFolderId) return

    methods.value = sortByOrder(
      methods.value.map((m) => {
        if (m.id === methodId) {
          return { ...m, folder_id: newFolderId, sort_order: changed.get(m.id) ?? m.sort_order }
        }
        const order = changed.get(m.id)
        return order !== undefined ? { ...m, sort_order: order } : m
      }),
    )
    // 同步当前打开方法草稿中的 folderId，避免之后点保存把归属目录改回旧值
    if (activeMethodId.value === methodId) {
      draftFolderId.value = newFolderId
    }
    try {
      await api.applyJavaTreeOrder(pid, [], patches)
    } catch (err) {
      await loadAssets()
      throw err
    }
  }

  async function reorderMethodsInFolder(
    folderId: string | null,
    orderedIds: string[],
  ): Promise<void> {
    const pid = activeProjectId.value
    if (!pid) return
    const members = orderedIds.filter((id) => {
      const m = methods.value.find((x) => x.id === id)
      return !!m && (m.folder_id ?? null) === folderId
    })
    const patches: JavaMethodOrderPatch[] = []
    members.forEach((id, index) => {
      const m = methods.value.find((x) => x.id === id)
      if (!m || m.sort_order === index) return
      patches.push({ id, folder_id: folderId, sort_order: index })
    })
    if (!patches.length) return
    const orderById = new Map(patches.map((p) => [p.id, p.sort_order]))
    methods.value = sortByOrder(
      methods.value.map((m) => {
        const order = orderById.get(m.id)
        return order !== undefined ? { ...m, sort_order: order } : m
      }),
    )
    try {
      await api.applyJavaTreeOrder(pid, [], patches)
    } catch (err) {
      await loadAssets()
      throw err
    }
  }

  function selectMethod(id: string | null): void {
    const prevId = activeMethodId.value
    if (prevId === id) return
    if (prevId && dirty.value) {
      drafts.set(prevId, takeDraftSnapshot())
    }
    activeMethodId.value = id
    lastResponse.value = null
    const draft = id ? drafts.get(id) : undefined
    if (draft) applyDraftSnapshot(draft)
    else syncDraftFromActive()
    if (id) void loadMethodHistory(id)
    else history.value = []
  }

  async function loadMethodHistory(savedMethodId = activeMethodId.value): Promise<void> {
    if (!savedMethodId) {
      history.value = []
      return
    }
    historyLoading.value = true
    try {
      history.value = await api.listSavedJavaMethodHistory(savedMethodId, 50)
    } catch {
      history.value = []
    } finally {
      historyLoading.value = false
    }
  }

  async function saveCurrentMethod(): Promise<SavedJavaMethod | null> {
    const current = activeMethod.value
    if (!current) return null
    let parsedArgs: unknown = []
    try {
      parsedArgs = JSON.parse(draftArgsJson.value || '[]')
    } catch {
      throw new Error('Arguments must be valid JSON')
    }
    saving.value = true
    try {
      const updated = await api.saveSavedJavaMethod({
        ...current,
        name: draftName.value.trim() || current.name,
        description: draftDescription.value.trim(),
        folder_id: draftFolderId.value,
        default_args: parsedArgs,
        instance_kind: draftInstanceKind.value,
        timeout_ms: draftTimeoutOverride.value,
        updated_at: new Date().toISOString(),
      })
      methods.value = sortByOrder(methods.value.map((m) => (m.id === updated.id ? updated : m)))
      drafts.delete(updated.id)
      syncDraftFromActive()
      return updated
    } finally {
      saving.value = false
    }
  }

  async function createMethod(input: {
    projectId?: string
    folderId?: string | null
    name: string
    description?: string
    className: string
    methodId: string
    methodName: string
    methodSignature: string
    returnType: string
    returnGeneric?: string
    staticMethod: boolean
    params: JavaParamInfo[]
    paramTypes?: string[]
    instanceKind?: 'auto' | 'static' | 'bean' | 'new'
    beanName?: string | null
    defaultArgs?: unknown
    timeoutMs?: number | null
    targetMode?: 'attach' | 'runtime'
    targetHint?: string
  }): Promise<SavedJavaMethod> {
    const pid = input.projectId ?? activeProjectId.value
    if (!pid) throw new Error('Project is required')
    const now = new Date().toISOString()
    const paramTypes = input.paramTypes ?? input.params.map((p) => p.type_name)
    const skeleton = input.params.map((p) => defaultArgFor(p.type_name, p.generic_type))
    const defaultArgs = input.defaultArgs !== undefined ? input.defaultArgs : skeleton
    const targetFolderId = input.folderId ?? null
    const siblingMax = methods.value
      .filter((m) => (m.folder_id ?? null) === targetFolderId)
      .reduce((acc, m) => Math.max(acc, m.sort_order), -1)
    const model: SavedJavaMethod = {
      id: crypto.randomUUID(),
      project_id: pid,
      folder_id: targetFolderId,
      name: input.name.trim(),
      description: (input.description ?? '').trim(),
      sort_order: siblingMax + 1,
      class_name: input.className.trim(),
      method_id: input.methodId.trim(),
      method_name: input.methodName.trim(),
      method_signature: input.methodSignature.trim(),
      return_type: input.returnType.trim() || 'void',
      return_generic: (input.returnGeneric ?? '').trim(),
      static_method: input.staticMethod,
      params: input.params,
      param_types: paramTypes,
      instance_kind: input.instanceKind ?? (input.staticMethod ? 'static' : 'auto'),
      bean_name: input.beanName ?? null,
      default_args: defaultArgs,
      timeout_ms: input.timeoutMs ?? null,
      target_mode: input.targetMode ?? 'attach',
      target_hint: input.targetHint ?? '',
      last_run_status: null,
      last_run_at: null,
      created_at: now,
      updated_at: now,
    }
    const saved = await api.saveSavedJavaMethod(model)
    if (pid !== activeProjectId.value) {
      await selectProject(pid)
    } else {
      methods.value = sortByOrder([...methods.value, saved])
    }
    selectMethod(saved.id)
    return saved
  }

  async function deleteMethod(id: string): Promise<void> {
    await api.deleteSavedJavaMethod(id)
    methods.value = methods.value.filter((m) => m.id !== id)
    drafts.delete(id)
    if (activeMethodId.value === id) {
      activeMethodId.value = null
      lastResponse.value = null
      history.value = []
      syncDraftFromActive()
    }
  }

  async function runCurrent(opts: {
    pid?: number | null
    javaProjectId?: string | null
    environmentId?: string | null
  } = {}): Promise<JavaInvokeResponse | null> {
    const m = activeMethod.value
    if (!m) return null
    // saved 工作台同样兜住双击 / 快捷键重复执行，避免同一保存方法并发落两条历史。
    if (invoking.value) return null
    let argsPayload: unknown = []
    try {
      argsPayload = JSON.parse(draftArgsJson.value || '[]')
    } catch {
      throw new Error('Arguments must be valid JSON')
    }
    invoking.value = true
    lastStartedAt.value = Date.now()
    lastInvokeError.value = null
    try {
      const response = await api.runSavedJavaMethod(m.id, {
        pid: opts.pid ?? null,
        javaProjectId: opts.javaProjectId ?? null,
        arguments: argsPayload,
        instanceKind: draftInstanceKind.value,
        newConsent: draftInstanceKind.value === 'new' ? draftNewConsent.value : undefined,
        timeoutMs: draftTimeoutOverride.value ?? undefined,
        environmentId: opts.environmentId ?? null,
      })
      lastResponse.value = response
      const now = new Date().toISOString()
      methods.value = methods.value.map((item) =>
        item.id === m.id
          ? { ...item, last_run_status: response.status, last_run_at: now }
          : item,
      )
      void loadMethodHistory(m.id)
      return response
    } catch (e) {
      lastInvokeError.value = errorText(e)
      throw e
    } finally {
      invoking.value = false
    }
  }

  function applyHistoryRecord(record: JavaInvocationRecord): void {
    draftArgsJson.value = JSON.stringify(record.arguments ?? [], null, 2)
  }

  return {
    projects,
    activeProjectId,
    activeProject,
    folders,
    methods,
    search,
    loading,
    activeMethodId,
    activeMethod,
    draftName,
    draftDescription,
    draftFolderId,
    draftArgsJson,
    draftEditMode,
    draftInstanceKind,
    draftNewConsent,
    draftTimeoutOverride,
    dirty,
    saving,
    invoking,
    lastResponse,
    lastInvokeError,
    lastStartedAt,
    history,
    historyLoading,
    loadProjects,
    selectProject,
    loadAssets,
    createFolder,
    renameFolder,
    deleteFolder,
    moveFolder,
    reorderFoldersInParent,
    moveMethod,
    reorderMethodsInFolder,
    selectMethod,
    loadMethodHistory,
    saveCurrentMethod,
    createMethod,
    deleteMethod,
    runCurrent,
    applyHistoryRecord,
  }
})
