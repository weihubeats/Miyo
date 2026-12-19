<script setup lang="ts">
/**
 * JavaRemoteDebugPanel：远程调试连接入口（界面已完成，底层协议待接入）。
 *
 * 诚实边界：当前 Rust 侧尚未实现远程调试协议（JDWP / 远程 Attach），
 * 因此这里不提供伪造的连接按钮与成功状态——明确标注「界面已就绪 / 底层尚未支持」，
 * 并引导本地应用走动态 Attach（默认推荐）、远程应用走 Runtime SDK 兼容模式。
 */
import Icon from '@/components/ui/Icon.vue'
import StatusBadge from '@/components/ui/StatusBadge.vue'
import { useLocaleStore } from '@/stores/locale'

const emit = defineEmits<{
  (e: 'go-attach'): void
  (e: 'go-runtime'): void
}>()

const t = useLocaleStore().t
</script>

<template>
  <div class="jrd" data-testid="java-remote-panel">
    <div class="jrd-card">
      <div class="jrd-head">
        <span class="jrd-icon"><Icon name="globe" :size="24" :stroke-width="1.5" /></span>
        <div class="jrd-head-text">
          <h2 class="jrd-title">{{ t('java2.remoteTitle') }}</h2>
          <div class="jrd-badges">
            <StatusBadge tone="ok" :label="t('java2.remoteUiDone')" />
            <StatusBadge tone="warn" :label="t('java2.remoteBackendTodo')" />
          </div>
        </div>
      </div>

      <div class="jrd-notice" data-testid="java-remote-unsupported">
        <Icon name="alert-triangle" :size="14" />
        <div class="jrd-notice-text">
          <p class="jrd-notice-title">{{ t('java2.remoteUnsupportedTitle') }}</p>
          <p class="jrd-notice-desc">{{ t('java2.remoteUnsupportedDesc') }}</p>
        </div>
      </div>

      <dl class="jrd-meta">
        <div class="jrd-meta-row">
          <dt>{{ t('java2.remoteProtocolLabel') }}</dt>
          <dd>{{ t('java2.remoteProtocolValue') }}</dd>
        </div>
        <div class="jrd-meta-row">
          <dt>{{ t('java2.remoteStatusLabel') }}</dt>
          <dd>{{ t('java2.remoteBackendTodo') }}</dd>
        </div>
      </dl>

      <div class="jrd-alts">
        <div class="jrd-alt">
          <p class="jrd-alt-text">{{ t('java2.remoteLocalAlt') }}</p>
          <button
            type="button"
            class="miyo-btn miyo-btn-sm miyo-btn-primary"
            data-testid="java-remote-go-attach"
            @click="emit('go-attach')"
          >
            <Icon name="plug" :size="12" />
            {{ t('java2.remoteGoAttach') }}
          </button>
        </div>
        <div class="jrd-alt">
          <p class="jrd-alt-text">{{ t('java2.remoteAltRuntime') }}</p>
          <button
            type="button"
            class="miyo-btn miyo-btn-sm"
            data-testid="java-remote-go-runtime"
            @click="emit('go-runtime')"
          >
            <Icon name="server" :size="12" />
            {{ t('java2.remoteGoRuntime') }}
          </button>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.jrd {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  display: flex;
  justify-content: center;
  align-items: flex-start;
  padding: 32px 16px;
  background: var(--bg-app);
}
.jrd-card {
  width: 100%;
  max-width: 640px;
  display: flex;
  flex-direction: column;
  gap: 16px;
  padding: 20px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--bg-panel);
}
.jrd-head {
  display: flex;
  align-items: center;
  gap: 12px;
}
.jrd-icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 44px;
  height: 44px;
  border-radius: var(--radius-lg);
  background: var(--bg-hover);
  color: var(--text-2);
  flex-shrink: 0;
}
.jrd-head-text {
  display: flex;
  flex-direction: column;
  gap: 6px;
  min-width: 0;
}
.jrd-title {
  margin: 0;
  font-size: var(--fs-md);
  font-weight: 600;
  color: var(--text-1);
}
.jrd-badges {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}
.jrd-notice {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  padding: 10px 12px;
  border-radius: var(--radius-md);
  background: var(--warning-tint);
  color: var(--warning);
}
.jrd-notice-text {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
}
.jrd-notice-title {
  margin: 0;
  font-size: var(--fs-xs);
  font-weight: 600;
}
.jrd-notice-desc {
  margin: 0;
  font-size: var(--fs-xxs);
  line-height: 1.6;
  color: var(--text-2);
}
.jrd-meta {
  margin: 0;
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-card);
}
.jrd-meta-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  font-size: var(--fs-xs);
}
.jrd-meta-row dt {
  color: var(--text-3);
}
.jrd-meta-row dd {
  margin: 0;
  color: var(--text-1);
  font-family: var(--font-mono, monospace);
}
.jrd-alts {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.jrd-alt {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
}
.jrd-alt-text {
  margin: 0;
  font-size: var(--fs-xs);
  color: var(--text-2);
  line-height: 1.5;
  flex: 1;
  min-width: 200px;
}
.jrd-alt .miyo-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  width: auto;
  flex-shrink: 0;
}
</style>
