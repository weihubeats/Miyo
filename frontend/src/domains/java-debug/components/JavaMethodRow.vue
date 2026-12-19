<script setup lang="ts">
/**
 * JavaMethodRow：方法浏览器中的单条方法行。
 *
 * 展示：方法名称（命中高亮）、所属类、参数数量、返回类型、方法类型（静态 /
 * 实例）、是否可执行、是否已收藏、注解；操作：打开（回填中间调用编辑器）、
 * 收藏 / 取消收藏、保存调用配置、移除（最近使用 / 删除已保存配置）。
 */
import { computed } from 'vue'
import Icon from '@/components/ui/Icon.vue'
import { useLocaleStore } from '@/stores/locale'
import {
  annotationSimpleName,
  highlightParts,
  methodExecutable,
  methodExecutableKey,
  type MethodRef,
} from '@/domains/java-debug/utils/methodBrowser'

const props = withDefaults(
  defineProps<{
    method: MethodRef
    query?: string
    active?: boolean
    favorite: boolean
    connected?: boolean
    showSave?: boolean
    showRemove?: boolean
    removeTitle?: string
  }>(),
  {
    query: '',
    active: false,
    connected: false,
    showSave: true,
    showRemove: false,
    removeTitle: '',
  },
)

const emit = defineEmits<{
  open: []
  toggleFavorite: []
  save: []
  remove: []
}>()

const t = useLocaleStore().t

const executable = computed(() => methodExecutable(props.method, props.connected))
const execKey = computed(() => methodExecutableKey(props.method, props.connected))
const typeKey = computed(() =>
  props.method.staticMethod ? 'java4.typeStatic' : 'java4.typeInstance',
)
const returnText = computed(
  () => props.method.returnGeneric || props.method.returnType || 'void',
)
const nameParts = computed(() => highlightParts(props.method.methodName, props.query))
const classParts = computed(() =>
  highlightParts(props.method.simpleClassName || props.method.className, props.query),
)
const annotationChips = computed(() =>
  props.method.annotations.map((raw) => ({
    raw,
    label: `@${annotationSimpleName(raw)}`,
    parts: highlightParts(`@${annotationSimpleName(raw)}`, props.query),
  })),
)
</script>

<template>
  <div class="jmr" :class="{ active }" data-testid="jmb-method-row">
    <button
      type="button"
      class="jmr-main"
      :title="method.signature"
      data-testid="jmb-method-open"
      @click="emit('open')"
    >
      <span class="jmr-line">
        <span class="jmr-name" data-testid="jmb-method-name">
          <template v-for="(part, i) in nameParts" :key="i">
            <span v-if="part.hit" class="jmr-hl" data-testid="jmb-highlight">{{ part.text }}</span>
            <template v-else>{{ part.text }}</template>
          </template>
        </span>
        <span class="jmr-badge" data-testid="jmb-method-type">{{ t(typeKey) }}</span>
        <span v-if="method.overloaded" class="jmr-badge">{{ t('java.overloadedBadge') }}</span>
        <span class="jmr-ret" :title="t('java4.returnTypeLabel')" data-testid="jmb-return-type">
          {{ returnText }}
        </span>
      </span>
      <span class="jmr-line jmr-sub">
        <span class="jmr-class" :title="method.className" data-testid="jmb-method-class">
          <template v-for="(part, i) in classParts" :key="i">
            <span v-if="part.hit" class="jmr-hl" data-testid="jmb-highlight">{{ part.text }}</span>
            <template v-else>{{ part.text }}</template>
          </template>
        </span>
        <span class="jmr-meta" data-testid="jmb-param-count">
          {{ t('java4.paramCount', { count: method.paramCount }) }}
        </span>
        <span
          class="jmr-exec"
          :class="{ ok: executable, bad: !executable }"
          :title="t(execKey)"
          data-testid="jmb-exec-badge"
        >
          {{ t(execKey) }}
        </span>
      </span>
      <span v-if="annotationChips.length > 0" class="jmr-annos" data-testid="jmb-annotations">
        <span
          v-for="anno in annotationChips"
          :key="anno.raw"
          class="jmr-anno"
          :title="anno.raw"
        >
          <template v-for="(part, i) in anno.parts" :key="i">
            <span v-if="part.hit" class="jmr-hl" data-testid="jmb-highlight">{{ part.text }}</span>
            <template v-else>{{ part.text }}</template>
          </template>
        </span>
      </span>
    </button>
    <div class="jmr-actions">
      <button
        type="button"
        class="jmr-act"
        :class="{ on: favorite }"
        :title="favorite ? t('java.unfavorite') : t('java.favorite')"
        :aria-label="favorite ? t('java.unfavorite') : t('java.favorite')"
        data-testid="jmb-fav-btn"
        @click="emit('toggleFavorite')"
      >
        <Icon :name="favorite ? 'star-fill' : 'star'" :size="13" />
      </button>
      <button
        v-if="showSave"
        type="button"
        class="jmr-act"
        :disabled="!executable"
        :title="t('java4.saveConfig')"
        :aria-label="t('java4.saveConfig')"
        data-testid="jmb-save-btn"
        @click="emit('save')"
      >
        <Icon name="save" :size="13" />
      </button>
      <button
        v-if="showRemove"
        type="button"
        class="jmr-act"
        :title="removeTitle || t('java4.removeRecent')"
        :aria-label="removeTitle || t('java4.removeRecent')"
        data-testid="jmb-remove-btn"
        @click="emit('remove')"
      >
        <Icon name="x" :size="13" />
      </button>
    </div>
  </div>
