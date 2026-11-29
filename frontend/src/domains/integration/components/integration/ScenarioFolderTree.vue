<script setup lang="ts">
/**
 * ScenarioFolderTree：集成测试场景库左侧业务目录树。
 *
 * 与接口侧目录树（EndpointTree）同交互形态：
 * - 扁平渲染（flattenFolderTree，避免递归组件）+ 展开/折叠状态由父级持有；
 * - **点击文件夹行 = 选中筛选 + 展开/收起**（接口树同款：整行响应，
 *   行内控件除外）；箭头仅切换展开；
 * - **展开的文件夹直接挂场景叶子**（图标 + 名称 + 最近执行状态点），
 *   点击叶子打开场景编辑器；「未分类」同样可展开列出未归属场景；
 * - 场景叶子可拖到其他目录（移动场景），目录行可拖到其他目录（移动目录），
 *   「全部场景」行作为移到根目录的落点，「未分类」行接收移出目录的落点；
 * - 行内操作：新建子目录 / 重命名 / 删除（悬停显示，避免常驻噪音）；
 * - 新建 / 重命名为**行内输入**（`miyo-input miyo-input-sm`，与接口树同款：
 *   Enter 提交 / Esc 取消 / 失焦提交）；空目录时引导按钮直接可点新建。
 */
import { computed, inject, ref } from 'vue'
import { useLocaleStore } from '@/stores/locale'
import Icon from '@/components/ui/Icon.vue'
import IconButton from '@/components/ui/IconButton.vue'
import { flattenFolderTree, type FolderTreeNode } from '@/domains/integration/utils/folderTree'
import type { ScenarioFolder, ScenarioLibraryItem } from '@/types/miyoApi'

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
  /** 是否挂场景叶子：编辑态 true（树是唯一场景导航）；列表态 false
   *  （左侧只做目录维度，场景列表在右侧——两侧职责不重复）。 */
  showLeaves?: boolean
  canMoveFolder: (folderId: string, parentId: string | null) => boolean
}>(), {
  scenarios: () => [],
  showLeaves: false,
})

const emit = defineEmits<{
  select: [id: string | null]
  toggle: [id: string]
  /** 打开场景（点击树内场景叶子）。 */
  openScenario: [id: string]
  /** 行内新建提交（名称已 trim 且非空）。 */
  createConfirm: [parentId: string | null, name: string]
  /** 行内重命名提交。 */
  renameConfirm: [folder: ScenarioFolder, name: string]
  remove: [folder: ScenarioFolder]
  run: [folderId: string]
  moveFolder: [id: string, parentId: string | null]
  dropScenarios: [folderId: string | null]
}>()

const t = useLocaleStore().t
const drag = inject<ScenarioDragState>('scenarioDrag', { kind: null, ids: [] })

const rows = computed(() => flattenFolderTree(props.nodes, props.expanded))
const open = computed(() => new Set(props.expanded))

/** 目录 id → 直接归属的场景（不含子目录；与计数口径一致）。 */
function scenariosIn(folderId: string): ScenarioLibraryItem[] {
  return props.scenarios.filter((s) => s.folder_id === folderId)
}
const uncategorizedScenarios = computed(() =>
  props.scenarios.filter((s) => !s.folder_id),
)

/** 文件夹是否有可展开内容（子目录；叶子开启时含场景）。 */
function expandable(folderId: string, childCount: number): boolean {
  if (props.showLeaves && scenariosIn(folderId).length > 0) return true
  return childCount > 0
}

/** 行点击（接口树同口径）：选中筛选 + 展开/收起；行内控件已 stop 传播。 */
function onFolderRowClick(folderId: string): void {
  emit('select', folderId)
  emit('toggle', folderId)
}

