<script setup lang="ts">
import { computed } from 'vue'
import AppIcon from './AppIcon.vue'
import { t, type MessageKey } from '../i18n'
import { formatDateTime } from '../services/display'
import { AUDIT_ACTION_LABEL_KEYS, type AuditRecord } from '../stores/audit'

const props = defineProps<{
  record: AuditRecord | null
}>()

const emit = defineEmits<{
  (event: 'close'): void
  (event: 'copy', record: AuditRecord): void
}>()

const actionLabel = computed(() =>
  props.record
    ? t(AUDIT_ACTION_LABEL_KEYS[props.record.action])
    : '',
)

function environmentLabel(record: AuditRecord): string {
  return t(`audit.env.${record.environment}` as MessageKey)
}

function resultLabel(record: AuditRecord): string {
  return record.result === 'success' ? t('audit.result.success') : t('audit.result.failed')
}
</script>

<template>
  <div v-if="record" class="drawer-overlay audit-detail-overlay" @click.self="emit('close')">
    <aside class="detail-drawer audit-detail-drawer" role="dialog" aria-modal="true" :aria-label="t('audit.recordDetail')">
      <header class="detail-drawer__head">
        <div>
          <h2>{{ t('audit.recordDetail') }}</h2>
          <p class="muted">{{ actionLabel }}</p>
        </div>
        <button class="btn btn--small" type="button" @click="emit('close')">
          <AppIcon name="x" :size="14" />
          {{ t('common.close') }}
        </button>
      </header>

      <div class="detail-drawer__body audit-detail-body">
        <p class="notice notice--info">{{ t('audit.localNote') }}</p>

        <section class="audit-detail-card">
          <dl class="audit-detail-grid">
            <div>
              <dt>{{ t('audit.field.time') }}</dt>
              <dd>{{ formatDateTime(record.timestamp) }}</dd>
            </div>
            <div>
              <dt>{{ t('audit.field.result') }}</dt>
              <dd>
                <span :class="record.result === 'success' ? 'status status--success' : 'status status--failed'">
                  {{ resultLabel(record) }}
                </span>
              </dd>
            </div>
            <div>
              <dt>{{ t('audit.field.instance') }}</dt>
              <dd>
                <strong>{{ record.instanceName || '—' }}</strong>
                <span v-if="record.instanceId" class="mono muted"> · {{ record.instanceId }}</span>
              </dd>
            </div>
            <div>
              <dt>{{ t('audit.field.environment') }}</dt>
              <dd>
                <span class="audit-env-tag" :class="`audit-env-tag--${record.environment}`">
                  {{ environmentLabel(record) }}
                </span>
              </dd>
            </div>
            <div>
              <dt>{{ t('audit.field.action') }}</dt>
              <dd>{{ actionLabel }}</dd>
            </div>
            <div>
              <dt>{{ t('audit.field.id') }}</dt>
              <dd class="mono audit-detail-id">{{ record.id }}</dd>
            </div>
            <div>
              <dt>{{ t('audit.targetName') }}</dt>
              <dd>{{ record.targetName || '—' }}</dd>
            </div>
            <div>
              <dt>{{ t('audit.targetId') }}</dt>
              <dd class="mono">{{ record.targetId || '—' }}</dd>
            </div>
          </dl>
        </section>

        <section class="audit-detail-card">
          <h3>{{ t('audit.field.error') }}</h3>
          <p v-if="record.errorMessage" class="audit-detail-error mono">{{ record.errorMessage }}</p>
          <p v-else class="muted">{{ t('audit.noError') }}</p>
        </section>
      </div>

      <footer class="job-editor__footer">
        <button class="btn" type="button" @click="emit('close')">{{ t('common.close') }}</button>
        <button class="btn btn--primary" type="button" @click="emit('copy', record)">
          <AppIcon name="copy" :size="14" />
          {{ t('audit.copy') }}
        </button>
      </footer>
    </aside>
  </div>
</template>
