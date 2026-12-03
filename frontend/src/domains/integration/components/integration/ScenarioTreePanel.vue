<script setup lang="ts">
/**
 * ScenarioTreePanel：业务目录树面板（树 + 目录 CRUD + 删除确认 + 拖拽落点）。
 *
 * 场景库列表态与场景编辑器（编辑态）共用：编辑态下树常驻左侧，点击场景
 * 叶子直接切换编辑器（store.openScenario），目录操作 / 删除确认 / 拖拽
 * 落点逻辑全部内聚在本面板，不再依赖宿主接线。
 *
 * 拖拽负载（scenarioDrag）挂在 integration store 上：列表行、树叶子、
 * 两个宿主共享同一份（provide/inject 跨不了兄弟组件）。
 */
import { computed, reactive, ref, watch } from 'vue'
import { useLocaleStore } from '@/stores/locale'
import { useIntegrationStore } from '@/domains/integration/stores/integration'
import { useTestSuitesStore } from '@/domains/integration/stores/testSuites'
import { useMiyoApi } from '@/composables/useMiyoApi'
import { useToast } from '@/composables/useToast'
import { errorText } from '@/utils/errorText'
import ScenarioFolderTree, {
  type ScenarioDragState,
} from '@/domains/integration/components/integration/ScenarioFolderTree.vue'
import Modal from '@/components/ui/Modal.vue'
import Icon from '@/components/ui/Icon.vue'
import {
  buildFolderTree,
  collectSubtreeIds,
  uncategorizedCount,
} from '@/domains/integration/utils/folderTree'
import type { ScenarioFolder, ScenarioFolderDeleteMode } from '@/types/miyoApi'

withDefaults(
  defineProps<{
    /** 编辑态：当前正在编辑的场景（树上对应叶子高亮）。 */
    activeScenarioId?: string | null
    /** 编辑态：树挂场景叶子（树是编辑态唯一的场景导航）。 */
    editor?: boolean
  }>(),
  { activeScenarioId: null, editor: false },
)

const t = useLocaleStore().t
const store = useIntegrationStore()
const suites = useTestSuitesStore()
const api = useMiyoApi()
const toast = useToast()

const view = store.libraryView

/** 左侧目录树选中项（null = 全部；'' = 未分类；其余 = 目录 id）。
 * 写 store.libraryView：编辑态与列表态共享同一筛选状态。 */
const folderFilter = computed({
  get: () => view.folderFilter,
  set: (v: string | null) => (view.folderFilter = v),
})

/** 目录树（场景数 / 执行状态汇总）。 */
const treeNodes = computed(() => buildFolderTree(store.folders, store.libraryItems))
const uncategorizedTotal = computed(() => uncategorizedCount(store.folders, store.libraryItems))

const expanded = computed(() => view.expandedFolders)
function toggleFolder(id: string): void {
  const set = new Set(view.expandedFolders)
  if (set.has(id)) set.delete(id)
  else set.add(id)
  view.expandedFolders = [...set]
}

const canMoveFolderFn = (folderId: string, parentId: string | null): boolean => {
  if (parentId === null) return true
  const ids = collectSubtreeIds(store.folders, folderId)
  return !ids.has(parentId)
}

/* ---------- 目录 CRUD（新建 / 重命名树内行内输入；删除保留确认弹窗） ---------- */

/** 同级下一个排序号（新建目录追加到末尾）。 */
function nextFolderSortOrder(parentId: string | null): number {
  const siblings = store.folders.filter((f) => (f.parent_id ?? null) === parentId)
  return siblings.reduce((max, f) => Math.max(max, f.sort_order + 1), 0)
}

const folderTreeRef = ref<InstanceType<typeof ScenarioFolderTree> | null>(null)
/** 宿主工具栏「新建文件夹」入口：打开树内行内新建。 */
function openCreateFolder(parentId: string | null): void {
  folderTreeRef.value?.startCreate(parentId)
}
defineExpose({ openCreateFolder })

