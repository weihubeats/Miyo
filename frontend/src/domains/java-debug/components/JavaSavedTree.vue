<script setup lang="ts">
/**
 * JavaSavedTree：项目级 Java 方法资产树（左侧栏）。
 * - 顶部：Miyo 项目选择器 + 搜索框 + 新建目录 / 新建方法按钮；
 * - 树体：递归目录树（任意层级）+ SortableJS 跨目录拖拽与同级排序；
 * - 拖到折叠目录悬停自动展开，或拖方法直接放到目录行即可移入。
 */
import { computed, onBeforeUnmount, provide, reactive, ref, watch } from 'vue'
import CustomSelect from '@/components/ui/CustomSelect.vue'
import EmptyState from '@/components/ui/EmptyState.vue'
import IconButton from '@/components/ui/IconButton.vue'
import SearchInput from '@/components/ui/SearchInput.vue'
import Spinner from '@/components/ui/Spinner.vue'
import JavaSavedTreeNode, {
  JAVA_TREE_CTX,
  type JavaTreeDndState,
} from '@/domains/java-debug/components/JavaSavedTreeNode.vue'
import { useLocaleStore } from '@/stores/locale'
import type { JavaFolder, Project, SavedJavaMethod } from '@/types/miyoApi.d'

const props = defineProps<{
  projects: Project[]
  activeProjectId: string | null
  folders: JavaFolder[]
  methods: SavedJavaMethod[]
  activeMethodId: string | null
  search: string
  loading: boolean
}>()

const emit = defineEmits<{
  'update:activeProjectId': [id: string | null]
  'update:search': [term: string]
  selectMethod: [id: string]
  createFolder: [name: string, parentId: string | null]
  renameFolder: [folder: JavaFolder, name: string]
  deleteFolder: [folder: JavaFolder]
  deleteMethod: [method: SavedJavaMethod]
  openCreateMethod: [folderId: string | null]
  moveFolder: [folderId: string, newParentId: string | null, targetIndex?: number]
  reorderFolders: [parentId: string | null, orderedIds: string[]]
  moveMethod: [methodId: string, newFolderId: string | null, targetIndex?: number]
  reorderMethods: [folderId: string | null, orderedIds: string[]]
  goAttach: []
}>()

const t = useLocaleStore().t

const collapsed = ref<Record<string, boolean>>({})
const addingFolder = ref(false)
const newFolderName = ref('')
const editingFolderId = ref<string | null>(null)
const editingFolderName = ref('')
const creatingSubfolderParentId = ref<string | null>(null)
const newSubfolderName = ref('')

const dndState = reactive<JavaTreeDndState>({
  active: false,
  kind: '',
  id: '',
  dropFolderId: null,
})
const suppressClick = { value: false }

const projectOptions = computed(() =>
  props.projects.map((p) => ({ value: p.id, label: p.name })),
)

const term = computed(() => props.search.trim().toLowerCase())
const searchActive = computed(() => term.value.length > 0)

const filteredMethods = computed(() => {
  if (!term.value) return props.methods
  return props.methods.filter(
    (m) =>
      m.name.toLowerCase().includes(term.value) ||
      m.class_name.toLowerCase().includes(term.value) ||
      m.method_name.toLowerCase().includes(term.value) ||
      m.method_id.toLowerCase().includes(term.value),
  )
})

function toggleFolder(id: string): void {
  collapsed.value = { ...collapsed.value, [id]: !collapsed.value[id] }
}

function submitNewFolder(): void {
  const name = newFolderName.value.trim()
  if (!name) return
  emit('createFolder', name, null)
  newFolderName.value = ''
  addingFolder.value = false
}

function startRename(folder: JavaFolder): void {
  editingFolderId.value = folder.id
  editingFolderName.value = folder.name
}

function commitRename(folder: JavaFolder): void {
  const name = editingFolderName.value.trim()
  editingFolderId.value = null
  if (name && name !== folder.name) {
    emit('renameFolder', folder, name)
  }
}

function cancelRename(): void {
  editingFolderId.value = null
}

function startCreateSubfolder(parentId: string): void {
  collapsed.value = { ...collapsed.value, [parentId]: false }
  creatingSubfolderParentId.value = parentId
  newSubfolderName.value = ''
}

function submitSubfolder(parentId: string): void {
  const name = newSubfolderName.value.trim()
  creatingSubfolderParentId.value = null
  newSubfolderName.value = ''
  if (name) {
    emit('createFolder', name, parentId)
  }
}

function cancelSubfolder(): void {
  creatingSubfolderParentId.value = null
  newSubfolderName.value = ''
}

// ---------- 拖拽悬停文件夹探测（支持拖放到任意折叠/空目录 + 悬停自动展开） ----------
let expandTimer: number | undefined
let hoveredFolderId: string | null = null

function clearExpandTimer(): void {
  if (expandTimer !== undefined) {
    window.clearTimeout(expandTimer)
    expandTimer = undefined
  }
  hoveredFolderId = null
}

function onDragPointerMove(evt: MouseEvent): void {
  if (!dndState.active) return
  const els = document.elementsFromPoint?.(evt.clientX, evt.clientY) ?? []
  let hitFolderRow: HTMLElement | null = null
  for (const el of els) {
    const htmlEl = el as HTMLElement
    if (htmlEl.closest?.('.sortable-drag, .sortable-fallback')) continue
    const row = htmlEl.closest?.('.jst-folder-row[data-drop-folder]') as HTMLElement | null
    if (row) {
      hitFolderRow = row
      break
    }
  }

  const folderId = hitFolderRow?.dataset.dropFolder ?? null
  dndState.dropFolderId = dndState.kind === 'method' ? folderId : null

  if (folderId && folderId !== dndState.id && collapsed.value[folderId]) {
    if (hoveredFolderId !== folderId) {
      clearExpandTimer()
      hoveredFolderId = folderId
      expandTimer = window.setTimeout(() => {
        if (dndState.active && hoveredFolderId === folderId) {
          collapsed.value = { ...collapsed.value, [folderId]: false }
        }
      }, 420)
    }
  } else {
    clearExpandTimer()
  }
}

