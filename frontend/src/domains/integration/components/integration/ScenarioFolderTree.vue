<script setup lang="ts">
/**
 * ScenarioFolderTree：集成测试业务目录树（对标 EndpointTree 交互与视觉）。
 *
 * - 递归子树（ScenarioFolderNode）：每层独立的 SortableJS 文件夹列表与场景列表，
 *   支持同级拖拽排序、跨目录拖拽移动，以及拖到目录标题上直接归属 / 420ms 悬停自动展开；
 * - 视觉对齐 EndpointTree：30px 行高、`--post` 文件夹图标、旋转展开箭头、`.sft-children`
 *   缩进引导线、hover 显现「⋯」动作按钮 + 右键菜单、Sortable ghost/chosen/dragging 浮层样式；
 * - 兼容外部 HTML5 拖拽（ScenarioLibrary 右侧场景行拖入左侧目录树）；
 * - 行内新建 / 重命名（Enter 提交 / Esc 取消 / 失焦提交）。
 */
import { computed, inject, onBeforeUnmount, provide, reactive, ref, watch } from 'vue'
import Sortable from 'sortablejs'
import { useLocaleStore } from '@/stores/locale'
import Icon from '@/components/ui/Icon.vue'
import IconButton from '@/components/ui/IconButton.vue'
import Menu, { type MenuItem } from '@/components/ui/Menu.vue'
import {
  bindDragGuards,
  beginDragCursor,
  endDragCursor,
  REORDER_ANIMATION_MS,
  REORDER_EASING,
} from '@/utils/sortable'
import type { FolderTreeNode } from '@/domains/integration/utils/folderTree'
import type { ScenarioFolder, ScenarioLibraryItem } from '@/types/miyoApi'
import ScenarioFolderNode, {
  SCENARIO_TREE_CTX,
  type ScenarioEditState,
  type ScenarioTreeDndState,
} from '@/domains/integration/components/integration/ScenarioFolderNode.vue'

/** 拖拽负载（父级 provide：kind 区分目录 / 场景，ids 为场景多选）。 */
export interface ScenarioDragState {
  kind: 'scenario' | 'folder' | null
  ids: string[]
}

/** 「未分类」分组的展开键（父级 expandedFolders 直接容纳）。 */
const UNCATEGORIZED_KEY = 'uncategorized'

const props = withDefaults(
  defineProps<{
    nodes: FolderTreeNode[]
    /** 项目内全部场景（树内按 folder_id 分组挂叶子；用全量而非筛选结果，树是导航）。 */
    scenarios?: ScenarioLibraryItem[]
    /** null = 全部场景；'' = 未分类；其余 = 目录 id。 */
    selectedId: string | null
    expanded: string[]
    totalCount: number
    uncategorized: number
    /** 当前筛选结果数（「全部场景」行右侧展示）。 */
    filteredCount: number
    /** 编辑态：当前正在编辑的场景（对应叶子高亮；列表态为 null）。 */
    activeScenarioId?: string | null
    /** 是否挂场景叶子：编辑态 true（树是唯一场景导航）；列表态 false。 */
    showLeaves?: boolean
    canMoveFolder: (folderId: string, parentId: string | null) => boolean
  }>(),
  {
    scenarios: () => [],
    showLeaves: false,
  },
)

const emit = defineEmits<{
  select: [id: string | null]
  toggle: [id: string]
  /** 打开场景（点击树内场景叶子）。 */
  openScenario: [id: string]
  /** 收藏/取消收藏场景。 */
  favoriteScenario: [s: ScenarioLibraryItem]
  /** 复制场景。 */
  duplicateScenario: [s: ScenarioLibraryItem]
  /** 重命名场景（树内行内编辑提交）。 */
  renameScenario: [s: ScenarioLibraryItem, name: string]
  /** 删除场景（树叶子菜单触发，由宿主确认后删除）。 */
  deleteScenario: [s: ScenarioLibraryItem]
  /** 在指定目录下新建场景（null = 未分类/根目录）。 */
  createScenario: [folderId: string | null]
  /** 行内新建提交（名称已 trim 且非空）。 */
  createConfirm: [parentId: string | null, name: string]
  /** 行内重命名提交。 */
  renameConfirm: [folder: ScenarioFolder, name: string]
  remove: [folder: ScenarioFolder]
  run: [folderId: string]
  moveFolder: [id: string, parentId: string | null, orderedIds?: string[]]
  reorderFolders: [parentId: string | null, orderedIds: string[]]
  moveScenario: [id: string, folderId: string | null, orderedIds?: string[]]
  reorderScenarios: [folderId: string | null, orderedIds: string[]]
  dropScenarios: [folderId: string | null]
}>()

const t = useLocaleStore().t
const externalDrag = inject<ScenarioDragState>('scenarioDrag', { kind: null, ids: [] })

const openSet = computed(() => new Set(props.expanded))

const folderParentMap = computed(() => {
  const map = new Map<string, string | null>()
  const walk = (list: FolderTreeNode[], parentId: string | null) => {
    for (const n of list) {
      map.set(n.folder.id, parentId)
      walk(n.children, n.folder.id)
    }
  }
  walk(props.nodes, null)
  return map
})

