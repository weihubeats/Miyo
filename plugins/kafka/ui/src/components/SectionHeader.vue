<script setup lang="ts">
withDefaults(
  defineProps<{
    title: string
    description?: string
    compact?: boolean
  }>(),
  {
    description: '',
    compact: false,
  },
)
</script>

<template>
  <header class="section-header" :class="{ compact }">
    <div class="section-heading">
      <h2>
        <slot name="title">{{ title }}</slot>
      </h2>
      <div v-if="$slots.subtitle || description" class="section-description">
        <slot name="subtitle">{{ description }}</slot>
      </div>
    </div>
    <div v-if="$slots.actions" class="section-actions">
      <slot name="actions" />
    </div>
  </header>
</template>

<style scoped>
.section-header {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 12px 16px;
  margin-bottom: 18px;
}

.section-header.compact {
  margin-bottom: 12px;
}

.section-heading {
  min-width: 0;
}

h2 {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
  margin: 0 0 5px;
  font-size: 18px;
  line-height: 1.3;
  font-weight: 650;
  color: var(--text-1);
  overflow-wrap: anywhere;
}

.compact h2 {
  font-size: 20px;
  letter-spacing: -0.01em;
}

.section-description {
  margin: 0;
  max-width: 720px;
  font-size: 13px;
  line-height: 1.6;
  color: var(--text-2);
  overflow-wrap: anywhere;
}

.compact .section-description {
  font-size: 12px;
}

.section-actions {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  flex-wrap: wrap;
  gap: 6px;
  flex: 0 1 auto;
  min-width: 0;
}
</style>