/** 目录树行内新建提交（Enter；空名由树组件拦截）。 */
async function confirmCreateFolder(parentId: string | null, name: string): Promise<void> {
  const now = new Date().toISOString()
  try {
    const folder: ScenarioFolder = {
      id: crypto.randomUUID(),
      project_id: store.projectId ?? '',
      parent_id: parentId,
      name,
      sort_order: nextFolderSortOrder(parentId),
      created_at: now,
      updated_at: now,
    }
    await api.saveScenarioFolder(folder)
    // 新建后展开父级，便于看到新目录。
    if (parentId && !view.expandedFolders.includes(parentId)) {
      view.expandedFolders = [...view.expandedFolders, parentId]
    }
    toast.success(t('integration.folderCreated', { name }))
    await store.refreshLibrary()
  } catch (err) {
    toast.error(t('integration.folderMoveFail'), { message: errorText(err) })
  }
}

/** 目录树行内重命名提交。 */
async function confirmRenameFolder(folder: ScenarioFolder, name: string): Promise<void> {
  try {
    await api.saveScenarioFolder({ ...folder, name, updated_at: new Date().toISOString() })
    toast.success(t('integration.folderRenamed'))
    await store.refreshLibrary()
  } catch (err) {
    toast.error(t('integration.folderMoveFail'), { message: errorText(err) })
  }
}

/* ---------- 目录删除（三策略） ---------- */
const folderDeleteOpen = ref(false)
const folderDeleteTarget = ref<ScenarioFolder | null>(null)
const folderDeleteMode = ref<ScenarioFolderDeleteMode>('keep')
const folderDeleteCount = ref(0)
const cascadeConfirmed = ref(false)

const folderDeleteSubtreeCount = computed(() => {
  const target = folderDeleteTarget.value
  if (!target) return 0
  const ids = collectSubtreeIds(store.folders, target.id)
  return store.libraryItems.filter((s) => s.folder_id && ids.has(s.folder_id)).length
})

function openDeleteFolder(folder: ScenarioFolder): void {
  folderDeleteTarget.value = folder
  folderDeleteCount.value = 0
  folderDeleteMode.value = 'keep'
  cascadeConfirmed.value = false
  folderDeleteOpen.value = true
}

watch(folderDeleteOpen, (open) => {
  if (!open || !folderDeleteTarget.value) return
  folderDeleteCount.value = folderDeleteSubtreeCount.value
  if (folderDeleteCount.value === 0) folderDeleteMode.value = 'empty'
})

async function confirmDeleteFolder(): Promise<void> {
  const target = folderDeleteTarget.value
  if (!target) return
  if (folderDeleteMode.value === 'cascade' && !cascadeConfirmed.value) return
  // 删除前先记下子树：选中的是后代目录时也要回到「全部场景」（否则筛选悬空）。
  const deletedIds = collectSubtreeIds(store.folders, target.id)
  try {
    const outcome = await api.deleteScenarioFolder(target.id, folderDeleteMode.value)
    folderDeleteOpen.value = false
    const selected = folderFilter.value
    if (selected && selected !== '' && deletedIds.has(selected)) folderFilter.value = null
    if (outcome.deletedScenarios > 0) {
      toast.success(
        t('integration.folderDeletedScenarios', {
          n: outcome.deletedFolders,
          scenarios: outcome.deletedScenarios,
        }),
      )
    } else {
      toast.success(
        t('integration.folderDeleted', {
          n: outcome.deletedFolders,
          moved: outcome.movedScenarios,
        }),
      )
    }
    store.clearSelection()
    await store.refreshLibrary()
  } catch (err) {
    toast.error(t('integration.folderMoveFail'), { message: errorText(err) })
  }
}

async function moveFolderTo(id: string, parentId: string | null): Promise<void> {
  try {
    await api.moveScenarioFolder(id, parentId, null)
    if (parentId && !view.expandedFolders.includes(parentId)) {
      view.expandedFolders = [...view.expandedFolders, parentId]
    }
    await store.refreshLibrary()
  } catch (err) {
    toast.error(t('integration.folderMoveFail'), { message: errorText(err) })
  }
}

/* ---------- 拖拽（场景 → 目录；负载在 store 上三处共享） ---------- */
const dragState = reactive<ScenarioDragState>(store.scenarioDrag)

async function onDropScenarios(folderId: string | null): Promise<void> {
  const ids = dragState.ids.length ? [...dragState.ids] : []
  dragState.kind = null
  dragState.ids = []
  if (!ids.length) return
  try {
    const moved = await api.moveScenarios(ids, folderId)
    toast.success(t('integration.folderMoved', { n: moved }))
    store.clearSelection()
    if (folderId && !view.expandedFolders.includes(folderId)) {
      view.expandedFolders = [...view.expandedFolders, folderId]
    }
    await store.refreshLibrary()
  } catch (err) {
    toast.error(t('integration.folderMoveFail'), { message: errorText(err) })
  }
}

