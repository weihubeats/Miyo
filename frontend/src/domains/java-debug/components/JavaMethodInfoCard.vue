<script setup lang="ts">
/**
 * JavaMethodInfoCard：方法只读信息卡片。
 *
 * 把方法名称、完整签名、返回类型、访问修饰符集中在一处展示，供
 * `JavaMethodPanel`（Attach / Runtime）与 `JavaSavedMethodEditor`（项目方法）
 * 共用。组件不产生任何业务副作用，只消费 Agent 回来的方法元数据。
 */
import { computed } from 'vue'
import JavaMethodSignature from '@/domains/java-debug/components/JavaMethodSignature.vue'
import { useLocaleStore } from '@/stores/locale'
import type { JavaParamInfo } from '@/types/miyoApi.d'

const props = defineProps<{
  methodName: string
  signature: string
  returnType: string
  returnGeneric?: string
  visibility?: string
  staticMethod?: boolean
  overloaded?: boolean
  className?: string
  params: JavaParamInfo[]
}>()

const t = useLocaleStore().t

const returnDisplay = computed(
  () => props.returnGeneric?.trim() || props.returnType?.trim() || 'void',
)
const visibilityDisplay = computed(() => props.visibility?.trim() || 'public')
const modifiers = computed(() => {
  const out: string[] = [visibilityDisplay.value]
  if (props.staticMethod) out.push(t('java.staticBadge'))
  if (props.overloaded) out.push(t('java.overloadedBadge'))
  return out
})
</script>

<template>
  <section class="jmi" data-testid="java-method-info-card">
    <div class="jmi-head">
      <span class="jmi-name" data-testid="java-method-info-name">{{ props.methodName }}</span>
      <div class="jmi-modifiers" data-testid="java-method-info-modifiers">
        <span
          v-for="modifier in modifiers"
          :key="modifier"
          class="jmi-modifier"
          :class="{ 'jmi-modifier-vis': modifier !== visibilityDisplay }"
        >{{ modifier }}</span>
      </div>
      <span class="jmi-return" data-testid="java-method-info-return">
        <span class="jmi-label">{{ t('java8.infoReturn') }}</span>
        <code>{{ returnDisplay }}</code>
      </span>
    </div>

    <div class="jmi-signature" data-testid="java-method-info-signature">
      <span class="jmi-label">{{ t('java8.infoSignature') }}</span>
      <code :title="props.signature">{{ props.signature }}</code>
    </div>

    <JavaMethodSignature
      :method-name="props.methodName"
      :params="props.params"
      :return-type="props.returnType"
      :return-generic="props.returnGeneric"
      :static-method="props.staticMethod"
      :overloaded="props.overloaded"
      :visibility="props.visibility"
      :class-name="props.className"
    />
  </section>
</template>

<style scoped>
.jmi {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-panel);
  min-width: 0;
}
.jmi-head {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
  min-width: 0;
}
.jmi-name {
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-sm);
  font-weight: 650;
  color: var(--accent);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.jmi-modifiers {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  flex-wrap: wrap;
}
.jmi-modifier {
  font-family: var(--font-mono, monospace);
  font-size: var(--fs-2xxs);
  padding: 1px 6px;
  border-radius: var(--radius-pill);
  background: var(--bg-hover);
  color: var(--text-2);
}
.jmi-modifier-vis {
  background: var(--warning-tint);
  color: var(--warning);
}
.jmi-return {
  display: inline-flex;
  align-items: baseline;
  gap: 5px;
  margin-left: auto;
  min-width: 0;
}
.jmi-return code,
.jmi-signature code {
  font-family: var(--font-mono, monospace);
  color: var(--text-1);
}
.jmi-label {
  font-size: var(--fs-2xxs);
  color: var(--text-3);
  white-space: nowrap;
}
.jmi-signature {
  display: flex;
  align-items: baseline;
  gap: 6px;
  min-width: 0;
  padding: 4px 6px;
  border-radius: var(--radius-sm);
  background: var(--bg-code);
}
.jmi-signature code {
  font-size: var(--fs-xxs);
  line-height: 1.5;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  min-width: 0;
}
@media (min-width: 1100px) {
  .jmi-signature code {
    white-space: normal;
    word-break: break-all;
  }
}
</style>
