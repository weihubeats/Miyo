<script setup lang="ts">
defineProps<{
  kind: 'loading' | 'empty' | 'error'
  title?: string
  message?: string
}>()
</script>

<template>
  <div class="state-panel" :class="`state-panel--${kind}`" role="status">
    <div class="state-panel__title">
      {{ title ?? (kind === 'loading' ? '加载中' : kind === 'empty' ? '暂无数据' : '出错了') }}
    </div>
    <p v-if="message" class="state-panel__message">{{ message }}</p>
    <slot />
  </div>
</template>