/** 最近执行状态 → 状态点（沿用目录行的 ok/fail/none 三态）。 */
function leafStatusClass(s: ScenarioLibraryItem): string {
  const res = s.last_run
    ? s.last_run.fail_count > 0
      ? 'fail'
      : s.last_run.cancelled
        ? 'none'
        : 'ok'
    : 'none'
  return res
}

/** 悬停行（行内操作显示）。 */
const hoverId = ref<string | null>(null)
/** 拖拽落点高亮（row key：'root' | folder id | 'uncategorized'）。 */
const dropTarget = ref<string | null>(null)

/* ---------- 行内编辑（新建 / 重命名；与接口侧目录树同体验） ---------- */

const editing = ref<{
  mode: 'create' | 'rename'
  parentId: string | null
  folder?: ScenarioFolder
} | null>(null)
const editValue = ref('')
const editInput = ref<HTMLInputElement | null>(null)

/** 函数 ref：v-for 内同名模板 ref 会收集成数组，改用函数式保证单实例；
 * 元素挂载时立即聚焦（免去 nextTick）。 */
function setEditInput(el: unknown): void {
  editInput.value = (el as HTMLInputElement | null) ?? null
  editInput.value?.focus()
}

function startCreate(parentId: string | null): void {
  editing.value = { mode: 'create', parentId }
  editValue.value = ''
}

function startRename(folder: ScenarioFolder): void {
  editing.value = { mode: 'rename', parentId: folder.parent_id ?? null, folder }
  editValue.value = folder.name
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
  } else if (editing.value.folder) {
    emit('renameConfirm', editing.value.folder, name)
  }
  cancelEdit()
}

/** 工具栏「新建文件夹」按钮复用：打开行内根级新建。 */
defineExpose({ startCreate })

function statusClass(status: FolderTreeNode['status']): string {
  return status === 'ok' ? 'ok' : status === 'fail' ? 'fail' : 'none'
}

function onDragOver(e: DragEvent, key: string): void {
  if (!drag.kind) return
  e.preventDefault()
  if (e.dataTransfer) e.dataTransfer.dropEffect = 'move'
  dropTarget.value = key
}

function onDragLeave(key: string): void {
  if (dropTarget.value === key) dropTarget.value = null
}

function onDrop(_key: string, parentId: string | null): void {
  dropTarget.value = null
  if (drag.kind === 'scenario') {
    emit('dropScenarios', parentId)
  } else if (drag.kind === 'folder' && drag.ids[0] && drag.ids[0] !== parentId) {
    emit('moveFolder', drag.ids[0], parentId)
  }
}

/** 目录行拖拽开始。 */
function onFolderDragStart(e: DragEvent, folder: ScenarioFolder): void {
  drag.kind = 'folder'
  drag.ids = [folder.id]
  if (e.dataTransfer) {
    e.dataTransfer.effectAllowed = 'move'
    e.dataTransfer.setData('application/x-miyo-folder', folder.id)
  }
}

/** 树内场景叶子拖拽开始（与右侧列表拖拽同负载：移动到目录）。 */
function onScenarioDragStart(e: DragEvent, scenarioId: string): void {
  drag.kind = 'scenario'
  drag.ids = [scenarioId]
  if (e.dataTransfer) {
    e.dataTransfer.effectAllowed = 'move'
    e.dataTransfer.setData('application/x-miyo-scenario', scenarioId)
  }
}

function onDragEnd(): void {
  drag.kind = null
  drag.ids = []
  dropTarget.value = null
}

/** 目录行是否可作为当前拖拽落点（防环 + 不允许拖到自己）。 */
function canDropHere(folderId: string): boolean {
  if (drag.kind === 'scenario') return true
  if (drag.kind === 'folder' && drag.ids[0]) {
    return props.canMoveFolder(drag.ids[0], folderId)
  }
  return false
}
</script>