</template>

<style scoped>
.jmr {
  display: flex;
  align-items: stretch;
  gap: 2px;
  border: 1px solid transparent;
  border-radius: var(--radius-md);
  background: transparent;
}
.jmr:hover {
  background: var(--bg-hover);
}
.jmr.active {
  border-color: color-mix(in srgb, var(--accent) 55%, var(--border));
  background: var(--accent-tint);
}
.jmr-main {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 2px;
  padding: 5px 6px 5px 8px;
  border: none;
  background: transparent;
  color: var(--text-1);
  text-align: left;
  cursor: pointer;
}
.jmr-line {
  display: flex;
  align-items: center;
  gap: 5px;
  width: 100%;
  min-width: 0;
}
.jmr-name {
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-xs);
  font-weight: 600;
  color: var(--text-1);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.jmr-badge {
  flex-shrink: 0;
  padding: 0 5px;
  border-radius: var(--radius-pill);
  background: var(--bg-hover);
  color: var(--text-3);
  font-size: var(--fs-2xxs);
  line-height: 1.5;
}
.jmr-ret {
  margin-left: auto;
  max-width: 42%;
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-2xxs);
  color: var(--text-3);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.jmr-sub {
  color: var(--text-3);
  font-size: var(--fs-2xxs);
}
.jmr-class {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text-2);
}
.jmr-meta {
  flex-shrink: 0;
  color: var(--text-3);
}
.jmr-exec {
  flex-shrink: 0;
  margin-left: auto;
  padding: 0 5px;
  border-radius: var(--radius-pill);
  font-size: var(--fs-2xxs);
  line-height: 1.5;
  white-space: nowrap;
}
.jmr-exec.ok {
  background: var(--success-tint);
  color: var(--success);
}
.jmr-exec.bad {
  background: var(--bg-hover);
  color: var(--text-3);
}
.jmr-annos {
  display: flex;
  flex-wrap: wrap;
  gap: 3px;
  min-width: 0;
}
.jmr-anno {
  padding: 0 4px;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  color: var(--text-3);
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-2xxs);
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.jmr-hl {
  border-radius: 2px;
  background: var(--accent-tint);
  color: var(--accent);
  font-weight: 700;
}
.jmr-actions {
  display: flex;
  align-items: center;
  gap: 1px;
  flex-shrink: 0;
  padding-right: 2px;
}
.jmr-act {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 22px;
  height: 22px;
  border: none;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-3);
  cursor: pointer;
}
.jmr-act:hover:not(:disabled) {
  background: var(--bg-hover);
  color: var(--text-1);
}
.jmr-act.on {
  color: var(--warning);
}
.jmr-act:disabled {
  opacity: 0.4;
  cursor: not-allowed;
}
</style>
