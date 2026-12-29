<script setup lang="ts">
import { t } from '../i18n'

defineProps<{
  open: boolean
  title: string
  message: string
  confirmText?: string
  cancelText?: string
  danger?: boolean
  busy?: boolean
  production?: boolean
}>()

defineEmits<{
  (e: 'confirm'): void
  (e: 'cancel'): void
}>()
</script>

<template>
  <div v-if="open" class="dialog-backdrop" role="dialog" aria-modal="true" @click.self="$emit('cancel')">
    <div class="dialog">
      <h3 class="dialog__title">{{ title }}</h3>
      <p v-if="production" class="dialog__production" role="alert">{{ t('prod.confirmWarning') }}</p>
      <p class="dialog__message">{{ message }}</p>
      <div class="dialog__actions">
        <button class="btn" :disabled="busy" @click="$emit('cancel')">
          {{ cancelText ?? '取消' }}
        </button>
        <button class="btn" :class="danger ? 'btn--danger' : 'btn--primary'" :disabled="busy" @click="$emit('confirm')">
          {{ confirmText ?? '确认' }}
        </button>
      </div>
    </div>
  </div>
</template>
