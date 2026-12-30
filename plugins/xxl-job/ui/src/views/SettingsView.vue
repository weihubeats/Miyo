<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import AppSelect from '../components/AppSelect.vue'
import PageHeader from '../components/PageHeader.vue'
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
const autoRefreshOptions = computed(() => [
  { value: 0, label: t('settings.off') },
  { value: 15, label: t('settings.seconds', { count: 15 }) },
  { value: 30, label: t('settings.seconds', { count: 30 }) },
  { value: 60, label: t('settings.seconds', { count: 60 }) },
])
const localeOptions = computed(() => [
  { value: 'auto', label: t('settings.langAuto') },
  { value: 'zh', label: t('settings.langZh') },
  { value: 'en', label: t('settings.langEn') },
])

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
    <PageHeader class="toolbar" :title="t('settings.title')" :description="t('settings.subtitle')">
      <template #actions>
        <button class="btn btn--small" @click="navigate('dashboard')">
          {{ t('nav.dashboard') }}
        </button>
      </template>
    </PageHeader>

    <section class="panel settings-panel">
      <div class="settings-row">
        <div>
          <strong>{{ t('settings.autoRefresh') }}</strong>
          <p class="muted">{{ t('settings.note') }}</p>
        </div>
        <AppSelect
          v-model="draft.autoRefreshSec"
          class="settings-control"
          :options="autoRefreshOptions"
          :aria-label="t('settings.autoRefresh')"
        />
      </div>

      <div class="settings-row">
        <div>
          <strong>{{ t('settings.language') }}</strong>
        </div>
        <AppSelect
          v-model="draft.locale"
          class="settings-control"
          :options="localeOptions"
          :aria-label="t('settings.language')"
        />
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
