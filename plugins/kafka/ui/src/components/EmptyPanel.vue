<script setup lang="ts">
import PluginIcon from './PluginIcon.vue'

defineProps<{
  icon: 'server' | 'list' | 'send' | 'play' | 'users' | 'settings'
  title: string
  description: string
  action?: string
  note?: string
}>()
</script>

<template>
  <div class="empty-panel">
    <div class="empty-icon">
      <PluginIcon :name="icon" :size="26" />
    </div>
    <h3>{{ title }}</h3>
    <p>{{ description }}</p>
    <button v-if="action" class="btn" type="button" disabled>{{ action }}</button>
    <p class="empty-note">{{ note ?? '当前版本该页面尚未接入真实 Kafka 操作。' }}</p>
  </div>
</template>

<style scoped>
.empty-panel {
  min-height: 360px;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 36px 24px;
  border: 1px dashed var(--border);
  border-radius: var(--radius-lg);
  background: color-mix(in srgb, var(--bg-panel) 72%, transparent);
  text-align: center;
}

.empty-icon {
  display: grid;
  place-items: center;
  width: 52px;
  height: 52px;
  margin-bottom: 4px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  color: var(--accent);
  background: var(--accent-tint);
}

h3 {
  margin: 0;
  font-size: 15px;
  font-weight: 600;
  color: var(--text-1);
}

p {
  max-width: 520px;
  margin: 0;
  font-size: 13px;
  line-height: 1.65;
  color: var(--text-2);
}

.empty-note {
  margin-top: 4px;
  font-size: 12px;
  color: var(--text-3);
}

.btn {
  margin-top: 10px;
}
</style>
