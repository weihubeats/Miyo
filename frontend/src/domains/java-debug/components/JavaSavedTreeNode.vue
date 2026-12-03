<script lang="ts">
import type { ComputedRef, InjectionKey, Ref } from 'vue'
import type { JavaFolder, SavedJavaMethod } from '@/types/miyoApi.d'

export interface JavaTreeDndState {
  active: boolean
  kind: 'folder' | 'method' | ''
  id: string
  dropFolderId: string | null
}

export interface JavaTreeContext {
  folders: ComputedRef<JavaFolder[]>
  filteredMethods: ComputedRef<SavedJavaMethod[]>
  searchActive: ComputedRef<boolean>
  activeMethodId: ComputedRef<string | null>
  collapsed: Ref<Record<string, boolean>>
  editingFolderId: Ref<string | null>
  editingFolderName: Ref<string>
  creatingSubfolderParentId: Ref<string | null>
  newSubfolderName: Ref<string>
  dndState: JavaTreeDndState
  suppressClick: { value: boolean }
  toggleFolder: (id: string) => void
  startRename: (folder: JavaFolder) => void
  commitRename: (folder: JavaFolder) => void
  cancelRename: () => void
  startCreateSubfolder: (parentId: string) => void
  submitSubfolder: (parentId: string) => void
  cancelSubfolder: () => void
  openCreateMethod: (folderId: string | null) => void
  deleteFolder: (folder: JavaFolder) => void
  selectMethod: (id: string) => void
  deleteMethod: (method: SavedJavaMethod) => void
  moveFolder: (folderId: string, newParentId: string | null, targetIndex?: number) => void
  reorderFolders: (parentId: string | null, orderedIds: string[]) => void
  moveMethod: (methodId: string, newFolderId: string | null, targetIndex?: number) => void
  reorderMethods: (folderId: string | null, orderedIds: string[]) => void
}

export const JAVA_TREE_CTX: InjectionKey<JavaTreeContext> = Symbol('java-saved-tree-ctx')
</script>

