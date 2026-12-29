<script setup lang="ts">
import { reactive, ref } from 'vue'
import { t } from '../i18n'
import { navigate } from '../router'
import { saveSettings, settings } from '../stores/settings'
import type { DashboardSettings } from '../types'

const draft = reactive<DashboardSettings>({
  autoRefreshSec: settings.autoRefreshSec,
  locale: settings.locale,
})
const saving = ref(false)
const notice = ref('')
const error = ref('')

async function save(): Promise<void> {
  saving.value = true
  notice.value = ''
  error.value = ''
  try {
    await saveSettings({ ...draft })
    notice.value = t('settings.saved')
  } catch (err) {
    error.value = t('settings.saveFailed', {
      message: err instanceof Error ? err.message : String(err),
    })
  } finally {
    saving.value = false
  }
}
</script>

<template>
  <div class="view-stack">
    <header class="panel toolbar">
      <div>
        <h2>{{ t('settings.title') }}</h2>
        <p class="muted">{{ t('settings.subtitle') }}</p>
      </div>
      <button class="btn btn--small" @click="navigate('dashboard')">
        {{ t('nav.dashboard') }}
      </button>
    </header>

    <section class="panel settings-panel">
      <div class="settings-row">
        <div>
          <strong>{{ t('settings.autoRefresh') }}</strong>
          <p class="muted">{{ t('settings.note') }}</p>
        </div>
        <select v-model.number="draft.autoRefreshSec" class="select settings-control">
          <option :value="0">{{ t('settings.off') }}</option>
          <option :value="15">{{ t('settings.seconds', { count: 15 }) }}</option>
          <option :value="30">{{ t('settings.seconds', { count: 30 }) }}</option>
          <option :value="60">{{ t('settings.seconds', { count: 60 }) }}</option>
        </select>
      </div>

      <div class="settings-row">
        <div>
          <strong>{{ t('settings.language') }}</strong>
        </div>
        <select v-model="draft.locale" class="select settings-control">
          <option value="auto">{{ t('settings.langAuto') }}</option>
          <option value="zh">{{ t('settings.langZh') }}</option>
          <option value="en">{{ t('settings.langEn') }}</option>
        </select>
      </div>

      <p v-if="notice" class="notice">{{ notice }}</p>
      <p v-if="error" class="notice notice--warn">{{ error }}</p>

      <div class="actions">
        <button class="btn btn--primary" :disabled="saving" @click="save">
          {{ saving ? t('common.loading') : t('common.apply') }}
        </button>
      </div>
    </section>
  </div>
</template>