<template>
  <aside class="sft-root">
    <div class="sft-head">
      <span class="sft-title">{{ t('integration.folderTitle') }}</span>
      <IconButton
        name="folder-plus"
        :size="13"
        :title="t('integration.folderNew')"
        @click="startCreate(null)"
      />
    </div>

    <!-- 根级：全部场景 / 所有目录（也是拖到根目录的落点） -->
    <button
      type="button"
      class="sft-row sft-row-root"
      :class="{ active: selectedId === null, 'drop-ok': dropTarget === 'root' }"
      :title="t('integration.folderRootDrop')"
      @click="emit('select', null)"
      @dragover="onDragOver($event, 'root')"
      @dragleave="onDragLeave('root')"
      @drop.prevent="onDrop('root', null)"
    >
      <span class="sft-chevron-space" aria-hidden="true"></span>
      <Icon name="beaker" :size="13" class="sft-icon" />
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
      <input
        :ref="setEditInput"
        v-model="editValue"
        class="miyo-input miyo-input-sm"
        :placeholder="t('integration.folderNamePh')"
        @keydown.enter.prevent="submitEdit"
        @keydown.esc.prevent="cancelEdit"
        @blur="submitEdit"
      />
    </div>

    <div class="sft-list">
      <template v-for="row in rows" :key="row.node.folder.id">
        <div
          class="sft-row"
          :class="{
            active: selectedId === row.node.folder.id,
            'drop-ok': dropTarget === row.node.folder.id,
            editing: editing?.mode === 'rename' && editing.folder?.id === row.node.folder.id,
          }"
          :style="{ paddingLeft: `${8 + row.depth * 14}px` }"
          :draggable="editing?.folder?.id !== row.node.folder.id"
          role="button"
          tabindex="0"
          @click="onFolderRowClick(row.node.folder.id)"
          @keydown.enter="onFolderRowClick(row.node.folder.id)"
          @mouseenter="hoverId = row.node.folder.id"
          @mouseleave="hoverId = null"
          @dragstart="onFolderDragStart($event, row.node.folder)"
          @dragend="onDragEnd"
          @dragover="canDropHere(row.node.folder.id) && onDragOver($event, row.node.folder.id)"
          @dragleave="onDragLeave(row.node.folder.id)"
          @drop.prevent="canDropHere(row.node.folder.id) && onDrop(row.node.folder.id, row.node.folder.id)"
        >
          <button
            v-if="expandable(row.node.folder.id, row.node.children.length)"
            type="button"
            class="sft-chevron"
            :title="open.has(row.node.folder.id) ? t('integration.folderCollapse') : t('integration.folderExpand')"
            @click.stop="emit('toggle', row.node.folder.id)"
          >
            <Icon :name="open.has(row.node.folder.id) ? 'chevron-down' : 'chevron-right'" :size="12" />
          </button>
          <span v-else class="sft-chevron-space" aria-hidden="true"></span>
          <Icon
            :name="open.has(row.node.folder.id) ? 'folder-open' : 'folder'"
            :size="13"
            class="sft-icon"
          />
          <span class="sft-name" :title="row.node.folder.name">{{ row.node.folder.name }}</span>
          <span
            class="sft-dot"
            :class="statusClass(row.node.status)"
            :title="t('integration.libStatusOk')"
            aria-hidden="true"
          ></span>
          <span class="sft-count">{{ row.node.scenarioCount }}</span>
          <span v-if="hoverId === row.node.folder.id" class="sft-actions">
            <IconButton
              name="play"
              :size="12"
              :title="t('testSuite.run')"
              @click.stop="emit('run', row.node.folder.id)"
            />
            <IconButton
              name="folder-plus"
              :size="12"
              :title="t('integration.folderNewChild')"
              @click.stop="startCreate(row.node.folder.id)"
            />
            <IconButton
              name="pencil"
              :size="12"
              :title="t('integration.folderRename')"
              @click.stop="startRename(row.node.folder)"
            />
            <IconButton
              name="trash"
              :size="12"
              :title="t('integration.folderDelete')"
              @click.stop="emit('remove', row.node.folder)"
            />
          </span>
        </div>
        <!-- 重命名行内输入（替换目录名） -->
        <div
          v-if="editing?.mode === 'rename' && editing.folder?.id === row.node.folder.id"
          class="sft-row sft-edit-row"
          :style="{ paddingLeft: `${8 + row.depth * 14}px` }"
        >
          <input
            :ref="setEditInput"
            v-model="editValue"
            class="miyo-input miyo-input-sm"
            :placeholder="t('integration.folderNamePh')"
            @keydown.enter.prevent="submitEdit"
            @keydown.esc.prevent="cancelEdit"
            @blur="submitEdit"
          />
        </div>
        <!-- 展开的文件夹：挂本目录场景叶子（编辑态；列表态收起） -->
        <template v-if="showLeaves && open.has(row.node.folder.id)">
          <div
            v-for="s in scenariosIn(row.node.folder.id)"
            :key="s.id"
            class="sft-row sft-scen"
            :class="{ 'leaf-active': activeScenarioId === s.id }"
            :style="{ paddingLeft: `${8 + (row.depth + 1) * 14}px` }"
            role="button"
            tabindex="0"
            :draggable="true"
            :title="t('integration.openScenarioTitle')"
            @click="emit('openScenario', s.id)"
            @keydown.enter="emit('openScenario', s.id)"
            @dragstart="onScenarioDragStart($event, s.id)"
            @dragend="onDragEnd"
          >
            <span class="sft-chevron-space" aria-hidden="true"></span>
            <Icon name="file" :size="13" class="sft-icon" />
            <span class="sft-name" :title="s.name">{{ s.name }}</span>
            <span class="sft-dot" :class="leafStatusClass(s)" aria-hidden="true"></span>
          </div>
        </template>
        <!-- 子目录行内新建（缩进对齐子级） -->
        <div
          v-if="editing?.mode === 'create' && editing.parentId === row.node.folder.id"
          class="sft-row sft-edit-row"
          :style="{ paddingLeft: `${8 + (row.depth + 1) * 14}px` }"
        >
          <input
            :ref="setEditInput"
            v-model="editValue"
            class="miyo-input miyo-input-sm"
            :placeholder="t('integration.folderNamePh')"
            @keydown.enter.prevent="submitEdit"
            @keydown.esc.prevent="cancelEdit"
            @blur="submitEdit"
          />
        </div>
      </template>

      <!-- 空目录：直接可点新建（行内输入） -->
      <div v-if="!rows.length" class="sft-empty-wrap">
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
    <button
      type="button"
      class="sft-row sft-row-leaf"
      :class="{ active: selectedId === '', 'drop-ok': dropTarget === 'uncategorized' }"
      :title="t('integration.uncategorizedDrop')"
      @click="emit('select', ''); emit('toggle', UNCATEGORIZED_KEY)"
      @dragover="onDragOver($event, 'uncategorized')"
      @dragleave="onDragLeave('uncategorized')"
      @drop.prevent="onDrop('uncategorized', null)"
    >
      <button
        v-if="showLeaves && uncategorizedScenarios.length"
        type="button"
        class="sft-chevron"
        :title="open.has(UNCATEGORIZED_KEY) ? t('integration.folderCollapse') : t('integration.folderExpand')"
        @click.stop="emit('toggle', UNCATEGORIZED_KEY)"
      >
        <Icon :name="open.has(UNCATEGORIZED_KEY) ? 'chevron-down' : 'chevron-right'" :size="12" />
      </button>
      <span v-else class="sft-chevron-space" aria-hidden="true"></span>
      <Icon name="file" :size="13" class="sft-icon" />
      <span class="sft-name">{{ t('integration.libNoFolder') }}</span>
      <span class="sft-count">{{ uncategorized }}</span>
    </button>
    <!-- 未分类展开的场景叶子（编辑态） -->
    <template v-if="showLeaves && open.has(UNCATEGORIZED_KEY)">
      <div
        v-for="s in uncategorizedScenarios"
        :key="s.id"
        class="sft-row sft-scen"
        :class="{ 'leaf-active': activeScenarioId === s.id }"
        role="button"
        tabindex="0"
        :draggable="true"
        :title="t('integration.openScenarioTitle')"
        @click="emit('openScenario', s.id)"
        @keydown.enter="emit('openScenario', s.id)"
        @dragstart="onScenarioDragStart($event, s.id)"
        @dragend="onDragEnd"
      >
        <span class="sft-chevron-space" aria-hidden="true"></span>
        <Icon name="file" :size="13" class="sft-icon" />
        <span class="sft-name" :title="s.name">{{ s.name }}</span>
        <span class="sft-dot" :class="leafStatusClass(s)" aria-hidden="true"></span>
      </div>
    </template>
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
  padding: 0 6px 6px;
}

