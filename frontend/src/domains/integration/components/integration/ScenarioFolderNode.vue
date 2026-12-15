<script lang="ts">
import type { ComputedRef, InjectionKey, Ref } from 'vue'
import type SortableType from 'sortablejs'
import type { FolderTreeNode } from '@/domains/integration/utils/folderTree'
import type { ScenarioFolder, ScenarioLibraryItem } from '@/types/miyoApi'

export interface ScenarioTreeDndState {
  active: boolean
  kind: 'folder' | 'scenario' | ''
  id: string
  dropFolderId: string | null
  dropUncategorized: boolean
  dropRoot: boolean
}

export interface ScenarioEditState {
  mode: 'create' | 'rename' | 'rename-scenario'
  parentId: string | null
  folder?: ScenarioFolder
  scenario?: ScenarioLibraryItem
}

export interface ScenarioTreeContext {
  selectedId: ComputedRef<string | null>
  activeScenarioId: ComputedRef<string | null | undefined>
  showLeaves: ComputedRef<boolean>
  expandedSet: ComputedRef<Set<string>>
  scenariosByFolder: ComputedRef<Map<string | null, ScenarioLibraryItem[]>>
  editing: Ref<ScenarioEditState | null>
  editValue: Ref<string>
  setEditInput: (el: unknown) => void
  submitEdit: () => void
  cancelEdit: () => void
  startCreate: (parentId: string | null) => void
  startRename: (folder: ScenarioFolder) => void
  startRenameScenario: (s: ScenarioLibraryItem) => void
  dndState: ScenarioTreeDndState
  externalDrag: { kind: 'scenario' | 'folder' | null; ids: string[] }
  dropTarget: Ref<string | null>
  canMoveFolder: (folderId: string, parentId: string | null) => boolean
  onFolderRowClick: (folderId: string) => void
  toggleFolder: (folderId: string) => void
  openScenario: (id: string) => void
  openScenarioMenu: (event: MouseEvent, s: ScenarioLibraryItem) => void
  runFolder: (folderId: string) => void
  removeFolder: (folder: ScenarioFolder) => void
  openFolderMenu: (event: MouseEvent, folder: ScenarioFolder) => void
  onMoveFolder: (id: string, parentId: string | null, orderedIds?: string[]) => void
  onReorderFolders: (parentId: string | null, orderedIds: string[]) => void
  onMoveScenario: (id: string, folderId: string | null, orderedIds?: string[]) => void
  onReorderScenarios: (folderId: string | null, orderedIds: string[]) => void
  onExternalDragOver: (e: DragEvent, key: string) => void
  onExternalDragLeave: (key: string) => void
  onExternalDrop: (key: string, folderId: string | null) => void
  ensureMounted: (id: string) => boolean
  expandFolder: (id: string) => void
  restoreDraggedEl: (evt: SortableType.SortableEvent) => void
  sortableLook: SortableType.Options
  leafStatusClass: (s: ScenarioLibraryItem) => string
  statusClass: (status: FolderTreeNode['status']) => string
}

export const SCENARIO_TREE_CTX: InjectionKey<ScenarioTreeContext> = Symbol('scenario-tree-ctx')
</script>

<script setup lang="ts">
import { computed, inject, onBeforeUnmount, ref, watch } from 'vue'
import Sortable from 'sortablejs'
import { useLocaleStore } from '@/stores/locale'
import Icon from '@/components/ui/Icon.vue'
import IconButton from '@/components/ui/IconButton.vue'
import { bindDragGuards, beginDragCursor, endDragCursor } from '@/utils/sortable'

const props = withDefaults(
  defineProps<{
    node: FolderTreeNode
    level?: number
  }>(),
  { level: 1 },
)

const ctx = inject(SCENARIO_TREE_CTX)!
const t = useLocaleStore().t

const childFolderListEl = ref<HTMLElement | null>(null)
const scenListEl = ref<HTMLElement | null>(null)
let folderSortable: Sortable | null = null
let scenSortable: Sortable | null = null
let unbindFolderGuard: (() => void) | null = null
let unbindScenGuard: (() => void) | null = null

const folderScenarios = computed(
  () => ctx.scenariosByFolder.value.get(props.node.folder.id) ?? [],
)

const isOpen = computed(() => ctx.expandedSet.value.has(props.node.folder.id))

const isExpandable = computed(
  () =>
    props.node.children.length > 0 ||
    (ctx.showLeaves.value && folderScenarios.value.length > 0),
)