const scenariosByFolder = computed(() => {
  const map = new Map<string | null, ScenarioLibraryItem[]>()
  for (const s of props.scenarios) {
    const key = s.folder_id ?? null
    const list = map.get(key)
    if (list) list.push(s)
    else map.set(key, [s])
  }
  return map
})

const uncategorizedScenarios = computed(() => scenariosByFolder.value.get(null) ?? [])

/** 惰性挂载记录：首次展开前不挂载子树，展开过即保持以保留内部状态。 */
const mountedEver = new Set<string>()
function ensureMounted(id: string): boolean {
  if (openSet.value.has(id)) {
    mountedEver.add(id)
    return true
  }
  return mountedEver.has(id)
}

function expandFolder(id: string): void {
  if (!openSet.value.has(id)) {
    emit('toggle', id)
  }
}

function toggleFolder(id: string): void {
  emit('toggle', id)
}

function onFolderRowClick(folderId: string): void {
  emit('select', folderId)
  emit('toggle', folderId)
}

function openScenario(id: string): void {
  emit('openScenario', id)
}

function runFolder(folderId: string): void {
  emit('run', folderId)
}

function removeFolder(folder: ScenarioFolder): void {
  emit('remove', folder)
}

function leafStatusClass(s: ScenarioLibraryItem): string {
  if (!s.last_run) return 'none'
  if (s.last_run.fail_count > 0) return 'fail'
  if (s.last_run.cancelled) return 'none'
  return 'ok'
}

function statusClass(status: FolderTreeNode['status']): string {
  return status === 'ok' ? 'ok' : status === 'fail' ? 'fail' : 'none'
}

/* ---------- 文件夹与场景操作菜单（对标 EndpointTree「⋯」菜单 + 右键菜单） ---------- */
const menu = ref<InstanceType<typeof Menu> | null>(null)
const menuTarget = ref<
  { kind: 'folder'; folder: ScenarioFolder } | { kind: 'scenario'; scenario: ScenarioLibraryItem } | null
>(null)

function openFolderMenu(event: MouseEvent, folder: ScenarioFolder): void {
  menuTarget.value = { kind: 'folder', folder }
  const anchor = (event.currentTarget as HTMLElement) || (event.target as HTMLElement)
  menu.value?.openAt(
    anchor,
    [
      { key: 'new-scenario', label: t('integration.folderNewScenario'), icon: 'plus' },
      { key: 'subfolder', label: t('integration.folderNewChild'), icon: 'folder-plus' },
      { key: 'run', label: t('testSuite.run'), icon: 'play', dividerBefore: true },
      { key: 'rename', label: t('common.rename'), icon: 'pencil', dividerBefore: true },
      {
        key: 'delete',
        label: t('integration.folderDelete'),
        icon: 'trash',
        danger: true,
      },
    ],
    'left',
  )
}

function openScenarioMenu(event: MouseEvent, s: ScenarioLibraryItem): void {
  menuTarget.value = { kind: 'scenario', scenario: s }
  const anchor = (event.currentTarget as HTMLElement) || (event.target as HTMLElement)
  menu.value?.openAt(
    anchor,
    [
      {
        key: 'favorite-scenario',
        label: s.favorite ? t('tree.unfavorite') : t('tree.favorite'),
        icon: s.favorite ? 'star-fill' : 'star',
      },
      { key: 'duplicate-scenario', label: t('common.copyAction'), icon: 'copy' },
      { key: 'rename-scenario', label: t('common.rename'), icon: 'pencil' },
      {
        key: 'delete-scenario',
        label: t('scenario.delete'),
        icon: 'trash',
        danger: true,
        dividerBefore: true,
      },
    ],
    'left',
  )
}

function onMenuSelect(item: MenuItem): void {
  const target = menuTarget.value
  if (!target) return
  if (target.kind === 'scenario') {
    if (item.key === 'favorite-scenario') emit('favoriteScenario', target.scenario)
    else if (item.key === 'duplicate-scenario') emit('duplicateScenario', target.scenario)
    else if (item.key === 'rename-scenario') startRenameScenario(target.scenario)
    else if (item.key === 'delete-scenario') emit('deleteScenario', target.scenario)
    return
  }
  const folder = target.folder
  if (item.key === 'new-scenario') {
    expandFolder(folder.id)
    emit('createScenario', folder.id)
  } else if (item.key === 'run') {
    runFolder(folder.id)
  } else if (item.key === 'subfolder') {
    expandFolder(folder.id)
    startCreate(folder.id)
  } else if (item.key === 'rename') {
    startRename(folder)
  } else if (item.key === 'delete') {
    removeFolder(folder)
  }
}

/* ---------- 行内编辑（新建 / 重命名） ---------- */
const editing = ref<ScenarioEditState | null>(null)
const editValue = ref('')
const editInput = ref<HTMLInputElement | null>(null)

function setEditInput(el: unknown): void {
  editInput.value = (el as HTMLInputElement | null) ?? null
  editInput.value?.focus()
}

function startCreate(parentId: string | null): void {
  if (parentId) expandFolder(parentId)
  editing.value = { mode: 'create', parentId }
  editValue.value = ''
}