/** 文件夹批量执行入口：目录（含子目录）内全部场景走同一批次表。 */
function runFolder(folderId: string): void {
  suites.openRunDialog({ folder_id: folderId })
}

/** 点击树内场景叶子：打开 / 切换编辑器（编辑态与列表态同语义）。 */
function openScenario(id: string): void {
  store.openScenario(id)
}
</script>

<template>
  <ScenarioFolderTree
    ref="folderTreeRef"
    :nodes="treeNodes"
    :scenarios="store.libraryItems"
    :selected-id="folderFilter"
    :active-scenario-id="activeScenarioId ?? null"
    :show-leaves="editor"
    :expanded="expanded"
    :total-count="store.libraryItems.length"
    :uncategorized="uncategorizedTotal"
    :filtered-count="store.libraryItems.length"
    :can-move-folder="canMoveFolderFn"
    @select="(id) => (folderFilter = id)"
    @toggle="toggleFolder"
    @open-scenario="openScenario"
    @create-confirm="confirmCreateFolder"
    @rename-confirm="confirmRenameFolder"
    @remove="openDeleteFolder"
    @run="runFolder"
    @move-folder="moveFolderTo"
    @drop-scenarios="onDropScenarios"
  />

  <!-- 目录删除（三策略：仅空目录 / 场景移到未分类 / 连场景删除） -->
  <Modal
    v-model:open="folderDeleteOpen"
    :title="t('integration.folderDeleteTitle', { name: folderDeleteTarget?.name ?? '' })"
    width="440px"
  >
    <p class="stp-dialog-text">
      {{ t('integration.folderDeleteBody', { count: folderDeleteCount }) }}
    </p>
    <div class="stp-radios">
      <label class="stp-radio" :class="{ disabled: folderDeleteCount > 0 }">
        <input v-model="folderDeleteMode" type="radio" value="empty" :disabled="folderDeleteCount > 0" />
        <span>{{ t('integration.folderDeleteEmpty') }}</span>
      </label>
      <label class="stp-radio">
        <input v-model="folderDeleteMode" type="radio" value="keep" />
        <span>{{ t('integration.folderDeleteKeep') }}</span>
      </label>
      <label class="stp-radio" :class="{ disabled: folderDeleteCount === 0 }">
        <input v-model="folderDeleteMode" type="radio" value="cascade" :disabled="folderDeleteCount === 0" />
        <span>{{ t('integration.folderDeleteCascade', { count: folderDeleteCount }) }}</span>
      </label>
    </div>
    <div v-if="folderDeleteMode === 'cascade'" class="stp-cascade">
      <p class="stp-cascade-warn">
        <Icon name="alert-triangle" :size="13" />
        {{ t('integration.folderDeleteCascadeWarn') }}
      </p>
      <label class="stp-radio">
        <input v-model="cascadeConfirmed" type="checkbox" />
        <span>{{ t('integration.folderDeleteCascadeWarn') }}</span>
      </label>
    </div>
    <template #footer>
      <button class="miyo-btn miyo-btn-sm" type="button" @click="folderDeleteOpen = false">
        {{ t('common.cancel') }}
      </button>
      <button
        class="miyo-btn miyo-btn-sm"
        :class="folderDeleteMode === 'cascade' ? 'miyo-btn-danger-solid' : 'miyo-btn-primary'"
        type="button"
        :disabled="folderDeleteMode === 'cascade' && !cascadeConfirmed"
        @click="confirmDeleteFolder"
      >
        {{ t('common.delete') }}
      </button>
    </template>
  </Modal>
</template>

<style scoped>
.stp-dialog-text {
  margin: 0 0 10px;
  font-size: var(--fs-xs);
  color: var(--text-2);
}

.stp-radios {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.stp-radio {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: var(--fs-xs);
  color: var(--text-2);
  cursor: pointer;
}

.stp-radio.disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

.stp-radio input {
  accent-color: var(--accent);
}

.stp-cascade {
  margin-top: 10px;
  padding: 8px 10px;
  border: 1px solid var(--danger);
  border-radius: var(--radius-sm);
  background: var(--danger-tint);
}

.stp-cascade-warn {
  display: flex;
  align-items: center;
  gap: 6px;
  margin: 0 0 6px;
  font-size: var(--fs-xs);
  color: var(--danger);
}
</style>