function canDropExternalHere(folderId: string): boolean {
  if (ctx.externalDrag.kind === 'scenario') return true
  if (ctx.externalDrag.kind === 'folder' && ctx.externalDrag.ids[0]) {
    return ctx.canMoveFolder(ctx.externalDrag.ids[0], folderId)
  }
  return false
}

function canAcceptChildFolder(draggedId: string): boolean {
  if (!draggedId || draggedId === props.node.folder.id) return false
  return ctx.canMoveFolder(draggedId, props.node.folder.id)
}

function collectOrderedIds(container: HTMLElement, kind: 'folder' | 'scenario'): string[] {
  return [...container.children]
    .filter((el): el is HTMLElement => el instanceof HTMLElement && el.dataset.dndKind === kind)
    .map((el) => el.dataset.dndId)
    .filter((id): id is string => !!id)
}

function destroyFolderSortable(): void {
  unbindFolderGuard?.()
  unbindFolderGuard = null
  folderSortable?.destroy()
  folderSortable = null
}

function destroyScenSortable(): void {
  unbindScenGuard?.()
  unbindScenGuard = null
  scenSortable?.destroy()
  scenSortable = null
}

watch(
  childFolderListEl,
  (el) => {
    destroyFolderSortable()
    if (!el) return
    const instance = Sortable.create(el, {
      ...ctx.sortableLook,
      group: {
        name: 'miyo-scenario-folders',
        pull: true,
        put: (_to, _from, dragEl) => {
          if (dragEl.dataset.dndKind !== 'folder') return false
          return canAcceptChildFolder(dragEl.dataset.dndId ?? '')
        },
      },
      draggable: '.sft-folder-block',
      handle: '.sft-folder-row',
      onMove: (evt) => {
        const draggedId = evt.dragged?.dataset.dndId ?? ''
        const targetParent = (evt.to as HTMLElement)?.dataset.folderParent || null
        return ctx.canMoveFolder(draggedId, targetParent)
      },
      onStart: (evt) => {
        beginDragCursor()
        ctx.dndState.active = true
        ctx.dndState.kind = 'folder'
        ctx.dndState.id = evt.item.dataset.dndId ?? ''
        ctx.dndState.dropFolderId = null
        ctx.dndState.dropUncategorized = false
        ctx.dndState.dropRoot = false
      },
      onEnd: (evt) => {
        const dropFolder = ctx.dndState.dropFolderId
        const dropRoot = ctx.dndState.dropRoot
        endDragCursor()
        ctx.dndState.active = false
        ctx.dndState.kind = ''
        ctx.dndState.id = ''
        ctx.dndState.dropFolderId = null
        ctx.dndState.dropUncategorized = false
        ctx.dndState.dropRoot = false

        const draggedId = evt.item.dataset.dndId
        if (!draggedId) return

        if (dropRoot) {
          ctx.restoreDraggedEl(evt)
          ctx.onMoveFolder(draggedId, null)
          return
        }
        if (dropFolder && dropFolder !== props.node.folder.id && ctx.canMoveFolder(draggedId, dropFolder)) {
          ctx.restoreDraggedEl(evt)
          ctx.expandFolder(dropFolder)
          ctx.onMoveFolder(draggedId, dropFolder)
          return
        }
        if (evt.newIndex == null) return
        if (evt.from === evt.to && evt.oldIndex === evt.newIndex) return

        const toEl = evt.to as HTMLElement
        const toParent = toEl.dataset.folderParent || null
        if (!ctx.canMoveFolder(draggedId, toParent)) {
          ctx.restoreDraggedEl(evt)
          return
        }
        const orderedIds = collectOrderedIds(toEl, 'folder')
        if (evt.from !== evt.to) {
          ctx.restoreDraggedEl(evt)
          if (toParent) ctx.expandFolder(toParent)
          ctx.onMoveFolder(draggedId, toParent, orderedIds)
          return
        }
        if (orderedIds.length >= 2) {
          ctx.onReorderFolders(props.node.folder.id, orderedIds)
        }
      },
    })
    folderSortable = instance
    unbindFolderGuard = bindDragGuards(instance, { container: el })
  },
  { flush: 'post', immediate: true },
)

