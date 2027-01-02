<script setup lang="ts">
/**
 * ThemeCard：颜色主题预览卡（主题网格的 radiogroup 选项）。
 *
 * - 预览区渲染真实 Mini Workbench（侧栏 / 顶栏 / 请求行 / 参数页签 / 200 响应 /
 *   JSON），全部消费全局语义 Token；
 * - 内置主题通过 ?data-theme + ?data-theme-id 作用域化到卡片子树（与真实页面
 *   同一套 CSS 变量块）；自定义主题通过 previewVars 注入覆盖值；
 * - 选中态 = 强调色描边 + 名称行内对勾；交互与 roving tabindex 由父级网格处理。
 */
import type { ThemeBase, ThemeId } from '@/theme/types'
import Icon from '@/components/ui/Icon.vue'
import MiniWorkbench from './MiniWorkbench.vue'

withDefaults(
  defineProps<{
    label: string
    /** 色板（用于旧版/回退渲染与自定义主题覆盖值）。 */
    swatch: { app: string; card: string; accent: string }
    selected: boolean
    /** 本卡是否持有焦点漫游位（父级 roving tabindex）。 */
    tabbable?: boolean
    /** 自定义主题背景图 dataURL（可选）。 */
    imageSrc?: string | null
    /** 预览作用域主题 id（内置主题直接命中 style.css 的 [data-theme-id] 块）。 */
    themeId?: ThemeId
    /** 预览作用域深浅基调（data-theme）。 */
    base?: ThemeBase
    /** 自定义主题覆盖变量（内联 CSS 变量）。 */
    previewVars?: Record<string, string>
  }>(),
  { tabbable: false, imageSrc: null, themeId: undefined, base: 'dark', previewVars: undefined },
)

const emit = defineEmits<{ select: [] }>()
</script>

<template>
  <button
    type="button"
    role="radio"
    :aria-checked="selected"
    :tabindex="tabbable ? 0 : -1"
    class="tc"
    :class="{ selected }"
    @click="emit('select')"
  >
    <span
      class="tc-preview"
      :class="{ 'has-image': !!imageSrc }"
      :data-theme="base"
      :data-theme-id="themeId"
      :style="[
        previewVars,
        imageSrc ? { backgroundImage: `url('${imageSrc}')` } : undefined,
      ]"
    >
      <MiniWorkbench class="tc-mini" />
    </span>
    <span class="tc-meta">
      <span class="tc-name">{{ label }}</span>
      <Icon v-if="selected" name="check" :size="13" class="tc-check" aria-hidden="true" />
    </span>
  </button>
</template>

<style scoped>
.tc {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 6px;
  border: 1px solid var(--border);
  background: transparent;
  border-radius: var(--radius-md);
  cursor: pointer;
  text-align: left;
  font-family: inherit;
  transition:
    border-color var(--dur) var(--ease),
    background var(--dur) var(--ease);
}
.tc:hover {
  border-color: var(--border-strong);
  background: var(--bg-hover);
}
.tc:focus-visible {
  outline: 2px solid var(--focus-ring);
  outline-offset: -2px;
}
.tc.selected {
  border-color: var(--accent);
  background: var(--accent-tint);
}

/* 预览：必须用 flex + 显式 width——WebKit 对 flex <button> 内 block 子元素不做
   伸展，宽度会塌缩（已实证）。 */
.tc-preview {
  position: relative;
  display: flex;
  width: 100%;
  height: 108px;
  border-radius: var(--radius-sm);
  overflow: hidden;
  border: 1px solid var(--border);
  background-size: cover;
  background-position: center;
}
.tc-preview.has-image .tc-mini {
  opacity: 0.86;
}

.tc-meta {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  padding: 0 2px 1px;
}
.tc-name {
  font-size: var(--fs-xs);
  color: var(--text-1);
  line-height: 1.2;
}
.tc.selected .tc-name {
  font-weight: 500;
}
.tc-check {
  color: var(--accent);
  flex-shrink: 0;
}
</style>