function startRename(folder: ScenarioFolder): void {
  editing.value = { mode: 'rename', parentId: folder.parent_id ?? null, folder }
  editValue.value = folder.name
}

function startRenameScenario(scenario: ScenarioLibraryItem): void {
  editing.value = { mode: 'rename-scenario', parentId: scenario.folder_id ?? null, scenario }
  editValue.value = scenario.name
}

function cancelEdit(): void {
  editing.value = null
  editValue.value = ''
}

function submitEdit(): void {
  if (!editing.value) return
  const name = editValue.value.trim()
  if (!name) {
    cancelEdit()
    return
  }
  if (editing.value.mode === 'create') {
    emit('createConfirm', editing.value.parentId, name)
  } else if (editing.value.mode === 'rename' && editing.value.folder) {
    emit('renameConfirm', editing.value.folder, name)
  } else if (editing.value.mode === 'rename-scenario' && editing.value.scenario) {
    emit('renameScenario', editing.value.scenario, name)
  }
  cancelEdit()
}

defineExpose({ startCreate })

/* ---------- 外部 HTML5 拖拽（列表右侧行 → 左侧树目录） ---------- */
const dropTarget = ref<string | null>(null)

function onExternalDragOver(e: DragEvent, key: string): void {
  if (!externalDrag.kind) return
  e.preventDefault()
  if (e.dataTransfer) e.dataTransfer.dropEffect = 'move'
  dropTarget.value = key
}

function onExternalDragLeave(key: string): void {
  if (dropTarget.value === key) dropTarget.value = null
}

function onExternalDrop(_key: string, folderId: string | null): void {
  dropTarget.value = null
  if (externalDrag.kind === 'scenario') {
    emit('dropScenarios', folderId)
  } else if (externalDrag.kind === 'folder' && externalDrag.ids[0] && externalDrag.ids[0] !== folderId) {
    emit('moveFolder', externalDrag.ids[0], folderId)
  }
}

/* ---------- SortableJS 内部拖拽状态与统一配置（同 EndpointTree） ---------- */
const dndState = reactive<ScenarioTreeDndState>({
  active: false,
  kind: '',
  id: '',
  dropFolderId: null,
  dropUncategorized: false,
  dropRoot: false,
})

const sortableLook: Sortable.Options = {
  animation: REORDER_ANIMATION_MS,
  easing: REORDER_EASING,
  // WKWebView（Tauri 内核）对 HTML5 DnD 支持不稳：强制走内置指针 fallback
  forceFallback: true,
  fallbackTolerance: 3,
  fallbackOnBody: true,
  ghostClass: 'sft-row-ghost',
  chosenClass: 'sft-row-chosen',
  dragClass: 'sft-row-dragging',
  filter: 'button, input, select, textarea, a',
  preventOnFilter: false,
}

function restoreDraggedEl(evt: Sortable.SortableEvent): void {
  const { item, from, oldIndex } = evt
  if (!item || !from || oldIndex == null) return
  const siblings = [...from.children].filter((el) => el !== item)
  const refNode = siblings[oldIndex] ?? null
  if (item.parentElement !== from || item.nextElementSibling !== refNode) {
    from.insertBefore(item, refNode)
  }
}

function collectOrderedIds(container: HTMLElement, kind: 'folder' | 'scenario'): string[] {
  return [...container.children]
    .filter((el): el is HTMLElement => el instanceof HTMLElement && el.dataset.dndKind === kind)
    .map((el) => el.dataset.dndId)
    .filter((id): id is string => !!id)
}

/* 拖过折叠文件夹标题时 420ms 自动展开，支持直接落到目录行 / 「未分类」 / 「全部场景」 */
let hoverExpandTimer: number | undefined
let hoverExpandTarget = ''

function clearHoverExpand(): void {
  window.clearTimeout(hoverExpandTimer)
  hoverExpandTimer = undefined
  hoverExpandTarget = ''
}

function onDragPointerMove(event: PointerEvent): void {
  if (!dndState.active) return
  let folderHit: string | null = null
  let hitUncategorized = false
  let hitRoot = false

  for (const node of document.elementsFromPoint(event.clientX, event.clientY)) {
    if (!(node instanceof Element)) continue
    if (node.closest('.sortable-drag, .sortable-fallback, .sft-row-dragging')) continue

    const rootRow = node.closest<HTMLElement>('[data-drop-root="true"]')
    if (rootRow) {
      hitRoot = true
      break
    }
    const uncatRow = node.closest<HTMLElement>('[data-drop-uncategorized="true"]')
    if (uncatRow) {
      hitUncategorized = true
      break
    }
    const row = node.closest<HTMLElement>('.sft-folder-row[data-drop-folder]')
    const id = row?.dataset.dropFolder ?? ''
    if (!id || id === dndState.id) continue
    folderHit = id
    break
  }

  if (dndState.kind === 'scenario') {
    const current = props.scenarios.find((s) => s.id === dndState.id)?.folder_id ?? null
    dndState.dropRoot = false
    dndState.dropUncategorized = hitUncategorized && current !== null
    dndState.dropFolderId =
      !hitUncategorized && folderHit && folderHit !== current ? folderHit : null
  } else if (dndState.kind === 'folder') {
    const draggedId = dndState.id
    const current = draggedId ? (folderParentMap.value.get(draggedId) ?? null) : null
    dndState.dropUncategorized = false
    dndState.dropRoot = hitRoot && !!draggedId && current !== null
    if (!hitRoot && folderHit && draggedId) {
      const blocked =
        folderHit === draggedId ||
        folderHit === current ||
        !props.canMoveFolder(draggedId, folderHit)
      dndState.dropFolderId = blocked ? null : folderHit
    } else {
      dndState.dropFolderId = null
    }
  } else {
    dndState.dropFolderId = null
    dndState.dropUncategorized = false
    dndState.dropRoot = false
  }

  const expandTarget = hitUncategorized ? UNCATEGORIZED_KEY : folderHit
  if (!expandTarget || openSet.value.has(expandTarget)) {
    clearHoverExpand()
    return
  }
  if (hoverExpandTimer && hoverExpandTarget === expandTarget) return
  clearHoverExpand()
  hoverExpandTarget = expandTarget
  hoverExpandTimer = window.setTimeout(() => {
    const target = hoverExpandTarget
    hoverExpandTimer = undefined
    if (dndState.active && target) expandFolder(target)
  }, 420)
}

