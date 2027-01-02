<script setup lang="ts">
/**
 * StyleCard：视觉风格预览卡（风格网格的 radiogroup 选项）。
 *
 * 与 ThemeCard 的色板矩形不同：预览区用**真实组件语义 token** 渲染一个迷你
 * 界面（顶栏 / 卡片 / 输入框 / 主次按钮）——token 从 style.css 的
 * [data-style] 块按当前颜色主题解析，三套风格与 8 套色板、自定义主题的
 * 任意组合都所见即所得。
 *
 * 预览子树经 :data-style="styleId" 重新作用域化 token（CSS 变量继承自最近
 * 祖先），与页面其余部分互不影响；选中态/焦点管理同 ThemeCard。
 */
import { useId } from 'vue'
import MiniWorkbench from './MiniWorkbench.vue'

defineProps<{
  label: string
  description: string
  /** 预览子树作用的风格档（studio/minimal/soft）。 */
  styleId: 'studio' | 'minimal' | 'soft'
  selected: boolean
  /** 本卡是否持有焦点漫游位（父级 roving tabindex）。 */
  tabbable?: boolean
}>()

const emit = defineEmits<{ select: [] }>()

const descId = useId()
</script>

<template>
  <button
    type="button"
    role="radio"
    :aria-checked="selected"
    :aria-describedby="descId"
    :tabindex="tabbable ? 0 : -1"
    class="sc"
    :class="{ selected }"
    @click="emit('select')"
  >
    <span class="sc-preview" :data-style="styleId" aria-hidden="true">
      <MiniWorkbench />
    </span>
    <span class="sc-meta">
      <span class="sc-name">{{ label }}</span>
      <span :id="descId" class="sc-desc">{{ description }}</span>
    </span>
  </button>
</template>

<style scoped>
.sc {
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
.sc:hover {
  border-color: var(--border-strong);
  background: var(--bg-hover);
}
.sc:focus-visible {
  outline: 2px solid var(--focus-ring);
  outline-offset: -2px;
}
.sc.selected {
  border-color: var(--accent);
  background: var(--accent-tint);
}

/* ---- 预览容器：data-style 作用域化到子树，MiniWorkbench 全部消费真实 Token ---- */
.sc-preview {
  display: flex;
  width: 100%;
  height: 108px;
  border-radius: var(--radius-sm);
  overflow: hidden;
  border: 1px solid var(--border);
  background: var(--bg-app);
}

/* ---- 文案区 ---- */
.sc-meta {
  display: flex;
  flex-direction: column;
  gap: 1px;
  padding: 0 2px 1px;
  min-width: 0;
}
.sc-name {
  font-size: var(--fs-xs);
  color: var(--text-1);
  line-height: 1.2;
}
.sc.selected .sc-name {
  font-weight: 500;
}
.sc-desc {
  font-size: var(--fs-2xxs);
  color: var(--text-3);
  line-height: 1.35;
}
</style>