watch(
  scenListEl,
  (el) => {
    destroyScenSortable()
    if (!el) return
    const instance = Sortable.create(el, {
      ...ctx.sortableLook,
      group: {
        name: 'miyo-scenarios',
        pull: true,
        put: (_to, _from, dragEl) => dragEl.dataset.dndKind === 'scenario',
      },
      draggable: '.sft-scen',
      onStart: (evt) => {
        beginDragCursor()
        ctx.dndState.active = true
        ctx.dndState.kind = 'scenario'
        ctx.dndState.id = evt.item.dataset.dndId ?? ''
        ctx.dndState.dropFolderId = null
        ctx.dndState.dropUncategorized = false
        ctx.dndState.dropRoot = false
      },
      onEnd: (evt) => {
        const dropFolder = ctx.dndState.dropFolderId
        const dropUncat = ctx.dndState.dropUncategorized
        endDragCursor()
        ctx.dndState.active = false
        ctx.dndState.kind = ''
        ctx.dndState.id = ''
        ctx.dndState.dropFolderId = null
        ctx.dndState.dropUncategorized = false
        ctx.dndState.dropRoot = false

        const draggedId = evt.item.dataset.dndId
        if (!draggedId) return

        if (dropUncat) {
          ctx.restoreDraggedEl(evt)
          ctx.expandFolder('uncategorized')
          ctx.onMoveScenario(draggedId, null)
          return
        }
        if (dropFolder && dropFolder !== props.node.folder.id) {
          ctx.restoreDraggedEl(evt)
          ctx.expandFolder(dropFolder)
          ctx.onMoveScenario(draggedId, dropFolder)
          return
        }
        const toEl = evt.to as HTMLElement
        const orderedIds = collectOrderedIds(toEl, 'scenario')
        if (evt.from !== evt.to) {
          ctx.restoreDraggedEl(evt)
          const toFolder = toEl.dataset.dndList || null
          if (toFolder) ctx.expandFolder(toFolder)
          ctx.onMoveScenario(draggedId, toFolder, orderedIds)
          return
        }
        if (evt.oldIndex === evt.newIndex) return
        if (orderedIds.length >= 2) {
          ctx.onReorderScenarios(props.node.folder.id, orderedIds)
        }
      },
    })
    scenSortable = instance
    unbindScenGuard = bindDragGuards(instance, { container: el })
  },
  { flush: 'post', immediate: true },
)

onBeforeUnmount(() => {
  destroyFolderSortable()
  destroyScenSortable()
})
</script>