watch(
  () => dndState.active,
  (active) => {
    if (active) {
      document.addEventListener('pointermove', onDragPointerMove)
    } else {
      document.removeEventListener('pointermove', onDragPointerMove)
      clearHoverExpand()
      dndState.dropFolderId = null
      dndState.dropUncategorized = false
      dndState.dropRoot = false
    }
  },
)

/* ---------- 根级目录列表 SortableJS ---------- */
const rootFolderListEl = ref<HTMLElement | null>(null)
let rootFolderSortable: Sortable | null = null
let unbindRootFolderGuard: (() => void) | null = null

function destroyRootFolderSortable(): void {
  unbindRootFolderGuard?.()
  unbindRootFolderGuard = null
  rootFolderSortable?.destroy()
  rootFolderSortable = null
}

watch(
  rootFolderListEl,
  (el) => {
    destroyRootFolderSortable()
    if (!el) return
    const instance = Sortable.create(el, {
      ...sortableLook,
      group: {
        name: 'miyo-scenario-folders',
        pull: true,
        put: (_to, _from, dragEl) => {
          if (dragEl.dataset.dndKind !== 'folder') return false
          const id = dragEl.dataset.dndId ?? ''
          return !!id && props.canMoveFolder(id, null)
        },
      },
      draggable: '.sft-folder-block',
      handle: '.sft-folder-row',
      onMove: (evt) => {
        const draggedId = evt.dragged?.dataset.dndId ?? ''
        const targetParent = (evt.to as HTMLElement)?.dataset.folderParent || null
        return props.canMoveFolder(draggedId, targetParent)
      },
      onStart: (evt) => {
        beginDragCursor()
        dndState.active = true
        dndState.kind = 'folder'
        dndState.id = evt.item.dataset.dndId ?? ''
        dndState.dropFolderId = null
        dndState.dropUncategorized = false
        dndState.dropRoot = false
      },
      onEnd: (evt) => {
        const dropFolder = dndState.dropFolderId
        const dropRoot = dndState.dropRoot
        endDragCursor()
        dndState.active = false
        dndState.kind = ''
        dndState.id = ''
        dndState.dropFolderId = null
        dndState.dropUncategorized = false
        dndState.dropRoot = false

        const draggedId = evt.item.dataset.dndId
        if (!draggedId) return

        if (dropRoot) {
          restoreDraggedEl(evt)
          emit('moveFolder', draggedId, null)
          return
        }
        if (dropFolder && props.canMoveFolder(draggedId, dropFolder)) {
          restoreDraggedEl(evt)
          expandFolder(dropFolder)
          emit('moveFolder', draggedId, dropFolder)
          return
        }
        if (evt.newIndex == null) return
        if (evt.from === evt.to && evt.oldIndex === evt.newIndex) return

        const toEl = evt.to as HTMLElement
        const toParent = toEl.dataset.folderParent || null
        if (!props.canMoveFolder(draggedId, toParent)) {
          restoreDraggedEl(evt)
          return
        }
        const orderedIds = collectOrderedIds(toEl, 'folder')
        if (evt.from !== evt.to) {
          restoreDraggedEl(evt)
          if (toParent) expandFolder(toParent)
          emit('moveFolder', draggedId, toParent, orderedIds)
          return
        }
        if (orderedIds.length >= 2) {
          emit('reorderFolders', null, orderedIds)
        }
      },
    })
    rootFolderSortable = instance
    unbindRootFolderGuard = bindDragGuards(instance, { container: el })
  },
  { flush: 'post', immediate: true },
)

/* ---------- 未分类场景列表 SortableJS（编辑态） ---------- */
const uncatScenListEl = ref<HTMLElement | null>(null)
let uncatScenSortable: Sortable | null = null
let unbindUncatScenGuard: (() => void) | null = null

function destroyUncatScenSortable(): void {
  unbindUncatScenGuard?.()
  unbindUncatScenGuard = null
  uncatScenSortable?.destroy()
  uncatScenSortable = null
}

