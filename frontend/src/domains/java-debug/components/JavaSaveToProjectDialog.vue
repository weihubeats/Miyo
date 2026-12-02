<script setup lang="ts">
/**
 * JavaSaveToProjectDialog：从实时探测（Attach / Runtime）一键保存当前方法到 Miyo 项目。
 */
import { computed, reactive, ref, watch } from 'vue'
import Modal from '@/components/ui/Modal.vue'
import { useMiyoApi } from '@/composables/useMiyoApi'
import { useToast } from '@/composables/useToast'
import { useLocaleStore } from '@/stores/locale'
import type { JavaFolder, JavaMethodInfo, Project } from '@/types/miyoApi.d'

const props = defineProps<{
  open: boolean
  projects: Project[]
  defaultProjectId: string | null
  method: JavaMethodInfo | null
  currentArgsJson: string
}>()

const emit = defineEmits<{
  close: []
  confirm: [
    payload: {
      projectId: string
      folderId: string | null
      name: string
      includeArgs: boolean
    },
  ]
}>()

const api = useMiyoApi()
const t = useLocaleStore().t
const toast = useToast()

const state = reactive({
  projectId: '',
  folderId: '',
  name: '',
  includeArgs: true,
})

const folders = ref<JavaFolder[]>([])
const loadingFolders = ref(false)

watch(
  () => props.open,
  (open) => {
    if (!open || !props.method) return
    const simpleCls = props.method.class_name.split('.').pop() || props.method.class_name
    state.name = `${simpleCls}#${props.method.method_name}`
    state.folderId = ''
    state.includeArgs = true
    state.projectId =
      (props.defaultProjectId && props.projects.some((p) => p.id === props.defaultProjectId)
        ? props.defaultProjectId
        : props.projects[0]?.id) ?? ''
    if (state.projectId) void loadFolders(state.projectId)
  },
)

watch(
  () => state.projectId,
  (next, prev) => {
    if (next && next !== prev) {
      state.folderId = ''
      void loadFolders(next)
    }
  },
)

async function loadFolders(projectId: string): Promise<void> {
  loadingFolders.value = true
  try {
    folders.value = await api.listJavaFolders(projectId)
  } catch {
    folders.value = []
  } finally {
    loadingFolders.value = false
  }
}

const canSave = computed(
  () => !!props.method && state.projectId !== '' && state.name.trim() !== '',
)

function submit(): void {
  if (!canSave.value) return
  if (state.includeArgs) {
    try {
      JSON.parse(props.currentArgsJson || '[]')
    } catch {
      toast.warning(t('java.argsJsonInvalid'))
      return
    }
  }
  emit('confirm', {
    projectId: state.projectId,
    folderId: state.folderId || null,
    name: state.name.trim(),
    includeArgs: state.includeArgs,
  })
}
</script>

<template>
  <Modal :open="open" :title="t('java3.saveToProjectTitle')" width="480px" @close="emit('close')">
    <div class="jsp">
      <div v-if="method" class="jsp-sig">
        {{ method.method_id }}
      </div>

      <label class="jsp-field">
        <span class="jsp-label">{{ t('java3.targetProjectLabel') }}</span>
        <select v-model="state.projectId" class="miyo-input" data-testid="save-to-project-select">
          <option v-for="p in projects" :key="p.id" :value="p.id">{{ p.name }}</option>
        </select>
      </label>

      <label class="jsp-field">
        <span class="jsp-label">{{ t('java3.folderLabel') }}</span>
        <select v-model="state.folderId" class="miyo-input" :disabled="loadingFolders">
          <option value="">{{ t('java3.rootFolder') }}</option>
          <option v-for="f in folders" :key="f.id" :value="f.id">{{ f.name }}</option>
        </select>
      </label>

      <label class="jsp-field">
        <span class="jsp-label">{{ t('java3.displayName') }}</span>
        <input
          v-model="state.name"
          class="miyo-input"
          :placeholder="t('java3.displayNamePlaceholder')"
          data-testid="save-to-project-name"
        />
      </label>

      <label class="jsp-check">
        <input v-model="state.includeArgs" type="checkbox" />
        <span>{{ t('java3.includeCurrentArgs') }}</span>
      </label>

      <div class="jsp-actions">
        <button type="button" class="miyo-btn" @click="emit('close')">
          {{ t('common.cancel') }}
        </button>
        <button
          type="button"
          class="miyo-btn miyo-btn-primary"
          :disabled="!canSave"
          data-testid="save-to-project-confirm"
          @click="submit"
        >
          {{ t('common.save') }}
        </button>
      </div>
    </div>
  </Modal>
</template>

<style scoped>
.jsp {
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.jsp-sig {
  font-family: var(--font-mono);
  font-size: var(--fs-xxs);
  color: var(--text-2);
  padding: 6px 8px;
  background: var(--bg-hover);
  border-radius: var(--radius-sm);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.jsp-field {
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.jsp-label {
  font-size: var(--fs-xs);
  color: var(--text-2);
}
.jsp-check {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: var(--fs-xs);
  color: var(--text-1);
}
.jsp-actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  margin-top: 4px;
}
</style>