.sft-title {
  font-size: var(--fs-2xxs);
  font-weight: 600;
  letter-spacing: 0.04em;
  text-transform: uppercase;
  color: var(--text-3);
}

.sft-list {
  display: flex;
  flex-direction: column;
  gap: 1px;
}

.sft-row {
  display: flex;
  align-items: center;
  gap: 5px;
  /* button 子元素 flex（WKWebView 内 block 子元素不伸展，AGENTS.md 实证）。 */
  width: 100%;
  min-height: 26px;
  padding: 0 8px;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-2);
  font-family: inherit;
  font-size: var(--fs-xs);
  text-align: left;
  cursor: pointer;
}

.sft-row:hover {
  background: var(--bg-hover);
  color: var(--text-1);
}

.sft-row.active {
  background: var(--accent-tint);
  border-color: var(--accent);
  color: var(--accent);
}

.sft-row.drop-ok {
  border-style: dashed;
  border-color: var(--accent);
  background: var(--accent-tint);
}

.sft-row-root,
.sft-row-leaf {
  margin-bottom: 2px;
}

/* 场景叶子：字号略小、淡色，与目录行拉开层级 */
.sft-scen {
  min-height: 24px;
  font-size: var(--fs-2xxs);
  color: var(--text-3);
}

.sft-scen:hover {
  color: var(--text-1);
}