<template>
  <div class="sft-folder-block" data-dnd-kind="folder" :data-dnd-id="node.folder.id">
    <div
      class="sft-row sft-folder-row"
      :class="{
        active: ctx.selectedId.value === node.folder.id,
        'drop-ok': ctx.dropTarget.value === node.folder.id,
        'drop-target': ctx.dndState.dropFolderId === node.folder.id,
        editing: ctx.editing.value?.mode === 'rename' && ctx.editing.value.folder?.id === node.folder.id,
      }"
      role="treeitem"
      :aria-level="level"
      :aria-expanded="isOpen"
      :aria-selected="ctx.selectedId.value === node.folder.id"
      tabindex="0"
      data-dnd-kind="folder"
      :data-dnd-id="node.folder.id"
      :data-drop-folder="node.folder.id"
      @click="ctx.onFolderRowClick(node.folder.id)"
      @keydown.enter="ctx.onFolderRowClick(node.folder.id)"
      @contextmenu.prevent="ctx.openFolderMenu($event, node.folder)"
      @dragover="canDropExternalHere(node.folder.id) && ctx.onExternalDragOver($event, node.folder.id)"
      @dragleave="ctx.onExternalDragLeave(node.folder.id)"
      @drop.prevent="canDropExternalHere(node.folder.id) && ctx.onExternalDrop(node.folder.id, node.folder.id)"
    >
      <span
        v-if="isExpandable"
        class="sft-chevron"
        :class="{ open: isOpen }"
        :title="isOpen ? t('integration.folderCollapse') : t('integration.folderExpand')"
        @click.stop="ctx.toggleFolder(node.folder.id)"
      >
        <Icon name="chevron-right" :size="12" :stroke-width="1.25" />
      </span>
      <span v-else class="sft-chevron spacer" aria-hidden="true"></span>

      <template v-if="ctx.editing.value?.mode === 'rename' && ctx.editing.value.folder?.id === node.folder.id">
        <input
          :ref="ctx.setEditInput"
          v-model="ctx.editValue.value"
          class="miyo-input miyo-input-sm sft-input"
          :placeholder="t('integration.folderNamePh')"
          @click.stop
          @keydown.enter.prevent="ctx.submitEdit"
          @keydown.esc.prevent="ctx.cancelEdit"
          @blur="ctx.submitEdit"
        />
      </template>
      <template v-else>
        <span class="sft-folder-icon" @click.stop="ctx.toggleFolder(node.folder.id)">
          <Icon :name="isOpen ? 'folder-open' : 'folder'" :size="15" />
        </span>
        <span class="sft-name folder" :title="node.folder.name">{{ node.folder.name }}</span>
        <span
          class="sft-dot"
          :class="ctx.statusClass(node.status)"
          :title="t('integration.libStatusOk')"
          aria-hidden="true"
        ></span>
        <span class="sft-count">{{ node.scenarioCount }}</span>
        <span class="sft-actions">
          <IconButton
            name="more-horizontal"
            :size="13"
            :title="t('common.moreActions')"
            @click.stop="ctx.openFolderMenu($event, node.folder)"
          />
        </span>
      </template>
    </div>

    <!-- 子树（惰性挂载 + 缩进引导线，对标 EndpointTree） -->
    <div
      v-if="ctx.ensureMounted(node.folder.id)"
      v-show="isOpen"
      class="sft-children"
      role="group"
    >
      <!-- 子目录行内新建 -->
      <div
        v-if="ctx.editing.value?.mode === 'create' && ctx.editing.value.parentId === node.folder.id"
        class="sft-row sft-edit-row"
      >
        <span class="sft-chevron spacer" aria-hidden="true"></span>
        <input
          :ref="ctx.setEditInput"
          v-model="ctx.editValue.value"
          class="miyo-input miyo-input-sm sft-input"
          :placeholder="t('integration.folderNamePh')"
          @keydown.enter.prevent="ctx.submitEdit"
          @keydown.esc.prevent="ctx.cancelEdit"
          @blur="ctx.submitEdit"
        />
      </div>

      <!-- 子目录列表（SortableJS：同级重排 + 跨级移动） -->
      <div
        ref="childFolderListEl"
        class="sft-folder-list"
        :class="{
          'is-empty': !node.children.length,
          'accept-drop': ctx.dndState.active && ctx.dndState.kind === 'folder' && canAcceptChildFolder(ctx.dndState.id),
        }"
        :data-folder-parent="node.folder.id"
      >
        <ScenarioFolderNode
          v-for="child in node.children"
          :key="child.folder.id"
          :node="child"
          :level="level + 1"
        />
      </div>

      <!-- 本目录场景叶子（编辑态；SortableJS 支持跨目录移动与同级排序） -->
      <div
        v-if="ctx.showLeaves.value"
        ref="scenListEl"
        class="sft-scen-list"
        :class="{
          'is-empty': !folderScenarios.length,
          'accept-drop': ctx.dndState.active && ctx.dndState.kind === 'scenario',
        }"
        :data-dnd-list="node.folder.id"
      >
        <div
          v-for="s in folderScenarios"
          :key="s.id"
          class="sft-row sft-scen"
          :class="{ 'leaf-active': ctx.activeScenarioId.value === s.id }"
          role="treeitem"
          :aria-level="level + 1"
          :aria-selected="ctx.activeScenarioId.value === s.id"
          tabindex="0"
          data-dnd-kind="scenario"
          :data-dnd-id="s.id"
          :title="`${s.name} — ${t('integration.openScenarioTitle')}`"
          @click="ctx.openScenario(s.id)"
          @keydown.enter="ctx.openScenario(s.id)"
          @contextmenu.prevent="ctx.openScenarioMenu($event, s)"
        >
          <span class="sft-chevron spacer" aria-hidden="true"></span>
          <Icon name="file" :size="13" class="sft-icon" />
          <template v-if="ctx.editing.value?.mode === 'rename-scenario' && ctx.editing.value.scenario?.id === s.id">
            <input
              :ref="ctx.setEditInput"
              v-model="ctx.editValue.value"
              class="miyo-input miyo-input-sm sft-input"
              @click.stop
              @keydown.enter.prevent="ctx.submitEdit"
              @keydown.esc.prevent="ctx.cancelEdit"
              @blur="ctx.submitEdit"
            />
          </template>
          <template v-else>
            <span class="sft-name" :title="s.name" @dblclick.stop="ctx.startRenameScenario(s)">{{ s.name }}</span>
            <span class="sft-dot" :class="ctx.leafStatusClass(s)" aria-hidden="true"></span>
            <span class="sft-actions">
              <IconButton
                name="more-horizontal"
                :size="13"
                :title="t('common.moreActions')"
                @click.stop="ctx.openScenarioMenu($event, s)"
              />
            </span>
          </template>
        </div>
      </div>
    </div>
  </div>
</template>