<script setup lang="ts">
import { computed, inject, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import Sortable from 'sortablejs'
import Icon from '@/components/ui/Icon.vue'
import IconButton from '@/components/ui/IconButton.vue'
import { useToast } from '@/composables/useToast'
import { useLocaleStore } from '@/stores/locale'
import { copyText } from '@/utils/clipboard'
import type { SavedJavaMethod } from '@/types/miyoApi.d'
import { wouldCreateCycle } from '@/stores/treeOps'
import {
  bindDragGuards,
  beginDragCursor,
  endDragCursor,
  REORDER_ANIMATION_MS,
  REORDER_EASING,
} from '@/utils/sortable'

const props = withDefaults(
  defineProps<{
    folderId: string | null
    level?: number
  }>(),
  { level: 1 },
)

const ctx = inject(JAVA_TREE_CTX)!
const t = useLocaleStore().t
const toast = useToast()

const folderListEl = ref<HTMLElement | null>(null)
const methodListEl = ref<HTMLElement | null>(null)
let folderSortable: Sortable | null = null
let methodSortable: Sortable | null = null
let unbindFolderGuard: (() => void) | null = null
let unbindMethodGuard: (() => void) | null = null

const childFolders = computed(() =>
  ctx.folders.value
    .filter((f) => (f.parent_id ?? null) === props.folderId)
    .filter((f) => !ctx.searchActive.value || folderHasVisibleContent(f.id)),
)

const childMethods = computed(() =>
  ctx.filteredMethods.value.filter((m) => (m.folder_id ?? null) === props.folderId),
)

function folderHasVisibleContent(id: string): boolean {
  if (!ctx.searchActive.value) return true
  if (ctx.filteredMethods.value.some((m) => (m.folder_id ?? null) === id)) return true
  return ctx.folders.value
    .filter((f) => (f.parent_id ?? null) === id)
    .some((c) => folderHasVisibleContent(c.id))
}

function isFolderExpanded(id: string): boolean {
  return !ctx.collapsed.value[id] || ctx.searchActive.value
}

function shortClass(fqcn: string): string {
  const idx = fqcn.lastIndexOf('.')
  return idx >= 0 ? fqcn.slice(idx + 1) : fqcn
}

function statusDotClass(status?: string | null): string {
  if (status === 'success') return 'dot-ok'
  if (status === 'failed' || status === 'timeout' || status === 'runtime_disconnected') {
    return 'dot-fail'
  }
  return ''
}

function canAcceptFolder(draggedId: string): boolean {
  if (!draggedId) return false
  const normalized = ctx.folders.value.map((f) => ({
    id: f.id,
    parent_id: f.parent_id ?? null,
  }))
  return !wouldCreateCycle(normalized, draggedId, props.folderId)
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

function isInteractive(event: MouseEvent): boolean {
  return !!(event.target as HTMLElement).closest?.('button, input, textarea, select, a')
}

function onFolderRowClick(id: string, event: MouseEvent): void {
  if (ctx.suppressClick.value || isInteractive(event)) return
  ctx.toggleFolder(id)
}

function onMethodClick(id: string, event: MouseEvent): void {
  if (ctx.suppressClick.value || isInteractive(event)) return
  ctx.selectMethod(id)
}

/** 复制 Java 方法名（不是侧栏里的中文别名），方便去 IDEA 按符号搜索源码。 */
async function copyMethodName(method: SavedJavaMethod): Promise<void> {
  const name = method.method_name.trim()
  if (!name) return
  const ok = await copyText(name)
  if (ok) toast.success(t('java3.methodNameCopied', { name }))
  else toast.error(t('java.copyFailed'))
}

function onMethodKeydown(method: SavedJavaMethod, event: KeyboardEvent): void {
  if (event.key === 'Enter') {
    event.preventDefault()
    ctx.selectMethod(method.id)
    return
  }
  // 行聚焦时 ⌘/Ctrl+C 复制方法名。行本身禁选文本，系统复制没有可带走的内容。
  if (
    (event.metaKey || event.ctrlKey) &&
    event.key.toLowerCase() === 'c' &&
    !event.shiftKey &&
    !event.altKey
  ) {
    event.preventDefault()
    void copyMethodName(method)
  }
}

function initSortables(): void {
  const fEl = folderListEl.value
  if (fEl && !folderSortable) {
    const fInstance = Sortable.create(fEl, {
      group: {
        name: 'java-folders',
        pull: true,
        put: (_to, _from, dragEl) => {
          if (dragEl.dataset.dndKind !== 'folder') return false
          return canAcceptFolder(dragEl.dataset.dndId ?? '')
        },
      },
      draggable: '.jst-folder-block',
      handle: '.jst-folder-row',
      animation: REORDER_ANIMATION_MS,
      easing: REORDER_EASING,
      forceFallback: true,
      fallbackTolerance: 3,
      fallbackOnBody: true,
      ghostClass: 'tree-row-ghost',
      chosenClass: 'tree-row-chosen',
      dragClass: 'tree-row-dragging',
      filter: 'button, input, select, textarea, a',
      preventOnFilter: false,
      disabled: ctx.searchActive.value,
      onMove: (evt) => {
        const draggedId = evt.dragged?.dataset?.dndId ?? ''
        const targetParent = (evt.to as HTMLElement)?.dataset?.folderParent || null
        const normalized = ctx.folders.value.map((f) => ({
          id: f.id,
          parent_id: f.parent_id ?? null,
        }))
        return !wouldCreateCycle(normalized, draggedId, targetParent)
      },
      onStart: (evt) => {
        beginDragCursor()
        ctx.dndState.active = true
        ctx.dndState.kind = 'folder'
        ctx.dndState.id = evt.item.dataset.dndId ?? ''
        ctx.dndState.dropFolderId = null
      },
      onEnd: (evt) => {
        endDragCursor()
        ctx.dndState.active = false
        ctx.dndState.kind = ''
        ctx.dndState.id = ''
        ctx.dndState.dropFolderId = null
        ctx.suppressClick.value = true
        window.setTimeout(() => {
          ctx.suppressClick.value = false
        }, 60)

        const draggedId = evt.item.dataset.dndId
        if (!draggedId) return
        const toParentId = (evt.to as HTMLElement).dataset.folderParent || null
        if (evt.from !== evt.to) {
          restoreDraggedEl(evt)
          if (toParentId) {
            ctx.collapsed.value = { ...ctx.collapsed.value, [toParentId]: false }
          }
          ctx.moveFolder(draggedId, toParentId, evt.newIndex ?? 0)
        } else if (folderListEl.value) {
          const ordered = [
            ...folderListEl.value.querySelectorAll<HTMLElement>(
              ':scope > [data-dnd-kind="folder"][data-dnd-id]',
            ),
          ]
            .map((row) => row.dataset.dndId)
            .filter((id): id is string => !!id)
          ctx.reorderFolders(props.folderId, ordered)
        }
      },
    })
    folderSortable = fInstance
    unbindFolderGuard = bindDragGuards(fInstance, { container: fEl })
  }

  const mEl = methodListEl.value
  if (mEl && !methodSortable) {
    const mInstance = Sortable.create(mEl, {
      group: {
        name: 'java-methods',
        pull: true,
        put: (_to, _from, dragEl) => dragEl.dataset.dndKind === 'method',
      },
      draggable: '.jst-method-wrap',
      animation: REORDER_ANIMATION_MS,
      easing: REORDER_EASING,
      forceFallback: true,
      fallbackTolerance: 3,
      fallbackOnBody: true,
      ghostClass: 'tree-row-ghost',
      chosenClass: 'tree-row-chosen',
      dragClass: 'tree-row-dragging',
      filter: 'button, input, select, textarea, a',
      preventOnFilter: false,
      disabled: ctx.searchActive.value,
      onStart: (evt) => {
        beginDragCursor()
        ctx.dndState.active = true
        ctx.dndState.kind = 'method'
        ctx.dndState.id = evt.item.dataset.dndId ?? ''
        ctx.dndState.dropFolderId = null
      },
      onEnd: (evt) => {
        const dropFolder = ctx.dndState.dropFolderId
        endDragCursor()
        ctx.dndState.active = false
        ctx.dndState.kind = ''
        ctx.dndState.id = ''
        ctx.dndState.dropFolderId = null
        ctx.suppressClick.value = true
        window.setTimeout(() => {
          ctx.suppressClick.value = false
        }, 60)

        const draggedId = evt.item.dataset.dndId
        if (!draggedId) return

        if (dropFolder) {
          restoreDraggedEl(evt)
          ctx.collapsed.value = { ...ctx.collapsed.value, [dropFolder]: false }
          ctx.moveMethod(draggedId, dropFolder)
          return
        }

        const toFolderId = (evt.to as HTMLElement).dataset.methodFolder || null
        if (evt.from !== evt.to) {
          restoreDraggedEl(evt)
          if (toFolderId) {
            ctx.collapsed.value = { ...ctx.collapsed.value, [toFolderId]: false }
          }
          ctx.moveMethod(draggedId, toFolderId, evt.newIndex ?? 0)
        } else if (methodListEl.value) {
          const ordered = [
            ...methodListEl.value.querySelectorAll<HTMLElement>(
              ':scope > [data-dnd-kind="method"][data-dnd-id]',
            ),
          ]
            .map((row) => row.dataset.dndId)
            .filter((id): id is string => !!id)
          ctx.reorderMethods(props.folderId, ordered)
        }
      },
    })
    methodSortable = mInstance
    unbindMethodGuard = bindDragGuards(mInstance, { container: mEl })
  }
}

onMounted(() => {
  void nextTick(initSortables)
})

watch(
  () => ctx.searchActive.value,
  (disabled) => {
    folderSortable?.option('disabled', disabled)
    methodSortable?.option('disabled', disabled)
  },
)

onBeforeUnmount(() => {
  unbindFolderGuard?.()
  unbindFolderGuard = null
  unbindMethodGuard?.()
  unbindMethodGuard = null
  folderSortable?.destroy()
  folderSortable = null
  methodSortable?.destroy()
  methodSortable = null
})
</script>

<template>
  <div class="jst-node">
    <div
      ref="folderListEl"
      class="jst-folder-list"
      :class="{
        'is-empty': childFolders.length === 0,
        'accept-folder-drop':
          ctx.dndState.active &&
          ctx.dndState.kind === 'folder' &&
          ctx.dndState.id !== folderId &&
          canAcceptFolder(ctx.dndState.id),
      }"
      :data-folder-parent="folderId ?? ''"
    >
      <div
        v-for="folder in childFolders"
        :key="folder.id"
        class="jst-folder-block"
        data-dnd-kind="folder"
        :data-dnd-id="folder.id"
      >
        <div
          class="jst-folder-row"
          :class="{ 'drop-target': ctx.dndState.dropFolderId === folder.id }"
          :data-drop-folder="folder.id"
          role="treeitem"
          :aria-level="level"
          :aria-expanded="isFolderExpanded(folder.id)"
          @click="onFolderRowClick(folder.id, $event)"
        >
          <div class="jst-folder-toggle">
            <Icon
              :name="isFolderExpanded(folder.id) ? 'chevron-down' : 'chevron-right'"
              :size="12"
            />
            <Icon
              :name="isFolderExpanded(folder.id) ? 'folder-open' : 'folder'"
              :size="13"
            />
            <input
              v-if="ctx.editingFolderId.value === folder.id"
              v-model="ctx.editingFolderName.value"
              class="miyo-input jst-rename-input"
              autofocus
              @click.stop
              @blur="ctx.commitRename(folder)"
              @keydown.enter.prevent="ctx.commitRename(folder)"
              @keydown.esc.stop="ctx.cancelRename()"
            />
            <span v-else class="jst-folder-name">{{ folder.name }}</span>
          </div>
          <span class="jst-folder-actions">
            <IconButton
              name="plus"
              :size="12"
              :title="t('java3.newMethod')"
              @click.stop="ctx.openCreateMethod(folder.id)"
            />
            <IconButton
              name="folder-plus"
              :size="12"
              :title="t('java3.newSubfolder')"
              @click.stop="ctx.startCreateSubfolder(folder.id)"
            />
            <IconButton
              name="pencil"
              :size="12"
              :title="t('java3.renameFolder')"
              @click.stop="ctx.startRename(folder)"
            />
            <IconButton
              name="trash"
              :size="12"
              :title="t('java3.deleteFolder')"
              @click.stop="ctx.deleteFolder(folder)"
            />
          </span>
        </div>

        <form
          v-if="ctx.creatingSubfolderParentId.value === folder.id"
          class="jst-new-subfolder"
          @submit.prevent="ctx.submitSubfolder(folder.id)"
        >
          <input
            v-model="ctx.newSubfolderName.value"
            class="miyo-input jst-rename-input"
            :placeholder="t('java3.folderNamePlaceholder')"
            autofocus
            @keydown.esc.stop="ctx.cancelSubfolder()"
            @blur="ctx.submitSubfolder(folder.id)"
          />
        </form>

        <div v-show="isFolderExpanded(folder.id)" class="jst-folder-children" role="group">
          <JavaSavedTreeNode :folder-id="folder.id" :level="level + 1" />
        </div>
      </div>
    </div>

    <div
      ref="methodListEl"
      class="jst-method-list"
      :class="{
        'is-empty': childMethods.length === 0,
        'accept-method-drop': ctx.dndState.active && ctx.dndState.kind === 'method',
      }"
      :data-method-folder="folderId ?? ''"
    >
      <div
        v-for="m in childMethods"
        :key="m.id"
        class="jst-method-wrap"
        data-dnd-kind="method"
        :data-dnd-id="m.id"
      >
        <div
          role="treeitem"
          tabindex="0"
          class="jst-method-item"
          :class="{ active: m.id === ctx.activeMethodId.value }"
          :aria-level="level"
          :aria-selected="m.id === ctx.activeMethodId.value"
          :data-testid="`saved-method-${m.id}`"
          @click="onMethodClick(m.id, $event)"
          @keydown="onMethodKeydown(m, $event)"
        >
          <span class="jst-method-top">
            <span
              v-if="statusDotClass(m.last_run_status)"
              class="jst-dot"
              :class="statusDotClass(m.last_run_status)"
            />
            <span class="jst-method-name">{{ m.name }}</span>
          </span>
          <span class="jst-method-sub">{{ shortClass(m.class_name) }}#{{ m.method_name }}</span>
        </div>
        <IconButton
          class="jst-method-copy"
          name="copy"
          :size="12"
          :title="t('java3.copyMethodName')"
          :data-testid="`copy-method-${m.id}`"
          @click.stop="copyMethodName(m)"
        />
        <IconButton
          class="jst-method-del"
          name="trash"
          :size="12"
          :title="t('java3.deleteMethod')"
          @click.stop="ctx.deleteMethod(m)"
        />
      </div>
    </div>
  </div>