.sft-scen.leaf-active {
  background: var(--accent-tint);
  color: var(--accent);
}

.sft-chevron,
.sft-chevron-space {
  flex: none;
  display: flex;
  align-items: center;
  justify-content: center;
  width: 14px;
  height: 14px;
}

.sft-chevron {
  padding: 0;
  border: none;
  background: transparent;
  color: var(--text-3);
  cursor: pointer;
}

.sft-chevron:hover {
  color: var(--text-1);
}

.sft-icon {
  flex: none;
  color: currentColor;
  opacity: 0.85;
}

.sft-name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.sft-count {
  flex: none;
  font-family: var(--font-mono);
  font-size: var(--fs-2xxs);
  color: var(--text-3);
}

.sft-dot {
  flex: none;
  width: 6px;
  height: 6px;
  border-radius: 50%;
}

.sft-dot.ok {
  background: var(--success);
}

.sft-dot.fail {
  background: var(--danger);
}

.sft-dot.none {
  background: var(--text-3);
  opacity: 0.4;
}

.sft-actions {
  flex: none;
  display: flex;
  align-items: center;
  gap: 1px;
}

.sft-empty-wrap {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

/* 空目录引导：整行可点（替代纯文案） */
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

/* 行内编辑输入行（新建 / 重命名）：miyo-input miyo-input-sm 同接口树 */
.sft-edit-row {
  cursor: default;
}

.sft-edit-row .miyo-input {
  flex: 1;
  min-width: 0;
}

.sft-row.editing {
  opacity: 0.55;
}
</style>
