<script setup lang="ts">
/**
 * JavaMethodSignature：结构化 Java 方法签名展示。
 *
 * 替代原始签名字符串：返回类型 / 方法名 / 参数名 / 参数类型分层着色，
 * 参数可换行，附加 static / 重载 / 可见性 / 所属类徽标。编辑器与列表共用。
 */
import { computed } from 'vue'
import { useLocaleStore } from '@/stores/locale'
import type { JavaParamInfo } from '@/types/miyoApi.d'

const props = withDefaults(
  defineProps<{
    methodName: string
    params: JavaParamInfo[]
    returnType: string
    returnGeneric?: string
    staticMethod?: boolean
    overloaded?: boolean
    visibility?: string
    className?: string
    compact?: boolean
  }>(),
  {
    returnGeneric: '',
    staticMethod: false,
    overloaded: false,
    visibility: '',
    className: '',
    compact: false,
  },
)

const t = useLocaleStore().t

const returnDisplay = computed(() => {
  const generic = props.returnGeneric?.trim()
  if (generic) return generic
  return props.returnType?.trim() || 'void'
})

const compactParams = computed(() =>
  props.params.map((p) => p.generic_type || p.type_name).join(', '),
)

const showMeta = computed(
  () =>
    !props.compact &&
    (props.staticMethod ||
      props.overloaded ||
      (props.visibility && props.visibility !== 'public') ||
      !!props.className),
)
</script>

<template>
  <div class="jms" :class="{ compact }" data-testid="java-method-signature">
    <div class="jms-line">
      <span v-if="!compact" class="jms-ret" :title="returnDisplay">{{ returnDisplay }}</span>
      <span class="jms-name">{{ methodName }}</span>
      <span class="jms-punct">(</span>
      <template v-if="compact">
        <span class="jms-compact-params">{{ compactParams }}</span>
      </template>
      <template v-else>
        <template v-for="(p, i) in params" :key="p.name + i">
          <span v-if="i > 0" class="jms-comma">,</span>
          <span class="jms-param">
            <span class="jms-param-name">{{ p.name }}</span>
            <span class="jms-colon">:</span>
            <span class="jms-param-type" :title="p.generic_type || p.type_name">{{
              p.generic_type || p.type_name
            }}</span>
          </span>
        </template>
      </template>
      <span class="jms-punct">)</span>
    </div>
    <div v-if="showMeta" class="jms-meta">
      <span v-if="staticMethod" class="jms-badge">{{ t('java.staticBadge') }}</span>
      <span v-if="overloaded" class="jms-badge">{{ t('java.overloadedBadge') }}</span>
      <span v-if="visibility && visibility !== 'public'" class="jms-badge jms-badge-vis">{{
        visibility
      }}</span>
      <span v-if="className" class="jms-class" :title="className">{{ className }}</span>
    </div>
  </div>
</template>

<style scoped>
.jms {
  display: flex;
  flex-direction: column;
  gap: 5px;
  min-width: 0;
}
.jms-line {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 2px 4px;
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-xs);
  line-height: 1.6;
  color: var(--text-1);
  word-break: break-word;
}
.jms-ret {
  color: var(--text-3);
  font-size: var(--fs-xxs);
  padding: 0 5px;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  white-space: nowrap;
}
.jms-name {
  color: var(--accent);
  font-weight: 650;
  font-size: var(--fs-sm);
  white-space: nowrap;
}
.jms-punct,
.jms-comma,
.jms-colon {
  color: var(--text-3);
}
.jms-param {
  display: inline-flex;
  align-items: baseline;
  gap: 2px;
  padding: 0 4px;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
}
.jms-param-name {
  color: var(--text-1);
  font-weight: 600;
}
.jms-param-type {
  color: var(--text-2);
  font-size: var(--fs-xxs);
  max-width: 240px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.jms-meta {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 5px;
  min-width: 0;
}
.jms-badge {
  font-size: var(--fs-2xxs);
  padding: 1px 6px;
  border-radius: var(--radius-pill);
  background: var(--bg-hover);
  color: var(--text-2);
  font-family: var(--font-mono, monospace);
}
.jms-badge-vis {
  color: var(--warning);
  background: var(--warning-tint);
}
.jms-class {
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-2xxs);
  color: var(--text-3);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  min-width: 0;
}
/* 列表紧凑态 */
.jms.compact .jms-line {
  font-size: var(--fs-xs);
  line-height: 1.45;
  gap: 1px 3px;
}
.jms.compact .jms-name {
  font-size: var(--fs-xs);
  font-weight: 600;
}
.jms-compact-params {
  color: var(--text-2);
  font-size: var(--fs-xxs);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  max-width: 100%;
}
</style>