watch(
  uncatScenListEl,
  (el) => {
    destroyUncatScenSortable()
    if (!el) return
    const instance = Sortable.create(el, {
      ...sortableLook,
      group: {
        name: 'miyo-scenarios',
        pull: true,
        put: (_to, _from, dragEl) => dragEl.dataset.dndKind === 'scenario',
      },
      draggable: '.sft-scen',
      onStart: (evt) => {
        beginDragCursor()
        dndState.active = true
        dndState.kind = 'scenario'
        dndState.id = evt.item.dataset.dndId ?? ''
        dndState.dropFolderId = null
        dndState.dropUncategorized = false
        dndState.dropRoot = false
      },
      onEnd: (evt) => {
        const dropFolder = dndState.dropFolderId
        const dropUncat = dndState.dropUncategorized
        endDragCursor()
        dndState.active = false
        dndState.kind = ''
        dndState.id = ''
        dndState.dropFolderId = null
        dndState.dropUncategorized = false
        dndState.dropRoot = false

        const draggedId = evt.item.dataset.dndId
        if (!draggedId) return

        if (dropUncat) {
          restoreDraggedEl(evt)
          return
        }
        if (dropFolder) {
          restoreDraggedEl(evt)
          expandFolder(dropFolder)
          emit('moveScenario', draggedId, dropFolder)
          return
        }
        const toEl = evt.to as HTMLElement
        const orderedIds = collectOrderedIds(toEl, 'scenario')
        if (evt.from !== evt.to) {
          restoreDraggedEl(evt)
          const toFolder = toEl.dataset.dndList || null
          if (toFolder) expandFolder(toFolder)
          emit('moveScenario', draggedId, toFolder, orderedIds)
          return
        }
        if (evt.oldIndex === evt.newIndex) return
        if (orderedIds.length >= 2) {
          emit('reorderScenarios', null, orderedIds)
        }
      },
    })
    uncatScenSortable = instance
    unbindUncatScenGuard = bindDragGuards(instance, { container: el })
  },
  { flush: 'post', immediate: true },
)

onBeforeUnmount(() => {
  destroyRootFolderSortable()
  destroyUncatScenSortable()
  document.removeEventListener('pointermove', onDragPointerMove)
  clearHoverExpand()
  endDragCursor()
})

provide(SCENARIO_TREE_CTX, {
  selectedId: computed(() => props.selectedId),
  activeScenarioId: computed(() => props.activeScenarioId),
  showLeaves: computed(() => props.showLeaves),
  expandedSet: openSet,
  scenariosByFolder,
  editing,
  editValue,
  setEditInput,
  submitEdit,
  cancelEdit,
  startCreate,
  startRename,
  startRenameScenario,
  dndState,
  externalDrag,
  dropTarget,
  canMoveFolder: (folderId, parentId) => props.canMoveFolder(folderId, parentId),
  onFolderRowClick,
  toggleFolder,
  openScenario,
  openScenarioMenu,
  runFolder,
  removeFolder,
  openFolderMenu,
  onMoveFolder: (id, parentId, orderedIds) => emit('moveFolder', id, parentId, orderedIds),
  onReorderFolders: (parentId, orderedIds) => emit('reorderFolders', parentId, orderedIds),
  onMoveScenario: (id, folderId, orderedIds) => emit('moveScenario', id, folderId, orderedIds),
  onReorderScenarios: (folderId, orderedIds) => emit('reorderScenarios', folderId, orderedIds),
  onExternalDragOver,
  onExternalDragLeave,
  onExternalDrop,
  ensureMounted,
  expandFolder,
  restoreDraggedEl,
  sortableLook,
  leafStatusClass,
  statusClass,
})
</script>

