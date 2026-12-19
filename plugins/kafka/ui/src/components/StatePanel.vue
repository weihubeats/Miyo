<script setup lang="ts">
import PluginIcon from './PluginIcon.vue'

withDefaults(
  defineProps<{
    kind?: 'loading' | 'empty' | 'error'
    title: string
    description?: string
    note?: string
    flat?: boolean
    compact?: boolean
    icon?: 'server' | 'list' | 'send' | 'play' | 'users' | 'settings' | 'info'
  }>(),
  { kind: 'empty', icon: 'info', flat: false, compact: false },
)
</script>

<template>
  <div
    class="state-panel"
    :class="[kind, { flat, compact }]"
    :role="kind === 'error' ? 'alert' : undefined"
  >
    <div v-if="kind === 'loading'" class="state-spinner" aria-hidden="true"></div>
    <div v-else class="state-icon" aria-hidden="true">
      <PluginIcon :name="icon" :size="22" />
    </div>
    <h3>{{ title }}</h3>
    <p v-if="description">{{ description }}</p>
    <slot name="action" />
    <p v-if="note" class="state-note">{{ note }}</p>
  </div>
</template>

<style scoped>
.state-panel.flat {
  min-height: 200px;
  border: 0;
  border-radius: 0;
  background: transparent;
}

.state-panel.compact {
  min-height: 128px;
  padding: 14px 10px;
}

.state-panel.compact h3 {
  font-size: 12.5px;
}

.state-panel.compact p {
  font-size: 11.5px;
}

.state-icon {
  display: grid;
  place-items: center;
  width: 42px;
  height: 42px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  color: var(--accent);
  background: var(--accent-tint);
}

.state-panel.compact .state-icon {
  width: 34px;
  height: 34px;
}

.state-panel.error .state-icon {
  border-color: var(--danger-border);
  color: var(--danger-fg);
  background: var(--danger-tint);
}

.state-note {
  color: var(--text-3) !important;
  font-size: 11.5px !important;
}
</style>