</template>

<style scoped>
.jst-node {
  display: flex;
  flex-direction: column;
}
.jst-folder-list,
.jst-method-list {
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.jst-folder-list.is-empty,
.jst-method-list.is-empty {
  min-height: 0;
}
.jst-folder-list.is-empty.accept-folder-drop {
  min-height: 18px;
  border: 1px dashed var(--border);
  border-radius: var(--radius-sm);
  margin: 2px 0;
}
.jst-method-list.is-empty.accept-method-drop {
  min-height: 24px;
  border: 1px dashed var(--border);
  border-radius: var(--radius-sm);
  margin: 2px 0;
}
.jst-folder-row {
  display: flex;
  align-items: center;
  gap: 4px;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  padding: 2px 4px;
  cursor: pointer;
}
.jst-folder-row:hover {
  background: var(--bg-hover);
}
.jst-folder-row.drop-target {
  background: var(--accent-tint);
  border-color: var(--accent);
  border-style: dashed;
}
.jst-folder-toggle {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 6px;
  color: var(--text-1);
  font-size: var(--fs-xs);
  font-weight: 500;
  padding: 3px 2px;
  text-align: left;
  user-select: none;
}
.jst-folder-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.jst-rename-input {
  height: 22px;
  font-size: var(--fs-xs);
  padding: 0 6px;
  flex: 1;
  min-width: 0;
}
.jst-new-subfolder {
  padding: 2px 4px 2px 18px;
  display: flex;
}
.jst-folder-actions {
  display: flex;
  align-items: center;
  gap: 2px;
  opacity: 0;
  transition: opacity var(--dur) var(--ease);
}
.jst-folder-row:hover .jst-folder-actions {
  opacity: 1;
}
.jst-folder-children {
  padding-left: 14px;
  position: relative;
}
.jst-folder-children::before {
  content: '';
  position: absolute;
  left: 6px;
  top: 0;
  bottom: 0;
  width: 1px;
  background: var(--border);
}
.jst-method-wrap {
  position: relative;
  display: flex;
  align-items: center;
  border-radius: var(--radius-sm);
}
.jst-method-wrap:hover .jst-method-copy,
.jst-method-wrap:hover .jst-method-del,
.jst-method-wrap:focus-within .jst-method-copy,
.jst-method-wrap:focus-within .jst-method-del {
  opacity: 1;
  pointer-events: auto;
}
.jst-method-wrap:hover .jst-method-item,
.jst-method-wrap:focus-within .jst-method-item {
  padding-right: 58px;
}
.jst-method-copy,
.jst-method-del {
  position: absolute;
  top: 50%;
  margin-top: -14px;
  opacity: 0;
  pointer-events: none;
}
.jst-method-copy {
  right: 30px;
}
.jst-method-del {
  right: 2px;
}
.jst-method-item {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 2px;
  padding: 6px 8px;
  border: 1px solid transparent;
  border-radius: var(--radius-md);
  background: transparent;
  color: var(--text-1);
  cursor: pointer;
  text-align: left;
  user-select: none;
}
.jst-method-item:hover {
  background: var(--bg-hover);
}
.jst-method-item.active {
  background: var(--bg-hover);
  border-color: var(--accent);
}
.jst-method-top {
  display: flex;
  align-items: center;
  gap: 6px;
  width: 100%;
  min-width: 0;
}
.jst-method-name {
  font-size: var(--fs-xs);
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.jst-method-sub {
  width: 100%;
  font-family: var(--font-mono);
  font-size: var(--fs-xxs);
  color: var(--text-3);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.jst-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  flex-shrink: 0;
}
.dot-ok {
  background: var(--success);
}
.dot-fail {
  background: var(--danger, #ef4444);
}
.tree-row-ghost {
  opacity: 0.55;
  background: var(--accent-tint);
  box-shadow: inset 0 0 0 1.5px var(--accent);
  border-radius: var(--radius-md);
}
.tree-row-ghost > * {
  opacity: 0;
}
.tree-row-chosen {
  cursor: grabbing;
}
.tree-row-dragging {
  opacity: 1 !important;
  border-radius: var(--radius-md);
  background: var(--bg-elevated) !important;
  box-shadow:
    0 12px 28px rgba(0, 0, 0, 0.45),
    0 0 0 1px var(--accent);
  cursor: grabbing;
}
</style>