<template>
  <aside class="sft-root">
    <div class="sft-head">
      <span class="sft-title">{{ t('integration.folderTitle') }}</span>
      <span class="sft-head-actions">
        <IconButton
          name="plus"
          :size="13"
          :title="t('integration.folderNewScenario')"
          @click="emit('createScenario', selectedId && selectedId !== '' ? selectedId : null)"
        />
        <IconButton
          name="folder-plus"
          :size="13"
          :title="t('integration.folderNew')"
          @click="startCreate(null)"
        />
      </span>
    </div>

    <!-- 根级：全部场景 / 所有目录（也是拖到根目录的落点） -->
    <button
      type="button"
      class="sft-row sft-row-root"
      :class="{
        active: selectedId === null,
        'drop-ok': dropTarget === 'root',
        'drop-target': dndState.dropRoot,
      }"
      data-drop-root="true"
      :title="t('integration.folderRootDrop')"
      @click="emit('select', null)"
      @dragover="onExternalDragOver($event, 'root')"
      @dragleave="onExternalDragLeave('root')"
      @drop.prevent="onExternalDrop('root', null)"
    >
      <span class="sft-chevron spacer" aria-hidden="true"></span>
      <Icon name="beaker" :size="14" class="sft-icon" />
      <span class="sft-name">{{ t('integration.folderAll') }}</span>
      <span class="sft-count">
        {{ filteredCount }}<template v-if="filteredCount !== totalCount">/{{ totalCount }}</template>
      </span>
    </button>

    <!-- 根级行内新建（head 按钮 / 空状态 / 工具栏触发） -->
    <div
      v-if="editing?.mode === 'create' && editing.parentId === null"
      class="sft-row sft-edit-row"
    >
      <span class="sft-chevron spacer" aria-hidden="true"></span>
      <input
        :ref="setEditInput"
        v-model="editValue"
        class="miyo-input miyo-input-sm sft-input"
        :placeholder="t('integration.folderNamePh')"
        @keydown.enter.prevent="submitEdit"
        @keydown.esc.prevent="cancelEdit"
        @blur="submitEdit"
      />
    </div>

    <div class="sft-tree" role="tree">
      <div
        ref="rootFolderListEl"
        class="sft-folder-list"
        :class="{
          'is-empty': !nodes.length,
          'accept-drop': dndState.active && dndState.kind === 'folder',
        }"
        data-folder-parent=""
      >
        <ScenarioFolderNode
          v-for="node in nodes"
          :key="node.folder.id"
          :node="node"
          :level="1"
        />
      </div>

      <!-- 空目录：仅完全无场景时显示引导按钮，已有场景时用顶栏图标新建以省空间 -->
      <div v-if="!nodes.length && !totalCount" class="sft-empty-wrap">
        <button
          v-if="!editing"
          type="button"
          class="sft-empty-btn"
          @click="startCreate(null)"
        >
          {{ t('integration.folderEmpty') }}
        </button>
      </div>
    </div>

    <!-- 未分类（点击筛选 + 展开/收起；可拖入场景移出目录；展开列出未归属场景） -->
    <div
      class="sft-row sft-row-leaf"
      :class="{
        active: selectedId === '',
        'drop-ok': dropTarget === 'uncategorized',
        'drop-target': dndState.dropUncategorized,
      }"
      role="treeitem"
      tabindex="0"
      data-drop-uncategorized="true"
      :title="t('integration.uncategorizedDrop')"
      @click="emit('select', ''); emit('toggle', UNCATEGORIZED_KEY)"
      @keydown.enter="emit('select', ''); emit('toggle', UNCATEGORIZED_KEY)"
      @dragover="onExternalDragOver($event, 'uncategorized')"
      @dragleave="onExternalDragLeave('uncategorized')"
      @drop.prevent="onExternalDrop('uncategorized', null)"
    >
      <span
        v-if="showLeaves && uncategorizedScenarios.length"
        class="sft-chevron"
        :class="{ open: openSet.has(UNCATEGORIZED_KEY) }"
        :title="openSet.has(UNCATEGORIZED_KEY) ? t('integration.folderCollapse') : t('integration.folderExpand')"
        @click.stop="emit('toggle', UNCATEGORIZED_KEY)"
      >
        <Icon name="chevron-right" :size="12" :stroke-width="1.25" />
      </span>
      <span v-else class="sft-chevron spacer" aria-hidden="true"></span>
      <Icon name="file" :size="13" class="sft-icon" />
      <span class="sft-name">{{ t('integration.libNoFolder') }}</span>
      <span class="sft-count">{{ uncategorized }}</span>
    </div>

    <!-- 未分类展开的场景叶子（编辑态；SortableJS 支持拖入其他目录及同组排序） -->
    <div
      v-if="showLeaves && ensureMounted(UNCATEGORIZED_KEY)"
      v-show="openSet.has(UNCATEGORIZED_KEY)"
      class="sft-children sft-uncat-children"
      role="group"
    >
      <div
        ref="uncatScenListEl"
        class="sft-scen-list"
        :class="{
          'is-empty': !uncategorizedScenarios.length,
          'accept-drop': dndState.active && dndState.kind === 'scenario',
        }"
        data-dnd-list=""
      >
        <div
          v-for="s in uncategorizedScenarios"
          :key="s.id"
          class="sft-row sft-scen"
          :class="{ 'leaf-active': activeScenarioId === s.id }"
          role="treeitem"
          tabindex="0"
          data-dnd-kind="scenario"
          :data-dnd-id="s.id"
          :title="`${s.name} — ${t('integration.openScenarioTitle')}`"
          @click="emit('openScenario', s.id)"
          @keydown.enter="emit('openScenario', s.id)"
          @contextmenu.prevent="openScenarioMenu($event, s)"
        >
          <span class="sft-chevron spacer" aria-hidden="true"></span>
          <Icon name="file" :size="13" class="sft-icon" />
          <template v-if="editing?.mode === 'rename-scenario' && editing.scenario?.id === s.id">
            <input
              :ref="setEditInput"
              v-model="editValue"
              class="miyo-input miyo-input-sm sft-input"
              @click.stop
              @keydown.enter.prevent="submitEdit"
              @keydown.esc.prevent="cancelEdit"
              @blur="submitEdit"
            />
          </template>
          <template v-else>
            <span class="sft-name" :title="s.name" @dblclick.stop="startRenameScenario(s)">{{ s.name }}</span>
            <span class="sft-dot" :class="leafStatusClass(s)" aria-hidden="true"></span>
            <span class="sft-actions">
              <IconButton
                name="more-horizontal"
                :size="13"
                :title="t('common.moreActions')"
                @click.stop="openScenarioMenu($event, s)"
              />
            </span>
          </template>
        </div>
      </div>
    </div>

    <Menu ref="menu" @select="onMenuSelect" />
  </aside>
