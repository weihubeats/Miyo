<script setup lang="ts">
/**
 * ProgressBar：全局顶部加载进度条（配合 composables/useProgress.ts）。
 *
 * 固定悬浮在窗口顶部，2px 高，accent 实色条（扁平工作台风格，无流光动画）。
 * 在 App 根组件挂载一次：
 * ```html
 * <ProgressBar />
 * ```
 * useMiyoApi 的 `run()` 已自动 start/done，无需业务代码介入。
 */
import { useProgress } from '@/composables/useProgress'
import { useLocaleStore } from '@/stores/locale'

const { visible, progress } = useProgress()
const locale = useLocaleStore()
const t = locale.t
</script>

<template>
  <Transition name="miyo-progress">
    <div v-if="visible" class="miyo-progress" role="progressbar" :aria-label="t('common.loading')">
      <div class="miyo-progress-bar" :style="{ width: `${progress}%` }"></div>
    </div>
  </Transition>
</template>

<style scoped>
.miyo-progress {
  position: fixed;
  top: 0;
  left: 0;
  right: 0;
  height: 2px;
  z-index: var(--z-progress);
  pointer-events: none;
}

.miyo-progress-bar {
  height: 100%;
  border-radius: 0 2px 2px 0;
  background: var(--accent);
  transition: width 0.2s ease;
}

.miyo-progress-enter-active,
.miyo-progress-leave-active {
  transition: opacity 0.24s ease;
}

.miyo-progress-enter-from,
.miyo-progress-leave-to {
  opacity: 0;
}
</style>