watch(
  () => dndState.active,
  (active) => {
    if (active) {
      document.addEventListener('mousemove', onDragPointerMove, true)
    } else {
      document.removeEventListener('mousemove', onDragPointerMove, true)
      clearExpandTimer()
      dndState.dropFolderId = null
    }
  },
)

onBeforeUnmount(() => {
  document.removeEventListener('mousemove', onDragPointerMove, true)
  clearExpandTimer()
})

provide(JAVA_TREE_CTX, {
  folders: computed(() => props.folders),
  filteredMethods,
  searchActive,
  activeMethodId: computed(() => props.activeMethodId),
  collapsed,
  editingFolderId,
  editingFolderName,
  creatingSubfolderParentId,
  newSubfolderName,
  dndState,
  suppressClick,
  toggleFolder,
  startRename,
  commitRename,
  cancelRename,
  startCreateSubfolder,
  submitSubfolder,
  cancelSubfolder,
  openCreateMethod: (folderId) => emit('openCreateMethod', folderId),
  deleteFolder: (folder) => emit('deleteFolder', folder),
  selectMethod: (id) => emit('selectMethod', id),
  deleteMethod: (method) => emit('deleteMethod', method),
  moveFolder: (folderId, newParentId, targetIndex) =>
    emit('moveFolder', folderId, newParentId, targetIndex),
  reorderFolders: (parentId, orderedIds) => emit('reorderFolders', parentId, orderedIds),
  moveMethod: (methodId, newFolderId, targetIndex) =>
    emit('moveMethod', methodId, newFolderId, targetIndex),
  reorderMethods: (folderId, orderedIds) => emit('reorderMethods', folderId, orderedIds),
})
</script>

<template>
  <div class="jst" data-testid="java-saved-tree">
    <div class="jst-project">
      <CustomSelect
        :model-value="activeProjectId ?? ''"
        :options="projectOptions"
        size="sm"
        pop-auto-width
        :placeholder="t('java3.projectSelect')"
        data-testid="java-assets-project-select"
        @update:model-value="(v: string | number | null) => emit('update:activeProjectId', v ? String(v) : null)"
      />
    </div>

    <div v-if="projects.length === 0" class="jst-empty">
      <EmptyState icon="folder" :title="t('java3.noProjects')" />
    </div>

    <template v-else>
      <div class="jst-toolbar">
        <SearchInput
          :model-value="search"
          :placeholder="t('java3.searchPlaceholder')"
          @update:model-value="emit('update:search', $event)"
        />
        <IconButton
          name="folder-plus"
          :title="t('java3.newFolder')"
          data-testid="java-new-folder-btn"
          @click="addingFolder = !addingFolder"
        />
        <IconButton
          name="plus"
          :title="t('java3.newMethod')"
          data-testid="java-new-method-btn"
          @click="emit('openCreateMethod', null)"
        />
      </div>

      <form v-if="addingFolder" class="jst-new-folder" @submit.prevent="submitNewFolder">
        <input
          v-model="newFolderName"
          class="miyo-input jst-folder-input"
          :placeholder="t('java3.folderNamePlaceholder')"
          autofocus
          data-testid="java-new-folder-input"
          @keydown.esc="addingFolder = false"
        />
        <button type="submit" class="miyo-btn miyo-btn-primary miyo-btn-sm">
          {{ t('java2.save') }}
        </button>
      </form>

      <div v-if="loading" class="jst-loading">
        <Spinner :size="16" />
      </div>

      <div v-else-if="folders.length === 0 && methods.length === 0" class="jst-empty">
        <EmptyState
          icon="package"
          :title="t('java3.emptyTitle')"
          :description="t('java3.emptyDesc')"
        >
          <div class="jst-empty-actions">
            <button
              type="button"
              class="miyo-btn miyo-btn-primary miyo-btn-sm"
              data-testid="java-empty-create-btn"
              @click="emit('openCreateMethod', null)"
            >
              {{ t('java3.newMethod') }}
            </button>
            <button
              type="button"
              class="miyo-btn miyo-btn-sm"
              @click="emit('goAttach')"
            >
              {{ t('java3.goAttach') }}
            </button>
          </div>
        </EmptyState>
      </div>

      <div v-else class="jst-scroll" role="tree">
        <JavaSavedTreeNode :folder-id="null" :level="1" />
      </div>
    </template>
  </div>
</template>

<style scoped>
.jst {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  padding: 8px 10px;
  gap: 8px;
}
.jst-project {
  flex-shrink: 0;
}
/* 选择器铺满侧栏，关闭态也能放下「团队 · 项目」这类长名称 */
.jst-project :deep(.cs) {
  width: 100%;
}
.jst-toolbar {
  display: flex;
  align-items: center;
  gap: 4px;
  flex-shrink: 0;
}
.jst-toolbar > :first-child {
  flex: 1;
  min-width: 0;
}
.jst-new-folder {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}
.jst-folder-input {
  flex: 1;
  min-width: 0;
}
.jst-loading,
.jst-empty {
  flex: 1;
  display: flex;
  align-items: center;
  justify-content: center;
  min-height: 0;
}
.jst-empty-actions {
  display: flex;
  gap: 8px;
  flex-wrap: wrap;
  justify-content: center;
  margin-top: 6px;
}
.jst-scroll {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 2px;
}
</style>