</template>

<style scoped>
.sft-root {
  flex: none;
  width: 232px;
  min-height: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
  border-right: 1px solid var(--border);
  padding: 8px 6px;
  overflow-y: auto;
}

.sft-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 0 8px 6px;
}

.sft-head-actions {
  display: inline-flex;
  align-items: center;
  gap: 2px;
}

.sft-title {
  font-size: var(--fs-2xxs);
  font-weight: 600;
  letter-spacing: 0.04em;
  text-transform: uppercase;
  color: var(--text-3);
}

.sft-tree {
  display: flex;
  flex-direction: column;
  gap: 0;
}

/* 对标 EndpointTree .tree-row：30px 行高 + 无边缘竖条 */
.sft-row {
  position: relative;
  display: flex;
  align-items: center;
  gap: 6px;
  width: 100%;
  min-height: 30px;
  padding: 3px 8px;
  border: 1px solid transparent;
  border-radius: var(--radius-md);
  background: transparent;
  color: var(--text-1);
  font-family: inherit;
  font-size: var(--fs-xs);
  text-align: left;
  cursor: pointer;
  transition:
    background var(--dur) var(--ease),
    box-shadow var(--dur) var(--ease);
}

.sft-row:hover {
  background: var(--bg-hover);
}

.sft-row.active {
  background: var(--accent-tint);
  border-color: transparent;
  box-shadow: none;
}

.sft-row.active .sft-name {
  color: var(--accent);
  font-weight: 600;
}

.sft-row.active .sft-chevron,
.sft-row.active .sft-folder-icon,
.sft-row.active .sft-icon {
  color: var(--accent);
}

.sft-row.active .sft-actions :deep(.ib) {
  color: var(--accent);
}

.sft-row.active .sft-actions :deep(.ib:hover) {
  background: var(--bg-active);
  color: var(--accent);
}

/* 拖入目录/未分类/根目录时的目标高亮（对标 EndpointTree .tree-row.drop-target） */
.sft-row.drop-ok,
.sft-row.drop-target {
  background: var(--accent-tint);
  box-shadow: inset 0 0 0 1px var(--accent);
}

.sft-row-root {
  margin-bottom: 2px;
}

.sft-row-leaf {
  margin-top: 2px;
}

/* 场景叶子行（编辑态） */
.sft-scen {
  min-height: 28px;
  color: var(--text-2);
}

.sft-scen:hover {
  color: var(--text-1);
}

.sft-scen.leaf-active {
  background: var(--accent-tint);
  box-shadow: none;
  color: var(--accent);
  font-weight: 600;
}

.sft-scen.leaf-active .sft-icon {
  color: var(--accent);
}

/* 展开箭头：旋转 90° 动画（对标 EndpointTree .tree-chevron） */
:deep(.sft-chevron),
.sft-chevron {
  width: 16px;
  flex-shrink: 0;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-3);
  opacity: 0.75;
  cursor: pointer;
  user-select: none;
  transition:
    color var(--dur) var(--ease),
    opacity var(--dur) var(--ease);
}

:deep(.sft-chevron:hover),
.sft-chevron:hover {
  color: var(--text-1);
  opacity: 1;
}

:deep(.sft-chevron svg),
.sft-chevron svg {
  transition: transform var(--dur) var(--ease);
}

:deep(.sft-chevron.open svg),
.sft-chevron.open svg {
  transform: rotate(90deg);
}

:deep(.sft-chevron.spacer),
.sft-chevron.spacer {
  cursor: default;
}

/* 文件夹图标使用接口树同款 --post 语义色 */
:deep(.sft-folder-icon) {
  display: inline-flex;
  align-items: center;
  color: var(--post);
  cursor: pointer;
  flex-shrink: 0;
}

.sft-icon {
  flex: none;
  color: var(--text-3);
}

:deep(.sft-name),
.sft-name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: var(--fs-xs);
  color: var(--text-1);
}

:deep(.sft-name.folder) {
  font-weight: 600;
}

:deep(.sft-count),
.sft-count {
  flex: none;
  font-family: var(--font-mono);
  font-size: var(--fs-2xxs);
  font-variant-numeric: tabular-nums;
  color: var(--text-3);
}

:deep(.sft-dot),
.sft-dot {
  flex: none;
  width: 6px;
  height: 6px;
  border-radius: 50%;
}

:deep(.sft-dot.ok),
.sft-dot.ok {
  background: var(--success);
}

:deep(.sft-dot.fail),
.sft-dot.fail {
  background: var(--danger);
}

:deep(.sft-dot.none),
.sft-dot.none {
  background: var(--text-3);
  opacity: 0.4;
}

/* hover 显现「⋯」动作按钮（对标 EndpointTree .tree-actions） */
:deep(.sft-actions),
.sft-actions {
  display: inline-flex;
  align-items: center;
  gap: 1px;
  flex-shrink: 0;
  opacity: 0;
  transition: opacity var(--dur) var(--ease);
}

:deep(.sft-row:hover .sft-actions),
:deep(.sft-row:focus-within .sft-actions),
.sft-row:hover .sft-actions,
.sft-row:focus-within .sft-actions {
  opacity: 1;
}

