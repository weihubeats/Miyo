<script setup lang="ts">
import StatePanel from './StatePanel.vue'

defineProps<{
  icon: 'server' | 'list' | 'send' | 'play' | 'users' | 'settings'
  title: string
  description: string
  action?: string
  note?: string
}>()
</script>

<template>
  <StatePanel
    class="empty-panel"
    kind="empty"
    :icon="icon"
    :title="title"
    :description="description"
    :note="note ?? '当前版本该页面尚未接入真实 Kafka 操作。'"
  >
    <template v-if="action" #action>
      <button class="btn" type="button" disabled>{{ action }}</button>
    </template>
  </StatePanel>
</template>

<style scoped>
.empty-panel {
  min-height: 360px;
}

.empty-panel .btn {
  margin-top: 10px;
}
</style>
