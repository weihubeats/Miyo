<script setup lang="ts">
import { useLocaleStore } from '@/stores/locale'
import { lazyComponent } from '@/composables/lazyComponent'
import Icon from '@/components/ui/Icon.vue'
const JsonCodeMirror = lazyComponent(() => import('@/components/ui/JsonCodeMirror.vue'))

const draft = defineModel<string>('draft', { required: true })
const emit = defineEmits<{
  (e: 'regenerate'): void
  (e: 'apply'): void
  (e: 'copy'): void
  (e: 'export'): void
}>()
const t = useLocaleStore().t
</script>

<template>
  <div class="wf-script">
    <div class="wf-script-actions">
      <button class="miyo-btn miyo-btn-sm" type="button" @click="emit('regenerate')">
        <Icon name="refresh" :size="12" /> {{ t('scenario.scriptReset') }}
      </button>
      <button class="miyo-btn miyo-btn-sm" type="button" @click="emit('apply')">
        {{ t('scenario.syncToSteps') }}
      </button>
      <button class="miyo-btn miyo-btn-sm" type="button" @click="emit('copy')">
        {{ t('common.copy') }}
      </button>
      <button class="miyo-btn miyo-btn-sm" type="button" @click="emit('export')">
        <Icon name="download" :size="12" /> {{ t('integration.exportScript') }}
      </button>
    </div>
    <JsonCodeMirror
      v-model="draft"
      language="javascript"
      class="wf-script-editor"
    />
  </div>
</template>

<style scoped>
.wf-script {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  padding: 10px 12px;
  gap: 8px;
}

.wf-script-actions {
  display: flex;
  align-items: center;
  gap: 8px;
}

.wf-script-editor {
  flex: 1;
  min-height: 0;
  border: 1px solid var(--border-editor, var(--border));
  border-radius: var(--radius-md);
  overflow: hidden;
}
</style>