:deep(.sft-actions .ib),
.sft-actions .ib {
  width: 20px;
  height: 20px;
  border-radius: var(--radius);
  background: transparent;
  color: var(--text-3);
}

:deep(.sft-actions .ib:hover),
.sft-actions .ib:hover {
  background: var(--bg-hover);
  color: var(--text-1);
}

/* 缩进引导线（对标 EndpointTree .tree-children） */
:deep(.sft-children),
.sft-children {
  padding-left: 16px;
  position: relative;
}

:deep(.sft-children::before),
.sft-children::before {
  content: '';
  position: absolute;
  left: 7px;
  top: 0;
  bottom: 0;
  width: 1px;
  background: var(--border);
}

/* 拖拽容器与 SortableJS 视觉反馈（对标 EndpointTree） */
:deep(.sft-folder-list),
:deep(.sft-scen-list),
.sft-folder-list,
.sft-scen-list {
  display: flex;
  flex-direction: column;
}

:deep(.sft-folder-block) {
  display: flex;
  flex-direction: column;
}

:deep(.sft-folder-list.is-empty),
:deep(.sft-scen-list.is-empty),
.sft-folder-list.is-empty,
.sft-scen-list.is-empty {
  min-height: 0;
}

:deep(.sft-folder-list.is-empty.accept-drop),
:deep(.sft-scen-list.is-empty.accept-drop),
.sft-folder-list.is-empty.accept-drop,
.sft-scen-list.is-empty.accept-drop {
  min-height: 22px;
  margin: 2px 8px;
  border: 1px dashed var(--border);
  border-radius: var(--radius-sm);
}

/* 占用位（ghost）：淡 accent 底 + 实线内描边 */
:global(.sft-row-ghost) {
  opacity: 0.55;
  background: var(--accent-tint);
  box-shadow: inset 0 0 0 1.5px var(--accent);
  border-radius: var(--radius-md);
}

:global(.sft-row-ghost > *) {
  opacity: 0;
}

:global(.sft-row-chosen) {
  cursor: grabbing;
}

/* 跟随指针的浮层副本（fallbackOnBody 时挂在 body 上） */
:global(.sft-row-dragging) {
  opacity: 1 !important;
  border-radius: var(--radius-md);
  background: var(--bg-elevated) !important;
  box-shadow:
    0 12px 28px rgba(0, 0, 0, 0.55),
    0 0 0 1px var(--accent);
  cursor: grabbing;
}

.sft-empty-wrap {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.sft-empty-btn {
  margin: 4px 6px;
  padding: 6px 8px;
  border: 1px dashed var(--border);
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-3);
  font-family: inherit;
  font-size: var(--fs-2xxs);
  text-align: left;
  cursor: pointer;
}

.sft-empty-btn:hover {
  border-color: var(--accent);
  color: var(--accent);
  background: var(--accent-tint);
}

:deep(.sft-edit-row),
.sft-edit-row {
  cursor: default;
}

:deep(.sft-input),
.sft-input {
  flex: 1;
  min-width: 0;
}

:deep(.sft-row.editing) {
  opacity: 0.55;
}

/* 递归节点行样式复用 */
:deep(.sft-row) {
  position: relative;
  display: flex;
  align-items: center;
  gap: 6px;
  width: 100%;
  min-height: 30px;
  padding: 3px 8px;
  border: 1px solid transparent;
  border-radius: var(--radius-md);
  background: transparent;
  color: var(--text-1);
  font-family: inherit;
  font-size: var(--fs-xs);
  text-align: left;
  cursor: pointer;
  transition:
    background var(--dur) var(--ease),
    box-shadow var(--dur) var(--ease);
}

:deep(.sft-row:hover) {
  background: var(--bg-hover);
}

:deep(.sft-row.active) {
  background: var(--accent-tint);
  border-color: transparent;
  box-shadow: none;
}

:deep(.sft-row.active .sft-name) {
  color: var(--accent);
  font-weight: 600;
}

:deep(.sft-row.active .sft-chevron),
:deep(.sft-row.active .sft-folder-icon),
:deep(.sft-row.active .sft-icon) {
  color: var(--accent);
}

:deep(.sft-row.active .sft-actions .ib) {
  color: var(--accent);
}

:deep(.sft-row.active .sft-actions .ib:hover) {
  background: var(--bg-active);
  color: var(--accent);
}

:deep(.sft-row.drop-ok),
:deep(.sft-row.drop-target) {
  background: var(--accent-tint);
  box-shadow: inset 0 0 0 1px var(--accent);
}

:deep(.sft-scen) {
  min-height: 28px;
  color: var(--text-2);
}

:deep(.sft-scen:hover) {
  color: var(--text-1);
}

:deep(.sft-scen.leaf-active) {
  background: var(--accent-tint);
  box-shadow: none;
  color: var(--accent);
  font-weight: 600;
}

:deep(.sft-scen.leaf-active .sft-icon) {
  color: var(--accent);
}

@media (prefers-reduced-motion: reduce) {
  .sft-row,
  :deep(.sft-row) {
    transition: none;
  }
}
</style>
